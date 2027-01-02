//! The work of one import, from the file to the document.

mod barcodes;
mod collate;
mod forms;
mod scripts;
mod stack;

pub(super) use collate::{check_fronts, hold_scanner};

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, Meaning, escaped};
use depaper_file_names::Runner;
use depaper_matching::Limit;
use depaper_processing::{
    Error as ProcessingError, FileError, Identified, MailLayout, MailPages, Missing, Processed,
    Processor, RemoteScan, Settings, Source, Stop, neutral_thumbnail,
};
use depaper_storage::{
    Apart, Folder, Identity, MediaLock, MediaStore, NotApart, PreparedFile, SourceFolder,
    default_name, extension, forget_pages, thumbnail_name,
};
use depaper_tasks::{
    ATTEMPTS, Cause, Failure, Kind, Outcome, Running, Task, Unfinished, Waiting, Work,
};
use depaper_texts::Text;
use serde_json::json;
use tokio::time::{sleep, timeout};

use super::area::{Area, FOLDER, Incoming, checksum};
use super::copies::Copies;
use super::dates;
use super::duplicate::{self, Match};
use super::folder::{self, Known};
use super::made::{self, VERSION_BEFORE_EDIT};
use super::missing::workflows as missing_workflows;
use super::notes::{self, Left, Note, OwnFile, StoredFiles};
use super::place::{FolderFile, Place, in_folder};
use super::shares::{At, NoAnswer, Visit};
use super::target::{ImportTarget, sender};
use super::values::title;
use super::workflows::Started;
use super::{Imports, Inner, blocking, progress};
use crate::automatic::{AutomaticLabels, Reader};
use crate::configuration::{Effect, OcrService, Saved};
use crate::document::creation::{
    ArchiveCopy, FileNotes, NewDocument, NewFile, NewOwner, create_document, viewer_of_new,
};
use crate::document::holders::{Asker, OldNames, Question};
use crate::document::naming::{Names, Naming, NoName};
use crate::document::version::{self, NewVersion, add_version};
use crate::document::{NumberProblem, problem_of_number};
use crate::mails::{self, FileEnd, StoredFile};
use crate::matching::LabelRules;
use crate::pages::{self, Part, Settled};
use crate::persistence::{GaveUp, Tries, concerns_all, persist};
use crate::sharing::is_user;
use crate::{Access, Actor, Date, Error, FilePlace, ImportStep, reasons};

/// After how many seconds the log says that an import waits for the lock of the
/// media folder.
const LONG_WAIT: u32 = 60;

/// An import has a finished document in its hands, so it is patient.
const TRIES: Tries = Tries {
    refusals: 5,
    conflicts: 200,
};

/// How long a stopped import tries to delete its files.
const LONGEST_DISCARD: Duration = Duration::from_secs(2);

/// How long an import that has to stop waits for the folder of a user.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// How many numbers an import skips because the media folder has files with
/// them. The database can be older than the media folder.
const MOST_SKIPPED: usize = 100_000;

/// Why an import ended without a document.
pub(super) enum End {
    /// The step is the last message for the browsers.
    Failed(Failure, Fate, ImportStep),
    /// Something that the import has relied on is not true any more, so it begins
    /// again. The words are for the log.
    Again(&'static str),
    /// The server stops, the time is over, or another server has the work now.
    /// The queue finds the words for the record.
    Stopped,
    /// Waiting for an unresponsive folder or the children of a scan.
    Waits,
}

/// What happens to the file after a failure. The sender has perhaps deleted
/// their copy after the answer to the upload. So the file goes only when the
/// archive has it. No error of an engine is a reason: another version or
/// another setting can perhaps read a file that looks damaged today.
pub(super) enum Fate {
    /// It stays, and the record says where.
    Stays,
    /// The archive has a file with the same content, which has this checksum. The
    /// transaction with the failure looks whether this is still true.
    Goes(Identity, String, Box<Match>),
    /// It is not there.
    IsMissing,
    /// A file in the folder of a user is another one now. The watcher takes that
    /// one when nobody writes to it.
    HasChanged,
}

/// The file of an import, in a form that nobody else changes.
struct Opened {
    place: Place,
    identity: Identity,
    path: PathBuf,
    /// The private copy of a file that belongs to a user. It disappears with
    /// this value.
    _copy: Option<Incoming>,
    /// Keep a separate source when the administrator's working copy changed.
    unedited: Option<scripts::Unedited>,
    checksum: String,
    modified: SystemTime,
}

/// What an attempt has done to the media folder and to the database.
#[derive(Default)]
struct Traces {
    files: StoredFiles,
    /// Once the files belong to a document, an error in the remaining
    /// script must not trigger ordinary import cleanup or another import.
    committed: Option<i64>,
    attachments: usize,
    /// The answer to a commit was lost, so perhaps there is a document.
    is_commit_unclear: bool,
}

tokio::task_local! {
    /// A template, an engine report or a storage error can repeat a private name.
    static DECRYPTED_MAIL: bool;
}

pub(super) fn for_log(value: impl std::fmt::Display) -> String {
    if DECRYPTED_MAIL.try_with(|private| *private).unwrap_or(false) {
        "[encrypted mail]".into()
    } else {
        escaped(value)
    }
}

impl Work for Imports {
    fn kinds(&self) -> &[Kind] {
        &[Kind::ConsumeFile]
    }

    async fn run(&self, task: Running) -> Result<Outcome, Unfinished> {
        let stop = Stop::new();
        let attempt = DECRYPTED_MAIL.scope(task.hides_details(), self.attempt(&task, &stop));
        let mut attempt = pin!(attempt);
        tokio::select! {
            end = &mut attempt => return end,
            () = task.stopped() => stop.stop(),
        }
        attempt.await
    }

    fn waiting(&self) -> Waiting {
        let (folders, last) = self.0.shares.waiting();
        let inputs = folders.iter().map(|folder| in_folder(folder)).collect();
        Waiting { inputs, last }
    }

    fn explain(&self, task: &Task, cause: Cause) -> Failure {
        let name = file_name(task);
        if let Some(id) = task.committed_document() {
            return failure(cause.error_type(), &name, format!(
                "{} The document was saved. Check the post-import script before taking further action.",
                cause.message(task)
            )).with("document_id", id).with("stored", true);
        }
        if cause.is_interruption() && task.starts_again() {
            return failure(cause.error_type(), &name, cause.message(task));
        }
        let message = match cause {
            Cause::ServerEnded | Cause::DatabaseLost => format!(
                "The server ended {ATTEMPTS} times during this import, so it does not start \
                 again. Perhaps the file is the reason."
            ),
            Cause::TimeLimit(_) => format!(
                "{} A file with very many pages can need more time.",
                cause.message(task)
            ),
            Cause::Defect => cause.message(task),
        };
        self.with_place(task, failure(cause.error_type(), &name, message))
    }

    async fn failed(
        &self,
        connection: &mut Connection,
        task: &Task,
        words: &str,
        was_interrupted: bool,
    ) -> Result<(), depaper_database::Error> {
        if let Some(id) = task.committed_document() {
            let people = progress::people(connection, task).await?;
            return progress::end(
                connection,
                task,
                people,
                ImportStep::PostConsumeScriptError,
                Some(id),
            )
            .await;
        }
        let place = task.private_input.as_deref().and_then(Place::read);
        let end = if matches!(place, Some(Place::Folder(_)))
            && collate::abandon(connection, task.id).await?
        {
            Known::Unpaired
        } else if was_interrupted {
            Known::Interrupted
        } else {
            Known::Failed
        };
        folder::end(connection, place.as_ref(), end).await?;
        if let Some(part) = pages::part_of(task) {
            pages::forget(connection, part).await?;
        }
        if let Some(part) = mails::part_of(task) {
            mails::settle(connection, part, FileEnd::Failed(words)).await?;
        }
        let people = progress::people(connection, task).await?;
        progress::end(connection, task, people, ImportStep::Failed, None).await
    }

    async fn counts(
        &self,
        connection: &mut Connection,
        task: &Task,
    ) -> Result<bool, depaper_database::Error> {
        if task.committed_document().is_some() {
            return Ok(true);
        }
        // A task that handed over its parts must keep its ID on a restart.
        if stack::source(connection, task.id).await?.is_some() {
            return Ok(false);
        }
        // To read a file cannot stop a server. People stop it when their share hangs.
        let place = task.private_input.as_deref().and_then(Place::read);
        Ok(!folder::is_unread(connection, place.as_ref()).await?)
    }

    fn clean_up(&self) {
        // The queue has perhaps written the end of a task.
        self.0.archive.ring();
        let imports = self.clone();
        tokio::spawn(async move { imports.tidy_up(&Stop::new()).await });
    }
}

impl Imports {
    /// Says where the file of a failed import is. The folders of the server are
    /// only for its log.
    fn with_place(&self, task: &Task, failure: Failure) -> Failure {
        let place = task.private_input.as_deref().and_then(Place::read);
        let Some(place) = place else {
            return failure;
        };
        tracing::warn!(
            task = task.task_id,
            "Depaper keeps the file of a failed import at {}",
            escaped(place.path(&self.0.area).display())
        );
        failure.with_place(&match place {
            Place::Area(name) => format!(
                "Depaper keeps the file as {FOLDER}/{name} in the data folder. An administrator \
                 can upload it again from there."
            ),
            Place::Folder(_) => "The file stays in its folder.".into(),
        })
    }

    async fn attempt(&self, task: &Running, stop: &Stop) -> Result<Outcome, Unfinished> {
        // An earlier attempt with the same file can have left something.
        self.tidy_up(stop).await;
        let mut traces = Traces::default();
        let end = loop {
            let end = match self.import(task, stop, &mut traces).await {
                Err(End::Failed(failure, fate, step)) => {
                    let failure = match fate {
                        Fate::Stays => self.with_place(task, failure),
                        Fate::Goes(..) | Fate::IsMissing | Fate::HasChanged => failure,
                    };
                    self.write_failure(task, failure, fate, step).await
                }
                end => end,
            };
            let Err(End::Again(reason)) = end else {
                break end;
            };
            tracing::info!(task = task.task_id, "{reason}, so the import begins again");
        };
        match end {
            Ok(outcome) => {
                if let Some(id) = traces.committed {
                    let result = self.after_script(task, id, stop).await;
                    self.tidy_up(stop).await;
                    return result.map_err(Into::into);
                }
                self.tidy_up(stop).await;
                Ok(outcome)
            }
            Err(End::Failed(failure, ..)) => {
                if traces.attachments > 0 {
                    tracing::error!(
                        task = task.task_id,
                        count = traces.attachments,
                        "workflow attachments were not sent because the import failed"
                    );
                }
                self.tidy_up(stop).await;
                Err(failure.into())
            }
            Err(End::Again(_)) => unreachable!("the import began again"),
            Err(end @ (End::Stopped | End::Waits)) => {
                // The note about the files can be gone already, when another
                // server took this one for dead.
                if !traces.is_commit_unclear {
                    self.discard(task, traces.files).await;
                }
                Err(match end {
                    End::Waits => Unfinished::Waits,
                    _ => Failure::new("Stopped", "The import was stopped.").into(),
                })
            }
        }
    }

