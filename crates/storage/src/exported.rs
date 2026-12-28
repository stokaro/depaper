//! Reads the files of an export, and looks whether they can get their places.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::place::Place;
use crate::write::refuse_temporary;
use crate::{Error, Folder, MediaStore};

/// The folder with an export. It can come from a stranger, so no name leads out of it, also not
/// through a link.
#[derive(Clone, Debug)]
pub struct ExportSource {
    root: PathBuf,
}

/// An open file of an export.
#[derive(Debug)]
pub struct ExportedContent {
    pub file: File,
    pub modified: Option<SystemTime>,
    /// In bytes.
    pub size: u64,
}

impl ExportSource {
    pub fn new(root: &Path) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn open(&self, name: &str) -> Result<ExportedContent, Error> {
        let file = Place::new(&self.root, name)?.open_file()?;
        let metadata = file.metadata();
        let metadata = metadata.map_err(|source| Error::at(self.root.join(name), source))?;
        Ok(ExportedContent {
            file,
            modified: metadata.modified().ok(),
            size: metadata.len(),
        })
    }
}

impl MediaStore {
    /// Whether a new file can get this name: the name stays in the folder, and nothing is there.
    ///
    /// # Errors
    ///
    /// [`Error::AlreadyExists`] if something is there, also a broken link.
    pub fn check_free(&self, folder: Folder, name: &str) -> Result<(), Error> {
        let root = self.folder(folder);
        let place = Place::new(&root, name)?;
        refuse_temporary(&place)?;
        match place.open_folder() {
            Ok(open) if place.exists(&open)? => Err(Error::AlreadyExists { path: place.path() }),
            // The first file creates the folder.
            Ok(_) | Err(Error::Missing { .. }) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn no_name_leads_out_of_an_export() {
        let place = tempfile::tempdir().unwrap();
        let export = place.path().join("export");
        fs::create_dir(&export).unwrap();
        fs::write(place.path().join("secret"), "secret").unwrap();
        fs::write(export.join("file"), "content").unwrap();
        symlink("../secret", export.join("link")).unwrap();
        symlink("..", export.join("folder")).unwrap();
        let source = ExportSource::new(&export);
        assert!(source.open("file").is_ok());
        let secret = place.path().join("secret");
        let absolute = secret.to_str().unwrap();
        for name in [
            "../secret",
            absolute,
            "link",
            "folder/secret",
            "",
            "missing",
        ] {
            assert!(source.open(name).is_err(), "{name}");
        }
    }

    #[test]
    fn a_name_is_free_only_if_nothing_is_there() {
        let place = tempfile::tempdir().unwrap();
        let media = MediaStore::open(place.path()).unwrap();
        let folder = media.folder(Folder::Originals);
        fs::create_dir(folder.join("2024")).unwrap();
        fs::write(folder.join("2024/a.pdf"), "a").unwrap();
        symlink("nothing", folder.join("link.pdf")).unwrap();
        symlink("/tmp", folder.join("elsewhere")).unwrap();
        let check = |name| media.check_free(Folder::Originals, name);
        for name in ["b.pdf", "2024/b.pdf", "2025/01/a.pdf"] {
            assert!(check(name).is_ok(), "{name}");
        }
        for name in ["2024/a.pdf", "2024", "link.pdf"] {
            assert!(
                matches!(check(name), Err(Error::AlreadyExists { .. })),
                "{name}"
            );
        }
        for name in ["../../x.pdf", "/etc/x.pdf", "elsewhere/x.pdf"] {
            let error = check(name).unwrap_err();
            assert!(
                !matches!(error, Error::AlreadyExists { .. }),
                "{name} {error}"
            );
        }
    }
}
