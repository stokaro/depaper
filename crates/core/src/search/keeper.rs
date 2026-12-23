//! Brings the index in step with the database.

use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::time::Duration;

use depaper_database::sea_query::{Alias, Query};
use depaper_search::{Folder, Index, SMALLEST_MEMORY, Writer};
use tokio::time::{Instant, sleep, timeout};

use super::entries::{self, Entries, State};
use super::{Progress, SearchIndex, blocking};
use crate::{Archive, Error, causes, counted, escaped, now, reasons};

/// How often the server looks for changes. A search does not wait for that,
/// because it looks by itself.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// How often the server compares all documents. It finds what is not in the
/// stamps: a database that somebody replaced, or a change that took too long.
const COMPARE_EVERY: Duration = Duration::from_secs(300);

/// The pause after a problem gets longer up to this.
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// Joining small files of the index needs somebody who starts the next step.
const PAUSE_AT_WORK: Duration = Duration::from_millis(100);

/// Users do not wait for more changes than this, and read a note instead.
const MANY: usize = 1000;

/// Memory and threads for many changes. A few changes need the smallest
/// amount.
const MEMORY_FOR_MANY: usize = 128 << 20;
const THREADS_FOR_MANY: usize = 4;

/// How many documents one step reads from the database.
const AT_ONCE: usize = 200;

/// Until then, a large amount of new entries is not on the disk.
const COMMIT_EVERY: Duration = Duration::from_secs(10);

impl Archive {
    /// Keeps the search index in step with the archive. It never ends, so a
    /// server runs it as a task of its own. It is safe to drop at any time.
    pub async fn keep_search_index(&self) {
        let Some(search) = self.search_index() else {
            return;
        };
        let mut keeper = Keeper::new(self, search);
        let mut known_problem = None;
        let mut is_second_try = false;
        let mut pause = LOOK_EVERY;
        loop {
            match keeper.step().await {
                Ok(next) => {
                    if known_problem.take().is_some() {
                        tracing::info!("the search index works again");
                    }
                    is_second_try = false;
                    pause = LOOK_EVERY;
                    match next {
                        Next::AtWork => sleep(PAUSE_AT_WORK).await,
                        Next::Wait => {
                            // A search that needs a change does not wait.
                            let _ = timeout(LOOK_EVERY, search.0.wake.notified()).await;
                        }
                    }
                }
                // A command that builds a new index removes the old one, perhaps
                // in the middle of a step.
                Err(error) if !is_second_try => {
                    let reasons = reasons(&error);
                    tracing::debug!("a step for the search index failed: {reasons}");
                    is_second_try = true;
                    keeper.start_again();
                }
                Err(error) => {
                    let problem = causes(&error);
                    if known_problem.as_ref() != Some(&problem) {
                        let (folder, problem) = (search.0.folder.display(), escaped(&problem));
                        tracing::error!("the search index in {folder} is not in step: {problem}");
                    }
                    keeper.start_again();
                    search.set_progress(Progress::Failed(problem.clone()));
                    known_problem = Some(problem);
                    sleep(pause).await;
                    pause = Ord::min(pause * 2, LONGEST_PAUSE);
                }
            }
        }
    }
}

/// The place of the index. It belongs to this archive, and to the last takeover
/// of an old one, because a takeover writes documents without stamps.
pub(super) async fn folder(archive: &Archive, search: &SearchIndex) -> Result<Folder, Error> {
    let installation = Query::select()
        .columns(["uuid", "takeover_finished_at"].map(Alias::new))
        .from(Alias::new("depaper_installation"))
        .take();
    let mut connection = archive.database().connection().await?;
    let found = connection.fetch_optional(&installation).await?;
    let (id, taken_over): (String, Option<i64>) = found.unwrap_or_default();
    let archive = match taken_over {
        Some(time) => format!("{id} {time}"),
        None => id,
    };
    let shared = &search.0;
    Ok(Folder::new(shared.folder.clone(), shared.language, archive))
}

/// When the next step should be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Next {
    AtWork,
    Wait,
}