    async fn import(
        &self,
        task: &Running,
        stop: &Stop,
        traces: &mut Traces,
    ) -> Result<Outcome, End> {
        let name = file_name(task);
        if let Some(done) = self.finish_scan(task, &name).await? {
            return Ok(done);
        }
        self.remove_traces(task, &name, stop, traces).await?;
        if matches!(task.trigger_source, depaper_tasks::Trigger::FolderConsume)
            && let Some(side) = self.scan_side(task, &name).await?
        {
            return self.collate(task, &name, side, stop).await;
        }
        let mut target = ImportTarget::of_task(task);
        // Before anybody hears of the file, also of one that the archive has already.
        let started = match &mut target {
            ImportTarget::Document(values) => self.start_workflows(task, &name, values).await?,
            // A new version starts none of these.
            ImportTarget::Version { .. } => Started::default(),
        };
        traces.attachments = started.deliveries.len();
        self.tell(task, ImportStep::NewFile).await;
        self.look_for_media(task, &name).await?;
        let file = Arc::new(self.open_source(task, &name, stop).await?);
        self.note_content(task, &name, &file).await?;
        if started.skip {
            return self.keep_skipped(task, &name, &file, stop).await;
        }
        let is_page_edit = version_before_edit(task).is_some();
        if is_page_edit {
            self.check_target(task, &name, &target).await?;
        }
        let lost = self.look_for_duplicates(task, &name, &file).await?;
        if !is_page_edit {
            self.check_target(task, &name, &target).await?;
        }
        let identified = match made::is_whole_mail(task) {
            true => Identified {
                media_type: made::MAIL.into(),
                processor: Processor::Mail,
            },
            false => self.identify(&name, &file, stop).await?,
        };
        let file = self
            .before_script(task, &name, file, &identified, stop)
            .await?;
        let lost = if file.unedited.is_some() {
            self.look_for_duplicates(task, &name, &file).await?
        } else {
            lost
        };
        self.tell(task, ImportStep::ParsingDocument).await;
        let (effect, saved) = self.effect(task, &name).await?;
        let service = self.remote_reading(&saved).for_document(started.remote_ocr);
        let rules = effect.settings.barcode_rules.clone();
        let mut store = effect.settings.barcodes.store_values;
        let mut reading = effect;
        let part = stack::Reading::of(task);
        let from_pages = made::from_pages(task);
        if part.is_some() {
            reading.settings.barcodes.store_values = false;
        } else if matches!(target, ImportTarget::Document(_)) {
            reading.settings.barcodes.store_values |= rules.split || rules.tags || rules.asn;
        }
        let picture_settings = (rules.split && identified.media_type == "image/tiff")
            .then(|| reading.before_options.clone());
        let (processed, mut barcodes) = self
            .read(task, &name, &file, &identified, (reading, service), stop)
            .await?;
        if let ImportTarget::Document(values) = &mut target {
            if let Some(part) = part {
                if let Some(prefix) = part.prefix {
                    self.assign_number(task, &name, &part.codes, &prefix, values)
                        .await?;
                }
                self.assign_tags(task, &name, part.tags, values).await?;
                store = part.store;
                barcodes = Some(part.codes);
            } else if let Some(labels) = barcodes.as_deref() {
                let mut pages = processed.page_count.and_then(|n| u32::try_from(n).ok());
                let mut converted = None;
                if !labels.is_empty()
                    && !from_pages
                    && let Some(settings) = picture_settings
                {
                    let (pdf, count) = self.scan_pdf(&file, &name, settings, stop).await?;
                    converted = Some(pdf);
                    pages = Some(count);
                }
                let plan = self.scan_labels(labels, &rules, pages, stop).await?;
                if !from_pages && let Some(ranges) = plan.ranges {
                    let stack = stack::Stack {
                        file: &file,
                        converted,
                        incomplete: plan.incomplete,
                        ranges,
                        rules: &rules,
                        codes: labels,
                        tags: plan.tags,
                        store,
                    };
                    return self.split(task, &name, stack, stop).await;
                }
                if rules.asn {
                    self.assign_number(task, &name, labels, &rules.prefix, values)
                        .await?;
                }
                self.assign_tags(task, &name, plan.tags, values).await?;
            }
        }
        self.tell(task, ImportStep::GeneratingThumbnail).await;
        let thumbnail = self
            .thumbnail(&name, &file, identified.processor, &processed, stop)
            .await?;

        tell_log(&name, &processed);
        let Processed {
            text,
            page_count,
            archive,
            missing,
            created,
            ..
        } = processed;
        // The file of a mail has the time of its copy.
        let file_time = match identified.processor {
            Processor::Mail => SystemTime::now(),
            _ => file.modified,
        };
        let media_type = identified.media_type;
        let contents = Arc::new(Contents {
            file: Arc::clone(&file),
            extension: extension(&media_type, false),
            archive,
            thumbnail,
        });
        // The date of a document stays when it gets a new version.
        let zone = &self.0.settings.time_zone;
        let own_date = created.and_then(|created| dates::day_of_text(&created, zone));
        let (text, date) = match &target {
            ImportTarget::Document(values) if values.created.or(own_date).is_none() => {
                self.tell(task, ImportStep::ParseDate).await;
                self.printed_date(&name, text, stop).await?
            }
            ImportTarget::Document(values) => (text, values.created.or(own_date)),
            ImportTarget::Version { .. } => (text, None),
        };
        self.tell(task, ImportStep::SaveDocument).await;
        // The number, the names and the notes come with the stored files.
        let new_file = NewFile {
            path: None,
            mime_type: media_type,
            checksum: file.checksum.clone(),
            original_name: name.clone(),
            page_count: page_count.and_then(|count| i32::try_from(count).ok()),
            mail_layout: made::layout_of(task),
            archive: self.archive_copy(&name, &contents).await?,
            notes: FileNotes::default(),
            barcodes: barcodes.filter(|_| store).unwrap_or_default(),
            text,
            saved_text: None,
        };
        let mut supplied = forms::Supplied::default();
        let mut new = match target {
            ImportTarget::Document(values) => New::Document(Box::new(NewDocument {
                id: 0,
                title: {
                    let given = self.first_title(task, &name, &started, &values).await?;
                    supplied.title = given.as_deref().is_some_and(|s| !s.is_empty());
                    supplied.date = values.created.is_some();
                    title(given.as_deref(), &name)
                },
                created: date.unwrap_or_else(|| dates::day_of(file_time, zone)),
                correspondent_id: values.correspondent_id,
                document_type_id: values.document_type_id,
                storage_path_id: values.storage_path_id,
                archive_serial_number: values.archive_serial_number,
                tags: values.tags,
                custom_fields: values.custom_fields,
                grants: values.grants,
                file: new_file,
                owner: started.owner,
                runs: started.runs,
                deliveries: started.deliveries,
                suggestions: Vec::new(),
                trash_after_suggestions: None,
                has_inbox_tags: false,
                goes_to_trash: false,
                unanswered: 0,
            })),
            ImportTarget::Version { document, label } => New::Version(Box::new(NewVersion {
                id: 0,
                document_id: document,
                label,
                number: 0,
                file: new_file,
            })),
        };
        if let New::Document(new) = &mut new {
            self.add_fitting(task, &name, new, stop).await?;
        }
        let mut forms = self.forms(task, &new, supplied, &contents, stop).await;
        if stop.is_stopped() {
            return Err(End::Stopped);
        }
        // Two versions at once would plan the same number. The second one would find
        // the name taken, and could still get the number: `Main_v5_01`.
        let turn = match &new {
            New::Version(new) => self.0.versions.enter(new.document_id).await,
            New::Document(_) => None,
        };
        if turn.is_some() && stop.is_stopped() {
            return Err(End::Stopped);
        }
        let before = match &mut new {
            New::Document(new) => Some(new.without_text()),
            New::Version(_) => None,
        };
        let outcome = loop {
            let id = self.free_number(task, &name, &contents).await?;
            let mut transferred = None;
            if let (Some(before), New::Document(new)) = (&before, &mut new) {
                new.go_back_to(before);
                if let Some(forms) = &forms {
                    forms.fill(new);
                }
                if let Some(part) = pages::part_of(task) {
                    transferred = self.number_for(task, &name, part).await?;
                    new.archive_serial_number = transferred.or(new.archive_serial_number);
                }
                // Each try has another number, which a title can have in it.
                self.run_workflows(task, &name, id, new, stop).await?;
            }
            self.store(task, &name, id, &contents, &mut new, stop, traces)
                .await?;
            let mut outcome = outcome(new.id(), &missing);
            if let New::Document(new) = &new
                && new.unanswered > 0
            {
                let list = serde_json::to_value(&missing).unwrap_or_default();
                let mut list = list.as_array().cloned().unwrap_or_default();
                list.push(missing_workflows(new.unanswered));
                outcome = outcome.with("missing", list);
            }
            // SQLite builds the complete row in this process. Release the
            // importer's copy while it does so, but keep the text for retries.
            if self.0.archive.database().system() == depaper_database::System::Sqlite
                && new.file_mut().text.len() > 1 << 20
            {
                let source = new.file_mut();
                let text = std::mem::take(&mut source.text);
                let imports = self.clone();
                let save = move || {
                    use std::io::Write as _;
                    let mut file = imports.0.processing.temporary_file()?;
                    file.write_all(text.as_bytes())?;
                    Ok::<_, ProcessingError>((Arc::new(file), text.len()))
                };
                source.saved_text = Some(blocking(save).await.map_err(|e| end_of(&name, &e))?);
            }
            let committed = self.commit(
                task,
                (&new, &mut forms, transferred),
                &outcome,
                &file,
                &lost,
                traces,
            );
            if committed.await? {
                break outcome;
            }
            let source = new.file_mut();
            if source.saved_text.is_some() {
                source.text = source
                    .content()
                    .await
                    .map_err(|e| end_of(&name, &e))?
                    .into_owned();
                source.saved_text = None;
            }
            // Another server was faster, and its version has the number. Or the
            // archive serial number of an older document is another one now.
            self.remove_traces(task, &name, stop, traces).await?;
        };
        drop(turn);
        let id = new.id();
        if self.has_after_script() {
            traces.committed = Some(id);
        }
        let file = for_log(&name);
        match new {
            New::Document(_) => tracing::info!(document = id, %file, "imported a document"),
            New::Version(new) => {
                tracing::info!(
                    document = new.document_id,
                    version = id,
                    %file,
                    "added a version to a document"
                );
            }
        }
        Ok(outcome)
    }

    /// Gives the document the labels whose rules fit its text, and those that similar
    /// documents have. What the sender has chosen stays. The files get their names after
    /// this, because these can have the labels in them. A label that somebody deletes before
    /// the document is there is left out with the same check as one that the sender has
    /// chosen.
    async fn add_fitting(
        &self,
        task: &Running,
        name: &str,
        new: &mut NewDocument,
        stop: &Stop,
    ) -> Result<(), End> {
        let database = self.0.archive.database();
        let rules = self.persist(task, name, || async {
            let mut connection = database.connection().await?;
            let owner = new.owner;
            let owner = owner.or(progress::owner(&mut connection, task).await?);
            let Some(viewer) = viewer_of_new(&mut connection, owner).await? else {
                return Ok(None);
            };
            let rules = LabelRules::read(&mut connection, &viewer).await?;
            let archive = &self.0.archive;
            let reader = owner.map_or(Reader::Everybody, |_| Reader::User(&viewer));
            let automatic = AutomaticLabels::read(archive, &mut connection, reader).await?;
            Ok(Some((rules, automatic)))
        });
        let Some((rules, automatic)) = rules.await? else {
            return Ok(());
        };
        if rules.is_empty() && automatic.is_none() {
            return Ok(());
        }
        let text = std::mem::take(&mut new.file.text);
        let own = self.0.processing.own_program().to_owned();
        let time = self.0.settings.expression_time;
        let of_search = stop.clone();
        let work = move || {
            let answers = rules.search(&text, &own, Limit::new(time), &of_search);
            let automatic = automatic.map(|automatic| (automatic.search(&text), automatic));
            (text, rules, answers, automatic)
        };
        let (text, rules, answers, automatic) = blocking(work).await;
        new.file.text = text;
        if stop.is_stopped() {
            return Err(End::Stopped);
        }
        let mut fitting = rules.fitting(answers);
        if let Some((findings, automatic)) = automatic {
            automatic.add_to(&mut fitting, findings);
        }
        let first = |ids: &[i64]| ids.first().copied();
        new.correspondent_id = new.correspondent_id.or(first(&fitting.correspondents));
        new.document_type_id = new.document_type_id.or(first(&fitting.document_types));
        new.storage_path_id = new.storage_path_id.or(first(&fitting.storage_paths));
        let more = fitting.tags.into_iter();
        let more: Vec<_> = more.filter(|tag| !new.tags.contains(tag)).collect();
        new.tags.extend(more);
        Ok(())
    }

    /// The archive serial number that the new document takes over from an old
    /// one.
    async fn number_for(&self, task: &Running, name: &str, part: Part) -> Result<Option<i64>, End> {
        let database = self.0.archive.database();
        let number = self.persist(task, name, || async {
            let mut connection = database.connection().await?;
            pages::expected_number(&mut connection, part).await
        });
        number.await
    }

    /// Deletes the files that the import has stored before it began again. The
    /// next note does not name them.
    async fn remove_traces(
        &self,
        task: &Running,
        name: &str,
        stop: &Stop,
        traces: &mut Traces,
    ) -> Result<(), End> {
        if traces.files.is_empty() {
            return Ok(());
        }
        let lock = Arc::new(self.lock_media(name, stop).await?);
        self.delete_traces(task, name, &lock, traces).await
    }

    async fn delete_traces(
        &self,
        task: &Running,
        name: &str,
        lock: &Arc<MediaLock>,
        traces: &mut Traces,
    ) -> Result<(), End> {
        let known = self.persist(task, name, || self.known(task, lock, &traces.files));
        let known = known.await?;
        let (media, files) = (self.0.media.clone(), traces.files.clone());
        let lock = Arc::clone(lock);
        let removed = blocking(move || {
            let mut files = files.iter();
            files.try_for_each(|file| file.delete(&media, &lock, &known))
        });
        let removed = removed.await;
        removed.map_err(|error| self.cannot_store(name, &error))?;
        traces.files.clear();
        Ok(())
    }

