//! The folder with the index of an archive. The file `current` names the index
//! that counts. A new one is made beside it and takes its place in one step, so
//! a search never meets an index that is only half there.

use std::fs::{self, File, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{Error, Index, Language};

const CURRENT: &str = "current";
const LOCK: &str = "folder.lock";
/// The end of the name of the file that a process locks while it fills a new
/// index.
const FILLING: &str = ".lock";
/// The end of the name of an index that somebody removes.
const OLD: &str = ".old";

#[derive(Clone, Debug)]
pub struct Folder {
    path: PathBuf,
    language: Option<Language>,
    archive: String,
}

/// A new index that does not count yet. Dropping it removes its files.
pub struct NewIndex {
    pub index: Index,
    folder: Folder,
    files: NewFiles,
}

struct NewFiles {
    index: PathBuf,
    filling: PathBuf,
    /// The lock ends with the file.
    _lock: File,
    is_published: bool,
}

/// Nobody hears about a problem here. If a file stays, for example after a hard
/// kill, `Folder::remove_others` finds it.
impl Drop for NewFiles {
    fn drop(&mut self) {
        if !self.is_published {
            let _ = fs::remove_dir_all(&self.index);
        }
        let _ = fs::remove_file(&self.filling);
    }
}

impl Folder {
    /// `archive` says whose documents the index has. An index of another
    /// archive or language is outdated.
    pub fn new(path: PathBuf, language: Option<Language>, archive: String) -> Self {
        Self {
            path,
            language,
            archive,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The name of the index that counts, if there is one.
    pub fn current(&self) -> Option<String> {
        let name = fs::read_to_string(self.path.join(CURRENT)).ok()?;
        let is_name = name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
        (is_name && !name.is_empty() && self.path.join(&name).is_dir()).then_some(name)
    }

    pub fn open(&self) -> Result<Index, Error> {
        let name = self.current().ok_or(Error::Missing)?;
        Index::open(&self.path.join(name), self.language, &self.archive)
    }

    /// Makes an empty index beside the current one.
    pub fn begin(&self) -> Result<NewIndex, Error> {
        fs::create_dir_all(&self.path)?;
        let _lock = self.lock()?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let mut number = now.unwrap_or_default().as_micros();
        while self.path.join(name(number)).exists() {
            number += 1;
        }
        let path = self.path.join(name(number));
        let filling = self.path.join(name(number) + FILLING);
        let lock = File::create(&filling)?;
        lock.lock()?;
        let files = NewFiles {
            index: path.clone(),
            filling,
            _lock: lock,
            is_published: false,
        };
        fs::create_dir(&path)?;
        Ok(NewIndex {
            index: Index::create(&path, self.language, &self.archive)?,
            folder: self.clone(),
            files,
        })
    }

    /// Deletes all indexes that do not count, except the ones that a process
    /// still fills.
    pub fn remove_others(&self) -> Result<(), Error> {
        let _lock = self.lock()?;
        let current = self.current();
        // The loop gives folders other names, so it needs the whole list first.
        let entries: Vec<_> = fs::read_dir(&self.path)?.collect::<Result<_, _>>()?;
        for entry in entries {
            let Ok(file) = entry.file_name().into_string() else {
                continue;
            };
            let name = file.strip_suffix(FILLING).unwrap_or(&file);
            let is_index = name.starts_with(PREFIX);
            if !is_index || current.as_deref() == Some(&file) || self.is_filling(name)? {
                continue;
            }
            if !entry.file_type()?.is_dir() {
                fs::remove_file(entry.path())?;
                continue;
            }
            // A server can still work in this index. With another name, it
            // finds no folder for new files, and the folder gets empty.
            let mut old = entry.path();
            if !file.ends_with(OLD) {
                old = self.path.join(format!("{file}{OLD}"));
                fs::rename(entry.path(), &old)?;
            }
            remove(&old)?;
        }
        Ok(())
    }

    fn is_filling(&self, name: &str) -> io::Result<bool> {
        let file = match File::open(self.path.join(name.to_owned() + FILLING)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            file => file?,
        };
        match file.try_lock() {
            Ok(()) => Ok(false),
            Err(TryLockError::WouldBlock) => Ok(true),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    /// Only one process at a time adds, replaces or removes an index. Nobody
    /// holds this lock for long.
    fn lock(&self) -> io::Result<File> {
        let file = File::create(self.path.join(LOCK))?;
        file.lock()?;
        Ok(file)
    }
}

/// A file that somebody began to create under the old name of the folder can
/// still appear in it.
fn remove(folder: &Path) -> io::Result<()> {
    for _ in 0..10 {
        match fs::remove_dir_all(folder) {
            Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {}
            result => return result,
        }
    }
    fs::remove_dir_all(folder)
}

const PREFIX: &str = "index-";

fn name(number: u128) -> String {
    format!("{PREFIX}{number}")
}

impl NewIndex {
    /// Makes this index the one that counts. It keeps working for its caller.
    pub fn publish(mut self) -> Result<Index, Error> {
        let folder = &self.folder.path;
        let _lock = self.folder.lock()?;
        let new = folder.join("current.new");
        let mut file = File::create(&new)?;
        file.write_all(self.index.name().as_bytes())?;
        file.sync_all()?;
        fs::rename(&new, folder.join(CURRENT))?;
        self.files.is_published = true;
        File::open(folder)?.sync_all()?;
        Ok(self.index)
    }
}
