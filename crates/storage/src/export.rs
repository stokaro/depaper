//! The folder that gets an export.
//!
//! An export is a backup, and the next one is written over it. So the files of the last one
//! stay as they are until the new one is complete. A file with a new name gets it at once. A
//! file that replaces another one waits in a folder of its own below the target. At the end,
//! all of them get their names in a moment, and the manifest is the last one.
//!
//! Below the target, no link is followed.

use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use rustix::fs::{
    AtFlags, CWD, Dir, FileType, Mode, OFlags, Stat, fstat, openat, renameat, statat, unlinkat,
};
use rustix::io::Errno;

use crate::checksum::{CopyError, copy};
use crate::lock::{LOCK, LOCK_RETRY, try_lock};
use crate::place::{OPEN_FOLDER, Place};
use crate::rename::sync_folder;
use crate::{ARCHIVE_MARKER, Error, StoredFile, is_of_the_system, is_remote};

/// The folder below the target for everything that is not in its place yet.
pub const EXPORT_WORK: &str = ".depaper-export";

/// Two exports into one target would replace the files of each other.
const TURN: &str = "lock";

/// Below the folder for work, with the same folders as in the target.
const WAITING: &str = "waiting";

/// Only the user of the process may read an export. It has documents and passwords.
const FOLDER_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;

/// How much of a file is compared at once.
const BUFFER: usize = 128 * 1024;

/// Another export can end at the moment when this one begins.
const TRIES: u32 = 10;

/// The target of an export, as long as nobody else writes there.
#[derive(Debug)]
pub struct ExportFolder {
    root: PathBuf,
    work: PathBuf,
    is_remote: bool,
    tells_apart: bool,
    /// The number of the next unfinished file.
    next: AtomicU64,
    /// Whether the target has a manifest. Without one, the folder for work stays. It says
    /// that the files beside it come from an export.
    has_export: AtomicBool,
    turn: File,
}

/// A complete file without a name. It goes away again if it gets none.
#[derive(Debug)]
pub struct ExportFile {
    path: PathBuf,
    is_placed: bool,
}

/// What a file in the target is like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub size: u64,
    pub modified: SystemTime,
}

/// What [`ExportFolder::delete_others`] did.
#[derive(Debug, Default)]
pub struct Cleaned {
    pub files: u64,
    /// Files and folders that had to go and are still there.
    pub problems: Vec<Error>,
    /// Places of other disks in the target. Nothing in them was touched.
    pub other_disks: Vec<PathBuf>,
}

