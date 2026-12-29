use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Seek};
use std::path::{Path, PathBuf};

use crate::checksum::{CopyError, copy};
use crate::marker::ARCHIVE_MARKER;
use crate::place::Place;
use crate::{Error, Identity, StoredFile};

/// A complete file in the memory.
pub struct LoadedFile {
    pub content: Vec<u8>,
    pub metadata: Metadata,
    pub sha256: String,
}

/// The folders of the media folder. Each has its own names, and a name never
/// leads out of its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Folder {
    Originals,
    ArchiveFiles,
    /// The thumbnails that Depaper makes. paperless-ngx v3.6.3 names its
    /// thumbnails after the number of the document and replaces what is there.
    /// After a way back, it gives numbers of Depaper to other documents. So the
    /// two programs never write into one folder.
    Thumbnails,
    /// The thumbnails of paperless-ngx. Depaper only reads them, and deletes the
    /// one of a document that goes for good.
    OldThumbnails,
    ShareLinkBundles,
    /// The unmodified input of a split import. Only its sender and
    /// administrators can retrieve it through the source task.
    ScanSources,
    Logo,
}

impl Folder {
    pub const ALL: [Self; 7] = [
        Self::Originals,
        Self::ArchiveFiles,
        Self::Thumbnails,
        Self::OldThumbnails,
        Self::ShareLinkBundles,
        Self::ScanSources,
        Self::Logo,
    ];

    /// Its place below the media folder.
    pub fn path(self) -> &'static str {
        match self {
            Self::Originals => "documents/originals",
            Self::ArchiveFiles => "documents/archive",
            Self::Thumbnails => "documents/depaper-thumbnails",
            Self::OldThumbnails => "documents/thumbnails",
            Self::ShareLinkBundles => "documents/share_link_bundles",
            Self::ScanSources => "documents/depaper-scans",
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
    /// originals and archive files in it. It changes nothing else: the folder for
    /// the thumbnails of Depaper comes with its first file.
    pub fn open(root: &Path) -> Result<Self, Error> {
        let store = Self::find(root)?;
        for folder in [Folder::Originals, Folder::ArchiveFiles] {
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

    /// Whether anything is in the folders of the documents. The place of a
    /// volume that is not mounted has nothing.
    pub fn has_documents(&self) -> bool {
        let folders = [
            Folder::Originals,
            Folder::ArchiveFiles,
            Folder::Thumbnails,
            Folder::OldThumbnails,
        ];
        folders.into_iter().any(|folder| {
            let entries = fs::read_dir(self.folder(folder));
            let mut names = entries
                .into_iter()
                .flatten()
                .map(|entry| entry.map(|entry| entry.file_name()));
            names.any(|name| name.is_ok_and(|name| name != ARCHIVE_MARKER))
        })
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

    /// What the file at this place is, without a look at its content. This is
    /// one question to the file system, so it is cheap for many files on a
    /// network disk. The path can lead over a link, so use it only to recognize
    /// a file, and never to read one.
    pub fn identity(&self, folder: Folder, name: &str) -> Option<Identity> {
        let folder = self.folder(folder);
        let path = Place::new(&folder, name).ok()?.path();
        let metadata = fs::symlink_metadata(path).ok()?;
        metadata.is_file().then(|| Identity::of(&metadata))
    }

    /// Reads the whole file, and says which one it is and what it contains.
    pub fn read_identity(&self, folder: Folder, name: &str) -> Result<(Identity, String), Error> {
        let failed = |source| Error::at(self.folder(folder).join(name), source);
        let mut file = self.open_file(folder, name)?;
        // A change while it is read gives it another identity.
        let identity = Identity::of(&file.metadata().map_err(failed)?);
        let content = copy(&mut file, &mut io::sink());
        let content = content.map_err(|(CopyError::Read(e) | CopyError::Write(e))| failed(e))?;
        Ok((identity, content.sha256))
    }

    /// Checks the content of a large file and returns the same open handle for streaming.
    pub fn open_verified(&self, folder: Folder, name: &str, expected: &str) -> Result<File, Error> {
        let failed = |source| Error::at(self.folder(folder).join(name), source);
        let mut file = self.open_file(folder, name)?;
        let identity = Identity::of(&file.metadata().map_err(failed)?);
        let read = copy(&mut file, &mut io::sink());
        let content = read.map_err(|(CopyError::Read(e) | CopyError::Write(e))| failed(e))?;
        if Identity::of(&file.metadata().map_err(failed)?) != identity {
            return Err(self.changed(folder, name));
        }
        if content.sha256 != expected {
            return Err(Error::ChecksumMismatch {
                path: self.folder(folder).join(name),
                expected: expected.into(),
                found: content.sha256,
            });
        }
        file.rewind().map_err(failed)?;
        Ok(file)
    }

    /// Reads a small file into the memory. Another program can write over it
    /// later, and nobody gets half of the one and half of the other.
    pub fn load(&self, folder: Folder, name: &str) -> Result<LoadedFile, Error> {
        let failed = |source| Error::at(self.folder(folder).join(name), source);
        let mut file = self.open_file(folder, name)?;
        let metadata = file.metadata().map_err(failed)?;
        let mut content = Vec::new();
        let read = copy(&mut file, &mut content);
        let read = read.map_err(|(CopyError::Read(e) | CopyError::Write(e))| failed(e))?;
        let after = file.metadata().map_err(failed)?;
        if Identity::of(&after) != Identity::of(&metadata) {
            return Err(self.changed(folder, name));
        }
        Ok(LoadedFile {
            content,
            metadata,
            sha256: read.sha256,
        })
    }

    /// The error for a file that another program writes at this moment.
    pub fn changed(&self, folder: Folder, name: &str) -> Error {
        Error::Io {
            path: self.folder(folder).join(name),
            source: io::Error::other("the file changed while Depaper read it"),
        }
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

    /// The result says whether the folder is new.
    pub(crate) fn create(&self, folder: Folder) -> Result<bool, Error> {
        let mut path = self.root.clone();
        let mut is_new = false;
        for part in folder.path().split('/') {
            let parent = path.clone();
            path.push(part);
            if path.is_dir() {
                continue;
            }
            match fs::create_dir(&path) {
                Ok(()) => is_new = true,
                // Another process was faster.
                Err(_) if path.is_dir() => {}
                Err(source) => return Err(Error::at(path, source)),
            }
            File::open(&parent)
                .and_then(|parent| parent.sync_all())
                .map_err(|source| Error::at(parent, source))?;
        }
        Ok(is_new)
    }
}
