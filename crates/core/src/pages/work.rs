//! The part of an operation that the queue does.

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::pin::pin;
use std::sync::{Mutex, PoisonError};

use depaper_processing::{Error as ProcessingError, FileError, PageChoice, Stop};
use depaper_storage::Error as StorageError;
use depaper_tasks::{Cause, Failure, Outcome, Running, Task};
use depaper_texts::{Language, Text};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::end::{End, patiently};
use super::follow::{Group, Old, Settlement};
use super::source::{self, Chosen, Rights, Selected};
use super::stored::Wanted;
use super::versions::{self, Joining};
use super::{Merge, PageOutput, SourceMode};
use crate::document::bulk_task::{has_succeeded, message, of_database, refused};
use crate::import::{Made, MadeFile, check_waiting, clean_name, values_like, write_unneeded};
use crate::{Actor, BulkEnd, Error, ImportTarget, ImportValues, Imports, reasons};

pub(super) const PDF: &str = "application/pdf";

/// How many documents a failure names.
const MOST_NAMED: usize = 20;

/// The end of the title of a document that was joined from others.
const MERGED: &str = " (merged)";

/// The most characters of a title, see `import::values`.
const LONGEST_TITLE: usize = 127;

/// What the queue needs. It is the part of the record that no client sees.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Assignment {
    pub user: i64,
    /// For the history.
    pub address: Option<IpAddr>,
    /// The name in the API.
    pub operation: String,
    pub rights: Rights,
    pub work: Work,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Work {
    Turn {
        degrees: i32,
        files: Vec<Selected>,
    },
    Split {
        file: Selected,
        parts: Vec<(u32, u32)>,
        deletes_originals: bool,
    },
    DeletePages {
        file: Selected,
        pages: Vec<u32>,
    },
    Choose {
        file: Selected,
        /// The pages of each new file, with their turns.
        results: Vec<Vec<(u32, i32)>>,
        output: PageOutput,
    },
    Unlocked {
        files: Vec<Unlocked>,
        output: PageOutput,
    },
    Merge {
        files: Vec<Selected>,
        merge: Merge,
    },
    Versions(Joining),
}

/// A file after the request to take its password away.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Unlocked {
    pub file: Selected,
    /// The name of the open file in the storage area for imports.
    pub stored: Option<String>,
    pub problem: Option<Problem>,
}

/// Why there is no result for a file. The names are in the record of the task,
/// for the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Problem {
    NotAPdf,
    /// The operation takes a password away, and there is none.
    NoPassword,
    NeedsPassword,
    WrongPassword,
    /// qpdf cannot read it.
    Damaged,
    /// It is not in the media folder, or another file is at its place.
    FileMissing,
    NoSuchPage,
    NoPagesLeft,
}

impl Problem {
    /// There is nothing to do for this file, so it is no failure.
    fn is_harmless(self) -> bool {
        matches!(self, Self::NotAPdf | Self::NoPassword)
    }

    fn in_words(self) -> &'static str {
        match self {
            Self::NotAPdf => "it is not a PDF",
            Self::NoPassword => "it has no password",
            Self::NeedsPassword => "it needs a password",
            Self::WrongPassword => "the password is wrong",
            Self::Damaged => "the file is damaged",
            Self::FileMissing => "its file is missing on the server",
            Self::NoSuchPage => "there is no such page",
            Self::NoPagesLeft => "no pages would remain",
        }
    }

    /// The record of the task has only a name. So the log gets the details.
    pub fn of(document: i64, error: &FileError) -> Self {
        match error {
            FileError::NeedsPassword => Self::NeedsPassword,
            FileError::WrongPassword => Self::WrongPassword,
            FileError::NoSuchPage { .. } => Self::NoSuchPage,
            FileError::NoPagesLeft => Self::NoPagesLeft,
            _ => {
                tracing::warn!(document, "cannot change the pages of a document: {error}");
                Self::Damaged
            }
        }
    }
}

