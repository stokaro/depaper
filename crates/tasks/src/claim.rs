//! The statements that give tasks to processes. Every transaction that changes
//! who owns a task begins with `line_up`, so that two processes never decide at
//! the same time.

use depaper_database::sea_query::{
    Alias, CaseStatement, Cond, Expr, ExprTrait, Func, LockType, Order, Query, SelectStatement,
    UpdateStatement,
};
use depaper_database::{Connection, Database, Error};
use uuid::Uuid;

use crate::task::TABLE;
use crate::{Cause, Failure, Kind, Outcome, Status, Task, Waiting, Work, now};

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

/// Gives the next task to this process. The oldest one is first, apart from those that
/// [come last](Kind::comes_last). While the work on a file has its second attempt or a
/// later one, no other file is read, because this one can be the one that ends the
/// server.
pub(crate) async fn next(
    database: &Database,
    process: Uuid,
    kinds: &[Kind],
    waiting: &Waiting,
) -> Result<Option<Task>, Error> {
    // This happens every two seconds, so it takes no lock.
    let mut connection = database.connection().await?;
    if first_free(&mut connection, kinds, waiting).await?.is_none() {
        return Ok(None);
    }
    drop(connection);
    let mut transaction = database.begin().await?;
    line_up(&mut transaction).await?;
    let files = Kind::ALL.iter().copied().filter(|kind| kind.reads_file());
    let running = Query::select()
        .column(Alias::new("attempt"))
        .from(Alias::new(TABLE))
        .and_where(column("status").eq(Status::Started.name()))
        .and_where(column("kind").is_in(files.map(Kind::name)))
        .take();
    let running: Vec<(i32,)> = transaction.fetch_all(&running).await?;
    let mut next = first_free(&mut transaction, kinds, waiting).await?;
    let must_wait = |task: &Task| {
        let is_alone = task.attempt > 1 && !running.is_empty();
        let is_locked_out = running.iter().any(|(attempt,)| *attempt > 1);
        task.kind.reads_file() && (is_alone || is_locked_out)
    };
    if next.as_ref().is_some_and(must_wait) {
        let others = kinds.iter().copied().filter(|kind| !kind.reads_file());
        let others: Vec<_> = others.collect();
        next = first_free(&mut transaction, &others, waiting).await?;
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

fn pending(kinds: &[Kind], waiting: &Waiting) -> SelectStatement {
    // A comparison of texts needs no care for `%` and `_`, as a pattern does.
    let may_start = waiting.inputs.iter().map(|beginning| {
        // PostgreSQL has this function only for numbers of this size.
        let length = i32::try_from(beginning.chars().count()).unwrap_or(i32::MAX);
        let input = column("private_input");
        let own = Func::cust("SUBSTR").args([input.clone(), 1.into(), length.into()]);
        input.is_null().or(Expr::from(own).ne(beginning.as_str()))
    });
    let mut pending = Query::select()
        .columns(Task::COLUMNS.map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(column("status").eq(Status::Pending.name()))
        .and_where(column("kind").is_in(kinds.iter().map(|kind| kind.name())))
        .cond_where(may_start.fold(Cond::all(), Cond::add))
        .take();
    // A source must yield to all its parts. Polling it as the oldest task
    // would prevent a single worker from ever starting the first part.
    if kinds.contains(&Kind::ConsumeFile) {
        let unfinished = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new(TABLE))
            .and_where(column("status").is_in([Status::Pending.name(), Status::Started.name()]))
            .take();
        let waiting = Query::select()
            .column(Alias::new("source_id"))
            .from(Alias::new("depaper_scan_parts"))
            .and_where(column("task_id").in_subquery(unfinished.clone()))
            .take();
        pending.and_where(column("id").not_in_subquery(waiting));

        // A scanner can finish its second pass before the first worker
        // has saved the front pages. Process one side per folder at a time.
        // A retry gets a new task number but keeps its original arrival.
        let sides = Alias::new("depaper_scan_sides");
        let first = Query::select()
            .expr(column("arrival").min())
            .from(sides.clone())
            .and_where(column("task_id").in_subquery(unfinished))
            .add_group_by([column("folder_key")])
            .take();
        let later = Query::select()
            .column(Alias::new("task_id"))
            .from(sides)
            .and_where(column("arrival").not_in_subquery(first))
            .take();
        pending.and_where(column("id").not_in_subquery(later));
    }
    if !waiting.last.is_empty() {
        let is_last = column("id").is_in(waiting.last.iter().copied());
        let place = CaseStatement::new().case(is_last, 1).finally(0);
        pending.order_by_expr(place.into(), Order::Asc);
    }
    pending
        .order_by(Alias::new("created_at"), Order::Asc)
        .order_by(Alias::new("id"), Order::Asc)
        .limit(1)
        .take()
}

/// Single jobs wait across servers. Two suggestion actions can share both the
/// same document and the same set of labels. Let each see its predecessor's
/// changes before it selects examples or asks the model.
async fn first_free(
    connection: &mut Connection,
    kinds: &[Kind],
    waiting: &Waiting,
) -> Result<Option<Task>, Error> {
    let mut kinds = kinds.to_vec();
    loop {
        let next = oldest(connection, &kinds, waiting).await?;
        let Some(kind) = next.as_ref().map(|task| task.kind) else {
            return Ok(None);
        };
        let single = kind.reads_all_files() || kind == Kind::ApplyAiSuggestions;
        if !single || !is_running_now(connection, kind).await? {
            return Ok(next);
        }
        kinds.retain(|other| *other != kind);
    }
}

async fn is_running_now(connection: &mut Connection, kind: Kind) -> Result<bool, Error> {
    let running = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(TABLE))
        .and_where(column("status").eq(Status::Started.name()))
        .and_where(column("kind").eq(kind.name()))
        .limit(1)
        .take();
    let running: Option<(i64,)> = connection.fetch_optional(&running).await?;
    Ok(running.is_some())
}

/// The oldest task, apart from those that come last.
async fn oldest(
    connection: &mut Connection,
    kinds: &[Kind],
    waiting: &Waiting,
) -> Result<Option<Task>, Error> {
    let (last, others): (Vec<_>, Vec<_>) =
        kinds.iter().copied().partition(|kind| kind.comes_last());
    for kinds in [others, last] {
        if kinds.is_empty() {
            continue;
        }
        let task = connection.fetch_optional(&pending(&kinds, waiting)).await?;
        if task.is_some() {
            return Ok(task);
        }
    }
    Ok(None)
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
    connection.fetch_optional(&task).await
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
    hold: bool,
) -> Result<bool, Error> {
    let mut found = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(TABLE))
        .cond_where(is_running(id, Some(process)))
        .take();
    if hold {
        found.lock(LockType::Update);
    }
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

/// What becomes of the work of an interrupted task.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rest {
    /// The attempt does not count, so the record waits again.
    SameTask,
    NewTask,
    Nothing,
}

