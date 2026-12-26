//! What the container prepares before the server starts: the folders of the
//! installation and the owner of the files in them.

#[cfg(target_os = "linux")]
mod as_root;
#[cfg(any(target_os = "linux", test))]
mod differences;
#[cfg(target_os = "linux")]
pub mod start;

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::DirBuilder;
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::time::Duration;

use anyhow::Context;
#[cfg(target_os = "linux")]
use anyhow::ensure;
use depaper_config::{
    Container, ContainerFolder, ContainerUser, Environment, Files, Listen, Loaded, Settings,
};
use depaper_database::{DatabaseSettings, is_starting};
use depaper_takeover::Error as TakeoverError;
use rustix::fs::{Access, access};
#[cfg(target_os = "linux")]
use rustix::fs::{Gid, Uid};
#[cfg(target_os = "linux")]
use rustix::process::getuid;
use rustix::process::{getegid, geteuid};
#[cfg(target_os = "linux")]
use rustix::thread::{set_thread_groups, set_thread_res_gid, set_thread_res_uid};

use crate::checks::Findings;
#[cfg(target_os = "linux")]
use crate::checks::{self, Folders};
use crate::{consumption, share};

/// How long the container waits for the server of its database.
const DATABASE_LIMIT: Duration = Duration::from_secs(60);

/// Who runs Depaper in a container that starts as root.
#[derive(Clone, Copy)]
pub struct Owner {
    uid: u32,
    gid: u32,
}

impl Owner {
    pub fn of_this_process() -> Self {
        Self {
            uid: geteuid().as_raw(),
            gid: getegid().as_raw(),
        }
    }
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

/// The steps of the start. Each one is a process of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Nothing may change before this step has looked at the old data.
    Check,
    Folders,
    /// The server, or a command.
    Work,
}

/// The settings, and what the start has found out on the way to them.
pub struct Start {
    pub loaded: Loaded,
    /// Whether the process was root. It is not anymore.
    pub was_root: bool,
    /// What is wrong with the folders. Without it, nobody has looked yet.
    pub folders: Option<Findings>,
}

impl Start {
    pub fn without_root(loaded: Loaded) -> Self {
        Self {
            loaded,
            was_root: false,
            folders: None,
        }
    }
}

/// Loads the settings, and does before what needs root. After it, the process is
/// not root anymore.
///
/// This is the job of the program and not of a script, because some secret
/// files belong to root. Root uses only what the environment says. Others may be
/// able to change the configuration file, so it comes after that.
#[cfg(target_os = "linux")]
pub fn load(
    mut environment: Environment,
    container: &Container,
    step: Step,
) -> anyhow::Result<Start> {
    if !container.is_container || !geteuid().is_root() {
        return Ok(Start::without_root(environment.load(Files::All)));
    }
    environment.read_secret_files(as_root::read);
    let owner = Owner::from(container.user);
    if step == Step::Folders {
        if owner.uid == 0 {
            tracing::warn!(
                "USERMAP_UID is 0, so the server runs as root; whoever finds a mistake in the \
                 reading of documents controls the whole container then; this is right only if \
                 root of the container is an ordinary user of the host"
            );
        }
        for folder in &container.folders {
            if is_away(folder) {
                continue;
            }
            if as_root::prepare(folder, owner) {
                note_new_folder(folder);
            }
        }
    }
    if step == Step::Check {
        // The start will have the rights of this user, and not of the one below.
        let (loaded, folders) = with_rights_of(owner, || {
            let loaded = environment.load(Files::AllWithoutRoot);
            let mut findings = Findings::default();
            let by_root = &container.folders;
            checks::folders(
                &loaded.usable,
                Folders::PreparedLater { by_root },
                &mut findings,
            );
            (loaded, findings)
        })?;
        // The old data can belong to other numbers. Its owner can read it, and
        // gets no more from it than before.
        let settings = loaded.settings.as_ref();
        let places = settings.map_or(&container.folders, |settings| &settings.container_folders);
        leave_root(as_root::owner_of_archive(places).unwrap_or(owner))?;
        return Ok(Start {
            loaded,
            was_root: true,
            folders: Some(folders),
        });
    }
    leave_root(owner)?;
    Ok(Start {
        loaded: environment.load(Files::AllWithoutRoot),
        was_root: true,
        folders: None,
    })
}

