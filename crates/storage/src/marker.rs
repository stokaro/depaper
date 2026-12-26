//! Finds out whether a folder of a user is a folder of the archive.
//!
//! The settings can lead to one folder on two ways: a bind mount, or the same
//! share over NFS and over SMB. Then the paths are different, and the numbers of
//! the folder, the numbers of its files and the precision of their times can be
//! different too. Only one thing is certain: what appears in one folder appears in
//! the other one.
//!
//! So the folders of the documents have a file that stays there, [`ARCHIVE_MARKER`].
//! It protects the files that no document has yet, and the thumbnails. A folder that
//! a template for file names makes has none. [`Apart`](crate::Apart) finds these. It
//! cannot see each folder that several mounts join, and there [`MediaStore::is_beside`]
//! still finds the originals and archive files that nobody has changed.

use std::ffi::OsStr;
use std::fs::OpenOptions;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, Mode, OFlags, openat, unlinkat};
use rustix::io::Errno;

use crate::lock::LOCK;
use crate::place::Place;
use crate::write::temporary_name;
use crate::{Error, Folder, MediaStore, SourceFolder};

/// The name of the file in each folder with documents of an archive.
pub const ARCHIVE_MARKER: &str = ".depaper-archive";

const EXPLANATION: &[u8] =
    b"The files in this folder belong to the archive of Depaper.\nNo Depaper imports a file from a \
      folder with this file, because it would delete the original after the import.\n";

pub(crate) fn mark(folder: &Path) -> Result<(), Error> {
    let path = folder.join(ARCHIVE_MARKER);
    let file = OpenOptions::new().write(true).create_new(true).open(&path);
    match file.and_then(|mut file| file.write_all(EXPLANATION)) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => Err(Error::at(path, error)),
        _ => Ok(()),
    }
}

impl SourceFolder {
    /// Whether a media folder begins here, or a folder of one with documents, also
    /// from another archive.
    pub fn is_of_archive(&self) -> io::Result<bool> {
        let has = |name: &str| self.has(OsStr::new(name));
        Ok(has(LOCK)? || has(ARCHIVE_MARKER)?)
    }
}

impl MediaStore {
    /// Writes the marker into `documents`, the folders there and `logo`, so that no
    /// consumption folder can lead to them. The result has the folders without one.
    pub fn mark(&self) -> Vec<Error> {
        let folders = Folder::ALL.map(|folder| self.folder(folder));
        let documents: Option<PathBuf> = folders[0].parent().map(Into::into);
        let folders = documents.into_iter().chain(folders);
        let there = folders.filter(|folder| folder.is_dir());
        there.filter_map(|folder| mark(&folder).err()).collect()
    }

    /// Whether this folder of a user has the stored file `name`. For the answer, an
    /// empty file is in both of them for a moment. If the server stops then, it is
    /// removed like every unfinished file.
    ///
    /// It writes on the side of the archive, and [`Apart`](crate::Apart) on the side of
    /// the user. A mount that joins several folders can show only this one on both sides.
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
    fn the_folders_with_documents_have_a_marker() {
        let place = tempfile::tempdir().unwrap();
        let at = |name: &str| place.path().join(name);
        let media = MediaStore::open(place.path()).unwrap();
        fs::create_dir_all(at("documents/thumbnails")).unwrap();
        fs::write(at("documents/thumbnails").join(ARCHIVE_MARKER), "old").unwrap();
        let is_of_archive = |name: &str| {
            let folder = SourceFolder::open(&at(name), Path::new("")).unwrap();
            folder.is_of_archive().unwrap()
        };
        let marked = ["documents", "documents/originals", "documents/archive"];
        assert!(!marked.iter().any(|name| is_of_archive(name)));
        for _ in 0..2 {
            assert!(media.mark().is_empty());
            assert!(marked.iter().all(|name| is_of_archive(name)));
            assert!(!media.has_documents());
        }
        let old = fs::read(at("documents/thumbnails").join(ARCHIVE_MARKER));
        assert_eq!(old.unwrap(), b"old");
        assert!(!is_of_archive(""));
        // The folder comes later, with its first file.
        let lock = media.lock(std::time::Duration::ZERO).unwrap();
        lock.store(Folder::Thumbnails, "1.webp", &mut &b"x"[..], None)
            .unwrap();
        assert!(is_of_archive("documents/depaper-thumbnails"));
        assert!(is_of_archive("") && media.has_documents());

        fs::remove_file(at("documents").join(ARCHIVE_MARKER)).unwrap();
        fs::create_dir(at("documents").join(ARCHIVE_MARKER)).unwrap();
        assert!(media.mark().is_empty());
    }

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
