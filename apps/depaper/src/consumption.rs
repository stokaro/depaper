//! The consumption folder: the watcher beside the server, and the command that
//! does the same by hand.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use clap::Args;
use depaper_config::Settings;
use depaper_consumption::{Answer, Choice, Found, Leftover, Settings as Rules, Watcher};
use depaper_core::{
    Actor, Archive, Error, FolderFile, FolderFiles, ImportValues, Known, Leftover as End, Offered,
    counted, escaped, reasons,
};
use depaper_storage::MediaStore;
use depaper_tasks::Bell;

use crate::commands::{Maintenance, Work};
use crate::{checks, own_folders};

pub const FOLDER: &str = "PAPERLESS_CONSUMPTION_DIR";

/// Which files become documents. An expression that nobody can read is a reason
/// not to start: without it, Depaper would import what somebody wants to keep
/// out.
pub fn choice(settings: &Settings) -> anyhow::Result<Choice> {
    let rules = &settings.consumption;
    let choice = Choice::new(
        depaper_processing::extensions(),
        &rules.ignored_files,
        &rules.ignored_folders,
        rules.is_recursive,
    );
    choice.context("PAPERLESS_CONSUMER_IGNORE_PATTERNS has a mistake")
}

/// The watcher of the server. The result is nothing if nobody uses the folder.
pub fn watcher(settings: &Settings, files: FolderFiles) -> anyhow::Result<Option<Watcher<Inbox>>> {
    if !settings.consumption.is_on {
        tracing::info!(
            "PAPERLESS_CONSUMER_DISABLE is on, so no file from the consumption folder is imported"
        );
        return Ok(None);
    }
    let folder = &settings.directories.consumption;
    // The checks before the start have looked at a folder that a setting names.
    let is_named = settings
        .directories
        .needed
        .iter()
        .any(|(name, _)| *name == FOLDER);
    if !is_named && let Err(reason) = checks::is_writable(folder) {
        tracing::info!(
            "Depaper looks for new documents in no folder, because it cannot write to {}: {reason}; \
             {FOLDER} names another one",
            escaped(folder.display())
        );
        return Ok(None);
    }
    let choice = choice(settings)?;
    Ok(Some(new(settings, folder.clone(), choice, files)))
}

fn new(settings: &Settings, folder: PathBuf, choice: Choice, files: FolderFiles) -> Watcher<Inbox> {
    let rules = Rules {
        folder: folder.clone(),
        choice,
        interval: settings.consumption.interval,
        delay: settings.consumption.delay,
        own_folders: own_folders::paths(settings),
    };
    let inbox = Inbox {
        files,
        folder,
        makes_tags_of_folders: settings.consumption.makes_tags_of_folders,
    };
    Watcher::new(rules, inbox)
}

/// Whether every other file would get the same error now. Otherwise only one file
/// has to wait.
fn concerns_all(error: &Error) -> bool {
    let is_away = match error {
        Error::Database(error) => !error.is_answer(),
        _ => false,
    };
    let is_too_large = error.exceeded_limit().is_some();
    error.trouble().is_some() || error.is_disk_full() || is_away && !is_too_large
}

/// Gives the files of one folder to the queue.
pub struct Inbox {
    files: FolderFiles,
    folder: PathBuf,
    makes_tags_of_folders: bool,
}

impl depaper_consumption::Archive for Inbox {
    async fn offer(&self, found: &Found, is_first: bool) -> Result<Answer, String> {
        let file = FolderFile {
            folder: self.folder.clone(),
            name: found.name.clone(),
            identity: found.identity.clone(),
        };
        let shown = escaped(file.path().display());
        let values = || self.values(&found.name);
        let offered = match self.files.offer(&file, values, is_first).await {
            Ok(offered) => offered,
            Err(error) if concerns_all(&error) => return Err(reasons(&error)),
            Err(error) => return Ok(Answer::Refused(reasons(&error))),
        };
        Ok(match offered {
            Offered::Taken(task) => {
                tracing::info!(
                    task,
                    "{shown} is complete, and its import waits in the queue"
                );
                Answer::Taken
            }
            Offered::Later => Answer::Later,
            Offered::HasChanged => Answer::HasChanged,
            Offered::Known(end) => {
                match end {
                    Known::Failed => tracing::info!(
                        "{shown} has the content whose import has failed, so it is not tried again \
                         before the next start"
                    ),
                    Known::Interrupted => tracing::warn!(
                        "{shown} is not imported, because the server ended three times during its \
                         import; to try it again, take it out of the folder and put it back while \
                         Depaper runs"
                    ),
                    Known::Stored => tracing::warn!(
                        "{shown} is in the archive already, and Depaper could not delete it; delete it \
                         yourself, and give Depaper the right to write to its folder"
                    ),
                    Known::Kept => tracing::warn!(
                        "{shown} was imported, and the archive had no copy of its own when Depaper \
                         wanted to delete it, so the file stays and is not imported again; to \
                         import it, take it out of the folder and put it back while Depaper runs"
                    ),
                }
                Answer::Taken
            }
        })
    }