/// What an operation has made before anybody else sees it.
#[derive(Default)]
struct Results {
    files: Vec<NewFile>,
    /// The documents that go when their new ones are there.
    replaced: BTreeMap<usize, Group>,
    /// By the number of the document.
    problems: Vec<(i64, Problem)>,
    /// The documents whose bookmarks are not in the joined file.
    without_bookmarks: Vec<i64>,
    /// The imports can be there also after an error.
    are_handed_over: bool,
}

struct NewFile {
    file: MadeFile,
    name: String,
    becomes: Becomes,
    /// The group in `replaced`, and the place in it.
    part: Option<(usize, usize)>,
}

#[derive(Clone, Copy)]
enum Becomes {
    VersionOf {
        document: i64,
        current: i64,
    },
    /// A new document with the values of another one.
    Document {
        like: Option<i64>,
        is_merged: bool,
    },
}

impl Assignment {
    /// Nothing if the record belongs to another operation.
    pub fn of(task: &Task) -> Option<Self> {
        serde_json::from_str(task.private_input.as_deref()?).ok()
    }

    pub fn to_text(&self) -> String {
        serde_json::to_string(self).expect("it is JSON")
    }

    /// The names of the files in the storage area for imports that the text of
    /// a record needs.
    pub fn stored_files(text: &str) -> Vec<String> {
        let assignment: Result<Self, _> = serde_json::from_str(text);
        assignment.map_or_else(|_| Vec::new(), |assignment| assignment.waiting_files())
    }

