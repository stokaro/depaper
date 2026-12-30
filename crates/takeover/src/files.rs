//! What the takeover needs to know about files and directories. It only reads.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use depaper_storage::Identity;

use crate::{Error, RestoredOriginals};

pub async fn exists(path: &Path) -> Result<bool, Error> {
    blocking(path, |path| path.try_exists()).await
}

pub async fn is_directory(path: &Path) -> Result<bool, Error> {
    blocking(path, |path| match path.metadata() {
        Ok(metadata) => Ok(metadata.is_dir()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    })
    .await
}

/// The size of a file, or 0 without a file.
pub async fn size(path: &Path) -> Result<u64, Error> {
    blocking(path, |path| match path.metadata() {
        Ok(metadata) => Ok(metadata.len()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
        Err(error) => Err(error),
    })
    .await
}

/// Which file is at a path now, as a text.
pub async fn identity(path: &Path) -> Result<Option<Identity>, Error> {
    blocking(path, |path| match path.metadata() {
        Ok(metadata) => Ok(Some(Identity::of(&metadata))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    })
    .await
}

/// Whether a media directory has the original of any document.
pub async fn has_documents(media: &Path) -> Result<bool, Error> {
    other_originals(media, HashSet::new()).await
}

pub async fn other_originals(media: &Path, mut copies: RestoredOriginals) -> Result<bool, Error> {
    blocking(&media.join("documents/originals"), move |path| {
        has_file(path, path, &mut copies)
    })
    .await
}

/// The numbers of the documents and versions whose original is not in a media
/// directory. `names` has their numbers and file names.
pub async fn missing_originals(
    media: &Path,
    names: Vec<(i64, String)>,
) -> Result<Vec<(i64,)>, Error> {
    let originals = media.join("documents/originals");
    let search = move || {
        let mut missing = Vec::new();
        for (id, name) in names {
            let path = originals.join(&name);
            // A name that leads out of the folder is not the name of an original.
            let mut parts = Path::new(&name).components();
            let is_inside = parts.all(|part| matches!(part, Component::Normal(_)));
            if !is_inside || !is_file(&path).map_err(|source| Error::Read { path, source })? {
                missing.push((id,));
            }
        }
        Ok(missing)
    };
    tokio::task::spawn_blocking(search)
        .await
        .expect("the function does not panic")
}

fn is_file(path: &Path) -> io::Result<bool> {
    match path.metadata() {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) => match error.kind() {
            ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename => {
                Ok(false)
            }
            _ => Err(error),
        },
    }
}

fn has_file(root: &Path, directory: &Path, copies: &mut RestoredOriginals) -> io::Result<bool> {
    let entries = match fs::read_dir(directory) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        // Every ext4 disk has this folder, and only the administrator can read
        // it.
        Err(error)
            if error.kind() == ErrorKind::PermissionDenied && directory.ends_with("lost+found") =>
        {
            return Ok(false);
        }
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        let found = if kind.is_dir() {
            has_file(root, &entry.path(), copies)?
        } else if !copies.is_empty()
            && kind.is_file()
            && let Ok(relative) = entry.path().strip_prefix(root)
            && let Some(name) = relative.to_str()
            && copies.remove(&(
                depaper_database::folded_path(name),
                Identity::of(&entry.metadata()?),
            ))
        {
            // A case-insensitive disk can spell a directory differently.
            // Each verified copy accounts for at most one entry.
            false
        } else {
            let name = entry.file_name();
            let is_of_depaper = |name| {
                name == depaper_storage::ARCHIVE_MARKER || depaper_storage::is_temporary_name(name)
            };
            !name.to_str().is_some_and(is_of_depaper)
        };
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether another program has a lock on a file. Linux has two kinds of locks,
/// and a program with one does not notice the other. SQLite has the first kind as
/// long as a connection uses the write-ahead log, and GDBM the second one as long
/// as the file is open.
///
/// This process must not have the file open as a database, because the end of
/// this function removes all its locks on the file.
pub async fn is_in_use(file: &Path) -> Result<bool, Error> {
    blocking(file, |file| {
        let file = match File::open(file) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
            file => file?,
        };
        #[cfg(target_os = "macos")]
        {
            // On macOS an exclusive file lock conflicts with both kinds of locks.
            // F_GETLK can report a negative process ID for a whole-file lock.
            match file.try_lock() {
                Ok(()) => Ok(false),
                Err(fs::TryLockError::WouldBlock) => Ok(true),
                Err(fs::TryLockError::Error(error)) => Err(error),
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            use rustix::fs::{FlockOperation, flock};
            use rustix::io::Errno;
            use rustix::process::{Flock, FlockType, fcntl_getlk};

            let lock = fcntl_getlk(&file, &Flock::from(FlockType::WriteLock));
            // Some network file systems have no locks. SQLite cannot use them
            // either.
            if matches!(lock, Ok(Some(_))) {
                return Ok(true);
            }
            // The only way to ask is to take the lock. A shared one does not disturb
            // another start of Depaper, and it ends with this function.
            let lock = flock(&file, FlockOperation::NonBlockingLockShared);
            Ok(lock == Err(Errno::WOULDBLOCK))
        }
    })
    .await
}

async fn blocking<T: Send + 'static>(
    path: &Path,
    read: impl FnOnce(&Path) -> io::Result<T> + Send + 'static,
) -> Result<T, Error> {
    let path = PathBuf::from(path);
    let task = tokio::task::spawn_blocking(move || {
        read(&path).map_err(|source| Error::Read { path, source })
    });
    task.await.expect("the function does not panic")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verified_original_can_have_a_different_spelling_on_disk() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let folder = root.join("Bills");
        fs::create_dir(&folder).unwrap();
        let file = folder.join("two.txt");
        fs::write(&file, "letter").unwrap();
        let identity = Identity::of(&file.metadata().unwrap());
        let copies = || HashSet::from([("bills/two.txt".to_owned(), identity.clone())]);
        assert!(!has_file(root, root, &mut copies()).unwrap());

        fs::write(&file, "another letter").unwrap();
        assert!(has_file(root, root, &mut copies()).unwrap());
    }
}