impl Drop for ExportFile {
    fn drop(&mut self) {
        if !self.is_placed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl ExportFolder {
    /// Takes the target for one export, and removes what a killed one has left.
    pub fn open(root: &Path) -> Result<Self, Error> {
        let missing = || Error::NoExportFolder { path: root.into() };
        let root = std::path::absolute(root).map_err(|_| missing())?;
        match fs::metadata(&root) {
            Ok(metadata) if metadata.is_dir() => {}
            Err(error) if error.kind() == ErrorKind::PermissionDenied => {
                return Err(Error::at(root, error));
            }
            _ => return Err(missing()),
        }
        let work = root.join(EXPORT_WORK);
        let turn = take_turn(&root, &work)?;
        remove_all_but(&work, TURN)?;
        let folder = File::open(&root).map_err(|error| Error::at(&root, error))?;
        Ok(Self {
            tells_apart: tells_apart(&work)?,
            is_remote: is_remote(&folder),
            next: AtomicU64::new(0),
            has_export: AtomicBool::new(false),
            root,
            work,
            turn,
        })
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    /// The error of somebody who writes into a file from [`Self::create`].
    pub fn failed(&self, source: io::Error) -> Error {
        Error::at(&self.root, source)
    }

    /// Whether two names that differ only in their case or in the Unicode form are two files
    /// here.
    pub fn tells_apart(&self) -> bool {
        self.tells_apart
    }

    /// The target has a complete export already.
    pub fn mark_as_export(&self) {
        self.has_export.store(true, Ordering::Relaxed);
    }

    pub fn is_export(&self) -> bool {
        self.has_export.load(Ordering::Relaxed)
    }

    /// A new file for text. The caller gives it to [`Self::seal`].
    pub fn create(&self) -> Result<(PathBuf, File), Error> {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let path = self.work.join(number.to_string());
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(FILE_MODE)
            .open(&path);
        let file = file.map_err(|error| Error::at(&path, error))?;
        Ok((path, file))
    }

    /// Copies everything. The copy gets the time `modified` if the disk allows it.
    pub fn copy(
        &self,
        source: &mut impl Read,
        modified: Option<SystemTime>,
    ) -> Result<(ExportFile, StoredFile), Error> {
        let (path, mut file) = self.create()?;
        let new = ExportFile {
            path,
            is_placed: false,
        };
        let stored = copy(source, &mut file).map_err(|error| match error {
            CopyError::Read(source) => Error::ReadSource(source),
            CopyError::Write(source) => Error::at(&new.path, source),
        })?;
        if let Some(modified) = modified {
            let _ = file.set_modified(modified);
        }
        self.settle(&new.path, &file)?;
        Ok((new, stored))
    }

    /// The same for a short text.
    pub fn write(&self, text: &[u8]) -> Result<(ExportFile, StoredFile), Error> {
        self.copy(&mut &*text, None)
    }

    /// Takes a file from [`Self::create`] that has its content.
    pub fn seal(&self, path: PathBuf, file: &File) -> Result<ExportFile, Error> {
        let new = ExportFile {
            path,
            is_placed: false,
        };
        self.settle(&new.path, file)?;
        Ok(new)
    }

    /// A network share can say only now that its disk is full. For a disk of this computer,
    /// [`Self::sync`] does it for all files together, which is much faster.
    fn settle(&self, path: &Path, file: &File) -> Result<(), Error> {
        match self.is_remote {
            true => file.sync_all().map_err(|error| Error::at(path, error)),
            false => Ok(()),
        }
    }

    /// The file at a place, if there is one.
    pub fn look(&self, name: &str) -> Result<Option<Seen>, Error> {
        let place = Place::new(&self.root, name)?;
        let folder = match place.open_folder() {
            Err(Error::Missing { .. } | Error::OtherUnicodeForm { .. }) => return Ok(None),
            folder => folder?,
        };
        if !place.exists(&folder)? {
            return Ok(None);
        }
        let stat = place.stat(&folder)?;
        let modified = modified(&stat);
        #[allow(clippy::cast_sign_loss, reason = "the size of a file")]
        let size = stat.st_size as u64;
        Ok(Some(Seen { size, modified }))
    }

    /// What the file at a place contains.
    pub fn read(&self, name: &str) -> Result<StoredFile, Error> {
        let place = Place::new(&self.root, name)?;
        let mut file = place.open_file()?;
        copy(&mut file, &mut io::sink()).map_err(
            |(CopyError::Read(source) | CopyError::Write(source))| Error::at(place.path(), source),
        )
    }

    /// Whether the file at a place has exactly this content.
    pub fn has_same(&self, name: &str, new: &ExportFile) -> Result<bool, Error> {
        let failed = |error| Error::at(&new.path, error);
        let own = File::open(&new.path).map_err(failed)?;
        let size = own.metadata().map_err(failed)?.len();
        if self.look(name)?.is_none_or(|there| there.size != size) {
            return Ok(false);
        }
        let place = Place::new(&self.root, name)?;
        let mut there = BufReader::with_capacity(BUFFER, place.open_file()?);
        let mut own = BufReader::with_capacity(BUFFER, own);
        loop {
            let left = own.fill_buf().map_err(failed)?;
            let right = there.fill_buf();
            let right = right.map_err(|error| Error::at(place.path(), error))?;
            let count = left.len().min(right.len());
            if left[..count] != right[..count] {
                return Ok(false);
            }
            if count == 0 {
                return Ok(left.len() == right.len());
            }
            own.consume(count);
            there.consume(count);
        }
    }

    /// Gives a file its name. It waits for the end of the export if `waits` is set, or if
    /// something with this name is there.
    pub fn place(&self, new: ExportFile, name: &str, waits: bool) -> Result<(), Error> {
        let place = Place::new(&self.root, name)?;
        if !waits {
            let folder = place.create_folder_with(FOLDER_MODE)?;
            if !place.exists(&folder)? {
                return new.rename(&place, &folder);
            }
        }
        let waiting = self.work.join(WAITING);
        create_own(&waiting)?;
        let place = Place::new(&waiting, name)?;
        new.rename(&place, &place.create_folder_with(FOLDER_MODE)?)
    }

    /// Ends the export: the waiting files replace the old ones, and then the files of `last`
    /// get their names, in this order.
    ///
    /// A kill during this leaves files of both exports. The next run repairs it.
    pub fn publish(&self, last: Vec<(ExportFile, &str)>) -> Result<(), Error> {
        self.sync()?;
        let waiting = self.work.join(WAITING);
        if waiting.exists() {
            self.publish_below(&waiting, "")?;
            self.sync()?;
        }
        for (new, name) in last {
            let place = Place::new(&self.root, name)?;
            new.rename(&place, &place.open_folder()?)?;
        }
        self.sync()?;
        self.mark_as_export();
        Ok(())
    }

    fn publish_below(&self, waiting: &Path, below: &str) -> Result<(), Error> {
        let failed = |error| Error::at(waiting, error);
        for entry in fs::read_dir(waiting).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let part = entry.file_name();
            let name = format!("{below}{}", part.to_str().unwrap_or_default());
            if entry.file_type().map_err(failed)?.is_dir() {
                self.publish_below(&entry.path(), &format!("{name}/"))?;
                continue;
            }
            let place = Place::new(&self.root, &name)?;
            let folder = place.create_folder_with(FOLDER_MODE)?;
            renameat(CWD, entry.path(), &folder, place.file)
                .map_err(|errno| Error::at(place.path(), errno))?;
        }
        Ok(())
    }

    /// Everything that was written is on the disk after this, also the names.
    fn sync(&self) -> Result<(), Error> {
        let failed = |error: io::Error| Error::at(&self.root, error);
        let root = File::open(&self.root).map_err(failed)?;
        #[cfg(any(target_os = "linux", target_os = "android"))]
        rustix::fs::syncfs(&root).map_err(|errno| failed(errno.into()))?;
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        rustix::fs::sync();
        sync_folder(&root).map_err(failed)
    }

    /// Whether the target has files that are not from an export: then a deletion would take
    /// something that the user did not mean. `is_export` looks at the names at the top.
    pub fn others(&self, is_export: impl Fn(&str) -> bool) -> Result<Option<PathBuf>, Error> {
        let failed = |error| Error::at(&self.root, error);
        let mut other = None;
        for entry in fs::read_dir(&self.root).map_err(failed)? {
            let name = entry.map_err(failed)?.file_name();
            let known = name.to_str().unwrap_or_default();
            if is_export(known) {
                return Ok(None);
            }
            if known != EXPORT_WORK && !is_of_the_system(known) {
                other = Some(self.root.join(name));
            }
        }
        Ok(other)
    }

    /// Refuses a target with the documents of an archive in it, at any depth. A mount can
    /// lead there under another path than the one of the settings.
    pub fn refuse_archive(&self) -> Result<(), Error> {
        let mut walk = Walk::new(self)?;
        walk.look_for_archive(&self.open_root()?, Path::new(""))
    }

    /// Deletes every file that `keeps` does not know, and the folders that are empty then.
    pub fn delete_others(&self, keeps: &dyn Fn(&str) -> bool) -> Result<Cleaned, Error> {
        let mut walk = Walk::new(self)?;
        walk.look_for_archive(&self.open_root()?, Path::new(""))?;
        walk.delete_in(&self.open_root()?, Path::new(""), keeps)?;
        Ok(walk.cleaned)
    }

    fn open_root(&self) -> Result<File, Error> {
        File::open(&self.root).map_err(|error| Error::at(&self.root, error))
    }
}

impl ExportFile {
    fn rename(mut self, place: &Place<'_>, folder: &File) -> Result<(), Error> {
        renameat(CWD, &self.path, folder, place.file)
            .map_err(|errno| Error::at(place.path(), errno))?;
        self.is_placed = true;
        Ok(())
    }
}

impl Drop for ExportFolder {
    /// What cannot go now is removed by the next export.
    fn drop(&mut self) {
        let _ = remove_all_but(&self.work, TURN);
        if *self.has_export.get_mut() {
            let _ = fs::remove_file(self.work.join(TURN));
            let _ = fs::remove_dir(&self.work);
        }
        let _ = self.turn.unlock();
    }
}

/// Goes through the folders of a target.
struct Walk<'a> {
    root: &'a Path,
    disk: u64,
    cleaned: Cleaned,
}

impl<'a> Walk<'a> {
    fn new(folder: &'a ExportFolder) -> Result<Self, Error> {
        let root = &folder.root;
        let metadata = fs::metadata(root).map_err(|error| Error::at(root, error))?;
        Ok(Self {
            root,
            disk: metadata.dev(),
            cleaned: Cleaned::default(),
        })
    }

