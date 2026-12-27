//! Tells the connected browsers how far an import is.

use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use depaper_database::{Connection, Error};
use depaper_tasks::{Status, Task, hold_private_input, private_input, write_private_input};
use serde_json::Value;

use super::work::file_name;
use crate::live::Event;
use crate::{Audience, ImportProgress, ImportStep};

/// The user who gets the document, as long as no workflow says something else. Whoever
/// deletes a user gives the tasks to somebody else.
///
/// A task without an owner can have one from a workflow. This one does not count: the next
/// attempt asks the workflows again.
pub(super) async fn owner(connection: &mut Connection, task: &Task) -> Result<Option<i64>, Error> {
    let owner = owner_in_record(connection, task).await?;
    let input = private(connection, task).await?;
    Ok(owner.filter(|_| !is_of_workflow(input.as_ref())))
}

async fn owner_in_record(connection: &mut Connection, task: &Task) -> Result<Option<i64>, Error> {
    let owner = Query::select()
        .column(Alias::new("owner_id"))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("id")).eq(task.id))
        .take();
    let owner: Option<(Option<i64>,)> = connection.fetch_optional(&owner).await?;
    Ok(owner.and_then(|(owner,)| owner))
}

/// The part of the record that no client sees. If the queue has ended the task, `task` says
/// what the record had.
async fn private(connection: &mut Connection, task: &Task) -> Result<Option<Value>, Error> {
    let input = private_input(connection, task.id).await?;
    let input = input.as_ref().or(task.private_input.as_ref());
    Ok(input.and_then(|input| serde_json::from_str(input).ok()))
}

fn is_of_workflow(private: Option<&Value>) -> bool {
    private.is_some_and(|private| private[OF_WORKFLOW] == true)
}

/// Writes a step that begins. The work can go on for a moment after the queue
/// has written its end. Nothing may follow the last message, so the record stays
/// locked until the commit, and a step of an ended task is not written.
pub(super) async fn begin(
    connection: &mut Connection,
    task: &Task,
    step: ImportStep,
) -> Result<(), Error> {
    let is_running = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("id")).eq(task.id))
        .and_where(Expr::col(Alias::new("status")).eq(Status::Started.name()))
        .lock(LockType::Update)
        .take();
    if connection
        .fetch_optional::<(i64,)>(&is_running)
        .await?
        .is_none()
    {
        return Ok(());
    }
    let people = people(connection, task).await?;
    write(connection, task, people, step, None).await
}

/// Writes the last message of an import, in the transaction with its end. The end clears
/// the private part of the record, so [`people`] comes before it.
pub(super) async fn end(
    connection: &mut Connection,
    task: &Task,
    people: People,
    step: ImportStep,
    document: Option<i64>,
) -> Result<(), Error> {
    write(connection, task, people, step, document).await
}

async fn write(
    connection: &mut Connection,
    task: &Task,
    People { audience, sender }: People,
    step: ImportStep,
    document_id: Option<i64>,
) -> Result<(), Error> {
    let progress = ImportProgress {
        task_id: task.task_id.clone(),
        file_name: file_name(task),
        step,
        document_id,
        audience,
        sender,
    };
    Event::Import(progress).write(connection).await
}

/// Who gets the messages about an import.
pub(super) struct People {
    audience: Audience,
    sender: Option<i64>,
}

/// The name in the part of the record that no client sees.
const AUDIENCE: &str = "audience";

/// The same for the note that a workflow has given the task its owner.
const OF_WORKFLOW: &str = "has_owner_of_workflow";

/// Who gets the messages: the people who will see the document, and whoever has sent the
/// file. As long as no workflow has decided it, that is the owner of the task.
pub(super) async fn people(connection: &mut Connection, task: &Task) -> Result<People, Error> {
    let owner = owner(connection, task).await?;
    let input = private(connection, task).await?;
    let chosen = input.and_then(|mut input| input.get_mut(AUDIENCE).map(Value::take));
    let chosen = chosen.and_then(|chosen| serde_json::from_value::<Audience>(chosen).ok());
    let audience = chosen.unwrap_or(Audience {
        owner,
        ..Audience::default()
    });
    Ok(People {
        sender: owner.filter(|_| audience.owner != owner),
        audience,
    })
}

/// Whether workflows have decided in an earlier attempt who gets the messages.
pub(super) fn has_audience(task: &Task) -> bool {
    let input = task.private_input.as_deref().unwrap_or_default();
    let input: Option<Value> = serde_json::from_str(input).ok();
    input.is_some_and(|input| input.get(AUDIENCE).is_some())
}

/// Notes who gets the messages from now on. `None` is the owner of the task again.
///
/// The task stays with the user who has sent the file, and who wants to know what became of
/// it. A file from a folder has no such user, and everybody sees its task. So this one
/// follows the owner of the document. The old owner stays until this moment.
pub(super) async fn tell_these(
    connection: &mut Connection,
    task: &Task,
    audience: Option<&Audience>,
) -> Result<(), Error> {
    let input = hold_private_input(connection, task.id).await?;
    let input = input.and_then(|input| serde_json::from_str(&input).ok());
    // Without it, nobody knows the file, and the import fails.
    let Some(Value::Object(mut input)) = input else {
        return Ok(());
    };
    match audience {
        Some(audience) => {
            let audience = serde_json::to_value(audience).expect("it is JSON");
            input.insert(AUDIENCE.into(), audience);
        }
        None => _ = input.remove(AUDIENCE),
    }
    let known = owner_in_record(connection, task).await?;
    let is_free = known.is_none() || input.get(OF_WORKFLOW) == Some(&Value::Bool(true));
    let owner = audience.and_then(|audience| audience.owner);
    if is_free {
        input.insert(OF_WORKFLOW.into(), owner.is_some().into());
    }
    let input = Value::Object(input).to_string();
    write_private_input(connection, task.id, Some(&input)).await?;
    if !is_free {
        return Ok(());
    }
    let update = Query::update()
        .table(Alias::new("depaper_tasks"))
        .value(Alias::new("owner_id"), owner)
        .and_where(Expr::col(Alias::new("id")).eq(task.id))
        .take();
    connection.execute(&update).await?;
    Ok(())
}
