//! What one export knows about its own unfinished files. A name in the folder for work
//! proves nothing: only a file that this run has written gets a name in the target, and only
//! such a file is removed.
//!
//! The number and the times of a file answer this at once. Some disks change them without a
//! change of the content, for example those of memory sticks and network shares. Then the
//! checksum decides, so that a backup there does not fail for no reason.

use std::collections::BTreeMap;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Seek};
use std::os::fd::AsFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rustix::fs::{AtFlags, CWD, Dir, Mode, OFlags, openat, renameat, unlinkat};
use rustix::io::Errno;

use crate::checksum::{CopyError, copy};
use crate::place::{OPEN_FILE, OPEN_FOLDER, Place};
use crate::{Error, StoredFile};

#[derive(Debug, Default)]
pub(super) struct Drafts(Mutex<Known>);

#[derive(Debug, Default)]
struct Known {
    files: BTreeMap<PathBuf, State>,
    /// The export has ended, and takes no other file.
    is_closed: bool,
    /// Something that is not from this export has the name of one of its files.
    has_doubtful: bool,
}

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

    fn at(file: &File, path: &Path) -> Result<Self, Error> {
        let file = file.metadata().map_err(|error| Error::at(path, error))?;
        Self::of(&file).ok_or_else(|| changed(path))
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
        let open = openat(folder, name, OPEN_FILE, Mode::empty());
        let mut file = File::from(open.map_err(|errno| match errno {
            Errno::NOENT | Errno::LOOP | Errno::NOTDIR => changed(path),
            // A disk that is gone is not a program that changes files.
            errno => Error::at(path, errno),
        })?);
        let now = Look::at(&file, path)?;
        if self.look.is_same(&now, is_renamed) {
            return Ok(now);
        }
        let Some(content) = &self.content else {
            return Err(changed(path));
        };
        let is_same = now.size == content.size
            && read(&mut file).map_err(|error| Error::at(path, error))? == *content
            // Nobody has written during the reading.
            && Look::at(&file, path)? == now;
        is_same.then_some(now).ok_or_else(|| changed(path))
    }
}

