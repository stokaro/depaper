//! The folder that gets an export.
//!
//! An export is a backup, and the next one is written over it. So the files of the last one
//! stay as they are until the new one is complete. A file with a new name gets it at once. A
//! file that replaces another one waits in a folder of its own below the target. At the end,
//! all of them get their names in a moment, and the manifest is the last one.
//!
//! Each run has its own folder for unfinished files, and knows which files it has written.
//! Nothing else in the folder for work gets a name in the target or is removed, see [`guard`].
//!
//! Below the target, no link is followed.

mod guard;
mod placed;
mod zip;
pub use placed::{each_written, is_sha256, written_line};
pub use zip::{ZipDraft, ZipPlan};

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use rustix::fs::{
    AtFlags, Dir, FileType, Mode, OFlags, Stat, fstat, openat, renameat, statat, unlinkat,
};
use rustix::io::Errno;

use self::guard::{Content, Drafts, Extra};
use self::placed::Placed;
use crate::checksum::{CopyError, copy};
use crate::lock::{LOCK, LOCK_RETRY, try_lock};
use crate::place::{OPEN_FILE, OPEN_FOLDER, Place};
use crate::rename::sync_folder;
use crate::{ARCHIVE_MARKER, Error, StoredFile, is_of_the_system, is_remote};

/// The folder below the target for everything that is not in its place yet.
pub const EXPORT_WORK: &str = ".depaper-export";

/// Two exports into one target would replace the files of each other.
const TURN: &str = "lock";

/// Below the folder for work, with the same folders as in the target.
const WAITING: &str = "waiting";

/// This file is in the folder for work while the names change. If the next export finds it,
/// the target can have files of two exports.
const MIXED: &str = "mixed";

/// A folder export began here. Only the first kind can be retried with
/// --delete before it has written a manifest. A ZIP never sets either mark.
const EMPTY_START: &str = "empty-start";
const OTHER_START: &str = "other-start";

/// The files that got their names before an export was complete, see [`placed`].
const PLACED: &str = "placed";

/// The files in the folder for work that all runs share. They are empty.
const MARKS: [&str; 4] = [TURN, MIXED, EMPTY_START, OTHER_START];

/// An empty file that is in a folder of the target only for a moment.
const TRIAL: &str = ".depaper-trial";

/// Only the user of the process may read an export. It has documents and passwords.
const FOLDER_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;

/// How much of a file is compared at once.
const BUFFER: usize = 128 * 1024;

/// In bytes, because file systems count them.
const LONGEST_NAME: usize = 255;

/// How many names of files that stay are enough to find the others.
const EXAMPLES: usize = 5;

/// Another export can end at the moment when this one begins.
const TRIES: u32 = 10;

/// The target of an export, as long as nobody else writes there.
#[derive(Debug)]
pub struct ExportFolder {
    root: PathBuf,
    /// The target since the beginning. The system names an error of the disk only to those who
    /// had it open at that time.
    open_root: File,
    work: PathBuf,
    scratch: Scratch,
    drafts: Arc<Drafts>,
    placed: Placed,
    /// What was in the folder for work before this export.
    leftovers: usize,
    is_remote: bool,
    tells_apart: bool,
    /// The number of the next unfinished file.
    next: AtomicU64,
    /// Once the target has a manifest we can discard the retry markers.
    has_export: AtomicBool,
    /// Whether the target can have files of two exports.
    is_mixed: AtomicBool,
    turn: File,
}

/// A complete file without a name. It goes away again if it gets none.
#[derive(Debug)]
pub struct ExportFile {
    path: PathBuf,
    drafts: Arc<Drafts>,
    is_placed: bool,
}

/// What an export knows about the files in its target. Names have `/` between their parts.
pub trait OldFiles {
    /// This export has a file with this name.
    fn is_needed(&self, name: &str) -> bool;
    /// An earlier export has written a file with this name. Only then somebody reads it.
    fn has_name(&self, name: &str) -> bool;
    /// An earlier export has written this very content with this name.
    fn has_file(&self, name: &str, sha256: &str) -> bool;
    /// An earlier export has written a file below this folder.
    fn has_folder(&self, name: &str) -> bool;
}

/// What a file in the target is like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub size: u64,
    pub modified: SystemTime,
}

/// What [`ExportFolder::delete_old`] did.
#[derive(Debug, Default)]
pub struct Cleaned {
    pub files: u64,
    /// Files and links that stay, because nobody can say that an export has written them.
    pub kept: u64,
    /// The first of them, below the target.
    pub examples: Vec<PathBuf>,
    /// Files and folders that had to go and are still there.
    pub problems: Vec<Error>,
    /// Places of other disks in the target. Nothing in them was touched.
    pub other_disks: Vec<PathBuf>,
}

impl Drop for ExportFile {
    fn drop(&mut self) {
        if !self.is_placed {
            self.drafts.discard(&self.path);
        }
    }
}

impl ExportFolder {
    /// Takes the target for one export. The unfinished files of other runs stay where they
    /// are, because nobody can tell them from files of the user.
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
        // Two runs share only the lock and the empty marks.
        for mark in MARKS {
            check_mark(&work.join(mark))?;
        }
        let placed = Placed::new(work.join(PLACED))?;
        let leftovers = leftovers(&work)?;
        let scratch = Scratch::create(&work)?;
        let open_root = File::open(&root).map_err(|error| Error::at(&root, error))?;
        Ok(Self {
            tells_apart: tells_apart(&scratch.path)?,
            scratch,
            drafts: Arc::default(),
            placed,
            leftovers,
            is_remote: is_remote(&open_root),
            next: AtomicU64::new(0),
            has_export: AtomicBool::new(false),
            is_mixed: AtomicBool::new(work.join(MIXED).exists()),
            root,
            open_root,
            work,
            turn,
        })
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    /// The folder for work, and how many files and folders of others are in it. An export
    /// that was stopped leaves its unfinished files there.
    pub fn leftovers(&self) -> Option<(&Path, usize)> {
        (self.leftovers > 0).then_some((&self.work, self.leftovers))
    }