    /// The names of these files that something else knows. If another server has
    /// the work now, the note belongs to that one. If nobody can ask the old
    /// database, all of them stay.
    async fn known(
        &self,
        task: &Running,
        lock: &Arc<MediaLock>,
        files: &[OwnFile],
    ) -> Result<HashSet<FilePlace>, Error> {
        let mut connection = self.0.archive.database().connection().await?;
        let asker = match task.is_ours(&mut connection).await? {
            true => Asker::Import(task.id),
            false => Asker::Nobody,
        };
        drop(connection);
        match self.known_beside(asker, lock, files).await {
            Err(Error::OldFilesUnknown(_)) => Ok(files.iter().map(OwnFile::place).collect()),
            known => known,
        }
    }

    async fn known_beside(
        &self,
        asker: Asker,
        lock: &Arc<MediaLock>,
        files: &[OwnFile],
    ) -> Result<HashSet<FilePlace>, Error> {
        let question = Question {
            lock,
            asker,
            old: OldNames::Ask(self.0.settings.old_files.as_ref()),
        };
        let places: Vec<_> = files.iter().map(OwnFile::place).collect();
        let database = self.0.archive.database();
        let holders = question.holders(database, &places).await?;
        Ok(holders.into_iter().map(|(_, place)| place).collect())
    }

    /// The first date in the name of the file or in the text, which comes back with it.
    async fn printed_date(
        &self,
        name: &str,
        text: String,
        stop: &Stop,
    ) -> Result<(String, Option<Date>), End> {
        // The blocking thread does not inherit the task's logging scope.
        let log_name = for_log(name);
        let (imports, name, own_stop) = (self.clone(), name.to_owned(), stop.clone());
        let found = blocking(move || {
            let settings = &imports.0.settings;
            let today = dates::day_of(SystemTime::now(), &settings.time_zone);
            let dates = &settings.printed_dates;
            let date = dates.first(&name, &log_name, &text, today, &own_stop);
            (text, date)
        });
        let found = found.await;
        match stop.is_stopped() {
            true => Err(End::Stopped),
            false => Ok(found),
        }
    }

    /// Tells the browsers which step begins. The import goes on without the
    /// message when the database does not take it now.
    async fn tell(&self, task: &Running, step: ImportStep) {
        let archive = &self.0.archive;
        let told = async {
            let mut transaction = archive.database().begin().await?;
            progress::begin(&mut transaction, task, step).await?;
            transaction.commit().await
        };
        match told.await {
            Ok(()) => archive.ring(),
            Err(error) => tracing::warn!(
                task = task.task_id,
                "the browsers do not hear about a step of an import: {}",
                escaped(error)
            ),
        }
    }

    /// A volume can disappear while the server runs.
    async fn look_for_media(&self, task: &Running, name: &str) -> Result<(), End> {
        let Inner { archive, media, .. } = &*self.0;
        let missing = self.persist(task, name, || archive.missing_media(media));
        match missing.await? {
            Some(path) => {
                let error = Error::MediaMissing { path };
                tracing::error!("{error}");
                Err(broken(name, &format!("{error}.")))
            }
            None => Ok(()),
        }
    }

    /// Notes the content of a file in the folder of a user, so that nobody tries
    /// it again and again.
    async fn note_content(&self, task: &Running, name: &str, file: &Opened) -> Result<(), End> {
        if let Place::Area(_) = &file.place {
            return Ok(());
        }
        let database = self.0.archive.database();
        self.persist(task, name, || async {
            let mut connection = database.writer().await?;
            folder::note_content(&mut connection, &file.place, &file.checksum).await?;
            Ok(())
        })
        .await
    }

    /// Reads the file once, and makes a private copy of one that belongs to a
    /// user. A file that changes at this moment is not ready.
    async fn open_source(&self, task: &Running, name: &str, stop: &Stop) -> Result<Opened, End> {
        let place = task.private_input.as_deref().and_then(Place::read);
        let Some(place) = place else {
            let message = "The record of this import does not say where the file is.";
            return Err(failed(name, ImportStep::FileNotFound, message));
        };
        let path = place.path(&self.0.area);
        let (area, stop) = (self.0.area.clone(), stop.clone());
        if task.attempt > 1 {
            self.persist(task, name, || async {
                let mut connection = self.0.archive.database().writer().await?;
                folder::forget_content(&mut connection, &place).await?;
                Ok(())
            })
            .await?;
        }
        let opened = match place {
            Place::Folder(file) => {
                let source = file.clone();
                let apart = Arc::clone(&self.0.settings.apart);
                let copy = move |visit: &Visit| {
                    let stop = || stop.is_stopped() || visit.is_left();
                    open_copy(source, &area, &apart, visit, stop)
                };
                self.in_folder(task, &file, copy).await?
            }
            Place::Area(name) => tokio::select! {
                opened = blocking(move || open_own(name, &area, || stop.is_stopped())) => opened,
                () = too_late(task) => return Err(End::Stopped),
            },
        };
        match opened {
            Ok(opened) => Ok(opened),
            Err(error) if error.kind() == ErrorKind::Interrupted => Err(End::Stopped),
            Err(error) => {
                let (reason, fate, step) = match error.kind() {
                    ErrorKind::NotFound => {
                        tracing::error!(
                            task = task.task_id,
                            "the file of an import is not at {}",
                            escaped(path.display())
                        );
                        let reason = "it is not there anymore. If several servers use this \
                                      database, they need the same data folder";
                        (reason.into(), Fate::IsMissing, ImportStep::FileNotFound)
                    }
                    // The system gives the same error for a file that somebody has
                    // replaced on a network share.
                    ErrorKind::StaleNetworkFileHandle => {
                        let reason = "it has changed since Depaper found it. Depaper takes it \
                                      again when nobody writes to it";
                        (reason.into(), Fate::HasChanged, ImportStep::Failed)
                    }
                    ErrorKind::StorageFull => {
                        let reason = "there is no space left for a copy of it";
                        (reason.into(), Fate::Stays, ImportStep::Failed)
                    }
                    _ => match error.downcast::<NotApart>() {
                        Ok(reason) => return Err(not_apart(name, &path, &reason)),
                        Err(error) => (error.to_string(), Fate::Stays, ImportStep::Failed),
                    },
                };
                let message = format!("Depaper cannot read the file: {reason}.");
                let failure = failure("ConsumerError", name, message);
                Err(End::Failed(failure, fate, step))
            }
        }
    }

    /// The result are the versions that should have this file and do not. A
    /// document without its file is no reason to delete the copy of a user.
    async fn look_for_duplicates(
        &self,
        task: &Running,
        name: &str,
        file: &Opened,
    ) -> Result<Vec<i64>, End> {
        let mut matches = self.matches(task, name, file).await?;
        self.refuse_own_file(task, name, file, &matches).await?;
        let (found, lost) = loop {
            let checksum = file.checksum.clone();
            let has_content =
                move |found: &Match, media: &MediaStore| found.has_content(media, &checksum);
            let (found, lost) = self.first_with(matches.clone(), has_content).await;
            if found.is_some() || lost.is_empty() {
                break (found, lost);
            }
            // The files can have got new names since the question.
            let now = self.matches(task, name, file).await?;
            if now == matches {
                break (None, lost);
            }
            matches = now;
        };
        let Some(found) = found else {
            return Ok(lost);
        };
        if self.0.settings.deletes_duplicates {
            return Err(self.refuse_duplicate(task, name, file, &found).await);
        }
        tracing::warn!(
            file = %for_log(name),
            document = found.id,
            "the archive has this file already, and gets it once more"
        );
        Ok(lost)
    }

    async fn matches(&self, task: &Running, name: &str, file: &Opened) -> Result<Vec<Match>, End> {
        let database = self.0.archive.database();
        self.persist(task, name, || async {
            let mut connection = database.connection().await?;
            duplicate::find(&mut connection, &file.checksum).await
        })
        .await
    }

    /// The settings can lead the consumption folder to the files of the archive. Then
    /// this file is the one that a document has, and no copy of it.
    ///
    /// [`Apart`] finds almost all of this before. It cannot see a mount that joins both
    /// folders (mergerfs), and a folder that becomes a link on the other computer if the
    /// mount hides that (sshfs with `follow_symlinks`, SMB with `noserverino`). There, only
    /// this check and the same one before the deletion save the originals.
    async fn refuse_own_file(
        &self,
        task: &Running,
        name: &str,
        file: &Opened,
        found: &[Match],
    ) -> Result<(), End> {
        let Place::Folder(source) = &file.place else {
            return Ok(());
        };
        if found.is_empty() {
            return Ok(());
        }
        let path = source.path();
        let mut found = found.to_vec();
        let is_ours = loop {
            let (at, copies) = (source.clone(), Copies::new(&self.0.media, &found));
            let look = move |_: &Visit| {
                let (folder, _) = SourceFolder::of_file(&at.folder, &at.name)?;
                Ok(copies.only_present().are_in(&folder))
            };
            let is_ours = self.in_folder(task, source, look).await?;
            let is_ours = is_ours.and_then(|found| found.map_err(io::Error::other));
            if is_ours.is_err() {
                // Perhaps a stored file has got a new name, and its old folder is gone.
                let now = self.matches(task, name, file).await?;
                if now != found {
                    found = now;
                    continue;
                }
            }
            break is_ours;
        };
        match is_ours {
            Ok(false) => Ok(()),
            Ok(true) => Err(is_own_file(name, &path)),
            Err(error) => Err(is_perhaps_own_file(name, &path, &error)),
        }
    }

    /// Does something in the folder of a user. A share can hang for hours, and then the
    /// import ends without an answer.
    async fn in_folder<T: Send + 'static>(
        &self,
        task: &Running,
        file: &FolderFile,
        work: impl FnOnce(&Visit) -> io::Result<T> + Send + 'static,
    ) -> Result<io::Result<T>, End> {
        let at = At {
            folder: &file.folder,
            name: &file.name,
            task: task.id,
        };
        let visit = self.0.shares.visit(at, too_late(task), work);
        visit.await.map_err(|reason| match reason {
            NoAnswer::Silent => End::Waits,
            NoAnswer::Stopped => End::Stopped,
        })
    }

    /// The first match whose file is in order, and the versions before it.
    async fn first_with(
        &self,
        found: Vec<Match>,
        is_in_order: impl Fn(&Match, &MediaStore) -> bool + Send + 'static,
    ) -> (Option<Match>, Vec<i64>) {
        let media = self.0.media.clone();
        let look = move || {
            let mut lost = Vec::new();
            for found in found {
                if is_in_order(&found, &media) {
                    return (Some(found), lost);
                }
                lost.push(found.file_id);
            }
            (None, lost)
        };
        blocking(look).await
    }

    async fn refuse_duplicate(
        &self,
        task: &Running,
        name: &str,
        file: &Opened,
        found: &Match,
    ) -> End {
        let database = self.0.archive.database();
        let step = self.persist(task, name, || async {
            let mut connection = database.connection().await?;
            let owner = progress::owner(&mut connection, task).await?;
            let reader = Actor::for_messages(&mut connection, owner).await?;
            found.step(&mut connection, &reader).await
        });
        match step.await {
            Ok(step) => refused(name, file, found, step),
            Err(end) => end,
        }
    }

    /// The final transaction checks it again. This check saves the work.
    async fn check_target(
        &self,
        task: &Running,
        name: &str,
        target: &ImportTarget,
    ) -> Result<(), End> {
        let database = self.0.archive.database();
        let number = match target {
            ImportTarget::Document(values) => values.archive_serial_number,
            ImportTarget::Version { document, .. } => {
                let is_possible = self.persist(task, name, || async {
                    let mut connection = database.connection().await?;
                    let owner = progress::owner(&mut connection, task).await?;
                    let Some(actor) = sender_of(&mut connection, task, owner).await? else {
                        return Ok(Some(Refused::Version));
                    };
                    let allowed = version::check_target(&mut connection, &actor, *document).await;
                    if !is_possible(allowed)? {
                        return Ok(Some(Refused::Version));
                    }
                    if let Some(expected) = version_before_edit(task)
                        && !version::is_current(&mut connection, *document, expected).await?
                    {
                        return Ok(Some(Refused::EditedVersionChanged));
                    }
                    Ok(None)
                });
                return match is_possible.await? {
                    None => Ok(()),
                    Some(Refused::EditedVersionChanged) => Err(edited_version_changed(name)),
                    Some(_) => Err(no_version(name)),
                };
            }
        };
        let Some(number) = number else {
            return Ok(());
        };
        let problem = self.persist(task, name, || async {
            let mut connection = database.connection().await?;
            let reader = Actor::for_messages(&mut connection, task.owner_id).await?;
            problem_of_number(&mut connection, &reader, number).await
        });
        match problem.await? {
            Some(problem) => Err(number_refused(name, number, problem)),
            None => Ok(()),
        }
    }

