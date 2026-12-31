//! Evidence about drafts in a single export. These checks only read the
//! directory. Finding a name there cannot make it a candidate for publication.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::Error;
use crate::place::Place;

#[derive(Debug, Default)]
pub(super) struct Drafts(BTreeMap<PathBuf, State>);

#[derive(Debug)]
enum State {
    // Includes scratch lists which are never sealed for publication.
    Writing(File),
    Sealed(Metadata),
}

fn same(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev() && a.ino() == b.ino() && b.is_file() && b.nlink() == 1
}

fn unchanged(a: &Metadata, b: &Metadata, moved: bool) -> bool {
    same(a, b)
        && a.len() == b.len()
        && a.mtime() == b.mtime()
        && a.mtime_nsec() == b.mtime_nsec()
        && (moved || (a.ctime() == b.ctime() && a.ctime_nsec() == b.ctime_nsec()))
}

fn unexpected(path: &Path) -> Error {
    Error::AlreadyExists {
        path: path.to_owned(),
    }
}

impl Drafts {
    pub(super) fn begin(&mut self, path: &Path, file: &File) -> Result<(), Error> {
        let own = file.try_clone().map_err(|e| Error::at(path, e))?;
        self.0.insert(path.into(), State::Writing(own));
        Ok(())
    }

    pub(super) fn seal(&mut self, path: &Path, file: &File) -> Result<(), Error> {
        let info = file.metadata().map_err(|e| Error::at(path, e))?;
        let Some(State::Writing(own)) = self.0.get(path) else {
            return Err(unexpected(path));
        };
        if !same(&own.metadata().map_err(|e| Error::at(path, e))?, &info) {
            return Err(unexpected(path));
        }
        self.0.insert(path.into(), State::Sealed(info));
        self.verify(path)
    }

    pub(super) fn verify(&self, path: &Path) -> Result<(), Error> {
        let here = fs::symlink_metadata(path).map_err(|e| Error::at(path, e))?;
        if let Some(State::Sealed(old)) = self.0.get(path)
            && unchanged(old, &here, false)
        {
            return Ok(());
        }
        Err(unexpected(path))
    }

    pub(super) fn staged(&mut self, source: &Path, path: &Path) -> Result<(), Error> {
        // Renaming updates the change time. Check everything else first.
        let here = fs::symlink_metadata(path).map_err(|e| Error::at(path, e))?;
        if let Some(State::Sealed(old)) = self.0.get(source)
            && unchanged(old, &here, true)
        {
            self.0.remove(source);
            self.0.insert(path.into(), State::Sealed(here));
            return Ok(());
        }
        Err(unexpected(path))
    }

    pub(super) fn waiting(&self, root: &Path) -> Result<Vec<(PathBuf, String)>, Error> {
        let mut files = Vec::new();
        for path in self.0.keys() {
            if let Ok(relative) = path.strip_prefix(root) {
                let name = relative.to_str().ok_or_else(|| unexpected(path))?;
                if !fs::symlink_metadata(root).is_ok_and(|info| info.is_dir()) {
                    return Err(unexpected(root));
                }
                Place::new(root, name)?.open_file()?;
                self.verify(path)?;
                files.push((path.clone(), name.into()));
            }
        }
        Ok(files)
    }