    /// The names in an open folder, and which of them are folders. Links are none.
    fn entries(&self, folder: &File, below: &Path) -> Result<Vec<(PathBuf, bool)>, Error> {
        let failed = |errno: Errno| Error::at(self.root.join(below), errno);
        let mut entries = Vec::new();
        for entry in Dir::read_from(folder).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let name = OsStr::from_bytes(entry.file_name().to_bytes());
            if name == "." || name == ".." || below == Path::new("") && name == EXPORT_WORK {
                continue;
            }
            let kind = match entry.file_type() {
                FileType::Unknown => match statat(folder, name, AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(stat) => FileType::from_raw_mode(stat.st_mode),
                    Err(Errno::NOENT) => continue,
                    Err(errno) => return Err(failed(errno)),
                },
                kind => kind,
            };
            entries.push((name.into(), kind == FileType::Directory));
        }
        Ok(entries)
    }

    /// Nothing if it is a place of another disk.
    fn open(&self, folder: &File, name: &Path, below: &Path) -> Result<Option<File>, Error> {
        let failed = |errno: Errno| Error::at(self.root.join(below), errno);
        let flags = OPEN_FOLDER | OFlags::NOFOLLOW;
        let open = openat(folder, name, flags, Mode::empty()).map_err(failed)?;
        let stat = fstat(&open).map_err(failed)?;
        #[allow(
            clippy::unnecessary_cast,
            clippy::cast_sign_loss,
            reason = "not on every system"
        )]
        let is_here = stat.st_dev as u64 == self.disk;
        Ok(is_here.then(|| open.into()))
    }

    fn look_for_archive(&mut self, folder: &File, below: &Path) -> Result<(), Error> {
        for (name, is_folder) in self.entries(folder, below)? {
            let path = below.join(&name);
            if !is_folder {
                if name == Path::new(LOCK) || name == Path::new(ARCHIVE_MARKER) {
                    return Err(Error::ArchiveInExport {
                        path: self.root.join(path),
                    });
                }
                continue;
            }
            let open = match self.open(folder, &name, &path) {
                // Nobody can delete anything in it either.
                Err(Error::PermissionDenied { .. } | Error::Missing { .. }) => continue,
                open => open?,
            };
            if let Some(open) = open {
                self.look_for_archive(&open, &path)?;
            }
        }
        Ok(())
    }

    /// The result says whether the folder is empty now.
    fn delete_in(
        &mut self,
        folder: &File,
        below: &Path,
        keeps: &dyn Fn(&str) -> bool,
    ) -> Result<bool, Error> {
        let mut is_empty = true;
        for (name, is_folder) in self.entries(folder, below)? {
            let path = below.join(&name);
            let known = path.to_str();
            let is_of_the_system = name.to_str().is_some_and(is_of_the_system);
            if is_of_the_system || !is_folder && known.is_some_and(keeps) {
                is_empty = false;
                continue;
            }
            let mut flags = AtFlags::empty();
            if is_folder {
                let open = match self.open(folder, &name, &path) {
                    Ok(open) => open,
                    Err(Error::Missing { .. }) => continue,
                    Err(error) => {
                        self.cleaned.problems.push(error);
                        is_empty = false;
                        continue;
                    }
                };
                let Some(open) = open else {
                    self.cleaned.other_disks.push(self.root.join(path));
                    is_empty = false;
                    continue;
                };
                if !self.delete_in(&open, &path, keeps)? {
                    is_empty = false;
                    continue;
                }
                flags = AtFlags::REMOVEDIR;
            }
            match unlinkat(folder, &name, flags) {
                Ok(()) => self.cleaned.files += u64::from(!is_folder),
                Err(Errno::NOENT) => {}
                Err(errno) => {
                    let error = Error::at(self.root.join(path), errno);
                    self.cleaned.problems.push(error);
                    is_empty = false;
                }
            }
        }
        Ok(is_empty)
    }
}

