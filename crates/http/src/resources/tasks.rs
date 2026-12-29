//! The records of the work in the background. Version 9 shows them in another
//! form, for clients that are older than version 10.

use std::collections::BTreeMap;

use axum::Json;
use axum::http::StatusCode;
use depaper_core::{
    Action, DuplicateOfTask, Kind, Order, Page, Right, SeenTasks, Selection, SharingDetails,
    TaskDetails, TaskKind, TaskRecord, TaskStatus, Trigger, words,
};
use jiff::{SignedDuration, Timestamp};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::api::{ANY, Content, FileAnswer, StoredFile, Use, blocking, disposition};
use crate::api::{
    Body, Call, Endpoint, Failure, Fields, Filters, Input, PageOf, Parameter, Permission, Resource,
    Shown, Target, Version, common_parameters, list_parameters, page_of, read_strictly, whole_list,
};
use crate::texts::{Text, Texts};

/// A parameter for the counts. It is an addition of Depaper.
const WITH_CHOICES: &str = "with_choices";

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
    /// What came out. Null for a task without a result. `missing` is there if
    /// the new document does not have everything of its file. It is a list of
    /// sentences in the language of the request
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

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "TaskCounts")]
struct CountsJson {
    all: i64,
    /// `failure` and `revoked`
    needs_attention: i64,
    /// `pending` and `started`
    in_progress: i64,
    completed: i64,
    /// Only with the parameter `with_choices`: how many of these tasks each
    /// `task_type` has. One without a task is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "BTreeMap<String, i64>")]
    task_types: Option<BTreeMap<String, i64>>,
    /// The same for each `trigger_source`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "BTreeMap<String, i64>")]
    trigger_sources: Option<BTreeMap<String, i64>>,
}

/// The tasks of one kind in the period.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "TaskSummary")]
struct SummaryJson {
    task_type: &'static str,
    total_count: i64,
    pending_count: i64,
    success_count: i64,
    failure_count: i64,
    avg_duration_seconds: Option<f64>,
    avg_wait_time_seconds: Option<f64>,
    /// When the newest task was added
    #[schemars(extend("format" = "date-time"))]
    last_run: String,
    /// When the last one succeeded
    #[schemars(extend("format" = "date-time"))]
    last_success: Option<String>,
    #[schemars(extend("format" = "date-time"))]
    last_failure: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "StartedTask")]
pub(super) struct StartedJson {
    /// The number of the new task
    pub(super) task_id: String,
}

/// Version 10 and version 9 have the same tasks here.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(inline)]
enum Active {
    New(Vec<TaskJson>),
    Old(Vec<OldTaskJson>),
}

/// The jobs that a superuser can start.
const BY_HAND: [TaskKind; 3] = [
    TaskKind::TrainClassifier,
    TaskKind::SanityCheck,
    TaskKind::LlmIndex,
];

/// How many tasks `active` shows.
const MOST_ACTIVE: u64 = 50;

/// The longest period of a summary.
const MOST_DAYS: i64 = 365;

pub(super) fn endpoints() -> [Endpoint<Call>; 9] {
    let right = |action| Permission::Always(Right::To(action, Kind::Task));
    let list = Endpoint::new("tasks/", right(Action::View))
        .get("list", list)
        .parameters(list_parameters::<TaskRecord>());
    let one = Endpoint::new("tasks/{id}/", right(Action::View))
        .get("retrieve", retrieve)
        .parameters(common_parameters::<TaskRecord>(Target::One));
    let acknowledge =
        Endpoint::new("tasks/acknowledge/", right(Action::Change)).post("acknowledge", acknowledge);
    let active = Endpoint::new("tasks/active/", right(Action::View)).get("active_list", active);
    let with_choices = "Shows `task_types` and `trigger_sources` in the answer";
    let mut for_counts = Filters::describe(filters_without_status);
    for_counts.push(Parameter::boolean(WITH_CHOICES, with_choices));
    let counts = Endpoint::new("tasks/status_counts/", right(Action::View))
        .get("status_counts", status_counts)
        .parameters(for_counts);
    let watcher = Right::ViewSystemMonitoring;
    let permission = Permission::Either(watcher, Right::To(Action::View, Kind::Task));
    let summary = Endpoint::new("tasks/summary/", permission)
        .get("summary_list", summary)
        .parameters(vec![Parameter::number(
            "days",
            format!("How far back the tasks go, from 1 to {MOST_DAYS} days. The default is 30"),
        )]);
    let run = Endpoint::new("tasks/run/", right(Action::View)).post("run", run);
    let cancel = Endpoint::new("tasks/cancel/", right(Action::Change)).post("cancel", cancel);
    let download = Endpoint::new("tasks/{id}/original/", right(Action::View))
        .get("retrieve", original)
        .formats(&[ANY]);
    [
        list,
        one,
        acknowledge,
        active,
        counts,
        summary,
        run,
        cancel,
        download,
    ]
}

