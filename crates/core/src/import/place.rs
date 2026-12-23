use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::area::Area;

/// Where the file of an import is. The task record has it in a column that no
/// client sees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// A file in the storage area for imports, which belongs to Depaper.
    Area(String),
    /// A file of a user, for example in the consumption folder.
    Outside(PathBuf),
}

const AREA: &str = "file";
const OUTSIDE: &str = "path";

impl Place {
    pub fn to_json(&self) -> Value {
        match self {
            Self::Area(name) => json!({ AREA: name }),
            // Only paths that are texts become an import.
            Self::Outside(path) => json!({ OUTSIDE: path.to_string_lossy() }),
        }
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let area = value[AREA].as_str().map(|name| Self::Area(name.into()));
        area.or_else(|| Some(Self::Outside(value[OUTSIDE].as_str()?.into())))
    }

    /// Reads the text of a task record.
    pub fn read(text: &str) -> Option<Self> {
        Self::from_json(&serde_json::from_str(text).ok()?)
    }

    pub fn path(&self, area: &Area) -> PathBuf {
        match self {
            Self::Area(name) => area.path(name),
            Self::Outside(path) => path.clone(),
        }
    }

    /// Whether the file is still there. In the storage area, no other one can
    /// have its name.
    pub fn is_there(&self, area: &Area, identity: &Identity) -> io::Result<bool> {
        let is_there = match self {
            Self::Area(name) => area.open_file(name).map(|_| true),
            Self::Outside(path) => {
                fs::symlink_metadata(path).map(|file| Identity::of(&file) == *identity)
            }
        };
        match is_there {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            is_there => is_there,
        }
    }

    /// Deletes the file after its import, unless it is another one now. macOS
    /// writes a second file beside it on a network share, and nobody needs that
    /// one alone.
    pub fn delete(&self, area: &Area, identity: &Identity) -> io::Result<()> {
        let path = match self {
            Self::Area(name) => return area.delete(name),
            Self::Outside(path) => path,
        };
        if self.is_there(area, identity)? {
            fs::remove_file(path)?;
        } else if fs::exists(path)? {
            let path = depaper_database::escaped(path.display());
            tracing::warn!("{path} is another file than the imported one now, so it stays");
            return Ok(());
        }
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return Ok(());
        };
        let mut companion = std::ffi::OsString::from("._");
        companion.push(name);
        match fs::remove_file(folder.join(companion)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

/// Tells whether a file of a user is still the one that was imported. A user
/// can put another one with the same name there at any time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Identity(String);

impl Identity {
    /// The number of the device is not in it, because it can be another one
    /// after a restart.
    pub fn of(file: &Metadata) -> Self {
        let (size, number) = (file.size(), file.ino());
        let (seconds, nanoseconds) = (file.mtime(), file.mtime_nsec());
        Self(format!("{number}-{size}-{seconds}.{nanoseconds:09}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn from_text(text: &str) -> Self {
        Self(text.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_survives_the_database() {
        for place in [
            Place::Area("0f".into()),
            Place::Outside("/consume/Müller 1.pdf".into()),
        ] {
            assert_eq!(Place::read(&place.to_json().to_string()), Some(place));
        }
        assert_eq!(Place::read("{}"), None);
        assert_eq!(Place::read("no JSON"), None);
    }

    #[test]
    fn another_file_with_the_same_name_stays() {
        let folder = tempfile::tempdir().unwrap();
        let area = Area::open(folder.path()).unwrap();
        let path = folder.path().join("a.pdf");
        let companion = folder.path().join("._a.pdf");
        let place = Place::Outside(path.clone());
        fs::write(&path, "one").unwrap();
        fs::write(&companion, "").unwrap();
        let first = Identity::of(&fs::symlink_metadata(&path).unwrap());
        fs::remove_file(&path).unwrap();
        fs::write(&path, "other").unwrap();
        assert!(!place.is_there(&area, &first).unwrap());
        place.delete(&area, &first).unwrap();
        assert!(path.exists() && companion.exists());

        let now = Identity::of(&fs::symlink_metadata(&path).unwrap());
        let now = Identity::from_text(now.as_str());
        place.delete(&area, &now).unwrap();
        assert!(!path.exists() && !companion.exists());
        assert!(!place.is_there(&area, &now).unwrap());
        place.delete(&area, &now).unwrap();
    }
}
