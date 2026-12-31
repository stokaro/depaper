//! The full-text search. The database has the truth, and the index is a copy
//! of it that a task of the server keeps in step. `docs/search.md` explains how.

mod entries;
mod found;
mod keeper;
mod rebuild;
mod semantic;
mod turns;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, SystemTime};

use depaper_database::Connection;
use depaper_database::sea_query::{
    Alias, Expr, ExprTrait, OnConflict, Order, Query, SelectStatement, UnionType,
};
use depaper_search::{Index, Language};
use depaper_texts::Text;
use jiff::tz::TimeZone;
use tokio::sync::{Notify, watch};
use tokio::time::Instant;

use crate::{Archive, Error, now, reasons};

pub use found::{SearchHit, SearchOrder, SearchResult, SearchText, name_for_search};
pub use rebuild::Rebuild;
pub use semantic::{IndexAction, IndexHealth};
pub(crate) use semantic::{Passage, identity as embedding_identity};
use turns::Turns;

const STAMPS: &str = "depaper_search_stamps";

/// How long a search waits for the last changes. After that it answers with
/// what the index has, and says so.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

/// A change can end its transaction this long after it has written its stamp,
/// in microseconds. The clocks of two servers can differ by this too. What takes
/// longer waits for the next comparison of all documents.
const LONGEST_CHANGE: i64 = 300_000_000;

/// Notes that these documents have a new state, or are gone. The query has
/// their IDs in its only column. The index follows by itself.
pub(crate) async fn update_later(
    connection: &mut Connection,
    documents: SelectStatement,
) -> Result<(), Error> {
    stamp(connection, STAMPS, documents).await
}

/// Writes a new stamp for each of these documents into a table that has one row for a
/// document. The stamp of a document only goes up.
pub(crate) async fn stamp(
    connection: &mut Connection,
    table: &'static str,
    documents: SelectStatement,
) -> Result<(), Error> {
    let (id, stamp) = (Alias::new("id"), Alias::new("stamp"));
    let (table, changed) = (Alias::new(table), Alias::new("changed"));
    // The first part finds nothing. It only gives the column a name.
    let mut ids = Query::select()
        .expr_as(Expr::val(0_i64), id.clone())
        .from(Alias::new("depaper_installation"))
        .and_where(Expr::val(1_i64).eq(0_i64))
        .take();
    ids.union(UnionType::Distinct, documents);
    let id = Expr::col((changed.clone(), id));
    // All changes write their stamps in the same order, so that two of them do
    // not wait for each other.
    let rows = Query::select()
        .expr(id.clone())
        .expr(Expr::val(now()))
        .from_subquery(ids, changed)
        .and_where(Expr::val(1_i64).eq(1_i64))
        .order_by_expr(id, Order::Asc)
        .take();
    // The clock can stand still or go back, but the stamp never does.
    let old = Expr::col((table.clone(), stamp.clone()));
    let higher = Expr::case(old.clone().gte(now()), old.add(1)).finally(now());
    let insert = Query::insert()
        .into_table(table)
        .columns([Alias::new("document_id"), stamp.clone()])
        .select_from(rows)
        .expect("the query has two columns")
        .on_conflict(
            OnConflict::column(Alias::new("document_id"))
                .value(stamp, higher)
                .to_owned(),
        )
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

/// The search index of an archive. Clones share it. `Archive::keep_search_index`
/// does the work.
#[derive(Clone, Debug)]
pub struct SearchIndex(Arc<Shared>, Option<Arc<semantic::Settings>>);

struct Shared {
    folder: PathBuf,
    language: Option<Language>,
    time_zone: TimeZone,
    least_relation: Option<f64>,
    /// What searches use.
    index: RwLock<Option<Index>>,
    progress: Mutex<Progress>,
    /// The time of the last look at the changes in the database.
    looked_at: AtomicI64,
    /// A search met a problem that the files of the index can have caused.
    is_suspicious: AtomicBool,
    /// Counts the steps of the task that keeps the index.
    steps: watch::Sender<u64>,
    wake: Notify,
    turns: Turns,
}

/// How far the index is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Progress {
    /// Nobody has compared the index with the database yet.
    Unknown,
    /// Every state of a document that the last look found is in the index.
    Complete,
    /// So many of the documents have to get a new entry first.
    Behind { left: usize, all: usize },
    /// The reason is only in the log. It can name the server and the user of the database.
    Failed,
}

/// What the status page of the server says about the index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchState {
    pub status: SearchStatus,
    /// What is wrong, if something is.
    pub message: Option<Text>,
    /// The time of the last write.
    pub last_change: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchStatus {
    /// Searches find everything.
    Complete,
    /// Some documents are missing or have old entries.
    Behind,
    Failed,
}