pub(super) struct Keeper<'a> {
    archive: &'a Archive,
    search: &'a SearchIndex,
    folder: Option<Folder>,
    /// Only while there is work, so that another process gets its turn.
    writer: Option<Writer>,
    /// The time of the last comparison of all documents.
    compared: Option<Instant>,
    /// Whether the files of the index are as the server wrote them.
    is_checked: bool,
    /// Whether the log has the beginning of a new index and not its end.
    is_begun: bool,
    /// How many entries changed since the start.
    pub written: usize,
}

impl<'a> Keeper<'a> {
    pub fn new(archive: &'a Archive, search: &'a SearchIndex) -> Self {
        Self {
            archive,
            search,
            folder: None,
            writer: None,
            compared: None,
            is_checked: false,
            is_begun: false,
            written: 0,
        }
    }

    /// Forgets what the last steps did, because a step failed.
    fn start_again(&mut self) {
        self.writer = None;
        self.compared = None;
        self.is_checked = false;
    }

    /// Looks for changes once, and writes them into the index.
    pub async fn step(&mut self) -> Result<Next, Error> {
        if self.search.0.is_suspicious.swap(false, Ordering::Relaxed) {
            self.search.set_progress(Progress::Unknown);
            self.is_checked = false;
        }
        let mut index = self.open().await?;
        if !self.is_checked {
            if let Some(problem) = problem(index.clone()).await {
                index = self.begin(&problem).await?;
            }
            self.is_checked = true;
        }
        let began = now();
        let is_full = self
            .compared
            .is_none_or(|time| time.elapsed() >= COMPARE_EVERY);
        let mut connection = self.archive.database().connection().await?;
        let states = match is_full {
            true => entries::all(&mut connection).await?,
            false => entries::changed(&mut connection, self.search.since()).await?,
        };
        drop(connection);
        let count = states.len();
        let mut work = entries::differences(index.clone(), states.clone(), is_full).await?;
        if !work.is_empty() {
            // Another server on the same folder can have done it.
            let of_others = index.clone();
            blocking(move || of_others.refresh()).await?;
            work = entries::differences(index.clone(), states, is_full).await?;
        }
        let is_large = work.len() > MANY;
        if !work.is_empty() {
            let all = Ord::max(count, usize::try_from(index.len()).unwrap_or(usize::MAX));
            match self.write(&index, work, all).await {
                Err(Error::SearchIndex(depaper_search::Error::Busy)) => return Ok(Next::AtWork),
                result => result?,
            }
        }
        if is_full {
            self.compared = Some(Instant::now());
        }
        self.search.0.looked_at.store(began, Ordering::Relaxed);
        if std::mem::take(&mut self.is_begun) || is_large {
            let documents = counted(index.len(), "document");
            tracing::info!("the search index is complete, with {documents}");
        }
        self.search.set_progress(Progress::Complete);
        self.tidy().await
    }

    /// The index that counts now. Without a usable one, it is a new one.
    async fn open(&mut self) -> Result<Index, Error> {
        let folder = match &self.folder {
            Some(folder) => folder.clone(),
            None => folder(self.archive, self.search).await?,
        };
        self.folder = Some(folder.clone());
        let to_look = folder.clone();
        let current = blocking(move || Ok(to_look.current())).await?;
        let old = self.search.index();
        if let Some(index) = &old
            && current.as_deref() == Some(index.name())
        {
            return Ok(index.clone());
        }
        self.start_again();
        self.search.set_progress(Progress::Unknown);
        let open = move || {
            let index = folder.open()?;
            remove_others(&folder);
            Ok(index)
        };
        match blocking(open).await {
            Ok(index) => {
                self.search.set_index(Some(index.clone()));
                Ok(index)
            }
            // A server with other settings or of another version uses the same
            // folder. Two of them must not replace the index of each other.
            Err(problem @ Error::SearchIndex(depaper_search::Error::Outdated(_)))
                if old.is_some() =>
            {
                Err(problem)
            }
            Err(problem) => self.begin(&problem.to_string()).await,
        }
    }