    /// Ends the export at once, and removes its unfinished files. A thread can still have
    /// this value and copy a file. Its next step fails then.
    pub fn abandon(&self) {
        self.drafts.close();
        let doubtful = self.drafts.has_doubtful();
        self.scratch.has_doubtful.store(doubtful, Ordering::Relaxed);
        self.scratch.remove();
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

    /// The target has an export already.
    pub fn mark_as_export(&self) {
        self.has_export.store(true, Ordering::Relaxed);
    }

    pub fn began_empty(&self) -> bool {
        fs::symlink_metadata(self.work.join(EMPTY_START)).is_ok_and(|stat| stat.is_file())
    }

    pub fn unfinished_folder(&self) -> bool {
        self.began_empty() || self.work.join(OTHER_START).exists() || self.is_mixed()
    }

    /// Record the initial state only after the caller has checked the target.
    pub fn begin_folder(&self, empty: bool) -> Result<(), Error> {
        if !self.unfinished_folder() {
            let path = self
                .work
                .join(if empty { EMPTY_START } else { OTHER_START });
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(FILE_MODE)
                .open(&path)
                .map_err(|error| Error::at(path, error))?;
        }
        Ok(())
    }

    /// Whether the target has a complete export.
    pub fn is_export(&self) -> bool {
        self.has_export.load(Ordering::Relaxed) && !self.is_mixed()
    }

    /// Whether the last export has stopped while the names changed. Its manifest says nothing
    /// about the files then.
    pub fn is_mixed(&self) -> bool {
        self.is_mixed.load(Ordering::Relaxed)
    }

    /// A new file for text. The caller gives it to [`Self::seal`].
    pub fn create(&self) -> Result<(PathBuf, File), Error> {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let path = self.scratch.path.join(number.to_string());
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        let file = self.drafts.create(&path, options.mode(FILE_MODE))?;
        Ok((path, file))
    }

    /// Copies everything. The copy gets the time `modified` if the disk allows it.
    pub fn copy(
        &self,
        source: &mut impl Read,
        modified: Option<SystemTime>,
    ) -> Result<(ExportFile, StoredFile), Error> {
        let (path, mut file) = self.create()?;
        let new = self.unplaced(path);
        let stored = copy(source, &mut file).map_err(|error| match error {
            CopyError::Read(source) => Error::ReadSource(source),
            CopyError::Write(source) => Error::at(&new.path, source),
        })?;
        if let Some(modified) = modified {
            let _ = file.set_modified(modified);
        }
        self.settle(&new.path, &file)?;
        let content = Content::Known(stored.clone());
        self.drafts.seal(&new.path, &file, content)?;
        Ok((new, stored))
    }

    /// The same for a short text.
    pub fn write(&self, text: &[u8]) -> Result<(ExportFile, StoredFile), Error> {
        self.copy(&mut &*text, None)
    }

    /// Takes a file from [`Self::create`] that has its content.
    pub fn seal(&self, path: PathBuf, file: &File) -> Result<ExportFile, Error> {
        self.seal_with(path, file, Content::Read)
    }

    fn seal_with(&self, path: PathBuf, file: &File, content: Content) -> Result<ExportFile, Error> {
        let new = self.unplaced(path);
        self.settle(&new.path, file)?;
        self.drafts.seal(&new.path, file, content)?;
        Ok(new)
    }

    fn unplaced(&self, path: PathBuf) -> ExportFile {
        ExportFile {
            path,
            drafts: Arc::clone(&self.drafts),
            is_placed: false,
        }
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
        self.drafts.check(&new.path)?;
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
    pub fn place(&self, mut new: ExportFile, name: &str, waits: bool) -> Result<(), Error> {
        let place = Place::new(&self.root, name)?;
        if !waits {
            let folder = place.create_folder_with(FOLDER_MODE)?;
            if !place.exists(&folder)? {
                self.placed.note(&new.line(name))?;
                return new.rename(&place, &folder);
            }
        }
        let waiting = self.scratch.path.join(WAITING);
        create_own(&waiting)?;
        let place = Place::new(&waiting, name)?;
        let folder = place.create_folder_with(FOLDER_MODE)?;
        self.drafts.stage(&new.path, &place, &folder)?;
        new.is_placed = true;
        Ok(())
    }

    /// Ends the export: the waiting files replace the old ones, and then the files of `last`
    /// get their names, in this order.
    ///
    /// A kill during this leaves files of both exports, and so does an error that nobody could
    /// see before. The next run repairs it.
    pub fn publish(&self, last: Vec<(ExportFile, &str)>) -> Result<(), Error> {
        self.publish_then(last, || Ok(()))
    }

    /// The same with another change of the target that belongs to the export. If it fails, the
    /// next export does not believe the manifest either.
    pub fn publish_then(
        &self,
        last: Vec<(ExportFile, &str)>,
        then: impl FnOnce() -> Result<(), Error>,
    ) -> Result<(), Error> {
        // Nothing in the target changes before all of this is right.
        self.check_turn()?;
        self.scratch.check()?;
        let waiting = self.waiting()?;
        for (new, _) in &last {
            self.drafts.check(&new.path)?;
        }
        for (_, name) in &waiting {
            self.look(name)?;
        }
        for (_, name) in &last {
            self.look(name)?;
        }
        let folders = waiting.iter().map(|(_, name)| name);
        self.try_folders(
            folders.map(|name| name.rsplit_once('/').map_or("", |(folder, _)| folder)),
        )?;
        let mut lines = String::new();
        for (path, name) in &waiting {
            if let Some(sha256) = self.drafts.sha256(path) {
                lines += &written_line(name, &sha256);
            }
        }
        lines.extend(last.iter().map(|(new, name)| new.line(name)));
        self.placed.note(&lines)?;
        let mark = self.work.join(MIXED);
        if self.is_mixed() {
            check_mark(&mark)?;
            if !mark.exists() {
                return Err(Error::ExportChanged { path: mark });
            }
        } else {
            File::create_new(&mark).map_err(|error| Error::at(&mark, error))?;
        }
        self.sync()?;
        self.is_mixed.store(true, Ordering::Relaxed);
        let replaced = self.replace(&waiting, last).and_then(|()| then());
        replaced.map_err(|source| Error::ExportMixed {
            path: self.root.clone(),
            source: Box::new(source),
        })?;
        // Without the mark, the next export believes the manifest. With it, it reads more.
        if check_mark(&mark).is_ok() && fs::remove_file(&mark).is_ok() {
            self.is_mixed.store(false, Ordering::Relaxed);
        }
        self.mark_as_export();
        Ok(())
    }

    /// Gives the names and the checksums of the files that got their names since the last
    /// complete export. Some of them can be missing.
    pub fn each_placed(&self, take: &mut dyn FnMut(&str, &str)) -> Result<(), Error> {
        self.placed.each(take)
    }

    /// After [`Self::publish`], if the export has a list of all these files.
    pub fn forget_placed(&self) {
        self.placed.forget();
    }

    fn replace(
        &self,
        waiting: &[(PathBuf, String)],
        last: Vec<(ExportFile, &str)>,
    ) -> Result<(), Error> {
        for (path, name) in waiting {
            let place = Place::new(&self.root, name)?;
            let folder = place.create_folder_with(FOLDER_MODE)?;
            self.drafts.publish(path, &place, &folder)?;
        }
        if !waiting.is_empty() {
            self.sync()?;
        }
        for (new, name) in last {
            let place = Place::new(&self.root, name)?;
            new.rename(&place, &place.open_folder()?)?;
        }
        self.sync()
    }

    /// The files that wait for the end, and their names in the target.
    fn waiting(&self) -> Result<Vec<(PathBuf, String)>, Error> {
        self.drafts.below(&self.scratch.path.join(WAITING))
    }

    /// Whether this export still has the lock that the next one looks at.
    fn check_turn(&self) -> Result<(), Error> {
        let path = self.work.join(TURN);
        let own = self.turn.metadata();
        match (look(&path)?, own.map_err(|error| Error::at(&path, error))?) {
            (Some(here), own) if is_one(&here, &own) => Ok(()),
            _ => Err(Error::ExportChanged { path }),
        }
    }

    /// Looks whether files in these folders can get other names. An error is no harm yet.
    fn try_folders<'a>(&self, folders: impl Iterator<Item = &'a str>) -> Result<(), Error> {
        let trials = folders.collect::<BTreeSet<_>>().into_iter().map(|folder| {
            let slash = if folder.is_empty() { "" } else { "/" };
            let name = format!("{folder}{slash}{TRIAL}-{}", uuid::Uuid::new_v4());
            (folder, name)
        });
        let trials: Vec<_> = trials.collect();
        // A kill can leave one of them, and the next export has to know that it is no file of
        // the user.
        let nothing = StoredFile::copy_from(&mut io::empty(), &mut io::sink());
        let nothing = nothing.map_err(|error| Error::at(&self.root, error))?;
        let lines = trials
            .iter()
            .map(|(_, name)| written_line(name, &nothing.sha256));
        let had_notes = self.placed.is_there();
        self.placed.note(&lines.collect::<String>())?;
        let tried = trials
            .iter()
            .try_for_each(|(folder, name)| self.try_folder(folder, name));
        // An export that stops here leaves the target as it was.
        let is_gone = |(_, name): &(_, String)| matches!(look(&self.root.join(name)), Ok(None));
        if tried.is_err() && !had_notes && trials.iter().all(is_gone) {
            self.placed.forget();
        }
        tried
    }

    fn try_folder(&self, folder: &str, trial: &str) -> Result<(), Error> {
        let place = Place::new(&self.root, trial)?;
        let open = place.create_folder_with(FOLDER_MODE)?;
        let failed = |errno: Errno| Error::at(self.root.join(folder), errno);
        let flags =
            OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        openat(&open, place.file, flags, Mode::RUSR | Mode::WUSR).map_err(failed)?;
        unlinkat(&open, place.file, AtFlags::empty()).map_err(failed)
    }

    /// Takes a file away that has the name of a file of this export, but is not that file. If no
    /// earlier export has written it, it gets another name, and this gives the new one.
    pub fn remove_old(&self, name: &str, old: &dyn OldFiles) -> Result<Option<PathBuf>, Error> {
        let place = Place::new(&self.root, name)?;
        let folder = match place.open_folder() {
            Err(Error::Missing { .. } | Error::OtherUnicodeForm { .. }) => return Ok(None),
            folder => folder?,
        };
        if !place.exists(&folder)? {
            return Ok(None);
        }
        let mut walk = Walk::new(self)?;
        if walk.delete_file(&folder, Path::new(place.file), Path::new(name), old) {
            return Ok(None);
        }
        if let Some(problem) = walk.cleaned.problems.pop() {
            return Err(problem);
        }
        let (stem, extension) = place.file.rsplit_once('.').unwrap_or((place.file, "old"));
        let end = format!(".kept-{}.{extension}", uuid::Uuid::new_v4());
        let stem = &stem[..stem.floor_char_boundary(LONGEST_NAME.saturating_sub(end.len()))];
        let new = format!("{stem}{end}");
        renameat(&folder, place.file, &folder, new.as_str())
            .map_err(|errno| Error::at(place.path(), errno))?;
        Ok(Some(Path::new(name).with_file_name(new)))
    }

    /// Everything that was written is on the disk after this, also the names.
    fn sync(&self) -> Result<(), Error> {
        let failed = |error: io::Error| Error::at(&self.root, error);
        #[cfg(any(target_os = "linux", target_os = "android"))]
        rustix::fs::syncfs(&self.open_root).map_err(|errno| failed(errno.into()))?;
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        rustix::fs::sync();
        sync_folder(&self.open_root).map_err(failed)
    }

    /// Whether the target has files that are not from an export: then a deletion would take
    /// something that the user did not mean.
    pub fn others(&self) -> Result<Option<PathBuf>, Error> {
        let failed = |error| Error::at(&self.root, error);
        for entry in fs::read_dir(&self.root).map_err(failed)? {
            let name = entry.map_err(failed)?.file_name();
            let known = name.to_str().unwrap_or_default();
            if known != EXPORT_WORK && !is_of_the_system(known) {
                return Ok(Some(self.root.join(name)));
            }
        }
        Ok(None)
    }

    /// Refuses a target with the documents of an archive in it, at any depth. A mount can
    /// lead there under another path than the one of the settings.
    pub fn refuse_archive(&self) -> Result<(), Error> {
        let mut walk = Walk::new(self)?;
        walk.look_for_archive(&self.open_root()?, Path::new(""))
    }

    /// Deletes the files of earlier exports that this one does not need, and the folders that
    /// are empty then. Everything else stays.
    pub fn delete_old(&self, old: &dyn OldFiles) -> Result<Cleaned, Error> {
        let mut walk = Walk::new(self)?;
        walk.look_for_archive(&self.open_root()?, Path::new(""))?;
        walk.delete_in(&self.open_root()?, Path::new(""), old)?;
        Ok(walk.cleaned)
    }

    fn open_root(&self) -> Result<File, Error> {
        File::open(&self.root).map_err(|error| Error::at(&self.root, error))
    }
}

impl ExportFile {
    fn rename(mut self, place: &Place<'_>, folder: &File) -> Result<(), Error> {
        self.drafts.publish(&self.path, place, folder)?;
        self.is_placed = true;
        Ok(())
    }

