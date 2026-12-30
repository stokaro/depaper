//! Makes certain that a folder of a user is no folder of Depaper itself.
//!
//! A mount can lead from the one to the other, on the same disk or over the network. A link
//! on the computer that shares the folder can do it too, and then nothing here shows it.
//! Depaper would take its stored files for new ones, and delete them after their import. So
//! it makes an empty file with a random name in the folder of the user, and looks whether
//! this name is now in one of its own folders. What appears at both places would also
//! disappear at both.
//!
//! One look answers for one folder, and says nothing about those below it.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::fd::AsFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, openat, statat, unlinkat};
use rustix::io::Errno;
use uuid::Uuid;

use crate::mounts::MountTable;
use crate::place::OPEN_FOLDER;
use crate::source::{LookFile, Position};
use crate::{SourceFolder, is_of_the_network};

const PREFIX: &str = ".depaper-look-";

/// How often a look begins again, because another server has removed the file. A server
/// does this once, at its start.
const TRIES: usize = 5;

/// Whether a file name belongs to a look. Such a file has no content.
pub fn is_look_name(name: &OsStr) -> bool {
    let random = name.as_bytes().strip_prefix(PREFIX.as_bytes());
    random.is_some_and(|random| {
        random.len() == 32 && random.iter().all(|byte| b"0123456789abcdef".contains(byte))
    })
}

fn look_name() -> OsString {
    format!("{PREFIX}{}", Uuid::new_v4().simple()).into()
}

/// Makes an empty file in a folder of a user, and removes it. If the program is killed in
/// between, the next start removes it.
pub fn try_to_write(folder: &Path) -> io::Result<()> {
    let folder = openat(CWD, folder, OPEN_FOLDER, Mode::empty())?;
    let name = look_name();
    make_file(&folder, &name)?;
    Ok(unlinkat(&folder, &*name, AtFlags::empty())?)
}

fn make_file(folder: impl AsFd, name: &OsStr) -> Result<(), Errno> {
    #[cfg(test)]
    tests::BEFORE_FILE.with_borrow(|before| before());
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
    openat(folder, name, flags, Mode::from(0o600)).map(drop)
}

/// A folder of Depaper.
#[derive(Clone, Debug)]
pub struct OwnFolder {
    pub path: PathBuf,
    /// Everything below it belongs to Depaper too. In the others, a user can have a
    /// folder of their own.
    pub is_closed: bool,
}

/// Why Depaper takes nothing from a folder.
#[derive(Debug, thiserror::Error)]
pub enum NotApart {
    #[error("{} is the folder {} of Depaper itself", folder.display(), own.display())]
    Same { folder: PathBuf, own: PathBuf },
    #[error("cannot find out whether {} is a folder of Depaper itself: {source}", folder.display())]
    Unknown { folder: PathBuf, source: io::Error },
}

impl NotApart {
    /// An error of the network says enough, and the same is true when the folder is gone.
    fn unknown(folder: &Path, source: io::Error) -> io::Error {
        if is_of_the_network(&source) || source.kind() == io::ErrorKind::NotFound {
            return source;
        }
        let folder = folder.into();
        io::Error::other(Self::Unknown { folder, source })
    }
}

/// Whether the folder takes no file at all.
fn takes_no_file(error: &io::Error) -> bool {
    use io::ErrorKind::{PermissionDenied, QuotaExceeded, ReadOnlyFilesystem, StorageFull};

    [
        PermissionDenied,
        ReadOnlyFilesystem,
        StorageFull,
        QuotaExceeded,
    ]
    .contains(&error.kind())
}

/// What somebody wants to do in a folder.
#[derive(Clone, Copy)]
enum Purpose {
    Read,
    Delete,
}

impl Purpose {
    /// The answer for a folder that nobody can test, for this reason.
    fn without_look(self, folder: SourceFolder, reason: io::Error) -> io::Result<SourceFolder> {
        match self {
            Self::Read => Ok(folder),
            Self::Delete => Err(reason),
        }
    }
}

/// Opens the folders of users, and remembers which ones are no folders of Depaper.
#[derive(Debug, Default)]
pub struct Apart {
    own: Vec<OwnFolder>,
    known: Mutex<Known>,
}

