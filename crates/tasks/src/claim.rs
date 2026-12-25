//! The statements that give tasks to processes. Every transaction that changes
//! who owns a task begins with `line_up`, so that two processes never decide at
//! the same time.

use depaper_database::sea_query::{
    Alias, Cond, Expr, ExprTrait, LockType, Order, Query, SelectStatement, UpdateStatement,
};
use depaper_database::{Connection, Database, Error};
use uuid::Uuid;

use crate::task::TABLE;
use crate::{Cause, Failure, Kind, Outcome, Status, Task, Work, now};

pub(crate) fn column(name: &str) -> Expr {
    Expr::col(Alias::new(name))
}

/// Waits for the other processes. The row is the only one of its table.
/// SQLite has one writer at a time already.
pub(crate) async fn line_up(connection: &mut Connection) -> Result<(), Error> {
    let lock = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_installation"))
        .lock(LockType::Update)
        .take();
    connection.fetch_all::<(i64,)>(&lock).await?;
    Ok(())
}

/// Gives the next task to this process. The oldest one is first. While an
/// import has its second attempt or a later one, no other import runs, because
/// its file can be the one that ends the server.
pub(crate) async fn next(
    database: &Database,
    process: Uuid,
    kinds: &[Kind],
) -> Result<Option<Task>, Error> {
    // This happens every two seconds, so it takes no lock.
    let pending = pending(kinds);
    if first(&mut database.connection().await?, &pending)
        .await?
        .is_none()
    {
        return Ok(None);
    }
    let mut transaction = database.begin().await?;
    line_up(&mut transaction).await?;
    let running = Query::select()
        .column(Alias::new("attempt"))
        .from(Alias::new(TABLE))
        .and_where(column("status").eq(Status::Started.name()))
        .and_where(column("kind").eq(Kind::ConsumeFile.name()))
        .take();
    let running: Vec<(i32,)> = transaction.fetch_all(&running).await?;
    let mut next = first(&mut transaction, &pending).await?;
    let must_wait = |task: &Task| {
        let is_alone = task.attempt > 1 && !running.is_empty();
        let is_locked_out = running.iter().any(|(attempt,)| *attempt > 1);
        task.kind == Kind::ConsumeFile && (is_alone || is_locked_out)
    };
    if next.as_ref().is_some_and(must_wait) {
        let others: Vec<_> = kinds.iter().copied().filter(not_an_import).collect();
        next = first(&mut transaction, &self::pending(&others)).await?;
    }
    let Some(mut task) = next else {
        return Ok(None);
    };
    let started_at = now();
    let claim = Query::update()
        .table(Alias::new(TABLE))
        .values([
            (Alias::new("status"), Status::Started.name().into()),
            (Alias::new("started_at"), started_at.into()),
            (
                Alias::new("wait_seconds"),
                seconds(task.created_at, started_at).into(),
            ),
            (Alias::new("claimed_by"), process.to_string().into()),
        ])
        .and_where(column("id").eq(task.id))
        .take();
    transaction.execute(&claim).await?;
    transaction.commit().await?;
    task.started_at = Some(started_at);
    Ok(Some(task))
}

fn not_an_import(kind: &Kind) -> bool {
    *kind != Kind::ConsumeFile
}

