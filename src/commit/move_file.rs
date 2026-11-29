use std::{
    fs::{self, File, FileTimes},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};
use tempfile::TempPath;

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

    place_copy(staged_file, target).map_err(|err| format!("Failed to place copied file: {err}"))?;
    fs::remove_file(source)
        .map_err(|err| format!("Copied file but failed to remove original: {err}"))
}

fn place_copy(staged_file: PathBuf, target: &Path) -> io::Result<()> {
    #[cfg(windows)]
    let permissions = staged_file.metadata()?.permissions();

    match TempPath::try_from_path(staged_file)?.persist_noclobber(target) {
        Ok(()) => {
            // tempfile clears the staging file's Windows attributes when persisting.
            #[cfg(windows)]
            fs::set_permissions(target, permissions)?;
            Ok(())
        }
        // Some mounted filesystems, including macOS SMB shares, reject an exclusive rename.
        Err(err) if exclusive_rename_unsupported(&err.error) => copy_to_new(&err.path, target),
        Err(err) => Err(err.error),
    }
}

fn exclusive_rename_unsupported(err: &io::Error) -> bool {
    #[cfg(target_os = "macos")]
    if err.raw_os_error() == Some(libc::ENOTSUP) {
        return true;
    }
    err.kind() == ErrorKind::Unsupported
}

fn copy_to_new(staged_file: &Path, target: &Path) -> io::Result<()> {
    let mut source = File::open(staged_file)?;
    let metadata = source.metadata()?;
    let mut destination = File::create_new(target)?;
    let result = (|| {
        io::copy(&mut source, &mut destination)?;
        let mut times = FileTimes::new();
        if let Ok(modified) = metadata.modified() {
            times = times.set_modified(modified);
        }
        if let Ok(accessed) = metadata.accessed() {
            times = times.set_accessed(accessed);
        }
        destination.set_times(times)?;
        destination.sync_all()?;
        destination.set_permissions(metadata.permissions())
    })();
    drop(destination);
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result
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

    #[test]
    fn exclusive_copy_creates_a_new_file_but_refuses_an_existing_one() {
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("staged");
        let target = dir.path().join("target");
        fs::write(&staged, "copied").unwrap();

        copy_to_new(&staged, &target).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "copied");

        fs::write(&target, "other writer").unwrap();
        let err = copy_to_new(&staged, &target).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&target).unwrap(), "other writer");
        assert_eq!(fs::read_to_string(&staged).unwrap(), "copied");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn recognizes_both_macos_not_supported_errors() {
        assert!(exclusive_rename_unsupported(&io::Error::from_raw_os_error(
            libc::ENOTSUP
        )));
        assert!(exclusive_rename_unsupported(&io::Error::from_raw_os_error(
            libc::EOPNOTSUPP
        )));
    }
}
