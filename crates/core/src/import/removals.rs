//! Deletes the files in the folders of users whose documents are stored.
//!
//! This is no part of the import, because a network share can hang for hours. Each
//! folder has a worker of its own, so a share that hangs stops nobody else, and no
//! worker has the lock of the media folder.
//!
//! The transaction that stores the document gives the row of the file the state
//! `imported`. So a server that stops before the deletion leaves the work in the
//! database. [`remove`] is the only place that deletes such a file.

use std::collections::{HashMap, HashSet};
use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::time::Duration;

use depaper_database::escaped;
use depaper_storage::{Error as StorageError, MediaStore, Removed, SourceFolder, is_removal_name};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Instant, sleep_until};

use super::blocking;
use super::copies::Copies;
use super::folder::{self, Known};
use super::place::{FolderFile, is_missing};
use crate::{Archive, Error};

/// How long a file of another server, or of one that has stopped, has time to
/// disappear. The server that did the import needs some milliseconds.
const ABANDONED: Duration = Duration::from_secs(30);

/// How often the worker looks for such files.
const LOOK: Duration = Duration::from_mins(5);

/// How long a file waits after an error. The next time is longer, up to
/// [`LOOK`].
const TURN: Duration = Duration::from_secs(10);

/// A file whose content the archive has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Superfluous {
    pub file: FolderFile,
    pub checksum: String,
}

/// What became of the deletion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// The row says it.
    Done,
    Later,
}

struct Wait {
    /// Without it, a worker has the file.
    until: Option<Instant>,
    turn: Duration,
}

impl Wait {
    fn until(until: Instant) -> Self {
        Self {
            until: Some(until),
            turn: TURN,
        }
    }
}

/// A file for a worker, and whether it is the first try.
type Order = (Superfluous, bool);

pub(super) struct Removals {
    pub archive: Archive,
    pub media: MediaStore,
    /// What this server has just imported.
    pub news: UnboundedReceiver<Superfluous>,
}

impl Removals {
    /// Ends when nobody can send news any more. Nobody has to wait for it: the next
    /// start does what is left.
    pub async fn run(mut self) {
        let mut files: HashMap<Superfluous, Wait> = HashMap::new();
        let mut workers: HashMap<PathBuf, UnboundedSender<Order>> = HashMap::new();
        let (report, mut reports) = unbounded_channel();
        let mut next_look = Instant::now();
        loop {
            if next_look <= Instant::now() {
                next_look = self.look(&mut files).await;
            }
            let now = Instant::now();
            for (file, wait) in &mut files {
                if wait.until.is_none_or(|until| until > now) {
                    continue;
                }
                wait.until = None;
                let worker = workers.entry(file.file.folder.clone()).or_insert_with(|| {
                    let (orders, inbox) = unbounded_channel();
                    let (archive, media) = (self.archive.clone(), self.media.clone());
                    tokio::spawn(work(archive, media, inbox, report.clone()));
                    orders
                });
                let _ = worker.send((file.clone(), wait.turn == TURN));
            }
            let next = files.values().filter_map(|wait| wait.until).min();
            let next = next.map_or(next_look, |next| next.min(next_look));
            tokio::select! {
                file = self.news.recv() => match file {
                    Some(file) => _ = files.insert(file, Wait::until(Instant::now())),
                    None => return,
                },
                Some((file, end)) = reports.recv() => match end {
                    End::Done => _ = files.remove(&file),
                    End::Later => {
                        if let Some(wait) = files.get_mut(&file) {
                            wait.until = Some(Instant::now() + wait.turn);
                            wait.turn = (wait.turn * 2).min(LOOK);
                        }
                    }
                },
                () = sleep_until(next) => {}
            }
        }
    }

    /// Finds the files that nobody has told this server about. The result is the
    /// time of the next look.
    async fn look(&self, files: &mut HashMap<Superfluous, Wait>) -> Instant {
        let found = async {
            let mut connection = self.archive.database().connection().await?;
            folder::imported(&mut connection).await
        };
        let now = Instant::now();
        let found: HashSet<_> = match found.await {
            Ok(found) => found.into_iter().collect(),
            Err(error) => {
                tracing::debug!("cannot ask for the imported files: {}", escaped(error));
                return now + TURN;
            }
        };
        files.retain(|file, wait| wait.until.is_none() || found.contains(file));
        for file in found {
            let wait = || Wait::until(now + ABANDONED);
            files.entry(file).or_insert_with(wait);
        }
        now + LOOK
    }
}

/// Deletes the files of one folder, one after the other.
async fn work(
    archive: Archive,
    media: MediaStore,
    mut inbox: UnboundedReceiver<Order>,
    report: UnboundedSender<(Superfluous, End)>,
) {
    while let Some((file, is_first)) = inbox.recv().await {
        let end = remove(&archive, &media, &file, is_first).await;
        if report.send((file, end)).is_err() {
            return;
        }
    }
}