    /// The checksum of its content.
    pub fn sha256(&self) -> Option<String> {
        self.drafts.sha256(&self.path)
    }

    fn line(&self, name: &str) -> String {
        let sha256 = self.sha256();
        sha256.map_or_else(String::new, |sha256| written_line(name, &sha256))
    }
}

impl Drop for ExportFolder {
    /// Removes only what this run has made.
    fn drop(&mut self) {
        self.abandon();
        if *self.has_export.get_mut() && !*self.is_mixed.get_mut() {
            for name in [EMPTY_START, OTHER_START] {
                let path = self.work.join(name);
                if check_mark(&path).is_ok() {
                    let _ = fs::remove_file(path);
                }
            }
            let lock = self.work.join(TURN);
            if self.check_turn().is_ok() && check_mark(&lock).is_ok() {
                let _ = fs::remove_file(lock);
            }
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
        old: &dyn OldFiles,
    ) -> Result<bool, Error> {
        let mut is_empty = true;
        for (name, is_folder) in self.entries(folder, below)? {
            let path = below.join(&name);
            let known = path.to_str();
            let is_of_the_system = name.to_str().is_some_and(is_of_the_system);
            if is_of_the_system || !is_folder && known.is_some_and(|name| old.is_needed(name)) {
                is_empty = false;
                continue;
            }
            is_empty &= match is_folder {
                true => self.delete_folder(folder, &name, &path, old)?,
                false => self.delete_file(folder, &name, &path, old),
            };
        }
        Ok(is_empty)
    }

    /// Goes through a folder, and removes it if an export has made it and nothing is left in it.
    /// Another empty folder is from somebody else. The result says whether it is gone.
    fn delete_folder(
        &mut self,
        folder: &File,
        name: &Path,
        path: &Path,
        old: &dyn OldFiles,
    ) -> Result<bool, Error> {
        let is_old = path.to_str().is_some_and(|name| old.has_folder(name));
        let open = match self.open(folder, name, path) {
            Ok(Some(open)) => open,
            Ok(None) => {
                self.cleaned.other_disks.push(self.root.join(path));
                return Ok(false);
            }
            Err(Error::Missing { .. }) => return Ok(true),
            Err(error) => {
                // Nothing in a folder of somebody else has to go.
                if is_old {
                    self.cleaned.problems.push(error);
                }
                return Ok(false);
            }
        };
        let is_empty = self.delete_in(&open, path, old)?;
        Ok(is_empty && is_old && self.unlink(folder, name, path, AtFlags::REMOVEDIR))
    }

    /// Removes a file only if an earlier export has written it with this name and this content.
    /// The result says whether it is gone.
    fn delete_file(&mut self, folder: &File, name: &Path, path: &Path, old: &dyn OldFiles) -> bool {
        let known = path.to_str().filter(|name| old.has_name(name));
        let is_old = match known.map(|known| is_old_file(folder, name, known, old)) {
            Some(Ok(is_old)) => is_old,
            Some(Err(Errno::NOENT)) => return true,
            Some(Err(errno)) => {
                let error = Error::at(self.root.join(path), errno);
                self.cleaned.problems.push(error);
                return false;
            }
            None => false,
        };
        if !is_old {
            self.cleaned.kept += 1;
            if self.cleaned.examples.len() < EXAMPLES {
                self.cleaned.examples.push(path.into());
            }
            return false;
        }
        let is_gone = self.unlink(folder, name, path, AtFlags::empty());
        self.cleaned.files += u64::from(is_gone);
        is_gone
    }

    fn unlink(&mut self, folder: &File, name: &Path, path: &Path, flags: AtFlags) -> bool {
        match unlinkat(folder, name, flags) {
            Ok(()) | Err(Errno::NOENT) => true,
            Err(errno) => {
                let error = Error::at(self.root.join(path), errno);
                self.cleaned.problems.push(error);
                false
            }
        }
    }
}

/// Reads the whole file, and looks whether it is still the same one after that. A second name
/// is no reason to keep it: many a backup makes copies with hard links, and they stay.
fn is_old_file(folder: &File, name: &Path, known: &str, old: &dyn OldFiles) -> Result<bool, Errno> {
    let open = match openat(folder, name, OPEN_FILE, Mode::empty()) {
        // A link is never from an export.
        Err(Errno::LOOP) => return Ok(false),
        open => open?,
    };
    let mut file = File::from(open);
    let before = fstat(&file)?;
    if FileType::from_raw_mode(before.st_mode) != FileType::RegularFile {
        return Ok(false);
    }
    let content = copy(&mut file, &mut io::sink());
    let content = content.map_err(|(CopyError::Read(error) | CopyError::Write(error))| {
        Errno::from_io_error(&error).unwrap_or(Errno::IO)
    })?;
    let look = |file: &Stat| {
        (
            file.st_dev,
            file.st_ino,
            file.st_size,
            (file.st_mtime, file.st_mtime_nsec),
            (file.st_ctime, file.st_ctime_nsec),
        )
    };
    if !old.has_file(known, &content.sha256) {
        return Ok(false);
    }
    // Somebody can have written into it meanwhile, or put another one there.
    let now = statat(folder, name, AtFlags::SYMLINK_NOFOLLOW)?;
    Ok(look(&before) == look(&now))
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
        check_mark(&place)?;
        match try_lock(&place) {
            Ok(Some(turn)) => return Ok(turn),
            // The other export has ended, and has removed the folder.
            Ok(None) | Err(Error::Missing { .. }) => std::thread::sleep(LOCK_RETRY),
            Err(error) => return Err(error),
        }
    }
    Err(Error::ExportRuns { path: root.into() })
}

/// The marks of an export are empty. A link or a file with data is from somebody else, and
/// writing or deleting it could take something from them.
fn check_mark(path: &Path) -> Result<(), Error> {
    match look(path)? {
        Some(file) if !file.is_file() || file.nlink() > 1 || file.len() > 0 => {
            Err(Error::NotAnExportMark {
                path: path.into(),
                // Without this one, the next export would believe the manifest of a folder
                // that can have files of two exports.
                is_needed: path.ends_with(MIXED),
            })
        }
        _ => Ok(()),
    }
}

/// What has this name now, if anything has it. No link is followed.
fn look(path: &Path) -> Result<Option<fs::Metadata>, Error> {
    match fs::symlink_metadata(path) {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::at(path, error)),
    }
}