#[cfg(not(target_os = "linux"))]
pub fn load(environment: Environment, _: &Container, _: Step) -> anyhow::Result<Start> {
    Ok(Start::without_root(environment.load(Files::All)))
}

/// Gives up root for ever, if this process has it. Its real user can still be root when
/// the one that it works as is another.
pub fn become_server(environment: &Environment) -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let container = environment.container()?;
        if container.is_container && (geteuid().is_root() || getuid().is_root()) {
            leave_root(container.user.into())?;
        }
    }
    let _ = environment;
    Ok(())
}

/// The address of the server, for the health check, and which files with a part
/// of it cannot be read. No secret is needed for it, so this gives up root
/// before it reads a file.
pub fn listen(
    environment: Environment,
    container: &Container,
) -> anyhow::Result<(Listen, Vec<String>)> {
    #[cfg(target_os = "linux")]
    if container.is_container && geteuid().is_root() {
        leave_root(container.user.into())?;
        return Ok(environment.listen(Files::AllWithoutRoot));
    }
    let _ = container;
    Ok(environment.listen(Files::All))
}

/// Where existing scripts expect the commands of the container to run. They name
/// their files relative to this folder.
const HOME: &str = "/usr/src/paperless";

/// Starts the program again with the home of the user and in the usual folder, if
/// it has others. With `docker exec`, root has its own home, and the user of the
/// server cannot read it.
pub fn enter_home(words: &[OsString]) -> anyhow::Result<()> {
    let folder = Path::new(HOME).join("src");
    let is_home = std::env::var_os("HOME").is_some_and(|home| home == HOME)
        && std::env::current_dir().is_ok_and(|own| own == folder);
    if is_home || !folder.is_dir() {
        return Ok(());
    }
    let program = std::env::current_exe().context("cannot find the program")?;
    let error = std::process::Command::new(program)
        .arg0(&words[0])
        .args(&words[1..])
        .env("HOME", HOME)
        .current_dir(folder)
        .exec();
    Err(anyhow::Error::new(error).context(format!("cannot run in {HOME:?}")))
}

/// Gets root back after `read`.
#[cfg(target_os = "linux")]
fn with_rights_of<T>(owner: Owner, read: impl FnOnce() -> T) -> anyhow::Result<T> {
    become_user(owner, Uid::ROOT)?;
    let result = read();
    become_user(Owner { uid: 0, gid: 0 }, Uid::ROOT)?;
    Ok(result)
}

#[cfg(target_os = "linux")]
fn leave_root(owner: Owner) -> anyhow::Result<()> {
    become_user(owner, Uid::from_raw(owner.uid))
}

/// Linux gives each thread its own user, and new threads take it over. So this
/// must run before the first one starts. With root as `saved`, the process can
/// become root again.
#[cfg(target_os = "linux")]
fn become_user(owner: Owner, saved: Uid) -> anyhow::Result<()> {
    let threads = std::fs::read_dir("/proc/self/task")?.count();
    ensure!(threads == 1, "cannot give up root with {threads} threads");
    let (uid, gid) = (Uid::from_raw(owner.uid), Gid::from_raw(owner.gid));
    // Only root can change the groups.
    set_thread_res_uid(saved, Uid::ROOT, saved)
        .and_then(|()| set_thread_groups(&[gid]))
        .and_then(|()| set_thread_res_gid(gid, gid, gid))
        .and_then(|()| set_thread_res_uid(saved, uid, saved))
        .with_context(|| format!("cannot run as {owner} instead of root"))
}

