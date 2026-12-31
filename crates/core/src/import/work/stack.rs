//! A stack has its own original, even when it yields no documents.
//! All child imports become visible together, after the scan is safe.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_processing::{
    ArchiveFile, ArchiveFiles, BarcodeRules, Mode, PageCode, Settings, Source, Stop,
};
use depaper_storage::{Folder, Identity};
use depaper_tasks::{Kind, NewTask, Outcome, Running, Task};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    End, Fate, FileEnd, ImportStep, Imports, Note, Opened, OwnFile, Place, StoredFile, blocking,
    end_of, failed, failure, file_name, folder, mails, notes, progress,
};
use crate::Error;
use crate::import::made::MadeFile;

const SOURCES: &str = "depaper_scan_sources";
const PARTS: &str = "depaper_scan_parts";

/// Remember the first reading. A new search on each PDF would see codes
/// beyond the original page limit and could split a part again.
#[derive(Serialize, Deserialize)]
pub(super) struct Reading {
    pub codes: Vec<PageCode>,
    pub prefix: Option<String>,
    pub tags: Vec<(i32, String)>,
    pub store: bool,
}

impl Reading {
    pub fn of(task: &Task) -> Option<Self> {
        let private: Value = serde_json::from_str(task.private_input.as_deref()?).ok()?;
        serde_json::from_value(private.get("scan_part")?.clone()).ok()
    }
}

pub(super) struct Stack<'a> {
    pub file: &'a Arc<Opened>,
    pub converted: Option<ArchiveFile>,
    pub incomplete: bool,
    pub ranges: Vec<(u32, u32)>,
    pub rules: &'a BarcodeRules,
    pub codes: &'a [PageCode],
    pub tags: Vec<(i32, String)>,
    pub store: bool,
}

impl Stack<'_> {
    fn reading(&self, first: u32, last: u32) -> Reading {
        let here = |page: i32| u32::try_from(page).is_ok_and(|n| (first..=last).contains(&n));
        let codes = self
            .codes
            .iter()
            .filter(|code| here(code.page))
            .cloned()
            .map(|mut code| {
                code.page -= i32::try_from(first - 1).expect("a label has a page number");
                code
            })
            .collect();
        Reading {
            codes,
            prefix: self.rules.asn.then(|| self.rules.prefix.clone()),
            tags: self
                .tags
                .iter()
                .filter(|(page, _)| !self.rules.split_tags || here(*page))
                .cloned()
                .collect(),
            store: self.store,
        }
    }

    fn task(&self, parent: &Task, index: usize, file: &MadeFile) -> NewTask {
        let (first, last) = self.ranges[index];
        let name = file_name(parent);
        // A combined scan is already in the staging area. Its two paths
        // still describe the folder that supplies the workflow rules.
        let (source_path, scan_path) = match &self.file.place {
            Place::Area(_) => {
                let private = parent
                    .private_input
                    .as_deref()
                    .and_then(|json| serde_json::from_str::<Value>(json).ok());
                match private
                    .as_ref()
                    .and_then(|value| value["scan_path"].as_str())
                {
                    Some(path) => (
                        parent
                            .input_value("source_path")
                            .unwrap_or_else(|| name.clone().into()),
                        path.to_owned(),
                    ),
                    None => (name.clone().into(), name.clone()),
                }
            }
            Place::Folder(file) => (
                file.name.to_string_lossy().into_owned().into(),
                file.path().to_string_lossy().into_owned(),
            ),
        };
        let stem = Path::new(&name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("scan");
        let name = format!("{stem}_document_{index}.pdf");
        let mut input: serde_json::Map<String, Value> =
            serde_json::from_str(&parent.input).expect("the input is an object");
        input.insert("filename".into(), name.clone().into());
        input.insert("source_path".into(), source_path);
        input.insert("mime_type".into(), "application/pdf".into());
        if let Some(fields) = input.get_mut("overrides").and_then(Value::as_object_mut)
            && fields.contains_key("filename")
        {
            fields.insert("filename".into(), name.into());
        }
        let mut private = Place::Area(file.name().to_owned()).to_json();
        private["scan_part"] =
            serde_json::to_value(self.reading(first, last)).expect("a scan is JSON");
        private["scan_path"] = scan_path.into();
        if parent.hides_details() {
            private[Task::HIDE_DETAILS] = true.into();
        }
        NewTask {
            kind: Kind::ConsumeFile,
            trigger: parent.trigger_source,
            owner: parent.owner_id,
            input,
            private_input: Some(private.to_string()),
        }
    }
}