    async fn identify(
        &self,
        name: &str,
        file: &Arc<Opened>,
        stop: &Stop,
    ) -> Result<Identified, End> {
        let (imports, opened) = (self.clone(), Arc::clone(file));
        let (name_of_file, stop) = (name.to_owned(), stop.clone());
        let found = blocking(move || {
            let Inner {
                processing,
                settings,
                ..
            } = &*imports.0;
            let office = settings.takes_office_files;
            processing.identify(&opened.path, &name_of_file, office, &stop)
        });
        found.await.map_err(|error| end_of(name, &error))
    }

    async fn read(
        &self,
        task: &Running,
        name: &str,
        file: &Arc<Opened>,
        identified: &Identified,
        (effect, service): (Effect, Option<OcrService>),
        stop: &Stop,
    ) -> Result<(Processed, Option<Vec<depaper_processing::PageCode>>), End> {
        let pixels_from = effect.pixels_from;
        let layout = made::layout_of(task);
        let kind = (identified.media_type.clone(), identified.processor, layout);
        let read = async {
            let scan = self
                .remote_scan(&file.path, identified.processor, &effect, service, stop)
                .await?;
            read_file(self, &file.path, kind, effect, scan, stop).await
        };
        read.await
            .map_err(|error| match about_pixels(&error, pixels_from) {
                Some(message) => failed(name, ImportStep::Failed, message),
                None => end_of(name, &error),
            })
    }

    /// Do expensive local checks before the final permission check for a
    /// queued reading. There is no request to the service at this stage.
    pub(crate) async fn remote_scan(
        &self,
        path: &Path,
        processor: Processor,
        effect: &Effect,
        service: Option<OcrService>,
        stop: &Stop,
    ) -> Result<Option<(OcrService, RemoteScan)>, ProcessingError> {
        let (Some(service), Processor::Depaper(Source::Pdf | Source::Picture)) =
            (service, processor)
        else {
            return Ok(None);
        };
        let (own, source) = (self.clone(), path.to_owned());
        let (options, cancel) = (effect.before_options.clone(), stop.clone());
        let scan =
            blocking(move || own.0.processing.remote_scan(&source, &options, &cancel)).await?;
        Ok(scan.map(|scan| (service, scan)))
    }

    /// An administrator can change the settings while the server runs, so each
    /// document looks at the saved ones.
    async fn effect(&self, task: &Running, name: &str) -> Result<(Effect, Saved), End> {
        let archive = &self.0.archive;
        let saved = self.persist(task, name, || archive.saved_configuration());
        let saved = saved.await?;
        let effect = self.effect_of(&saved);
        Ok((effect, saved))
    }

    /// The saved settings over the ones of the environment.
    pub(crate) fn effect_of(&self, saved: &Saved) -> Effect {
        let super::ImportSettings {
            processing,
            arguments,
            ..
        } = &self.0.settings;
        let effect = saved.for_reading(processing, arguments);
        for warning in &effect.warnings {
            tracing::warn!("{}", escaped(warning));
        }
        effect
    }

    /// A page that nobody can draw is no reason to refuse a document.
    async fn thumbnail(
        &self,
        name: &str,
        file: &Arc<Opened>,
        processor: Processor,
        processed: &Processed,
        stop: &Stop,
    ) -> Result<Vec<u8>, End> {
        let (source, path) = match (&processed.archive, processor) {
            (None, Processor::Depaper(source)) => (source, file.path.clone()),
            (Some(archive), _) => (Source::Pdf, archive.to_path_buf()),
            // An office file and a mail always have an archive file.
            (None, _) => return Ok(neutral_thumbnail().webp),
        };
        let (imports, file, stop) = (self.clone(), Arc::clone(file), stop.clone());
        let picture = blocking(move || {
            let _file = file;
            let Inner {
                processing,
                settings,
                ..
            } = &*imports.0;
            processing.thumbnail(&path, source, &settings.thumbnails, &stop)
        });
        match picture.await {
            Ok(picture) => Ok(picture.webp),
            Err(ProcessingError::Canceled) => Err(End::Stopped),
            Err(error) => {
                tracing::warn!(
                    file = %for_log(name),
                    "the document gets a neutral thumbnail, because its first page cannot be \
                     drawn: {}",
                    for_log(error)
                );
                Ok(neutral_thumbnail().webp)
            }
        }
    }

    /// What a template can know about the archive file, which has no name yet.
    async fn archive_copy(
        &self,
        name: &str,
        contents: &Arc<Contents>,
    ) -> Result<Option<ArchiveCopy>, End> {
        let contents = Arc::clone(contents);
        let read = blocking(move || {
            let Some(archive) = &contents.archive else {
                return Ok(None);
            };
            let checksum = checksum(&mut File::open(archive)?, || false)?;
            let path = String::new();
            Ok(Some(ArchiveCopy { path, checksum }))
        });
        let read: io::Result<_> = read.await;
        read.map_err(|error| self.cannot_store(name, &depaper_storage::Error::ReadSource(error)))
    }

    /// Stores the files under this new number, and writes the number and the names
    /// into the new document or version.
    #[expect(clippy::too_many_arguments, reason = "one step of a longer function")]
    async fn store(
        &self,
        task: &Running,
        name: &str,
        id: i64,
        contents: &Arc<Contents>,
        new: &mut New,
        stop: &Stop,
        traces: &mut Traces,
    ) -> Result<(), End> {
        let naming = self.naming(task, name, new, id).await?;
        let version = naming.version();
        let mut runner = Runner::new(self.0.processing.own_program().into());
        let bases = blocking(move || bases(&naming, id, &mut runner)).await;
        let (wanted, bases) = bases;
        if let Err(error) = wanted {
            tracing::warn!(
                file = %for_log(name),
                "the template gives no name for the files, so they get their default names: {}",
                for_log(crate::causes(&error))
            );
        }
        let lock = Arc::new(self.lock_media(name, stop).await?);
        let mut bases = bases.into_iter().peekable();
        let stored = loop {
            let Some(base) = bases.next() else {
                unreachable!("there is always a default name");
            };
            let is_last = bases.peek().is_none();
            let kept = self.try_to_keep(task, name, contents, &lock, id, &base, is_last, traces);
            let error = match kept.await? {
                Ok(stored) => break stored,
                Err(error) => error,
            };
            if is_last || !is_about_the_name(&error) {
                return Err(match error {
                    NoName::Storage(error) => self.cannot_store(name, &error),
                    error => broken(
                        name,
                        &format!("Depaper finds no name for the files: {error}."),
                    ),
                });
            }
            tracing::warn!(
                file = %for_log(name),
                "the files cannot have the name {}, so they get their default names: {}",
                for_log(&base),
                for_log(crate::causes(&error))
            );
        };
        new.take(id, version, stored);
        Ok(())
    }

    /// Stores the files under this name. Without a success, none of them is left:
    /// some file systems refuse a name only when a file gets it.
    #[expect(clippy::too_many_arguments, reason = "one step of a longer function")]
    async fn try_to_keep(
        &self,
        task: &Running,
        name: &str,
        contents: &Arc<Contents>,
        lock: &Arc<MediaLock>,
        id: i64,
        base: &str,
        is_last: bool,
        traces: &mut Traces,
    ) -> Result<Result<Stored, NoName>, End> {
        let prepared = self.prepare(task, name, contents, lock, id, base, is_last);
        let prepared = match prepared.await? {
            Ok(prepared) => prepared,
            Err(error) => return Ok(Err(error)),
        };
        // The note comes before the final names. Otherwise nobody could say
        // later whose file has such a name.
        let note = Note {
            files: prepared.own.clone(),
            ..Note::new(contents.file.place.clone(), contents.file.identity.clone())
        };
        self.write_note(task, name, &note).await?;
        traces.files = note.files;
        let kept = {
            let lock = Arc::clone(lock);
            blocking(move || prepared.keep(&lock)).await
        };
        if kept.is_err() {
            self.delete_traces(task, name, lock, traces).await?;
        }
        Ok(kept.map_err(Into::into))
    }

    /// A number that no file in the media folder has.
    async fn free_number(
        &self,
        task: &Running,
        name: &str,
        contents: &Arc<Contents>,
    ) -> Result<i64, End> {
        for skipped in 0..MOST_SKIPPED {
            let id = self.persist(task, name, || self.new_number()).await?;
            let names = contents.usual_names(id);
            let media = self.0.media.clone();
            let is_free = blocking(move || are_free(&media, &names)).await;
            if !is_free.map_err(|error| self.cannot_store(name, &error))? {
                continue;
            }
            if skipped > 0 {
                tracing::warn!(
                    skipped,
                    "the media folder has files with the next numbers but the database has no \
                     documents for them, so the import takes the number {id}"
                );
            }
            return Ok(id);
        }
        let message = "The media folder has too many files without a document. Compare it with \
                       the database.";
        Err(broken(name, message))
    }

    /// The template for the names of the files, and the data for it.
    async fn naming(&self, task: &Running, name: &str, new: &New, id: i64) -> Result<Naming, End> {
        let super::ImportSettings {
            names, time_zone, ..
        } = &self.0.settings;
        let database = self.0.archive.database();
        let naming = self.persist(task, name, || async {
            match new {
                New::Document(new) => {
                    let mut connection = database.connection().await?;
                    let owner = progress::owner(&mut connection, task).await?;
                    let owner = new.owner.or(owner);
                    let naming = Naming::of_new(&mut connection, names, time_zone, new, owner);
                    Ok(Some(naming.await?.with_id(id)))
                }
                New::Version(new) => {
                    let archive = &self.0.archive;
                    let naming = Naming::of_version(archive, names, time_zone, new.document_id);
                    match naming.await {
                        Ok(naming) => Ok(Some(naming)),
                        Err(Error::NotFound | Error::Forbidden(_)) => Ok(None),
                        Err(error) => Err(error),
                    }
                }
            }
        });
        naming.await?.ok_or_else(|| no_version(name))
    }

    /// Finds free names, and copies the files beside them. The last base is made
    /// of the new number, which the old database cannot have. So it also works
    /// if nobody can ask that database.
    #[expect(clippy::too_many_arguments, reason = "one step of a longer function")]
    async fn prepare(
        &self,
        task: &Running,
        name: &str,
        contents: &Arc<Contents>,
        lock: &Arc<MediaLock>,
        id: i64,
        base: &str,
        is_last: bool,
    ) -> Result<Result<Prepared, NoName>, End> {
        let database = self.0.archive.database();
        let names = self.persist(task, name, || async {
            let question = Question {
                lock,
                asker: Asker::Import(task.id),
                old: match is_last {
                    true => OldNames::Impossible,
                    false => OldNames::Ask(self.0.settings.old_files.as_ref()),
                },
            };
            let has_archive = contents.archive.is_some();
            question
                .free_names(database, base, &contents.extension, has_archive)
                .await
        });
        let names = match names.await? {
            Ok(names) => names,
            Err(error) => return Ok(Err(error)),
        };
        let (contents, lock) = (Arc::clone(contents), Arc::clone(lock));
        let prepared = blocking(move || contents.prepare(&lock, id, names)).await;
        Ok(prepared.map_err(Into::into))
    }

    /// The next number for a document or a version. Nobody gets it again.
    async fn new_number(&self) -> Result<i64, Error> {
        let table = || Alias::new("depaper_installation");
        let last = || Alias::new("last_document_id");
        let mut transaction = self.0.archive.database().begin().await?;
        let update = Query::update()
            .table(table())
            .value(last(), Expr::col(last()).add(1))
            .take();
        transaction.execute(&update).await?;
        let number = Query::select().column(last()).from(table()).take();
        let (number,): (i64,) = transaction.fetch_one(&number).await?;
        transaction.commit().await?;
        Ok(number)
    }

    async fn write_note(&self, task: &Running, name: &str, note: &Note) -> Result<(), End> {
        let database = self.0.archive.database();
        let written = self.persist(task, name, || async {
            let mut transaction = database.begin().await?;
            note.write(&mut transaction, task.id).await?;
            Ok(transaction.commit().await?)
        });
        written.await
    }

    async fn lock_media(&self, name: &str, stop: &Stop) -> Result<MediaLock, End> {
        let lock = self.wait_for_lock(stop).await;
        lock.map_err(|error| self.cannot_store(name, &error))
    }

