//! Media folders for the tests, on the file system of `TMPDIR`.

#![allow(dead_code, reason = "not every test file needs all of it")]

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use depaper_storage::{Error, Folder, MediaStore};
use tempfile::TempDir;

pub struct TestMedia {
    pub store: MediaStore,
    pub root: PathBuf,
    /// It holds the media folder `media` and everything that is outside.
    pub directory: TempDir,
}

impl TestMedia {
    pub fn new() -> Self {
        Self::new_in(&std::env::temp_dir())
    }

    pub fn new_in(parent: &Path) -> Self {
        let directory = tempfile::tempdir_in(parent).unwrap();
        let root = directory.path().join("media");
        fs::create_dir(&root).unwrap();
        let store = MediaStore::open(&root).unwrap();
        Self {
            store,
            root,
            directory,
        }
    }

    /// The path of a file, also of one that is not there.
    pub fn path(&self, folder: Folder, name: &str) -> PathBuf {
        self.store.folder(folder).join(name)
    }

    /// Writes a file as another program does it.
    pub fn put(&self, folder: Folder, name: &str, content: &[u8]) -> PathBuf {
        let path = self.path(folder, name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    pub fn read(&self, folder: Folder, name: &str) -> Result<Vec<u8>, Error> {
        let mut content = Vec::new();
        self.store
            .open_file(folder, name)?
            .read_to_end(&mut content)
            .unwrap();
        Ok(content)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    inode: u64,
    modified: SystemTime,
    content: Option<Vec<u8>>,
}

/// Everything below a folder, with the content of the files. The access time
/// is left out, because reading may change it.
pub fn tree(folder: &Path) -> BTreeMap<PathBuf, Entry> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            if metadata.is_dir() {
                waiting.push(path.clone());
            }
            let entry = Entry {
                inode: metadata.ino(),
                modified: metadata.modified().unwrap(),
                content: metadata.is_file().then(|| fs::read(&path).unwrap()),
            };
            found.insert(path.strip_prefix(folder).unwrap().into(), entry);
        }
    }
    found
}

/// A tree without the numbers and times of its entries.
pub fn content(tree: BTreeMap<PathBuf, Entry>) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    tree.into_iter()
        .map(|(path, entry)| (path, entry.content))
        .collect()
}

/// The relative paths of everything below a folder.
pub fn names(folder: &Path) -> Vec<String> {
    tree(folder)
        .keys()
        .map(|path| path.to_str().unwrap().into())
        .collect()
}

/// The variable with the media folder for a test that is another process.
pub const CHILD: &str = "DEPAPER_STORAGE_TEST_CHILD";

/// Starts one test of the current test program as a process of its own.
pub fn child(test: &str, root: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([test, "--exact", "--nocapture"])
        .env(CHILD, root);
    command
}
