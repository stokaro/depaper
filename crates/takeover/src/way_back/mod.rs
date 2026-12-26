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
mod removed;
mod report;
mod versions;
mod write;

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Database, DatabaseSettings, Snapshot, counted};
use depaper_storage::MediaStore;

use crate::check::{OldDatabase, first, numbers, place, traces};
use crate::error::{IGNORE, REPORT, TAKE_OVER_AGAIN};
use crate::{Error, Places};
use disk::{Check, Progress};
use hints::{Hints, OldDocuments, TakenOver, milliseconds, newest_change};
use notes::{Note, keep_files_of_old_documents};
use report::Loss;
use versions::{FILES, Part, Stored, Version};

pub use first::note_files;
use removed::only_in_depaper;
pub use removed::{named_files, remove_new_names};
pub use report::report;

const INSTALLATION: &str = "depaper_installation";

/// How many versions one step looks at.
const STEP: usize = 1000;

/// Compares the files of Depaper with the old installation, and tells the
/// administrator what paperless-ngx has done since the takeover.
///
/// Without an old database that Depaper can read, the start goes on. An error
/// means that nobody knows whose files are in the media folder.
///
/// Depaper can also have begun beside an old installation without a takeover.
/// Then the two have separate documents, but one media folder. So the look is
/// only about the files of Depaper.
pub async fn look(
    places: &Places,
    database: &Database,
    is_taken_over: bool,
    is_beside_old_data: bool,
) -> Result<(), Error> {
    protect_old_files(places, database).await;
    let last = LastLook::read(&places.database).await?;
    if !is_taken_over && !is_beside_old_data && last.seen.is_none() {
        return Ok(());
    }
    let start = Start {
        places,
        database,
        is_taken_over,
        media: MediaStore::find(&places.media_directory)?,
        traces: traces(places).await?,
        last,
    };
    let plan = match is_taken_over {
        true => start.plan().await?,
        false => start.without_old_database(true).await?,
    };
    let Some(moved) = start.compare(&plan).await? else {
        // The next step of the start finds out that the whole folder is
        // missing, and stops.
        return Ok(());
    };
    let seen = Query::update()
        .table(Alias::new(INSTALLATION))
        .value(Alias::new("old_installation_seen"), plan.seen.clone())
        .take();
    database.writer().await?.execute(&seen).await?;
    start.report(&plan, &moved).await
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
    /// Otherwise, Depaper began with an empty archive.
    is_taken_over: bool,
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
    /// Those from the takeover that it does not have anymore.
    gone: Vec<i64>,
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
            gone: Vec::new(),
        }
    }
}

