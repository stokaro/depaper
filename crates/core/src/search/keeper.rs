//! Brings the index in step with the database.

use std::collections::BTreeSet;
use std::path::Path;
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
        if self.search_index().is_some_and(|search| search.1.is_some()) {
            tokio::join!(self.keep_text_index(), self.watch_embeddings());
        } else {
            self.keep_text_index().await;
        }
    }

    async fn keep_text_index(&self) {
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
                    let general = without_files(&problem, &search.0.folder);
                    if known_problem.as_ref() != Some(&general) {
                        let (folder, problem) = (search.0.folder.display(), escaped(&problem));
                        tracing::error!("the search index in {folder} is not in step: {problem}");
                    }
                    keeper.start_again();
                    search.set_progress(Progress::Failed);
                    known_problem = Some(general);
                    sleep(pause).await;
                    pause = Ord::min(pause * 2, LONGEST_PAUSE);
                }
            }
        }
    }
}

/// A problem without the names of files in the folder. Each try makes new ones,
/// and a full disk stays the same problem. A part of the index has a random name,
/// and some errors have only this name, without the folder.
fn without_files(problem: &str, folder: &Path) -> String {
    let folder = folder.display().to_string();
    let mut parts = problem.split(&*folder);
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let end = part.find(ends_name);
        text.push_str(&part[end.unwrap_or(part.len())..]);
    }
    let words = text.split_inclusive(ends_name).map(|word| {
        let name = word.trim_end_matches(ends_name);
        let id = name.split('.').next().unwrap_or_default();
        let is_part = id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit());
        if is_part { &word[name.len()..] } else { word }
    });
    words.collect()
}

fn ends_name(next: char) -> bool {
    next.is_whitespace() || matches!(next, '"' | '\'')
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
    /// Why there is a new index, if the log has its beginning and not its end.
    begun: Option<String>,
    /// Whether the log says that many documents need an entry, and not yet that
    /// all have one.
    is_announced: bool,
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
            begun: None,
            is_announced: false,
            written: 0,
        }
    }

    /// Forgets what the last steps did, because a step failed. The log still has
    /// what they wrote.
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
        let last_removal = match is_full {
            true => entries::last_removal(&mut connection).await?,
            false => 0,
        };
        let states = match is_full {
            true => entries::all(&mut connection).await?,
            false => entries::changed(&mut connection, self.search.since()).await?,
        };
        drop(connection);
        let count = states.len();
        let mut work = entries::differences(index.clone(), states.clone(), is_full).await?;
        if !work.is_empty() {
            // Another server on the same folder can have done it.
            work = after_others(&index, &states, is_full).await?;
        }
        if !work.is_empty() {
            let all = Ord::max(count, usize::try_from(index.len()).unwrap_or(usize::MAX));
            let writer = match self.writer(&index, work.len(), all).await {
                Err(Error::SearchIndex(depaper_search::Error::Busy)) => return Ok(Next::AtWork),
                writer => writer?,
            };
            // Or it ended its work a moment ago.
            work = after_others(&index, &states, is_full).await?;
            self.write(writer, work, all).await?;
        }
        if last_removal > index.cleaned_until() {
            self.clean(&index, last_removal).await?;
        }
        if is_full {
            self.compared = Some(Instant::now());
        }
        self.search.0.looked_at.store(began, Ordering::Relaxed);
        let is_announced = std::mem::take(&mut self.is_announced);
        if self.begun.take().is_some() || is_announced {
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
        if self.begun.as_deref() != Some(problem) {
            tracing::info!("{problem}, so Depaper builds a new one from the database");
            self.begun = Some(problem.into());
        }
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
        self.search.set_index(Some(index.clone()));
        Ok(index)
    }

    /// A writer for so many entries. Only one server on a folder can have one.
    async fn writer(&mut self, index: &Index, left: usize, all: usize) -> Result<Writer, Error> {
        let (memory, threads) = match left > MANY {
            true => {
                self.search.set_progress(Progress::Behind { left, all });
                // The next one is larger.
                self.writer = None;
                (MEMORY_FOR_MANY, THREADS_FOR_MANY)
            }
            false => (SMALLEST_MEMORY, 1),
        };
        match self.writer.take() {
            Some(writer) => Ok(writer),
            None => {
                let index = index.clone();
                blocking(move || index.writer(memory, threads)).await
            }
        }
    }

    async fn write(&mut self, writer: Writer, work: Vec<State>, all: usize) -> Result<(), Error> {
        let is_large = work.len() > MANY;
        if is_large && !self.is_announced {
            let left = work.len();
            tracing::info!("{left} of {all} documents need a new entry in the search index");
            self.is_announced = true;
        }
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

    /// Lets no text of a document that is gone for good stay in the files of the
    /// index. The end of the server can interrupt it, and then the next
    /// comparison finds that it is still to do.
    async fn clean(&mut self, index: &Index, last_removal: i64) -> Result<(), Error> {
        match self.writer(index, 0, 0).await {
            Ok(mut writer) => {
                writer.clean(last_removal);
                self.writer = Some(writer);
                Ok(())
            }
            // Another server works on the same folder, and does this too.
            Err(Error::SearchIndex(depaper_search::Error::Busy)) => Ok(()),
            Err(error) => Err(error),
        }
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

/// What is still to do after the last changes of another server on the folder.
async fn after_others(index: &Index, states: &[State], is_full: bool) -> Result<Vec<State>, Error> {
    let of_others = index.clone();
    blocking(move || of_others.refresh()).await?;
    entries::differences(index.clone(), states.to_vec(), is_full).await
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
                next.into_iter().try_for_each(|entry| writer.put(entry))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_the_same_problem_with_each_try() {
        let problem = |file: &str| {
            let text = format!(
                "the search index has a problem: No space left on device in \"/data dir/search{file}\", \
                 and nothing else"
            );
            without_files(&text, Path::new("/data dir/search"))
        };
        assert_eq!(problem("/index-17/a1.term"), problem("/index-18/ff.pos"));
        let expected = "the search index has a problem: No space left on device in \"\", and \
                        nothing else";
        assert_eq!(problem("/index-17/a1.term"), expected);
        // The name of a part of the index can stand there without the folder.
        let part = |name: &str| {
            let text = format!("IoError {{ code: 28, filepath: \"{name}\" }}");
            without_files(&text, Path::new("/data"))
        };
        let first = part("2f0eaef345974cc5b303cf472ac5a84e.fieldnorm");
        assert_eq!(first, "IoError { code: 28, filepath: \"\" }");
        assert_eq!(first, part("91d1c0b27f5e4b6c8a3d5e7f90123456.store"));
        assert_ne!(first, part("meta.json"));
        assert_eq!(
            without_files("another one", Path::new("/data")),
            "another one"
        );
    }
}