pub(super) async fn source(
    connection: &mut Connection,
    task: i64,
) -> Result<Option<(String, String, i32, Option<i64>)>, depaper_database::Error> {
    let query = Query::select()
        .columns(["storage_id", "checksum", "parts", "sender_id"].map(Alias::new))
        .from(Alias::new(SOURCES))
        .and_where(Expr::col(Alias::new("task_id")).eq(task))
        .take();
    connection.fetch_optional(&query).await
}

async fn record_source(
    connection: &mut Connection,
    task: &Running,
    checksum: &str,
    parts: i32,
) -> Result<Option<i64>, Error> {
    let sender = progress::owner(connection, task).await?;
    let insert = Query::insert()
        .into_table(Alias::new(SOURCES))
        .columns(["task_id", "sender_id", "storage_id", "checksum", "parts"].map(Alias::new))
        .values_panic([
            task.id.into(),
            sender.into(),
            task.task_id.clone().into(),
            checksum.to_owned().into(),
            parts.into(),
        ])
        .take();
    connection.execute(&insert).await?;
    Ok(sender)
}

enum Saved {
    Pages,
    Fronts,
    Skipped,
}

#[derive(Default)]
struct Completed {
    imported: usize,
    skipped: usize,
}

async fn completed(
    connection: &mut Connection,
    task: i64,
) -> Result<Completed, depaper_database::Error> {
    let ids = Query::select()
        .column(Alias::new("task_id"))
        .from(Alias::new(PARTS))
        .and_where(Expr::col(Alias::new("source_id")).eq(task))
        .take();
    let done = Query::select()
        .columns(["status", "document_id", "result"].map(Alias::new))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("id")).in_subquery(ids))
        .take();
    let rows: Vec<(String, Option<i64>, Option<String>)> = connection.fetch_all(&done).await?;
    // A skip leaves a private source. It completes the child task without
    // creating a document. Retrying the whole stack would repeat the rest.
    let mut parts = Completed::default();
    for (status, document, result) in rows {
        let flags = result
            .as_deref()
            .and_then(|text| serde_json::from_str::<Value>(text).ok());
        if status == "success"
            && flags
                .as_ref()
                .is_some_and(|result| result["workflow_skipped"] == true)
        {
            parts.skipped += 1;
        } else if status == "success"
            || (status == "failure"
                && document.is_some()
                && flags.is_some_and(|result| result["stored"] == true))
        {
            // The part is in the archive even when its post-import script failed.
            parts.imported += 1;
        }
    }
    Ok(parts)
}

impl Imports {
    /// A picture normally has no PDF page count. Use a separate conversion
    /// without OCR and let the parts go through their own processing.
    pub(super) async fn scan_pdf(
        &self,
        file: &Arc<Opened>,
        name: &str,
        settings: Settings,
        stop: &Stop,
    ) -> Result<(ArchiveFile, u32), End> {
        let file = Arc::clone(file);
        let imports = self.clone();
        let stop = stop.clone();
        let converted = blocking(move || {
            let settings = Settings {
                mode: Mode::Off,
                archive_files: ArchiveFiles::Always,
                ..settings
            };
            let result =
                imports
                    .0
                    .processing
                    .process(&file.path, Source::Picture, &settings, &stop)?;
            let Some(pdf) = result.archive else {
                return Ok(None);
            };
            let pages = imports.0.processing.facts(&pdf, &stop)?.pages.len();
            Ok(u32::try_from(pages).ok().map(|n| (pdf, n)))
        })
        .await
        .map_err(|error| end_of(name, &error))?;
        converted.ok_or_else(|| {
            failed(
                name,
                ImportStep::Failed,
                "Could not read the pages of the scan.",
            )
        })
    }

