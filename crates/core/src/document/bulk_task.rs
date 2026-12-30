//! An operation for many documents as a task. The request checks everything and
//! writes the task, and the queue does the work later, with the rights of that
//! moment.

use std::collections::BTreeSet;
use std::net::IpAddr;

use depaper_database::{Connection, Meaning};
use depaper_tasks::{
    Cause, Failure, Kind as TaskKind, NewTask, Outcome, Running, Task, Trigger, add, add_all,
};
use depaper_texts::Language;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::bulk::{self, BulkInput};
use super::custom_field::{Linked, read_fields};
use super::{DocumentSelection, move_into_trash};
use crate::access::not_allowed;
use crate::label::lock_these;
use crate::live::Event;
use crate::object::repeated;
use crate::ocr_template::{ReadZones, check_choice};
use crate::persistence::{GaveUp, Tries, persist};
use crate::workflow::run::ByHand;
use crate::{
    Access, Actor, Archive, BulkEnd, BulkOperation, Error, Imports, Kind, Right, reasons, renewal,
};

/// The work is one transaction, and a refusal is about the documents or the
/// rights. So a second try has the same answer.
pub(crate) const TRIES: Tries = Tries {
    refusals: 1,
    conflicts: 50,
};

/// How many documents a failure names.
const MOST_NAMED: usize = 20;

/// An operation on many documents, as a user asks for it.
#[derive(Clone, Debug)]
pub struct BulkEdit {
    /// The name in the API. The record of the task has it, and the message at
    /// the end.
    pub method: &'static str,
    pub action: BulkAction,
    pub trigger: Trigger,
}

/// What happens to each of the documents.
#[derive(Clone, Debug)]
pub enum BulkAction {
    Change(Box<BulkInput>),
    /// All of them go to the trash.
    Delete,
    /// Each of them gets a task of its own, which reads it again.
    ReadAgain,
    /// Ask for the configured OCR service when reading each document.
    ReadRemotely,
    /// Read zones on the selected version of one document or on the latest
    /// version of every document in a selection.
    ReadZones {
        template: Option<i64>,
        version: Option<i64>,
    },
    /// One workflow runs for each of them.
    RunWorkflow {
        workflow: i64,
        /// Whether only the documents count that fit a trigger for runs by hand.
        uses_filters: bool,
    },
}

/// The same in the record of a task. An older version has only written changes, so
/// a record without this is one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    #[default]
    Change,
    Delete,
    ReadAgain,
    ReadRemotely,
    RunWorkflow(ByHand),
    ReadZones(ReadZones),
}

impl Action {
    fn is_change(&self) -> bool {
        *self == Self::Change
    }

    /// The right that the user needs for each document. For a deletion, the one to
    /// change documents is not enough, and the one to delete them neither.
    fn access(self, input: &BulkInput) -> Access {
        match self {
            Self::Change => input.access(),
            Self::Delete => Access::Delete,
            Self::ReadAgain | Self::ReadRemotely | Self::ReadZones(_) => Access::Change,
            Self::RunWorkflow(_) => Access::Share,
        }
    }

    fn kind(self) -> TaskKind {
        match self {
            Self::Change
            | Self::ReadAgain
            | Self::ReadRemotely
            | Self::RunWorkflow(_)
            | Self::ReadZones(_) => TaskKind::BulkUpdate,
            Self::Delete => TaskKind::BulkDelete,
        }
    }
}

/// What the queue needs for the work. It is the part of the record that no
/// client sees. A field that this version does not know is an error, because
/// the work would be another one without it.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    /// The owner of the record can change when somebody deletes the account.
    user: i64,
    /// For the history.
    address: Option<IpAddr>,
    method: String,
    /// The selection is fixed when the request arrives. A document that passes
    /// the filters later is not a part of it.
    documents: Vec<i64>,
    #[serde(default, skip_serializing_if = "Action::is_change")]
    action: Action,
    input: BulkInput,
}

/// What one try did.
enum Attempt {
    Done,
    /// The user cannot sign in anymore.
    NoAccount,
    /// The record has its end already.
    Lost,
}