    /// Waits for the lock until the task has to stop. Nobody may break the lock of
    /// another program, also when that program hangs.
    pub(crate) async fn wait_for_lock(
        &self,
        stop: &Stop,
    ) -> Result<MediaLock, depaper_storage::Error> {
        let (media, stop) = (self.0.media.clone(), stop.clone());
        let lock = blocking(move || {
            let mut seconds = 0;
            loop {
                match media.lock(Duration::from_secs(1)) {
                    Err(depaper_storage::Error::LockTimeout { path, .. }) if !stop.is_stopped() => {
                        seconds += 1;
                        if seconds == LONG_WAIT {
                            tracing::warn!(
                                "a task waits for {}; another program holds this lock, \
                                 perhaps a server that hangs or a paused container",
                                path.display()
                            );
                        }
                    }
                    lock => break lock,
                }
            }
        });
        lock.await
    }

    fn cannot_store(&self, name: &str, error: &depaper_storage::Error) -> End {
        if let depaper_storage::Error::LockTimeout { .. } = error {
            return End::Stopped;
        }
        tracing::error!(
            file = %for_log(name),
            "cannot store the files of a document: {}",
            for_log(error)
        );
        let reason = match error {
            depaper_storage::Error::DiskFull { .. } => "the disk of the media folder is full",
            depaper_storage::Error::ReadOnly { .. } => "the media folder is read-only",
            depaper_storage::Error::PermissionDenied { .. } => {
                "Depaper has no permission to write into the media folder"
            }
            _ => "the log of the server has the reason",
        };
        let message = format!("Depaper cannot store the files of the document: {reason}.");
        broken(name, &message)
    }

    /// Creates the document, writes the success of the task and lets the source
    /// go, all in one transaction. After it, the document is there for good.
    ///
    /// The result is `false` if the files need other names, because another
    /// version of the document came first.
    async fn commit(
        &self,
        task: &Running,
        (new, forms, transferred): (&New, &mut Option<forms::Forms>, Option<i64>),
        outcome: &Outcome,
        file: &Opened,
        lost: &[i64],
        traces: &mut Traces,
    ) -> Result<bool, End> {
        let name = file_name(task);
        let is_unclear = AtomicBool::new(false);
        let mut lost = lost.to_vec();
        let committed = loop {
            let committed = self.persist(task, &name, || async {
                let answer = self.try_to_commit(
                    task,
                    (new, forms.as_ref(), transferred),
                    outcome,
                    file,
                    &lost,
                    &is_unclear,
                );
                match answer.await {
                    // This is an end, and not a failure of the database.
                    Err(Refused::Database(error)) => Err(error),
                    other => Ok(other),
                }
            });
            let found = match committed.await {
                Ok(Err(Refused::Duplicate(found))) => found,
                other => break other,
            };
            // The transaction saw the record, so nothing is unclear now.
            traces.is_commit_unclear = false;
            // Another import has stored the file since the first look, and that
            // one has read the content.
            let has_file = |found: &Match, media: &MediaStore| found.has_file(media);
            let (found, others) = self.first_with(found, has_file).await;
            if let Some(found) = found {
                return Err(self.refuse_duplicate(task, &name, file, &found).await);
            }
            lost.extend(others);
        };
        traces.is_commit_unclear = is_unclear.into_inner();
        match committed? {
            Ok(()) => {
                traces.files.clear();
                let source = file.unedited.as_ref().map_or(file, |copy| &copy.file);
                self.0.hand_over(&file.place, &source.checksum);
                Ok(true)
            }
            Err(Refused::OtherNames) => Ok(false),
            Err(Refused::WithoutForms(error)) => {
                tracing::warn!(
                    task = task.id,
                    "retrying the import without form values: {}",
                    reasons(&error)
                );
                *forms = None;
                Ok(false)
            }
            Err(Refused::Lost) => Err(End::Stopped),
            Err(Refused::Number(number, problem)) => {
                if let Some(forms) = forms
                    && forms.skip_number(number)
                {
                    // The title, file names and workflow results can depend
                    // on the number, so compute them again without it.
                    return Ok(false);
                }
                Err(number_refused(&name, number, problem))
            }
            Err(Refused::Version) => Err(no_version(&name)),
            Err(Refused::Owner) => Err(End::Again(
                "the user who gets the new document from a workflow was just deleted",
            )),
            Err(Refused::EditedVersionChanged) => Err(edited_version_changed(&name)),
            Err(Refused::TemporaryText(error)) => Err(end_of(&name, &error)),
            Err(Refused::Database(_) | Refused::Duplicate(_)) => unreachable!("it was repeated"),
        }
    }

    async fn try_to_commit(
        &self,
        task: &Running,
        (new, forms, transferred): (&New, Option<&forms::Forms>, Option<i64>),
        outcome: &Outcome,
        file: &Opened,
        lost: &[i64],
        is_unclear: &AtomicBool,
    ) -> Result<(), Refused> {
        let archive = &self.0.archive;
        let mut transaction = archive.database().begin().await?;
        // Two imports of one file wait for each other here. If the answer to an
        // earlier commit was lost, it is decided when this lock is there.
        let line_up = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_installation"))
            .lock(depaper_database::sea_query::LockType::Update)
            .take();
        transaction.fetch_all::<(i64,)>(&line_up).await?;
        if is_unclear.load(Ordering::Relaxed) {
            if task.has_succeeded(&mut transaction).await?
                || (self.has_after_script()
                    && task.committed_import(&mut transaction).await?.is_some())
            {
                return Ok(());
            }
            // A timeout can end the task and clear the script marker after
            // a successful commit. Leave cleanup to the durable note when
            // we no longer own the task and cannot tell which happened.
            if self.has_after_script() && !task.is_ours(&mut transaction).await? {
                return Err(Refused::Lost);
            }
            is_unclear.store(false, Ordering::Relaxed);
        }
        let owner = progress::owner(&mut transaction, task).await?;
        if let (New::Version(new), Some(expected)) = (new, version_before_edit(task)) {
            let actor = sender_of(&mut transaction, task, owner).await?;
            let actor = actor.ok_or(Refused::Version)?;
            // This is the same lock used by uploads, deletions and restores of
            // versions. Hold it until the edited version is visible.
            // A shared change grant still permits an ordinary upload, but
            // does not let a former owner publish a page edit.
            let held = version::hold(&mut transaction, &actor, Access::Share, new.document_id);
            if !is_possible(held.await.map(|_| ()))? {
                return Err(Refused::Version);
            }
            if !version::is_current(&mut transaction, new.document_id, expected).await? {
                return Err(Refused::EditedVersionChanged);
            }
        }
        let reader = Actor::for_messages(&mut transaction, owner).await?;
        if self.0.settings.deletes_duplicates {
            let mut found = duplicate::find(&mut transaction, &file.checksum).await?;
            found.retain(|found| !lost.contains(&found.file_id));
            // Others wait for this transaction, so nobody looks for the files now.
            if !found.is_empty() {
                return Err(Refused::Duplicate(found));
            }
        }
        let mut outcome = outcome.clone();
        let id = match new {
            New::Document(new) => {
                if let Some(part) = pages::part_of(task) {
                    match pages::settle(archive, &mut transaction, part, transferred).await? {
                        Settled::Done => {}
                        // The user has these pages twice now, and learns here why.
                        Settled::Kept(kept) if !kept.is_empty() => {
                            outcome = outcome.with("originals_kept", json!(kept));
                        }
                        Settled::Kept(_) => {}
                        Settled::OtherNumber => return Err(Refused::OtherNames),
                    }
                }
                if let NewOwner::Chosen(Some(owner)) = new.owner
                    && !is_user(&mut transaction, owner).await?
                {
                    return Err(Refused::Owner);
                }
                let owner = new.owner.or(owner);
                let actor = Actor::system();
                let mut change = archive.change(&mut transaction, &actor);
                let creation = create_document(&mut change, new, owner, &reader).await;
                let result = creation.map_err(|error| Refused::writing(error, forms.is_some()))?;
                if let Err(problem) = result {
                    let number = new.archive_serial_number.unwrap_or_default();
                    return Err(Refused::Number(number, problem));
                }
                new.id
            }
            New::Version(new) => {
                let actor = sender_of(&mut transaction, task, owner).await?;
                let actor = actor.ok_or(Refused::Version)?;
                let mut change = archive.change(&mut transaction, &actor);
                match add_version(&mut change, new).await {
                    Ok(true) => {}
                    Ok(false) => return Err(Refused::OtherNames),
                    Err(Error::NotFound | Error::Forbidden(_)) => return Err(Refused::Version),
                    Err(error) => return Err(error.into()),
                }
                if let Some(forms) = forms {
                    let system = Actor::system();
                    let mut change = archive.change(&mut transaction, &system);
                    forms
                        .on_version(&mut change, new.document_id)
                        .await
                        .map_err(Refused::WithoutForms)?;
                }
                new.id
            }
        };
        if let New::Document(doc) = new
            && doc
                .runs
                .iter()
                .any(|(_, event)| *event == crate::workflow::run::Event::DocumentAdded)
        {
            let audience = super::workflows::audience(doc.owner.or(owner), &doc.grants);
            progress::tell_these(&mut transaction, task, Some(&audience)).await?;
        }
        if let Some(forms) = forms {
            forms
                .check(&mut transaction, owner)
                .await
                .map_err(Refused::WithoutForms)?;
        }
        if let Some(copy) = &file.unedited {
            let insert = Query::insert()
                .into_table(Alias::new("depaper_scan_sources"))
                .columns(
                    ["task_id", "sender_id", "storage_id", "checksum", "parts"].map(Alias::new),
                )
                .values_panic([
                    task.id.into(),
                    owner.into(),
                    copy.key.clone().into(),
                    copy.file.checksum.clone().into(),
                    1.into(),
                ])
                .take();
            transaction.execute(&insert).await?;
        }
        match &file.place {
            Place::Area(_) => {
                let note = Note {
                    delete_source: true,
                    ..Note::new(file.place.clone(), file.identity.clone())
                };
                note.write(&mut transaction, task.id).await?;
            }
            // The stored files belong to the document now.
            Place::Folder(_) => {
                notes::delete(&mut transaction, task.id).await?;
                folder::note_import(&mut transaction, &file.place).await?;
            }
        }
        if let Some(part) = mails::part_of(task) {
            let given_to = match new {
                New::Document(new) => match new.owner {
                    NewOwner::Chosen(owner) => owner,
                    NewOwner::OfTask => None,
                },
                New::Version(_) => None,
            };
            let checksum = file.checksum.clone();
            let stored = match (&file.unedited, given_to) {
                (Some(copy), _) => StoredFile::Edited {
                    edited: task.id,
                    supplied: copy.file.checksum.clone(),
                    file: id,
                    checksum,
                    given_to,
                },
                (None, Some(owner)) => StoredFile::Given {
                    checksum,
                    document: id,
                    owner,
                },
                (None, None) => StoredFile::Seen(checksum),
            };
            mails::settle(&mut transaction, part, FileEnd::Stored(&stored)).await?;
        }
        if self.has_after_script() {
            task.await_import_script(&mut transaction, &outcome).await?;
        } else {
            let people = progress::people(&mut transaction, task).await?;
            task.succeed(&mut transaction, &outcome).await?;
            progress::end(
                &mut transaction,
                task,
                people,
                ImportStep::Finished,
                Some(id),
            )
            .await?;
        }
        is_unclear.store(true, Ordering::Relaxed);
        transaction.commit().await?;
        archive.ring();
        archive.follow_names_of(match new {
            New::Document(new) => new.id,
            New::Version(new) => new.document_id,
        });
        Ok(())
    }