impl Drafts {
    fn known(&self) -> MutexGuard<'_, Known> {
        // Each change is one step, so a panic of another thread leaves no half of one.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sealed(&self, path: &Path) -> Result<Sealed, Error> {
        match self.known().files.get(path) {
            Some(State::Sealed(sealed)) => Ok(sealed.clone()),
            _ => Err(changed(path)),
        }
    }

    /// The disk can have given the file another number. The next look must not read it again.
    fn remember(&self, path: &Path, look: Look) {
        if let Some(State::Sealed(sealed)) = self.known().files.get_mut(path) {
            sealed.look = look;
        }
    }

    /// A new file. `options` must refuse a name that is there already.
    pub fn create(&self, path: &Path, options: &OpenOptions) -> Result<File, Error> {
        let failed = |error| Error::at(path, error);
        let mut known = self.known();
        if known.is_closed {
            return Err(Error::Missing { path: path.into() });
        }
        let file = options.open(path).map_err(failed)?;
        let own = file.try_clone().map_err(|error| {
            // Nobody else knows about this empty file.
            let _ = std::fs::remove_file(path);
            failed(error)
        })?;
        known.files.insert(path.into(), State::Writing(own));
        Ok(file)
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
        let look = {
            let known = self.known();
            let Some(State::Writing(own)) = known.files.get(path) else {
                return Err(changed(path));
            };
            let (own, given) = (Look::at(own, path)?, Look::at(file, path)?);
            if !own.is_file_of(&given) {
                return Err(changed(path));
            }
            given
        };
        let sealed = Sealed { look, content };
        sealed.check(CWD, path, path, false)?;
        match self.known().files.get_mut(path) {
            Some(state) => *state = State::Sealed(sealed),
            // Somebody has ended the export meanwhile.
            None => return Err(changed(path)),
        }
        Ok(())
    }

    /// Whether the name still leads to the file that this export has sealed.
    pub fn check(&self, path: &Path) -> Result<(), Error> {
        let look = self.sealed(path)?.check(CWD, path, path, false)?;
        self.remember(path, look);
        Ok(())
    }

    pub fn sha256(&self, path: &Path) -> Option<String> {
        self.sealed(path)
            .ok()?
            .content
            .map(|content| content.sha256)
    }

    /// Gives a sealed file its name in the target, and looks at what has arrived there.
    pub fn publish(&self, path: &Path, place: &Place<'_>, folder: &File) -> Result<(), Error> {
        self.rename(path, place, folder, false)
    }

    /// The same for a place in the folder for work. The file stays a draft.
    pub fn stage(&self, path: &Path, place: &Place<'_>, folder: &File) -> Result<(), Error> {
        self.rename(path, place, folder, true)
    }

    fn rename(
        &self,
        path: &Path,
        place: &Place<'_>,
        folder: &File,
        stays: bool,
    ) -> Result<(), Error> {
        let mut sealed = self.sealed(path)?;
        sealed.look = sealed.check(CWD, path, path, false)?;
        let new = place.path();
        {
            // The name and the note about it change together, so whoever ends the export
            // meanwhile finds the file.
            let mut known = self.known();
            if known.is_closed || known.files.remove(path).is_none() {
                return Err(changed(path));
            }
            if let Err(errno) = renameat(CWD, path, folder, place.file) {
                known.files.insert(path.into(), State::Sealed(sealed));
                return Err(Error::at(new, errno));
            }
            if stays {
                known
                    .files
                    .insert(new.clone(), State::Sealed(sealed.clone()));
            }
        }
        // Somebody could have been faster than the rename.
        let look = sealed.check(folder, Path::new(place.file), &new, true)?;
        if stays {
            self.remember(&new, look);
        }
        Ok(())
    }

    /// The drafts below a folder, and their names there. Files of others are not in it.
    pub fn below(&self, folder: &Path) -> Result<Vec<(PathBuf, String)>, Error> {
        let known = self.known();
        let own = known.files.keys().filter_map(|path| {
            let name = path.strip_prefix(folder).ok()?.to_str()?;
            Some((path.clone(), name.to_owned()))
        });
        let own: Vec<_> = own.collect();
        drop(known);
        for (path, name) in &own {
            // No folder on the way may be a link now.
            let open = Place::new(folder, name)?.open_file();
            open.map_err(|error| match error {
                Error::Io { .. } | Error::PermissionDenied { .. } => error,
                _ => changed(path),
            })?;
            self.check(path)?;
        }
        Ok(own)
    }

    /// Removes a file of this export that gets no name. Anything else with its name stays.
    pub fn discard(&self, path: &Path) {
        let Some(state) = self.known().files.remove(path) else {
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
        } else if path.symlink_metadata().is_ok() {
            self.known().has_doubtful = true;
        }
    }

    /// Whether a file stayed that somebody has changed or replaced.
    pub fn has_doubtful(&self) -> bool {
        self.known().has_doubtful
    }

    /// The same for all of them. After this, nobody can write another one, also not a thread
    /// that still copies a file.
    pub fn close(&self) {
        let paths: Vec<_> = {
            let mut known = self.known();
            known.is_closed = true;
            known.files.keys().cloned().collect()
        };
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

/// What goes away together with the empty folders.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Extra {
    /// Nothing. A document can have a name like a file of the system, so with a doubtful file
    /// in the folder, the names say nothing.
    Nothing,
    /// What the system or a storage server has added to the files that were there.
    OfTheSystem,
    /// The content of a folder of the system.
    All,
}

