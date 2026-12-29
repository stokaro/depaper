//! Deletes the files in the folders of users whose documents are stored.
//!
//! This is no part of the import, because a network share can hang for hours. Each
//! folder has a worker of its own, so a share that hangs stops nobody else, and no
//! worker has the lock of the media folder.
//!
//! The transaction that stores the document gives the row of the file the state
//! `imported`. So a server that stops before the deletion leaves the work in the
//! database. [`remove`] is the only place that deletes such a file.
//!
//! The row leads to the file at every moment. If the file has to stay with another
//! name, the row gets this name first. A server that stops between the two leaves a
//! file with a name of Depaper, and [`SourceFolder::unfinished`] finds it by the row.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use depaper_database::escaped;
use depaper_storage::{
    Apart, Error as StorageError, Imported, MediaStore, NotApart, Removed, SourceFolder, Why,
    invented_name, is_look_name, is_removal_name, mount_of,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until};

use super::blocking;
use super::copies::Copies;
use super::folder::{self, ImportedRow, Known};
use super::place::{FolderFile, is_missing};
use super::shares::MOST_OLD;
use crate::{Archive, Error};

/// How long a file of another server, or of one that has stopped, has time to
/// disappear. The server that did the import needs some milliseconds.
const ABANDONED: Duration = Duration::from_secs(30);

/// How often the worker looks for such files.
const LOOK: Duration = Duration::from_mins(5);

/// A scanner may never send the other half. Check even in a quiet folder.
const CHECK_SCANS: Duration = Duration::from_secs(30);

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
#[derive(Clone, Debug, PartialEq, Eq)]
enum End {
    /// The row says it.
    Done,
    Later,
    /// The file has this name now, and the row says it too.
    Renamed(FolderFile),
    /// Its row has another name now, or it is gone.
    Moved,
}

struct Wait {
    /// Without it, a worker has the file.
    until: Option<Instant>,
    /// The mount where this worker is.
    mount: Option<u64>,
    turn: Duration,
}

impl Wait {
    fn until(until: Instant) -> Self {
        Self {
            until: Some(until),
            mount: None,
            turn: TURN,
        }
    }

    /// After a try that did not end the work.
    fn again(turn: Duration) -> Self {
        Self {
            until: Some(Instant::now() + turn),
            mount: None,
            turn: (turn * 2).min(LOOK),
        }
    }
}

/// A file for a worker, and whether it is the first try.
type Order = (Superfluous, bool);

pub(super) struct Removals {
    pub archive: Archive,
    pub media: MediaStore,
    pub apart: Arc<Apart>,
    /// What this server has just imported.
    pub news: UnboundedReceiver<Superfluous>,
}

impl Removals {
    /// Ends when nobody can send news any more. Nobody has to wait for it: the next
    /// start does what is left.
    pub async fn run(mut self) {
        let mut files: HashMap<Superfluous, Wait> = HashMap::new();
        let mut workers: HashMap<PathBuf, Vec<Worker>> = HashMap::new();
        let (report, mut reports) = unbounded_channel();
        let mut next_look = Instant::now();
        let mut next_scan = next_look + CHECK_SCANS;
        loop {
            if next_scan <= Instant::now() {
                if let Err(error) = super::work::check_fronts(&self.archive, false).await {
                    tracing::warn!("cannot check for overdue scans: {}", crate::reasons(&error));
                }
                next_scan = Instant::now() + CHECK_SCANS;
            }
            if next_look <= Instant::now() {
                next_look = self.look(&mut files).await;
            }
            let now = Instant::now();
            let mut mounts = HashMap::new();
            for (file, wait) in &mut files {
                let folder = &file.file.folder;
                let mount = match mounts.get(folder) {
                    Some(mount) => *mount,
                    None => *mounts.entry(folder.clone()).or_insert(mount_of(folder)),
                };
                let is_due = match wait.until {
                    Some(until) => until <= now,
                    None => wait.mount != mount,
                };
                if !is_due {
                    continue;
                }
                let workers = workers.entry(folder.clone()).or_default();
                let Some(orders) = self.worker(workers, mount, &report) else {
                    wait.until = Some(now + TURN);
                    continue;
                };
                (wait.until, wait.mount) = (None, mount);
                let _ = orders.send((file.clone(), wait.turn == TURN));
            }
            let next = files.values().filter_map(|wait| wait.until).min();
            let next = next.map_or(next_look, |next| next.min(next_look));
            tokio::select! {
                file = self.news.recv() => match file {
                    Some(file) => _ = files.insert(file, Wait::until(Instant::now())),
                    None => return,
                },
                Some((mut file, end)) = reports.recv() => {
                    let turn = files.remove(&file).map_or(TURN, |wait| wait.turn);
                    match end {
                        End::Done => continue,
                        End::Moved => {
                            next_look = Instant::now();
                            continue;
                        }
                        End::Later => {}
                        End::Renamed(now) => file.file = now,
                    }
                    files.insert(file, Wait::again(turn));
                }
                () = sleep_until(next.min(next_scan)) => {}
            }
        }
    }