    pub(super) async fn save_scan(
        &self,
        task: &Running,
        file: &Arc<Opened>,
        name: &str,
        stop: &Stop,
    ) -> Result<(), End> {
        let lock = self.lock_media(name, stop).await?;
        let key = task.task_id.clone();
        let original = Arc::clone(file);
        let prepared = blocking(move || {
            let mut input =
                File::open(&original.path).map_err(depaper_storage::Error::ReadSource)?;
            let prepared = lock.prepare(
                Folder::ScanSources,
                &key,
                &mut input,
                Some(original.modified),
            )?;
            if prepared.stored().sha256 != original.checksum {
                return Err(depaper_storage::Error::ReadSource(io::Error::other(
                    "the scan changed during import",
                )));
            }
            let own = OwnFile {
                folder: Folder::ScanSources,
                name: key,
                identity: Identity::of(&prepared.metadata()?),
            };
            Ok((lock, prepared, own))
        })
        .await
        .map_err(|error| self.cannot_store(name, &error))?;
        let (lock, prepared, own) = prepared;
        let mut note = Note::new(file.place.clone(), file.identity.clone());
        note.files.push(own);
        self.persist(task, name, || async {
            let mut transaction = self.0.archive.database().begin().await?;
            if !task.hold_for_step(&mut transaction).await? {
                return Err(depaper_database::Error::AttemptLost.into());
            }
            note.write(&mut transaction, task.id).await?;
            Ok(transaction.commit().await?)
        })
        .await?;
        blocking(move || prepared.keep(&lock))
            .await
            .map_err(|error| self.cannot_store(name, &error))?;
        Ok(())
    }

    async fn extract(
        &self,
        stack: &Stack<'_>,
        name: &str,
        stop: &Stop,
    ) -> Result<Vec<MadeFile>, End> {
        let mut parts = Vec::new();
        for &(first, last) in &stack.ranges {
            let pdf: PathBuf = stack
                .converted
                .as_deref()
                .unwrap_or(&stack.file.path)
                .to_owned();
            let imports = self.clone();
            let until = stop.clone();
            let part = blocking(move || imports.0.processing.scan_range(&pdf, first, last, &until))
                .await
                .map_err(|error| end_of(name, &error))?;
            let file = self
                .take_in(part)
                .await
                .map_err(|error| super::not_stored(name, &error))?;
            let modified = stack.file.modified;
            let file = blocking(move || {
                File::open(file.path())?.set_modified(modified)?;
                file.finish()?;
                Ok::<_, io::Error>(file)
            })
            .await
            .map_err(|error| super::not_stored(name, &self.0.area.failure(error)))?;
            parts.push(MadeFile::New(file));
        }
        Ok(parts)
    }
    /// Register the verified source before extracting the first range.
    /// If this worker dies after the commit, the same parent checks the
    /// number of children and reports an incomplete import.
    pub(super) async fn register_scan(
        &self,
        task: &Running,
        name: &str,
        file: &Opened,
        expected: i32,
        pair: Option<&super::collate::Pair>,
    ) -> Result<Option<i64>, End> {
        let note = Note::new(file.place.clone(), file.identity.clone());
        let sender = self
            .persist(task, name, || async {
                let mut transaction = self.0.archive.database().begin().await?;
                if !task.hold_for_step(&mut transaction).await? {
                    return Ok(None);
                }
                if let Some((_, _, _, sender)) = source(&mut transaction, task.id).await? {
                    return Ok(Some(sender));
                }
                let sender =
                    record_source(&mut transaction, task, &file.checksum, expected).await?;
                if let Some(pair) = pair {
                    pair.commit(&mut transaction, task.id).await?;
                }
                note.write(&mut transaction, task.id).await?;
                transaction.commit().await?;
                Ok(Some(sender))
            })
            .await?;
        sender.ok_or(End::Stopped)
    }

    pub(super) async fn split(
        &self,
        task: &Running,
        name: &str,
        stack: Stack<'_>,
        stop: &Stop,
    ) -> Result<Outcome, End> {
        let input = stack
            .file
            .unedited
            .as_ref()
            .map_or(stack.file, |copy| &copy.file);
        self.save_scan(task, input, name, stop).await?;
        let expected =
            i32::try_from(stack.ranges.len()).expect("the page count fits in a database integer");
        let sender = self
            .register_scan(task, name, input, expected, None)
            .await?;
        if stack.incomplete {
            let reason = "The tag rules did not finish. The scan could not be split safely.";
            let problem = failure("ScanIncomplete", name, reason)
                .with("reason", reason)
                .with("scan_original", true);
            return Err(End::Failed(problem, Fate::Stays, ImportStep::Failed));
        }
        if stack.ranges.is_empty() {
            return Err(End::Waits);
        }
        let files = match self.extract(&stack, name, stop).await {
            Ok(files) => files,
            Err(End::Stopped) => return Err(End::Stopped),
            Err(_) => {
                tracing::warn!(task = task.task_id, "could not prepare all parts of a scan");
                return Err(End::Waits);
            }
        };
        let children: Vec<_> = files
            .iter()
            .enumerate()
            .map(|(index, file)| {
                let mut child = stack.task(task, index, file);
                child.owner = sender;
                child
            })
            .collect();
        self.enqueue_parts(task, name, files, children, sender)
            .await
    }