/// Waits until the server of the database takes connections. Its container often
/// starts at the same time and needs a while for its first start. If the server
/// does not come, the start goes on, and the first connection gives the reason.
pub async fn wait_for_database(database: &DatabaseSettings) {
    let answer = async {
        let mut is_first = true;
        while let Some(reason) = is_starting(database).await {
            if is_first {
                tracing::info!("waiting up to {DATABASE_LIMIT:?} for {database}: {reason}");
            }
            is_first = false;
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    };
    // The result does not matter, see above.
    let _ = tokio::time::timeout(DATABASE_LIMIT, answer).await;
}

/// The error of the check, with the way out if it is about the rights. The
/// check comes before the owners of the files are corrected.
pub fn explain(error: TakeoverError) -> anyhow::Error {
    let user = Owner::of_this_process();
    let is_sqlite = matches!(&error, TakeoverError::Database(error) if error.is_closed_file());
    let error = anyhow::Error::new(error);
    let is_denied = |cause: &(dyn std::error::Error + 'static)| {
        let cause = cause.downcast_ref::<io::Error>();
        cause.is_some_and(|error| error.kind() == ErrorKind::PermissionDenied)
    };
    if !is_sqlite && !error.chain().any(is_denied) {
        return error;
    }
    error.context(format!(
        "the user {user} cannot look for the data of an earlier installation, so Depaper has \
         changed nothing. Give the folders and the files in them to this user. If they belong to \
         another user, but not to root, you can set USERMAP_UID and USERMAP_GID to its numbers \
         instead"
    ))
}

/// The published documentation of paperless-ngx names this folder for own
/// scripts that run at the start.
#[cfg(target_os = "linux")]
const START_SCRIPTS: &str = "/custom-cont-init.d";

/// Creates the folders that are missing, without root, and says what will not
/// work as expected. Nothing here stops the start: a folder can be usable in
/// another way than this expects.
pub fn prepare_folders(settings: &Settings, container: &Container, was_root: bool) {
    if !was_root && container.user != ContainerUser::default() {
        tracing::warn!(
            "USERMAP_UID and USERMAP_GID have no effect, because the container does not start as \
             root"
        );
    }
    for folder in &settings.container_folders {
        if is_settled(folder) {
            continue;
        }
        if folder.keeps_documents && folder.path.exists() && !is_mounted(&folder.path) {
            tracing::warn!(
                "the folder {:?} is in no volume with a name and in no folder of the host, so a \
                 new container does not get the files in it; mount a volume or a folder there",
                folder.path
            );
        }
        // Root has done its work there.
        if was_root && container.folders.contains(folder) {
            continue;
        }
        let path = &folder.path;
        if !path.exists() {
            match create(folder) {
                Ok(()) => note_new_folder(folder),
                Err(error) => tracing::warn!("cannot create the folder {path:?}: {error}"),
            }
        }
        if was_root && access(path, Access::WRITE_OK).is_err() {
            tracing::warn!(
                "the server cannot write to the folder {path:?} of the configuration file; root \
                 corrects the owners only in the folders that the environment of the container \
                 names, so set {} there, or give the folder to the user of the server",
                folder.setting.unwrap_or("the path")
            );
        }
    }
}

/// Whether this is the consumption folder and does not answer. The server says so.
#[cfg(target_os = "linux")]
fn is_away(folder: &ContainerFolder) -> bool {
    folder.setting == Some(consumption::FOLDER) && share::away(&folder.path).is_some()
}

/// The same, or it has passed all questions, so that nothing is left to do.
fn is_settled(folder: &ContainerFolder) -> bool {
    folder.setting == Some(consumption::FOLDER) && share::is_settled(&folder.path)
}

/// Whether somebody has mounted a folder of the host or a volume with a name
/// there. Without `/proc`, nobody knows, and the folder counts as mounted.
pub fn is_mounted(folder: &Path) -> bool {
    let mounts = std::fs::read("/proc/self/mountinfo").unwrap_or_default();
    folder
        .canonicalize()
        .is_ok_and(|path| is_kept(&path, &mounts))
}

/// Whether the files in a folder stay when somebody removes the container. The
/// image makes a volume for each folder that is not mounted, and Docker gives it
/// 64 digits as its name.
fn is_kept(folder: &Path, mounts: &[u8]) -> bool {
    let mounts = mounts.split(|byte| *byte == b'\n').filter_map(|line| {
        let mut fields = line.split(|byte| *byte == b' ').skip(3);
        Some((unescaped(fields.next()?), unescaped(fields.next()?)))
    });
    // A later mount hides an earlier one at the same place.
    let own = mounts
        .filter(|(_, place)| folder.starts_with(OsStr::from_bytes(place)))
        .max_by_key(|(_, place)| place.len());
    let Some((source, place)) = own else {
        // This is not Linux.
        return true;
    };
    let mut source = Path::new(OsStr::from_bytes(&source)).iter().rev();
    let has_no_name = source.next() == Some(OsStr::new("_data"))
        && source.next().is_some_and(|name| {
            name.len() == 64 && name.as_bytes().iter().all(u8::is_ascii_hexdigit)
        })
        && source.next() == Some(OsStr::new("volumes"));
    place != b"/" && !has_no_name
}

/// Linux writes a space in a path as `\040`.
fn unescaped(field: &[u8]) -> Vec<u8> {
    let mut text = Vec::with_capacity(field.len());
    let mut rest = field;
    while let [first, tail @ ..] = rest {
        let digits = tail.first_chunk::<3>().filter(|_| *first == b'\\');
        let digits = digits.and_then(|digits| std::str::from_utf8(digits).ok());
        let byte = digits.and_then(|digits| u8::from_str_radix(digits, 8).ok());
        text.push(byte.unwrap_or(*first));
        rest = if byte.is_some() { &tail[3..] } else { tail };
    }
    text
}

/// Says what is wrong with the place of the documents, before somebody trusts
/// it with them.
fn note_new_folder(folder: &ContainerFolder) {
    if folder.keeps_documents {
        tracing::warn!(
            "the folder {:?} did not exist, and Depaper created it; if it belongs to a volume or \
             a network share, stop the container and mount it, because files outside of a volume \
             are lost with the container",
            folder.path
        );
    }
}

/// The rights of a new folder.
fn mode(folder: &ContainerFolder) -> u32 {
    if folder.is_private { 0o700 } else { 0o777 }
}

fn create(folder: &ContainerFolder) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder
        .recursive(true)
        .mode(mode(folder))
        .create(&folder.path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_volume_with_a_name_or_a_folder_of_the_host_is_kept() {
        let name = "0123456789abcdef".repeat(4);
        let mounts = format!(
            "1 0 0:1 / / rw - overlay overlay rw\n\
             2 1 8:1 /var/lib/docker/volumes/{name}/_data /app/data rw - ext4 /dev/sda1 rw\n\
             3 1 8:1 /var/lib/docker/volumes/media/_data /app/media rw - ext4 /dev/sda1 rw\n\
             4 1 8:1 /home/me/{name} /app/my\\040documents rw master:1 - ext4 /dev/sda1 rw\n"
        );
        let is_kept = |folder| is_kept(Path::new(folder), mounts.as_bytes());
        for lost in [
            "/app/data",
            "/app/data/deep",
            "/app/other",
            "/app/mediathek",
        ] {
            assert!(!is_kept(lost), "{lost}");
        }
        for kept in ["/app/media", "/app/media/deep", "/app/my documents"] {
            assert!(is_kept(kept), "{kept}");
        }
        assert!(super::is_kept(Path::new("/app/data"), b""));
        assert_eq!(unescaped(br"a\134040\b\04"), br"a\040\b\04");
    }
}
