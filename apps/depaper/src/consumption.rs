//! The consumption folder: the watcher beside the server, and the command that
//! does the same by hand.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, bail};
use clap::Args;
use depaper_config::Settings;
use depaper_consumption::{Answer, Check, Choice, Found, Leftover, Settings as Rules, Watcher};
use depaper_core::{
    Actor, Archive, Error, FolderFile, FolderFiles, ImportValues, Imports, Known, Leftover as End,
    Offered, counted, escaped, reasons,
};
use depaper_storage::{Apart, try_to_write};

use crate::commands::{Maintenance, Work};
use crate::{checks, own_folders, share};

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
pub fn watcher(settings: &Settings, imports: &Imports) -> anyhow::Result<Option<Watcher<Inbox>>> {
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
    share::collect();
    let mut is_away = share::away(folder).is_some();
    if !is_named && !share::is_settled(folder) {
        match try_to_write(folder) {
            Ok(()) => {}
            Err(reason) if share::is_away(&reason) => is_away = true,
            Err(reason) => {
                tracing::info!(
                    "Depaper looks for new documents in no folder, because it cannot write to {}: \
                     {reason}; {FOLDER} names another one",
                    escaped(folder.display())
                );
                return Ok(None);
            }
        }
    }
    let choice = choice(settings)?;
    let (files, apart) = (imports.folder_files(), imports.apart());
    let check = is_away.then(|| {
        let (settings, choice) = (settings.clone(), choice.clone());
        Arc::new(move || checks::consumption_folder(&settings, &choice)) as Check
    });
    let (rules, inbox) = new(settings, folder.clone(), choice, files, apart);
    Ok(Some(Watcher::new(Rules { check, ..rules }, inbox)))
}

fn new(
    settings: &Settings,
    folder: PathBuf,
    choice: Choice,
    files: FolderFiles,
    apart: Arc<Apart>,
) -> (Rules, Inbox) {
    let rules = Rules {
        folder: folder.clone(),
        choice,
        interval: settings.consumption.interval,
        delay: settings.consumption.delay,
        apart,
        check: None,
    };
    let inbox = Inbox {
        files: files.with_two_sided(
            settings.consumption.two_sided.clone(),
            settings.consumption.two_sided_tiff,
        ),
        folder,
        makes_tags_of_folders: settings.consumption.makes_tags_of_folders,
    };
    (rules, inbox)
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
        let offered = match self.files.offer(&file, values, is_first, found.still).await {
            Ok(offered) => offered,
            Err(error) if error.concerns_all() => return Err(reasons(&error)),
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
            Offered::WithoutEnd(wait) => Answer::WithoutEnd(wait),
            Offered::Known(end) => {
                match end {
                    Known::Failed => tracing::info!(
                        "{shown} has the content whose import has failed, so it is not tried again \
                         before the next start"
                    ),
                    Known::Unpaired => tracing::warn!(
                        "{shown} is part of an unfinished two-sided scan. To try it again, take \
                         both files out of the folder and put the front pages back first."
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
                End::Expected => Leftover::Expected,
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
            if self.files.marks_two_sided(folder) {
                continue;
            }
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
        if let Some(reason) = share::away(folder) {
            bail!("the consumption folder {folder:?} does not answer: {reason}");
        }
        // The server knows its folder by the same path, without links.
        let folder = folder
            .canonicalize()
            .with_context(|| format!("cannot find the consumption folder {folder:?}"))?;
        if !folder.is_dir() {
            bail!("{folder:?} is not a folder");
        }
        let choice = choice(work.settings)?;
        own_folders::check(work.settings, &choice, "document_consumer", &folder)?;
        let files = FolderFiles::new(Archive::clone(work.archive));
        let apart = own_folders::apart(work.settings);
        let (rules, inbox) = new(work.settings, folder, choice, files, apart);
        let watcher = Watcher::new(rules, inbox);
        if self.oneshot {
            let once = async { Ok(watcher.run_once().await?) };
            let left = "the files that were not given to the server stay in the folder";
            let count = work.unless_stopped(once, left).await?;
            tracing::info!("the folder is done, with {}", counted(count, "file"));
            return Ok(());
        }
        tokio::select! {
            away = watcher.run() => Err(away.into()),
            () = &mut work.stop => Ok(()),
        }
    }
}
