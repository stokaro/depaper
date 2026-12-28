//! A new file that takes long to write.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use rustix::fs::{Mode, OFlags, openat};

use sha2::{Digest, Sha256};

use crate::marker::mark;
use crate::place::Place;
use crate::write::{Entry, refuse_temporary, temporary_name};
use crate::{Error, Folder, MediaLock};

/// A new file whose content comes slowly. Its writer needs the lock of the media
/// folder only for the begin and for the final name, so nobody waits for the
/// content.
///
/// It has a temporary name and a lock of its own. So [`MediaLock::remove_leftovers`]
/// of another server sees that somebody still writes it. It disappears again unless
/// [`Draft::keep`] gives it its final name.
#[derive(Debug)]
pub struct Draft {
    entry: Entry,
    file: File,
    digest: Sha256,
}

impl MediaLock {
    /// Begins a file, directly in this folder.
    pub fn begin(&self, folder: Folder) -> Result<Draft, Error> {
        let root = self.media.folder(folder);
        if self.media.create(folder)? {
            // If this is not possible now, the next start does it.
            let _ = mark(&root);
        }
        let name = temporary_name();
        let place = Place::new(&root, &name)?;
        let folder = place.open_folder()?;
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        let file = openat(&folder, &name, flags, Mode::from(0o666))
            .map_err(|errno| Error::at(place.path(), errno))?;
        let file = File::from(file);
        let draft = Draft {
            entry: Entry::new(&place, folder, name.clone()),
            file,
            digest: Sha256::new(),
        };
        draft.file.try_lock().map_err(|error| Error::Lock {
            path: place.path(),
            source: error.into(),
        })?;
        Ok(draft)
    }
}

impl Draft {
    /// The folder with the file, to ask for its [free space](crate::free_space).
    pub fn folder(&self) -> &Path {
        &self.entry.root
    }

    /// SHA-256 of exactly the bytes accepted so far.
    pub fn checksum(&self) -> String {
        self.digest
            .clone()
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// Writes everything to the disk. The final name is quick after this.
    pub fn sync(&self) -> Result<(), Error> {
        let synced = self.file.sync_all();
        synced.map_err(|source| Error::at(self.entry.path(), source))
    }

    /// Gives the file its final name, and returns its size. If there is a file with
    /// this name, it stays, and the result is an error.
    pub fn keep(mut self, _lock: &MediaLock, name: &str) -> Result<u64, Error> {
        refuse_temporary(&Place::new(&self.entry.root, name)?)?;
        self.sync()?;
        name.clone_into(&mut self.entry.name);
        let metadata = self.file.metadata();
        let metadata = metadata.map_err(|source| Error::at(self.entry.path(), source))?;
        self.entry.finish()?;
        Ok(metadata.len())
    }
}

impl Write for Draft {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let size = self.file.write(data)?;
        self.digest.update(&data[..size]);
        Ok(size)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use super::*;
    use crate::MediaStore;

    #[test]
    fn a_file_that_somebody_still_writes_is_no_leftover() {
        let directory = tempfile::tempdir().unwrap();
        let media = MediaStore::open(directory.path()).unwrap();
        let lock = || media.lock(Duration::from_secs(1)).unwrap();
        let folder = Folder::ShareLinkBundles;
        let mut draft = lock().begin(folder).unwrap();
        draft.write_all(b"content").unwrap();
        let temporary = media.folder(folder).join(&draft.entry.current);

        assert_eq!(lock().remove_leftovers().removed, 0);
        assert!(temporary.exists());
        // The one of a server that was killed.
        fs::copy(&temporary, temporary.with_file_name(temporary_name())).unwrap();
        assert_eq!(lock().remove_leftovers().removed, 1);

        let checksum = draft.checksum();
        assert_eq!(draft.keep(&lock(), "one.zip").unwrap(), 7);
        assert!(!temporary.exists());
        media.verify(folder, "one.zip", &checksum).unwrap();
        let mut second = lock().begin(folder).unwrap();
        second.write_all(b"another").unwrap();
        let temporary = media.folder(folder).join(&second.entry.current);
        let error = second.keep(&lock(), "one.zip").unwrap_err();
        assert!(matches!(error, Error::AlreadyExists { .. }), "{error}");
        let path = media.folder(folder).join("one.zip");
        assert_eq!(fs::read(path).unwrap(), b"content");
        assert!(!temporary.exists());
    }
}
