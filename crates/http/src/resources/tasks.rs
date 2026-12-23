//! The records of the work in the background. Version 9 shows them in another
//! form, for clients that are older than version 10.

use axum::Json;
use depaper_core::{
    Action, DuplicateOfTask, Kind, Order, Right, TaskDetails, TaskKind, TaskRecord, TaskStatus,
    Trigger, words,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::api::{
    Body, Call, Endpoint, Failure, Fields, Filters, Input, PageOf, Permission, Resource, Shown,
    Target, Version, common_parameters, list_parameters, page_of, whole_list,
};

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Task")]
pub(crate) struct TaskJson {
    id: i64,
    /// The number that the client got after an upload
    task_id: String,
    task_type: &'static str,
    task_type_display: String,
    /// What started the task
    trigger_source: &'static str,
    trigger_source_display: String,
    /// `pending`, `started`, `success`, `failure` or `revoked`
    status: &'static str,
    status_display: String,
    #[schemars(extend("format" = "date-time"))]
    date_created: String,
    #[schemars(extend("format" = "date-time"))]
    date_started: Option<String>,
    #[schemars(extend("format" = "date-time"))]
    date_done: Option<String>,
    /// The time of the work
    duration_seconds: Option<f64>,
    /// The time before the work
    wait_time_seconds: Option<f64>,
    /// What the task got. It is empty if the task is about a document that you
    /// cannot see.
    input_data: Map<String, Value>,
    /// What came out. Null for a task without a result
    result_data: Option<Map<String, Value>>,
    /// The new document, or the one that has the file already
    related_document_ids: Vec<i64>,
    /// Whether a user has seen the result
    acknowledged: bool,
    owner: Option<i64>,
}

/// The form of version 9.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "TaskOfVersion9")]
struct OldTaskJson {
    id: i64,
    task_id: String,
    task_name: &'static str,
    task_file_name: Option<String>,
    /// `auto_task`, `scheduled_task` or `manual_task`
    r#type: &'static str,
    /// The status in capitals
    status: String,
    #[schemars(extend("format" = "date-time"))]
    date_created: String,
    #[schemars(extend("format" = "date-time"))]
    date_done: Option<String>,
    /// A sentence about the result
    result: Option<String>,
    /// The new document, or the one that has the file already
    related_document: Option<i64>,
    duplicate_documents: Vec<OldDuplicateJson>,
    acknowledged: bool,
    owner: Option<i64>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DuplicateOfTask")]
struct OldDuplicateJson {
    id: i64,
    title: String,
    #[schemars(extend("format" = "date-time"))]
    deleted_at: Option<String>,
}

/// Version 10 has pages, and version 9 a simple list.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(inline)]
enum List {
    Page(PageOf<TaskRecord>),
    Old(Vec<OldTaskJson>),
}

#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(inline)]
enum One {
    New(Shown<TaskRecord>),
    Old(Box<OldTaskJson>),
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "AcknowledgedTasks")]
struct AcknowledgedJson {
    /// How many tasks it was
    result: u64,
}

pub(super) fn endpoints() -> [Endpoint<Call>; 3] {
    let right = |action| Permission::Always(Right::To(action, Kind::Task));
    let list = Endpoint::new("tasks/", right(Action::View))
        .get("list", list)
        .parameters(list_parameters::<TaskRecord>());
    let one = Endpoint::new("tasks/{id}/", right(Action::View))
        .get("retrieve", retrieve)
        .parameters(common_parameters::<TaskRecord>(Target::One));
    let acknowledge =
        Endpoint::new("tasks/acknowledge/", right(Action::Change)).post("acknowledge", acknowledge);
    [list, one, acknowledge]
}

const OLD_DETAILS: TaskDetails = TaskDetails { duplicates: true };

async fn list(call: Call) -> Result<Json<List>, Failure> {
    if call.request.version >= Version::V10 {
        return page_of(&call).await.map(List::Page).map(Json);
    }
    let tasks = whole_list::<TaskRecord>(&call, OLD_DETAILS).await?;
    let tasks = tasks.into_iter();
    let tasks = tasks.map(|found| OldTaskJson::new(found.object, &call));
    Ok(Json(List::Old(tasks.collect())))
}

async fn retrieve(call: Call) -> Result<Json<One>, Failure> {
    let id = call.request.id()?;
    let is_old = call.request.version < Version::V10;
    let details = if is_old {
        OLD_DETAILS
    } else {
        TaskDetails::default()
    };
    let archive = &call.request.state.archive;
    let found = archive.get_details::<TaskRecord>(&call.actor, id, false, details);
    let found = found.await?;
    Ok(Json(match is_old {
        true => One::Old(Box::new(OldTaskJson::new(found.object, &call))),
        false => One::New(Shown::new(found, &call)?),
    }))
}

async fn acknowledge(call: Call, body: Body<SeenTasks>) -> Result<Json<AcknowledgedJson>, Failure> {
    let SeenTasks { tasks, all } = body.read(&call.request).await?;
    let is_all = all == Some(true);
    if tasks.is_some() == is_all {
        let problem = "Send either `tasks` with a list of numbers, or `all` with true.";
        return Err(Failure::Invalid(Map::from_iter([(
            "non_field_errors".into(),
            json!([problem]),
        )])));
    }
    let archive = &call.request.state.archive;
    let result = archive.acknowledge_tasks(&call.actor, tasks.as_deref());
    Ok(Json(AcknowledgedJson {
        result: result.await?,
    }))
}

struct SeenTasks {
    tasks: Option<Vec<i64>>,
    all: Option<bool>,
}

impl Input for SeenTasks {
    fn name() -> String {
        "AcknowledgeTasks".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            tasks: fields.field("tasks").ids(),
            all: fields.field("all").boolean(),
        }
    }
}