/// Closes the record of a task that was interrupted. The work on a file gets a new
/// record in the same transaction, until its last attempt. It does nothing when the
/// record has an end.
pub(crate) async fn close(
    database: &Database,
    started: &Started,
    cause: Cause,
    work: &impl Work,
) -> Result<Option<(Task, Rest)>, Error> {
    let mut transaction = database.begin().await?;
    line_up(&mut transaction).await?;
    let process = started.claimed_by.as_deref();
    let Some(task) = read(&mut transaction, started.id, process).await? else {
        return Ok(None);
    };
    if !work.counts(&mut transaction, &task).await? {
        transaction.execute(&back(started)).await?;
        transaction.commit().await?;
        return Ok(Some((task, Rest::SameTask)));
    }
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
    if starts_again {
        // Count only the new attempt for this request. The old one still
        // names both the request and its replacement in the task list.
        end.value(Alias::new("parent_task_id"), None::<String>);
    }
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
    let rest = match starts_again {
        true => Rest::NewTask,
        false => Rest::Nothing,
    };
    Ok(Some((task, rest)))
}

/// Gives a task back that this process has not done. The next attempt has the same
/// number. It does nothing when another process has the task now.
pub(crate) async fn put_back(database: &Database, started: &Started) -> Result<(), Error> {
    let mut transaction = database.begin().await?;
    line_up(&mut transaction).await?;
    transaction.execute(&back(started)).await?;
    transaction.commit().await
}

fn back(started: &Started) -> UpdateStatement {
    Query::update()
        .table(Alias::new(TABLE))
        .values([
            (Alias::new("status"), Status::Pending.name().into()),
            (Alias::new("started_at"), None::<i64>.into()),
            (Alias::new("wait_seconds"), None::<f64>.into()),
            (Alias::new("claimed_by"), None::<String>.into()),
        ])
        .cond_where(is_running(started.id, started.claimed_by.as_deref()))
        .take()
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