impl Start<'_> {
    async fn plan(&self) -> Result<Plan, Error> {
        match self.with_old_database().await {
            Ok(Some(plan)) => Ok(plan),
            Ok(None) => {
                tracing::info!(
                    "{} is not there anymore, or it has no data of paperless-ngx. Depaper goes on \
                     without it, and uses only the files that it knows",
                    place(self.places)
                );
                self.without_old_database(true).await
            }
            Err(error) => {
                tracing::error!(
                    "Depaper took its data over from {}, but cannot read it now: {error}. So it \
                     does not see which files paperless-ngx has renamed since then, and which \
                     documents it has added. Depaper uses only the files that it knows, and counts \
                     all others as lost. Repair the old database or restore it from a backup, or \
                     remove it if nobody needs it, and start Depaper again",
                    place(self.places)
                );
                self.without_old_database(false).await
            }
        }
    }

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
            gone: documents.gone,
            ..Plan::new(versions, is_complete)
        }))
    }

    /// Looks only for the files that Depaper knows, at their own places.
    async fn without_old_database(&self, is_readable: bool) -> Result<Plan, Error> {
        // If the files of a running paperless-ngx have not changed since the
        // last look, it has not worked, and the last answers still count.
        let seen = is_readable.then(|| format!("{} gone", self.traces));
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
    /// The result has the numbers of the versions with a new name. It is nothing
    /// if the media folder has no original at all. Then nothing is lost: the
    /// disk is probably not there.
    async fn compare(&self, plan: &Plan) -> Result<Option<Vec<(i64,)>>, Error> {
        if plan.is_complete && plan.files > 0 {
            tracing::info!(
                "paperless-ngx can have worked since the last start, so Depaper looks at its {}. \
                 It reads those that are new or copied",
                counted(plan.files, "file")
            );
        }
        let mut look = Look {
            database: self.database,
            media: Arc::new(self.media.clone()),
            progress: Progress::new(plan.files),
            has_original: !plan.is_complete || plan.versions.is_empty(),
            waiting: Vec::new(),
            moved: Vec::new(),
        };
        let mut held = look.at(&plan.versions).await?;
        // The documents at those places can have moved away in a later step.
        while !held.is_empty() {
            let still_held = look.at(&held).await?;
            if still_held.len() == held.len() {
                break;
            }
            held = still_held;
        }
        look.moved.sort_unstable();
        look.moved.dedup();
        Ok(look.has_original.then_some(look.moved))
    }

    async fn report(&self, plan: &Plan, moved: &[(i64,)]) -> Result<(), Error> {
        let places = self.places;
        if !moved.is_empty() {
            tracing::info!(
                "paperless-ngx has renamed files of the documents and versions with the {} since \
                 the last start, and Depaper uses the new names",
                numbers(moved)
            );
        }
        let other_way = match self.is_taken_over {
            true => other_way(places) + " ",
            false => String::new(),
        };
        let gone = only_in_depaper(&places.database, &plan.gone).await?;
        let mut lost = Loss::read(&places.database, true).await?;
        // The message about these documents says it.
        let deleted: HashSet<_> = gone.iter().map(|version| version.id).collect();
        lost.retain(|loss| !(loss.is_only_thumbnail() && deleted.contains(&loss.id)));
        let (lost, unknown): (Vec<_>, Vec<_>) = lost.into_iter().partition(Loss::is_known);
        if !unknown.is_empty() {
            tracing::warn!(
                "Depaper has no note about thumbnails or archive files of {}. A development \
                 version stored them or took them over, or they were missing before. So Depaper \
                 cannot know whether the files at their places are the right ones, and does not \
                 send them. \"document_archiver\" makes archive files again, and \
                 \"document_thumbnails\" thumbnails. \"{REPORT}\" names them. {other_way}To \
                 stop this message, run \"{IGNORE}\"",
                versions(unknown.len())
            );
        }
        if !lost.is_empty() {
            let ids: BTreeSet<_> = lost.iter().map(|loss| (loss.id,)).collect();
            let mut with_loss = Version::read(&places.database, true).await?;
            with_loss.retain(|version| ids.contains(&(version.id,)));
            let ids: Vec<_> = ids.into_iter().collect();
            tracing::warn!(
                "files of {} are lost: those with the {}. These files are not at their places, or \
                 other files are there: {}. Paperless-ngx or somebody else has deleted or replaced them. \
                 Depaper answers that these files are missing, and does not touch what is at \
                 their places now. \"{REPORT}\" names every file and its place. If you have a \
                 copy, put it there and start Depaper again, or upload the original as a new \
                 document. {other_way}To stop this message, run \"{IGNORE}\"",
                versions(lost.len()),
                numbers(&ids),
                self.files(&with_loss, true)
            );
        }
        // Later starts do not repeat it, because the report has it too.
        if plan.is_complete && !gone.is_empty() {
            let ids: Vec<_> = gone.iter().map(|version| (version.id,)).collect();
            tracing::warn!(
                "{} does not have {} from the takeover anymore: those with the {}. Paperless-ngx \
                 has deleted them, or this is another database. Depaper has given other names to \
                 their files, so it still has the documents and these files: {}. Their thumbnails \
                 can be missing. If nobody should have these documents, delete them in Depaper \
                 too, and empty the trash. \"{REPORT}\" names all files",
                place(places),
                versions(gone.len()),
                numbers(&ids),
                self.files(&gone, false)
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
                 again, download them there, and upload them in Depaper. {other_way}To stop this \
                 message, run \"{IGNORE}\"",
                place(places),
                versions(new.len()),
                numbers(&new)
            );
        }
        Ok(())
    }
}