    fn waiting_files(&self) -> Vec<String> {
        match &self.work {
            Work::Unlocked { files, .. } => {
                let files = files.iter();
                files.filter_map(|file| file.stored.clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    fn files(&self) -> Vec<Selected> {
        match &self.work {
            Work::Turn { files, .. } | Work::Merge { files, .. } => files.clone(),
            Work::Choose { file, .. }
            | Work::Split { file, .. }
            | Work::DeletePages { file, .. } => vec![*file],
            Work::Unlocked { files, .. } => files.iter().map(|file| file.file).collect(),
            Work::Versions(_) => Vec::new(),
        }
    }

    fn documents(&self) -> Vec<i64> {
        if let Work::Versions(joining) = &self.work {
            return joining.documents();
        }
        let documents: BTreeSet<_> = self.files().iter().map(|file| file.document).collect();
        documents.into_iter().collect()
    }

    /// What everybody sees who can see the task.
    pub fn public_values(&self) -> Map<String, Value> {
        let count = Value::from(match &self.work {
            Work::Versions(joining) => joining.documents().len(),
            _ => self.files().len(),
        });
        Map::from_iter([
            ("document_count".to_owned(), count),
            ("operation".to_owned(), self.operation.as_str().into()),
        ])
    }

    pub fn outcome(&self) -> Outcome {
        let values = self.public_values().into_iter();
        values.fold(Outcome::default(), |outcome, (name, value)| {
            outcome.with(&name, value)
        })
    }
}

/// Makes the new files and gives them to the import.
pub(crate) async fn run(
    imports: &Imports,
    task: &Running,
    assignment: &Assignment,
) -> Result<Outcome, Failure> {
    if let Work::Versions(joining) = &assignment.work {
        return join_versions(imports, task, assignment, joining).await;
    }
    let stop = Stop::new();
    let mut work = pin!(attempt(imports, task, assignment, &stop));
    tokio::select! {
        end = &mut work => return end,
        () = task.stopped() => stop.stop(),
    }
    work.await
}

async fn join_versions(
    imports: &Imports,
    task: &Running,
    assignment: &Assignment,
    joining: &Joining,
) -> Result<Outcome, Failure> {
    let (archive, operation) = (imports.archive(), &assignment.operation);
    let joined = patiently(archive, task, operation, || async {
        let stop = Stop::new();
        let mut lock = pin!(imports.wait_for_lock(&stop));
        let lock = tokio::select! {
            lock = &mut lock => lock,
            () = task.stopped() => {
                stop.stop();
                lock.await
            }
        };
        let _lock = match lock {
            Err(StorageError::LockTimeout { .. }) => return Err(End::Stopped),
            lock => lock?,
        };
        versions::attempt(archive, task, assignment, joining).await
    });
    match joined.await {
        Ok(()) => archive.ring(),
        // The answer to an earlier commit can be lost.
        Err(End::Lost) if has_succeeded(archive, task).await => {}
        Err(error) => return Err(explained(imports, assignment, error).await),
    }
    archive.follow_names_later();
    Ok(assignment.outcome())
}

async fn attempt(
    imports: &Imports,
    task: &Running,
    assignment: &Assignment,
    stop: &Stop,
) -> Result<Outcome, Failure> {
    let (archive, operation) = (imports.archive(), &assignment.operation);
    let chosen = patiently(archive, task, operation, || {
        current_files(imports, assignment)
    });
    let made = match chosen.await {
        Ok(chosen) => match make(imports, assignment, &chosen, stop).await {
            Ok(results) => Ok((chosen, results)),
            Err(MakeError::Failed(Error::NotFound)) => Err(Error::NotFound.into()),
            Err(error) => return Err(error.into_failure()),
        },
        Err(end) => Err(end),
    };
    let (chosen, results) = match made {
        Ok(made) => made,
        Err(end) => return Err(explained(imports, assignment, end).await),
    };
    for (document, problem) in &results.problems {
        let reason = problem.in_words();
        tracing::warn!(document, operation, "a document was left out: {reason}");
    }
    let (end, page_failures) = end_of(assignment, &results);
    let results = Mutex::new(results);
    let handed_over = patiently(archive, task, operation, || {
        hand_over(
            imports,
            task,
            assignment,
            (&chosen, &results),
            &end,
            page_failures.as_ref(),
        )
    });
    let handed_over = handed_over.await;
    let results = results.into_inner().unwrap_or_else(PoisonError::into_inner);
    match handed_over {
        Ok(()) => {}
        // The answer to an earlier commit can be lost.
        Err(End::Lost) if end.is_ok() && has_succeeded(archive, task).await => {}
        Err(error) => {
            // Otherwise the imports are perhaps there.
            if error.is_certain() || !results.are_handed_over {
                results.take_back();
            }
            return Err(explained(imports, assignment, error).await);
        }
    }
    for new in results.files {
        imports.keep(new.file).await;
    }
    archive.ring();
    archive.task_bell().ring();
    end
}

/// Finds the files of the selection, with the rights of this moment.
async fn current_files(imports: &Imports, assignment: &Assignment) -> Result<Vec<Chosen>, End> {
    let mut connection = imports.archive().database().connection().await?;
    let connection = &mut connection;
    let actor = Actor::of_user(connection, assignment.user).await?;
    let actor = actor.ok_or(End::NoAccount)?;
    source::require(
        connection,
        &actor,
        assignment.rights,
        &assignment.documents(),
    )
    .await?;
    let files = assignment.files();
    let mut chosen = vec![None; files.len()];
    // All files of an operation have the same mode.
    for mode in [SourceMode::LatestVersion, SourceMode::ExplicitSelection] {
        let is_of_mode =
            |file: &&Selected| file.file.is_some() == (mode == SourceMode::ExplicitSelection);
        let numbers: Vec<_> = files
            .iter()
            .filter(is_of_mode)
            .map(|file| file.file.unwrap_or(file.document))
            .collect();
        if numbers.is_empty() {
            continue;
        }
        let found = source::choose(connection, &actor, &numbers, mode).await?;
        let places = files.iter().zip(&mut chosen);
        let places = places.filter(|(file, _)| is_of_mode(file));
        for ((file, place), found) in places.zip(found) {
            *place = Some(Chosen {
                number: file.number,
                newest: file.newest.unwrap_or(found.newest),
                ..found
            });
        }
    }
    Ok(chosen.into_iter().flatten().collect())
}

pub(super) enum MakeError {
    Stopped,
    Failed(Error),
}

impl MakeError {
    fn into_failure(self) -> Failure {
        let error = match self {
            Self::Stopped => return stopped(),
            Self::Failed(error) => error,
        };
        tracing::error!("cannot change the pages of documents: {}", reasons(&error));
        let reason = match error {
            error if error.is_disk_full() => "The server has no space left for the new files.",
            _ => "The log of the server has the reason.",
        };
        Failure::new("ProcessingError", format!("Nothing was changed. {reason}"))
    }
}

impl From<Error> for MakeError {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

impl From<ProcessingError> for MakeError {
    fn from(error: ProcessingError) -> Self {
        match error {
            ProcessingError::Canceled => Self::Stopped,
            error => Self::Failed(Error::Processing(error)),
        }
    }
}

/// Makes all new files. Nobody sees them yet.
async fn make(
    imports: &Imports,
    assignment: &Assignment,
    chosen: &[Chosen],
    stop: &Stop,
) -> Result<Results, MakeError> {
    let mut results = Results::default();
    match &assignment.work {
        Work::Turn { degrees: 0, .. } => {}
        Work::Turn { degrees, .. } => {
            for chosen in chosen {
                let (processing, degrees, stop) = (imports.clone(), *degrees, stop.clone());
                let turned = imports.with_pdf((chosen.document, chosen.file), move |path| {
                    processing.processing().turn_pages(path, degrees, &stop)
                });
                let file = match turned.await? {
                    Ok(file) => file,
                    Err(problem) => {
                        results.problems.push((chosen.document, problem));
                        continue;
                    }
                };
                results.files.push(NewFile {
                    file: MadeFile::New(imports.take_in(file).await?),
                    name: format!("{}_rotated.pdf", chosen.document),
                    becomes: Becomes::VersionOf {
                        document: chosen.document,
                        current: chosen.newest,
                    },
                    part: None,
                });
            }
        }
        Work::Choose {
            results: new,
            output,
            ..
        } => {
            // There is exactly one.
            for chosen in chosen {
                let pages = new.iter().map(|pages| {
                    Pages::Choices(
                        pages
                            .iter()
                            .map(|&(page, turn)| PageChoice { page, turn })
                            .collect(),
                    )
                });
                choose_pages(imports, chosen, pages, *output, stop, &mut results).await?;
            }
        }
        Work::Split {
            parts,
            deletes_originals,
            ..
        } => {
            let output = PageOutput {
                is_version: false,
                has_metadata: true,
                deletes_original: *deletes_originals,
            };
            for chosen in chosen {
                let pages = parts.iter().map(|&(first, last)| Pages::Range(first, last));
                choose_pages(imports, chosen, pages, output, stop, &mut results).await?;
            }
        }
        Work::DeletePages { pages, .. } if pages.is_empty() => {}
        Work::DeletePages { pages, .. } => {
            let output = PageOutput {
                is_version: true,
                has_metadata: false,
                deletes_original: false,
            };
            for chosen in chosen {
                let new = std::iter::once(Pages::Except(pages.clone()));
                choose_pages(imports, chosen, new, output, stop, &mut results).await?;
            }
        }
        Work::Unlocked { files, output } => {
            for (file, chosen) in files.iter().zip(chosen) {
                let document = file.file.document;
                if let Some(problem) = file.problem {
                    results.problems.push((document, problem));
                }
                if let Some(name) = &file.stored {
                    let name = MadeFile::Waiting(name.clone());
                    let new = vec![(name, format!("{document}_unprotected.pdf"))];
                    results.add(chosen, new, *output);
                }
            }
        }
        Work::Merge { merge, .. } => {
            join(imports, chosen, merge, stop, &mut results).await?;
        }
        // It makes no files.
        Work::Versions(_) => {}
    }
    Ok(results)
}

enum Pages {
    Choices(Vec<PageChoice>),
    Range(u32, u32),
    Except(Vec<u32>),
}

async fn choose_pages(
    imports: &Imports,
    chosen: &Chosen,
    new: impl ExactSizeIterator<Item = Pages>,
    output: PageOutput,
    stop: &Stop,
    results: &mut Results,
) -> Result<(), MakeError> {
    let document = chosen.document;
    let mut files = Vec::with_capacity(new.len());
    for (index, pages) in new.enumerate() {
        let (processing, stop) = (imports.clone(), stop.clone());
        let chosen = imports.with_pdf((document, chosen.file), move |path| {
            let engine = processing.processing();
            match &pages {
                Pages::Choices(pages) => engine.choose_pages(path, pages, &stop),
                Pages::Range(first, last) => engine.page_range(path, *first, *last, &stop),
                Pages::Except(pages) => engine.without_pages(path, pages, &stop),
            }
        });
        let file = match chosen.await? {
            Ok(file) => file,
            Err(problem) => {
                // Either all new files, or none.
                results.problems.push((document, problem));
                return Ok(());
            }
        };
        let name = match output.is_version {
            true => format!("{document}_edited.pdf"),
            false => format!("{document}_edit_{}.pdf", index + 1),
        };
        files.push((MadeFile::New(imports.take_in(file).await?), name));
    }
    results.add(chosen, files, output);
    Ok(())
}

async fn join(
    imports: &Imports,
    chosen: &[Chosen],
    merge: &Merge,
    stop: &Stop,
    results: &mut Results,
) -> Result<(), MakeError> {
    let wanted: Vec<_> = chosen
        .iter()
        .map(|chosen| Wanted {
            document: chosen.document,
            file: chosen.file,
            archive_too: merge.takes_archive_files,
        })
        .collect();
    let (processing, stop) = (imports.clone(), stop.clone());
    let merged = imports.with_pdfs(&wanted, move |paths| {
        let there: Vec<_> = paths.iter().flatten().cloned().collect();
        let merged = processing.processing().merge(&there, &stop)?;
        Ok((merged, paths))
    });
    let (merged, paths) = merged.await?;
    let mut sources = Vec::new();
    for (chosen, path) in chosen.iter().zip(paths) {
        match path {
            Ok(_) => sources.push(chosen),
            Err(problem) => results.problems.push((chosen.document, problem)),
        }
    }
    for (index, error) in &merged.left_out {
        let document = sources[*index].document;
        results
            .problems
            .push((document, Problem::of(document, error)));
    }
    let without = merged.without_bookmarks.iter();
    results.without_bookmarks = without.map(|index| sources[*index].document).collect();
    let Some(file) = merged.file else {
        return Ok(());
    };
    let is_used = |index: &usize| !merged.left_out.iter().any(|(left, _)| left == index);
    let used: Vec<_> = (0..sources.len()).filter(is_used).collect();
    let numbers = used.iter().map(|index| sources[*index].number);
    let name = merged_name(&numbers.collect::<Vec<_>>());
    if merge.deletes_originals {
        let mut old: Vec<_> = used.iter().map(|index| Old::of(sources[*index])).collect();
        // The number of this one counts first.
        old.sort_by_key(|old| Some(old.document) != merge.metadata_from);
        let mut known = BTreeSet::new();
        old.retain(|old| known.insert(old.document));
        results.replaced.insert(0, Group::new(1, old));
    }
    results.files.push(NewFile {
        file: MadeFile::New(imports.take_in(file).await?),
        name,
        becomes: Becomes::Document {
            like: merge.metadata_from,
            is_merged: true,
        },
        part: merge.deletes_originals.then_some((0, 0)),
    });
    Ok(())
}

impl Results {
    /// Nobody gets the new files.
    fn take_back(self) {
        for new in self.files {
            new.file.take_back();
        }
    }

    /// The new files of one document.
    fn add(&mut self, source: &Chosen, files: Vec<(MadeFile, String)>, output: PageOutput) {
        let document = source.document;
        let is_replaced = output.deletes_original && !output.is_version;
        let group = self.replaced.len();
        if is_replaced {
            let new = Group::new(files.len(), vec![Old::of(source)]);
            self.replaced.insert(group, new);
        }
        for (index, (file, name)) in files.into_iter().enumerate() {
            self.files.push(NewFile {
                file,
                name,
                becomes: match output.is_version {
                    true => Becomes::VersionOf {
                        document,
                        current: source.newest,
                    },
                    false => Becomes::Document {
                        like: output.has_metadata.then_some(document),
                        is_merged: false,
                    },
                },
                part: is_replaced.then_some((group, index)),
            });
        }
    }
}

/// Adds the imports and writes the end of the operation, in one transaction.
async fn hand_over(
    imports: &Imports,
    task: &Running,
    assignment: &Assignment,
    (chosen, results): (&[Chosen], &Mutex<Results>),
    end: &Result<Outcome, Failure>,
    page_failures: Option<&crate::PageFailures>,
) -> Result<(), End> {
    let mut transaction = imports.archive().database().begin().await?;
    if !task.is_ours(&mut transaction).await? {
        return Err(End::Lost);
    }
    let results = || results.lock().unwrap_or_else(PoisonError::into_inner);
    // An earlier attempt would have ended the task too.
    results().are_handed_over = false;
    let actor = Actor::of_user(&mut transaction, assignment.user).await?;
    let actor = actor.ok_or(End::NoAccount)?;
    let rights = assignment.rights;
    source::require(&mut transaction, &actor, rights, &assignment.documents()).await?;
    source::require_files(&mut transaction, chosen).await?;

    let (new, settlement) = {
        let results = results();
        let groups = &results.replaced;
        let part = |part: Option<(usize, usize)>| {
            let (group, index) = part?;
            groups.get(&group)?.parts(task.id, group).nth(index)
        };
        let new = results.files.iter().map(|new| {
            let made = (new.file.name().to_owned(), new.name.clone());
            (made, new.becomes, part(new.part))
        });
        let new: Vec<_> = new.collect();
        let groups = groups.clone();
        let (user, address) = (assignment.user, assignment.address);
        (new, Settlement::new(user, address, rights, groups))
    };
    // Several operations of one user can have waited at the same time, and each
    // of them was small enough at its request.
    check_waiting(&mut transaction, Some(assignment.user), new.len()).await?;
    for (index, ((stored, name), becomes, part)) in new.into_iter().enumerate() {
        let (target, version_before_edit) = match becomes {
            Becomes::VersionOf { document, current } => (
                ImportTarget::Version {
                    document,
                    label: None,
                },
                Some(current),
            ),
            Becomes::Document { like, is_merged } => {
                let mut values = match like {
                    Some(document) => values_like(&mut transaction, &actor, document).await?,
                    None => ImportValues::default(),
                };
                values.owner_id = Some(assignment.user);
                if is_merged {
                    values.title = values.title.map(|title| with_suffix(&title, MERGED));
                } else if matches!(assignment.work, Work::Split { .. }) {
                    let suffix = format!(" (split {})", index + 1);
                    values.title = values.title.map(|title| with_suffix(&title, &suffix));
                }
                (values.into(), None)
            }
        };
        let made = Made {
            stored: &stored,
            name: &name,
            media_type: PDF,
            sender: assignment.user,
            trigger: task.trigger_source,
            version_before_edit,
            part,
        };
        made.add(&mut transaction, &target).await?;
    }
    let (written, message_end) = match end {
        Ok(outcome) => (
            task.succeed(&mut transaction, outcome).await,
            BulkEnd::Success,
        ),
        Err(failure) => (
            task.fail(&mut transaction, failure).await,
            BulkEnd::Failure(failure.message().into()),
        ),
    };
    match written {
        Ok(()) => {}
        Err(depaper_tasks::Error::Lost) => return Err(End::Lost),
        Err(depaper_tasks::Error::Database(error)) => return Err(error.into()),
    }
    settlement.write(&mut transaction, task.id).await?;
    let mut event = message(task, assignment.user, &assignment.operation, message_end);
    if let crate::live::Event::BulkOperation { operation, .. } = &mut event {
        operation.page_failures = page_failures.cloned();
    }
    event.write(&mut transaction).await?;
    {
        let mut results = results();
        // From here on, the imports can be there also after an error.
        for new in &mut results.files {
            new.file.leave();
        }
        results.are_handed_over = true;
    }
    Ok(transaction.commit().await?)
}

/// The name of the joined file has the numbers of the documents. The name of a
/// long list ends in the middle.
fn merged_name(numbers: &[i64]) -> String {
    let numbers: String = numbers.iter().map(|number| format!("{number}_")).collect();
    clean_name(&format!("{numbers}merged.pdf"))
}

/// The title of a joined document, with room for its end.
fn with_suffix(title: &str, suffix: &str) -> String {
    let room = LONGEST_TITLE - suffix.chars().count();
    title.chars().take(room).collect::<String>() + suffix
}

/// The end of the record. The files that are in order are changed also if
/// another one is a failure.
fn end_of(
    assignment: &Assignment,
    results: &Results,
) -> (Result<Outcome, Failure>, Option<crate::PageFailures>) {
    let is_merge = matches!(assignment.work, Work::Merge { .. });
    let (skipped, failed): (Vec<_>, Vec<_>) = results
        .problems
        .iter()
        .partition(|(_, problem)| is_merge || problem.is_harmless());
    let mut notes = Vec::new();
    let failures = failed
        .iter()
        .map(|(document, problem)| json!({ "document_id": document, "reason": problem }));
    // The live connection also serves the sender without access to the
    // task list. Keep the same limit as the sentence it already carries.
    let live = (!failed.is_empty()).then(|| crate::PageFailures {
        failed: failures.clone().take(MOST_NAMED).collect(),
        more: failed.len().saturating_sub(MOST_NAMED),
        partial: !results.files.is_empty(),
    });
    notes.push(("failed", failures.collect::<Value>()));
    if !skipped.is_empty() {
        let skipped = skipped
            .iter()
            .map(|(document, problem)| json!({ "document_id": document, "reason": problem }));
        notes.push(("left_out", skipped.collect::<Value>()));
    }
    if !results.without_bookmarks.is_empty() {
        notes.push(("without_bookmarks", json!(results.without_bookmarks)));
    }
    if failed.is_empty() {
        let notes = notes.into_iter();
        let outcome = notes.fold(assignment.outcome(), |outcome, (name, value)| {
            outcome.with(name, value)
        });
        return (Ok(outcome), None);
    }
    let named = failed.iter().take(MOST_NAMED);
    let named: Vec<_> = named
        .map(|(document, problem)| format!("{document} ({})", problem.in_words()))
        .collect();
    let mut named = named.join(", ");
    if failed.len() > MOST_NAMED {
        named += &format!(" and {} more", failed.len() - MOST_NAMED);
    }
    let start = match results.files.is_empty() {
        true => "Nothing was changed.",
        false => "Only a part of the documents was changed.",
    };
    let message = format!("{start} Depaper could not do this for: {named}.");
    let failure = Failure::new("ProcessingError", message);
    let notes = notes.into_iter();
    let failure = notes.fold(failure, |failure, (name, value)| failure.with(name, value));
    (Err(failure), live)
}

#[test]
fn only_the_message_has_a_limit_for_the_number_of_failures() {
    let files = (1..=23)
        .map(|id| Selected {
            number: id,
            document: id,
            file: None,
            newest: None,
        })
        .collect();
    let assignment = Assignment {
        user: 1,
        address: None,
        operation: "rotate".to_owned(),
        rights: Rights::for_edit(&super::PageEdit::Turn { degrees: 90 }),
        work: Work::Turn { degrees: 90, files },
    };
    let results = Results {
        problems: (1..=23).map(|id| (id, Problem::Damaged)).collect(),
        ..Default::default()
    };
    let (end, live) = end_of(&assignment, &results);
    let live = live.unwrap();
    assert!(!live.partial);
    assert_eq!(live.failed.len(), 20);
    assert_eq!(live.more, 3);
    assert!(end.unwrap_err().message().ends_with("and 3 more."));
}

fn stopped() -> Failure {
    Failure::new("Stopped", "The operation was stopped.")
}

/// The words for the user after an operation that did not happen.
async fn explained(imports: &Imports, assignment: &Assignment, end: End) -> Failure {
    let error = match end {
        End::NoAccount => {
            return Failure::new(
                "PermissionDenied",
                "Nothing was changed. The user who started this has no active account anymore.",
            );
        }
        End::Lost | End::Stopped => return stopped(),
        End::Failed(error) => error,
    };
    let words = match error {
        Error::TooManyImports => {
            let reason = Language::english().plain_text(&Text::TooManyImports);
            return Failure::new("TooManyImports", format!("Nothing was changed. {reason}"));
        }
        Error::NotFound | Error::Forbidden(_) => {
            "A document or a version is gone, or your rights have changed.".to_owned()
        }
        Error::Invalid(problems) => {
            let english = Language::english();
            let texts = problems.into_iter();
            let texts: Vec<_> = texts
                .map(|problem| english.plain_text(&problem.message))
                .collect();
            texts.join(" ")
        }
        error => {
            tracing::error!("cannot change the pages of documents: {}", reasons(&error));
            return of_database(&error);
        }
    };
    let documents = assignment.documents().into_iter().collect();
    let needed = [(assignment.rights.access(), documents)];
    let sentences = refused(imports.archive(), assignment.user, needed).await;
    let words = match sentences {
        Ok(sentences) if !sentences.is_empty() => sentences.join(" "),
        _ => words,
    };
    Failure::new("PermissionDenied", format!("Nothing was changed. {words}"))
}

/// The words when the queue ends the task. All imports of an operation begin in
/// one transaction, so nothing of it is there.
pub(crate) fn explain(task: &Task, assignment: &Assignment, cause: Cause) -> Failure {
    let more = match assignment.work {
        Work::Unlocked { .. } => " Send the password again.",
        _ => "",
    };
    let message = format!("{} Nothing was changed.{more}", cause.message(task));
    Failure::new(cause.error_type(), message)
}

/// What follows from a failure, in the transaction with its end: the message
/// for the user, and the note about files that nobody needs.
pub(crate) async fn failed(
    connection: &mut depaper_database::Connection,
    task: &Task,
    assignment: &Assignment,
    words: &str,
) -> Result<(), depaper_database::Error> {
    // The imports begin in the transaction with the end of the operation. This is
    // another end, so nobody else has the open copies of files with a password.
    let files = assignment.waiting_files();
    if !files.is_empty() {
        write_unneeded(connection, task.id, &files).await?;
    }
    let end = BulkEnd::Failure(words.into());
    let event = message(task, assignment.user, &assignment.operation, end);
    event.write(connection).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_joined_file_has_a_limit() {
        assert_eq!(merged_name(&[7, 12]), "7_12_merged.pdf");
        let numbers: Vec<_> = (1..=2000).collect();
        let name = merged_name(&numbers);
        assert_eq!(name.len(), 255);
        assert!(
            name.starts_with("1_2_3_") && name.ends_with(".pdf"),
            "{name}"
        );
    }
}