/// What a look at the file and at the archive says.
enum Answer {
    Removed(Removed),
    /// The file is not there. `is_certain` says that something else is, so the
    /// folder is no empty place of a share that is away.
    Missing {
        is_certain: bool,
    },
    /// No document has this content.
    NoCopy,
    /// A document has it, and its file is not there. Perhaps the disk of the media
    /// folder is away.
    CopyIsAway,
    /// The file is one of the archive.
    IsOurs,
}

/// Why nobody can say anything now.
#[derive(Debug, thiserror::Error)]
enum Trouble {
    #[error(transparent)]
    Source(#[from] io::Error),
    #[error("cannot make certain that the archive has a copy of its own: {0}")]
    Archive(#[from] StorageError),
}

fn try_to_remove(file: &FolderFile, copies: Copies) -> Result<Answer, Trouble> {
    let (folder, name) = SourceFolder::of_file(&file.folder, &file.name)?;
    if folder.identity(name)?.is_none() {
        let mut is_certain = false;
        // Another server can be at work on this one.
        folder.each(|name, _| is_certain |= !is_removal_name(&name))?;
        return Ok(Answer::Missing { is_certain });
    }
    if copies.is_empty() {
        return Ok(Answer::NoCopy);
    }
    let copies = copies.only_present();
    if copies.is_empty() {
        return Ok(Answer::CopyIsAway);
    }
    if copies.are_in(&folder)? {
        return Ok(Answer::IsOurs);
    }
    let removed = folder.remove(name, &file.identity, &|| copies.are_there())?;
    Ok(Answer::Removed(removed))
}

/// Deletes a file if it is certainly the imported one, and if the archive certainly
/// has a copy of its own. Then the row goes, or it says why the file stays.
async fn remove(archive: &Archive, media: &MediaStore, one: &Superfluous, is_first: bool) -> End {
    let removed = async {
        let mut connection = archive.database().connection().await?;
        let copies = Copies::find(&mut connection, media, &one.checksum).await?;
        drop(connection);
        let file = one.file.clone();
        let answer = blocking(move || try_to_remove(&file, copies)).await;
        let Some(end) = explain(&one.file, answer, is_first) else {
            return Ok(End::Later);
        };
        let mut writer = archive.database().writer().await?;
        folder::end_removal(&mut writer, &one.file, end).await?;
        Ok::<_, Error>(End::Done)
    };
    removed.await.unwrap_or_else(|error| {
        tracing::debug!("cannot delete an imported file now: {}", escaped(error));
        End::Later
    })
}

/// Says in the log what happened. The result says what the row has to say: the file
/// is gone, or why it stays. Without a result, the next try can be better.
fn explain(
    file: &FolderFile,
    answer: Result<Answer, Trouble>,
    is_first: bool,
) -> Option<Option<Known>> {
    let path = escaped(file.path().display());
    let answer = match answer {
        Ok(answer) => answer,
        Err(Trouble::Source(error)) if is_missing(&error) => return None,
        Err(error) => {
            if is_first {
                tracing::error!("cannot delete {path} after its import: {error}");
            }
            // Nobody can delete a file in a folder without the right to write, however
            // often it tries.
            let is_final = matches!(
                &error,
                Trouble::Source(error) if [
                    ErrorKind::PermissionDenied,
                    ErrorKind::ReadOnlyFilesystem,
                ].contains(&error.kind())
            );
            return is_final.then_some(Some(Known::Stored));
        }
    };
    let own_name = file.name.file_name().unwrap_or_default();
    match answer {
        Answer::Removed(Removed::Gone) => Some(None),
        Answer::Removed(Removed::Missing) => None,
        Answer::Missing { is_certain } => is_certain.then_some(None),
        Answer::Removed(Removed::Replaced(now)) if now == own_name => {
            tracing::info!("{path} is another file than the imported one now, so it stays");
            Some(None)
        }
        Answer::Removed(Removed::Replaced(now)) => {
            tracing::warn!(
                "two new files came with the name {path} after its import, so the first of them \
                 has the name {} now",
                escaped(now.display())
            );
            Some(None)
        }
        Answer::Removed(Removed::Unclear(now)) => {
            tracing::warn!(
                "cannot tell whether {path} is still the imported file, because it has another \
                 number on the disk now, so it stays with the name {}",
                escaped(now.display())
            );
            Some(Some(Known::Stored))
        }
        Answer::Removed(Removed::Needed(_)) | Answer::CopyIsAway => {
            if is_first {
                tracing::warn!(
                    "{path} is imported, and a stored file with its content is missing at this \
                     moment, so it stays for now"
                );
            }
            None
        }
        Answer::NoCopy => {
            tracing::warn!(
                "{path} was imported, and the archive has no document with this content now, perhaps \
                 because somebody has deleted the document for good; so Depaper neither deletes it \
                 nor imports it again; to import it, take it out of the folder and put it back"
            );
            Some(Some(Known::Kept))
        }
        Answer::IsOurs => {
            tracing::error!(
                "{path} is a file of the archive itself, so Depaper does not delete it; the \
                 consumption folder leads into the media folder, so give it another place"
            );
            Some(Some(Known::Kept))
        }
    }
}
