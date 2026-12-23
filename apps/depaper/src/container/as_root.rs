//! Creates the folders of the installation as root, and gives them and the
//! files in them to the user of the container.
//!
//! That user can write to many of these places, and so can other people if a
//! folder is in a share. A link of theirs must not lead root to another place,
//! for example to `/etc`. So this opens a path part by part and never follows a
//! link that somebody other than root can have made. It then works only with
//! what is open. Nobody can put something else there between the look at a file
//! and the change of its owner.

use std::ffi::{CStr, OsStr, OsString};
use std::io;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use depaper_config::ContainerFolder;
use rustix::fs::{
    AtFlags, CWD, Dir, FileType, Gid, Mode, OFlags, Stat, Uid, chownat, fstat, mkdirat, openat,
    readlinkat, stat, statat,
};
use rustix::io::Errno;

use super::Owner;

/// Opens the place itself, also if it is a link. Nothing can be read from it.
const HANDLE: OFlags = OFlags::PATH.union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC);
const FOLDER: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

const MOST_LINKS: usize = 40;

const SECOND_NAME: &str = "it has a second name, which can be in a place of somebody else, because \
     fs.protected_hardlinks is off in this Linux";

/// More folders inside of each other can use up the memory for the calls, or the
/// 1,024 open files that a process often has. Each level needs two.
const DEEPEST: usize = 400;

/// A wrong setting must not give the system of the container away. The file
/// with the settings can be in a folder that others can write to. `/bin` and
/// `/lib` lead to `/usr`.
const SYSTEM: [&str; 8] = [
    "/boot", "/dev", "/etc", "/proc", "/root", "/run", "/sys", "/usr",
];
/// These are part of the system too, but what is in them is not.
const BORDERS: [&str; 3] = ["/", "/usr/src", "/dev/shm"];

/// Why root leaves a folder as it is.
#[derive(Debug, PartialEq)]
enum Refusal {
    /// Somebody other than root can have made this link.
    Link(PathBuf),
    System,
    Failed(PathBuf, Errno),
}

struct Opened {
    folder: OwnedFd,
    is_new: bool,
}

/// Creates the folder if it is missing, and changes the owner of everything in
/// it, where it is wrong. Says whether the folder is new.
pub fn prepare(folder: &ContainerFolder, owner: Owner) -> bool {
    let path = &folder.path;
    let Opened { folder, is_new } = match open(path, super::mode(folder), Uid::ROOT) {
        Ok(opened) => opened,
        Err(refusal) => {
            warn(folder, &refusal);
            return false;
        }
    };
    let mut work = Work {
        owner,
        path: path.clone(),
        depth: 0,
        names_are_safe: names_are_safe(),
        changed: 0,
        failed: 0,
        example: None,
    };
    work.give(&folder);
    if work.changed > 0 {
        tracing::info!(
            "{} files and folders in {path:?} belong to {owner} now",
            work.changed
        );
    }
    if let Some((example, reason)) = work.example {
        tracing::warn!(
            "{} files and folders in {path:?} cannot be given to {owner}, for example \
             {example:?}: {reason}",
            work.failed
        );
    }
    is_new
}

/// The owner of the old SQLite database, or of its folder. Root is no answer:
/// the check of the old data must not run as root.
pub fn owner_of_archive(folders: &[ContainerFolder]) -> Option<Owner> {
    let is_data = |folder: &&ContainerFolder| folder.setting == Some("PAPERLESS_DATA_DIR");
    let data = &folders.iter().find(is_data)?.path;
    [data.join("db.sqlite3"), data.clone()]
        .iter()
        .filter_map(|place| fstat(walk(place, None, Uid::ROOT).ok()?.handle).ok())
        .map(|stat| Owner {
            uid: stat.st_uid,
            gid: stat.st_gid,
        })
        .find(|owner| owner.uid != 0)
}

fn warn(folder: &ContainerFolder, refusal: &Refusal) {
    let path = &folder.path;
    match refusal {
        Refusal::Link(link) => {
            let advice = folder.setting.map_or_else(
                || format!("mount the folder that it leads to at {link:?}"),
                |name| format!("set {name} to the folder that it leads to"),
            );
            tracing::warn!(
                "{link:?} is a link that somebody other than root can have made, so root does \
                 not follow it, and the owners of the files in {path:?} stay as they are; if the \
                 link is right, {advice}, or let root make the link in a folder where only root \
                 can write"
            );
        }
        Refusal::System => tracing::warn!(
            "the folder {path:?} is part of the system, so the owners of its files stay as they \
             are; set {} to a folder for Depaper",
            folder.setting.unwrap_or("another path")
        ),
        Refusal::Failed(place, errno) => tracing::warn!(
            "root cannot open or create {place:?}, so the owners of the files in {path:?} stay \
             as they are: {errno}"
        ),
    }
}

