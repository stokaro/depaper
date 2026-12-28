//! The part of an import task that the upload panel uses. These records
//! never enter the journal. They depend on the rights of one reader.

use depaper_database::Connection;
use depaper_database::sea_query::{ExprTrait, Order};
use depaper_texts::Text;
use serde_json::Value;

use super::{ImportStep, LiveMessage};
use crate::object::{filtered, plain, read};
use crate::{Action, Actor, Error, Kind, Right, TaskKind, TaskRecord};

/// The page asks for this many latest imports when the connection is down.
const RECENT: u64 = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportTask {
    pub id: i64,
    pub task_id: String,
    pub status: &'static str,
    pub filename: Option<String>,
    pub result: Value,
    pub missing: Vec<Text>,
}

impl From<TaskRecord> for ImportTask {
    fn from(task: TaskRecord) -> Self {
        let missing = task.missing();
        let filename = task.file_name().map(str::to_owned);
        let mut result = task.result.unwrap_or_default();
        result.retain(|name, _| {
            matches!(
                name.as_str(),
                "document_id"
                    | "duplicate_of"
                    | "duplicate_in_trash"
                    | "error_message"
                    | "reason"
                    | "originals_kept"
                    | "next_task_id"
            )
        });
        Self {
            id: task.id,
            task_id: task.task_id,
            status: task.status.name(),
            filename,
            result: Value::Object(result),
            missing,
        }
    }
}

/// One update per user and batch, including all the matching tasks even when
/// more recent imports have pushed them off the first page.
pub(super) async fn imports(
    connection: &mut Connection,
    actor: &Actor,
    user: i64,
    messages: &[LiveMessage],
) -> Result<Option<LiveMessage>, Error> {
    let ids: Vec<_> = messages
        .iter()
        .filter_map(|message| {
            let LiveMessage::OwnImport(import) = message else {
                return None;
            };
            let boundary = import.step == ImportStep::NewFile || import.step.success().is_some();
            boundary.then(|| import.task_id.clone())
        })
        .collect();
    if ids.is_empty() {
        return Ok(None);
    }
    records(connection, actor, user, Some(ids)).await.map(Some)
}

/// Without explicit IDs, send the first page when a panel opens.
pub(super) async fn records(
    connection: &mut Connection,
    actor: &Actor,
    user: i64,
    ids: Option<Vec<String>>,
) -> Result<LiveMessage, Error> {
    let mut tasks = Vec::new();
    if !actor.may(Right::To(Action::View, Kind::Task)) {
        return Ok(LiveMessage::ImportTasks(None));
    }
    let filters = [
        TaskRecord::of_owner(user),
        TaskRecord::of_kinds(vec![TaskKind::ConsumeFile]),
    ];
    let mut rows = filtered(connection, actor, &filters).await?;
    rows.order_by_expr(Kind::Task.column("id"), Order::Desc);
    if let Some(ids) = ids {
        rows.and_where(Kind::Task.column("task_id").is_in(ids));
    } else {
        rows.limit(RECENT);
    }
    for found in read(connection, &plain::<TaskRecord>(actor), rows).await? {
        tasks.push(ImportTask::from(found.object));
    }
    Ok(LiveMessage::ImportTasks(Some(tasks.into())))
}
