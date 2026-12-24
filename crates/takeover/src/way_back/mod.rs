//! A start after the way back: paperless-ngx has worked in the same media
//! folder since the takeover, and now Depaper goes on with its own data.
//!
//! Both programs trust the paths in their database. Since the takeover,
//! paperless-ngx can have renamed or deleted a file and given its place to
//! another document, whose readers are other people. So Depaper knows its files
//! by more than their names: a note has the number, the size and the time that
//! the file system gave, and there is a checksum of the content. Nothing else
//! says that a file is the right one. The old database only says where to look
//! for it. This module changes no file and nothing in the old tables.

mod disk;
mod first;
mod hints;
mod notes;
mod report;
mod versions;
mod write;

use std::sync::Arc;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Database, DatabaseSettings, Snapshot, Takeover, counted};
use depaper_storage::MediaStore;

use crate::check::{OldDatabase, numbers, place, traces};
use crate::error::{IGNORE, REPORT, TAKE_OVER_AGAIN};
use crate::{Error, Places, State};
use disk::{Check, Progress};
use hints::{Hints, OldDocuments, TakenOver, milliseconds, newest_change};
use notes::{Note, keep_files_of_old_documents};
use report::Loss;
use versions::{FILES, Stored, Version};

pub use first::note_files;
pub use report::report;

const INSTALLATION: &str = "depaper_installation";

/// How many versions one step looks at.
const STEP: usize = 1000;

/// Compares the files of Depaper with the old installation, and tells the
/// administrator what paperless-ngx has done since the takeover.
///
/// Without an old database that Depaper can read, the start goes on. An error
/// means that nobody knows whose files are in the media folder.
pub async fn look(places: &Places, database: &Database, state: &State) -> Result<(), Error> {
    protect_old_files(places, database).await;
    if state.mark != Some(Takeover::Finished) {
        return Ok(());
    }
    let start = Start {
        places,
        database,
        media: MediaStore::find(&places.media_directory)?,
        traces: traces(places).await?,
        last: LastLook::read(&places.database).await?,
    };
    let plan = match start.with_old_database().await {
        Ok(Some(plan)) => plan,
        Ok(None) => {
            tracing::info!(
                "{} is not there anymore, or it has no data of paperless-ngx. Depaper goes on \
                 without it, and uses only the files that it knows",
                place(places)
            );
            start.without_old_database(true).await?
        }
        Err(error) => {
            tracing::error!(
                "Depaper took its data over from {}, but cannot read it now: {error}. So it does \
                 not see which files paperless-ngx has renamed since then, and which documents it \
                 has added. Depaper uses only the files that it knows, and counts all others as \
                 lost. Repair the old database or restore it from a backup, or remove it if \
                 nobody needs it, and start Depaper again",
                place(places)
            );
            start.without_old_database(false).await?
        }
    };
    let Some(changes) = start.compare(&plan).await? else {
        // The next step of the start finds out that the whole folder is
        // missing, and stops.
        return Ok(());
    };
    let seen = Query::update()
        .table(Alias::new(INSTALLATION))
        .value(Alias::new("old_installation_seen"), plan.seen.clone())
        .take();
    database.connection().await?.execute(&seen).await?;
    start.report(&plan, &changes).await
}

/// The notes of interrupted imports count in every installation with an old
/// database, also when the user keeps the data of Depaper.
async fn protect_old_files(places: &Places, database: &Database) {
    let protect = async || {
        let notes = Note::with_files(&mut database.connection().await?).await?;
        if notes.is_empty() {
            return Ok(());
        }
        match OldDatabase::find(places).await? {
            Some(mut old) => keep_files_of_old_documents(&mut old.snapshot, database, notes).await,
            None => Ok(()),
        }
    };
    let protected: Result<(), Error> = protect().await;
    if let Err(error) = protected {
        // An import still recognizes its own files.
        tracing::warn!("cannot compare the files of interrupted imports: {error}");
    }
}

/// What the last start wrote about the old installation.
struct LastLook {
    seen: Option<String>,
    takeover: TakenOver,
    /// The administrator knows the documents that are not newer.
    ignored: i64,
}

#[derive(Default, sqlx::FromRow)]
struct LastLookRow {
    old_installation_seen: Option<String>,
    takeover_started_at: Option<i64>,
    takeover_last_document_id: Option<i64>,
    ignored_old_added_at: Option<i64>,
}

