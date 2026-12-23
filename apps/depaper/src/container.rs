//! What the container prepares before the server starts: the folders of the
//! installation and the owner of the files in them.

use std::ffi::{CStr, OsStr};
use std::fmt;
use std::fs::DirBuilder;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use depaper_config::{ContainerUser, Directories, Settings};
use depaper_database::DatabaseSettings;
use rustix::fs::{
    AtFlags, CWD, Dir, FileType, Gid, Mode, OFlags, Stat, Uid, chownat, fchown, fstat, openat,
    statat,
};
use rustix::io::Errno;
use rustix::process::geteuid;
use tokio::net::TcpStream;

/// How long the container waits for the server of its database.
const DATABASE_LIMIT: Duration = Duration::from_secs(60);

const FOLDER: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC);

/// Who runs Depaper in a container that starts as root.
#[derive(Clone, Copy)]
pub struct Owner {
    uid: u32,
    gid: u32,
}

impl From<ContainerUser> for Owner {
    fn from(user: ContainerUser) -> Self {
        Self {
            uid: user.uid.unwrap_or(1000),
            gid: user.gid.unwrap_or(1000),
        }
    }
}

impl fmt::Display for Owner {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}", self.uid, self.gid)
    }
}

/// Gives up root for good, in the container only. This is the job of the
/// program and not of a script, because some secret files belong to root, and
/// the program has read them before.
///
/// Linux gives each thread its own user, and new threads take it over. So this
/// must run before the first one starts.
#[cfg(target_os = "linux")]
pub fn leave_root(settings: &Settings) -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    use rustix::thread::{set_thread_groups, set_thread_res_gid, set_thread_res_uid};

    if !settings.is_container || !geteuid().is_root() {
        return Ok(());
    }
    let owner = Owner::from(settings.container_user);
    let threads = std::fs::read_dir("/proc/self/task")?.count();
    ensure!(threads == 1, "cannot give up root with {threads} threads");
    let (uid, gid) = (Uid::from_raw(owner.uid), Gid::from_raw(owner.gid));
    set_thread_groups(&[gid])
        .and_then(|()| set_thread_res_gid(gid, gid, gid))
        .and_then(|()| set_thread_res_uid(uid, uid, uid))
        .with_context(|| format!("cannot run as {owner} instead of root"))
}

#[cfg(not(target_os = "linux"))]
pub fn leave_root(_: &Settings) -> anyhow::Result<()> {
    Ok(())
}

/// The container of the database often starts at the same time and needs a while
/// for its first start. If the server does not come, the start goes on, and the
/// first connection gives the reason.
pub async fn wait_for_database(database: &DatabaseSettings) {
    let (DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server)) = database else {
        return;
    };
    // PostgreSQL can have the folder of a socket in place of a name.
    if server.host.starts_with('/') {
        return;
    }
    let address = (server.host.as_str(), server.port);
    let answer = async {
        let mut is_first = true;
        while let Err(error) = TcpStream::connect(address).await {
            if is_first {
                let (host, port) = address;
                tracing::info!(
                    "waiting up to {DATABASE_LIMIT:?} for the database at {host}:{port}: {error}"
                );
            }
            is_first = false;
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    };
    // The result does not matter, see above.
    let _ = tokio::time::timeout(DATABASE_LIMIT, answer).await;
}

/// Creates the folders that are missing. As root, it also gives everything in
/// them to the user of the container. Nothing here stops the start: a network
/// share can refuse a new owner and still be usable.
pub fn prepare_folders(settings: &Settings) {
    let owner = Owner::from(settings.container_user);
    let is_root = geteuid().is_root();
    if !is_root && settings.container_user != ContainerUser::default() {
        tracing::warn!(
            "USERMAP_UID and USERMAP_GID have no effect, because the container does not start as \
             root"
        );
    }
    let Directories {
        data,
        media,
        consumption,
        scratch,
        export,
        gnupg,
        ..
    } = &settings.directories;
    for folder in [data, media, consumption, scratch, export, gnupg] {
        let is_new = !folder.exists();
        if is_new && let Err(error) = create(folder, folder == gnupg) {
            tracing::warn!("cannot create the folder {folder:?}: {error}");
            continue;
        }
        if is_new && (folder == data || folder == media) {
            tracing::warn!(
                "the folder {folder:?} did not exist, and Depaper created it; if it belongs to a \
                 volume or a network share, stop the container and mount it, because files \
                 outside of a volume are lost with the container"
            );
        }
        if is_root {
            give(folder, owner);
        }
    }
}

