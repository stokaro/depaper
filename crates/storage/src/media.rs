use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::checksum::{CopyError, copy};
use crate::place::Place;
use crate::{Error, StoredFile};

/// The folders of the media folder. Each has its own names, and a name never
/// leads out of its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    Originals,
    ArchiveFiles,
    Thumbnails,
    ShareLinkBundles,
    Logo,
}

impl Folder {
    pub(crate) const ALL: [Self; 5] = [
        Self::Originals,
        Self::ArchiveFiles,
        Self::Thumbnails,
        Self::ShareLinkBundles,
        Self::Logo,
    ];

    fn path(self) -> &'static str {
        match self {
            Self::Originals => "documents/originals",
            Self::ArchiveFiles => "documents/archive",
            Self::Thumbnails => "documents/thumbnails",
            Self::ShareLinkBundles => "documents/share_link_bundles",
            Self::Logo => "logo",
        }
    }
}

/// Reads the files of the documents.
#[derive(Clone, Debug)]
pub struct MediaStore {
    root: PathBuf,
}

impl MediaStore {
    /// Uses an existing media folder and creates the missing folders for
    /// documents in it. It changes nothing else.
    pub fn open(root: &Path) -> Result<Self, Error> {
        let store = Self::find(root)?;
        for folder in [Folder::Originals, Folder::ArchiveFiles, Folder::Thumbnails] {
            store.create(folder)?;
        }
        Ok(store)
    }

    /// Uses an existing media folder, and changes nothing in it.
    ///
    /// The media folder itself is never created: a missing one is usually a
    /// disk that is not mounted.
    pub fn find(root: &Path) -> Result<Self, Error> {
        let missing = || Error::MediaRootMissing { path: root.into() };
        let root = std::path::absolute(root).map_err(|_| missing())?;
        match fs::metadata(&root) {
            Ok(metadata) if metadata.is_dir() => {}
            Err(source) if source.kind() == ErrorKind::PermissionDenied => {
                return Err(Error::at(root, source));
            }
            _ => return Err(missing()),
        }
        Ok(Self { root })
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub fn folder(&self, folder: Folder) -> PathBuf {
        self.root.join(folder.path())
    }

    /// Opens a file for reading by its name in the database.
    pub fn open_file(&self, folder: Folder, name: &str) -> Result<File, Error> {
        Place::new(&self.folder(folder), name)?.open_file()
    }

    /// Calculates the checksum of the file on disk. It reads the whole file.
    pub fn checksum(&self, folder: Folder, name: &str) -> Result<StoredFile, Error> {
        let mut file = self.open_file(folder, name)?;
        copy(&mut file, &mut io::sink()).map_err(|error| match error {
            CopyError::Read(source) | CopyError::Write(source) => {
                Error::at(self.folder(folder).join(name), source)
            }
        })
    }

    /// Compares the file on disk with the SHA-256 checksum in the database.
    pub fn verify(&self, folder: Folder, name: &str, expected: &str) -> Result<(), Error> {
        let found = self.checksum(folder, name)?.sha256;
        if found == expected {
            return Ok(());
        }
        Err(Error::ChecksumMismatch {
            path: self.folder(folder).join(name),
            expected: expected.into(),
            found,
        })
    }

    pub(crate) fn create(&self, folder: Folder) -> Result<(), Error> {
        let mut path = self.root.clone();
        for part in folder.path().split('/') {
            let parent = path.clone();
            path.push(part);
            if path.is_dir() {
                continue;
            }
            match fs::create_dir(&path) {
                Ok(()) => {}
                // Another process was faster.
                Err(_) if path.is_dir() => {}
                Err(source) => return Err(Error::at(path, source)),
            }
            File::open(&parent)
                .and_then(|parent| parent.sync_all())
                .map_err(|source| Error::at(parent, source))?;
        }
        Ok(())
    }
}