    /// Writes the failure together with what happens to the file, so a stop
    /// between the two loses nothing.
    async fn write_failure(
        &self,
        task: &Running,
        failure: Failure,
        fate: Fate,
        step: ImportStep,
    ) -> Result<Outcome, End> {
        let place = task.private_input.as_deref().and_then(Place::read);
        let stays = matches!(fate, Fate::Stays);
        let source = match fate {
            Fate::Goes(identity, checksum, found) => place
                .clone()
                .map(|place| (place, identity, checksum, found)),
            Fate::Stays | Fate::IsMissing | Fate::HasChanged => None,
        };
        let database = self.0.archive.database();
        let name = file_name(task);
        let end = self.persist(task, &name, || async {
            let mut transaction = database.begin().await?;
            if let Some((place, identity, _, found)) = source.clone() {
                if !found.is_still_there(&mut transaction).await? {
                    // So the file is perhaps the only copy.
                    let reason = "a document with the same content was just removed for good";
                    return Ok(End::Again(reason));
                }
                // An attempt that has stored files has a note already.
                let note = notes::of_task(&mut transaction, task.id).await?;
                let note = match place {
                    Place::Area(_) => Some(note.unwrap_or_else(|| Note::new(place, identity))),
                    Place::Folder(_) => {
                        folder::note_import(&mut transaction, &place).await?;
                        note
                    }
                };
                if let Some(note) = note {
                    let delete_source = true;
                    let note = Note {
                        delete_source,
                        ..note
                    };
                    note.write(&mut transaction, task.id).await?;
                }
            } else if stays {
                let end = if matches!(place, Some(Place::Folder(_)))
                    && collate::abandon(&mut transaction, task.id).await?
                {
                    Known::Unpaired
                } else {
                    Known::Failed
                };
                folder::end(&mut transaction, place.as_ref(), end).await?;
            } else {
                if matches!(place, Some(Place::Folder(_))) {
                    collate::abandon(&mut transaction, task.id).await?;
                }
                folder::forget(&mut transaction, place.as_ref()).await?;
            }
            if let Some(part) = pages::part_of(task) {
                pages::forget(&mut transaction, part).await?;
            }
            if let Some(part) = mails::part_of(task) {
                let owner = progress::owner(&mut transaction, task).await?;
                let stored = source.as_ref().map(|(_, _, checksum, _)| checksum.clone());
                let stored = StoredFile::Seen(stored.unwrap_or_default());
                let end = match &source {
                    // The archive has the content, and the mail can go. But the trash gets
                    // empty one day, and a document that the owner of the mail cannot see
                    // is of no use. Then the mail would be the only copy.
                    Some((_, _, checksum, found)) => {
                        let is_stored = self.is_stored_for(&mut transaction, owner, checksum);
                        let is_stored = is_stored.await?;
                        let reader = Actor::for_messages(&mut transaction, owner).await?;
                        match found.step(&mut transaction, &reader).await? {
                            _ if is_stored => FileEnd::Stored(&stored),
                            ImportStep::DocumentAlreadyExistsInTrash => {
                                FileEnd::Failed("The archive has this file only in the trash.")
                            }
                            // It does not say who has the file.
                            _ => FileEnd::Failed(failure.message()),
                        }
                    }
                    None => FileEnd::Failed(failure.message()),
                };
                mails::settle(&mut transaction, part, end).await?;
            }
            let people = progress::people(&mut transaction, task).await?;
            match task.fail(&mut transaction, &failure).await {
                Ok(()) => {}
                Err(depaper_tasks::Error::Lost) => return Ok(End::Stopped),
                Err(depaper_tasks::Error::Database(error)) => return Err(error.into()),
            }
            progress::end(&mut transaction, task, people, step, None).await?;
            transaction.commit().await?;
            self.0.archive.ring();
            if let Some((place, _, checksum, _)) = &source {
                self.0.hand_over(place, checksum);
            }
            Ok(End::Failed(failure.clone(), Fate::Stays, step))
        });
        Err(end.await?)
    }

    /// Whether the archive still has an imported file of a mail, as [`StoredFile`] says.
    pub(crate) async fn has_stored(
        &self,
        connection: &mut Connection,
        owner: Option<i64>,
        file: &StoredFile,
    ) -> Result<bool, Error> {
        let checksum = match file {
            StoredFile::Seen(checksum) | StoredFile::Given { checksum, .. } => checksum,
            StoredFile::Edited {
                edited,
                supplied,
                file,
                checksum,
                given_to,
            } => {
                // The mail action can be due while the post-import script
                // still runs. Verify both files committed by this task.
                let Some((key, recorded, 1, sender)) = stack::source(connection, *edited).await?
                else {
                    return Ok(false);
                };
                if &recorded != supplied || sender != owner {
                    return Ok(false);
                }
                let task = Query::select()
                    .column(Alias::new("owner_id"))
                    .from(Alias::new("depaper_tasks"))
                    .and_where(Expr::col(Alias::new("id")).eq(*edited))
                    .take();
                if connection.fetch_optional::<(Option<i64>,)>(&task).await? != Some((owner,)) {
                    return Ok(false);
                }
                let media = self.0.media.clone();
                if !blocking(move || {
                    media
                        .open_verified(Folder::ScanSources, &key, &recorded)
                        .is_ok()
                })
                .await
                {
                    return Ok(false);
                }
                let mut found = duplicate::find(connection, checksum).await?;
                found.retain(|item| item.file_id == *file && !item.is_in_trash);
                let reader = match owner {
                    Some(_) => Actor::for_messages(connection, owner).await?,
                    None => Actor::system(),
                };
                let seen = duplicate::seen(connection, &reader, &found).await?;
                let transferred = if let Some(user) = given_to {
                    let given = Query::select()
                        .column(Alias::new("id"))
                        .from(Alias::new("depaper_documents"))
                        .and_where(Expr::col(Alias::new("id")).eq(*file))
                        .and_where(Expr::col(Alias::new("owner_id")).eq(*user))
                        .take();
                    connection.fetch_optional::<(i64,)>(&given).await?.is_some()
                } else {
                    false
                };
                found.retain(|item| seen.contains(&item.id) || (transferred && item.id == *file));
                return Ok(self
                    .first_with(found, |item, media| item.has_file(media))
                    .await
                    .0
                    .is_some());
            }
            StoredFile::Scan { scan, checksum } => {
                let Some((key, recorded, parts, sender)) = stack::source(connection, *scan).await?
                else {
                    return Ok(false);
                };
                if parts == 0 || &recorded != checksum || sender != owner {
                    return Ok(false);
                }
                let check = Query::select()
                    .column(Alias::new("owner_id"))
                    .from(Alias::new("depaper_tasks"))
                    .and_where(Expr::col(Alias::new("id")).eq(*scan))
                    .and_where(Expr::col(Alias::new("status")).eq("success"))
                    .take();
                if connection.fetch_optional::<(Option<i64>,)>(&check).await? != Some((owner,)) {
                    return Ok(false);
                }
                let media = self.0.media.clone();
                return Ok(blocking(move || {
                    media
                        .open_verified(Folder::ScanSources, &key, &recorded)
                        .is_ok()
                })
                .await);
            }
        };
        if self.is_stored_for(connection, owner, checksum).await? {
            return Ok(true);
        }
        let StoredFile::Given {
            document, owner, ..
        } = file
        else {
            return Ok(false);
        };
        let given = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_documents"))
            .and_where(Expr::col(Alias::new("id")).eq(*document))
            .and_where(Expr::col(Alias::new("owner_id")).eq(*owner))
            .take();
        let given: Option<(i64,)> = connection.fetch_optional(&given).await?;
        if given.is_none() {
            return Ok(false);
        }
        let mut found = duplicate::find(connection, checksum).await?;
        found.retain(|found| !found.is_in_trash && found.id == *document);
        let has_file = |found: &Match, media: &MediaStore| found.has_file(media);
        Ok(self.first_with(found, has_file).await.0.is_some())
    }

    /// Whether a document outside of the trash has a file with this content, and the
    /// owner can see it. Without an owner, every document counts.
    pub(crate) async fn is_stored_for(
        &self,
        connection: &mut Connection,
        owner: Option<i64>,
        checksum: &str,
    ) -> Result<bool, Error> {
        let reader = match owner {
            Some(_) => Actor::for_messages(connection, owner).await?,
            None => Actor::system(),
        };
        let mut found = duplicate::find(connection, checksum).await?;
        let seen = duplicate::seen(connection, &reader, &found).await?;
        found.retain(|found| !found.is_in_trash && seen.contains(&found.id));
        let has_file = |found: &Match, media: &MediaStore| found.has_file(media);
        Ok(self.first_with(found, has_file).await.0.is_some())
    }

    /// Repeats a step while the database does not answer, until the import has
    /// to stop. A refusal of the database is an end after some attempts.
    pub(super) async fn persist<T, F>(
        &self,
        task: &Running,
        name: &str,
        step: impl Fn() -> F,
    ) -> Result<T, End>
    where
        F: Future<Output = Result<T, Error>>,
    {
        let result = persist(&self.0.archive, task, name, TRIES, step).await;
        result.map_err(|end| match end {
            GaveUp::Stopped => End::Stopped,
            GaveUp::Failed(error) => not_stored(name, &error),
        })
    }

    /// Does what the notes of ended imports say. Only one does it at a time.
    pub(super) async fn tidy_up(&self, stop: &Stop) {
        let _alone = self.0.tidying.lock().await;
        if let Err(error) = self.try_to_tidy_up(stop).await {
            tracing::warn!("cannot remove the files of ended imports now: {error}");
        }
    }

    async fn try_to_tidy_up(&self, stop: &Stop) -> Result<(), Error> {
        let database = self.0.archive.database();
        let ended = notes::of_ended(&mut database.connection().await?).await?;
        let mut imports = Vec::new();
        for (task, left) in ended {
            match left {
                Left::Import(note) => imports.push((task, note)),
                Left::Files(names) => {
                    if self.discard_files(names).await
                        && let Err(error) = self.forget_note(task).await
                    {
                        self.go_on_after(task, error).await?;
                    }
                }
            }
        }
        if imports.is_empty() {
            return Ok(());
        }
        let mut sources = HashMap::new();
        for (task, note) in &imports {
            if let Some(file) = note.asks_folder() {
                sources.extend(
                    self.0
                        .looks
                        .find(file)
                        .await
                        .map(|is_there| (*task, is_there)),
                );
            }
        }
        let Ok(lock) = self.lock_media("", stop).await else {
            return Ok(());
        };
        let lock = Arc::new(lock);
        // Another server can have done the work until now, and the task can run
        // again.
        let ended = notes::of_ended(&mut database.connection().await?).await?;
        for (task, left) in ended {
            let Left::Import(note) = left else { continue };
            let has_source = sources.get(&task).copied();
            if let Err(error) = self.finish_note(&lock, task, note, has_source).await {
                self.go_on_after(task, error).await?;
            }
        }
        Ok(())
    }

    /// The other notes can still get their end, unless this error comes for all.
    async fn go_on_after(&self, task: i64, error: Error) -> Result<(), Error> {
        if concerns_all(&self.0.archive, &error).await {
            return Err(error);
        }
        tracing::warn!(
            "cannot end the work on the files of the unfinished import {task} now, and the server \
             goes on with the others: {}",
            reasons(&error)
        );
        Ok(())
    }

    async fn forget_note(&self, task: i64) -> Result<(), Error> {
        let mut writer = self.0.archive.database().writer().await?;
        Ok(notes::delete(&mut writer, task).await?)
    }