/// `root` is the user whose links are safe.
fn open(path: &Path, mode: u32, root: Uid) -> Result<Opened, Refusal> {
    let Place {
        handle,
        is_new,
        is_system,
    } = walk(path, Some(mode), root)?;
    if is_system {
        return Err(Refusal::System);
    }
    let folder = openat(&handle, c".", FOLDER, Mode::empty());
    let folder = folder.map_err(|errno| Refusal::Failed(path.into(), errno))?;
    Ok(Opened { folder, is_new })
}

/// The content of a file that the environment names. A link of somebody else
/// must not get another secret into a setting that everybody sees.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    read_for(path, Uid::ROOT, names_are_safe())
}

fn read_for(path: &Path, root: Uid, names_are_safe: bool) -> io::Result<Vec<u8>> {
    let path = std::path::absolute(path)?;
    let place = walk(&path, None, root).map_err(|refusal| match refusal {
        Refusal::Link(link) => io::Error::other(format!(
            "{link:?} is a link that somebody other than root can have made, so root does not \
             follow it, and the user of the server cannot read the file"
        )),
        Refusal::Failed(_, errno) => errno.into(),
        Refusal::System => io::ErrorKind::InvalidInput.into(),
    })?;
    let stat = fstat(&place.handle)?;
    match FileType::from_raw_mode(stat.st_mode) {
        FileType::RegularFile if stat.st_nlink > 1 && !names_are_safe => {
            return Err(io::Error::other(SECOND_NAME));
        }
        FileType::RegularFile => {}
        FileType::Directory => return Err(io::ErrorKind::IsADirectory.into()),
        // A pipe can keep the start waiting for ever.
        _ => return Err(io::Error::other("it is no regular file")),
    }
    // The handle is the file itself, whatever has its name now.
    std::fs::read(format!("/proc/self/fd/{}", place.handle.as_raw_fd()))
}

struct Place {
    handle: OwnedFd,
    is_new: bool,
    is_system: bool,
}

/// Goes to a place without a step that somebody else can turn around. With
/// `create`, it makes the missing folders with this mode.
fn walk(path: &Path, create: Option<u32>, root: Uid) -> Result<Place, Refusal> {
    let system = SYSTEM.map(identity);
    let borders = BORDERS.map(identity);
    let start = || {
        let top = openat(CWD, "/", HANDLE, Mode::empty());
        top.map_err(|errno| Refusal::Failed("/".into(), errno))
    };
    let mut handle = start()?;
    let mut place = PathBuf::from("/");
    let mut parts = parts(path);
    let mut links = 0;
    let mut is_new = false;
    let (mut is_system, mut is_border) = (true, true);
    while let Some(part) = parts.pop() {
        let next_place = place.join(&part);
        let failed = |errno| Refusal::Failed(next_place.clone(), errno);
        let mut next = openat(&handle, &part, HANDLE, Mode::empty());
        is_new = false;
        if let (Err(Errno::NOENT), Some(mode)) = (&next, create) {
            if is_system && !is_border {
                return Err(Refusal::System);
            }
            match mkdirat(&handle, &part, Mode::from_raw_mode(mode)) {
                Ok(()) => is_new = true,
                // Somebody else was faster. The next step looks at it.
                Err(Errno::EXIST) => {}
                Err(errno) => return Err(failed(errno)),
            }
            next = openat(&handle, &part, HANDLE, Mode::empty());
        }
        let next = next.map_err(failed)?;
        let stat = fstat(&next).map_err(failed)?;
        match FileType::from_raw_mode(stat.st_mode) {
            FileType::Directory => {
                let identity = Some((stat.st_dev, stat.st_ino));
                is_system = (is_system && !is_border) || system.contains(&identity);
                is_border = borders.contains(&identity);
            }
            FileType::Symlink => {
                let around = fstat(&handle).map_err(failed)?;
                if stat.st_uid != root.as_raw() || !is_of_root_alone(&around, root) {
                    return Err(Refusal::Link(next_place));
                }
                links += 1;
                if links > MOST_LINKS {
                    return Err(failed(Errno::LOOP));
                }
                let target = readlinkat(&next, c"", Vec::new()).map_err(failed)?;
                let target = Path::new(OsStr::from_bytes(target.to_bytes()));
                if target.is_absolute() {
                    handle = start()?;
                    place = "/".into();
                    is_border = true;
                }
                parts.extend(self::parts(target));
                continue;
            }
            _ if parts.is_empty() && create.is_none() => {}
            _ => return Err(failed(Errno::NOTDIR)),
        }
        handle = next;
        place = next_place;
    }
    Ok(Place {
        handle,
        is_new,
        is_system: is_system || is_border,
    })
}

