use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rustix::fs::OFlags;

use crate::marker::mark;
use crate::{ARCHIVE_MARKER, Error, MediaStore};

/// How long an import, a move or a deletion waits for another process.
pub const LOCK_LIMIT: Duration = Duration::from_secs(5 * 60);

/// How often somebody who waits looks for the lock. The system does not give it to
/// them in turn. So a process that takes it again and again must leave it free
/// for longer than this now and then.
pub const LOCK_RETRY: Duration = Duration::from_millis(100);

/// The file that every media folder has, also the one of paperless-ngx.
pub const LOCK: &str = "media.lock";

/// The right to change files in the media folder. All changes are functions of
/// this type, so none can happen without the lock. Only the empty markers of
/// [`MediaStore::is_beside`] need no lock.
///
/// One process and one thread has the lock at a time. It ends when the value is
/// dropped, and the system ends it when the process dies.
///
/// It is a lock on `media.lock`, a file that an installation of the reference
/// already has. This does not make it safe to run both programs on one folder.
#[derive(Debug)]
pub struct MediaLock {
    pub(crate) media: MediaStore,
    file: File,
}

impl MediaLock {
    /// The folder that is locked.
    pub fn media(&self) -> &MediaStore {
        &self.media
    }
}

/// An export runs. Until this value goes, or until the process dies, everybody else leaves
/// the files where they are that a document in the export can need. Several exports can run
/// at once.
#[derive(Debug)]
pub struct ExportMark(File);

impl Drop for ExportMark {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl MediaStore {
    /// Takes the mark first, then the lock of the media folder, and then a look at the
    /// database. A deletion looks for a mark while it has the lock. So it is over before the
    /// look, or it waits.
    pub fn begin_export(&self) -> Result<ExportMark, Error> {
        mark(&self.root().join("documents"))?;
        let file = self.open_mark()?;
        let locked = file.lock_shared();
        locked.map_err(|source| self.no_mark(source))?;
        Ok(ExportMark(file))
    }

    /// Whether an export reads the files now. With the lock of the media folder, none can
    /// begin after the answer and still need a file that the database does not have anymore.
    pub fn is_exported(&self) -> Result<bool, Error> {
        let file = match self.open_mark() {
            // The first export makes it.
            Err(Error::Missing { .. }) => return Ok(false),
            file => file?,
        };
        match file.try_lock() {
            Ok(()) => {
                let _ = file.unlock();
                Ok(false)
            }
            Err(TryLockError::WouldBlock) => Ok(true),
            Err(TryLockError::Error(source)) => Err(self.no_mark(source)),
        }
    }

    fn mark_path(&self) -> PathBuf {
        self.root().join("documents").join(ARCHIVE_MARKER)
    }

    /// The marker of the archive is never replaced, so all of them have the same file.
    fn open_mark(&self) -> Result<File, Error> {
        let path = self.mark_path();
        let open = |writes| {
            let mut options = File::options();
            options.read(true).write(writes);
            options
                .custom_flags(OFlags::NOFOLLOW.bits() as i32)
                .open(&path)
        };
        let file = match open(true) {
            // Some network shares need the right to write for a lock, and other disks do not.
            Err(error) if error.kind() == ErrorKind::PermissionDenied => open(false),
            file => file,
        };
        file.map_err(|source| Error::at(&path, source))
    }

    fn no_mark(&self, source: io::Error) -> Error {
        let path = self.mark_path();
        Error::Lock { path, source }
    }

    /// Waits for the lock, at most as long as `limit`. See [`LOCK_LIMIT`].
    pub fn lock(&self, limit: Duration) -> Result<MediaLock, Error> {
        let path = self.root().join(LOCK);
        let start = Instant::now();
        loop {
            if let Some(file) = try_lock(&path)? {
                return Ok(MediaLock {
                    media: self.clone(),
                    file,
                });
            }
            let left = limit.saturating_sub(start.elapsed());
            if left.is_zero() {
                return Err(Error::LockTimeout { path, limit });
            }
            std::thread::sleep(left.min(LOCK_RETRY));
        }
    }
}

/// The file is opened anew for each attempt. A lock belongs to an open file, so
/// the threads of one process exclude each other too.
pub(crate) fn try_lock(path: &Path) -> Result<Option<File>, Error> {
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(|source| Error::at(path, source))?;
    lock_if_current(file, path)
}

/// Somebody may have replaced the file since it was opened. The others then
/// lock the new one, so a lock on the old one means nothing.
fn lock_if_current(file: File, path: &Path) -> Result<Option<File>, Error> {
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(TryLockError::Error(source)) => {
            let path = path.into();
            return Err(Error::Lock { path, source });
        }
    }
    let is_current = file.metadata().and_then(|own| {
        let current = fs::symlink_metadata(path)?;
        Ok((own.dev(), own.ino()) == (current.dev(), current.ino()))
    });
    match is_current {
        Ok(true) => Ok(Some(file)),
        Ok(false) => Ok(None),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::at(path, source)),
    }
}

impl Drop for MediaLock {
    /// Closing the file is not enough: a program that another thread starts at
    /// this moment has a copy of the open file for a short time.
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_sees_that_an_export_runs() {
        let place = tempfile::tempdir().unwrap();
        let media = MediaStore::open(place.path()).unwrap();
        assert!(!media.is_exported().unwrap());
        // A look leaves nothing behind.
        assert!(!media.mark_path().exists());
        let first = media.begin_export().unwrap();
        let second = media.begin_export().unwrap();
        assert!(media.is_exported().unwrap());
        drop(first);
        assert!(media.is_exported().unwrap());
        drop(second);
        assert!(!media.is_exported().unwrap());
    }

    #[test]
    fn a_file_that_was_replaced_after_the_opening_is_not_locked() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("media.lock");
        let open = || File::create(&path).unwrap();
        assert!(lock_if_current(open(), &path).unwrap().is_some());

        let old = open();
        fs::remove_file(&path).unwrap();
        assert!(lock_if_current(old, &path).unwrap().is_none());

        let old = open();
        fs::remove_file(&path).unwrap();
        let _new = open();
        assert!(lock_if_current(old, &path).unwrap().is_none());
    }
}