impl Archive {
    /// Adds the operation to the queue, and returns the number of its task. It
    /// refuses what cannot work: the documents, the rights and the input are
    /// checked here and once more before the change.
    pub async fn start_bulk_edit(
        &self,
        actor: &Actor,
        selection: &DocumentSelection,
        edit: &BulkEdit,
    ) -> Result<String, Error> {
        actor.require(Right::To(crate::Action::Change, Kind::Document))?;
        let user = actor.user_id().ok_or_else(not_allowed)?;
        let (action, input) = match &edit.action {
            BulkAction::Change(input) => (Action::Change, BulkInput::clone(input)),
            BulkAction::Delete => (Action::Delete, BulkInput::default()),
            BulkAction::ReadAgain => (Action::ReadAgain, BulkInput::default()),
            BulkAction::ReadRemotely => (Action::ReadRemotely, BulkInput::default()),
            BulkAction::ReadZones { template, version } => (
                Action::ReadZones(ReadZones {
                    template: *template,
                    version: *version,
                }),
                BulkInput::default(),
            ),
            BulkAction::RunWorkflow {
                workflow,
                uses_filters,
            } => {
                let by_hand = ByHand {
                    workflow: *workflow,
                    uses_filters: *uses_filters,
                };
                (Action::RunWorkflow(by_hand), BulkInput::default())
            }
        };
        let linked = bulk::linked_in(&input);
        let documents = {
            let (actor, selection, input) = (actor.clone(), selection.clone(), input.clone());
            self.read(selection.is_slow(), move |mut connection| async move {
                let connection = &mut connection;
                let documents = selection.ids(connection, &actor).await?;
                match action {
                    Action::Change => {
                        bulk::check_all(connection, &actor, &documents, &input, &linked).await?;
                    }
                    Action::RunWorkflow(by_hand) => {
                        by_hand.check(connection, &actor, &documents).await?;
                    }
                    Action::ReadZones(run) => {
                        actor
                            .require_all(connection, Access::Change, Kind::Document, &documents)
                            .await?;
                        check_choice(connection, &actor, run.template).await?;
                    }
                    Action::Delete | Action::ReadAgain | Action::ReadRemotely => {
                        let access = action.access(&input);
                        let kind = Kind::Document;
                        actor
                            .require_all(connection, access, kind, &documents)
                            .await?;
                    }
                }
                if matches!(action, Action::ReadZones(_) | Action::RunWorkflow(_)) {
                    // These jobs commit one document at a time. Even if every
                    // one fails, the last write must still fit. A signed ID,
                    // the longest code (workflow_failed) and JSON take at most
                    // 64 bytes per item. Allow 8 KiB for the statement, the
                    // bounded message and its copy for search.
                    let bytes = documents.len().saturating_mul(64).saturating_add(8192);
                    connection.check_write_size(bytes).await?;
                }
                Ok(documents)
            })
            .await?
        };
        let public_input = public_values(edit.method, documents.len());
        let assignment = Assignment {
            user,
            address: actor.address(),
            method: edit.method.into(),
            documents,
            action,
            input,
        };
        let task = NewTask {
            kind: action.kind(),
            trigger: edit.trigger,
            owner: Some(user),
            input: public_input,
            private_input: Some(serde_json::to_string(&assignment).expect("it is JSON")),
        };
        let added = repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let added = add(&mut transaction, &task).await?;
            transaction.commit().await?;
            Ok::<_, Error>(added)
        });
        let added = added.await?;
        self.task_bell().ring();
        Ok(added.task_id)
    }
}

/// What everybody sees who can see the task.
fn public_values(method: &str, documents: usize) -> Map<String, Value> {
    let count = Value::from(documents);
    let values = [("document_count", count), ("operation", method.into())];
    values
        .map(|(name, value)| (name.into(), value))
        .into_iter()
        .collect()
}

fn assignment(task: &Task) -> Option<Assignment> {
    serde_json::from_str(task.private_input.as_deref()?).ok()
}