/// The names of version 9 for the kinds of work.
fn old_kind(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::SanityCheck => "check_sanity",
        TaskKind::LlmIndex => "llmindex_update",
        kind => kind.name(),
    }
}

fn old_type(trigger: Trigger) -> &'static str {
    match trigger {
        Trigger::Scheduled => "scheduled_task",
        Trigger::System | Trigger::EmailConsume | Trigger::FolderConsume => "auto_task",
        Trigger::WebUi | Trigger::ApiUpload | Trigger::Manual => "manual_task",
    }
}

fn old_status(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Pending => "PENDING",
        TaskStatus::Started => "STARTED",
        TaskStatus::Success => "SUCCESS",
        TaskStatus::Failure => "FAILURE",
        TaskStatus::Revoked => "REVOKED",
    }
}

/// Each value with its name.
fn named<T: Copy>(values: &[T], name: fn(T) -> &'static str) -> Vec<(&'static str, T)> {
    values.iter().map(|value| (name(*value), *value)).collect()
}

impl Resource for TaskRecord {
    const PATHS: [&'static str; 2] = ["tasks/", "tasks/{id}/"];
    type Json = TaskJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[
        ("date_created", Self::BY_CREATED),
        ("date_done", Self::BY_FINISHED),
        ("status", Self::BY_STATUS),
        ("task_type", Self::BY_KIND),
        ("duration_seconds", Self::BY_DURATION),
        ("wait_time_seconds", Self::BY_WAIT),
    ];
    const DEFAULT_ORDER: &'static [Order<Self>] =
        &[Self::BY_CREATED.descending(), Self::BY_ID.descending()];

    fn json(self, call: &Call) -> Result<TaskJson, Failure> {
        let time = |time: Option<i64>| time.map(|time| call.local_time(time));
        let related = [self.document_id, self.duplicate_of_id];
        Ok(TaskJson {
            id: self.id,
            task_id: self.task_id,
            task_type: self.kind.name(),
            task_type_display: words(self.kind.name()),
            trigger_source: self.trigger_source.name(),
            trigger_source_display: words(self.trigger_source.name()),
            status: self.status.name(),
            status_display: words(self.status.name()),
            date_created: call.local_time(self.created_at),
            date_started: time(self.started_at),
            date_done: time(self.finished_at),
            duration_seconds: self.duration_seconds,
            wait_time_seconds: self.wait_seconds,
            input_data: self.input,
            result_data: self.result,
            related_document_ids: related.into_iter().flatten().collect(),
            acknowledged: self.is_acknowledged,
            owner: self.owner_id,
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        let ended = "Whether a user has seen the result";
        filters.text("task_id", "The number from an upload", Self::with_task_id);
        filters.boolean("acknowledged", ended, Self::is_acknowledged);
        let new_status = named(TaskStatus::ALL, TaskStatus::name);
        if filters.are_for(Version::V10) {
            let kinds = named(TaskKind::ALL, TaskKind::name);
            let triggers = named(Trigger::ALL, Trigger::name);
            filters.choices(
                "task_type",
                "What the task does",
                &kinds,
                false,
                Self::of_kinds,
            );
            filters.choices(
                "trigger_source",
                "What started the task",
                &triggers,
                false,
                Self::of_triggers,
            );
            filters.choices(
                "status",
                "The status",
                &new_status,
                false,
                Self::with_status,
            );
            filters.boolean(
                "is_complete",
                "Whether the task has ended, with or without success",
                Self::is_complete,
            );
            filters.number("owner", "The ID of a user", Self::of_owner);
            filters.time(
                "date_created_after",
                "Added at this time or later",
                Self::created_from,
            );
            filters.time(
                "date_created_before",
                "Added at this time or earlier",
                Self::created_until,
            );
            filters.text(
                "name",
                "A part of the file name, or of the words for the kind and for the trigger",
                Self::named,
            );
            filters.text(
                "result",
                "A part of the message, or the ID of the document",
                Self::with_result,
            );
        }
        if filters.are_for(Version::V9) {
            let kinds = named(TaskKind::ALL, old_kind);
            filters.choices(
                "task_name",
                "What the task does, in version 9",
                &kinds,
                false,
                Self::of_kinds,
            );
            let mut status = named(TaskStatus::ALL, old_status);
            status.extend(new_status);
            filters.choices("status", "The status", &status, false, Self::with_status);
            let triggers = named(Trigger::ALL, old_type);
            filters.choices(
                "type",
                "What started the task, in version 9",
                &triggers,
                true,
                Self::of_triggers,
            );
        }
    }
}

impl OldTaskJson {
    fn new(task: TaskRecord, call: &Call) -> Self {
        Self {
            id: task.id,
            task_name: old_kind(task.kind),
            task_file_name: task.file_name().map(Into::into),
            r#type: old_type(task.trigger_source),
            status: old_status(task.status).into(),
            date_created: call.local_time(task.created_at),
            date_done: task.finished_at.map(|time| call.local_time(time)),
            result: sentence(&task),
            related_document: task.document_id.or(task.duplicate_of_id),
            duplicate_documents: task
                .duplicate
                .into_iter()
                .map(|duplicate| OldDuplicateJson::new(duplicate, call))
                .collect(),
            acknowledged: task.is_acknowledged,
            owner: task.owner_id,
            task_id: task.task_id,
        }
    }
}

impl OldDuplicateJson {
    fn new(duplicate: DuplicateOfTask, call: &Call) -> Self {
        Self {
            id: duplicate.id,
            title: duplicate.title,
            deleted_at: duplicate.deleted_at.map(|time| call.utc_time(time)),
        }
    }
}

/// The result in words. Clients of version 9 read the ID of a new document from
/// this sentence, so it has the exact form that they know, see #111.
fn sentence(task: &TaskRecord) -> Option<String> {
    let message = task.message();
    match (task.status, task.document_id, task.duplicate_of_id) {
        (TaskStatus::Success, Some(document), _) => {
            Some(format!("Success. New document id {document} created"))
        }
        (_, _, Some(duplicate)) => {
            let message = message.unwrap_or("The archive has this file already.");
            Some(format!("{message} It is the document {duplicate}."))
        }
        _ => message.map(Into::into),
    }
}
