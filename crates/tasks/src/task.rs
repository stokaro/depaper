use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use depaper_database::{Connection, Error, folded};
use serde_json::{Map, Value};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{Kind, Status, Trigger, key, now};

pub(crate) const TABLE: &str = "depaper_tasks";

/// How often an import starts when the server ends during each attempt. A file
/// can end the whole server, for example when the memory is used up.
pub const ATTEMPTS: i32 = 3;

/// A task that waits for its turn.
#[derive(Clone, Debug)]
pub struct NewTask {
    pub kind: Kind,
    pub trigger: Trigger,
    /// The user who can see the task. Scheduled work has none.
    pub owner: Option<i64>,
    /// What clients see. `filename` in it is also a column for the search.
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
    let file_name = task.input.get("filename").and_then(Value::as_str);
    let row = Row {
        kind: task.kind.name(),
        trigger: task.trigger.name(),
        owner: task.owner,
        input: &input,
        file_name_fold: file_name.map(folded),
        private_input: task.private_input.as_deref(),
        attempt: 1,
    };
    row.write(connection).await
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
    file_name_fold: Option<String>,
    private_input: Option<&'a str>,
    attempt: i32,
}

impl Row<'_> {
    async fn write(self, connection: &mut Connection) -> Result<Added, Error> {
        let task_id = Uuid::new_v4().to_string();
        let values: [(&str, Expr); 11] = [
            ("task_id", task_id.as_str().into()),
            ("kind", self.kind.into()),
            ("trigger_source", self.trigger.into()),
            ("status", Status::Pending.name().into()),
            ("created_at", now().into()),
            ("input", self.input.into()),
            ("file_name_fold", self.file_name_fold.into()),
            ("private_input", self.private_input.into()),
            ("attempt", self.attempt.into()),
            ("is_acknowledged", false.into()),
            ("owner_id", self.owner.into()),
        ];
        let (columns, values): (Vec<_>, Vec<_>) = values.into_iter().unzip();
        let row = Query::insert()
            .into_table(Alias::new(TABLE))
            .columns(columns.into_iter().map(Alias::new))
            .values_panic(values)
            .take();
        let id = connection.insert(&row).await?;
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

    /// Whether the work starts again under a new record when something
    /// interrupts this task.
    pub fn starts_again(&self) -> bool {
        self.kind == Kind::ConsumeFile && self.attempt < ATTEMPTS
    }

    /// Adds the same work under a new record, and gives it the key of the
    /// client.
    pub(crate) async fn add_again(&self, connection: &mut Connection) -> Result<Added, Error> {
        let file_name = self.input_value("filename");
        let row = Row {
            kind: self.kind.name(),
            trigger: self.trigger_source.name(),
            owner: self.owner_id,
            input: &self.input,
            file_name_fold: file_name.as_ref().and_then(Value::as_str).map(folded),
            private_input: self.private_input.as_deref(),
            attempt: self.attempt + 1,
        };
        let next = row.write(connection).await?;
        key::move_to(connection, self.id, &next).await?;
        Ok(next)
    }
}