#[derive(Debug, Default)]
struct Known {
    table: MountTable,
    /// How often the table has changed.
    changes: u64,
    folders: HashMap<PathBuf, Position>,
    /// The file of a look stays there for ever, because Depaper may not delete it. A second
    /// one would stay too, so there is none, also after a change of the mounts. If the
    /// look said that this is a folder of Depaper, the answer stays with its position.
    littered: HashMap<PathBuf, Option<(Position, PathBuf)>>,
}

impl Apart {
    pub fn new(own: Vec<OwnFolder>) -> Self {
        Self {
            own,
            known: Mutex::default(),
        }
    }

    /// Opens folders below the root, or the root itself with an empty name, and makes
    /// certain that they do not belong to Depaper. `found` gets each one, or the error,
    /// which can be a [`NotApart`]. It also gets those that take no file, only for reading.
    ///
    /// All folders that nobody has looked at share one look. Its time depends on the number
    /// of folders that Depaper has. `at_own` hears when it goes on in these, and when it is
    /// back, so the caller can tell which side is slow.
    pub fn open(
        &self,
        root: &Path,
        names: Vec<PathBuf>,
        at_own: &dyn Fn(bool),
        found: impl FnMut(PathBuf, io::Result<SourceFolder>),
    ) {
        self.open_for(Purpose::Read, root, names, at_own, found);
    }

    fn open_for(
        &self,
        purpose: Purpose,
        root: &Path,
        names: Vec<PathBuf>,
        at_own: &dyn Fn(bool),
        mut found: impl FnMut(PathBuf, io::Result<SourceFolder>),
    ) {
        let mut new = Vec::new();
        for name in names {
            let folder = SourceFolder::open(root, &name);
            match folder
                .and_then(|folder| Ok((self.knows(&path_of(root, &name), &folder)?, folder)))
            {
                Ok((true, folder)) => found(name, Ok(folder)),
                Ok((false, _)) => new.push(name),
                Err(error) => found(name, Err(error)),
            }
        }
        for _ in 0..TRIES {
            if !new.is_empty() {
                new = self.look(purpose, root, new, at_own, &mut found);
            }
        }
        for name in new {
            let source = io::Error::other("another program removes the files that it needs");
            let error = NotApart::unknown(&path_of(root, &name), source);
            found(name, Err(error));
        }
    }