    /// `has_source` says whether the file in the folder of a user is there, if the
    /// note asks for it and the folder has answered.
    async fn finish_note(
        &self,
        lock: &Arc<MediaLock>,
        task: i64,
        note: Note,
        has_source: Option<bool>,
    ) -> Result<(), Error> {
        let asker = Asker::Import(task);
        let known = match self.known_beside(asker, lock, &note.files).await {
            Ok(known) => known,
            Err(Error::OldFilesUnknown(reason)) => {
                tracing::warn!(
                    "the files of the unfinished import {task} stay for now, because the old \
                     database can name them: {}",
                    escaped(reason)
                );
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        let (imports, lock) = (self.clone(), Arc::clone(lock));
        let is_done = blocking(move || {
            let Inner { media, area, .. } = &*imports.0;
            note.follow(media, &lock, area, &known, has_source)
        });
        if is_done.await {
            self.forget_note(task).await?;
        }
        Ok(())
    }

    /// Deletes the files of an attempt that certainly has no document. The
    /// program ends soon, and the note is probably still there. So this gives up
    /// early.
    async fn discard(&self, task: &Running, files: StoredFiles) {
        if files.is_empty() {
            return;
        }
        let discarded = timeout(LONGEST_DISCARD, async {
            let media = self.0.media.clone();
            let lock = blocking(move || media.lock(LONGEST_DISCARD)).await?;
            let lock = Arc::new(lock);
            let known = self.known(task, &lock, &files).await?;
            let media = self.0.media.clone();
            let deleted = blocking(move || {
                let mut files = files.iter();
                files.try_for_each(|file| file.delete(&media, &lock, &known))
            });
            Ok::<_, Error>(deleted.await?)
        });
        let reason = match discarded.await {
            Ok(Ok(())) => return,
            Ok(Err(error)) => reasons(&error),
            Err(_) => "it takes too long".into(),
        };
        tracing::warn!("cannot remove the files of a stopped import now: {reason}");
    }
}

/// What an import writes into the media folder.
struct Contents {
    file: Arc<Opened>,
    extension: String,
    archive: Option<depaper_processing::ArchiveFile>,
    thumbnail: Vec<u8>,
}

#[derive(Default)]
struct Stored {
    /// The name of the original.
    original: String,
    archive: Option<ArchiveCopy>,
    notes: FileNotes,
}

/// The complete files of a document, which do not have their names yet.
struct Prepared {
    stored: Stored,
    files: Vec<PreparedFile>,
    own: StoredFiles,
}

impl Contents {
    /// The names that belong to a number.
    fn usual_names(&self, id: i64) -> Vec<(Folder, String)> {
        let mut names = vec![(Folder::Originals, default_name(id, &self.extension))];
        if self.archive.is_some() {
            names.push((Folder::ArchiveFiles, default_name(id, ".pdf")));
        }
        names.push((Folder::Thumbnails, thumbnail_name(id)));
        names
    }

    fn prepare(
        &self,
        lock: &MediaLock,
        id: i64,
        names: Names,
    ) -> Result<Prepared, depaper_storage::Error> {
        let open = |path: &Path| File::open(path).map_err(depaper_storage::Error::ReadSource);
        let mut prepared = Prepared {
            stored: Stored::default(),
            files: Vec::new(),
            own: Vec::new(),
        };
        let name = &names.original;
        let modified = Some(self.file.modified);
        let mut source = open(&self.file.path)?;
        let checksum = prepared.add(lock, Folder::Originals, name, &mut source, modified)?;
        if checksum != self.file.checksum {
            let changed = io::Error::other("the file changed during its import");
            return Err(depaper_storage::Error::ReadSource(changed));
        }
        if let Some((archive, name)) = self.archive.as_ref().zip(names.archive.as_ref()) {
            let mut archive = open(archive)?;
            let checksum = prepared.add(lock, Folder::ArchiveFiles, name, &mut archive, None)?;
            let path = name.clone();
            prepared.stored.archive = Some(ArchiveCopy { path, checksum });
        }
        let thumbnail = &mut &self.thumbnail[..];
        if let Some(copy) = &self.file.unedited {
            let mut original = open(&copy.file.path)?;
            let sum = prepared.add(
                lock,
                Folder::ScanSources,
                &copy.key,
                &mut original,
                modified,
            )?;
            if sum != copy.file.checksum {
                let changed = io::Error::other("the input changed during the import script");
                return Err(depaper_storage::Error::ReadSource(changed));
            }
        }
        let name = thumbnail_name(id);
        let checksum = prepared.add(lock, Folder::Thumbnails, &name, thumbnail, None)?;
        let stored = &mut prepared.stored;
        stored.notes.thumbnail_checksum = Some(checksum);
        stored.original = names.original;
        Ok(prepared)
    }
}

impl Prepared {
    /// Copies one file, and returns its checksum.
    fn add(
        &mut self,
        lock: &MediaLock,
        folder: Folder,
        name: &str,
        source: &mut impl Read,
        modified: Option<SystemTime>,
    ) -> Result<String, depaper_storage::Error> {
        let file = lock.prepare(folder, name, source, modified)?;
        let identity = Identity::of(&file.metadata()?);
        let notes = &mut self.stored.notes;
        match folder {
            Folder::Originals => notes.original = Some(identity.clone()),
            Folder::ArchiveFiles => notes.archive = Some(identity.clone()),
            Folder::Thumbnails => notes.thumbnail = Some(identity.clone()),
            _ => {}
        }
        self.own.push(OwnFile {
            folder,
            name: name.into(),
            identity,
        });
        let checksum = file.stored().sha256.clone();
        self.files.push(file);
        Ok(checksum)
    }

    fn keep(self, lock: &MediaLock) -> Result<Stored, depaper_storage::Error> {
        for file in self.files {
            file.keep(lock)?;
        }
        Ok(self.stored)
    }
}

/// The pages for a number of [`MailRule::LAYOUTS`](crate::MailRule::LAYOUTS). 0 is
/// the setting of the installation.
fn mail_layout(number: i32) -> Option<MailLayout> {
    match number {
        1 => Some(MailLayout::HeaderFirst),
        2 => Some(MailLayout::HtmlFirst),
        3 => Some(MailLayout::OnlyHtml),
        4 => Some(MailLayout::OnlyHeader),
        _ => None,
    }
}

/// The text, archive file and optional barcode reading of one original.
/// A successful empty reading clears a previous one. No reading preserves it.
pub(crate) async fn read_file(
    imports: &Imports,
    path: &Path,
    (media_type, processor, layout): (String, Processor, Option<i32>),
    mut effect: Effect,
    scan: Option<(OcrService, RemoteScan)>,
    stop: &Stop,
) -> Result<(Processed, Option<Vec<depaper_processing::PageCode>>), ProcessingError> {
    let remote = match scan {
        Some((service, scan)) => {
            let text = service.read(path, &scan.archive, stop).await?;
            Some((scan, text))
        }
        None => None,
    };
    if remote.is_none()
        && let Some(error) = effect.language_error.take()
    {
        return Err(error.into());
    }
    let settings = effect.into_settings(processor);
    let (own, source, cancel) = (imports.clone(), path.to_owned(), stop.clone());
    blocking(move || {
        let kind = (media_type.as_str(), processor, layout);
        let reading = match remote {
            Some((scan, text)) => own
                .0
                .processing
                .remote_result(scan, text, &cancel)
                .map_err(|error| match error {
                    ProcessingError::File(_) => depaper_processing::InstallationError::RemoteOcr {
                        reason: "the service returned an unreadable document".into(),
                    }
                    .into(),
                    other => other,
                })?,
            None => read_local(&own, &source, kind, &settings, &cancel)?,
        };
        with_codes(&own, &source, kind, &settings, &cancel, reading)
    })
    .await
}

fn read_local(
    imports: &Imports,
    path: &Path,
    (media_type, processor, layout): (&str, Processor, Option<i32>),
    settings: &Settings,
    stop: &Stop,
) -> Result<Processed, ProcessingError> {
    let Inner {
        processing,
        settings: own,
        ..
    } = &*imports.0;
    match processor {
        Processor::Depaper(source) => processing.process(path, source, settings, stop),
        Processor::Office => processing.process_office(path, media_type, settings, stop),
        Processor::Mail => {
            let pages = MailPages {
                layout: layout.and_then(mail_layout).unwrap_or(own.mail_layout),
                zone: own.time_zone.clone(),
            };
            processing.process_mail(path, &pages, settings, stop)
        }
    }
}

fn with_codes(
    imports: &Imports,
    path: &Path,
    (media_type, processor, _): (&str, Processor, Option<i32>),
    settings: &Settings,
    stop: &Stop,
    processed: Processed,
) -> Result<(Processed, Option<Vec<depaper_processing::PageCode>>), ProcessingError> {
    let processing = &imports.0.processing;
    let mut codes = settings.barcodes;
    let source = match (processor, media_type) {
        (Processor::Depaper(Source::Pdf), _) => Source::Pdf,
        (Processor::Depaper(Source::Picture), "image/tiff") if codes.tiff => Source::Picture,
        _ => return Ok((processed, None)),
    };
    if !codes.store_values {
        return Ok((processed, None));
    }
    codes.pixels = settings.pixel_limit();
    let labels = match processing.barcodes(path, source, &codes, stop) {
        Ok(labels) => Some(labels),
        Err(ProcessingError::Canceled) => return Err(ProcessingError::Canceled),
        Err(error) => {
            tracing::warn!("could not read barcodes, keeping any earlier values: {error}");
            None
        }
    };
    Ok((processed, labels))
}

/// Says where the limit for the pixels of a picture comes from, if it is not the
/// one of the environment.
pub(crate) fn about_pixels(
    error: &ProcessingError,
    pixels_from: Option<&'static str>,
) -> Option<String> {
    let ProcessingError::File(FileError::PictureTooLarge { .. }) = error else {
        return None;
    };
    let setting = pixels_from?;
    Some(format!(
        "{error}. This limit is the one of {setting} in the application configuration, which wins \
         over the variables."
    ))
}

/// Writes what the engines say about a document into the log.
pub(crate) fn tell_log(name: &str, processed: &Processed) {
    let file = for_log(name);
    for line in processed.report.lines() {
        let text = for_log(line.text);
        if line.is_warning {
            tracing::warn!(%file, "{text}");
        } else {
            tracing::info!(%file, "{text}");
        }
    }
    for part in &processed.missing {
        let text = for_log(depaper_processing::LogLine(part));
        if part.is_loss() {
            tracing::warn!(%file, "{text}");
        } else {
            tracing::info!(%file, "{text}");
        }
    }
}

/// Whether nobody has these names. A file without a document can be valuable,
/// for example after an old backup of the database was restored. An import does
/// not write its name into a note, and so nobody deletes it.
fn are_free(
    media: &MediaStore,
    names: &[(Folder, String)],
) -> Result<bool, depaper_storage::Error> {
    for (folder, name) in names {
        match media.open_file(*folder, name) {
            Err(depaper_storage::Error::Missing { .. }) => {}
            Ok(_) | Err(depaper_storage::Error::NotAFile { .. }) => return Ok(false),
            Err(error) => return Err(error),
        }
    }
    Ok(true)
}

/// Whether another name can help. It does not help a full disk.
pub(crate) fn is_about_the_name(error: &NoName) -> bool {
    use depaper_storage::Error as Storage;

    !matches!(
        error,
        NoName::Storage(
            Storage::ReadSource(_)
                | Storage::DiskFull { .. }
                | Storage::ReadOnly { .. }
                | Storage::MediaRootMissing { .. }
                | Storage::Lock { .. }
                | Storage::LockTimeout { .. }
        )
    )
}

/// The names to try, one after the other and without an extension: what the
/// template gives, the default name, and the number of the file itself.
fn bases(
    naming: &Naming,
    id: i64,
    runner: &mut Runner,
) -> (Result<(), depaper_file_names::Error>, Vec<String>) {
    let (wanted, problem) = match naming.wanted(runner) {
        Ok(wanted) => (wanted, Ok(())),
        Err(error) => (None, Err(error)),
    };
    let mut bases: Vec<_> = wanted.into_iter().collect();
    bases.extend([naming.default(), default_name(id, "")]);
    bases.dedup();
    (problem, bases)
}

/// What the last transaction writes.
enum New {
    Document(Box<NewDocument>),
    Version(Box<NewVersion>),
}

impl New {
    fn file_mut(&mut self) -> &mut NewFile {
        match self {
            Self::Document(new) => &mut new.file,
            Self::Version(new) => &mut new.file,
        }
    }

    fn id(&self) -> i64 {
        match self {
            Self::Document(new) => new.id,
            Self::Version(new) => new.id,
        }
    }

    /// Takes what is known about the stored files.
    fn take(&mut self, id: i64, version: Option<i32>, stored: Stored) {
        let file = match self {
            Self::Document(new) => {
                new.id = id;
                &mut new.file
            }
            Self::Version(new) => {
                new.id = id;
                new.number = version.unwrap_or_default();
                &mut new.file
            }
        };
        let usual = default_name(id, &extension(&file.mime_type, false));
        file.path = Some(stored.original).filter(|path| *path != usual);
        file.archive = stored.archive;
        file.notes = stored.notes;
    }
}

/// The user who sent a version, with the rights of this moment. Nobody else gets
/// their work: the task of a deleted account can belong to another user now.
/// What no user sent has all rights.
async fn sender_of(
    connection: &mut Connection,
    task: &Task,
    owner: Option<i64>,
) -> Result<Option<Actor>, Error> {
    match sender(task) {
        None => Ok(Some(Actor::system())),
        Some(sender) if owner == Some(sender) => Actor::of_user(connection, sender).await,
        Some(_) => Ok(None),
    }
}

/// Turns the errors that say no into an answer. All others are failures of the
/// database, and the import tries again.
fn is_possible(result: Result<(), Error>) -> Result<bool, Error> {
    match result {
        Ok(()) => Ok(true),
        Err(Error::NotFound | Error::Forbidden(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

fn version_before_edit(task: &Task) -> Option<i64> {
    let input: serde_json::Value = serde_json::from_str(task.private_input.as_deref()?).ok()?;
    input.get(VERSION_BEFORE_EDIT)?.as_i64()
}

/// Why the last transaction did not happen.
enum Refused {
    /// Another server has the work, or its time is over.
    Lost,
    /// These versions have the same file, if it is still there.
    Duplicate(Vec<Match>),
    Number(i64, NumberProblem),
    /// The document cannot get a version now.
    Version,
    /// The user who should get the document is gone.
    Owner,
    /// The pages came from a version that stopped being current.
    EditedVersionChanged,
    /// The files need other names: another version has the number that is in
    /// them, or the archive serial number in them is not the right one now.
    OtherNames,
    /// Discard this transaction and run the workflows again without OCR.
    WithoutForms(Error),
    /// Retrying without recognized fields would not bring the text back.
    TemporaryText(ProcessingError),
    Database(Error),
}

impl Refused {
    fn writing(error: Error, has_forms: bool) -> Self {
        match error {
            Error::Processing(error) => Self::TemporaryText(error),
            error if has_forms => Self::WithoutForms(error),
            error => Self::Database(error),
        }
    }
}

impl From<Error> for Refused {
    fn from(error: Error) -> Self {
        Self::writing(error, false)
    }
}

impl From<depaper_database::Error> for Refused {
    fn from(error: depaper_database::Error) -> Self {
        Self::Database(error.into())
    }
}

impl From<depaper_tasks::Error> for Refused {
    fn from(error: depaper_tasks::Error) -> Self {
        match error {
            depaper_tasks::Error::Lost => Self::Lost,
            depaper_tasks::Error::Database(error) => Self::Database(error.into()),
        }
    }
}

/// `missing` is there only if the document does not have everything of its file.
pub(crate) fn outcome(document: i64, missing: &[Missing]) -> Outcome {
    let outcome = Outcome::default().with("document_id", document);
    if missing.is_empty() {
        return outcome;
    }
    // Texts and numbers always have a form in JSON.
    let missing = serde_json::to_value(missing).unwrap_or_default();
    outcome.with("missing", missing)
}

/// Is ready when an import that has to stop cannot wait any longer.
async fn too_late(task: &Running) {
    task.stopped().await;
    sleep(LAST_WORDS).await;
}

/// Opens a file that belongs to Depaper.
fn open_own(name: String, area: &Area, stop: impl Fn() -> bool) -> io::Result<Opened> {
    let mut file = area.open_file(&name)?;
    let metadata = file.metadata()?;
    Ok(Opened {
        identity: Identity::of(&metadata),
        path: area.path(&name),
        place: Place::Area(name),
        _copy: None,
        unedited: None,
        modified: metadata.modified()?,
        checksum: checksum(&mut file, stop)?,
    })
}

/// Copies a file of a user, if it is still the one that the watcher saw, and if its folder
/// does not belong to Depaper itself. This error is a [`NotApart`].
fn open_copy(
    source: FolderFile,
    area: &Area,
    apart: &Apart,
    visit: &Visit,
    stop: impl Fn() -> bool,
) -> io::Result<Opened> {
    let at_own = |is_elsewhere| visit.goes(is_elsewhere);
    let (folder, name) = apart.open_of_file(&source.folder, &source.name, &at_own)?;
    copy_from(&folder, name, source.clone(), area, visit, stop)
}

/// Copies the file with this name from its open folder.
fn copy_from(
    folder: &SourceFolder,
    name: &OsStr,
    source: FolderFile,
    area: &Area,
    visit: &Visit,
    stop: impl Fn() -> bool,
) -> io::Result<Opened> {
    let mut file = folder.open_file(name)?;
    let metadata = file.metadata()?;
    let modified = metadata.modified()?;
    if Identity::of(&metadata) != source.identity {
        return Err(ErrorKind::StaleNetworkFileHandle.into());
    }
    let changed = folder.change_time(name)?;
    let mut copy = area.create()?;
    copy.fill(&mut visit.reader(&mut file), &stop)?;
    // After a break of the connection, SMB reads on in the file that has the name then.
    let mut is_same = copy.size() == metadata.len();
    is_same &= source.current()?.as_ref() == Some(&source.identity);
    // A program can write into the file, and give it the old time back. A backup or a virus
    // scanner changes this time too, so the content has to decide. Samba gives the other time
    // here as well, so nobody sees it there.
    if is_same && folder.change_time(name)? != changed {
        forget_pages(&file)?;
        file.rewind()?;
        is_same = checksum(&mut visit.reader(&mut file), &stop)? == copy.checksum();
    }
    if !is_same {
        return Err(ErrorKind::StaleNetworkFileHandle.into());
    }
    Ok(Opened {
        identity: source.identity.clone(),
        place: Place::Folder(source),
        path: copy.path().into(),
        checksum: copy.checksum(),
        _copy: Some(copy),
        unedited: None,
        modified,
    })
}

fn not_apart(name: &str, path: &Path, reason: &NotApart) -> End {
    match reason {
        NotApart::Same { .. } => is_own_file(name, path),
        NotApart::Unknown { .. } => is_perhaps_own_file(name, path, reason),
    }
}

/// The folders of the server are only for its log.
fn is_own_file(name: &str, path: &Path) -> End {
    tracing::error!(
        "{} is a file of the archive itself, so Depaper does not import it; the consumption \
         folder leads into the media folder, so give it another place",
        escaped(path.display())
    );
    let message = "This is a file of the archive itself, and Depaper leaves it alone. The \
                   consumption folder leads into the media folder.";
    broken(name, message)
}

fn is_perhaps_own_file(name: &str, path: &Path, reason: &impl std::fmt::Display) -> End {
    tracing::error!(
        "cannot tell whether {} is a file of the archive: {reason}",
        escaped(path.display())
    );
    let message = "Depaper cannot tell whether this is a file of the archive itself. The log of \
                   the server has the reason.";
    broken(name, message)
}

pub(super) fn file_name(task: &Task) -> String {
    let name = task.input_value("filename");
    let name = name.as_ref().and_then(|name| name.as_str());
    name.unwrap_or("document").to_owned()
}

/// Every message begins with the name of the file.
pub(super) fn failure(error_type: &str, name: &str, message: impl std::fmt::Display) -> Failure {
    Failure::new(error_type, format!("{name}: {message}"))
}

/// The file or its values are the reason.
fn failed(name: &str, step: ImportStep, message: impl std::fmt::Display) -> End {
    End::Failed(failure("ConsumerError", name, message), Fate::Stays, step)
}

fn number_refused(name: &str, number: i64, problem: NumberProblem) -> End {
    let step = match problem {
        NumberProblem::OutOfRange => ImportStep::AsnValueOutOfRange,
        NumberProblem::Taken => ImportStep::AsnAlreadyExists,
        NumberProblem::TakenInTrash => ImportStep::AsnAlreadyExistsInTrash,
    };
    let problem = Text::from(problem);
    let message = format!("The archive serial number {number} is not possible. {problem}");
    failed(name, step, message)
}

/// The sender can have lost the right to see the document, so all reasons have
/// the same words.
fn no_version(name: &str) -> End {
    let message = "The document cannot get this version. It is in the trash or removed, or the \
                   user may not change it anymore.";
    failed(name, ImportStep::Failed, message)
}

fn edited_version_changed(name: &str) -> End {
    let message =
        "The document changed while its pages were being edited. Start the page edit again.";
    failed(name, ImportStep::Failed, message)
}

/// The record says which document it is. The API shows this only to users who
/// can see that document, so the words must not repeat it.
fn refused(name: &str, file: &Opened, found: &Match, step: ImportStep) -> End {
    let failure = failure("ConsumerError", name, "The archive has this file already.")
        .with_duplicate(found.id, found.file_id)
        .with("duplicate_in_trash", found.is_in_trash);
    let found = Box::new(found.clone());
    // The result may be a duplicate even when the input was unique.
    let fate = if file.unedited.is_some() {
        Fate::Stays
    } else {
        Fate::Goes(file.identity.clone(), file.checksum.clone(), found)
    };
    End::Failed(failure, fate, step)
}

fn end_of(name: &str, error: &ProcessingError) -> End {
    match error {
        ProcessingError::File(error) => {
            let step = match error {
                FileError::Unsupported { .. } | FileError::HeicLeftOut => {
                    ImportStep::UnsupportedType
                }
                _ => ImportStep::Failed,
            };
            failed(name, step, format!("{error}."))
        }
        ProcessingError::Settings(error) => {
            let message = format!(
                "{error}. The file is not the reason. An administrator has to correct the \
                 setting first."
            );
            let failure = failure("SettingsError", name, message);
            End::Failed(failure, Fate::Stays, ImportStep::Failed)
        }
        ProcessingError::Installation(error) => broken(name, &format!("{error}.")),
        ProcessingError::Canceled => End::Stopped,
    }
}

/// The words after a step that the database did not do.
fn not_stored(name: &str, error: &Error) -> End {
    let message = match error.meaning() {
        Meaning::TooLarge { bytes, limit } => {
            let message = format!(
                "The text of this document is too long for MariaDB. Its setting \
                 max_allowed_packet is {limit} bytes, and this text needs about {bytes}."
            );
            return broken(name, &message);
        }
        Meaning::Cut => "The database closes the connection at this document.",
        Meaning::Conflict | Meaning::Away | Meaning::Refusal => {
            "The database refuses the document."
        }
    };
    // The debug form of the error can have the whole row, with the text of the document.
    tracing::error!(
        file = %for_log(name),
        "the database refuses an import: {}",
        for_log(crate::causes(error))
    );
    broken(
        name,
        &format!("{message} The log of the server has the reason."),
    )
}

/// The server is the reason. Nobody should think that the file is bad.
pub(super) fn broken(name: &str, message: &str) -> End {
    let message =
        format!("{message} The file is not the reason. An administrator has to repair this first.");
    let failure = failure("InstallationError", name, message);
    End::Failed(failure, Fate::Stays, ImportStep::Failed)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::io::Write;

    use super::*;

    const SIZE: usize = 300_000;

    #[tokio::test]
    async fn a_short_scratch_read_never_discards_form_values() {
        let mut text = tempfile::tempfile().unwrap();
        text.write_all(b"Marlowe").unwrap();
        let file = NewFile {
            path: None,
            mime_type: "text/plain".into(),
            checksum: String::new(),
            original_name: "inspection.txt".into(),
            page_count: None,
            mail_layout: None,
            archive: None,
            notes: FileNotes::default(),
            barcodes: Vec::new(),
            text: String::new(),
            saved_text: Some((Arc::new(text), "Marlowe Street".len())),
        };
        for has_forms in [true, false] {
            let error = Error::Processing(file.content().await.unwrap_err());
            let Refused::TemporaryText(error) = Refused::writing(error, has_forms) else {
                panic!("a failed read must not retry the database or omit fields");
            };
            let end = end_of("inspection.txt", &error);
            assert!(matches!(
                end,
                End::Failed(_, Fate::Stays, ImportStep::Failed)
            ));
        }
    }

    fn folder_file(path: &Path) -> FolderFile {
        FolderFile {
            folder: path.parent().unwrap().into(),
            name: path.file_name().unwrap().into(),
            identity: Identity::of(&path.metadata().unwrap()),
        }
    }

    /// Copies a file that somebody touches after the first block.
    fn copy(touch: impl Fn(&Path)) -> io::Result<Vec<u8>> {
        let place = tempfile::tempdir().unwrap();
        let path = place.path().join("a.pdf");
        fs::write(&path, vec![b'a'; SIZE]).unwrap();
        let source = folder_file(&path);
        let area = Area::open(&place.path().join("data")).unwrap();
        let blocks = Cell::new(0);
        let stop = || {
            blocks.set(blocks.get() + 1);
            if blocks.get() == 2 {
                touch(&path);
            }
            false
        };
        let opened = open_copy(source, &area, &Apart::default(), &Visit::default(), stop)?;
        assert!(blocks.get() > 2);
        Ok(fs::read(opened.path).unwrap())
    }

    /// No other content of the file has the size and the time of the one before.
    #[test]
    fn a_copy_is_never_a_mix() {
        let write = |path: &Path, size: usize| {
            let time = path.metadata().unwrap().modified().unwrap();
            let file = File::options().write(true).open(path).unwrap();
            (&file).write_all(&vec![b'b'; size]).unwrap();
            file.set_modified(time).unwrap();
        };
        for size in [SIZE, SIZE + 1] {
            let error = copy(|path| write(path, size)).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::StaleNetworkFileHandle, "{size}");
        }
        let replace = |path: &Path| {
            let other = path.with_extension("new");
            fs::write(&other, vec![b'b'; SIZE]).unwrap();
            fs::rename(other, path).unwrap();
        };
        let error = copy(replace).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::StaleNetworkFileHandle);
    }

    /// Linux names no size for the files of `/proc`. A share can name a wrong one too.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_copy_has_the_size_that_the_folder_names() {
        let place = tempfile::tempdir().unwrap();
        let source = folder_file(Path::new("/proc/version"));
        let area = Area::open(place.path()).unwrap();
        let (folder, name) = SourceFolder::of_file(&source.folder, &source.name).unwrap();
        let visit = Visit::default();
        let copy = copy_from(&folder, name, source.clone(), &area, &visit, || false);
        let error = copy.err().unwrap();
        assert_eq!(error.kind(), ErrorKind::StaleNetworkFileHandle);
        assert_eq!(source.current().unwrap(), Some(source.identity));
    }

    /// As a backup or a virus scanner does it.
    #[test]
    fn a_new_link_does_not_stop_a_copy() {
        let link = |path: &Path| fs::hard_link(path, path.with_extension("backup")).unwrap();
        assert_eq!(copy(link).unwrap(), vec![b'a'; SIZE]);
    }
}