    /// The one for this mount. A worker can hang for ever in a mount that is gone, so
    /// another mount gets another worker, unless too many of them hang.
    fn worker<'a>(
        &self,
        workers: &'a mut Vec<Worker>,
        mount: Option<u64>,
        report: &UnboundedSender<(Superfluous, End)>,
    ) -> Option<&'a UnboundedSender<Order>> {
        workers.retain(|worker| !worker.task.is_finished());
        let is_there = |worker: &Worker| worker.mount == mount && worker.orders.is_some();
        if !workers.last().is_some_and(is_there) {
            for old in &mut *workers {
                old.orders = None;
            }
            if workers.len() > MOST_OLD {
                return None;
            }
            let (orders, inbox) = unbounded_channel();
            let place = Archived {
                archive: self.archive.clone(),
                media: self.media.clone(),
                apart: Arc::clone(&self.apart),
            };
            workers.push(Worker {
                mount,
                orders: Some(orders),
                task: tokio::spawn(work(place, inbox, report.clone())),
            });
        }
        workers.last()?.orders.as_ref()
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

/// Deletes the files of one folder.
struct Worker {
    mount: Option<u64>,
    /// Without it, the worker ends after what it has got.
    orders: Option<UnboundedSender<Order>>,
    task: JoinHandle<()>,
}

/// What a worker has to know about the archive.
struct Archived {
    archive: Archive,
    media: MediaStore,
    apart: Arc<Apart>,
}

/// Deletes the files of one folder, one after the other.
async fn work(
    archived: Archived,
    mut inbox: UnboundedReceiver<Order>,
    report: UnboundedSender<(Superfluous, End)>,
) {
    while let Some((file, is_first)) = inbox.recv().await {
        let end = remove(&archived, &file, is_first).await;
        if report.send((file, end)).is_err() {
            return;
        }
    }
}

/// Why a file stays whose content the archive should have.
#[derive(Debug)]
enum Reason {
    /// No document has this content.
    NoCopy,
    /// A document has it, and its file is not there. Perhaps the disk of the media
    /// folder is away.
    CopyIsAway,
    /// The file is one of the archive.
    IsOurs,
    /// Something changes the file at this moment.
    Changes,
    Failed(Trouble),
}

/// What a look at the file and at the archive says.
#[derive(Debug)]
enum Answer {
    /// `was_unfinished` says that another server has begun the deletion.
    Gone { was_unfinished: bool },
    /// The file is not there. `is_certain` says that something else is, so the
    /// folder is no empty place of a share that is away.
    Missing { is_certain: bool },
    /// Another file had the name. This is the one that it has now.
    Replaced(OsString),
    /// This is the name that the file has now. It can be one of Depaper.
    Stays(Reason, OsString),
}

