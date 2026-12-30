use depaper_database::sea_query::{
    Alias, Condition, Expr, ExprTrait, InsertStatement, LockType, Query,
};
use depaper_database::{Connection, Error, folded};
use serde_json::{Map, Value};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{Kind, Outcome, Status, Trigger, key, now};

pub(crate) const TABLE: &str = "depaper_tasks";

/// How often the work on a file starts when the server ends during each attempt. A
/// file can end the whole server, for example when the memory is used up.
pub const ATTEMPTS: i32 = 3;

/// A task that waits for its turn.
#[derive(Clone, Debug)]
pub struct NewTask {
    pub kind: Kind,
    pub trigger: Trigger,
    /// The user who can see the task. Scheduled work has none.
    pub owner: Option<i64>,
    /// What clients see. The task list also indexes the file name and the parent request.
    pub input: Map<String, Value>,
    /// What only the server may know, for example the place of an uploaded file.
    pub private_input: Option<String>,
}

/// The two numbers of a new record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    pub id: i64,
    /// The random one that the client got after an upload.
    pub task_id: String,
}

/// Writes the record. The task starts after the commit of the caller.
pub async fn add(connection: &mut Connection, task: &NewTask) -> Result<Added, Error> {
    let input = Value::Object(task.input.clone()).to_string();
    Row::new(task, &input).write(connection).await
}

/// How many records one statement writes. A database has a limit for the values.
const ROWS_AT_ONCE: usize = 500;

/// Writes many records at once. Nobody gets their numbers.
pub async fn add_all(connection: &mut Connection, tasks: &[NewTask]) -> Result<(), Error> {
    for tasks in tasks.chunks(ROWS_AT_ONCE) {
        let inputs = tasks.iter().map(|task| Value::Object(task.input.clone()));
        let inputs: Vec<_> = inputs.map(|input| input.to_string()).collect();
        let rows = tasks.iter().zip(&inputs);
        let insert = insert(rows.map(|(task, input)| Row::new(task, input).values().1));
        connection.execute(&insert).await?;
    }
    Ok(())
}

/// Ends the matching tasks that have not been claimed. The caller handles any
/// application-specific consequences in the same transaction.
pub async fn revoke_pending(
    connection: &mut Connection,
    tasks: Condition,
    reason: &str,
) -> Result<u64, Error> {
    crate::claim::line_up(connection).await?;
    let update = Query::update()
        .table(Alias::new(TABLE))
        .value(Alias::new("status"), Status::Revoked.name())
        .value(Alias::new("finished_at"), now())
        .value(Alias::new("private_input"), None::<String>)
        .values(Outcome::default().with("reason", reason).columns())
        .and_where(Expr::col(Alias::new("status")).eq(Status::Pending.name()))
        .cond_where(tasks)
        .take();
    connection.execute(&update).await
}

/// The part of a record that no client sees. The end of a task takes it away,
/// except for a failed import, and the work can write something new then.
pub async fn private_input(connection: &mut Connection, id: i64) -> Result<Option<String>, Error> {
    read_private_input(connection, id, false).await
}

/// The same, and nobody else changes the record until the end of the
/// transaction.
pub async fn hold_private_input(
    connection: &mut Connection,
    id: i64,
) -> Result<Option<String>, Error> {
    read_private_input(connection, id, true).await
}

async fn read_private_input(
    connection: &mut Connection,
    id: i64,
    is_change: bool,
) -> Result<Option<String>, Error> {
    let mut row = Query::select()
        .column(Alias::new("private_input"))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .take();
    if is_change {
        row.lock(LockType::Update);
    }
    let row: Option<(Option<String>,)> = connection.fetch_optional(&row).await?;
    Ok(row.and_then(|(input,)| input))
}

pub async fn write_private_input(
    connection: &mut Connection,
    id: i64,
    input: Option<&str>,
) -> Result<(), Error> {
    let update = Query::update()
        .table(Alias::new(TABLE))
        .value(Alias::new("private_input"), input)
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .take();
    connection.execute(&update).await?;
    Ok(())
}

struct Row<'a> {
    kind: &'a str,
    trigger: &'a str,
    owner: Option<i64>,
    input: &'a str,
    parent_task_id: Option<&'a str>,
    file_name_fold: Option<String>,
    private_input: Option<&'a str>,
    attempt: i32,
}

const COLUMNS: [&str; 12] = [
    "task_id",
    "parent_task_id",
    "kind",
    "trigger_source",
    "status",
    "created_at",
    "input",
    "file_name_fold",
    "private_input",
    "attempt",
    "is_acknowledged",
    "owner_id",
];

fn insert(rows: impl IntoIterator<Item = [Expr; COLUMNS.len()]>) -> InsertStatement {
    let mut insert = Query::insert();
    insert
        .into_table(Alias::new(TABLE))
        .columns(COLUMNS.map(Alias::new));
    for row in rows {
        insert.values_panic(row);
    }
    insert
}

