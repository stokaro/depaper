//! Tells the connected browsers how far an import is.

use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use depaper_database::{Connection, Error};
use depaper_tasks::{Status, Task};

use super::work::file_name;
use crate::live::Event;
use crate::{Audience, ImportProgress, ImportStep};

/// The user who gets the document. Whoever deletes a user gives the tasks to
/// somebody else.
pub(super) async fn owner(connection: &mut Connection, task: &Task) -> Result<Option<i64>, Error> {
    let owner = Query::select()
        .column(Alias::new("owner_id"))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("id")).eq(task.id))
        .take();
    let owner: Option<(Option<i64>,)> = connection.fetch_optional(&owner).await?;
    Ok(owner.and_then(|(owner,)| owner))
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
    write(connection, task, step, None).await
}

/// Writes the last message of an import, in the transaction with its end.
pub(super) async fn end(
    connection: &mut Connection,
    task: &Task,
    step: ImportStep,
    document: Option<i64>,
) -> Result<(), Error> {
    write(connection, task, step, document).await
}

async fn write(
    connection: &mut Connection,
    task: &Task,
    step: ImportStep,
    document_id: Option<i64>,
) -> Result<(), Error> {
    // A workflow can give the document to others one day, see #129. Then they
    // belong into the audience as well.
    let audience = Audience {
        owner: owner(connection, task).await?,
        ..Default::default()
    };
    let progress = ImportProgress {
        task_id: task.task_id.clone(),
        file_name: file_name(task),
        step,
        document_id,
        audience,
    };
    Event::Import(progress).write(connection).await
}