async fn original(call: Call) -> Result<FileAnswer, Failure> {
    let request = &call.request;
    let id = request.id()?;
    let (name, path, checksum) = request.state.archive.original_scan(&call.actor, id).await?;
    let media = request.state.media.clone();
    let opened = blocking(move || {
        let file = media.open_verified(depaper_storage::Folder::ScanSources, &path, &checksum)?;
        let metadata = file.metadata();
        Ok::<_, depaper_storage::Error>((file, metadata))
    });
    let (file, metadata) = match opened.await {
        Ok((file, Ok(metadata))) => (file, metadata),
        _ => {
            tracing::error!(task = id, "the original scan is missing or has changed");
            return Err(Failure::not_found());
        }
    };
    Ok(request.send(StoredFile {
        content: Content::Open(file),
        metadata,
        media_type: "application/octet-stream".into(),
        disposition: disposition(Use::Save, &name),
        mark: None,
        validators: None,
    }))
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
    let found =
        archive.get_details::<TaskRecord>(&call.actor, id, SharingDetails::default(), details);
    let found = found.await?;
    Ok(Json(match is_old {
        true => One::Old(Box::new(OldTaskJson::new(found.object, &call))),
        false => One::New(Shown::new(found, &call)?),
    }))
}

/// The tasks that wait or run. It has no filters.
async fn active(call: Call) -> Result<Json<Active>, Failure> {
    let is_old = call.request.version < Version::V10;
    let selection = Selection {
        filters: vec![TaskRecord::is_complete(false)],
        order: TaskRecord::DEFAULT_ORDER.into(),
        page: Page::Number(1),
        page_size: MOST_ACTIVE,
        with_all_ids: false,
        is_top: false,
        sharing: SharingDetails::default(),
        details: TaskDetails::default(),
    };
    let archive = &call.request.state.archive;
    let tasks = archive.list(&call.actor, selection).await?.objects;
    let tasks = tasks.into_iter().map(|found| found.object);
    Ok(Json(if is_old {
        Active::Old(tasks.map(|task| OldTaskJson::new(task, &call)).collect())
    } else {
        let tasks: Result<_, _> = tasks.map(|task| task.json(&call)).collect();
        Active::New(tasks?)
    }))
}

async fn status_counts(call: Call) -> Result<Json<CountsJson>, Failure> {
    let read = || Filters::read(&call.request, filters_without_status);
    let archive = &call.request.state.archive;
    let counts = archive.count_tasks(&call.actor, read()?).await?;
    let choices = match call.request.query.is_on(WITH_CHOICES) {
        true => Some(archive.count_task_choices(&call.actor, read()?).await?),
        false => None,
    };
    let (task_types, trigger_sources) = choices
        .map(|choices| (choices.kinds, choices.triggers))
        .unzip();
    Ok(Json(CountsJson {
        all: counts.all,
        needs_attention: counts.needs_attention,
        in_progress: counts.in_progress,
        completed: counts.completed,
        task_types,
        trigger_sources,
    }))
}

