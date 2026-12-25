use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use depaper_storage::{Identity, SourceFolder};
use serde_json::{Value, json};

use super::area::Area;
use crate::random::hexadecimal;

/// A file of a user in the consumption folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderFile {
    pub folder: PathBuf,
    /// The name below the folder. No part of it may be a link.
    pub name: PathBuf,
    /// Which file has this name.
    pub identity: Identity,
}

impl FolderFile {
    pub fn path(&self) -> PathBuf {
        self.folder.join(&self.name)
    }

    /// Whether this file still has the name.
    fn is_there(&self, identity: &Identity) -> io::Result<bool> {
        match self.current() {
            Ok(current) => Ok(current.as_ref() == Some(identity)),
            Err(error) if is_missing(&error) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// The file that has the name now.
    pub(super) fn current(&self) -> io::Result<Option<Identity>> {
        let (folder, name) = SourceFolder::of_file(&self.folder, &self.name)?;
        folder.identity(name)
    }

    /// macOS writes a second file beside this one on a network share, and nobody
    /// needs that one alone.
    fn delete(&self) -> io::Result<()> {
        let (folder, name) = SourceFolder::of_file(&self.folder, &self.name)?;
        folder.delete(name)?;
        let mut companion = OsString::from("._");
        companion.push(name);
        match folder.delete(&companion) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// A file that is not there, or a folder on the way to it.
fn is_missing(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// What a text for a path begins with if the path itself is no text.
const HEXADECIMAL: &str = "hex:";

/// A path as a text for the database. Names on a disk do not have to be in
/// UTF-8.
pub(super) fn to_text(path: &Path) -> String {
    match path.to_str() {
        Some(text) if !text.starts_with(HEXADECIMAL) => text.into(),
        _ => format!("{HEXADECIMAL}{}", hexadecimal(path.as_os_str().as_bytes())),
    }
}

pub(super) fn from_text(text: &str) -> Option<PathBuf> {
    let Some(digits) = text.strip_prefix(HEXADECIMAL) else {
        return Some(text.into());
    };
    let bytes = digits.as_bytes().chunks(2).map(|pair| {
        let pair = str::from_utf8(pair).ok()?;
        u8::from_str_radix(pair, 16).ok()
    });
    let bytes: Option<Vec<_>> = bytes.collect();
    Some(OsString::from_vec(bytes?).into())
}

/// Where the file of an import is. The task record has it in a column that no
/// client sees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// A file in the storage area for imports, which belongs to Depaper.
    Area(String),
    Folder(FolderFile),
}

const AREA: &str = "file";
const FOLDER: &str = "folder";
const NAME: &str = "name";
const IDENTITY: &str = "identity";

impl Place {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Area(name) => json!({ AREA: name }),
            Self::Folder(file) => json!({
                FOLDER: to_text(&file.folder),
                NAME: to_text(&file.name),
                IDENTITY: file.identity.as_str(),
            }),
        }
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        if let Some(name) = value[AREA].as_str() {
            return Some(Self::Area(name.into()));
        }
        Some(Self::Folder(FolderFile {
            folder: from_text(value[FOLDER].as_str()?)?,
            name: from_text(value[NAME].as_str()?)?,
            identity: Identity::from_text(value[IDENTITY].as_str()?),
        }))
    }

    /// Reads the text of a task record.
    pub fn read(text: &str) -> Option<Self> {
        Self::from_json(&serde_json::from_str(text).ok()?)
    }

    pub fn path(&self, area: &Area) -> PathBuf {
        match self {
            Self::Area(name) => area.path(name),
            Self::Folder(file) => file.path(),
        }
    }

    /// Whether the file is still there. In the storage area, no other one can
    /// have its name.
    pub fn is_there(&self, area: &Area, identity: &Identity) -> io::Result<bool> {
        match self {
            Self::Area(name) => match area.open_file(name) {
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
                file => file.map(|_| true),
            },
            Self::Folder(file) => file.is_there(identity),
        }
    }

    /// Deletes the file after its import, unless it is another one now. The
    /// result says whether the name is certainly free for another file. If
    /// nothing is there, perhaps only the network share is away.
    pub fn delete(&self, area: &Area, identity: &Identity) -> io::Result<bool> {
        let file = match self {
            Self::Area(name) => return area.delete(name).map(|()| true),
            Self::Folder(file) => file,
        };
        if file.is_there(identity)? {
            return file.delete().map(|()| true);
        }
        let is_replaced = file.current().is_ok_and(|current| current.is_some());
        if is_replaced {
            let path = depaper_database::escaped(file.path().display());
            tracing::warn!("{path} is another file than the imported one now, so it stays");
        }
        Ok(is_replaced)
    }
}

/// The last part of a name, for people.
pub(super) fn shown_name(name: &Path) -> String {
    let name = name.file_name().unwrap_or(OsStr::new(""));
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn in_folder(folder: &Path, name: &str) -> FolderFile {
        let metadata = fs::symlink_metadata(folder.join(name));
        FolderFile {
            folder: folder.into(),
            name: name.into(),
            identity: metadata.map_or(Identity::default(), |file| Identity::of(&file)),
        }
    }

    #[test]
    fn a_place_survives_the_database() {
        let folder = Path::new("/consume");
        let latin = OsString::from_vec(b"M\xfcller.pdf".into());
        for place in [
            Place::Area("0f".into()),
            Place::Folder(in_folder(folder, "Bills/Müller 1.pdf")),
            Place::Folder(in_folder(folder, "hex:41.pdf")),
            Place::Folder(FolderFile {
                name: latin.into(),
                ..in_folder(folder, "")
            }),
        ] {
            assert_eq!(Place::read(&place.to_json().to_string()), Some(place));
        }
        for text in [
            "{}",
            "no JSON",
            r#"{"folder": "/a", "name": "hex:4", "identity": 1}"#,
        ] {
            assert_eq!(Place::read(text), None);
        }
    }

    #[test]
    fn another_file_with_the_same_name_stays() {
        let folder = tempfile::tempdir().unwrap();
        let area = Area::open(folder.path()).unwrap();
        let path = folder.path().join("a.pdf");
        let companion = folder.path().join("._a.pdf");
        fs::write(&path, "one").unwrap();
        fs::write(&companion, "").unwrap();
        let file = in_folder(folder.path(), "a.pdf");
        let (first, place) = (file.identity.clone(), Place::Folder(file));
        fs::remove_file(&path).unwrap();
        fs::write(&path, "other").unwrap();
        assert!(!place.is_there(&area, &first).unwrap());
        assert!(place.delete(&area, &first).unwrap());
        assert!(path.exists() && companion.exists());

        let now = in_folder(folder.path(), "a.pdf").identity;
        assert!(place.delete(&area, &now).unwrap());
        assert!(!path.exists() && !companion.exists());
        assert!(!place.is_there(&area, &now).unwrap());
        assert!(!place.delete(&area, &now).unwrap());
    }

    #[test]
    fn nothing_is_deleted_behind_a_link() {
        let folder = tempfile::tempdir().unwrap();
        let area = Area::open(folder.path()).unwrap();
        let (consume, other) = (folder.path().join("consume"), folder.path().join("other"));
        for folder in [&consume, &other] {
            fs::create_dir_all(folder.join("sub")).unwrap();
        }
        fs::write(other.join("sub/a.pdf"), "of somebody else").unwrap();
        let mut file = in_folder(&other, "sub/a.pdf");
        file.folder.clone_from(&consume);
        fs::remove_dir(consume.join("sub")).unwrap();
        std::os::unix::fs::symlink("../other/sub", consume.join("sub")).unwrap();
        let (identity, place) = (file.identity.clone(), Place::Folder(file));
        assert!(!place.is_there(&area, &identity).unwrap_or_default());
        let _ = place.delete(&area, &identity);
        assert!(other.join("sub/a.pdf").exists());
    }
}