fn pending(kinds: &[Kind]) -> SelectStatement {
    Query::select()
        .columns(Task::COLUMNS.map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(column("status").eq(Status::Pending.name()))
        .and_where(column("kind").is_in(kinds.iter().map(|kind| kind.name())))
        .order_by(Alias::new("created_at"), Order::Asc)
        .order_by(Alias::new("id"), Order::Asc)
        .limit(1)
        .take()
}

async fn first(
    connection: &mut Connection,
    pending: &SelectStatement,
) -> Result<Option<Task>, Error> {
    connection.fetch_optional(pending).await
}

/// A record in the status `started`.
#[derive(sqlx::FromRow)]
pub(crate) struct Started {
    pub id: i64,
    pub claimed_by: Option<String>,
}

impl Started {
    pub fn process(&self) -> Option<Uuid> {
        Uuid::try_parse(self.claimed_by.as_deref()?).ok()
    }
}

pub(crate) async fn started(database: &Database) -> Result<Vec<Started>, Error> {
    let started = Query::select()
        .columns(["id", "claimed_by"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(column("status").eq(Status::Started.name()))
        .take();
    database.connection().await?.fetch_all(&started).await
}

/// Reads a task that is still in the hands of this process.
pub(crate) async fn read(
    connection: &mut Connection,
    id: i64,
    claimed_by: Option<&str>,
) -> Result<Option<Task>, Error> {
    let task = Query::select()
        .columns(Task::COLUMNS.map(Alias::new))
        .from(Alias::new(TABLE))
        .cond_where(is_running(id, claimed_by))
        .take();
    first(connection, &task).await
}

pub(crate) async fn has_status(
    connection: &mut Connection,
    id: i64,
    status: Status,
) -> Result<bool, Error> {
    let found = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(TABLE))
        .and_where(column("id").eq(id))
        .and_where(column("status").eq(status.name()))
        .take();
    let found: Option<(i64,)> = connection.fetch_optional(&found).await?;
    Ok(found.is_some())
}

/// Whether the task runs in the hands of this process.
pub(crate) async fn is_held(
    connection: &mut Connection,
    id: i64,
    process: &str,
) -> Result<bool, Error> {
    let found = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(TABLE))
        .cond_where(is_running(id, Some(process)))
        .take();
    let found: Option<(i64,)> = connection.fetch_optional(&found).await?;
    Ok(found.is_some())
}

fn is_running(id: i64, claimed_by: Option<&str>) -> Cond {
    Cond::all()
        .add(column("id").eq(id))
        .add(column("status").eq(Status::Started.name()))
        .add(match claimed_by {
            Some(process) => column("claimed_by").eq(process),
            None => column("claimed_by").is_null(),
        })
}

/// Closes the record of a task that was interrupted. An import gets a new record
/// in the same transaction, until its last attempt. Returns the old task, and
/// whether a new one follows. It does nothing when the record has an end.
pub(crate) async fn close(
    database: &Database,
    started: &Started,
    cause: Cause,
    work: &impl Work,
) -> Result<Option<(Task, bool)>, Error> {
    let mut transaction = database.begin().await?;
    line_up(&mut transaction).await?;
    let process = started.claimed_by.as_deref();
    let Some(task) = read(&mut transaction, started.id, process).await? else {
        return Ok(None);
    };
    let starts_again = task.starts_again();
    let failure = work.explain(&task, cause);
    let words = failure.message().to_owned();
    let Failure(mut outcome) = failure;
    if starts_again {
        let next = task.add_again(&mut transaction).await?;
        // A client that follows the task goes on with the next one.
        outcome = outcome.with("next_task_id", next.task_id);
    }
    let mut end = end(&task, process, Status::Failure, &outcome);
    // Only an import leaves something behind: its file, and the record knows
    // where it is.
    if task.kind != Kind::ConsumeFile {
        end.value(Alias::new("private_input"), None::<String>);
    }
    transaction.execute(&end).await?;
    if !starts_again {
        work.failed(&mut transaction, &task, &words, true).await?;
    }
    transaction.commit().await?;
    Ok(Some((task, starts_again)))
}

/// Writes the end of a task. The number of changed rows is 0 when the task is
/// not in the hands of the process.
pub(crate) fn end(
    task: &Task,
    process: Option<&str>,
    status: Status,
    outcome: &Outcome,
) -> UpdateStatement {
    let finished_at = now();
    let duration = seconds(task.started_at.unwrap_or(finished_at), finished_at);
    Query::update()
        .table(Alias::new(TABLE))
        .values([
            (Alias::new("status"), status.name().into()),
            (Alias::new("finished_at"), finished_at.into()),
            (Alias::new("duration_seconds"), duration.into()),
        ])
        .values(outcome.columns())
        .cond_where(is_running(task.id, process))
        .take()
}

#[expect(clippy::cast_precision_loss, reason = "a record needs no microseconds")]
fn seconds(from: i64, to: i64) -> f64 {
    to.saturating_sub(from) as f64 / 1_000_000.0
}