impl LastLook {
    async fn read(settings: &DatabaseSettings) -> Result<Self, Error> {
        let sql = format!(
            "SELECT old_installation_seen, takeover_started_at, takeover_last_document_id, \
             ignored_old_added_at FROM {INSTALLATION}"
        );
        let mut rows = Snapshot::open(settings).await?.all(sql).await?;
        let row: LastLookRow = rows.pop().unwrap_or_default();
        Ok(Self {
            seen: row.old_installation_seen,
            takeover: TakenOver {
                began_at: row.takeover_started_at.unwrap_or(i64::MIN),
                last_number: row.takeover_last_document_id.unwrap_or(0),
            },
            ignored: row.ignored_old_added_at.unwrap_or(i64::MIN),
        })
    }
}

/// What a start needs for its look at the old installation.
struct Start<'a> {
    places: &'a Places,
    database: &'a Database,
    media: MediaStore,
    /// The files that change when paperless-ngx runs.
    traces: String,
    last: LastLook,
}

/// Which files a start has to look at.
struct Plan {
    versions: Vec<(i64, Hints)>,
    /// The number of their files.
    files: usize,
    /// For the next start. Without it, the next one looks at all files.
    seen: Option<String>,
    /// Whether these are all files.
    is_complete: bool,
    /// The documents and versions that only the old database has.
    new: Vec<(i64, i64)>,
}

/// What a start has found, for the log.
#[derive(Default)]
struct Changes {
    moved: Vec<(i64,)>,
    /// How many versions have a file without any note about the right one.
    unknown: usize,
}

impl Plan {
    fn new(versions: impl Iterator<Item = (Version, Hints)>, is_complete: bool) -> Self {
        let mut files = 0;
        let versions = versions.map(|(version, hints)| {
            files += version.paths.iter().flatten().count();
            (version.id, hints)
        });
        Self {
            versions: versions.collect(),
            files,
            seen: None,
            is_complete,
            new: Vec::new(),
        }
    }
}

impl Start<'_> {
    /// `None` without an old database. The errors are those of the old one, or
    /// they come again without it.
    async fn with_old_database(&self) -> Result<Option<Plan>, Error> {
        let Some(OldDatabase { mut snapshot, .. }) = OldDatabase::find(self.places).await? else {
            return Ok(None);
        };
        let old = &mut snapshot;
        let seen = format!("{} {}", self.traces, newest_change(old).await?);
        // Paperless-ngx has worked since the last start. Its database can be
        // older than its files, so only the files can say what they are.
        let is_complete = self.last.seen.as_ref() != Some(&seen);
        let versions = Version::read(&self.places.database, false).await?;
        let documents = OldDocuments::read(old, &versions, &self.last.takeover).await?;
        let versions = versions.into_iter().zip(documents.hints);
        let versions = versions.filter(|(version, hints)| {
            is_complete || version.is_lost.contains(&true) || hints.iter().any(Option::is_some)
        });
        Ok(Some(Plan {
            seen: Some(seen),
            new: documents.new,
            ..Plan::new(versions, is_complete)
        }))
    }

    async fn without_old_database(&self, is_gone: bool) -> Result<Plan, Error> {
        // Paperless-ngx cannot have worked without its database. If the files
        // of a running one have not changed since the last look, nobody has
        // put the database back for a while, and the last answers still count.
        let seen = is_gone.then(|| format!("{} gone", self.traces));
        let is_complete = seen.is_none() || self.last.seen != seen;
        let versions = Version::read(&self.places.database, !is_complete).await?;
        let versions = versions
            .into_iter()
            .map(|version| (version, Hints::default()));
        Ok(Plan {
            seen,
            ..Plan::new(versions, is_complete)
        })
    }

    /// Looks at the files, and writes the results after each step. So a start
    /// that somebody stops has done a part of the work for the next one.
    ///
    /// The result is nothing if the media folder has no original at all. Then
    /// nothing is lost: the disk is probably not there.
    async fn compare(&self, plan: &Plan) -> Result<Option<Changes>, Error> {
        if plan.is_complete && plan.files > 0 {
            tracing::info!(
                "paperless-ngx can have worked since the last start, so Depaper looks at its {}. \
                 It reads those that are new or copied",
                counted(plan.files, "file")
            );
        }
        let media = Arc::new(self.media.clone());
        let mut progress = Progress::new(plan.files);
        let mut changes = Changes::default();
        let mut has_original = !plan.is_complete || plan.versions.is_empty();
        let mut waiting = Vec::new();
        for step in plan.versions.chunks(STEP) {
            let ids: Vec<_> = step.iter().map(|(id, _)| *id).collect();
            let mut stored = Stored::read(&mut self.database.connection().await?, &ids).await?;
            let checks = step.iter().filter_map(|(id, hints)| {
                let stored = stored.remove(id)?;
                Some(Check::new(stored, hints.clone()))
            });
            let mut checks: Vec<_> = checks.collect();
            let store = Arc::clone(&media);
            (checks, progress) = blocking(move || {
                for check in &mut checks {
                    check.look(&store, &mut progress);
                }
                (checks, progress)
            })
            .await;
            has_original |= checks.iter().any(Check::has_original);
            waiting.extend(checks.into_iter().filter(Check::is_news));
            if has_original {
                write::write(self.database, &self.media, &waiting).await?;
                for check in waiting.drain(..) {
                    changes.unknown += usize::from(check.has_unknown_loss());
                    if check.has_moved() {
                        changes.moved.push((check.stored.version.id,));
                    }
                }
            }
        }
        Ok(has_original.then_some(changes))
    }

    async fn report(&self, plan: &Plan, changes: &Changes) -> Result<(), Error> {
        let places = self.places;
        if !changes.moved.is_empty() {
            tracing::info!(
                "paperless-ngx has renamed files of the documents and versions with the {} since \
                 the last start, and Depaper uses the new names",
                numbers(&changes.moved)
            );
        }
        if changes.unknown > 0 {
            tracing::warn!(
                "Depaper has no note about thumbnails or archive files of {}, because a \
                 development version stored them or took them over. So it cannot know whether \
                 they are the right ones, and does not send them. It cannot make them again yet, \
                 see https://github.com/stokaro/depaper/issues/118. {}",
                versions(changes.unknown),
                other_way(places)
            );
        }
        let lost = Loss::read(&places.database, true).await?;
        if !lost.is_empty() {
            let ids: Vec<_> = lost.iter().map(|loss| (loss.id,)).collect();
            tracing::warn!(
                "files of {} are lost: those with the {}. They are not at their places, or other \
                 files are there. Paperless-ngx has deleted or replaced them after the takeover, \
                 or somebody else has. Depaper answers that these files are missing, and does not \
                 touch what is at their places now. \"{REPORT}\" names every file and its place. \
                 If you have a copy, put it there and start Depaper again, or upload the original \
                 as a new document. {} To stop this message, run \"{IGNORE}\"",
                versions(lost.len()),
                numbers(&ids),
                other_way(places)
            );
        }
        let ignored = milliseconds(self.last.ignored);
        let new = plan.new.iter();
        let new = new.filter(|(_, added)| milliseconds(*added) > ignored);
        let new: Vec<_> = new.map(|(id, _)| (*id,)).collect();
        if !new.is_empty() {
            tracing::warn!(
                "{} has {} that paperless-ngx added after the takeover: those with the {}. \
                 Depaper does not show them, and its own documents with these numbers are other \
                 ones. \"{REPORT}\" names them all. To keep them, start paperless-ngx v3.6.3 \
                 again, download them there, and upload them in Depaper. {} To stop this message, \
                 run \"{IGNORE}\"",
                place(places),
                versions(new.len()),
                numbers(&new),
                other_way(places)
            );
        }
        Ok(())
    }
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let work = tokio::task::spawn_blocking(work);
    work.await.expect("the function does not panic")
}

