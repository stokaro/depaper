//! A folder has one waiting stack. Tasks for the same scanner start in
//! arrival order, so a later stack cannot take these front pages twice.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Order, Query};
use depaper_database::{Connection, FromRow};
use depaper_processing::{ArchiveFile, ArchiveFiles, Mode, Settings, Source, Stop};
use depaper_storage::Folder;
use depaper_tasks::{Kind, NewTask, Outcome, Running};
use serde_json::Value;

use super::{End, ImportStep, Imports, Place, blocking, end_of, failed, not_stored, stack};
use crate::import::made::MadeFile;
use crate::{Archive, Error};

const SIDES: &str = "depaper_scan_sides";
const HALF_HOUR: i64 = 30 * 60 * 1_000_000;

/// Earlier servers left side records for completed pairs and missing
/// files. Only a task that can still run can supply a second pass.
fn active() -> depaper_database::sea_query::SimpleExpr {
    let tasks = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("status")).is_in(["pending", "started"]))
        .take();
    Expr::col(Alias::new("task_id")).in_subquery(tasks)
}

/// Take the arrival time and write it while the earlier side cannot
/// expire. A concurrent check must see this arrival or finish before it.
pub(in crate::import) async fn hold_scanner(
    connection: &mut Connection,
    folder: &str,
) -> Result<(), Error> {
    let read = Query::select()
        .column(Alias::new("arrival"))
        .from(Alias::new(SIDES))
        .and_where(Expr::col(Alias::new("folder_key")).eq(folder))
        .and_where(
            Expr::col(Alias::new("waits_until"))
                .is_not_null()
                .or(active()),
        )
        .order_by(Alias::new("arrival"), Order::Asc)
        .limit(1)
        .lock(LockType::Share)
        .take();
    connection.fetch_optional::<(i64,)>(&read).await?;
    Ok(())
}

/// Check completed front tasks only. A worker can still be saving the
/// original after the deadline if the import queue was full.
pub(in crate::import) async fn check_fronts(
    archive: &Archive,
    starting: bool,
) -> Result<(), Error> {
    let now = crate::now();
    let finished = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("status")).eq("success"))
        .take();
    // At startup a recent failure left by an earlier server can still be
    // inside the window. It must not join an unrelated third pass either.
    let deadline = Expr::col(Alias::new("waits_until"));
    let due = Query::select()
        .column(Alias::new("task_id"))
        .from(Alias::new(SIDES))
        .and_where(if starting {
            deadline.is_not_null()
        } else {
            deadline.lt(now)
        })
        .and_where(Expr::col(Alias::new("task_id")).in_subquery(finished))
        .take();
    let fronts = archive
        .database()
        .connection()
        .await?
        .fetch_all::<(i64,)>(&due)
        .await?;
    for (front,) in fronts {
        let mut transaction = archive.database().begin().await?;
        let waiting = Query::select()
            .columns(["folder_key", "arrival", "waits_until"].map(Alias::new))
            .from(Alias::new(SIDES))
            .and_where(Expr::col(Alias::new("task_id")).eq(front))
            .and_where(Expr::col(Alias::new("waits_until")).is_not_null())
            .lock(LockType::Update)
            .take();
        if let Some((folder, arrival, until)) = transaction
            .fetch_optional::<(String, i64, i64)>(&waiting)
            .await?
        {
            // A retry keeps its first arrival. Give a timely second pass
            // as long as it needs to reach the worker.
            let backs = Query::select()
                .column(Alias::new("arrived_at"))
                .expr(active())
                .from(Alias::new(SIDES))
                .and_where(Expr::col(Alias::new("folder_key")).eq(folder))
                .and_where(Expr::col(Alias::new("arrival")).gt(arrival))
                .order_by(Alias::new("arrival"), Order::Asc)
                .limit(1)
                .take();
            match transaction.fetch_optional::<(i64, bool)>(&backs).await? {
                Some((at, true)) if at <= until => {}
                _ if until < now => retire(&mut transaction, front, EndOfWait::Expired).await?,
                Some((_, false)) => retire(&mut transaction, front, EndOfWait::Unreadable).await?,
                _ => {}
            }
        }
        transaction.commit().await?;
    }
    Ok(())
}

