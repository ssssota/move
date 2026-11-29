mod atom;
mod exif;
mod move_file;
mod utils;

use crate::Result;
use chrono::{DateTime, Datelike, Local};
use std::path::{Path, PathBuf};
use walkdir::{DirEntry, WalkDir};

pub struct Progress {
    pub complete: usize,
    pub total: usize,
}

pub fn commit(
    source_dir: &Path,
    target_dir: &Path,
    pattern: &str,
    mut on_progress: impl FnMut(Progress),
) -> Result<usize> {
    if !source_dir.is_absolute() {
        return Err("Source path must be absolute".to_string());
    }
    if !source_dir.is_dir() {
        return Err(format!(
            "Source is not a directory: {}",
            source_dir.display()
        ));
    }
    if !target_dir.is_absolute() {
        return Err("Target path must be absolute".to_string());
    }
    if source_dir == target_dir
        || source_dir.canonicalize().ok().is_some_and(|source| {
            target_dir
                .canonicalize()
                .is_ok_and(|target| target == source)
        })
    {
        return Err("Source and target path must be different".to_string());
    }
    let entries = WalkDir::new(source_dir)
        .into_iter()
        .filter_map(std::result::Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|entry| {
            let path = entry.path();
            let filename = path.file_name().unwrap().to_string_lossy();
            let extension = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_lowercase())
                .unwrap_or("".to_string());
            let created = match &extension[..] {
                "jpg" | "jpeg" | "heif" | "heic" | "avif" | "webp" | "png" | "nef" | "nrw"
                | "cr2" | "dng" | "arw" | "sr2" | "srf" | "rw2" | "raf" | "pef" | "mos" | "3fr"
                | "erf" | "mef" | "dcr" | "srw" | "tif" | "tiff" => {
                    exif::read_taken_at_from_exif(path)
                }
                "mp4" | "m4v" | "mov" | "qt" => atom::read_taken_at_from_atom(path),
                _ => Err("Unsupported file type".to_string()),
            }
            .unwrap_or_else(|_| get_created_at(&entry).unwrap_or_else(|_| Local::now()));
            let resolved_pattern = pattern
                .replace("{CREATED_YYYY}", format!("{:04}", created.year()).as_str())
                .replace("{CREATED_MM}", format!("{:02}", created.month()).as_str())
                .replace("{CREATED_DD}", format!("{:02}", created.day()).as_str())
                .replace("{FILE_NAME}", &filename);

            let relative_target = Path::new(&resolved_pattern);
            if !relative_target.components().all(|part| {
                matches!(
                    part,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )
            }) {
                return Err("Pattern must resolve to a path inside the target directory".into());
            }
            Ok((path.to_path_buf(), target_dir.join(relative_target)))
        })
        .collect::<Result<Vec<(PathBuf, PathBuf)>>>()?;
    let total = entries.len();
    let mut moved = 0;
    for (index, (source, target)) in entries.iter().enumerate() {
        if !target.exists() {
            move_file::move_file(source, target)?;
            moved += 1;
        }
        on_progress(Progress {
            complete: index + 1,
            total,
        });
    }
    let _ = remove_blank_dir_recursive(source_dir);
    Ok(moved)
}

fn get_created_at(entry: &DirEntry) -> Result<DateTime<Local>> {
    let meta = entry
        .metadata()
        .map_err(|e| format!("Failed to load metadata: {}", e))?;
    let created: DateTime<Local> = meta
        .created()
        .map_err(|e| format!("Failed to load metadata(created): {}", e))?
        .into();
    Ok::<chrono::DateTime<Local>, String>(created)
}

fn remove_blank_dir_recursive(path: &Path) -> std::io::Result<()> {
    if path.symlink_metadata()?.is_dir() {
        for entry in std::fs::read_dir(path)?.filter_map(|e| e.ok()) {
            remove_blank_dir_recursive(&entry.path())?;
        }
        if is_blank_dir(path)? {
            std::fs::remove_dir(path)?;
        }
    }
    Ok(())
}

fn is_blank_dir<P>(path: &P) -> std::io::Result<bool>
where
    P: AsRef<Path> + ?Sized,
{
    let path = path.as_ref();
    if path.is_dir() {
        Ok(std::fs::read_dir(path)?
            .filter_map(|e| e.ok())
            .all(|e| e.file_name() == ".DS_Store"))
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reports_progress_and_preserves_files_with_existing_destinations() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let target = dir.path().join("target");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&target).unwrap();
        fs::write(source.join("new.txt"), "new").unwrap();
        fs::write(source.join("existing.txt"), "source").unwrap();
        fs::write(target.join("existing.txt"), "target").unwrap();

        let mut updates = Vec::new();
        let moved = commit(&source, &target, "{FILE_NAME}", |progress| {
            updates.push((progress.complete, progress.total));
        })
        .unwrap();

        assert_eq!(moved, 1);
        assert_eq!(updates, [(1, 2), (2, 2)]);
        assert_eq!(fs::read_to_string(target.join("new.txt")).unwrap(), "new");
        assert!(!source.join("new.txt").exists());
        assert_eq!(
            fs::read_to_string(source.join("existing.txt")).unwrap(),
            "source"
        );
        assert_eq!(
            fs::read_to_string(target.join("existing.txt")).unwrap(),
            "target"
        );
    }

    #[test]
    fn rejects_a_pattern_that_escapes_the_target_before_moving() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let target = dir.path().join("target");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("file.txt"), "contents").unwrap();

        assert!(commit(&source, &target, "../{FILE_NAME}", |_| unreachable!()).is_err());
        assert!(source.join("file.txt").is_file());
        assert!(!target.exists());
    }
}