    pub(super) async fn enqueue_parts(
        &self,
        task: &Running,
        name: &str,
        mut files: Vec<MadeFile>,
        children: Vec<NewTask>,
        sender: Option<i64>,
    ) -> Result<Outcome, End> {
        // Keep the staging files on an unknown commit outcome. The next
        // start removes unused files when there is no corresponding task.
        let uncertain = std::sync::atomic::AtomicBool::new(false);
        for file in &mut files {
            file.leave()
        }
        let written = self
            .persist(task, name, || async {
                let mut transaction = self.0.archive.database().begin().await?;
                if !task.hold_for_step(&mut transaction).await? {
                    return Ok(false);
                }
                let existing = Query::select()
                    .column(Alias::new("task_id"))
                    .from(Alias::new(PARTS))
                    .and_where(Expr::col(Alias::new("source_id")).eq(task.id))
                    .limit(1)
                    .take();
                if transaction
                    .fetch_optional::<(i64,)>(&existing)
                    .await?
                    .is_some()
                {
                    return Ok(true);
                }
                uncertain.store(false, std::sync::atomic::Ordering::Relaxed);
                crate::import::check_waiting(&mut transaction, sender, children.len()).await?;
                for child in &children {
                    let added = depaper_tasks::add(&mut transaction, child).await?;
                    let row = Query::insert()
                        .into_table(Alias::new(PARTS))
                        .columns(["source_id", "task_id"].map(Alias::new))
                        .values_panic([task.id.into(), added.id.into()])
                        .take();
                    transaction.execute(&row).await?;
                }
                uncertain.store(true, std::sync::atomic::Ordering::Relaxed);
                transaction.commit().await?;
                Ok(true)
            })
            .await;
        match written {
            Ok(true) => {
                for file in files {
                    self.keep(file).await;
                }
                self.0.archive.ring();
            }
            Ok(false) | Err(End::Stopped) => return Err(End::Stopped),
            Err(_) => {
                if !uncertain.into_inner() {
                    for file in files {
                        file.take_back();
                    }
                }
                tracing::warn!(
                    task = task.task_id,
                    "could not hand over the parts of a scan"
                );
            }
        }
        Err(End::Waits)
    }

    /// The queue returns a source only after all of its children have
    /// ended. A restart can also bring us here after the handoff.
    pub(super) async fn finish_scan(
        &self,
        task: &Running,
        name: &str,
    ) -> Result<Option<Outcome>, End> {
        let record = self
            .persist(task, name, || async {
                let mut connection = self.0.archive.database().connection().await?;
                Ok(source(&mut connection, task.id).await?)
            })
            .await?;
        let Some((key, checksum, expected, _)) = record else {
            return Ok(None);
        };
        let media = self.0.media.clone();
        let check = checksum.clone();
        let valid = blocking(move || {
            media
                .open_verified(Folder::ScanSources, &key, &check)
                .is_ok()
        })
        .await;
        let (done, waiting) = self
            .persist(task, name, || async {
                let mut connection = self.0.archive.database().connection().await?;
                let done = completed(&mut connection, task.id).await?;
                let waiting = expected == 1
                    && done.imported + done.skipped == 0
                    && super::collate::is_waiting(&mut connection, task.id).await?;
                Ok((done, waiting))
            })
            .await?;
        let message = if !valid {
            Some("The original scan could not be verified. The input file stays in place.")
        } else if expected == 0 {
            Some("No pages remained after removing separator sheets.")
        } else if !waiting && usize::try_from(expected).ok() != Some(done.imported + done.skipped) {
            Some("Some parts of the scan could not be imported.")
        } else {
            None
        };
        if let Some(message) = message {
            let problem = failure("ScanIncomplete", name, message)
                .with("reason", message)
                .with("scan_original", valid)
                .with("parts", expected)
                .with("imported", done.imported)
                .with("skipped", done.skipped);
            return Err(End::Failed(problem, Fate::Stays, ImportStep::Failed));
        }
        let outcome = Outcome::default().with("scan_original", true);
        let outcome = if waiting {
            outcome.with(
                "reason",
                "Front pages saved. Scan the backs in reverse order within 30 minutes.",
            )
        } else {
            let imported = done.imported;
            let outcome = outcome.with("parts", expected).with("imported", imported);
            if done.skipped == 0 {
                outcome.with("reason", format!("Imported {imported} parts of the scan."))
            } else {
                let skipped = done.skipped;
                outcome.with("skipped", skipped).with(
                    "reason",
                    format!(
                        "Imported {imported} parts of the scan. Skipped {skipped} by workflow. \
                         The originals are saved with the tasks."
                    ),
                )
            }
        };
        let kind = if waiting { Saved::Fronts } else { Saved::Pages };
        self.finish_source(task, name, checksum, outcome, kind)
            .await
            .map(Some)
    }

