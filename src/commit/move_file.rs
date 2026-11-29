use std::{fs, io::ErrorKind, path::Path};

pub fn move_file(source: &Path, target: &Path) -> Result<(), String> {
    let parent = target.parent().ok_or("Target has no parent directory")?;
    fs::create_dir_all(parent)
        .map_err(|err| format!("Failed to create missing directory: {err}"))?;

    match fs::rename(source, target) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::CrossesDevices => {
            copy_then_remove(source, target, parent)
        }
        Err(err) => Err(format!("Failed to move file: {err}")),
    }
}

fn copy_then_remove(source: &Path, target: &Path, parent: &Path) -> Result<(), String> {
    // Finish the copy on the destination volume before giving it the final name.
    let staging_dir = tempfile::Builder::new()
        .prefix(".move-")
        .tempdir_in(parent)
        .map_err(|err| format!("Failed to create temporary directory: {err}"))?;
    let staged_file = staging_dir.path().join("file");
    fs::copy(source, &staged_file).map_err(|err| format!("Failed to copy file: {err}"))?;

    match target.symlink_metadata() {
        Ok(_) => return Err(format!("Destination already exists: {}", target.display())),
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(format!("Failed to check destination: {err}")),
    }
    fs::rename(&staged_file, target)
        .map_err(|err| format!("Failed to place copied file: {err}"))?;
    fs::remove_file(source)
        .map_err(|err| format!("Copied file but failed to remove original: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_the_complete_copy_at_the_destination_before_removing_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let target = dir.path().join("target");
        fs::write(&source, "contents").unwrap();

        copy_then_remove(&source, &target, dir.path()).unwrap();

        assert_eq!(fs::read_to_string(&target).unwrap(), "contents");
        assert!(!source.exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn preserves_both_files_if_the_destination_exists() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let target = dir.path().join("target");
        fs::write(&source, "original").unwrap();
        fs::write(&target, "existing").unwrap();

        assert!(copy_then_remove(&source, &target, dir.path()).is_err());

        assert_eq!(fs::read_to_string(&source).unwrap(), "original");
        assert_eq!(fs::read_to_string(&target).unwrap(), "existing");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn cleans_up_if_copying_fails() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source-directory");
        let target = dir.path().join("target");
        fs::create_dir(&source).unwrap();

        assert!(copy_then_remove(&source, &target, dir.path()).is_err());

        assert!(source.is_dir());
        assert!(!target.exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
