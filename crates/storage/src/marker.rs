//! Finds out whether a folder of a user is a folder of the archive.
//!
//! The settings can lead to one folder on two ways: a bind mount, or the same
//! share over NFS and over SMB. Then the paths are different, and the numbers of
//! the folder, the numbers of its files and the precision of their times can be
//! different too. Only one thing is certain: what appears in one folder appears in
//! the other one.

use std::io::{self, ErrorKind};

use rustix::fs::{AtFlags, Mode, OFlags, openat, unlinkat};
use rustix::io::Errno;

use crate::place::Place;
use crate::write::temporary_name;
use crate::{Error, Folder, MediaStore, SourceFolder};

impl MediaStore {
    /// Whether this folder of a user has the stored file `name`. For the answer, an
    /// empty file is in both of them for a moment. If the server stops then, it is
    /// removed like every unfinished file.
    pub fn is_beside(
        &self,
        folder: Folder,
        name: &str,
        other: &SourceFolder,
    ) -> Result<bool, Error> {
        self.is_beside_at(folder, name, other, |_| {})
    }

    fn is_beside_at(
        &self,
        folder: Folder,
        name: &str,
        other: &SourceFolder,
        written: impl FnOnce(&str),
    ) -> Result<bool, Error> {
        let root = self.folder(folder);
        let place = Place::new(&root, name)?;
        let failed = |source| Error::at(place.path(), source);
        let own = place.open_folder()?;
        let marker = temporary_name();
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        let file = openat(&own, &marker, flags, Mode::from(0o666));
        drop(file.map_err(|errno| failed(errno.into()))?);
        written(&marker);
        let found = match other.open_file(marker.as_ref()) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(failed(error)),
        };
        match unlinkat(&own, &marker, AtFlags::empty()) {
            // Another server has removed it, perhaps before this one looked.
            Err(Errno::NOENT) if !matches!(found, Ok(true)) => {
                Err(failed(io::Error::other("a marker beside it is gone")))
            }
            // It is an empty file, and the next start removes it.
            _ => found,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use super::*;

    #[test]
    fn a_folder_of_the_archive_is_known_on_every_way() {
        let place = tempfile::tempdir().unwrap();
        let media = MediaStore::open(place.path()).unwrap();
        let originals = media.folder(Folder::Originals);
        fs::create_dir_all(originals.join("Bills")).unwrap();
        fs::create_dir(place.path().join("consume")).unwrap();
        std::os::unix::fs::symlink(&originals, place.path().join("link")).unwrap();
        let open = |path: &Path| SourceFolder::open(path, "".as_ref()).unwrap();
        let is_beside = |name: &str, path: &Path| {
            let found = media.is_beside(Folder::Originals, name, &open(path));
            assert!(fs::read_dir(&originals).unwrap().count() == 1);
            assert!(fs::read_dir(originals.join("Bills")).unwrap().count() == 0);
            found
        };
        assert!(is_beside("1.pdf", &originals).unwrap());
        assert!(is_beside("1.pdf", &place.path().join("link")).unwrap());
        assert!(is_beside("Bills/1.pdf", &originals.join("Bills")).unwrap());
        assert!(!is_beside("Bills/1.pdf", &originals).unwrap());
        assert!(!is_beside("1.pdf", &place.path().join("consume")).unwrap());
        assert!(is_beside("missing/1.pdf", &originals).is_err());

        // Another server has removed the marker, so nobody knows.
        let gone = media.is_beside_at(Folder::Originals, "1.pdf", &open(&originals), |marker| {
            fs::remove_file(originals.join(marker)).unwrap();
        });
        assert!(gone.is_err());
        // Root can always write.
        fs::set_permissions(&originals, fs::Permissions::from_mode(0o555)).unwrap();
        if fs::write(originals.join("x"), "").is_err() {
            assert!(is_beside("1.pdf", &originals).is_err());
        }
        fs::set_permissions(&originals, fs::Permissions::from_mode(0o755)).unwrap();
    }
}