    pub(super) fn known_contents(&self, root: &Path, directory: &File) -> bool {
        let Ok(own) = directory.metadata() else {
            return false;
        };
        let Ok(here) = fs::symlink_metadata(root) else {
            return false;
        };
        if !here.is_dir() || here.dev() != own.dev() || here.ino() != own.ino() {
            return false;
        }
        let mut parents = BTreeSet::new();
        for path in self.0.keys() {
            parents.extend(path.ancestors().skip(1).take_while(|p| *p != root));
        }
        let mut folders = vec![root.to_owned()];
        while let Some(folder) = folders.pop() {
            let Ok(entries) = fs::read_dir(folder) else {
                return false;
            };
            for entry in entries {
                let Ok(entry) = entry else { return false };
                let path = entry.path();
                let Ok(info) = fs::symlink_metadata(&path) else {
                    return false;
                };
                if info.is_dir() && parents.contains(path.as_path()) && info.dev() == own.dev() {
                    folders.push(path);
                    continue;
                }
                match self.0.get(&path) {
                    Some(State::Writing(file))
                        if file.metadata().is_ok_and(|a| same(&a, &info)) =>
                    {
                        ()
                    }
                    Some(State::Sealed(old)) if unchanged(old, &info, false) => (),
                    _ => return false,
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;

    #[test]
    fn only_a_file_registered_for_this_run_can_be_ready() {
        let root = tempdir().unwrap();
        let file = root.path().join("0");
        let other = root.path().join("1");
        let directory = File::open(root.path()).unwrap();
        let own = File::create_new(&file).unwrap();
        let foreign = File::create_new(&other).unwrap();
        let mut files = Drafts::default();
        files.begin(&file, &own).unwrap();
        assert!(!files.known_contents(root.path(), &directory));
        assert!(files.seal(&file, &foreign).is_err());
        assert!(files.seal(&other, &foreign).is_err());
        files.seal(&file, &own).unwrap();
        assert!(files.verify(&file).is_ok());
        assert!(files.verify(&other).is_err());
        fs::remove_file(other).unwrap();
        assert!(files.known_contents(root.path(), &directory));
        fs::write(&file, b"changed").unwrap();
        assert!(files.verify(&file).is_err());
        assert!(!files.known_contents(root.path(), &directory));
        assert_eq!(fs::read(file).unwrap(), b"changed");
    }

    #[test]
    fn a_list_may_grow_but_a_substitute_or_an_extra_link_is_unknown() {
        let root = tempdir().unwrap();
        let file = root.path().join("0");
        let directory = File::open(root.path()).unwrap();
        let mut own = File::create_new(&file).unwrap();
        let mut files = Drafts::default();
        files.begin(&file, &own).unwrap();
        own.write_all(b"one").unwrap();
        assert!(files.known_contents(root.path(), &directory));
        assert!(files.verify(&file).is_err());
        let elsewhere = tempdir().unwrap();
        let saved = elsewhere.path().join("saved");
        fs::hard_link(&file, &saved).unwrap();
        assert!(!files.known_contents(root.path(), &directory));
        fs::remove_file(&file).unwrap();
        symlink(&saved, &file).unwrap();
        assert!(!files.known_contents(root.path(), &directory));
        fs::remove_file(&file).unwrap();
        fs::write(file, b"one").unwrap();
        assert!(!files.known_contents(root.path(), &directory));
    }

    #[test]
    fn unknown_entries_are_neither_staged_nor_suitable_for_cleanup() {
        let root = tempdir().unwrap();
        let directory = File::open(root.path()).unwrap();
        let waiting = root.path().join("waiting");
        let mut files = Drafts::default();
        let original = root.path().join("0");
        let own = File::create_new(&original).unwrap();
        files.begin(&original, &own).unwrap();
        files.seal(&original, &own).unwrap();
        fs::create_dir_all(waiting.join("one")).unwrap();
        let path = waiting.join("one/report");
        fs::rename(&original, &path).unwrap();
        files.staged(&original, &path).unwrap();
        assert!(files.known_contents(root.path(), &directory));
        let other = waiting.join("outside");
        fs::write(&other, b"private").unwrap();
        let planned = files.waiting(&waiting).unwrap();
        assert_eq!(planned, vec![(path.clone(), "one/report".to_string())]);
        assert!(!files.known_contents(root.path(), &directory));
        fs::remove_file(&other).unwrap();
        let moved = tempdir().unwrap();
        fs::rename(waiting.join("one"), moved.path().join("one")).unwrap();
        symlink(moved.path().join("one"), waiting.join("one")).unwrap();
        assert!(files.waiting(&waiting).is_err());
        assert!(!files.known_contents(root.path(), &directory));
    }
}