impl SearchIndex {
    /// The index in this folder. Nothing happens before
    /// `Archive::keep_search_index`. The language is for the forms of words, and
    /// the time zone decides where a day begins.
    ///
    /// With a `least_relation`, a query also finds words with a small typing
    /// error. A result in the order of the scores then leaves out the documents
    /// that are too weak beside the best one, which has the relation 1.
    pub fn new(
        folder: PathBuf,
        language: Option<Language>,
        time_zone: TimeZone,
        least_relation: Option<f64>,
    ) -> Self {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        Self(
            Arc::new(Shared {
                folder,
                language,
                time_zone,
                // The best document itself is always good enough.
                least_relation: least_relation.map(|least| least.min(1.0)),
                index: RwLock::default(),
                progress: Mutex::new(Progress::Unknown),
                looked_at: AtomicI64::new(0),
                is_suspicious: AtomicBool::new(false),
                steps: watch::Sender::new(0),
                wake: Notify::new(),
                turns: Turns::new(cores),
            }),
            None,
        )
    }

    pub fn state(&self) -> SearchState {
        let progress = self.progress();
        let status = match progress {
            Progress::Complete => SearchStatus::Complete,
            Progress::Unknown | Progress::Behind { .. } => SearchStatus::Behind,
            Progress::Failed => SearchStatus::Failed,
        };
        let message = match progress {
            Progress::Complete => None,
            Progress::Unknown => Some(Text::StatusIndexCompared),
            Progress::Behind { left, all } => Some(Text::StatusIndexBehind {
                left: left as u64,
                all: all as u64,
            }),
            Progress::Failed => Some(Text::StatusIndexFails),
        };
        SearchState {
            status,
            message,
            last_change: self.index().and_then(|index| index.last_change()),
        }
    }

    fn progress(&self) -> Progress {
        let progress = self.0.progress.lock();
        progress.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Everybody who waits looks again after this.
    fn set_progress(&self, new: Progress) {
        let progress = self.0.progress.lock();
        *progress.unwrap_or_else(PoisonError::into_inner) = new;
        self.0.steps.send_modify(|steps| *steps += 1);
    }

    fn index(&self) -> Option<Index> {
        let index = self.0.index.read();
        index.unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_index(&self, new: Option<Index>) {
        let index = self.0.index.write();
        *index.unwrap_or_else(PoisonError::into_inner) = new;
    }

    /// The oldest stamp that the next look at the changes has to read.
    fn since(&self) -> i64 {
        self.0.looked_at.load(Ordering::Relaxed) - LONGEST_CHANGE
    }

    /// Lets the server check the index after an error of a search in it, and
    /// returns a warning for the user. Other errors stay what they are.
    fn suspect(&self, error: Error) -> Result<Text, Error> {
        if !matches!(error, Error::SearchIndex(_) | Error::SearchStopped) {
            return Err(error);
        }
        let reasons = reasons(&error);
        tracing::error!("a search failed, so Depaper checks the search index: {reasons}");
        self.0.is_suspicious.store(true, Ordering::Relaxed);
        self.0.wake.notify_one();
        Ok(Text::IndexChecked)
    }

    /// A post-import script can search for the new document immediately.
    pub(crate) async fn ready_for_script(&self, archive: &Archive) -> Result<bool, Error> {
        let (index, warning) = self.settle(archive).await?;
        Ok(index.is_some() && warning.is_none())
    }

    /// Waits until the index has all changes that ended before this call, and
    /// returns that index. If it takes too long, the text says what a search can
    /// miss.
    async fn settle(&self, archive: &Archive) -> Result<(Option<Index>, Option<Text>), Error> {
        let until = Instant::now() + LONGEST_WAIT;
        let mut steps = self.0.steps.subscribe();
        loop {
            steps.borrow_and_update();
            // In this order: the progress changes first if the server starts to
            // use another index.
            let index = self.index();
            let progress = self.progress();
            let left = match (&progress, &index) {
                (Progress::Complete, Some(index)) => {
                    let mut connection = archive.database().connection().await?;
                    let changed = entries::changed(&mut connection, self.since()).await?;
                    drop(connection);
                    match changed.is_empty() {
                        true => 0,
                        false => {
                            let index = index.clone();
                            match entries::differences(index, changed, false).await {
                                Ok(different) => different.len(),
                                Err(error) => return Ok((None, Some(self.suspect(error)?))),
                            }
                        }
                    }
                }
                _ => 1,
            };
            if left == 0 {
                return Ok((index, None));
            }
            self.0.wake.notify_one();
            let is_long = matches!(progress, Progress::Behind { .. } | Progress::Failed);
            if is_long
                || tokio::time::timeout_at(until, steps.changed())
                    .await
                    .is_err()
            {
                return Ok((index, Some(warning(&progress))));
            }
        }
    }
}

/// What a user reads about a result that can be wrong.
fn warning(progress: &Progress) -> Text {
    match progress {
        // Not how many, because the user cannot see all documents.
        Progress::Behind { .. } => Text::IndexIncomplete,
        Progress::Failed => Text::IndexBroken,
        Progress::Unknown | Progress::Complete => Text::IndexBehind,
    }
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut debug = formatter.debug_struct("SearchIndex");
        debug.field("folder", &self.folder).finish_non_exhaustive()
    }
}

/// Runs work on the disk or the processor away from the threads for requests.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, depaper_search::Error> + Send + 'static,
) -> Result<T, Error> {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => Ok(result?),
        // The library stops this way at a file that has nonsense in it.
        Err(_) => Err(Error::SearchStopped),
    }
}
