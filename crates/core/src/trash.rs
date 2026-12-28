//! The trash: documents, and single versions, that somebody deleted. They stay
//! there until somebody restores them or removes them for good, or until the
//! server does it after some days.
//!
//! `docs/trash.md` explains the rules, and the order of the steps when an
//! original goes for good. In short: first the database is final, and then the
//! files go.

mod bundles;
mod entries;
mod files;
mod notes;
mod removal;
mod renewed;
mod stuck;
pub(crate) mod task;

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use depaper_database::sea_query::{Alias, Expr, Query};
use depaper_database::{Connection, counted};
use depaper_storage::{Folder, MediaLock, MediaStore, TrashFolder};
use tokio::sync::Mutex;
use tokio::time::{sleep, timeout};

use crate::document::parts::FILES;
use crate::document::version::choose_newest;
use crate::document::{these, touch};
use crate::import::blocking;
use crate::live::Event;
use crate::object::repeated;
use crate::workflow::run::start_later;
use crate::{Action, Actor, Archive, Error, Kind, Moves, Right, moves, now, reasons, search};
pub(crate) use bundles::remove_bundle_files;
use entries::{Entry, hold};
pub use entries::{TrashOrder, TrashSelection};
use files::Run;
pub(crate) use notes::{
    NewFile, ReturnedName, begin_renewal, coming_thumbnail, give_new_files, noted_places, places_of,
};
use removal::Removed;
pub(crate) use stuck::Stuck;

/// How long a request waits for the files after the database is final. An import
/// or another server can have the lock of the media folder. The work goes on
/// without the request.
const LONGEST_WAIT: Duration = Duration::from_secs(10);

/// How often the server looks whether an export has ended.
const LOOK_AT_EXPORT: Duration = Duration::from_secs(60);

/// How many entries one transaction removes.
const AT_ONCE: usize = 200;

const MICROSECONDS_OF_DAY: i64 = 24 * 60 * 60 * 1_000_000;

/// A file in the media folder: its folder, and its path below that.
pub type FilePlace = (Folder, String);

type Answer = Pin<Box<dyn Future<Output = Result<Vec<FilePlace>, String>> + Send>>;

/// The question to the database of an old installation: which names does it have,
/// for any of its documents, that some disk takes for one of these? The answer
/// has the names as they are in that database. Without an old database, there are
/// none. The error says why nobody knows it.
#[derive(Clone)]
pub struct OldFiles(Arc<dyn Fn(Vec<FilePlace>) -> Answer + Send + Sync>);

impl OldFiles {
    pub fn new<F>(question: impl Fn(Vec<FilePlace>) -> F + Send + Sync + 'static) -> Self
    where
        F: Future<Output = Result<Vec<FilePlace>, String>> + Send + 'static,
    {
        Self(Arc::new(move |files| Box::pin(question(files))))
    }

    pub(crate) async fn named(&self, files: Vec<FilePlace>) -> Result<Vec<FilePlace>, String> {
        (self.0)(files).await
    }
}

impl std::fmt::Debug for OldFiles {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("OldFiles").finish_non_exhaustive()
    }
}

/// The trash of an archive. Clones share one state.
#[derive(Clone)]
pub struct Trash(Arc<Inner>);

struct Inner {
    archive: Archive,
    media: MediaStore,
    /// Gets the originals that would be deleted otherwise.
    folder: Option<TrashFolder>,
    old_files: Option<OldFiles>,
    /// Whether only the notes about documents that were read again are followed.
    only_renewals: bool,
    /// For the names of new archive files. Without it, somebody looks at them later.
    moves: Option<Moves>,
    /// Only one at a time works on the files.
    turn: Mutex<()>,
    /// Whether somebody looks for the end of an export already.
    waits: AtomicBool,
}

impl std::fmt::Debug for Trash {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let folder = &self.0.folder;
        formatter
            .debug_struct("Trash")
            .field("folder", folder)
            .finish_non_exhaustive()
    }
}

impl Trash {
    /// Without `old_files`, no file goes in an installation that has seen an old
    /// database.
    pub fn new(
        archive: Archive,
        media: MediaStore,
        folder: Option<PathBuf>,
        old_files: Option<OldFiles>,
    ) -> Self {
        Self(Arc::new(Inner {
            archive,
            media,
            folder: folder.map(TrashFolder::new),
            old_files,
            only_renewals: false,
            moves: None,
            turn: Mutex::new(()),
            waits: AtomicBool::new(false),
        }))
    }