async fn summary(call: Call) -> Result<Json<Vec<SummaryJson>>, Failure> {
    let days = match call.request.query.get("days") {
        None => 30,
        // The reference has no list here.
        Some(days) => days
            .trim()
            .parse::<i64>()
            .map_err(|_| wrong("days", Texts::One(Text::NoWholeNumber)))?,
    };
    let period = SignedDuration::from_hours(24 * days.clamp(1, MOST_DAYS));
    let since = (Timestamp::now() - period).as_microsecond();
    let archive = &call.request.state.archive;
    let kinds = archive.summarize_tasks(&call.actor, since).await?;
    let time = |time: i64| call.local_time(time);
    let kinds = kinds.into_iter().map(|kind| SummaryJson {
        task_type: kind.kind.name(),
        total_count: kind.total,
        pending_count: kind.pending,
        success_count: kind.succeeded,
        failure_count: kind.failed,
        avg_duration_seconds: kind.average_duration,
        avg_wait_time_seconds: kind.average_wait,
        last_run: time(kind.last_run),
        last_success: kind.last_success.map(time),
        last_failure: kind.last_failure.map(time),
    });
    Ok(Json(kinds.collect()))
}

async fn run(call: Call, body: Body<Job>) -> Result<Json<StartedJson>, Failure> {
    let state = &call.request.state;
    if !call.actor.is_superuser() {
        return Err(Failure::Refused(
            StatusCode::FORBIDDEN,
            Text::JobNeedsSuperuser,
        ));
    }
    let Job { task_type } = body.read(&call.request).await?;
    let Some(kind) = task_type.as_deref().and_then(TaskKind::from_name) else {
        return Err(Failure::invalid("task_type", Text::NoChoice));
    };
    if !BY_HAND.contains(&kind) {
        return Err(wrong("error", Texts::One(Text::JobNotByHand)));
    }
    if !state.settings.jobs.contains(&kind) {
        return Err(wrong("error", Texts::One(Text::JobPlanned)));
    }
    let task_id = state.imports.start_job(&call.actor, kind).await?;
    Ok(Json(StartedJson { task_id }))
}

/// 400 with one field that is not a list of texts.
fn wrong(field: &str, problem: Texts) -> Failure {
    Failure::Invalid([(field.to_owned(), problem)].into())
}

struct Job {
    task_type: Option<String>,
}

impl Input for Job {
    fn name() -> String {
        "StartTask".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            task_type: fields.field("task_type").required().text(50),
        }
    }
}

async fn cancel(call: Call, body: Body<Cancel>) -> Result<Json<CanceledJson>, Failure> {
    let Cancel {
        tasks,
        all,
        everyone,
    } = body.read(&call.request).await?;
    if tasks.is_some() == (all == Some(true)) {
        return Err(Failure::invalid("non_field_errors", Text::TasksOrAll));
    }
    let archive = &call.request.state.archive;
    let canceled = archive
        .cancel_tasks(&call.actor, tasks.as_deref(), everyone == Some(true))
        .await?;
    Ok(Json(CanceledJson { canceled }))
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "CanceledTasks")]
struct CanceledJson {
    /// The number that were still waiting and are now revoked.
    canceled: u64,
}

struct Cancel {
    tasks: Option<Vec<i64>>,
    all: Option<bool>,
    everyone: Option<bool>,
}

impl Input for Cancel {
    fn name() -> String {
        "CancelTasks".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let tasks = fields
            .field("tasks")
            .about("IDs of pending readings or page operations")
            .ids();
        let all = fields
            .field("all")
            .about("Cancel all pending readings")
            .boolean();
        let everyone = fields
            .field("everyone")
            .about("Superusers can include tasks owned by other users")
            .boolean();
        fields.refuse_others();
        Self {
            tasks,
            all,
            everyone,
        }
    }
}

async fn acknowledge(call: Call, body: Body<Seen>) -> Result<Json<AcknowledgedJson>, Failure> {
    let Seen {
        tasks,
        all,
        filters,
    } = body.read(&call.request).await?;
    let seen = match (&tasks, all == Some(true)) {
        (Some(_), false) if filters.is_some() => {
            return Err(Failure::invalid("filters", Text::FiltersWithoutAll));
        }
        (Some(tasks), false) => SeenTasks::These(tasks),
        (None, true) => {
            let filters = filters.unwrap_or_default();
            let filters = read_strictly(&filters, &call.request, TaskRecord::filters)?;
            SeenTasks::Matching(filters)
        }
        _ => return Err(Failure::invalid("non_field_errors", Text::TasksOrAll)),
    };
    let archive = &call.request.state.archive;
    let result = archive.acknowledge_tasks(&call.actor, seen);
    Ok(Json(AcknowledgedJson {
        result: result.await?,
    }))
}