/// Whether two times are the same on a disk that keeps them less exactly. Some keep only
/// each second one.
pub fn is_same_time(source: SystemTime, copy: SystemTime) -> bool {
    const STEPS: [u128; 5] = [100, 1000, 1_000_000, 1_000_000_000, 2_000_000_000];
    let distance = match source.duration_since(copy) {
        Ok(distance) => distance,
        Err(error) => error.duration(),
    };
    if distance.is_zero() {
        return true;
    }
    let since = copy.duration_since(SystemTime::UNIX_EPOCH);
    let since = since.unwrap_or_else(|error| error.duration()).as_nanos();
    let mut steps = STEPS.iter();
    steps.any(|step| since.is_multiple_of(*step) && distance.as_nanos() < *step)
}

fn modified(stat: &Stat) -> SystemTime {
    #[allow(
        clippy::unnecessary_cast,
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        reason = "not on every system"
    )]
    let (seconds, part) = (stat.st_mtime as i64, stat.st_mtime_nsec as u32);
    let whole = Duration::from_secs(seconds.unsigned_abs());
    let start = match seconds < 0 {
        true => SystemTime::UNIX_EPOCH - whole,
        false => SystemTime::UNIX_EPOCH + whole,
    };
    start + Duration::from_nanos(part.into())
}