/// Nobody else can exchange a link of root in this folder. In a sticky folder,
/// such as those with the secrets of Kubernetes, others can only add names.
fn is_of_root_alone(folder: &Stat, root: Uid) -> bool {
    let is_shared = folder.st_mode & 0o022 != 0;
    let is_sticky = folder.st_mode & 0o1000 != 0;
    folder.st_uid == root.as_raw() && (!is_shared || is_sticky && names_are_safe())
}

/// The last part comes first.
fn parts(path: &Path) -> Vec<OsString> {
    let parts = path.components().rev().filter_map(|part| match part {
        Component::Normal(name) => Some(name.to_owned()),
        Component::ParentDir => Some("..".into()),
        Component::RootDir | Component::CurDir | Component::Prefix(_) => None,
    });
    parts.collect()
}

/// The same for all names of a folder.
fn identity(path: &str) -> Option<(u64, u64)> {
    stat(path).ok().map(|stat| (stat.st_dev, stat.st_ino))
}

/// Without this protection of Linux, everybody can give a file of somebody else
/// a second name in a folder of their own.
fn names_are_safe() -> bool {
    std::fs::read("/proc/sys/fs/protected_hardlinks").is_ok_and(|value| value.starts_with(b"1"))
}

struct Work {
    owner: Owner,
    /// Where it is now, for messages.
    path: PathBuf,
    depth: usize,
    names_are_safe: bool,
    changed: u64,
    failed: u64,
    example: Option<(PathBuf, String)>,
}