    /// Keep a workflow's skipped input as a single private file. There are no
    /// child imports. The source record and successful task commit together.
    pub(super) async fn keep_skipped(
        &self,
        task: &Running,
        name: &str,
        file: &Arc<Opened>,
        stop: &Stop,
    ) -> Result<Outcome, End> {
        self.save_scan(task, file, name, stop).await?;
        let media = self.0.media.clone();
        let key = task.task_id.clone();
        let check = file.checksum.clone();
        blocking(move || {
            media
                .open_verified(Folder::ScanSources, &key, &check)
                .map(drop)
        })
        .await
        .map_err(|error| self.cannot_store(name, &error))?;
        let outcome = Outcome::default()
            .with("scan_original", true)
            .with("workflow_skipped", true)
            .with(
                "reason",
                "A workflow skipped the import. The original is saved with the task.",
            );
        self.finish_source(task, name, file.checksum.clone(), outcome, Saved::Skipped)
            .await
    }

    async fn finish_source(
        &self,
        task: &Running,
        name: &str,
        checksum: String,
        outcome: Outcome,
        kind: Saved,
    ) -> Result<Outcome, End> {
        let saved = self
            .persist(task, name, || async {
                let mut transaction = self.0.archive.database().begin().await?;
                if !task.hold_for_step(&mut transaction).await? {
                    return Ok(task.has_succeeded(&mut transaction).await?);
                }
                let mut note = notes::of_task(&mut transaction, task.id).await?;
                if matches!(kind, Saved::Skipped) {
                    let Some(note) = note.as_mut() else {
                        return Ok(false);
                    };
                    // The archive takes responsibility for the copy that save_scan
                    // put in the recovery note. Keep the note for the input only.
                    if !matches!(&note.files[..], [copy] if copy.folder == Folder::ScanSources && copy.name == task.task_id) {
                        return Ok(false);
                    }
                    record_source(&mut transaction, task, &checksum, 1).await?;
                    note.files.pop();
                    if let Some(part) = crate::pages::part_of(task) {
                        // A skipped output cannot replace the original pages.
                        crate::pages::forget(&mut transaction, part).await?;
                    }
                }
                if let Some(mut note) = note {
                    match &note.source {
                        Place::Area(_) => {
                            note.delete_source = true;
                            note.write(&mut transaction, task.id).await?;
                        }
                        Place::Folder(_) => {
                            folder::note_import(&mut transaction, &note.source).await?;
                            notes::delete(&mut transaction, task.id).await?;
                        }
                    }
                }
                if let Some(part) = mails::part_of(task) {
                    let stored = StoredFile::Scan {
                        scan: task.id,
                        checksum: checksum.clone(),
                    };
                    mails::settle(&mut transaction, part, FileEnd::Stored(&stored)).await?;
                }
                let people = progress::people(&mut transaction, task).await?;
                match task.succeed(&mut transaction, &outcome).await {
                    Ok(()) => {}
                    Err(depaper_tasks::Error::Lost) => return Ok(false),
                    Err(depaper_tasks::Error::Database(error)) => return Err(Error::from(error)),
                }
                let step = if matches!(kind, Saved::Fronts) {
                    ImportStep::FrontPagesSaved
                } else {
                    ImportStep::Finished
                };
                progress::end(&mut transaction, task, people, step, None).await?;
                transaction.commit().await?;
                Ok(true)
            })
            .await?;
        if !saved {
            return Err(End::Stopped);
        }
        self.0.archive.ring();
        if let Some(place) = task.private_input.as_deref().and_then(Place::read) {
            self.0.hand_over(&place, &checksum);
        }
        Ok(outcome)
    }
}
