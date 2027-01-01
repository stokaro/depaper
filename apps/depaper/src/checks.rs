//! The checks of the installation. The start, the commands and `check` run
//! them. They go on after a mistake, so that nobody has to repair an
//! installation one mistake at a time.

use std::io::{self, ErrorKind};
use std::path::Path;

use depaper_config::{ContainerFolder, Directories, Settings};
use depaper_consumption::Choice;
use depaper_core::{Archive, Imports};
use depaper_http::{InstallType, WebFiles};
use depaper_storage::try_to_write;
use rustix::fs::{Access, AtFlags, CWD, StatVfsMountFlags, accessat, statvfs};
use rustix::io::Errno;

use crate::container::{self, Owner, Step};
use crate::imports::{self, Engines};
use crate::{consumption, log, own_folders, places, share, web_files};

/// What the log says before the program goes on, or ends.
#[derive(Default)]
pub struct Findings {
    /// With one of these, nothing starts.
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl Findings {
    /// Remembers the error, so that the next check can run.
    pub fn keep<T, E: Into<anyhow::Error>>(&mut self, result: Result<T, E>) -> Option<T> {
        let error = |error: E| self.errors.push(format!("{:#}", error.into()));
        result.map_err(error).ok()
    }
}

/// Who is responsible for the folders.
#[derive(Clone, Copy)]
pub enum Folders<'a> {
    /// They must be ready.
    Ready,
    /// The container creates the missing ones later, as the user of the server.
    /// Only these get their owner and their place from root.
    PreparedLater { by_root: &'a [ContainerFolder] },
}

/// What the checks have opened for the server.
pub struct Parts {
    /// They are there if the checks found no error.
    pub engines: Option<Engines>,
    pub web: Option<WebFiles>,
    pub install_type: InstallType,
}

/// Checks everything but the database, and changes nothing. A command signs
/// nothing and shows no pages, so it does not need everything that the server
/// needs.
///
/// The folders come before it, see [`folders()`].
pub fn installation(
    settings: &Settings,
    is_container: bool,
    is_server: bool,
    folders: Folders<'_>,
    findings: &mut Findings,
) -> Parts {
    let engines = imports::check(settings, is_container, folders, findings);
    // Each command says the same as the server, so that nobody has to find out
    // which one is right.
    if let Some(choice) = findings.keep(consumption::choice(settings))
        && settings.consumption.is_on
        && !share::is_settled(&settings.directories.consumption)
    {
        let folder = &settings.directories.consumption;
        findings.keep(own_folders::check(
            settings,
            &choice,
            consumption::FOLDER,
            folder,
        ));
    }
    let mut web = None;
    if is_server {
        findings.keep(settings.secret_key());
        let files = web_files(settings, &mut findings.warnings);
        web = findings.keep(files).flatten();
    }
    let install_type = match is_container {
        // Kubernetes sets it in each container.
        true if std::env::var_os("KUBERNETES_SERVICE_HOST").is_some() => InstallType::Kubernetes,
        true => InstallType::Docker,
        false => InstallType::BareMetal,
    };
    Parts {
        engines,
        web,
        install_type,
    }
}

/// Says which archive the settings mean, so that a person can compare it.
pub fn name_places(settings: &Settings) {
    let Directories {
        data,
        media,
        consumption,
        ..
    } = &settings.directories;
    tracing::info!("the archive is in {}", settings.database);
    for (what, folder) in [
        ("data", data),
        ("documents", media),
        ("new files", consumption),
    ] {
        tracing::info!("the folder for {what} is {}", folder.display());
    }
}

/// Fails if the database cannot be reached or does not belong to this version.
/// The container waits for a server that starts at the same time.
pub async fn database(settings: &Settings, step: Step) -> anyhow::Result<()> {
    if step == Step::Check {
        container::wait_for_database(&settings.database).await;
    }
    let check = depaper_takeover::check(&places(settings)).await;
    check.map_err(container::explain)
}

/// Says that the history of the documents has an end, if somebody turned it off
/// later.
pub async fn history(settings: &Settings) -> anyhow::Result<()> {
    if !settings.keeps_history && depaper_takeover::has_history(&places(settings)).await? {
        tracing::warn!(
            "PAPERLESS_AUDIT_LOG_ENABLED is off, but the archive has a history of its documents; \
             the old entries stay, and new changes are not recorded"
        );
    }
    Ok(())
}

/// Says that some workflows do less than somebody expects. An old installation has them
/// turned on.
pub async fn waiting_workflows(archive: &Archive) -> anyhow::Result<()> {
    let count = archive.waiting_workflows().await?;
    if count > 0 {
        tracing::warn!(
            "workflows with an event or an action that this version of Depaper does not have: \
             {count}. docs/workflows.md has the ones that work"
        );
    }
    Ok(())
}

/// Names the workflows that never run. One of them can be the one that makes documents
/// private.
pub async fn workflows_with_mistakes(imports: &Imports) -> anyhow::Result<()> {
    let names = imports.workflows_with_mistakes().await?;
    if !names.is_empty() {
        tracing::error!(
            "these workflows do not run, because Depaper cannot search for the expression of a \
             trigger: {}. Give them another expression",
            names.join(", ")
        );
    }
    Ok(())
}

/// Says after a takeover which links somebody could miss. Depaper gives a visitor
/// no more than the creator of the link can open.
pub async fn share_links(archive: &Archive) -> anyhow::Result<()> {
    let (stopped, all) = archive.stopped_share_links().await?;
    if stopped > 0 {
        tracing::warn!(
            "new with Depaper: {stopped} of {all} share links do not work, because the account of \
             the creator is gone or inactive, or cannot open the document. They work again when \
             the account can. docs/migration.md says how to find them"
        );
    }
    Ok(())
}

/// Checks the folders with the rights of this process, so it must be the user of
/// the server.
pub fn folders(settings: &Settings, responsible: Folders<'_>, findings: &mut Findings) {
    let directories = &settings.directories;
    let mut needed = directories.needed.clone();
    let is_settled = settings.consumption.is_on && share::is_settled(&directories.consumption);
    if is_settled {
        needed.retain(|(setting, _)| *setting != consumption::FOLDER);
    }
    // Docker makes a volume for the usual folder if nobody mounts one. Without
    // root, the server cannot write there, and nobody misses it.
    let usual = (consumption::FOLDER, directories.consumption.clone());
    if !settings.consumption.is_on {
        needed.retain(|(setting, _)| *setting != consumption::FOLDER);
    } else if !is_settled && !needed.contains(&usual) && container::is_mounted(&usual.1) {
        needed.push(usual);
    }
    for (setting, folder) in needed {
        // The container does not create a folder for the trash.
        let mut of_container = settings.container_folders.iter();
        let of_container = of_container.find(|one| one.setting == Some(setting));
        let comes_later = of_container.is_some_and(|one| one.path == folder);
        let (is_missing, unclear) = match folder.try_exists() {
            Ok(is_there) => (!is_there, None),
            Err(error) => match error.kind() {
                ErrorKind::PermissionDenied | ErrorKind::NotADirectory => (true, None),
                _ => (false, Some(error)),
            },
        };
        let (is_later, by_root) = match responsible {
            Folders::Ready => (false, &[][..]),
            Folders::PreparedLater { by_root } => (true, by_root),
        };
        let is_by_root = of_container.is_some_and(|one| by_root.contains(one));
        let result = if let Some(error) = unclear {
            Err(error)
        } else if is_missing && !(comes_later && is_later) {
            Err(ErrorKind::NotFound.into())
        } else if is_by_root {
            can_be_prepared(&folder)
        } else if is_missing {
            can_be_created(&folder)
        } else if setting == consumption::FOLDER {
            // Its name is one that no watcher takes, if a kill leaves the file there.
            try_to_write(&folder)
        } else {
            is_writable(&folder)
        };
        if let Err(error) = result {
            if setting == consumption::FOLDER && share::is_away(&error) {
                share::lose(&folder, &error);
                continue;
            }
            let mut text = explain(setting, &folder, &error);
            if is_missing && comes_later && !by_root.is_empty() && !is_by_root {
                text += &format!(
                    ". The container creates only a folder that its environment names in \
                     {setting} itself"
                );
            }
            findings.errors.push(text);
        }
    }
    if settings.consumption.is_on
        && let Some(reason) = share::away(&directories.consumption)
    {
        findings.warnings.push(format!(
            "the consumption folder {:?} does not answer, so no file from it is imported until it \
             is back: {reason}",
            directories.consumption
        ));
    }
}

/// Looks at the folder for the log files. The server starts without them too.
pub fn log_folder(settings: &Settings, findings: &mut Findings) {
    let folder = &settings.log_files.folder;
    let result = match folder.exists() {
        true => is_writable(folder),
        false => can_be_created(folder),
    };
    if let Err(error) = result {
        findings.warnings.push(log::no_files(folder, &error));
    }
}

/// The questions about the consumption folder, for the time when it is back. The outer
/// error means that it is not.
pub fn consumption_folder(settings: &Settings, choice: &Choice) -> io::Result<Result<(), String>> {
    let folder = &settings.directories.consumption;
    match try_to_write(folder) {
        Err(error) if share::is_away(&error) => return Err(error),
        Err(error) => return Ok(Err(explain(consumption::FOLDER, folder, &error))),
        Ok(()) => {}
    }
    let checked = own_folders::check(settings, choice, consumption::FOLDER, folder);
    Ok(checked.map_err(|error| format!("{error:#}")))
}

/// Whether this user can create the folder. This changes nothing.
fn can_be_created(folder: &Path) -> io::Result<()> {
    let mut places = folder.ancestors().skip(1);
    let place = places.find(|place| place.exists()).unwrap_or(folder);
    if !place.is_dir() {
        return Err(ErrorKind::NotADirectory.into());
    }
    let needed = Access::WRITE_OK | Access::EXEC_OK;
    // Not every system can answer. Then the start finds out.
    match accessat(CWD, place, needed, AtFlags::EACCESS) {
        Err(Errno::ACCESS) => Err(ErrorKind::NotFound.into()),
        Err(Errno::ROFS) => Err(ErrorKind::ReadOnlyFilesystem.into()),
        _ => Ok(()),
    }
}

/// Creates a file and removes it. On most systems it never has a name, so no
/// other program sees it.
fn is_writable(folder: &Path) -> io::Result<()> {
    tempfile::tempfile_in(folder).map(drop)
}

/// Whether the server can use the folder after root has created it, or has given
/// it to the user of the server. Root does not change the places above it, and it
/// cannot change a file system.
fn can_be_prepared(folder: &Path) -> io::Result<()> {
    let place = folder.ancestors().find(|place| place.exists());
    let place = place.unwrap_or(folder);
    if !place.is_dir() {
        return Err(ErrorKind::NotADirectory.into());
    }
    let is_closed = || accessat(CWD, place, Access::EXEC_OK, AtFlags::EACCESS);
    if place != folder && is_closed() == Err(Errno::ACCESS) {
        let user = Owner::of_this_process();
        return Err(io::Error::other(format!(
            "{place:?} is closed to the user {user}, who runs Depaper"
        )));
    }
    let flags = statvfs(place)?.f_flag;
    match flags.contains(StatVfsMountFlags::RDONLY) {
        true => Err(ErrorKind::ReadOnlyFilesystem.into()),
        false => Ok(()),
    }
}

fn explain(setting: &str, folder: &Path, error: &io::Error) -> String {
    let (problem, remedy) = match error.kind() {
        ErrorKind::NotFound => (
            format!("the folder {folder:?} does not exist"),
            "create it, or mount it there,".to_owned(),
        ),
        ErrorKind::NotADirectory => (
            format!("{folder:?} is not a folder"),
            "move it away and create a folder,".to_owned(),
        ),
        ErrorKind::ReadOnlyFilesystem => (
            format!("the folder {folder:?} is read-only"),
            "mount it with write access,".to_owned(),
        ),
        ErrorKind::PermissionDenied => {
            let user = Owner::of_this_process();
            (
                format!("Depaper cannot write to the folder {folder:?}"),
                format!("give it to the user {user}, who runs Depaper,"),
            )
        }
        // The same error means that there is no free inode.
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => (
            format!("the disk with the folder {folder:?} can take no more files: {error}"),
            "free some space there. If it has free space, it has too many files: remove some, or \
             use a disk with more inodes,"
                .to_owned(),
        ),
        _ => (
            format!("Depaper cannot use the folder {folder:?}: {error}"),
            "repair it,".to_owned(),
        ),
    };
    format!("{problem}; {remedy} or correct {setting}")
}

/// The settings for a check that may not leave a folder behind.
pub fn without_traces(settings: &mut Settings) {
    settings.directories.scratch = std::env::temp_dir();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Linux has one error for both.
    #[test]
    fn a_disk_without_inodes_is_explained() {
        let text = explain(
            "PAPERLESS_DATA_DIR",
            Path::new("/data"),
            &Errno::NOSPC.into(),
        );
        for part in [
            "\"/data\"",
            "free some space",
            "inodes",
            "PAPERLESS_DATA_DIR",
        ] {
            assert!(text.contains(part), "{text}");
        }
    }
}