impl Work {
    /// A folder and everything in it.
    fn give(&mut self, folder: &OwnedFd) {
        match fstat(folder) {
            Ok(stat) if self.is_right(&stat) => {}
            Ok(_) => {
                let result = self.change(folder);
                self.count(result);
            }
            Err(errno) => self.fail(errno),
        }
        let entries = match Dir::read_from(folder) {
            Ok(entries) => entries,
            Err(errno) => return self.fail(errno),
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(errno) => return self.fail(errno),
            };
            let name = entry.file_name();
            if name != c"." && name != c".." {
                self.path.push(OsStr::from_bytes(name.to_bytes()));
                self.visit(folder, name);
                self.path.pop();
            }
        }
    }

    fn visit(&mut self, folder: &OwnedFd, name: &CStr) {
        let stat = match statat(folder, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => stat,
            Err(errno) => return self.fail(errno),
        };
        if FileType::from_raw_mode(stat.st_mode) == FileType::Directory {
            if self.depth == DEEPEST {
                return self.fail(Errno::NAMETOOLONG);
            }
            self.depth += 1;
            match openat(folder, name, FOLDER, Mode::empty()) {
                Ok(open) => self.give(&open),
                Err(errno) => self.fail(errno),
            }
            self.depth -= 1;
        } else if !self.is_right(&stat) {
            let file = openat(folder, name, HANDLE, Mode::empty());
            let result = file.and_then(|file| {
                let stat = fstat(&file)?;
                if stat.st_nlink > 1 && !self.names_are_safe {
                    return Err(Errno::MLINK);
                }
                self.change(&file)
            });
            self.count(result);
        }
    }

    fn is_right(&self, stat: &Stat) -> bool {
        (stat.st_uid, stat.st_gid) == (self.owner.uid, self.owner.gid)
    }

    fn change(&self, file: impl AsFd) -> Result<(), Errno> {
        let Owner { uid, gid } = self.owner;
        let (uid, gid) = (Uid::from_raw(uid), Gid::from_raw(gid));
        chownat(file, c"", Some(uid), Some(gid), AtFlags::EMPTY_PATH)
    }

    fn count(&mut self, result: Result<(), Errno>) {
        match result {
            Ok(()) => self.changed += 1,
            Err(errno) => self.fail(errno),
        }
    }

    fn fail(&mut self, errno: Errno) {
        // Another container can work in the same folders and remove a file.
        if errno == Errno::NOENT {
            return;
        }
        self.failed += 1;
        let path = &self.path;
        self.example.get_or_insert_with(|| {
            let reason = if errno == Errno::MLINK {
                SECOND_NAME.into()
            } else {
                errno.to_string()
            };
            (path.clone(), reason)
        });
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};

    use rustix::process::getuid;
    use tempfile::TempDir;

    use super::*;

    /// A folder `real` and a link to it. Only this user can write here.
    fn with_link() -> (TempDir, PathBuf) {
        let directory = tempfile::tempdir().unwrap();
        let top = directory.path().canonicalize().unwrap();
        fs::create_dir(top.join("real")).unwrap();
        symlink("real", top.join("link")).unwrap();
        (directory, top)
    }

    fn refusal(path: &Path, root: Uid) -> Refusal {
        open(path, 0o777, root).err().expect("root leaves it")
    }

    #[test]
    fn a_link_of_root_is_followed() {
        let (_directory, top) = with_link();
        symlink(top.join("link"), top.join("second")).unwrap();
        for is_new in [true, false] {
            let opened = open(&top.join("second/deep/data"), 0o777, getuid()).unwrap();
            assert_eq!(opened.is_new, is_new);
            let expected = identity(top.join("real/deep/data").to_str().unwrap());
            let found = fstat(&opened.folder).unwrap();
            assert_eq!(Some((found.st_dev, found.st_ino)), expected);
        }
        symlink("circle", top.join("circle")).unwrap();
        assert_eq!(
            refusal(&top.join("circle"), getuid()),
            Refusal::Failed(top.join("circle"), Errno::LOOP)
        );
    }

    #[test]
    fn a_link_of_somebody_else_is_not_followed() {
        let (_directory, top) = with_link();
        let link = top.join("link");
        let other = Uid::from_raw(getuid().as_raw() + 1);
        for path in [link.clone(), link.join("new"), link.join("../real")] {
            assert_eq!(refusal(&path, other), Refusal::Link(link.clone()));
        }
        // Folders without a link are as good as before.
        assert!(open(&top.join("real/other"), 0o777, other).is_ok());

        // Others can move a link of root to another name here.
        fs::set_permissions(&top, fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(refusal(&link.join("new"), getuid()), Refusal::Link(link));
        assert!(!top.join("real/new").exists());
    }

    #[test]
    fn a_secret_file_is_read_only_at_a_safe_place() {
        let (_directory, top) = with_link();
        let (secret, own) = (top.join("real/secret"), getuid());
        fs::write(&secret, "content").unwrap();
        for path in [&secret, &top.join("link/secret")] {
            assert_eq!(read_for(path, own, true).unwrap(), b"content");
        }
        let other = Uid::from_raw(own.as_raw() + 1);
        let error = read_for(&top.join("link/secret"), other, true).unwrap_err();
        assert!(error.to_string().contains("is a link that"), "{error}");
        // The folder of Kubernetes for secrets.
        fs::set_permissions(&top, fs::Permissions::from_mode(0o1777)).unwrap();
        let result = read_for(&top.join("link/secret"), own, true);
        assert_eq!(result.is_ok(), names_are_safe());

        fs::hard_link(&secret, top.join("real/second")).unwrap();
        assert!(read_for(&secret, own, true).is_ok());
        let error = read_for(&secret, own, false).unwrap_err();
        assert!(error.to_string().contains("a second name"), "{error}");

        let pipe = top.join("real/pipe");
        rustix::fs::mknodat(CWD, &pipe, FileType::Fifo, Mode::RUSR | Mode::WUSR, 0).unwrap();
        let error = read_for(&pipe, own, true).unwrap_err();
        assert!(error.to_string().contains("no regular file"), "{error}");
        assert!(read_for(&top.join("real"), own, true).is_err());
        assert!(read_for(&secret.join("below"), own, true).is_err());
        let error = read_for(&top.join("missing"), own, true).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn the_system_stays_as_it_is() {
        let (_directory, top) = with_link();
        symlink("/etc", top.join("system")).unwrap();
        let paths = [
            "/",
            "/etc",
            "/etc/depaper-test/new",
            "/usr/lib",
            "/usr/src/../lib",
            "/tmp/..",
            "/usr/src",
        ]
        .map(PathBuf::from);
        for path in paths.into_iter().chain([top.join("system")]) {
            assert_eq!(refusal(&path, getuid()), Refusal::System, "{path:?}");
        }
        assert!(!Path::new("/etc/depaper-test").exists());
    }

    #[test]
    fn a_file_with_a_second_name_stays_if_linux_does_not_protect_it() {
        let (_directory, top) = with_link();
        fs::write(top.join("real/one"), "").unwrap();
        fs::hard_link(top.join("real/one"), top.join("two")).unwrap();
        let real = open(&top.join("real"), 0o777, getuid()).unwrap();
        let found = fstat(&real.folder).unwrap();
        let mut work = Work {
            owner: Owner {
                uid: found.st_uid + 1,
                gid: found.st_gid,
            },
            path: top.join("real"),
            depth: 0,
            names_are_safe: false,
            changed: 0,
            failed: 0,
            example: None,
        };
        work.visit(&real.folder, c"one");
        let (place, reason) = work.example.expect("the file stays");
        assert_eq!((work.changed, work.failed), (0, 1));
        assert_eq!(place, top.join("real"));
        assert!(reason.contains("fs.protected_hardlinks"), "{reason}");
    }
}