/// Does the work of a task, or nothing of it. The change and the end of the
/// record are one transaction, so the work cannot happen twice.
///
/// A workflow or an OCR task writes one document at a time. Drawing a page
/// and running a regular expression must not hold locks on other documents.
pub(crate) async fn run(imports: &Imports, task: &Running) -> Result<Outcome, Failure> {
    let archive = imports.archive();
    let Some(assignment) = assignment(task) else {
        return Err(Failure::new(
            "InvalidInput",
            "Nothing was changed. This version of Depaper cannot read the task, perhaps because \
             another version has written it. Start the operation again.",
        ));
    };
    if matches!(
        assignment.action,
        Action::RunWorkflow(_) | Action::ReadZones(_)
    ) {
        return run_each(imports, task, &assignment).await;
    }
    let linked = bulk::linked_in(&assignment.input);
    let method = &assignment.method;
    let attempt = || attempt(archive, task, &assignment, &linked);
    let failure = match persist(archive, task, method, TRIES, attempt).await {
        Ok(Attempt::Done) => {
            archive.ring();
            archive.follow_names_later();
            // A new reading is a task of its own.
            archive.task_bell().ring();
            return Ok(outcome(&assignment));
        }
        // The answer to an earlier commit can be lost.
        Ok(Attempt::Lost) if has_succeeded(archive, task).await => {
            archive.follow_names_later();
            return Ok(outcome(&assignment));
        }
        Ok(Attempt::Lost) | Err(GaveUp::Stopped) => {
            Failure::new("Stopped", "The operation was stopped.")
        }
        Ok(Attempt::NoAccount) => Failure::new(
            "PermissionDenied",
            "Nothing was changed. The user who started this has no active account anymore.",
        ),
        Err(GaveUp::Failed(error)) => explained(archive, &assignment, &linked, error).await,
    };
    Err(failure)
}

async fn run_each(
    imports: &Imports,
    task: &Running,
    assignment: &Assignment,
) -> Result<Outcome, Failure> {
    let archive = imports.archive();
    let documents = BTreeSet::from_iter(assignment.documents.iter().copied());
    let documents: Vec<_> = documents.into_iter().collect();
    let numbers = match assignment.action {
        Action::RunWorkflow(by_hand) => {
            by_hand
                .run(imports, task, assignment.user, &documents)
                .await?
        }
        Action::ReadZones(run) => {
            run.run(
                imports,
                task,
                assignment.user,
                assignment.address,
                &documents,
            )
            .await?
        }
        _ => unreachable!("only a workflow or OCR runs one document at a time"),
    };
    let numbers = public_values(&assignment.method, assignment.documents.len())
        .into_iter()
        .fold(numbers, |outcome, (name, value)| outcome.with(&name, value));
    let end = || async {
        let mut transaction = archive.database().begin().await?;
        let success = BulkEnd::Success;
        message(task, assignment.user, &assignment.method, success)
            .write(&mut transaction)
            .await?;
        match task.succeed(&mut transaction, &numbers).await {
            Ok(()) => Ok(transaction.commit().await?),
            // The answer to an earlier commit can be lost, or the time is over.
            Err(depaper_tasks::Error::Lost) => Ok(()),
            Err(depaper_tasks::Error::Database(error)) => Err(error.into()),
        }
    };
    match persist(archive, task, &assignment.method, TRIES, end).await {
        Ok(()) => {
            archive.ring();
            Ok(numbers)
        }
        Err(_) => Err(Failure::new("Stopped", "The run was stopped at its end.")),
    }
}

fn outcome(assignment: &Assignment) -> Outcome {
    let values = public_values(&assignment.method, assignment.documents.len());
    values
        .into_iter()
        .fold(Outcome::default(), |outcome, (name, value)| {
            outcome.with(&name, value)
        })
}