struct Seen {
    tasks: Option<Vec<i64>>,
    all: Option<bool>,
    filters: Option<Map<String, Value>>,
}

impl Input for Seen {
    fn name() -> String {
        "AcknowledgeTasks".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let of_filters = "Only Depaper has it. The parameters of the list of tasks. With them, \
                          `all` means the tasks that pass, and not every task.";
        Self {
            tasks: fields.field("tasks").ids(),
            all: fields.field("all").boolean(),
            filters: fields.field("filters").about(of_filters).any_object(),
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
        let missing = self.missing();
        let mut result = self.result;
        if let Some(list) = result.as_mut().and_then(|result| result.get_mut("missing")) {
            let language = call.language();
            let texts = missing.iter().map(|text| language.plain_text(text));
            *list = texts.collect();
        }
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
            result_data: result,
            related_document_ids: related.into_iter().flatten().collect(),
            acknowledged: self.is_acknowledged,
            owner: self.owner_id,
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters_without_status(filters);
        let mut status = named(TaskStatus::ALL, TaskStatus::name);
        if filters.are_for(Version::V9) {
            status.extend(named(TaskStatus::ALL, old_status));
        }
        filters.choices("status", "The status", &status, false, Self::with_status);
        filters.boolean(
            "is_complete",
            "Whether the task has ended, with or without success",
            Self::is_complete,
        );
    }
}

/// The filters that do not ask how far a task is. Version 9 has all of them, and
/// two of its own.
fn filters_without_status(filters: &mut Filters<'_, TaskRecord>) {
    filters.text(
        "task_id",
        "The number from an upload",
        TaskRecord::with_task_id,
    );
    filters.text(
        "parent_task_id",
        "The request that started the readings, one current attempt per document",
        TaskRecord::with_parent_task_id,
    );
    let kinds = named(TaskKind::ALL, TaskKind::name);
    filters.choices(
        "task_type",
        "What the task does",
        &kinds,
        false,
        TaskRecord::of_kinds,
    );
    let triggers = named(Trigger::ALL, Trigger::name);
    filters.choices(
        "trigger_source",
        "What started the task",
        &triggers,
        false,
        TaskRecord::of_triggers,
    );
    filters.boolean(
        "acknowledged",
        "Whether a user has seen the result",
        TaskRecord::is_acknowledged,
    );
    filters.number("owner", "The ID of a user", TaskRecord::of_owner);
    filters.time(
        "date_created_after",
        "Added at this time or later",
        TaskRecord::created_from,
    );
    filters.time(
        "date_created_before",
        "Added at this time or earlier",
        TaskRecord::created_until,
    );
    filters.time(
        "date_done_before",
        "Ended at this time or earlier. Only Depaper has it",
        TaskRecord::finished_until,
    );
    filters.text(
        "name",
        "A part of the file name, or of the words for the kind and for the trigger",
        TaskRecord::named,
    );
    filters.text(
        "result",
        "A part of the message, or the ID of the document",
        TaskRecord::with_result,
    );
    if filters.are_for(Version::V9) {
        filters.text("task_name", "What the task does, in version 9", |name| {
            let mut kinds = TaskKind::ALL.to_vec();
            kinds.retain(|kind| old_kind(*kind) == name);
            TaskRecord::of_kinds(kinds)
        });
        let triggers = named(Trigger::ALL, old_type);
        filters.choices(
            "type",
            "What started the task, in version 9",
            &triggers,
            true,
            TaskRecord::of_triggers,
        );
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
        (TaskStatus::Success, Some(document), _) if task.kind == TaskKind::ConsumeFile => {
            Some(format!("Success. New document id {document} created"))
        }
        (_, _, Some(duplicate)) => {
            let message = message.unwrap_or("The archive has this file already.");
            Some(format!("{message} It is the document {duplicate}."))
        }
        _ => message.map(Into::into),
    }
}