    async fn taken(&self) -> Result<Vec<(PathBuf, bool)>, String> {
        let taken = self.files.taken(&self.folder).await;
        taken.map_err(|error| reasons(&error))
    }

    async fn finish(&self, name: &Path, is_abandoned: bool) -> Result<Leftover, String> {
        let finished = self.files.finish(&self.folder, name, is_abandoned).await;
        match finished.map_err(|error| reasons(&error))? {
            Ok(leftover) => Ok(match leftover {
                End::Waits => Leftover::Waits,
                End::Gone => Leftover::Gone,
                End::Back(name) => Leftover::Back(name),
            }),
            Err(error) => Err(error.to_string()),
        }
    }

    async fn forget(&self, names: &[PathBuf]) -> Result<(), String> {
        let forgotten = self.files.forget(&self.folder, names).await;
        forgotten.map_err(|error| reasons(&error))
    }
}

impl Inbox {
    /// What the place of a file says about its document. An error is a reason to
    /// try the file again later.
    async fn values(&self, name: &Path) -> Result<ImportValues, Error> {
        let mut tags = Vec::new();
        let folders = name.parent().filter(|_| self.makes_tags_of_folders);
        for folder in folders.into_iter().flatten() {
            let folder = folder.to_string_lossy();
            let archive = self.files.archive();
            match archive.tag_named(&Actor::system(), &folder).await {
                Ok(tag) if tags.contains(&tag) => {}
                Ok(tag) => tags.push(tag),
                // The document is more important than its tags.
                Err(Error::Invalid(problems)) => tracing::warn!(
                    "the document from {} gets no tag with the name of the folder {}: {problems}",
                    escaped(self.folder.join(name).display()),
                    escaped(&folder)
                ),
                Err(error) => return Err(error),
            }
        }
        Ok(ImportValues {
            tags,
            ..Default::default()
        })
    }
}

/// Give the files of the consumption folder to the server, and go on with the
/// ones that come later. The server does this itself, unless
/// `PAPERLESS_CONSUMER_DISABLE` is on
#[derive(Args)]
pub struct Consumer {
    /// Another folder than the one of the settings
    directory: Option<PathBuf>,
    /// Stop when all files that are there now are given to the server
    #[arg(long)]
    oneshot: bool,
}

impl Maintenance for Consumer {
    const NAME: &'static str = "document_consumer";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        let folder = self.directory.as_ref();
        let folder = folder.unwrap_or(&work.settings.directories.consumption);
        // The server knows its folder by the same path, without links.
        let folder = folder
            .canonicalize()
            .with_context(|| format!("cannot find the consumption folder {folder:?}"))?;
        if !folder.is_dir() {
            bail!("{folder:?} is not a folder");
        }
        let choice = choice(work.settings)?;
        own_folders::check(work.settings, &choice, "document_consumer", &folder)?;
        let media = MediaStore::find(&work.settings.directories.media)?;
        let files = FolderFiles::new(Archive::clone(work.archive), media, Bell::default());
        let watcher = new(work.settings, folder, choice, files);
        if self.oneshot {
            let once = async { Ok(watcher.run_once().await?) };
            let left = "the files that were not given to the server stay in the folder";
            let count = work.unless_stopped(once, left).await?;
            tracing::info!("the folder is done, with {}", counted(count, "file"));
            return Ok(());
        }
        tokio::select! {
            () = watcher.run() => {}
            () = &mut work.stop => {}
        }
        Ok(())
    }
}
