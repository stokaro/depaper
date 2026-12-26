use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use depaper_storage::{Identity, SourceFolder};
use serde_json::{Value, json};
use tokio::time::timeout;

use super::area::Area;
use super::blocking;
use crate::random::hexadecimal;

/// A file of a user in the consumption folder.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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

    /// The file after it has got this name in the same folder.
    pub(super) fn renamed(&self, name: &OsStr) -> Self {
        Self {
            folder: self.folder.clone(),
            name: self.name.with_file_name(name),
            identity: self.identity.only_size(),
        }
    }

    /// Whether this file still has the name.
    pub(super) fn is_there(&self, identity: &Identity) -> io::Result<bool> {
        match self.current() {
            Ok(current) => Ok(current.as_ref() == Some(identity)),
            Err(error) if is_missing(&error) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// The file that has the name now.
    pub(super) fn current(&self) -> io::Result<Option<Identity>> {
        let (folder, name) = SourceFolder::of_file(&self.folder, &self.name)?;
        folder.identity_now(name)
    }
}

/// A file that is not there, or a folder on the way to it.
pub(super) fn is_missing(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// How long somebody waits for an answer from the folder of a user.
const LONGEST_LOOK: Duration = Duration::from_secs(5);

/// Looks into folders that can be shares that hang. Only one look at a time waits for
/// each folder, so they do not take all threads.
#[derive(Default)]
pub(super) struct Looks(Arc<Mutex<HashSet<PathBuf>>>);

impl Looks {
    /// Whether the file still has its name. Without an answer, nobody knows it now.
    pub async fn find(&self, file: &FolderFile) -> Option<bool> {
        let (running, file) = (Arc::clone(&self.0), file.clone());
        if !running.lock().ok()?.insert(file.folder.clone()) {
            return None;
        }
        let look = blocking(move || {
            let is_there = file.is_there(&file.identity);
            if let Ok(mut running) = running.lock() {
                running.remove(&file.folder);
            }
            is_there
        });
        timeout(LONGEST_LOOK, look).await.ok()?.ok()
    }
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

/// What the text of each file in this folder begins with.
pub(super) fn in_folder(folder: &Path) -> String {
    let text = json!({ FOLDER: to_text(folder) }).to_string();
    // Another folder can have a longer name.
    format!("{},", text.strip_suffix('}').unwrap_or(&text))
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
            let text = place.to_json().to_string();
            assert_eq!(
                text.starts_with(&super::in_folder(folder)),
                place != Place::Area("0f".into())
            );
            assert!(!text.starts_with(&super::in_folder(Path::new("/cons"))));
            assert_eq!(Place::read(&text), Some(place));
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
    fn nothing_is_found_behind_a_link() {
        let folder = tempfile::tempdir().unwrap();
        let (consume, other) = (folder.path().join("consume"), folder.path().join("other"));
        for folder in [&consume, &other] {
            fs::create_dir_all(folder.join("sub")).unwrap();
        }
        fs::write(other.join("sub/a.pdf"), "of somebody else").unwrap();
        let mut file = in_folder(&other, "sub/a.pdf");
        file.folder.clone_from(&consume);
        fs::remove_dir(consume.join("sub")).unwrap();
        std::os::unix::fs::symlink("../other/sub", consume.join("sub")).unwrap();
        assert!(!file.is_there(&file.identity).unwrap_or_default());
    }
}
