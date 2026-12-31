//! What one export knows about its own unfinished files. A name in the folder for work
//! proves nothing: only a file that this run has written gets a name in the target, and only
//! such a file is removed.
//!
//! The number and the times of a file answer this at once. Some disks change them without a
//! change of the content, for example those of memory sticks and network shares. Then the
//! checksum decides, so that a backup there does not fail for no reason.

use std::collections::BTreeMap;
use std::fs::{File, Metadata};
use std::io::{self, Seek};
use std::os::fd::AsFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rustix::fs::{AtFlags, CWD, Dir, Mode, OFlags, openat, renameat, unlinkat};

use crate::checksum::{CopyError, copy};
use crate::place::{OPEN_FILE, OPEN_FOLDER, Place};
use crate::{Error, StoredFile};

#[derive(Debug, Default)]
pub(super) struct Drafts(Mutex<BTreeMap<PathBuf, State>>);

#[derive(Debug)]
enum State {
    /// Somebody writes into it. The open file keeps its number.
    Writing(File),
    Sealed(Sealed),
}

#[derive(Clone, Debug)]
struct Sealed {
    look: Look,
    /// Without it, the look has to be the same.
    content: Option<StoredFile>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Look {
    device: u64,
    number: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl Look {
    /// Nothing for a folder, a link, a pipe, or a file with a second name: somebody else
    /// could change it there after the export.
    fn of(file: &Metadata) -> Option<Self> {
        (file.is_file() && file.nlink() <= 1).then(|| Self {
            device: file.dev(),
            number: file.ino(),
            size: file.len(),
            modified: (file.mtime(), file.mtime_nsec()),
            changed: (file.ctime(), file.ctime_nsec()),
        })
    }

    fn is_file_of(&self, other: &Self) -> bool {
        (self.device, self.number) == (other.device, other.number)
    }

    /// A new name changes the last of the times.
    fn is_same(&self, now: &Self, is_renamed: bool) -> bool {
        self == now
            || is_renamed
                && *self
                    == Self {
                        changed: self.changed,
                        ..now.clone()
                    }
    }
}

fn read(file: &mut File) -> io::Result<StoredFile> {
    file.rewind()?;
    copy(file, &mut io::sink())
        .map_err(|(CopyError::Read(source) | CopyError::Write(source))| source)
}

fn changed(path: &Path) -> Error {
    Error::ExportChanged { path: path.into() }
}

impl Sealed {
    /// The file with this name, if it is still the sealed one.
    fn check(
        &self,
        folder: impl AsFd,
        name: &Path,
        path: &Path,
        is_renamed: bool,
    ) -> Result<Look, Error> {
        // This follows no link in the last part, and a pipe does not stop it.
        let open = openat(folder, name, OPEN_FILE, Mode::empty()).map_err(|_| changed(path))?;
        let mut file = File::from(open);
        let failed = |error| Error::at(path, error);
        let look = |file: &File| -> Result<Look, Error> {
            Look::of(&file.metadata().map_err(failed)?).ok_or_else(|| changed(path))
        };
        let now = look(&file)?;
        if self.look.is_same(&now, is_renamed) {
            return Ok(now);
        }
        let Some(content) = &self.content else {
            return Err(changed(path));
        };
        if now.size != content.size || read(&mut file).map_err(failed)? != *content {
            return Err(changed(path));
        }
        look(&file)
    }
}

impl Drafts {
    fn all(&self) -> MutexGuard<'_, BTreeMap<PathBuf, State>> {
        // Each change is one step, so a panic of another thread leaves no half of one.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sealed(&self, path: &Path) -> Result<Sealed, Error> {
        match self.all().get(path) {
            Some(State::Sealed(sealed)) => Ok(sealed.clone()),
            _ => Err(changed(path)),
        }
    }

    /// The caller has just created this file, and nobody else had one with this name.
    pub fn begin(&self, path: &Path, file: &File) -> Result<(), Error> {
        let own = file.try_clone().map_err(|error| Error::at(path, error))?;
        self.all().insert(path.into(), State::Writing(own));
        Ok(())
    }

    /// The file has its content now. A caller that knows the checksum saves the reading.
    pub fn seal(&self, path: &Path, file: &File, content: Content) -> Result<(), Error> {
        let failed = |error| Error::at(path, error);
        let content = match content {
            Content::Known(content) => Some(content),
            Content::Read => {
                let mut own = file.try_clone().map_err(failed)?;
                Some(read(&mut own).map_err(failed)?)
            }
            Content::CheckedLater => None,
        };
        let look = |file: &File| -> Result<Look, Error> {
            Look::of(&file.metadata().map_err(failed)?).ok_or_else(|| changed(path))
        };
        let look = {
            let all = self.all();
            let Some(State::Writing(own)) = all.get(path) else {
                return Err(changed(path));
            };
            let (own, given) = (look(own)?, look(file)?);
            if !own.is_file_of(&given) {
                return Err(changed(path));
            }
            given
        };
        let sealed = Sealed { look, content };
        sealed.check(CWD, path, path, false)?;
        self.all().insert(path.into(), State::Sealed(sealed));
        Ok(())
    }

    /// Whether the name still leads to the file that this export has sealed.
    pub fn check(&self, path: &Path) -> Result<(), Error> {
        self.sealed(path)?.check(CWD, path, path, false).map(drop)
    }

    /// Gives a sealed file its name in the target, and looks at what has arrived there.
    pub fn publish(&self, path: &Path, place: &Place<'_>, folder: &File) -> Result<(), Error> {
        self.rename(path, place, folder)?;
        self.all().remove(path);
        Ok(())
    }

    /// The same for a place in the folder for work. The file stays a draft.
    pub fn stage(&self, path: &Path, place: &Place<'_>, folder: &File) -> Result<(), Error> {
        let sealed = self.rename(path, place, folder)?;
        let mut all = self.all();
        all.remove(path);
        all.insert(place.path(), State::Sealed(sealed));
        Ok(())
    }

    fn rename(&self, path: &Path, place: &Place<'_>, folder: &File) -> Result<Sealed, Error> {
        let mut sealed = self.sealed(path)?;
        sealed.look = sealed.check(CWD, path, path, false)?;
        renameat(CWD, path, folder, place.file).map_err(|errno| Error::at(place.path(), errno))?;
        // Somebody could have been faster than the rename.
        sealed.look = sealed.check(folder, Path::new(place.file), &place.path(), true)?;
        Ok(sealed)
    }

    /// The drafts below a folder, and their names there. Files of others are not in it.
    pub fn below(&self, folder: &Path) -> Result<Vec<(PathBuf, String)>, Error> {
        let all = self.all();
        let own = all.keys().filter_map(|path| {
            let name = path.strip_prefix(folder).ok()?.to_str()?;
            Some((path.clone(), name.to_owned()))
        });
        let own: Vec<_> = own.collect();
        drop(all);
        for (path, name) in &own {
            // No folder on the way may be a link now.
            Place::new(folder, name)?
                .open_file()
                .map_err(|_| changed(path))?;
            self.check(path)?;
        }
        Ok(own)
    }

    /// Removes a file of this export that gets no name. Anything else with its name stays.
    pub fn discard(&self, path: &Path) {
        let Some(state) = self.all().remove(path) else {
            return;
        };
        let is_own = match state {
            State::Sealed(sealed) => sealed.check(CWD, path, path, false).is_ok(),
            State::Writing(own) => {
                let here = std::fs::symlink_metadata(path).ok();
                let own = own.metadata().ok();
                let looks = here
                    .as_ref()
                    .and_then(Look::of)
                    .zip(own.as_ref().and_then(Look::of));
                looks.is_some_and(|(here, own)| here.is_file_of(&own))
            }
        };
        if is_own {
            let _ = std::fs::remove_file(path);
        }
    }

    /// The same for all of them.
    pub fn discard_all(&self) {
        let paths: Vec<_> = self.all().keys().cloned().collect();
        for path in paths {
            self.discard(&path);
        }
    }
}

/// How an export knows what a sealed file has to contain.
pub(super) enum Content {
    Known(StoredFile),
    Read,
    /// The caller keeps the file open, and looks at it itself before it gets its name.
    CheckedLater,
}

/// Removes the empty folders in an open one. The system refuses it for the others, and no
/// link is followed.
pub(super) fn remove_empty_folders(folder: &File) {
    let Ok(entries) = Dir::read_from(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if [c".", c".."].contains(&name) {
            continue;
        }
        if let Ok(below) = openat(folder, name, OPEN_FOLDER | OFlags::NOFOLLOW, Mode::empty()) {
            remove_empty_folders(&below.into());
            let _ = unlinkat(folder, name, AtFlags::REMOVEDIR);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::symlink;
    use std::time::{Duration, SystemTime};
    use tempfile::{TempDir, tempdir};

    fn draft(drafts: &Drafts, root: &TempDir, name: &str, text: &[u8]) -> PathBuf {
        let path = root.path().join(name);
        let mut file = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        drafts.begin(&path, &file).unwrap();
        file.write_all(text).unwrap();
        drafts.seal(&path, &file, Content::Read).unwrap();
        path
    }

    #[test]
    fn only_a_file_of_this_run_is_ready() {
        let root = tempdir().unwrap();
        let drafts = Drafts::default();
        let [file, other] = ["0", "1"].map(|name| root.path().join(name));
        let own = File::create_new(&file).unwrap();
        let foreign = File::create_new(&other).unwrap();
        drafts.begin(&file, &own).unwrap();
        assert!(drafts.check(&file).is_err());
        let seal = |path: &Path, file: &File| drafts.seal(path, file, Content::CheckedLater);
        assert!(seal(&file, &foreign).is_err());
        assert!(seal(&other, &foreign).is_err());
        seal(&file, &own).unwrap();
        drafts.check(&file).unwrap();
        assert!(drafts.check(&other).is_err());
        drafts.discard_all();
        assert!(!file.exists());
        assert!(other.exists());
    }

    #[test]
    fn a_changed_file_is_neither_ready_nor_removed() {
        let root = tempdir().unwrap();
        let elsewhere = tempdir().unwrap();
        let drafts = Drafts::default();
        type Change<'a> = (&'a str, &'a dyn Fn(&Path));
        let changes: [Change<'_>; 5] = [
            ("content", &|path| fs::write(path, b"two").unwrap()),
            ("size", &|path| fs::write(path, b"longer").unwrap()),
            ("another file", &|path| {
                fs::remove_file(path).unwrap();
                fs::write(path, b"two").unwrap();
            }),
            ("link", &|path| {
                let saved = elsewhere.path().join("saved");
                fs::rename(path, &saved).unwrap();
                symlink(saved, path).unwrap();
            }),
            ("second name", &|path| {
                fs::hard_link(path, elsewhere.path().join("second")).unwrap();
            }),
        ];
        for (name, change) in changes {
            let path = draft(&drafts, &root, name, b"one");
            drafts.check(&path).unwrap();
            change(&path);
            assert!(drafts.check(&path).is_err(), "{name}");
            drafts.discard(&path);
            assert!(path.symlink_metadata().is_ok(), "{name}");
        }
    }

    /// A memory stick rounds the times, and can give a file another number later.
    #[test]
    fn the_same_content_is_ready_after_a_change_of_number_and_times() {
        let root = tempdir().unwrap();
        let drafts = Drafts::default();
        let path = draft(&drafts, &root, "0", b"report");
        let copy = root.path().join("copy");
        fs::copy(&path, &copy).unwrap();
        fs::rename(&copy, &path).unwrap();
        let earlier = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(earlier)
            .unwrap();
        drafts.check(&path).unwrap();
        drafts.discard(&path);
        assert!(!path.exists());
    }

    #[test]
    fn a_staged_file_stays_a_draft_and_others_beside_it_do_not_count() {
        let root = tempdir().unwrap();
        let drafts = Drafts::default();
        let waiting = root.path().join("waiting");
        fs::create_dir(&waiting).unwrap();
        let path = draft(&drafts, &root, "0", b"report");
        let place = Place::new(&waiting, "one/report").unwrap();
        let folder = place.create_folder().unwrap();
        drafts.stage(&path, &place, &folder).unwrap();
        let other = waiting.join("outside");
        fs::write(&other, b"private").unwrap();
        let staged = waiting.join("one/report");
        let expected = [(staged.clone(), "one/report".to_owned())];
        assert_eq!(drafts.below(&waiting).unwrap(), expected);
        // The same folder behind a link is not the one that this run has made.
        let moved = root.path().join("moved");
        fs::rename(waiting.join("one"), &moved).unwrap();
        symlink(&moved, waiting.join("one")).unwrap();
        assert!(drafts.below(&waiting).is_err());
        fs::remove_file(waiting.join("one")).unwrap();
        fs::rename(&moved, waiting.join("one")).unwrap();
        drafts.discard_all();
        remove_empty_folders(&File::open(root.path()).unwrap());
        assert!(!waiting.join("one").exists());
        assert_eq!(fs::read(other).unwrap(), b"private");
    }
}
