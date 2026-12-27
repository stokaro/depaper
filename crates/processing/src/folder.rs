//! The private folder of a call.
//!
//! It has parts of the document while the call runs. If the server is killed,
//! nobody removes it, so the next start does. A lock says that a server still
//! needs the folder, because several of them can share the place for temporary
//! files. The system removes the lock at the end of the process.

use std::fs::{File, Permissions, TryLockError};
use std::io;
use std::ops::Deref;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use tempfile::TempDir;

/// A folder has this name and six letters or digits.
const NAME: &str = "depaper-work-";

/// Is removed when it goes out of scope.
#[derive(Debug)]
pub struct PrivateFolder {
    // The folder goes before its lock.
    folder: TempDir,
    _lock: File,
}

impl PrivateFolder {
    /// `place` is created if it is missing.
    pub fn create(place: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(place)?;
        loop {
            // Its files have parts of a document, and the place is often open to everybody.
            let only_owner = Permissions::from_mode(0o700);
            let folder = tempfile::Builder::new()
                .prefix(NAME)
                .permissions(only_owner)
                .tempdir_in(place)?;
            let lock = File::open(&folder)?;
            match lock.try_lock() {
                // Without locks, nobody can lock the folder to remove it.
                Ok(()) | Err(TryLockError::Error(_)) => {}
                // Another server took it for one without an owner.
                Err(TryLockError::WouldBlock) => continue,
            }
            let is_there = std::fs::symlink_metadata(&folder)
                .is_ok_and(|now| lock.metadata().is_ok_and(|own| now.ino() == own.ino()));
            if is_there {
                return Ok(Self {
                    folder,
                    _lock: lock,
                });
            }
        }
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }
}

impl Drop for PrivateFolder {
    /// A program that did not end can still write into the folder. The user has
    /// to know where the text of the document is.
    fn drop(&mut self) {
        // It would try the same again and hide the error.
        self.folder.disable_cleanup(true);
        let path = self.path();
        match std::fs::remove_dir_all(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => tracing::warn!(
                "the folder {path:?} has parts of a document and cannot be removed: {error}; the \
                 next start of Depaper removes it"
            ),
            _ => {}
        }
    }
}

/// An archive file in its private folder. The caller moves it to its place.
/// What is not moved is removed when this value goes out of scope.
#[derive(Debug)]
pub struct ArchiveFile {
    path: PathBuf,
    _folder: PrivateFolder,
}

impl ArchiveFile {
    pub(crate) fn new(folder: PrivateFolder, name: &str) -> Self {
        Self {
            path: folder.path().join(name),
            _folder: folder,
        }
    }
}

impl Deref for ArchiveFile {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for ArchiveFile {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

/// Tells whether nothing more fits into a folder. Programs that fail for this
/// reason often do not say so, because there is no place for their message.
pub fn is_full(folder: &Path) -> bool {
    const LEAST: u64 = 1 << 20;
    rustix::fs::statvfs(folder).is_ok_and(|disk| {
        let has_no_files_left = disk.f_files > 0 && disk.f_favail == 0;
        disk.f_bavail.saturating_mul(disk.f_frsize) < LEAST || has_no_files_left
    })
}

/// Removes the private folders of servers that were killed, and returns their
/// number. The server calls it at its start. Folders of servers that run stay,
/// also of those in another container.
///
/// # Errors
///
/// The folders cannot be listed. One that cannot be removed is no error.
pub fn remove_leftovers(place: &Path) -> io::Result<usize> {
    let entries = match std::fs::read_dir(place) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        entries => entries?,
    };
    let own = rustix::process::geteuid().as_raw();
    let mut count = 0;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let sign = name.to_str().and_then(|name| name.strip_prefix(NAME));
        let is_named = sign
            .is_some_and(|sign| sign.len() == 6 && sign.bytes().all(|b| b.is_ascii_alphanumeric()));
        // The place can be `/tmp`, where everybody can create such a name.
        let is_own = entry
            .metadata()
            .is_ok_and(|entry| entry.is_dir() && entry.uid() == own);
        if !is_named || !is_own {
            continue;
        }
        let Ok(lock) = File::open(entry.path()) else {
            continue;
        };
        if lock.try_lock().is_ok() && std::fs::remove_dir_all(entry.path()).is_ok() {
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(test)]
#[path = "../../core/tests/common/log.rs"]
mod log;

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::log::Log;
    use super::*;