/// Why nobody can say anything now.
#[derive(Debug, thiserror::Error)]
enum Trouble {
    #[error(transparent)]
    Source(#[from] io::Error),
    #[error("cannot make certain that the archive has a copy of its own: {0}")]
    Archive(#[from] StorageError),
}

/// Why the archive cannot do without the file, if there is a reason.
fn needs(folder: &SourceFolder, copies: &Copies) -> Result<Option<Reason>, Trouble> {
    Ok(match copies.is_empty() {
        true => Some(Reason::NoCopy),
        false if copies.only_present().is_empty() => Some(Reason::CopyIsAway),
        false if copies.only_present().are_in(folder)? => Some(Reason::IsOurs),
        false => None,
    })
}

fn try_to_remove(one: &Superfluous, copies: &Copies, apart: &Apart) -> Result<Answer, Trouble> {
    let file = &one.file;
    let opened = apart.open_to_delete(&file.folder, &file.name);
    let (folder, name) = match opened.map_err(io::Error::downcast::<NotApart>) {
        Ok(opened) => opened,
        Err(Ok(NotApart::Same { .. })) => {
            let name = file.name.file_name().unwrap_or_default();
            return Ok(Answer::Stays(Reason::IsOurs, name.into()));
        }
        Err(Ok(unknown)) => return Err(io::Error::other(unknown).into()),
        Err(Err(error)) => return Err(error.into()),
    };
    let now = folder.identity(name)?;
    // Only then can the file have lost its name. This reads the whole folder.
    let own = match now.as_ref() == Some(&file.identity) {
        true => None,
        false => folder.unfinished(name, &file.identity)?,
    };
    if now.is_none() && own.is_none() {
        let mut is_certain = false;
        // Another server can be at work on this one.
        folder.each(|name, _| is_certain |= !is_removal_name(&name) && !is_look_name(&name))?;
        return Ok(Answer::Missing { is_certain });
    }
    let reason = needs(&folder, copies)?;
    let copies = copies.only_present();
    let may_go = || reason.is_none() && copies.are_there();
    let imported = Imported {
        identity: &file.identity,
        checksum: &one.checksum,
    };
    let removed = match (&own, &reason) {
        (Some(own), _) => folder.finish(own, name, imported, &may_go)?,
        (None, None) => folder.remove(name, imported, &may_go)?,
        (None, Some(_)) => Removed::Stays(Why::Needed, name.into()),
    };
    Ok(match removed {
        Removed::Gone => Answer::Gone {
            was_unfinished: own.is_some(),
        },
        Removed::Missing => Answer::Missing { is_certain: false },
        Removed::Replaced(name) => Answer::Replaced(name),
        Removed::Stays(why, name) => {
            let reason = match why {
                Why::Needed => reason.unwrap_or(Reason::CopyIsAway),
                Why::Changes => Reason::Changes,
                Why::Failed(error) => Reason::Failed(error.into()),
            };
            Answer::Stays(reason, name)
        }
    })
}

/// Deletes a file if it is certainly the imported one, and if the archive certainly
/// has a copy of its own. Then the row goes, or it says why the file stays.
async fn remove(archived: &Archived, one: &Superfluous, is_first: bool) -> End {
    let Archived { archive, media, .. } = archived;
    let removed = async {
        let mut connection = archive.database().connection().await?;
        // With an old name, the file would get this one back, and nobody would know that
        // it is imported.
        let Some(row) = ImportedRow::find(&mut connection, &one.file).await? else {
            return Ok(End::Moved);
        };
        let copies = Copies::find(&mut connection, media, &one.checksum).await?;
        drop(connection);
        let (imported, apart) = (one.clone(), Arc::clone(&archived.apart));
        let answer = blocking(move || try_to_remove(&imported, &copies, &apart)).await;
        let mut file = one.file.clone();
        let answer = match answer {
            Ok(Answer::Stays(reason, own)) if is_removal_name(&own) => {
                let name = invented_name(&own).unwrap_or_else(|| own.clone());
                let next = file.renamed(&name);
                let mut writer = archive.database().writer().await?;
                row.follow(&mut writer, &next).await?;
                drop(writer);
                file = next.clone();
                let named = blocking(move || {
                    let (folder, _) = SourceFolder::of_file(&next.folder, &next.name)?;
                    folder.name_again(&own)
                });
                match named.await {
                    Ok(name) => Ok(Answer::Stays(reason, name)),
                    Err(error) => {
                        explain_hidden(&one.file, &error, is_first);
                        return Ok(End::Renamed(file));
                    }
                }
            }
            Ok(answer) => Ok(answer),
            Err(error) => Err(error),
        };
        let end = explain(&one.file, answer, is_first);
        if let Some(end) = end {
            let mut writer = archive.database().writer().await?;
            row.end(&mut writer, end).await?;
        }
        Ok::<_, Error>(match end {
            Some(_) => End::Done,
            None if file == one.file => End::Later,
            None => End::Renamed(file),
        })
    };
    removed.await.unwrap_or_else(|error| {
        tracing::debug!("cannot delete an imported file now: {}", escaped(error));
        End::Later
    })
}

/// The file has only a name of Depaper, and no scanner and no file manager shows it.
fn explain_hidden(file: &FolderFile, error: &io::Error, is_first: bool) {
    if is_first {
        tracing::error!(
            "cannot give {} its name back after its import, so it has a name that begins with \
             .depaper_ now: {error}",
            escaped(file.path().display())
        );
    }
}

/// Says in the log what happened. The result says what the row has to say: the file
/// is gone, or why it stays. Without a result, the next try can be better.
fn explain(
    file: &FolderFile,
    answer: Result<Answer, Trouble>,
    is_first: bool,
) -> Option<Option<Known>> {
    let path = escaped(file.path().display());
    let own_name = file.name.file_name().unwrap_or_default();
    let (reason, name) = match answer {
        Err(Trouble::Source(error)) if is_missing(&error) => return None,
        Err(error) => (Reason::Failed(error), own_name.to_owned()),
        Ok(Answer::Gone { was_unfinished }) => {
            if was_unfinished {
                tracing::info!(
                    "deleted {path}, because a server stopped between the import of this file and \
                     its deletion"
                );
            }
            return Some(None);
        }
        Ok(Answer::Missing { is_certain }) => return is_certain.then_some(None),
        Ok(Answer::Replaced(now)) => {
            match now == own_name {
                true => {
                    tracing::info!("{path} is another file than the imported one now, so it stays")
                }
                false => tracing::warn!(
                    "two new files came with the name {path} after its import, so the first of \
                     them has the name {} now",
                    escaped(now.display())
                ),
            }
            return Some(None);
        }
        Ok(Answer::Stays(reason, name)) => (reason, name),
    };
    explain_stay(
        &path,
        &reason,
        new_name(&name, own_name).as_deref(),
        is_first,
    );
    match reason {
        Reason::NoCopy | Reason::IsOurs => Some(Some(Known::Kept)),
        // Nobody can delete a file in a folder without the right to write, however
        // often it tries.
        Reason::Failed(Trouble::Source(error)) => {
            let is_final = [ErrorKind::PermissionDenied, ErrorKind::ReadOnlyFilesystem];
            is_final
                .contains(&error.kind())
                .then_some(Some(Known::Stored))
        }
        Reason::CopyIsAway | Reason::Changes | Reason::Failed(_) => None,
    }
}

fn new_name(now: &OsStr, before: &OsStr) -> Option<String> {
    (now != before).then(|| escaped(now.display()))
}

fn explain_stay(path: &str, reason: &Reason, new_name: Option<&str>, is_first: bool) {
    let name = new_name.map(|name| format!("; it has the name {name} now"));
    let name = name.unwrap_or_default();
    match reason {
        Reason::NoCopy => tracing::warn!(
            "{path} was imported, and the archive has no document with this content now, perhaps \
             because somebody has deleted the document for good; so Depaper neither deletes it \
             nor imports it again; to import it, take it out of the folder and put it back{name}"
        ),
        Reason::IsOurs => tracing::error!(
            "{path} is a file of the archive itself, so Depaper does not delete it; the \
             consumption folder leads into the media folder, so give it another place{name}"
        ),
        // A new name is news also after the first time.
        _ if !is_first && new_name.is_none() => {}
        Reason::CopyIsAway => tracing::warn!(
            "{path} is imported, and a stored file with its content is missing at this moment, so \
             it stays for now{name}"
        ),
        Reason::Changes => tracing::warn!(
            "{path} is imported, and something changes it at this moment, so it stays for \
             now{name}"
        ),
        Reason::Failed(error) => {
            tracing::error!("cannot delete {path} after its import: {error}{name}");
        }
    }
}
