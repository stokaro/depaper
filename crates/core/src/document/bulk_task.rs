//! A change of many documents as a task. The request checks everything and
//! writes the task, and the queue does the work later, with the rights of that
//! moment.

use std::collections::BTreeSet;
use std::net::IpAddr;

use depaper_database::{Connection, Meaning};
use depaper_tasks::{
    Cause, Failure, Kind as TaskKind, NewTask, Outcome, Running, Task, Trigger, add,
};
use depaper_texts::Language;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::DocumentSelection;
use super::bulk::{self, BulkInput};
use super::custom_field::{Linked, read_fields};
use crate::access::not_allowed;
use crate::live::Event;
use crate::object::repeated;
use crate::persistence::{GaveUp, Tries, persist};
use crate::{Access, Action, Actor, Archive, BulkEnd, BulkOperation, Error, Kind, Right, reasons};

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
    pub input: BulkInput,
    /// How many documents the user has seen in the selection.
    pub expected_count: Option<i64>,
    pub trigger: Trigger,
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
        actor.require(Right::To(Action::Change, Kind::Document))?;
        let user = actor.user_id().ok_or_else(not_allowed)?;
        let linked = bulk::linked_in(&edit.input);
        let documents = {
            let (actor, selection, edit) = (actor.clone(), selection.clone(), edit.clone());
            self.read(selection.is_slow(), move |mut connection| async move {
                let documents = selection.ids(&mut connection, &actor).await?;
                let found = documents.len().cast_signed() as i64;
                if let Some(expected) = edit.expected_count.filter(|expected| *expected != found) {
                    return Err(Error::OtherCount { expected, found });
                }
                bulk::check_all(&mut connection, &actor, &documents, &edit.input, &linked).await?;
                Ok(documents)
            })
            .await?
        };
        let input = public_values(edit.method, documents.len());
        let assignment = Assignment {
            user,
            address: actor.address(),
            method: edit.method.into(),
            documents,
            input: edit.input.clone(),
        };
        let task = NewTask {
            kind: TaskKind::BulkUpdate,
            trigger: edit.trigger,
            owner: Some(user),
            input,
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
pub(crate) async fn run(archive: &Archive, task: &Running) -> Result<Outcome, Failure> {
    let Some(assignment) = assignment(task) else {
        return Err(Failure::new(
            "InvalidInput",
            "Nothing was changed. This version of Depaper cannot read the task, perhaps because \
             another version has written it. Start the operation again.",
        ));
    };
    let linked = bulk::linked_in(&assignment.input);
    let method = &assignment.method;
    let attempt = || attempt(archive, task, &assignment, &linked);
    let failure = match persist(archive, task, method, TRIES, attempt).await {
        Ok(Attempt::Done) => {
            archive.ring();
            archive.follow_names_later();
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
        documents, input, ..
    } = assignment;
    bulk::change_all(&mut change, documents, input, linked).await?;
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
        },
    }
}

/// The words when the queue ends the task. The work is one transaction, so
/// nothing of it is there.
pub(crate) fn explain(task: &Task, cause: Cause) -> Failure {
    let message = format!("{} Nothing was changed.", cause.message(task));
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
    let needed = [(input.access(), documents), (Access::Change, linked)];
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
        .require(Right::To(Action::Change, Kind::Document))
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