    /// Puts an empty index in the place of the old one. The next steps fill it.
    async fn begin(&mut self, problem: &str) -> Result<Index, Error> {
        tracing::info!("{problem}, so Depaper builds a new one from the database");
        self.start_again();
        self.search.set_progress(Progress::Unknown);
        let folder = match &self.folder {
            Some(folder) => folder.clone(),
            None => folder(self.archive, self.search).await?,
        };
        let index = blocking(move || {
            let index = folder.begin()?.publish()?;
            remove_others(&folder);
            Ok(index)
        })
        .await?;
        self.is_checked = true;
        self.is_begun = true;
        self.search.set_index(Some(index.clone()));
        Ok(index)
    }

    async fn write(&mut self, index: &Index, work: Vec<State>, all: usize) -> Result<(), Error> {
        let is_large = work.len() > MANY;
        if is_large {
            let left = work.len();
            tracing::info!("{left} of {all} documents need a new entry in the search index");
            self.search.set_progress(Progress::Behind { left, all });
            // The next one is larger.
            self.writer = None;
        }
        let writer = match self.writer.take() {
            Some(writer) => writer,
            None => {
                let (memory, threads) = match is_large {
                    true => (MEMORY_FOR_MANY, THREADS_FOR_MANY),
                    false => (SMALLEST_MEMORY, 1),
                };
                let index = index.clone();
                blocking(move || index.writer(memory, threads)).await?
            }
        };
        let writer = fill(self.archive, writer, &work, |left| {
            if is_large {
                self.search.set_progress(Progress::Behind { left, all });
            }
        })
        .await?;
        self.writer = Some(writer);
        self.written += work.len();
        Ok(())
    }

    async fn tidy(&mut self) -> Result<Next, Error> {
        let Some(mut writer) = self.writer.take() else {
            return Ok(Next::Wait);
        };
        self.writer = blocking(move || Ok(writer.tidy()?.then_some(writer))).await?;
        Ok(match self.writer {
            Some(_) => Next::AtWork,
            None => Next::Wait,
        })
    }
}

/// Removes what a stop or an earlier index left. A problem with that is no
/// reason to stop, because the next start tries again.
pub(super) fn remove_others(folder: &Folder) {
    if let Err(error) = folder.remove_others() {
        tracing::warn!("cannot remove an old search index: {error}");
    }
}

/// What is wrong with the files of an index. Nobody but Depaper changes them,
/// so another content is from a crash or a broken disk.
async fn problem(index: Index) -> Option<String> {
    match blocking(move || index.damaged_files()).await {
        Ok(files) if files.is_empty() => None,
        Ok(files) => Some(format!(
            "the search index is damaged in {}",
            files.join(", ")
        )),
        Err(error) => Some(error.to_string()),
    }
}

/// Writes new entries for these documents. `progress` gets the number of the
/// ones that are left after each commit.
pub(super) async fn fill(
    archive: &Archive,
    mut writer: Writer,
    work: &[State],
    mut progress: impl FnMut(usize),
) -> Result<Writer, Error> {
    let mut last_commit = Instant::now();
    let mut left = work.len();
    for part in work.chunks(AT_ONCE) {
        // One connection for each part, so that others get their turn.
        let mut connection = archive.database().connection().await?;
        let ids: Vec<_> = part
            .iter()
            .filter_map(|(id, stamp)| stamp.map(|_| *id))
            .collect();
        let mut entries = Entries::read(&mut connection, &ids).await?;
        let mut gone: BTreeSet<_> = part.iter().map(|(id, _)| *id).collect();
        loop {
            let next = entries.next(&mut connection).await?;
            if next.is_empty() {
                break;
            }
            for entry in &next {
                gone.remove(&entry.id);
            }
            writer = blocking(move || {
                next.iter().try_for_each(|entry| writer.put(entry))?;
                Ok(writer)
            })
            .await?;
        }
        drop(connection);
        gone.iter().for_each(|id| writer.remove(*id));
        left -= part.len();
        if left == 0 || last_commit.elapsed() >= COMMIT_EVERY {
            writer = blocking(move || {
                writer.commit()?;
                writer.tidy()?;
                Ok(writer)
            })
            .await?;
            last_commit = Instant::now();
            progress(left);
        }
    }
    Ok(writer)
}