async fn attempt(
    archive: &Archive,
    task: &Running,
    assignment: &Assignment,
    linked: &Linked,
) -> Result<Attempt, Error> {
    let mut transaction = archive.database().begin().await?;
    if !task.is_ours(&mut transaction).await? {
        return Ok(Attempt::Lost);
    }
    let Some(actor) = Actor::of_user(&mut transaction, assignment.user).await? else {
        return Ok(Attempt::NoAccount);
    };
    let actor = actor.at(assignment.address);
    let mut change = archive.change(&mut transaction, &actor);
    let Assignment {
        documents,
        action,
        input,
        ..
    } = assignment;
    match action {
        Action::Change => bulk::change_all(&mut change, documents, input, linked).await?,
        Action::RunWorkflow(_) | Action::ReadZones(_) => unreachable!("it is not one transaction"),
        Action::Delete | Action::ReadAgain | Action::ReadRemotely => {
            let connection = &mut *change.connection;
            lock_these(connection, documents).await?;
            let access = action.access(input);
            let kind = Kind::Document;
            actor
                .require_all(connection, access, kind, documents)
                .await?;
            if *action == Action::Delete {
                move_into_trash(connection, documents).await?;
            } else {
                let remote = *action == Action::ReadRemotely;
                read_again(
                    connection,
                    documents,
                    assignment.user,
                    &task.task_id,
                    remote,
                )
                .await?;
            }
        }
    }
    message(task, assignment.user, &assignment.method, BulkEnd::Success)
        .write(&mut transaction)
        .await?;
    match task.succeed(&mut transaction, &outcome(assignment)).await {
        Ok(()) => {
            transaction.commit().await?;
            Ok(Attempt::Done)
        }
        Err(depaper_tasks::Error::Lost) => Ok(Attempt::Lost),
        Err(depaper_tasks::Error::Database(error)) => Err(error.into()),
    }
}

/// Adds a task for each document, the oldest one first. They come together with the end
/// of this one, so a stop loses none of them.
async fn read_again(
    connection: &mut Connection,
    documents: &[i64],
    user: i64,
    parent: &str,
    remote_ocr: bool,
) -> Result<(), Error> {
    let documents = BTreeSet::from_iter(documents.iter().copied());
    let tasks: Vec<_> = documents
        .into_iter()
        .map(|document| renewal::new_task(document, user, parent, remote_ocr))
        .collect();
    Ok(add_all(connection, &tasks).await?)
}

pub(crate) async fn has_succeeded(archive: &Archive, task: &Running) -> bool {
    let answer = async {
        let mut connection = archive.database().connection().await?;
        task.has_succeeded(&mut connection).await
    };
    answer.await.unwrap_or_default()
}

/// Only the user who started the operation gets it.
pub(crate) fn message(task: &Task, user: i64, method: &str, end: BulkEnd) -> Event {
    Event::BulkOperation {
        user,
        operation: BulkOperation {
            task_id: task.task_id.clone(),
            method: method.into(),
            end,
            page_failures: None,
        },
    }
}

/// A run that saves each document can have committed earlier changes.
pub(crate) fn explain(task: &Task, cause: Cause) -> Failure {
    let detail = match assignment(task).map(|job| job.action) {
        Some(Action::RunWorkflow(_)) => {
            "The workflow may have already changed some documents. Check them before starting it again."
        }
        Some(Action::ReadZones(_)) => {
            "OCR may have already changed some documents. Check them before starting it again."
        }
        _ => "Nothing was changed.",
    };
    let message = format!("{} {detail}", cause.message(task));
    Failure::new(cause.error_type(), message)
}

/// Tells the user that the task has failed, in the transaction with its end.
pub(crate) async fn failed(
    connection: &mut Connection,
    task: &Task,
    words: &str,
) -> Result<(), depaper_database::Error> {
    // Nobody knows whom to tell without it. The record has the failure.
    let Some(assignment) = assignment(task) else {
        return Ok(());
    };
    let end = BulkEnd::Failure(words.into());
    let event = message(task, assignment.user, &assignment.method, end);
    event.write(connection).await
}

/// The words for the user after a change that did not happen.
async fn explained(
    archive: &Archive,
    assignment: &Assignment,
    linked: &Linked,
    error: Error,
) -> Failure {
    match error {
        Error::ChangedMeanwhile if assignment.input.expected_removed_tags.is_some() => {
            Failure::new(
                "ChangedMeanwhile",
                "Nothing was changed. The edit would remove another tag. Check the tags and try again.",
            )
        }
        Error::NotFound | Error::Forbidden(_) => {
            let sentences = match refused_edit(archive, assignment, linked).await {
                Ok(sentences) if !sentences.is_empty() => sentences.join(" "),
                _ => "Your rights for these documents have changed.".into(),
            };
            let message = format!("Nothing was changed. {sentences}");
            Failure::new("PermissionDenied", message)
        }
        Error::Invalid(problems) => {
            let english = Language::english();
            let texts = problems.into_iter();
            let texts: Vec<_> = texts
                .map(|problem| english.plain_text(&problem.message))
                .collect();
            let message = format!("Nothing was changed. {}", texts.join(" "));
            Failure::new("InvalidInput", message)
        }
        error => {
            tracing::error!("cannot change many documents: {}", reasons(&error));
            of_database(&error)
        }
    }
}