/// Creates a folder of the export below the folder for work, unless it is there.
fn create_own(path: &Path) -> Result<(), Error> {
    match DirBuilder::new().mode(FOLDER_MODE).create(path) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => Err(Error::at(path, error)),
        _ => Ok(()),
    }
}

fn take_turn(root: &Path, work: &Path) -> Result<File, Error> {
    let place = work.join(TURN);
    for _ in 0..TRIES {
        create_own(work)?;
        // Somebody could have put a link there.
        if !fs::symlink_metadata(work).is_ok_and(|metadata| metadata.is_dir()) {
            return Err(Error::NotAFolder { path: work.into() });
        }
        match try_lock(&place) {
            Ok(Some(turn)) => return Ok(turn),
            // The other export has ended, and has removed the folder.
            Ok(None) | Err(Error::Missing { .. }) => std::thread::sleep(LOCK_RETRY),
            Err(error) => return Err(error),
        }
    }
    Err(Error::ExportRuns { path: root.into() })
}

fn remove_all_but(folder: &Path, name: &str) -> Result<(), Error> {
    let failed = |error| Error::at(folder, error);
    for entry in fs::read_dir(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        let path = entry.path();
        if entry.file_name() == name {
            continue;
        }
        let removed = match entry.file_type().map_err(failed)?.is_dir() {
            true => fs::remove_dir_all(&path),
            false => fs::remove_file(&path),
        };
        removed.map_err(|error| Error::at(path, error))?;
    }
    Ok(())
}