impl<'a> Row<'a> {
    /// The first try of a new task.
    fn new(task: &'a NewTask, input: &'a str) -> Self {
        let file_name = task.input.get("filename").and_then(Value::as_str);
        Self {
            kind: task.kind.name(),
            trigger: task.trigger.name(),
            owner: task.owner,
            input,
            parent_task_id: task.input.get("parent_task_id").and_then(Value::as_str),
            file_name_fold: file_name.map(folded),
            private_input: task.private_input.as_deref(),
            attempt: 1,
        }
    }

    /// The random number of the record, and its values in the order of [`COLUMNS`].
    fn values(self) -> (String, [Expr; COLUMNS.len()]) {
        let task_id = Uuid::new_v4().to_string();
        let values = [
            task_id.as_str().into(),
            self.parent_task_id.into(),
            self.kind.into(),
            self.trigger.into(),
            Status::Pending.name().into(),
            now().into(),
            self.input.into(),
            self.file_name_fold.into(),
            self.private_input.into(),
            self.attempt.into(),
            false.into(),
            self.owner.into(),
        ];
        (task_id, values)
    }

    async fn write(self, connection: &mut Connection) -> Result<Added, Error> {
        let (task_id, values) = self.values();
        let id = connection.insert(&insert([values])).await?;
        Ok(Added { id, task_id })
    }
}

/// A record, as the queue and the work see it.
#[derive(Clone, Debug, FromRow)]
pub struct Task {
    pub id: i64,
    pub task_id: String,
    #[sqlx(try_from = "String")]
    pub kind: Kind,
    #[sqlx(try_from = "String")]
    pub trigger_source: Trigger,
    pub created_at: i64,
    pub started_at: Option<i64>,
    /// The text of a JSON object.
    pub input: String,
    pub private_input: Option<String>,
    /// Counts from 1 to [`ATTEMPTS`].
    pub attempt: i32,
    pub owner_id: Option<i64>,
}

impl Task {
    /// The private input can mark a file whose name and errors must stay out of logs.
    pub const HIDE_DETAILS: &str = "hide_details_in_log";

    pub fn hides_details(&self) -> bool {
        if self.kind != Kind::ConsumeFile || self.trigger_source != Trigger::EmailConsume {
            return false;
        }
        self.private_input
            .as_deref()
            .and_then(|input| serde_json::from_str::<Value>(input).ok())
            .is_some_and(|input| input[Self::HIDE_DETAILS] == true)
    }

    pub(crate) const COLUMNS: [&str; 10] = [
        "id",
        "task_id",
        "kind",
        "trigger_source",
        "created_at",
        "started_at",
        "input",
        "private_input",
        "attempt",
        "owner_id",
    ];

    /// A value that clients see.
    pub fn input_value(&self, field: &str) -> Option<Value> {
        let input: Map<String, Value> = serde_json::from_str(&self.input).ok()?;
        input.get(field).cloned()
    }

    /// An import can still be waiting for its administrator's script after
    /// committing the document. Repeating the import would create a duplicate.
    pub fn committed_document(&self) -> Option<i64> {
        if self.kind != Kind::ConsumeFile {
            return None;
        }
        let input: Value = serde_json::from_str(self.private_input.as_deref()?).ok()?;
        input.get("committed_import")?.get("document_id")?.as_i64()
    }

    /// Whether the work starts again under a new record when something
    /// interrupts this task.
    pub fn starts_again(&self) -> bool {
        self.kind.starts_again() && self.attempt < ATTEMPTS && self.committed_document().is_none()
    }

    /// Adds the same work under a new record, and gives it the key of the
    /// client.
    pub(crate) async fn add_again(&self, connection: &mut Connection) -> Result<Added, Error> {
        let file_name = self.input_value("filename");
        let parent = self.input_value("parent_task_id");
        let row = Row {
            kind: self.kind.name(),
            trigger: self.trigger_source.name(),
            owner: self.owner_id,
            input: &self.input,
            parent_task_id: parent.as_ref().and_then(Value::as_str),
            file_name_fold: file_name.as_ref().and_then(Value::as_str).map(folded),
            private_input: self.private_input.as_deref(),
            attempt: self.attempt + 1,
        };
        let next = row.write(connection).await?;
        key::move_to(connection, self.id, &next).await?;
        if self.kind == Kind::ConsumeFile {
            for table in ["depaper_scan_parts", "depaper_scan_sides"] {
                let follow = Query::update()
                    .table(Alias::new(table))
                    .value(Alias::new("task_id"), next.id)
                    .and_where(Expr::col(Alias::new("task_id")).eq(self.id))
                    .take();
                connection.execute(&follow).await?;
            }
        }
        Ok(next)
    }
}