/// The words when the database is the reason.
pub(crate) fn of_database(error: &Error) -> Failure {
    let reason = match error.meaning() {
        Meaning::TooLarge { bytes, limit } => format!(
            "The new values are too long for MariaDB. Its setting max_allowed_packet is {limit} \
             bytes, and this change needs about {bytes}."
        ),
        Meaning::Cut => "The database closes the connection at this change. The log of the \
                         server has the reason."
            .into(),
        _ if error.is_disk_full() => "The server has no space left for this change.".into(),
        _ => "The log of the server has the reason.".into(),
    };
    Failure::new("DatabaseError", format!("Nothing was changed. {reason}"))
}

async fn refused_edit(
    archive: &Archive,
    assignment: &Assignment,
    linked: &Linked,
) -> Result<Vec<String>, Error> {
    let Assignment {
        user,
        documents,
        action,
        input,
        ..
    } = assignment;
    let new = input.add_custom_fields.iter().map(|(field, _)| *field);
    let new: Vec<_> = new.collect();
    let linked = {
        let mut connection = archive.database().connection().await?;
        linked.by(&read_fields(&mut connection, &new).await?)
    };
    let documents = documents.iter().copied().collect();
    let needed = [(action.access(input), documents), (Access::Change, linked)];
    refused(archive, *user, needed).await
}

/// Names the documents that the user cannot change anymore, each with the right
/// that the work needs. A document that is gone and one that the user cannot see
/// are the same for them.
pub(crate) async fn refused(
    archive: &Archive,
    user: i64,
    needed: impl IntoIterator<Item = (Access, BTreeSet<i64>)>,
) -> Result<Vec<String>, Error> {
    let mut connection = archive.database().connection().await?;
    let connection = &mut connection;
    let Some(actor) = Actor::of_user(connection, user).await? else {
        return Ok(Vec::new());
    };
    if actor
        .require(Right::To(crate::Action::Change, Kind::Document))
        .is_err()
    {
        return Ok(vec![
            "You do not have the permission to change documents anymore.".into(),
        ]);
    }
    let (mut gone, mut kept) = (BTreeSet::new(), BTreeSet::new());
    for (access, ids) in needed {
        kept.extend(
            actor
                .without(connection, access, Kind::Document, ids.clone())
                .await?,
        );
        gone.extend(
            actor
                .without(connection, Access::See, Kind::Document, ids)
                .await?,
        );
    }
    kept.retain(|id| !gone.contains(id));
    let mut sentences = Vec::new();
    if !gone.is_empty() {
        let names = named(&gone);
        sentences.push(format!(
            "You cannot see these documents anymore, or they are gone: {names}."
        ));
    }
    if !kept.is_empty() {
        let names = named(&kept);
        sentences.push(format!(
            "Your rights for these documents do not allow this: {names}."
        ));
    }
    Ok(sentences)
}

/// The first numbers of a list, and how many others there are.
fn named(ids: &BTreeSet<i64>) -> String {
    let first: Vec<_> = ids.iter().take(MOST_NAMED).map(i64::to_string).collect();
    match ids.len() - first.len() {
        0 => first.join(", "),
        others => format!("{} and {others} more", first.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interrupted_workflow_can_have_changed_documents() {
        let assignment = Assignment {
            user: 1,
            address: None,
            method: "run_workflow".into(),
            documents: vec![1, 2],
            action: Action::RunWorkflow(ByHand {
                workflow: 1,
                uses_filters: true,
            }),
            input: BulkInput::default(),
        };
        let task = Task {
            id: 1,
            task_id: "one".into(),
            kind: TaskKind::BulkUpdate,
            trigger_source: Trigger::WebUi,
            created_at: 0,
            started_at: None,
            input: "{}".into(),
            private_input: Some(serde_json::to_string(&assignment).unwrap()),
            attempt: 1,
            owner_id: Some(1),
        };
        let failure = explain(&task, Cause::ServerEnded);
        assert!(failure.message().contains("already changed"), "{failure:?}");
    }
}