#[derive(FromRow)]
pub(super) struct Side {
    arrived_at: i64,
    folder_key: String,
    marker: String,
    tiff: bool,
}

pub(super) struct Pair {
    previous: Option<i64>,
    waits_until: Option<i64>,
}

impl Pair {
    /// Compare arrivals, not the times at which a worker became free.
    fn new(arrived: i64, old: Option<(i64, i64)>) -> Self {
        let waiting = old.is_none_or(|(_, until)| arrived > until);
        Self {
            previous: old.map(|(id, _)| id),
            waits_until: waiting.then_some(arrived.saturating_add(HALF_HOUR)),
        }
    }

    /// Retire the earlier side in the same transaction that records the new
    /// original. A failure to make the combined PDF still leaves both files.
    pub(super) async fn commit(&self, connection: &mut Connection, task: i64) -> Result<(), Error> {
        if let Some(old) = self.previous {
            let end = if self.waits_until.is_some() {
                EndOfWait::Expired
            } else {
                EndOfWait::Paired(task)
            };
            retire(connection, old, end).await?;
        }
        let change = Query::update()
            .table(Alias::new(SIDES))
            .value(Alias::new("waits_until"), self.waits_until)
            .and_where(Expr::col(Alias::new("task_id")).eq(task))
            .take();
        connection.execute(&change).await?;
        Ok(())
    }
}

enum EndOfWait {
    Expired,
    Paired(i64),
    Unreadable,
}

/// Only the transaction that removes the waiting side may change its task.
async fn retire(
    connection: &mut Connection,
    front: i64,
    end: EndOfWait,
) -> Result<(), depaper_database::Error> {
    let remove = Query::delete()
        .from_table(Alias::new(SIDES))
        .and_where(Expr::col(Alias::new("task_id")).eq(front))
        .take();
    if connection.execute(&remove).await? == 0 {
        return Ok(());
    }
    let reason = match end {
        EndOfWait::Expired => {
            "No back pages arrived within 30 minutes. Download the original to start over."
                .to_owned()
        }
        EndOfWait::Paired(task) => {
            format!("Front pages saved. See task {task} for the result of the two-sided scan.")
        }
        EndOfWait::Unreadable => {
            "Could not read the backs. Download the original and start again with the front pages."
                .to_owned()
        }
    };
    let mut result = serde_json::json!({"scan_original":true, "reason":reason});
    let mut change = Query::update();
    if matches!(end, EndOfWait::Expired) {
        tracing::warn!(
            task = front,
            "no back pages within 30 minutes. The original scan is still on its task"
        );
        result["error_type"] = "ScanIncomplete".into();
        result["error_message"] = reason.as_str().into();
        change
            .value(Alias::new("status"), "failure")
            .value(Alias::new("finished_at"), crate::now())
            .value(Alias::new("is_acknowledged"), false);
    }
    change
        .table(Alias::new("depaper_tasks"))
        .value(Alias::new("result"), result.to_string())
        .value(
            Alias::new("message_fold"),
            depaper_database::folded(&reason),
        )
        .and_where(Expr::col(Alias::new("id")).eq(front))
        .and_where(Expr::col(Alias::new("status")).eq("success"));
    connection.execute(&change).await?;
    Ok(())
}