fn is_one(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

/// How many files and folders are in the folder for work beside the marks and the files of
/// the system. The empty folder of a run that was stopped goes away.
fn leftovers(work: &Path) -> Result<usize, Error> {
    let failed = |error| Error::at(work, error);
    let mut count = 0;
    for entry in fs::read_dir(work).map_err(failed)? {
        let name = entry.map_err(failed)?.file_name();
        let known = name.to_str().unwrap_or_default();
        if MARKS.contains(&known) || known == PLACED || is_of_the_system(known) {
            continue;
        }
        // The system refuses it for a folder with something in it, and for a file.
        let is_of_a_run = uuid::Uuid::parse_str(known).is_ok();
        if !(is_of_a_run && fs::remove_dir(work.join(&name)).is_ok()) {
            count += 1;
        }
    }
    Ok(count)
}

/// The folder for the unfinished files of one run. Its name is new, so what a stopped run has
/// left never becomes a part of a later export.
#[derive(Debug)]
struct Scratch {
    path: PathBuf,
    directory: File,
    /// See [`Drafts::has_doubtful`].
    has_doubtful: AtomicBool,
}

impl Scratch {
    fn create(work: &Path) -> Result<Self, Error> {
        let path = work.join(uuid::Uuid::new_v4().to_string());
        DirBuilder::new()
            .mode(FOLDER_MODE)
            .create(&path)
            .map_err(|error| Error::at(&path, error))?;
        let directory = File::open(&path).map_err(|error| Error::at(&path, error))?;
        Ok(Self {
            path,
            directory,
            has_doubtful: AtomicBool::new(false),
        })
    }

    /// Whether the path still leads to the folder that this run has made.
    fn check(&self) -> Result<(), Error> {
        let own = self.directory.metadata();
        let own = own.map_err(|error| Error::at(&self.path, error))?;
        match look(&self.path)? {
            Some(here) if here.is_dir() && is_one(&here, &own) => Ok(()),
            _ => Err(Error::ExportChanged {
                path: self.path.clone(),
            }),
        }
    }

    /// The files of the run are gone already. If something else is there, the folder stays.
    fn remove(&self) {
        if self.check().is_ok() {
            let extra = match self.has_doubtful.load(Ordering::Relaxed) {
                true => Extra::Nothing,
                false => Extra::OfTheSystem,
            };
            guard::remove_empty_folders(&self.directory, extra);
            let _ = fs::remove_dir(&self.path);
        }
    }
}

impl Drop for Scratch {
    /// An export can also end before it has begun, for example on a disk without rights.
    fn drop(&mut self) {
        self.remove();
    }
}

/// Looks whether the disk takes other forms of a name for the same one.
fn tells_apart(work: &Path) -> Result<bool, Error> {
    let name = work.join("name-\u{c4}");
    File::create_new(&name).map_err(|error| Error::at(&name, error))?;
    let mut others = ["NAME-\u{c4}", "name-\u{e4}", "name-A\u{308}"].into_iter();
    let is_one = others.any(|other| work.join(other).symlink_metadata().is_ok());
    fs::remove_file(&name).map_err(|error| Error::at(&name, error))?;
    Ok(!is_one)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn changed_drafts_stop_before_the_first_replacement() {
        let names = ["a", "b", "c", "manifest.json"];
        for changed in names {
            let target = tempfile::tempdir().unwrap();
            let folder = ExportFolder::open(target.path()).unwrap();
            for name in names {
                fs::write(target.path().join(name), b"old").unwrap();
            }
            for name in &names[..3] {
                let new = folder.write(b"new").unwrap().0;
                folder.place(new, name, true).unwrap();
            }
            let records = folder.write(b"new").unwrap().0;
            let changed = match changed {
                "manifest.json" => records.path.clone(),
                name => folder.scratch.path.join(WAITING).join(name),
            };
            fs::write(&changed, b"keep this change").unwrap();
            let result = folder.publish(vec![(records, "manifest.json")]);
            assert!(matches!(result, Err(Error::ExportChanged { .. })));
            assert!(!folder.is_mixed());
            drop(folder);
            assert_eq!(fs::read(changed).unwrap(), b"keep this change");
            for name in names {
                assert_eq!(fs::read(target.path().join(name)).unwrap(), b"old");
            }
        }
    }

    #[test]
    fn a_changed_draft_is_not_compared_with_the_last_export() {
        let target = tempfile::tempdir().unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        fs::write(target.path().join("manifest.json"), b"old").unwrap();
        let (new, _) = folder.write(b"new").unwrap();
        fs::write(&new.path, b"old").unwrap();
        assert!(folder.has_same("manifest.json", &new).is_err());
    }

    /// With the folders of the media directory in it, a name can be like one of a storage server.
    #[test]
    fn a_changed_draft_stays_also_under_a_name_of_the_system() {
        let target = tempfile::tempdir().unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        let place = |name: &str| {
            let new = folder.write(b"new").unwrap().0;
            folder.place(new, name, true).unwrap();
            folder.scratch.path.join(WAITING).join(name)
        };
        let [own, changed] = [place("Bills/a.pdf"), place("lost+found/b.pdf")];
        fs::write(&changed, b"keep this change").unwrap();
        drop(folder);
        assert!(!own.exists());
        assert_eq!(fs::read(changed).unwrap(), b"keep this change");
    }

    #[test]
    fn only_the_mark_of_a_mixed_folder_has_to_come_back() {
        for (mark, is_needed) in [(TURN, false), (MIXED, true), (EMPTY_START, false)] {
            let target = tempfile::tempdir().unwrap();
            let work = target.path().join(EXPORT_WORK);
            fs::create_dir(&work).unwrap();
            fs::write(work.join(mark), b"x").unwrap();
            let error = ExportFolder::open(target.path()).unwrap_err().to_string();
            assert_eq!(error.contains("put a new empty file"), is_needed, "{error}");
        }
    }

    /// A thread that copies a file still has the folder when a signal ends the export.
    #[test]
    fn an_abandoned_export_leaves_nothing_behind() {
        let target = tempfile::tempdir().unwrap();
        let folder = Arc::new(ExportFolder::open(target.path()).unwrap());
        let busy = Arc::clone(&folder);
        let waiting = folder.write(b"waiting").unwrap().0;
        folder.place(waiting, "deep/a.txt", true).unwrap();
        let (path, file) = busy.create().unwrap();
        folder.abandon();
        assert!(!busy.scratch.path.exists());
        assert!(busy.seal(path, &file).is_err());
        assert!(busy.write(b"late").is_err());
        drop((folder, busy));
        let folder = ExportFolder::open(target.path()).unwrap();
        assert!(folder.leftovers().is_none());
    }

    #[test]
    fn a_replaced_lock_cannot_authorize_a_publication() {
        let target = tempfile::tempdir().unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        let records = folder.write(b"manifest").unwrap().0;
        folder.mark_as_export();
        let lock = folder.work.join(TURN);
        fs::remove_file(&lock).unwrap();
        File::create_new(&lock).unwrap();
        assert!(folder.publish(vec![(records, "manifest.json")]).is_err());
        drop(folder);
        assert!(lock.exists());
        assert!(!target.path().join("manifest.json").exists());
    }

    #[test]
    fn only_files_staged_by_this_run_can_enter_the_export() {
        let target = tempfile::tempdir().unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        let scratch = folder.scratch.path.clone();
        let (new, _) = folder.write(b"report").unwrap();
        folder.place(new, "report.txt", true).unwrap();
        fs::create_dir_all(scratch.join("waiting")).unwrap();
        let notes = scratch.join("waiting/notes.txt");
        fs::write(&notes, b"private").unwrap();
        folder.publish(Vec::new()).unwrap();
        drop(folder);
        assert_eq!(
            fs::read(target.path().join("report.txt")).unwrap(),
            b"report"
        );
        assert!(!target.path().join("notes.txt").exists());
        assert_eq!(fs::read(notes).unwrap(), b"private");
    }

    #[test]
    fn the_export_never_installs_a_replacement_for_a_draft() {
        let target = tempfile::tempdir().unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        let (new, _) = folder.write(b"report").unwrap();
        let path = new.path.clone();
        fs::rename(&path, target.path().join("earlier")).unwrap();
        fs::write(&path, b"private").unwrap();
        assert!(folder.place(new, "report.txt", false).is_err());
        drop(folder);
        assert_eq!(fs::read(&path).unwrap(), b"private");
        assert!(!target.path().join("report.txt").exists());
    }

    #[test]
    fn a_replacement_work_area_cannot_supply_or_lose_files() {
        for linked in [false, true] {
            let target = tempfile::tempdir().unwrap();
            let folder = ExportFolder::open(target.path()).unwrap();
            let (new, _) = folder.write(b"draft").unwrap();
            let scratch = folder.scratch.path.clone();
            let old = target.path().join("moved");
            fs::rename(&scratch, &old).unwrap();
            let other = tempfile::tempdir().unwrap();
            if linked {
                std::os::unix::fs::symlink(other.path(), &scratch).unwrap();
            } else {
                fs::create_dir(&scratch).unwrap();
            }
            fs::write(scratch.join("0"), b"keep").unwrap();
            fs::create_dir(scratch.join("waiting")).unwrap();
            let notes = scratch.join("waiting/notes.txt");
            fs::write(&notes, b"private").unwrap();
            drop(new);
            let result = folder.publish(Vec::new());
            drop(folder);
            assert!(!target.path().join("notes.txt").exists());
            assert_eq!(fs::read(notes).unwrap(), b"private");
            assert_eq!(fs::read(scratch.join("0")).unwrap(), b"keep");
            assert!(result.is_err());
        }
    }

    #[test]
    fn a_stopped_run_leaves_its_files_and_the_next_one_counts_them() {
        let target = tempfile::tempdir().unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        assert!(folder.leftovers().is_none());
        folder
            .place(folder.write(b"draft").unwrap().0, "a.txt", true)
            .unwrap();
        let left = folder.scratch.path.join(WAITING).join("a.txt");
        // A kill runs no destructor. The system then ends the lock.
        folder.turn.unlock().unwrap();
        std::mem::forget(folder);
        // Neither the files of a Mac nor the empty folder of another stopped run count.
        let work = target.path().join(EXPORT_WORK);
        fs::write(work.join("._lock"), b"x").unwrap();
        let empty = work.join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&empty).unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        assert_eq!(folder.leftovers(), Some((folder.work.as_path(), 1)));
        assert!(!empty.exists());
        folder
            .publish(vec![(folder.write(b"new").unwrap().0, "manifest.json")])
            .unwrap();
        drop(folder);
        assert_eq!(fs::read(left).unwrap(), b"draft");
        assert!(!target.path().join("a.txt").exists());
    }

    #[test]
    fn a_missing_recovery_marker_stops_publication() {
        let target = tempfile::tempdir().unwrap();
        let work = target.path().join(EXPORT_WORK);
        fs::create_dir(&work).unwrap();
        fs::write(work.join(MIXED), b"").unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        let (new, _) = folder.write(b"draft").unwrap();
        fs::remove_file(work.join(MIXED)).unwrap();
        assert!(folder.publish(vec![(new, "manifest.json")]).is_err());
        assert!(!target.path().join("manifest.json").exists());
    }

    #[test]
    fn a_zip_that_changed_after_verification_cannot_replace_the_only_backup() {
        let target = tempfile::tempdir().unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        folder.mark_as_export();
        let destination = target.path().join("current.zip");
        fs::write(&destination, b"old").unwrap();
        let (path, mut file) = folder.create().unwrap();
        std::io::Write::write_all(&mut file, b"new").unwrap();
        let sealed = folder.stage_zip(path.clone(), file).unwrap();
        let plan = folder.plan_zip("current.zip", true, |_| true).unwrap();
        fs::write(&path, b"truncated!").unwrap();
        assert!(folder.publish_zip(sealed, plan).is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"old");
    }

    #[test]
    fn a_zip_never_replaces_a_new_arrival_or_deletes_a_changed_neighbor() {
        let target = tempfile::tempdir().unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        folder.mark_as_export();
        let destination = target.path().join("current.zip");
        let neighbor = target.path().join("other.zip");
        let prepare = || folder.plan_zip("current.zip", true, |_| true).unwrap();
        let publish = |plan| {
            let (path, mut file) = folder.create().unwrap();
            std::io::Write::write_all(&mut file, b"new").unwrap();
            folder.publish_zip(folder.stage_zip(path, file).unwrap(), plan)
        };
        let empty = prepare();
        fs::write(&destination, b"arrived").unwrap();
        assert!(publish(empty).is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"arrived");
        let replacing = prepare();
        fs::write(&destination, b"changed after the check").unwrap();
        assert!(publish(replacing).is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"changed after the check");
        fs::write(&neighbor, b"old").unwrap();
        let plan = prepare();
        let other = target.path().join("other");
        fs::write(&other, b"personal").unwrap();
        fs::rename(&other, &neighbor).unwrap();
        assert_eq!(publish(plan).unwrap().files, 0);
        assert_eq!(fs::read(&destination).unwrap(), b"new");
        assert_eq!(fs::read(&neighbor).unwrap(), b"personal");
        assert_eq!(fs::read_dir(target.path()).unwrap().count(), 3);
    }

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

    /// Nobody can see each error before the first file gets its name.
    #[test]
    fn a_last_step_that_fails_leaves_a_mark() {
        let target = tempfile::tempdir().unwrap();
        let publish = |content: &str, is_ready: bool| {
            let folder = ExportFolder::open(target.path()).unwrap();
            let before = folder.is_mixed();
            let write = || folder.write(content.as_bytes()).unwrap().0;
            for name in ["a.txt", "deep/b.txt"] {
                folder.place(write(), name, true).unwrap();
            }
            let last = vec![(write(), "manifest.json")];
            let result = match is_ready {
                true => folder.publish(last),
                // Somebody changes the folder after the look.
                false => {
                    File::create(folder.work.join(MIXED)).unwrap();
                    folder.is_mixed.store(true, Ordering::Relaxed);
                    folder.replace(&folder.waiting().unwrap(), last)
                }
            };
            if result.is_ok() {
                folder.forget_placed();
            }
            (before, result.is_ok(), folder.is_export())
        };
        assert_eq!(publish("first", true), (false, true, true));
        let b = target.path().join("deep/b.txt");
        fs::remove_file(&b).unwrap();
        fs::create_dir(&b).unwrap();
        assert_eq!(publish("second", true), (false, false, false));
        let read = |name: &str| fs::read_to_string(target.path().join(name)).unwrap();
        assert_eq!([read("a.txt"), read("manifest.json")], ["first", "first"]);
        assert_eq!(publish("second", false), (false, false, false));
        assert_eq!(read("manifest.json"), "first");
        fs::remove_dir(&b).unwrap();
        assert_eq!(publish("third", true), (true, true, true));
        for name in ["a.txt", "deep/b.txt", "manifest.json"] {
            assert_eq!(read(name), "third", "{name}");
        }
        assert!(!target.path().join(EXPORT_WORK).exists());
    }

    /// The names and the contents that earlier exports have written, and the names of this one.
    struct Listed<'a>(&'a [(&'a str, &'a str)], &'a [&'a str]);

    impl OldFiles for Listed<'_> {
        fn is_needed(&self, name: &str) -> bool {
            self.1.contains(&name)
        }

        fn has_name(&self, name: &str) -> bool {
            self.0.iter().any(|(old, _)| *old == name)
        }

        fn has_file(&self, name: &str, sha256: &str) -> bool {
            self.0.iter().any(|(old, content)| {
                let content = copy(&mut content.as_bytes(), &mut io::sink());
                *old == name && content.is_ok_and(|content| content.sha256 == sha256)
            })
        }

        fn has_folder(&self, name: &str) -> bool {
            let below = format!("{name}/");
            self.0.iter().any(|(old, _)| old.starts_with(&below))
        }
    }

    /// Somebody writes into the file while the export looks at it.
    struct Busy<'a>(Listed<'a>, PathBuf);

    impl OldFiles for Busy<'_> {
        fn is_needed(&self, name: &str) -> bool {
            self.0.is_needed(name)
        }

        fn has_name(&self, name: &str) -> bool {
            self.0.has_name(name)
        }

        fn has_file(&self, name: &str, sha256: &str) -> bool {
            fs::write(&self.1, "a new note").unwrap();
            self.0.has_file(name, sha256)
        }

        fn has_folder(&self, name: &str) -> bool {
            self.0.has_folder(name)
        }
    }

    #[test]
    fn a_file_that_changes_during_the_look_stays() {
        let target = tempfile::tempdir().unwrap();
        let path = target.path().join("old.pdf");
        fs::write(&path, "old").unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        let busy = Busy(Listed(&[("old.pdf", "old")], &[]), path.clone());
        assert_eq!(folder.delete_old(&busy).unwrap().files, 0);
        assert_eq!(fs::read(path).unwrap(), b"a new note");
    }

    #[test]
    fn a_file_of_somebody_else_makes_room_and_stays() {
        let target = tempfile::tempdir().unwrap();
        let path = |name: &str| target.path().join(name);
        fs::create_dir(path("deep")).unwrap();
        for name in ["deep/old.webp", "deep/mine.webp"] {
            fs::write(path(name), "old").unwrap();
        }
        let folder = ExportFolder::open(target.path()).unwrap();
        let listed = Listed(
            &[("deep/old.webp", "old"), ("deep/mine.webp", "other")],
            &[],
        );
        for name in ["deep/old.webp", "deep/nothing.webp", "nothing/a.webp"] {
            assert_eq!(folder.remove_old(name, &listed).unwrap(), None);
        }
        let new = folder
            .remove_old("deep/mine.webp", &listed)
            .unwrap()
            .unwrap();
        assert!(!path("deep/old.webp").exists() && !path("deep/mine.webp").exists());
        let text = new.to_str().unwrap();
        assert!(text.starts_with("deep/mine.kept-") && text.ends_with(".webp"));
        assert_eq!(fs::read(target.path().join(new)).unwrap(), b"old");
        let long = "ü".repeat(125) + ".webp";
        fs::write(path(&long), "old").unwrap();
        let new = folder.remove_old(&long, &listed).unwrap().unwrap();
        assert!(target.path().join(new).exists());
    }

    /// A trash folder of another user, for example.
    #[test]
    fn only_an_unreadable_folder_with_files_of_exports_is_a_problem() {
        let target = tempfile::tempdir().unwrap();
        let folders = ["foreign", "old"].map(|name| target.path().join(name));
        let allow = |mode| {
            for folder in &folders {
                fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
            }
        };
        for folder in &folders {
            fs::create_dir(folder).unwrap();
        }
        let folder = ExportFolder::open(target.path()).unwrap();
        allow(0o000);
        let cleaned = folder.delete_old(&Listed(&[("old/a.pdf", "old")], &[]));
        allow(0o700);
        let problems = cleaned.unwrap().problems;
        assert_eq!(problems.len(), 1);
        assert!(problems[0].to_string().contains("old"), "{problems:?}");
        // A kill came after the file and before its folder.
        folder
            .delete_old(&Listed(&[("old/a.pdf", "old")], &[]))
            .unwrap();
        assert!(folders[0].exists() && !folders[1].exists());
    }

    /// Without the notes, nobody could tell the files of a killed export from others.
    #[test]
    fn each_file_is_noted_before_it_gets_its_name() {
        let target = tempfile::tempdir().unwrap();
        fs::write(target.path().join("b.txt"), "old").unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        let write = |text: &[u8]| folder.write(text).unwrap().0;
        for name in ["a.txt", "b.txt"] {
            folder.place(write(b"new"), name, false).unwrap();
        }
        let noted = || {
            let mut noted = Vec::new();
            let mut take = |name: &str, _: &str| {
                // The name of a trial file has a part that is always another one.
                let name = name.split_once(TRIAL).map_or(name, |_| TRIAL);
                noted.push(name.to_owned());
            };
            folder.each_placed(&mut take).unwrap();
            noted
        };
        assert_eq!(noted(), ["a.txt"]);
        // The last step stops at its beginning.
        File::create(folder.work.join(MIXED)).unwrap();
        assert!(
            folder
                .publish(vec![(write(b"[]"), "manifest.json")])
                .is_err()
        );
        assert_eq!(noted(), ["a.txt", TRIAL, "b.txt", "manifest.json"]);
        assert_eq!(fs::read(target.path().join("b.txt")).unwrap(), b"old");
    }

    /// What the notes of a killed export say.
    struct Noted(Vec<(String, String)>);

    impl OldFiles for Noted {
        fn is_needed(&self, _: &str) -> bool {
            false
        }

        fn has_name(&self, name: &str) -> bool {
            self.0.iter().any(|(own, _)| own == name)
        }

        fn has_file(&self, name: &str, sha256: &str) -> bool {
            self.0.contains(&(name.into(), sha256.into()))
        }

        fn has_folder(&self, _: &str) -> bool {
            false
        }
    }

    /// A kill between the two steps of a trial leaves its file in the target.
    #[test]
    fn a_trial_file_that_a_kill_leaves_goes_with_the_old_files() {
        let target = tempfile::tempdir().unwrap();
        fs::create_dir(target.path().join("deep")).unwrap();
        let noted = |folder: &ExportFolder| {
            let mut noted = Vec::new();
            let mut take = |name: &str, sha256: &str| noted.push((name.into(), sha256.into()));
            folder.each_placed(&mut take).unwrap();
            Noted(noted)
        };
        let folder = ExportFolder::open(target.path()).unwrap();
        folder.try_folders(["", "deep", ""].into_iter()).unwrap();
        assert_eq!(fs::read_dir(target.path().join("deep")).unwrap().count(), 0);
        let trials = noted(&folder).0;
        let names: Vec<_> = trials.iter().map(|(name, _)| name.as_str()).collect();
        assert!(names[0].starts_with(TRIAL) && names[1].starts_with("deep/.depaper-trial-"));
        assert_eq!(names.len(), 2);
        drop(folder);

        for name in &names {
            File::create_new(target.path().join(name)).unwrap();
        }
        // It has the name of a trial, and somebody has written something into it.
        let other = format!("{TRIAL}-of-a-user");
        fs::write(target.path().join(&other), "a note").unwrap();
        let folder = ExportFolder::open(target.path()).unwrap();
        let cleaned = folder.delete_old(&noted(&folder)).unwrap();
        assert_eq!((cleaned.files, cleaned.kept), (2, 1));
        assert!(names.iter().all(|name| !target.path().join(name).exists()));
        assert!(target.path().join(other).exists());
    }

    #[test]
    fn a_refused_trial_leaves_no_notes_and_loses_none() {
        use std::os::unix::fs::PermissionsExt;

        let target = tempfile::tempdir().unwrap();
        let closed = target.path().join("closed");
        fs::create_dir(&closed).unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o500)).unwrap();
        if File::create(closed.join("trial")).is_ok() {
            return; // root may do everything
        }
        let folder = ExportFolder::open(target.path()).unwrap();
        let notes = folder.work.join(PLACED);
        let refused = || folder.try_folders(["", "closed"].into_iter()).is_err();
        assert!(refused() && !notes.exists());
        let (new, _) = folder.write(b"new").unwrap();
        folder.place(new, "a.txt", false).unwrap();
        assert!(refused() && notes.exists());
        let mut noted = Vec::new();
        let mut take = |name: &str, _: &str| noted.push(name.to_owned());
        folder.each_placed(&mut take).unwrap();
        assert_eq!(noted[0], "a.txt");
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn only_an_unchanged_file_of_an_earlier_export_goes() {
        let target = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let path = |name: &str| target.path().join(name);
        let write = |name: &str, text: &str| {
            fs::create_dir_all(path(name).parent().unwrap()).unwrap();
            fs::write(path(name), text).unwrap();
        };
        let names = [
            "new.pdf",
            "old.pdf",
            "gone/deep/old.pdf",
            "mine/old.pdf",
            "changed.pdf",
            "longer.pdf",
            "link.pdf",
            "folder.pdf",
        ];
        for name in ["new.pdf", "old.pdf", "gone/deep/old.pdf", "mine/old.pdf"] {
            write(name, "old");
        }
        write("changed.pdf", "OLD");
        write("longer.pdf", "old and more");
        write("mine/notes.txt", "old");
        write("notes.txt", "old");
        fs::write(outside.path().join("letter"), "old").unwrap();
        std::os::unix::fs::symlink(outside.path().join("letter"), path("link.pdf")).unwrap();
        // Nobody else has this folder, but it was empty before.
        fs::create_dir(path("empty")).unwrap();
        fs::create_dir(path("folder.pdf")).unwrap();
        // A rotation of backups with hard links.
        fs::hard_link(path("old.pdf"), outside.path().join("older.pdf")).unwrap();

        let folder = ExportFolder::open(target.path()).unwrap();
        folder.mark_as_export();
        let listed = names.map(|name| (name, "old"));
        let cleaned = folder.delete_old(&Listed(&listed, &["new.pdf"])).unwrap();
        drop(folder);
        assert_eq!((cleaned.files, cleaned.kept), (3, 5));
        assert!(cleaned.problems.is_empty(), "{:?}", cleaned.problems);
        let mut examples = cleaned.examples;
        examples.sort();
        let expected = [
            "changed.pdf",
            "link.pdf",
            "longer.pdf",
            "mine/notes.txt",
            "notes.txt",
        ];
        assert_eq!(examples, expected.map(PathBuf::from));
        for name in ["old.pdf", "gone", "mine/old.pdf"] {
            assert!(!path(name).exists(), "{name}");
        }
        for name in ["new.pdf", "empty", "folder.pdf", "mine/notes.txt"] {
            assert!(path(name).exists(), "{name}");
        }
        assert_eq!(fs::read(path("changed.pdf")).unwrap(), b"OLD");
        assert!(path("link.pdf").is_symlink());
        for name in ["letter", "older.pdf"] {
            assert_eq!(fs::read(outside.path().join(name)).unwrap(), b"old");
        }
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