    /// The same for the folder that has the file with this name below the root.
    pub fn open_of_file<'a>(
        &self,
        root: &Path,
        name: &'a Path,
        at_own: &dyn Fn(bool),
    ) -> io::Result<(SourceFolder, &'a OsStr)> {
        self.open_one(Purpose::Read, root, name, at_own)
    }

    /// The same for somebody who deletes the file. A folder that takes no file gives the
    /// error for that.
    pub fn open_to_delete<'a>(
        &self,
        root: &Path,
        name: &'a Path,
    ) -> io::Result<(SourceFolder, &'a OsStr)> {
        self.open_one(Purpose::Delete, root, name, &|_| {})
    }

    fn open_one<'a>(
        &self,
        purpose: Purpose,
        root: &Path,
        name: &'a Path,
        at_own: &dyn Fn(bool),
    ) -> io::Result<(SourceFolder, &'a OsStr)> {
        let file = name.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        let folder = name.parent().unwrap_or(Path::new("")).to_owned();
        let mut answer = Err(io::ErrorKind::NotFound.into());
        let names = vec![folder];
        self.open_for(purpose, root, names, at_own, |_, folder| answer = folder);
        Ok((answer?, file))
    }

    /// Forgets the answers for everything below this folder, because it was away.
    pub fn forget(&self, root: &Path) {
        self.keep_only(root, |_| false);
    }

    /// Forgets the answers for the folders below this one that are not there any more. The
    /// next one with such a name can get the same number from the disk.
    pub fn keep_only(&self, root: &Path, is_there: impl Fn(&Path) -> bool) {
        let mut known = self.known();
        let stays = |path: &Path| path.strip_prefix(root).map_or(true, &is_there);
        known.folders.retain(|path, _| stays(path));
        // The watcher forgets the root after a refusal and tries again.
        // Keep only the refusal for the root itself across that retry.
        known
            .littered
            .retain(|path, refused| stays(path) || (path == root && refused.is_some()));
    }

    fn knows(&self, path: &Path, folder: &SourceFolder) -> io::Result<bool> {
        let position = folder.position()?;
        // What was mounted before the folder was opened is in the table now.
        Ok(self.known().folders.get(path) == Some(&position))
    }

    /// The result are the folders without an answer, because somebody else has removed the
    /// file. Perhaps this was before the search came to its folder.
    ///
    /// No folder stays open during the search. There can be more of them than a program
    /// may have open.
    fn look(
        &self,
        purpose: Purpose,
        root: &Path,
        names: Vec<PathBuf>,
        at_own: &dyn Fn(bool),
        found: &mut impl FnMut(PathBuf, io::Result<SourceFolder>),
    ) -> Vec<PathBuf> {
        let changes = self.known().changes;
        // One name for all of them needs one question in each folder of Depaper.
        let mut files = vec![look_name()];
        let mut asked = Vec::new();
        for name in names {
            let path = path_of(root, &name);
            let folder = match SourceFolder::open(root, &name) {
                Ok(folder) => folder,
                Err(error) => {
                    found(name, Err(NotApart::unknown(&path, error)));
                    continue;
                }
            };
            // A share can hang in the next calls, and nobody else may wait for it then. In
            // the line of the `match`, the lock would stay until its end.
            let littered = self.known().littered.get(&path).cloned();
            let made = match littered {
                Some(None) => Err(Errno::ACCESS),
                // Someone else can clean up the marker. Only a different
                // directory at this path calls for a new check.
                Some(Some((then, own))) if !matches!(folder.position(), Ok(now) if now != then) => {
                    let same = NotApart::Same { folder: path, own };
                    found(name, Err(io::Error::other(same)));
                    continue;
                }
                // Another folder is there now, perhaps the right one.
                Some(Some(_)) | None => make_file(&folder.0, &files[0]).map(|()| 0),
            };
            // Another name leads to the same folder.
            let made = match made {
                Err(Errno::EXIST) => {
                    let second = look_name();
                    make_file(&folder.0, &second).map(|()| {
                        files.push(second);
                        files.len() - 1
                    })
                }
                made => made,
            };
            match made.map_err(io::Error::from) {
                Ok(file) => asked.push((name, file)),
                // Reading does no harm: the archive knows its own files by their content. The
                // right to write can come at any moment, so nobody remembers this.
                Err(error) if takes_no_file(&error) => {
                    found(name, purpose.without_look(folder, error));
                }
                Err(error) => found(name, Err(NotApart::unknown(&path, error))),
            }
        }
        if asked.is_empty() {
            return Vec::new();
        }
        let mut same = Vec::new();
        at_own(true);
        let searched = self.search(&files, &mut same);
        at_own(false);
        let mut again = Vec::new();
        let single = asked.len() == 1;
        for (name, file) in asked {
            let path = path_of(root, &name);
            let answer = SourceFolder::open(root, &name).and_then(|folder| {
                // Whatever is there now, it has the file. So the answer belongs to it.
                let look = folder.take_away(&files[file])?;
                let stays = look == LookFile::Stays;
                if stays {
                    self.known().littered.insert(path.clone(), None);
                }
                // With one folder the file we just found in the archive
                // can only be this one. A second file would stay there too.
                let own = if stays && single {
                    same.first().map(PathBuf::as_path)
                } else {
                    which(&folder, &same, at_own)?
                };
                if let Some(own) = own.filter(|_| stays) {
                    let answer = (folder.position()?, own.to_owned());
                    self.known().littered.insert(path.clone(), Some(answer));
                }
                Ok((folder, look, own))
            });
            let answer = match (answer, &searched) {
                (Err(error), _) => Err(NotApart::unknown(&path, error)),
                (Ok((_, _, Some(own))), _) => {
                    let (folder, own) = (path, own.into());
                    Err(io::Error::other(NotApart::Same { folder, own }))
                }
                (Ok(_), Err((own, error))) => {
                    let source = io::Error::other(format!("{}: {error}", own.display()));
                    Err(NotApart::unknown(&path, source))
                }
                (Ok((_, LookFile::Missing, _)), _) => {
                    again.push(name);
                    continue;
                }
                (Ok((folder, LookFile::Stays, _)), _) => {
                    purpose.without_look(folder, io::ErrorKind::PermissionDenied.into())
                }
                (Ok((folder, LookFile::Removed, _)), _) => {
                    let remembered = self.remember(path, &folder, changes);
                    remembered.map(|()| folder)
                }
            };
            found(name, answer);
        }
        again
    }

    /// After a change of the mounts, the answer is only good for this time. Perhaps the
    /// search had been at the place of the change already.
    fn remember(&self, path: PathBuf, folder: &SourceFolder, changes: u64) -> io::Result<()> {
        let position = folder.position()?;
        let mut known = self.known();
        if known.changes == changes {
            known.folders.insert(path, position);
        }
        Ok(())
    }

    /// Finds the folders of Depaper that have one of these files. They cannot disappear
    /// meanwhile, because they are not empty.
    fn search(
        &self,
        files: &[OsString],
        same: &mut Vec<PathBuf>,
    ) -> Result<(), (PathBuf, io::Error)> {
        let own: HashSet<_> = self.own.iter().map(|own| &*own.path).collect();
        for root in &self.own {
            let mut open = vec![root.path.clone()];
            while let Some(path) = open.pop() {
                let mut below = root.is_closed.then_some(&mut open);
                let is_root = path == root.path;
                let has_file = look_in(&path, is_root, files, |name| {
                    let path = path.join(name);
                    // The others have their own turn. An administrator can use a link there.
                    if let Some(open) = &mut below
                        && !own.contains(&*path)
                    {
                        open.push(path);
                    }
                });
                match has_file {
                    Ok(true) => same.push(path),
                    // It has just gone, or Depaper stores nothing there. `lost+found` of a
                    // disk belongs only to the administrator.
                    Err(
                        Errno::NOENT
                        | Errno::NOTDIR
                        | Errno::LOOP
                        | Errno::STALE
                        | Errno::ACCESS
                        | Errno::PERM,
                    )
                    | Ok(false) => {}
                    Err(errno) => return Err((path, errno.into())),
                }
            }
        }
        Ok(())
    }

    /// What is known now. Linux can give all numbers of a mount to the next one, so no
    /// answer is older than the last change of the mounts.
    fn known(&self) -> MutexGuard<'_, Known> {
        // Each change is complete at once.
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if known.table.has_changed() {
            known.changes += 1;
            known.folders.clear();
        }
        known
    }
}