    /// For the files of documents that are read again. It leaves the originals of
    /// removed documents alone.
    pub(crate) fn of_renewals(
        archive: Archive,
        media: MediaStore,
        old_files: Option<OldFiles>,
        moves: Moves,
    ) -> Self {
        Self(Arc::new(Inner {
            archive,
            media,
            folder: None,
            old_files,
            only_renewals: true,
            moves: Some(moves),
            turn: Mutex::new(()),
            waits: AtomicBool::new(false),
        }))
    }

    /// Does what is left after the version was read again. The caller has the lock of
    /// the media folder. After an error, the note stays, and somebody else goes on.
    pub(crate) async fn end_renewal(&self, lock: &Arc<MediaLock>, version: i64) {
        let _turn = self.0.turn.lock().await;
        let mut run = Run::default();
        let done = self.0.follow_these(lock, &[version], &mut run).await;
        if let Err(error) = done {
            tracing::error!(
                "the old files of the version {version} stay for now, and the server tries it \
                 again at its next start and when it empties the trash: {}",
                reasons(&error)
            );
        }
        if run.is_exported {
            self.wait_for_export();
        }
    }

    /// Goes on with the files when no export needs them anymore. A program that ends before
    /// that leaves the notes to the server.
    fn wait_for_export(&self) {
        if self.0.waits.swap(true, Ordering::Relaxed) {
            return;
        }
        tracing::info!(
            "an export runs, so the files of removed documents and the old files of those that \
             were read again stay until its end"
        );
        let trash = self.clone();
        tokio::spawn(async move {
            loop {
                sleep(LOOK_AT_EXPORT).await;
                let media = trash.0.media.clone();
                match blocking(move || media.is_exported()).await {
                    Ok(true) => {}
                    // The next step has the same error, and says it.
                    Ok(false) | Err(_) => break,
                }
            }
            trash.0.waits.store(false, Ordering::Relaxed);
            // Boxed, because the removal can wait again.
            let removal: Pin<Box<dyn Future<Output = ()> + Send>> =
                Box::pin(async move { trash.remove_files(None).await });
            removal.await;
        });
    }

    /// Ends what programs have left that were killed while they read documents again.
    /// Files that wait for the end of the old data are no news.
    pub(crate) async fn end_renewals(&self, stuck: &mut Stuck) -> Result<(), Error> {
        let open = async || {
            let mut connection = self.0.archive.database().connection().await?;
            notes::open_renewals(&mut connection).await
        };
        let ready = stuck.ready(&open().await?);
        if !ready.is_empty() {
            self.remove_files(Some(&ready)).await;
            stuck.remember(&ready, open().await?);
        }
        Ok(())
    }

    /// Brings these entries back as they were, or none of them if there is a
    /// problem with one.
    pub async fn restore(&self, actor: &Actor, ids: &[i64]) -> Result<(), Error> {
        actor.require(Right::To(Action::Delete, Kind::Document))?;
        let archive = &self.0.archive;
        let restored = repeated(|| async {
            let mut transaction = archive.database().begin().await?;
            let entries = hold(&mut transaction, actor, ids).await?;
            restore(&mut transaction, &entries).await?;
            transaction.commit().await?;
            let documents = entries.iter().map(|entry| entry.document_id);
            Ok::<Vec<_>, Error>(documents.collect())
        });
        let restored = restored.await?;
        archive.ring();
        archive.follow_names(restored).await;
        Ok(())
    }

    /// Removes these entries for good. Without a list, it is everything that the
    /// actor sees in the trash. The result has the IDs of what is gone: somebody
    /// else can restore or remove an entry at the same moment.
    ///
    /// When this returns, the database is final. The files are gone too, unless
    /// something holds them up. Then a later run removes them.
    pub async fn empty(&self, actor: &Actor, ids: Option<&[i64]>) -> Result<Vec<i64>, Error> {
        actor.require(Right::To(Action::Delete, Kind::Document))?;
        let mut connection = self.0.archive.database().connection().await?;
        let ids = match ids {
            Some(ids) => {
                entries::check(&mut connection, actor, ids).await?;
                ids.to_vec()
            }
            None => entries::all_of(&mut connection, actor, None).await?,
        };
        drop(connection);
        let mut removed = Removed::default();
        let result = self.remove(actor, ids, None, &mut removed).await;
        // After an error, the documents of the first portions are gone too.
        let Removed {
            entries,
            versions,
            lost,
        } = removed;
        let trash = self.clone();
        let files = tokio::spawn(async move {
            trash.name_lost(lost).await;
            trash.remove_files(Some(&versions)).await;
            trash.remove_bundle_files().await;
        });
        if timeout(LONGEST_WAIT, files).await.is_err() {
            tracing::info!("the files of removed documents go as soon as the media folder is free");
        }
        result.map(|()| entries)
    }