    /// Another program writes into the folder all the time. The removal can
    /// still be faster, so there are some attempts.
    #[test]
    fn a_folder_that_stays_is_in_the_log() {
        let log = Log::start();
        let place = tempfile::tempdir().unwrap();
        for _ in 0..200 {
            let folder = PrivateFolder::create(place.path()).unwrap();
            let path = folder.path().to_owned();
            let is_done = AtomicBool::new(false);
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    for name in 0.. {
                        if is_done.load(Ordering::Relaxed) {
                            break;
                        }
                        let _ = File::create(path.join(name.to_string()));
                    }
                });
                while std::fs::read_dir(&path).unwrap().next().is_none() {}
                drop(folder);
                is_done.store(true, Ordering::Relaxed);
            });
            let lines = log.lines("cannot be removed");
            if path.exists() {
                assert_eq!(lines.len(), 1, "{lines:?}");
                assert!(lines[0].contains(path.to_str().unwrap()), "{lines:?}");
                // A program that another test starts has a copy of the lock for
                // a moment. It can also copy this one, so do not only close it.
                let lock = File::open(&path).unwrap();
                lock.lock().unwrap();
                lock.unlock().unwrap();
                assert_eq!(remove_leftovers(place.path()).unwrap(), 1);
                return;
            }
            assert_eq!(lines, [""; 0]);
        }
        panic!("each folder was removed");
    }

    #[test]
    fn nobody_else_can_look_into_the_folder() {
        let place = tempfile::tempdir().unwrap();
        let folder = PrivateFolder::create(place.path()).unwrap();
        let mode = folder.path().metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0o700);
    }

    #[test]
    fn only_folders_without_an_owner_are_removed() {
        let place = tempfile::tempdir().unwrap();
        let place = place.path().join("new");
        assert_eq!(remove_leftovers(&place).unwrap(), 0);
        let used = PrivateFolder::create(&place).unwrap();
        std::fs::write(used.path().join("page.png"), "a").unwrap();
        // Names of somebody else, and a file.
        for name in [
            "depaper-work",
            "depaper-work-backup1",
            "depaper-export-abc123",
        ] {
            std::fs::create_dir(place.join(name)).unwrap();
        }
        std::fs::write(place.join("depaper-work-aaaaaa"), "a").unwrap();
        std::fs::create_dir_all(place.join("depaper-work-bbbbbb/more")).unwrap();
        std::fs::write(place.join("depaper-work-bbbbbb/more/a"), "a").unwrap();

        assert_eq!(remove_leftovers(&place).unwrap(), 1);
        assert!(used.path().join("page.png").exists());
        assert!(!place.join("depaper-work-bbbbbb").exists());
        assert_eq!(std::fs::read_dir(&place).unwrap().count(), 5);

        let path = used.path().to_owned();
        drop(used);
        assert!(!path.exists());
    }

    #[test]
    fn an_archive_file_keeps_its_folder_until_it_is_moved() {
        let place = tempfile::tempdir().unwrap();
        let folder = PrivateFolder::create(place.path()).unwrap();
        std::fs::write(folder.path().join("archive.pdf"), "a").unwrap();
        let archive = ArchiveFile::new(folder, "archive.pdf");
        assert_eq!(remove_leftovers(place.path()).unwrap(), 0);
        std::fs::rename(&archive, place.path().join("moved")).unwrap();
        drop(archive);
        assert_eq!(std::fs::read_dir(place.path()).unwrap().count(), 1);
    }
}