/// A new watcher retries regular failed imports. Retrying an unmatched
/// back scan on its own could join it to an unrelated document.
pub(super) async fn abandon(
    connection: &mut Connection,
    task: i64,
) -> Result<bool, depaper_database::Error> {
    // The backs can fail validation before we register their original.
    // In that case the saved fronts still await a file. Retire them too
    // so the operator can safely start over.
    let read = Query::select()
        .columns(["folder_key", "arrival", "arrived_at"].map(Alias::new))
        .from(Alias::new(SIDES))
        .and_where(Expr::col(Alias::new("task_id")).eq(task))
        .take();
    let Some((folder, arrival, at)) = connection
        .fetch_optional::<(String, i64, i64)>(&read)
        .await?
    else {
        return Ok(false);
    };
    let previous = Query::select()
        .columns(["task_id", "waits_until"].map(Alias::new))
        .from(Alias::new(SIDES))
        .and_where(Expr::col(Alias::new("folder_key")).eq(folder))
        .and_where(Expr::col(Alias::new("arrival")).lt(arrival))
        .and_where(Expr::col(Alias::new("waits_until")).is_not_null())
        .take();
    if let Some((old, until)) = connection.fetch_optional::<(i64, i64)>(&previous).await? {
        let end = if at > until {
            EndOfWait::Expired
        } else {
            EndOfWait::Unreadable
        };
        retire(connection, old, end).await?;
    }
    let remove = Query::delete()
        .from_table(Alias::new(SIDES))
        .and_where(Expr::col(Alias::new("task_id")).eq(task))
        .take();
    Ok(connection.execute(&remove).await? != 0)
}

pub(super) async fn is_waiting(connection: &mut Connection, id: i64) -> Result<bool, Error> {
    let read = Query::select()
        .column(Alias::new("task_id"))
        .from(Alias::new(SIDES))
        .and_where(Expr::col(Alias::new("task_id")).eq(id))
        .and_where(Expr::col(Alias::new("waits_until")).is_not_null())
        .take();
    Ok(connection.fetch_optional::<(i64,)>(&read).await?.is_some())
}

impl Imports {
    pub(super) async fn scan_side(&self, task: &Running, name: &str) -> Result<Option<Side>, End> {
        let read = Query::select()
            .columns(["arrived_at", "folder_key", "marker", "tiff"].map(Alias::new))
            .from(Alias::new(SIDES))
            .and_where(Expr::col(Alias::new("task_id")).eq(task.id))
            .take();
        self.persist(task, name, || async {
            let mut connection = self.0.archive.database().connection().await?;
            Ok(connection.fetch_optional(&read).await?)
        })
        .await
    }

    async fn pair(&self, task: &Running, name: &str, side: &Side) -> Result<Pair, End> {
        let read = Query::select()
            .columns(["task_id", "waits_until"].map(Alias::new))
            .from(Alias::new(SIDES))
            .and_where(Expr::col(Alias::new("folder_key")).eq(&side.folder_key))
            .and_where(Expr::col(Alias::new("waits_until")).is_not_null())
            .take();
        self.persist(task, name, || async {
            let mut connection = self.0.archive.database().connection().await?;
            let old = connection.fetch_optional::<(i64, i64)>(&read).await?;
            Ok(Pair::new(side.arrived_at, old))
        })
        .await
    }

    async fn front_copy(
        &self,
        task: &Running,
        name: &str,
        id: i64,
        stop: &Stop,
    ) -> Result<super::Incoming, End> {
        let known = self
            .persist(task, name, || async {
                let mut connection = self.0.archive.database().connection().await?;
                Ok(stack::source(&mut connection, id).await?)
            })
            .await?;
        let missing = || {
            failed(
                name,
                ImportStep::Failed,
                "Could not verify the saved front pages. Start again with the front pages.",
            )
        };
        let Some((key, checksum, _, _)) = known else {
            return Err(missing());
        };
        let media = self.0.media.clone();
        let wanted = checksum.clone();
        let file = blocking(move || media.open_verified(Folder::ScanSources, &key, &wanted))
            .await
            .map_err(|_| missing())?;
        let copy = self
            .private_copy(file, stop)
            .await
            .map_err(|e| not_stored(name, &e))?
            .ok_or(End::Stopped)?;
        if copy.checksum() != checksum {
            return Err(missing());
        }
        Ok(copy)
    }