/// Removes the empty folders in an open one. Everything else stays, and no link is followed.
pub(super) fn remove_empty_folders(folder: &File, extra: Extra) {
    let Ok(entries) = Dir::read_from(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if [c".", c".."].contains(&name) {
            continue;
        }
        let is_of_the_system = name.to_str().is_ok_and(crate::is_of_the_system);
        let extra = match extra {
            Extra::OfTheSystem if is_of_the_system => Extra::All,
            extra => extra,
        };
        if let Ok(below) = openat(folder, name, OPEN_FOLDER | OFlags::NOFOLLOW, Mode::empty()) {
            remove_empty_folders(&below.into(), extra);
            // The system refuses it for a folder with something in it.
            let _ = unlinkat(folder, name, AtFlags::REMOVEDIR);
        } else if extra == Extra::All {
            let _ = unlinkat(folder, name, AtFlags::empty());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::time::{Duration, SystemTime};
    use tempfile::{TempDir, tempdir};

    fn draft(drafts: &Drafts, root: &TempDir, name: &str, text: &[u8]) -> PathBuf {
        let path = root.path().join(name);
        let mut file = drafts.create(&path, &new_file()).unwrap();
        file.write_all(text).unwrap();
        drafts.seal(&path, &file, Content::Read).unwrap();
        path
    }

    fn new_file() -> OpenOptions {
        let mut options = File::options();
        options.read(true).write(true).create_new(true);
        options
    }

    #[test]
    fn only_a_file_of_this_run_is_ready() {
        let root = tempdir().unwrap();
        let drafts = Drafts::default();
        let [file, other] = ["0", "1"].map(|name| root.path().join(name));
        let own = drafts.create(&file, &new_file()).unwrap();
        let foreign = File::create_new(&other).unwrap();
        assert!(drafts.create(&other, &new_file()).is_err());
        assert!(drafts.check(&file).is_err());
        let seal = |path: &Path, file: &File| drafts.seal(path, file, Content::CheckedLater);
        assert!(seal(&file, &foreign).is_err());
        assert!(seal(&other, &foreign).is_err());
        seal(&file, &own).unwrap();
        drafts.check(&file).unwrap();
        assert!(drafts.check(&other).is_err());
        drafts.close();
        assert!(!file.exists());
        assert!(other.exists());
    }

    /// A signal ends the export, and a thread still copies.
    #[test]
    fn nothing_new_comes_after_the_end() {
        let root = tempdir().unwrap();
        let drafts = Drafts::default();
        let unfinished = root.path().join("1");
        let ready = draft(&drafts, &root, "0", b"report");
        let mut file = drafts.create(&unfinished, &new_file()).unwrap();
        drafts.close();
        file.write_all(b"more").unwrap();
        assert!(drafts.seal(&unfinished, &file, Content::Read).is_err());
        let late = root.path().join("2");
        assert!(drafts.create(&late, &new_file()).is_err());
        let place = Place::new(root.path(), "report").unwrap();
        let folder = place.open_folder().unwrap();
        assert!(drafts.stage(&ready, &place, &folder).is_err());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }

    /// The end notes the names, and then removes the files. No file may get another name between
    /// the two.
    #[test]
    fn no_file_gets_a_name_while_the_export_ends() {
        let root = tempdir().unwrap();
        let drafts = Drafts::default();
        let path = draft(&drafts, &root, "0", b"report");
        drafts.known().is_closed = true;
        let place = Place::new(root.path(), "report").unwrap();
        let folder = place.open_folder().unwrap();
        assert!(drafts.stage(&path, &place, &folder).is_err());
        assert!(path.exists() && !place.path().exists());
        drafts.close();
        assert!(!path.exists());
    }

    #[test]
    fn an_error_of_the_disk_is_no_change_of_a_program() {
        let root = tempdir().unwrap();
        let drafts = Drafts::default();
        let path = draft(&drafts, &root, "0", b"report");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        let error = drafts.check(&path).unwrap_err();
        assert!(matches!(error, Error::PermissionDenied { .. }), "{error}");
        fs::remove_file(&path).unwrap();
        let error = drafts.check(&path).unwrap_err();
        assert!(matches!(error, Error::ExportChanged { .. }), "{error}");
    }

    #[test]
    fn another_file_in_the_place_of_an_unfinished_one_stays() {
        let root = tempdir().unwrap();
        let drafts = Drafts::default();
        let path = root.path().join("0");
        let _own = drafts.create(&path, &new_file()).unwrap();
        fs::remove_file(&path).unwrap();
        fs::write(&path, b"private").unwrap();
        drafts.close();
        assert!(drafts.has_doubtful());
        assert_eq!(fs::read(path).unwrap(), b"private");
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
        let number = |drafts: &Drafts| drafts.sealed(&path).unwrap().look;
        let before = number(&drafts);
        drafts.check(&path).unwrap();
        // The last step of an export must not read everything again.
        let now = Look::of(&fs::metadata(&path).unwrap()).unwrap();
        assert_ne!(before, now);
        assert_eq!(number(&drafts), now);
        drafts.discard(&path);
        assert!(!path.exists());
    }

    /// A ZIP file has no checksum here, and a rename changes one of its times.
    #[test]
    fn a_new_name_needs_no_checksum() {
        let root = tempdir().unwrap();
        let drafts = Drafts::default();
        let path = root.path().join("0");
        let file = drafts.create(&path, &new_file()).unwrap();
        drafts.seal(&path, &file, Content::CheckedLater).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let place = Place::new(root.path(), "archive.zip").unwrap();
        let folder = place.open_folder().unwrap();
        drafts.publish(&path, &place, &folder).unwrap();
        assert!(place.path().exists());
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
        // A storage server and a Mac add files of their own.
        fs::create_dir(waiting.join("one/@eaDir")).unwrap();
        fs::write(waiting.join("one/@eaDir/report@SynoEAStream"), b"x").unwrap();
        fs::write(waiting.join("one/._report"), b"x").unwrap();
        drafts.close();
        assert!(!drafts.has_doubtful());
        remove_empty_folders(&File::open(root.path()).unwrap(), Extra::OfTheSystem);
        assert!(!waiting.join("one").exists());
        assert_eq!(fs::read(other).unwrap(), b"private");
    }
}