fn create(folder: &Path, is_private: bool) -> io::Result<()> {
    let mode = if is_private { 0o700 } else { 0o777 };
    DirBuilder::new().recursive(true).mode(mode).create(folder)
}

/// Changes the owner of a folder and of everything in it, where it is wrong.
fn give(folder: &Path, owner: Owner) {
    // A wrong value of a setting must not change the whole system.
    if folder.parent().is_none() {
        tracing::warn!("{folder:?} is no folder for Depaper, so the owners of its files stay");
        return;
    }
    let mut work = Work {
        owner,
        path: folder.to_owned(),
        changed: 0,
        failed: 0,
        example: None,
    };
    // The folder itself can be a link of the administrator.
    match openat(CWD, folder, FOLDER, Mode::empty()) {
        Ok(open) => {
            let (uid, gid) = owner.ids();
            work.check(fstat(&open), || fchown(&open, uid, gid));
            work.enter(&open);
        }
        Err(errno) => work.fail(errno),
    }
    if work.changed > 0 {
        tracing::info!(
            "{} files and folders in {folder:?} belong to {owner} now",
            work.changed
        );
    }
    if let Some((example, errno)) = work.example {
        tracing::warn!(
            "{} files and folders in {folder:?} cannot be given to {owner}, for example \
             {example:?}: {errno}",
            work.failed
        );
    }
}

impl Owner {
    fn ids(self) -> (Option<Uid>, Option<Gid>) {
        (Some(Uid::from_raw(self.uid)), Some(Gid::from_raw(self.gid)))
    }
}

struct Work {
    owner: Owner,
    /// Where it is now, for messages.
    path: PathBuf,
    changed: u64,
    failed: u64,
    example: Option<(PathBuf, Errno)>,
}

impl Work {
    /// Other people can write to some of these folders. So each step starts
    /// from an open folder and follows no link. A link that appears in the
    /// middle of the work cannot lead root to another place.
    fn enter(&mut self, folder: &OwnedFd) {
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
        let stat = statat(folder, name, AtFlags::SYMLINK_NOFOLLOW);
        let is_folder =
            stat.is_ok_and(|stat| FileType::from_raw_mode(stat.st_mode) == FileType::Directory);
        let (uid, gid) = self.owner.ids();
        self.check(stat, || {
            chownat(folder, name, uid, gid, AtFlags::SYMLINK_NOFOLLOW)
        });
        if is_folder {
            match openat(folder, name, FOLDER | OFlags::NOFOLLOW, Mode::empty()) {
                Ok(open) => self.enter(&open),
                Err(errno) => self.fail(errno),
            }
        }
    }

    fn check(&mut self, stat: Result<Stat, Errno>, change: impl FnOnce() -> Result<(), Errno>) {
        let is_right = |stat: Stat| (stat.st_uid, stat.st_gid) == (self.owner.uid, self.owner.gid);
        match stat.map(is_right) {
            Ok(true) => {}
            Ok(false) => match change() {
                Ok(()) => self.changed += 1,
                Err(errno) => self.fail(errno),
            },
            Err(errno) => self.fail(errno),
        }
    }

    fn fail(&mut self, errno: Errno) {
        // Another container can work in the same folders and remove a file.
        if errno != Errno::NOENT {
            self.failed += 1;
            let path = &self.path;
            self.example.get_or_insert_with(|| (path.clone(), errno));
        }
    }
}