    /// How many documents and versions [`Trash::empty_old`] removes if it runs
    /// at this time, in microseconds since 1970.
    pub async fn count_old(&self, days: i64, time: i64) -> Result<usize, Error> {
        let mut connection = self.0.archive.database().connection().await?;
        let before = days_before(time, days);
        let ids = entries::all_of(&mut connection, &Actor::system(), Some(before)).await?;
        Ok(ids.len())
    }

    /// Removes what has been in the trash of any user for more than these days,
    /// and finishes everything that earlier runs have left. Returns the number
    /// of documents and versions.
    pub async fn empty_old(&self, days: i64) -> Result<usize, Error> {
        let before = days_before(now(), days);
        let actor = Actor::system();
        let database = self.0.archive.database();
        let corrected = repeated(|| async {
            let mut transaction = database.begin().await?;
            let corrected = entries::correct_times(&mut transaction).await?;
            transaction.commit().await?;
            Ok::<_, Error>(corrected)
        });
        let corrected = corrected.await?;
        if corrected > 0 {
            tracing::warn!(
                "{} in the trash had a time of deletion that cannot be right, because the clock was \
                 wrong; the time of deletion is now",
                counted(corrected, "document")
            );
        }
        let mut connection = database.connection().await?;
        let ids = entries::all_of(&mut connection, &actor, Some(before)).await?;
        drop(connection);
        let mut removed = Removed::default();
        let result = self.remove(&actor, ids, Some(before), &mut removed);
        let result = result.await;
        self.name_lost(removed.lost).await;
        self.finish().await;
        result?;
        let count = removed.entries.len();
        let (documents, days) = (counted(count, "document"), counted(days, "day"));
        tracing::info!("removed {documents} from the trash after {days}");
        Ok(count)
    }

    /// Removes the files of all documents that are gone from the database. A
    /// server calls this at its start, because the last one can have stopped in
    /// the middle of it.
    pub async fn finish(&self) {
        self.remove_files(None).await;
        self.remove_bundle_files().await;
    }

    /// Adds what is gone to `removed`, also if an error follows.
    async fn remove(
        &self,
        actor: &Actor,
        mut ids: Vec<i64>,
        before: Option<i64>,
        removed: &mut Removed,
    ) -> Result<(), Error> {
        ids.sort_unstable();
        ids.dedup();
        for portion in ids.chunks(AT_ONCE) {
            let archive = &self.0.archive;
            let done = repeated(|| async {
                let mut transaction = archive.database().begin().await?;
                let mut change = archive.change(&mut transaction, actor);
                let done = removal::remove(&mut change, portion, before).await?;
                transaction.commit().await?;
                Ok::<_, Error>(done)
            });
            removed.extend(done.await?);
            archive.ring();
            archive.task_bell().ring();
        }
        Ok(())
    }
}

fn days_before(time: i64, days: i64) -> i64 {
    time.saturating_sub(days.saturating_mul(MICROSECONDS_OF_DAY))
}

async fn restore(connection: &mut Connection, entries: &[Entry]) -> Result<(), Error> {
    let system = connection.system();
    let (versions, documents): (Vec<&Entry>, Vec<&Entry>) =
        entries.iter().partition(|entry| entry.is_version());
    let documents: Vec<_> = documents.iter().map(|entry| entry.id).collect();
    if !documents.is_empty() {
        let update = Query::update()
            .table(Alias::new(Kind::Document.place().table))
            .value(Alias::new("deleted_at"), Option::<i64>::None)
            .and_where(system.id_in_set(Expr::col(Alias::new("id")), &documents))
            .take();
        connection.execute(&update).await?;
        // The time of the last change stays, like every other value.
        search::update_later(connection, these(system, &documents)).await?;
        // Their labels can be others now.
        moves::mark(connection, &documents).await?;
        Event::documents_changed(connection, &documents).await?;
    }
    if versions.is_empty() {
        return Ok(());
    }
    let ids: Vec<_> = versions.iter().map(|entry| entry.id).collect();
    let update = Query::update()
        .table(Alias::new(FILES))
        .value(Alias::new("deleted_at"), Option::<i64>::None)
        .and_where(system.id_in_set(Expr::col(Alias::new("id")), &ids))
        .take();
    connection.execute(&update).await?;
    let mut documents: Vec<_> = versions.iter().map(|entry| entry.document_id).collect();
    documents.sort_unstable();
    documents.dedup();
    for document in &documents {
        choose_newest(connection, *document).await?;
    }
    let documents = these(system, &documents);
    touch(connection, documents.clone()).await?;
    // Their text can be another one now, as after the deletion of a version.
    start_later(connection, documents.clone()).await?;
    search::update_later(connection, documents).await
}