/// Looks whether the disk takes other forms of a name for the same one.
fn tells_apart(work: &Path) -> Result<bool, Error> {
    let name = work.join("name-\u{c4}");
    File::create(&name).map_err(|error| Error::at(&name, error))?;
    let mut others = ["NAME-\u{c4}", "name-\u{e4}", "name-A\u{308}"].into_iter();
    let is_one = others.any(|other| work.join(other).symlink_metadata().is_ok());
    fs::remove_file(&name).map_err(|error| Error::at(&name, error))?;
    Ok(!is_one)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_can_lose_its_end_on_a_disk() {
        let time = |seconds: u64, part: u32| SystemTime::UNIX_EPOCH + Duration::new(seconds, part);
        let source = time(1_700_000_001, 123_456_789);
        for copy in [
            source,
            time(1_700_000_001, 123_456_700),
            time(1_700_000_001, 123_456_000),
            time(1_700_000_001, 123_000_000),
            time(1_700_000_001, 0),
            // Some disks go to the next one.
            time(1_700_000_002, 0),
            time(1_700_000_000, 0),
        ] {
            assert!(is_same_time(source, copy), "{copy:?}");
        }
        for copy in [
            time(1_700_000_001, 123_456_788),
            time(1_700_000_001, 124_000_000 + 1_000_000),
            time(1_700_000_003, 0),
            time(1_699_999_999, 0),
            time(1_700_000_004, 0),
        ] {
            assert!(!is_same_time(source, copy), "{copy:?}");
        }
        // The other way round, the copy is newer or somebody has changed it.
        assert!(!is_same_time(time(1_700_000_001, 0), source));
    }

    #[test]
    fn nothing_leads_out_of_the_target() {
        let place = tempfile::tempdir().unwrap();
        let [target, other] = ["target", "other"].map(|name| place.path().join(name));
        for folder in [&target, &other] {
            fs::create_dir(folder).unwrap();
        }
        std::os::unix::fs::symlink(&other, target.join("link")).unwrap();
        let folder = ExportFolder::open(&target).unwrap();
        for name in ["link/a.pdf", "../a.pdf", "/a.pdf", ""] {
            let (new, _) = folder.write(b"a").unwrap();
            assert!(folder.place(new, name, false).is_err(), "{name}");
        }
        folder.publish(Vec::new()).unwrap();
        drop(folder);
        assert_eq!(fs::read_dir(other).unwrap().count(), 0);
        assert_eq!(fs::read_dir(target).unwrap().count(), 1);
    }

    #[test]
    fn a_file_that_replaces_another_one_waits() {
        let target = tempfile::tempdir().unwrap();
        let read = |name: &str| fs::read_to_string(target.path().join(name)).unwrap();
        for (content, is_published) in [("first", true), ("lost", false), ("second", true)] {
            let folder = ExportFolder::open(target.path()).unwrap();
            let write = || folder.write(content.as_bytes()).unwrap().0;
            folder.place(write(), "deep/er/a.txt", false).unwrap();
            folder
                .place(write(), &format!("{content}.txt"), false)
                .unwrap();
            folder.place(write(), "b.txt", true).unwrap();
            assert_eq!(read(&format!("{content}.txt")), content);
            let b = if content == "first" {
                None
            } else {
                Some("first".into())
            };
            assert_eq!(fs::read_to_string(target.path().join("b.txt")).ok(), b);
            if is_published {
                folder.publish(vec![(write(), "manifest.json")]).unwrap();
            }
            let expected = if content == "second" {
                "second"
            } else {
                "first"
            };
            for name in ["deep/er/a.txt", "b.txt", "manifest.json"] {
                assert_eq!(read(name), expected, "{content} {name}");
            }
        }
        let folder = ExportFolder::open(target.path()).unwrap();
        let (new, _) = folder.write(b"second").unwrap();
        for (name, is_same) in [
            ("b.txt", true),
            ("first.txt", false),
            ("nothing.txt", false),
        ] {
            assert_eq!(folder.has_same(name, &new).unwrap(), is_same, "{name}");
        }
    }
}