    /// Inspect each input without OCR, workflows or barcode processing.
    async fn side_pdf(
        &self,
        path: &Path,
        name: &str,
        tiff: bool,
        settings: &Settings,
        stop: &Stop,
    ) -> Result<Option<ArchiveFile>, End> {
        let (imports, path, stop) = (self.clone(), path.to_owned(), stop.clone());
        let mut settings = settings.clone();
        let result = blocking(move || {
            let processor = &imports.0.processing;
            let kind = processor.identify(&path, "scan", false, &stop)?;
            let converted = match kind.media_type.as_str() {
                "application/pdf" => None,
                "image/tiff" if tiff => {
                    settings.mode = Mode::Off;
                    settings.archive_files = ArchiveFiles::Always;
                    let pdf = processor
                        .process(&path, Source::Picture, &settings, &stop)?
                        .archive;
                    if pdf.is_none() {
                        return Ok(None);
                    }
                    pdf
                }
                _ => return Ok(None),
            };
            let facts = processor.facts(converted.as_deref().unwrap_or(&path), &stop)?;
            Ok((!facts.pages.is_empty() && facts.damage.is_empty()).then_some(converted))
        })
        .await
        .map_err(|error| end_of(name, &error))?;
        result.ok_or_else(|| {
            failed(
                name,
                ImportStep::Failed,
                "Use a readable PDF, or a TIFF with two-sided TIFF support enabled.",
            )
        })
    }

    pub(super) async fn collate(
        &self,
        task: &Running,
        name: &str,
        side: Side,
        stop: &Stop,
    ) -> Result<Outcome, End> {
        self.look_for_media(task, name).await?;
        let file = Arc::new(self.open_source(task, name, stop).await?);
        self.note_content(task, name, &file).await?;
        let Place::Folder(original) = &file.place else {
            return Err(End::Stopped);
        };
        let (effect, _) = self.effect(task, name).await?;
        let settings = effect.before_options;
        let backs = self
            .side_pdf(&file.path, name, side.tiff, &settings, stop)
            .await?;
        let pair = self.pair(task, name, &side).await?;
        self.save_scan(task, &file, name, stop).await?;
        self.register_scan(task, name, &file, 1, Some(&pair))
            .await?;
        if pair.waits_until.is_some() {
            return Err(End::Waits);
        }

        let id = pair
            .previous
            .expect("only a second pass has no waiting time");
        let copy = self.front_copy(task, name, id, stop).await?;
        let fronts = self
            .side_pdf(copy.path(), name, side.tiff, &settings, stop)
            .await?;
        let first = fronts.as_deref().unwrap_or(copy.path()).to_owned();
        let second = backs.as_deref().unwrap_or(&file.path).to_owned();
        let (imports, until) = (self.clone(), stop.clone());
        let joined = blocking(move || imports.0.processing.collate(&first, &second, &until))
            .await
            .map_err(|error| match error {
                super::ProcessingError::File(super::FileError::ExtraBackPages { .. }) => {
                    let message = format!(
                        "{error}. Both originals are on tasks {id} and {}. \
                         Start again with the front pages.",
                        task.id
                    );
                    failed(name, ImportStep::Failed, message)
                }
                _ => end_of(name, &error),
            })?;
        let joined = MadeFile::New(
            self.take_in(joined)
                .await
                .map_err(|error| not_stored(name, &error))?,
        );
        let stem = Path::new(name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("scan");
        let title = format!("{stem}-collated.pdf");
        let mut relative = PathBuf::new();
        if let Some(parent) = original.name.parent() {
            for part in parent.iter().filter(|part| *part != side.marker.as_str()) {
                relative.push(part);
            }
        }
        relative.push(&title);
        let mut input: serde_json::Map<String, Value> =
            serde_json::from_str(&task.input).expect("the input is an object");
        input.insert("filename".into(), title.into());
        input.insert(
            "source_path".into(),
            relative.to_string_lossy().into_owned().into(),
        );
        input.insert("mime_type".into(), "application/pdf".into());
        let mut private = Place::Area(joined.name().into()).to_json();
        private["scan_path"] = original
            .folder
            .join(relative)
            .to_string_lossy()
            .into_owned()
            .into();
        let child = NewTask {
            kind: Kind::ConsumeFile,
            trigger: task.trigger_source,
            owner: None,
            input,
            private_input: Some(private.to_string()),
        };
        self.enqueue_parts(task, name, vec![joined], vec![child], None)
            .await
    }
}