/// Without a slash at the end for the root itself.
fn path_of(root: &Path, name: &Path) -> PathBuf {
    match name.as_os_str().is_empty() {
        true => root.into(),
        false => root.join(name),
    }
}

/// Finds the one of these folders of Depaper that is also this folder of a user, if there
/// is one.
fn which<'a>(
    folder: &SourceFolder,
    same: &'a [PathBuf],
    at_own: &dyn Fn(bool),
) -> io::Result<Option<&'a Path>> {
    if same.is_empty() {
        return Ok(None);
    }
    let name = look_name();
    make_file(&folder.0, &name)?;
    at_own(true);
    let mut answer = Ok(None);
    for own in same {
        match statat(CWD, own.join(&name), AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => answer = Ok(Some(&**own)),
            Err(Errno::NOENT) => continue,
            Err(errno) => answer = Err(errno.into()),
        }
        break;
    }
    at_own(false);
    folder.take_away(&name)?;
    answer
}

/// Asks for each name, and calls `below` for each folder in this one. A list of the
/// files is no answer: a network share can give an old one.
fn look_in(
    path: &Path,
    is_root: bool,
    files: &[OsString],
    mut below: impl FnMut(&OsStr),
) -> Result<bool, Errno> {
    let flags = match is_root {
        true => OPEN_FOLDER,
        false => OPEN_FOLDER | OFlags::NOFOLLOW,
    };
    let folder = openat(CWD, path, flags, Mode::empty())?;
    let mut has_file = false;
    for file in files {
        match statat(&folder, &**file, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(_) => has_file = true,
            Err(Errno::NOENT) => {}
            Err(errno) => return Err(errno),
        }
    }
    for entry in Dir::new(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let kind = match entry.file_type() {
            // Not every file system says it here.
            FileType::Unknown => {
                let stat = statat(
                    CWD,
                    path.join(OsStr::from_bytes(name.to_bytes())),
                    AtFlags::SYMLINK_NOFOLLOW,
                );
                stat.map_or(FileType::Unknown, |stat| {
                    FileType::from_raw_mode(stat.st_mode)
                })
            }
            kind => kind,
        };
        if kind == FileType::Directory && ![&b"."[..], b".."].contains(&name.to_bytes()) {
            below(OsStr::from_bytes(name.to_bytes()));
        }
    }
    Ok(has_file)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::fs;
    #[cfg(target_os = "linux")]
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::sync::Arc;

    use super::*;

    thread_local! {
        /// Runs before Depaper creates a file, where a share can hang.
        pub(super) static BEFORE_FILE: RefCell<Box<dyn Fn()>> = RefCell::new(Box::new(|| {}));
    }

    /// A closed folder `originals` with a year, and `media` around it.
    fn place() -> (tempfile::TempDir, Apart) {
        let root = tempfile::tempdir().unwrap();
        for name in ["media/originals/2024/deep", "media/inbox", "consume"] {
            fs::create_dir_all(root.path().join(name)).unwrap();
        }
        let own = |name: &str, is_closed| OwnFolder {
            path: root.path().join(name),
            is_closed,
        };
        let apart = Apart::new(vec![own("media", false), own("media/originals", true)]);
        apart.known().table = MountTable::that_is_quiet();
        (root, apart)
    }

    fn open(apart: &Apart, root: &Path, names: &[&str], at_own: &dyn Fn(bool)) -> Vec<String> {
        let mut answers = Vec::new();
        let names = names.iter().map(PathBuf::from).collect();
        apart.open(root, names, at_own, |name, folder| {
            let words = match folder.map_err(io::Error::downcast::<NotApart>) {
                Ok(_) => "apart".into(),
                Err(Ok(NotApart::Same { own, .. })) => {
                    format!("is {}", own.strip_prefix(root).unwrap().display())
                }
                Err(Ok(NotApart::Unknown { .. })) => "unknown".into(),
                Err(Err(error)) => error.kind().to_string(),
            };
            answers.push(format!("{}: {words}", name.display()));
        });
        answers
    }

    /// Root can write everywhere. Linux gives each thread its own user.
    #[cfg(target_os = "linux")]
    fn as_user(work: impl FnOnce() + Send + 'static) {
        use rustix::process::{Uid, geteuid};

        let work = || {
            if geteuid().is_root() {
                let nobody = Uid::from_raw(65534);
                rustix::thread::set_thread_res_uid(nobody, nobody, nobody).unwrap();
            }
            work();
        };
        std::thread::spawn(work).join().unwrap();
    }

    #[cfg(target_os = "linux")]
    fn give(folder: &Path, mode: u32) {
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn looks(folder: &Path) -> usize {
        let names = fs::read_dir(folder).unwrap();
        let names = names.map(|entry| entry.unwrap().file_name());
        names.filter(|name| is_look_name(name)).count()
    }

    /// Without a mount, both have one path. The look does not compare paths.
    #[test]
    fn a_look_answers_for_each_folder() {
        let (root, apart) = place();
        let names = [
            "consume",
            "media",
            "media/originals",
            "media/originals/2024",
            "media/originals/2024/deep",
            // In an open folder, a user can have one of their own.
            "media/inbox",
            // Two names for one folder, as with a mount.
            "consume",
            "nowhere",
        ];
        let searches = Cell::new(0);
        let count = |is_elsewhere| searches.set(searches.get() + usize::from(is_elsewhere));
        let answers = open(&apart, root.path(), &names, &count);
        assert_eq!(
            answers,
            [
                "nowhere: entity not found",
                "consume: apart",
                "media: is media",
                "media/originals: is media/originals",
                "media/originals/2024: is media/originals/2024",
                "media/originals/2024/deep: is media/originals/2024/deep",
                "media/inbox: apart",
                "consume: apart",
            ]
        );
        // One for all, and one for each folder, because something was found.
        assert_eq!(searches.replace(0), 1 + 7);
        for name in &names[..6] {
            assert_eq!(looks(&root.path().join(name)), 0, "{name}");
        }
        // The good ones are known now, and a bad one never is.
        open(&apart, root.path(), &["consume", "media/inbox"], &count);
        assert_eq!(searches.replace(0), 0);
        open(&apart, root.path(), &["media/originals"], &count);
        assert_eq!(searches.get(), 2);
    }

    #[test]
    fn an_answer_ends_with_its_folder() {
        let (root, apart) = place();
        let consume = root.path().join("consume");
        let searches = Cell::new(0);
        let count = |is_elsewhere| searches.set(searches.get() + usize::from(is_elsewhere));
        let ask = || {
            let file = Path::new("consume/a.pdf");
            apart.open_of_file(root.path(), file, &count).unwrap();
            searches.replace(0)
        };
        assert_eq!((ask(), ask()), (1, 0));
        apart.forget(&consume);
        assert_eq!((ask(), ask()), (1, 0));
        apart.keep_only(root.path(), |name| name == "consume");
        assert_eq!(ask(), 0);
        apart.keep_only(root.path(), |name| name == "other");
        assert_eq!((ask(), ask()), (1, 0));
        // Another folder is at this place now.
        fs::rename(&consume, root.path().join("old")).unwrap();
        fs::create_dir(&consume).unwrap();
        assert_eq!((ask(), ask()), (1, 0));
        // Linux gives the numbers of a mount again after an `umount`, and only the table
        // says that the mount is another one.
        apart.known().table = MountTable::that_changes();
        assert_eq!((ask(), ask()), (1, 1));
    }

    /// The first look of a server removes what a stopped one has left, and it cannot tell
    /// that from the file of a server that looks at this moment.
    #[test]
    fn a_look_without_its_file_begins_again() {
        let (root, apart) = place();
        let consume = root.path().join("consume");
        let removals = Cell::new(0);
        let answer = |most| {
            let remove = |is_elsewhere| {
                for entry in fs::read_dir(&consume).unwrap() {
                    if is_elsewhere && removals.get() < most {
                        removals.set(removals.get() + 1);
                        fs::remove_file(entry.unwrap().path()).unwrap();
                    }
                }
            };
            let answers = open(&apart, root.path(), &["consume"], &remove);
            (answers.concat(), removals.replace(0))
        };
        assert_eq!(answer(TRIES - 1), ("consume: apart".into(), TRIES - 1));
        apart.forget(&consume);
        assert_eq!(answer(usize::MAX), ("consume: unknown".into(), TRIES));
    }

    /// The right to write can come at any time, and the mounts stay the same then.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_without_the_right_to_write_has_no_answer() {
        as_user(|| {
            let (root, apart) = place();
            let names = ["consume", "media/originals/2024"];
            let give = |mode| names.map(|name| give(&root.path().join(name), mode));
            let read = || open(&apart, root.path(), &names, &|_| {});
            let delete = |name: &str| {
                let file = Path::new(name).join("a.pdf");
                let folder = apart.open_to_delete(root.path(), &file);
                folder.map(drop).map_err(|error| error.kind())
            };
            give(0o555);
            for _ in 0..2 {
                assert_eq!(read(), ["consume: apart", "media/originals/2024: apart"]);
                assert_eq!(delete(names[0]), Err(io::ErrorKind::PermissionDenied));
                assert_eq!(delete(names[1]), Err(io::ErrorKind::PermissionDenied));
            }
            give(0o755);
            let is_own = "media/originals/2024: is media/originals/2024";
            assert_eq!(read(), ["consume: apart", is_own]);
            assert_eq!(delete(names[0]), Ok(()));
            assert_eq!(delete(names[1]), Err(io::ErrorKind::Other));
        });
    }

    /// Somebody can create a file there and not delete it, so there is no second look.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_of_depaper_stays_refused_until_another_one_is_there() {
        as_user(|| {
            let (root, apart) = place();
            let (scans, own) = (root.path().join("scans"), "media/originals/2024");
            let originals = root.path().join(own);
            symlink(&originals, &scans).unwrap();
            // The right to write is there only while a file is new.
            let folder = originals.clone();
            BEFORE_FILE.set(Box::new(move || give(&folder, 0o755)));
            let after_file = |_| give(&originals, 0o555);
            let read = || {
                let mut answer = None;
                apart.open(&scans, vec!["".into()], &after_file, |_, folder| {
                    answer = Some(folder.map(drop).map_err(|error| error.to_string()));
                });
                answer.unwrap()
            };
            let refused = read().unwrap_err();
            assert!(refused.ends_with(" of Depaper itself"), "{refused}");
            // The watcher forgets the root after a failed scan. Simulate an
            // hour at one scan per second, including changes to the mounts.
            apart.known().table = MountTable::that_changes();
            for attempt in 1..=3600 {
                apart.forget(&scans);
                assert_eq!(read().unwrap_err(), refused);
                if attempt == 1 || attempt == 3600 {
                    assert_eq!(looks(&originals), 1, "retry {attempt}");
                }
            }
            assert!(apart.open_to_delete(&scans, Path::new("one.pdf")).is_err());
            assert_eq!(looks(&originals), 1);
            // A second watcher may clear the marker. Without write access
            // we still know this is the same archive directory.
            BEFORE_FILE.set(Box::new(|| {}));
            give(&originals, 0o755);
            for entry in fs::read_dir(&originals).unwrap() {
                let entry = entry.unwrap();
                if is_look_name(&entry.file_name()) {
                    fs::remove_file(entry.path()).unwrap();
                }
            }
            give(&originals, 0o555);
            apart.forget(&scans);
            assert_eq!(read().unwrap_err(), refused);
            assert_eq!(looks(&originals), 0);
            fs::remove_file(&scans).unwrap();
            symlink(root.path().join("consume"), &scans).unwrap();
            assert_eq!(read(), Ok(()));
            give(&originals, 0o755);
        });
    }

    /// Depaper could not delete the file of the first look, and there is no second one.
    #[test]
    fn a_folder_gets_no_second_file_that_stays() {
        let (root, apart) = place();
        let file = Path::new("consume/a.pdf");
        let littered = root.path().join("consume");
        apart.known().littered.insert(littered, None);
        apart.known().table = MountTable::that_changes();
        for _ in 0..2 {
            let no_search = |_| panic!("there is no file to look for");
            apart.open_of_file(root.path(), file, &no_search).unwrap();
            let error = apart.open_to_delete(root.path(), file).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        }
        assert_eq!(looks(&root.path().join("consume")), 0);
        // Another folder can be there later.
        apart.forget(root.path());
        apart.open_to_delete(root.path(), file).unwrap();
    }

    /// The watcher and all other folders need this lock.
    #[test]
    fn a_share_that_hangs_has_no_lock() {
        let (root, apart) = place();
        let apart = Arc::new(apart);
        let (tried, seen) = (Arc::new(Mutex::new(0)), Arc::clone(&apart));
        let count = Arc::clone(&tried);
        BEFORE_FILE.set(Box::new(move || {
            assert!(seen.known.try_lock().is_ok());
            *count.lock().unwrap() += 1;
        }));
        let names = ["consume", "media/originals/2024"];
        let answers = open(&apart, root.path(), &names, &|_| {});
        let own = "media/originals/2024: is media/originals/2024";
        assert_eq!(answers, ["consume: apart", own]);
        // One for each folder, and one more for the folder of the archive.
        assert!(*tried.lock().unwrap() >= 3);
    }

    #[test]
    fn a_try_to_write_leaves_nothing() {
        let (root, _) = place();
        let consume = root.path().join("consume");
        try_to_write(&consume).unwrap();
        assert!(fs::read_dir(&consume).unwrap().next().is_none());
        let error = try_to_write(&root.path().join("nowhere")).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