/// For example "2 documents and versions".
fn versions(count: usize) -> String {
    match count {
        1 => "1 document or version".into(),
        count => format!("{count} documents and versions"),
    }
}

fn other_way(places: &Places) -> String {
    format!(
        "Or run \"{TAKE_OVER_AGAIN}\" to use {} again as it is now. This removes all documents \
         that were added in Depaper since the takeover, and all changes that were made in it. \
         Rights and users that changed in paperless-ngx also count in Depaper only after that.",
        place(places)
    )
}

/// Writes that the administrator knows the lost files that the last start
/// found, and the documents that only the old database has now.
pub async fn ignore(places: &Places) -> Result<(), Error> {
    let database = Database::connect(&places.database).await?;
    let known = Query::update()
        .table(Alias::new(FILES))
        .value(Alias::new("loss_is_known"), true)
        .and_where(Expr::col(Alias::new("lost_files")).is_not_null())
        .take();
    database.connection().await?.execute(&known).await?;
    if let Some(mut old) = OldDatabase::find(places).await? {
        let added = crate::old::expression(old.snapshot.system(), "added", crate::old::Kind::Time);
        let sql = format!("SELECT CAST(MAX({added}) AS BIGINT) FROM documents_document");
        let newest = old.snapshot.all::<(Option<i64>,)>(sql).await?[0].0;
        let ignored = Query::update()
            .table(Alias::new(INSTALLATION))
            .value(Alias::new("ignored_old_added_at"), newest)
            .take();
        database.connection().await?.execute(&ignored).await?;
    }
    database.close().await;
    Ok(())
}

/// What a takeover sees of the old installation before it begins to copy.
pub async fn seen(places: &Places, old: &mut OldDatabase) -> Result<String, Error> {
    let traces = traces(places).await?;
    Ok(format!(
        "{traces} {}",
        newest_change(&mut old.snapshot).await?
    ))
}