impl Start<'_> {
    /// The places of the first files of these versions that are lost, or that are
    /// not. For the others, nobody needs the thumbnails.
    fn files(&self, versions: &[Version], is_lost: bool) -> String {
        let files = versions.iter().flat_map(|version| {
            let parts = Part::ALL.into_iter().filter(move |part| {
                let is_wanted = is_lost || *part != Part::Thumbnail;
                is_wanted && version.is_lost[*part as usize] == is_lost
            });
            parts.filter_map(|part| version.place(part, &self.places.media_directory))
        });
        first(&files.collect::<Vec<_>>())
    }
}

/// The state of a look that goes on from step to step.
struct Look<'a> {
    database: &'a Database,
    media: Arc<MediaStore>,
    progress: Progress,
    has_original: bool,
    /// The results until there is an original.
    waiting: Vec<Check>,
    moved: Vec<(i64,)>,
}

impl Look<'_> {
    /// The result has the versions that did not get a new place, because
    /// another document has the same content there.
    async fn at(&mut self, versions: &[(i64, Hints)]) -> Result<Vec<(i64, Hints)>, Error> {
        let mut held = Vec::new();
        for step in versions.chunks(STEP) {
            let ids: Vec<_> = step.iter().map(|(id, _)| *id).collect();
            let mut stored = Stored::read(&mut self.database.connection().await?, &ids).await?;
            let checks = step.iter().filter_map(|(id, hints)| {
                let stored = stored.remove(id)?;
                Some(Check::new(stored, hints.clone()))
            });
            let checks = checks.collect();
            let mut checks = self.on_disk(checks, Check::look).await;
            // Each turn takes a new place away from one version at least.
            while write::leave_held_places(self.database, &mut checks).await? {
                checks = self.on_disk(checks, Check::look_again).await;
            }
            for check in &checks {
                if check.held.iter().any(Option::is_some) {
                    let [original, archive] = check.hints.clone();
                    let [held_original, held_archive] = check.held.clone();
                    let hints = [original.or(held_original), archive.or(held_archive)];
                    held.push((check.id(), hints));
                }
            }
            self.has_original |= checks.iter().any(Check::has_original);
            self.waiting
                .extend(checks.into_iter().filter(Check::is_news));
            if self.has_original {
                write::write(self.database, &self.media, &self.waiting).await?;
                let moved = self.waiting.drain(..).filter(Check::has_moved);
                self.moved.extend(moved.map(|check| (check.id(),)));
            }
        }
        Ok(held)
    }

    async fn on_disk(
        &mut self,
        mut checks: Vec<Check>,
        look: fn(&mut Check, &MediaStore, &mut Progress),
    ) -> Vec<Check> {
        let media = Arc::clone(&self.media);
        let mut progress = self.progress.clone();
        (checks, self.progress) = blocking(move || {
            for check in &mut checks {
                look(check, &media, &mut progress);
            }
            (checks, progress)
        })
        .await;
        checks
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
/// found.
pub async fn ignore_losses(database: &Database) -> Result<(), Error> {
    let known = Query::update()
        .table(Alias::new(FILES))
        .value(Alias::new("loss_is_known"), true)
        .and_where(Expr::col(Alias::new("lost_files")).is_not_null())
        .take();
    database.writer().await?.execute(&known).await?;
    Ok(())
}

/// Writes that the administrator knows the documents that only the old database
/// has now.
pub async fn ignore_documents(places: &Places, database: &Database) -> Result<(), Error> {
    let Some(mut old) = OldDatabase::find(places).await? else {
        return Ok(());
    };
    let added = crate::old::expression(old.snapshot.system(), "added", crate::old::Kind::Time);
    let sql = format!("SELECT CAST(MAX({added}) AS BIGINT) FROM documents_document");
    let newest = old.snapshot.all::<(Option<i64>,)>(sql).await?[0].0;
    let ignored = Query::update()
        .table(Alias::new(INSTALLATION))
        .value(Alias::new("ignored_old_added_at"), newest)
        .take();
    database.writer().await?.execute(&ignored).await?;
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
