//! The records of the work in the background, as users see them. The queue and
//! the work itself are in `depaper-tasks`.

mod numbers;

use depaper_database::sea_query::{Alias, Asterisk, Condition, Expr, ExprTrait, LockType, Query};
use depaper_database::{Connection, FromRow};
use depaper_tasks::{Kind as TaskKind, Status as TaskStatus, Task, Trigger, revoke_pending};
use depaper_texts::Text;
use serde_json::{Map, Value};

use crate::access::{column, not_allowed};
use crate::import::missing_texts;
use crate::object::{Reading, filtered, repeated};
use crate::pages;
use crate::{
    Access, Action, Actor, Archive, Column, Error, Filter, Kind, Object, Order, Problems, Right,
    TextMatch,
};

pub use numbers::{TaskChoices, TaskCounts, TaskSummary};

const FILES: &str = "depaper_document_files";

/// The words in place of a message that names a document.
const HIDDEN: &str = "You cannot see the document that this task is about.";
const DUPLICATE: &str = "The archive has this file already.";
const IN_TRASH: &str = " Its document was in the trash. Restore it there, or empty the trash and \
                        send the file again.";

/// One task, without the parts that this reader may not see. A task that is
/// about a document tells its number, title and file name only to somebody who
/// can see that document. The owner of a task always sees what they sent.
#[derive(Clone, Debug, PartialEq, FromRow)]
pub struct TaskRecord {
    pub id: i64,
    /// The random number that a client got after an upload.
    pub task_id: String,
    #[sqlx(try_from = "String")]
    pub kind: TaskKind,
    #[sqlx(try_from = "String")]
    pub trigger_source: Trigger,
    #[sqlx(try_from = "String")]
    pub status: TaskStatus,
    /// Microseconds since 1970, like the other times.
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub duration_seconds: Option<f64>,
    pub wait_seconds: Option<f64>,
    pub is_acknowledged: bool,
    pub owner_id: Option<i64>,
    /// The new document, the new version of one, or the document that was read again.
    pub document_id: Option<i64>,
    /// The document that has the file already.
    pub duplicate_of_id: Option<i64>,
    #[sqlx(skip)]
    pub input: Map<String, Value>,
    /// Nothing for a task without a result.
    #[sqlx(skip)]
    pub result: Option<Map<String, Value>>,
    /// If the reader asked for it.
    #[sqlx(skip)]
    pub duplicate: Option<DuplicateOfTask>,

    input_text: String,
    result_text: Option<String>,
    shows_document: bool,
    shows_duplicate: bool,
    duplicate_is_active: bool,
}

/// The document that was there before the file of a task.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct DuplicateOfTask {
    pub id: i64,
    pub title: String,
    pub deleted_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TaskDetails {
    pub duplicates: bool,
}

impl TaskRecord {
    pub const BY_ID: Order<Self> = Order::by("id");
    pub const BY_CREATED: Order<Self> = Order::by("created_at");
    pub const BY_FINISHED: Order<Self> = Order::by_optional("finished_at");
    pub const BY_STATUS: Order<Self> = Order::by("status");
    pub const BY_KIND: Order<Self> = Order::by("kind");
    pub const BY_DURATION: Order<Self> = Order::by("duration_seconds");
    pub const BY_WAIT: Order<Self> = Order::by("wait_seconds");

    pub fn with_task_id(task_id: String) -> Filter<Self> {
        Self::task_number("task_id", task_id)
    }

    /// The current attempt of each reading started by this request.
    pub fn with_parent_task_id(task_id: String) -> Filter<Self> {
        Self::task_number("parent_task_id", task_id)
    }

    fn task_number(column: &'static str, task_id: String) -> Filter<Self> {
        // PostgreSQL refuses the character 0 in a query.
        let task_id = Some(task_id).filter(|id| !id.contains('\0'));
        Self::filter(move |_| match &task_id {
            Some(task_id) => Self::KIND.column(column).eq(task_id.as_str()),
            None => never(),
        })
    }

    pub fn of_kinds(kinds: Vec<TaskKind>) -> Filter<Self> {
        let names: Vec<_> = kinds.into_iter().map(TaskKind::name).collect();
        Self::filter(move |_| Self::KIND.column("kind").is_in(names.clone()))
    }

    pub fn of_triggers(triggers: Vec<Trigger>) -> Filter<Self> {
        let names: Vec<_> = triggers.into_iter().map(Trigger::name).collect();
        Self::filter(move |_| Self::KIND.column("trigger_source").is_in(names.clone()))
    }

    pub fn with_status(status: Vec<TaskStatus>) -> Filter<Self> {
        let names: Vec<_> = status.into_iter().map(TaskStatus::name).collect();
        Self::filter(move |_| Self::KIND.column("status").is_in(names.clone()))
    }

    /// The tasks that have ended, or the others.
    pub fn is_complete(is_complete: bool) -> Filter<Self> {
        let open = [TaskStatus::Pending, TaskStatus::Started];
        let status = TaskStatus::ALL.iter().copied();
        Self::with_status(
            status
                .filter(|status| open.contains(status) != is_complete)
                .collect(),
        )
    }

    pub fn is_acknowledged(is_acknowledged: bool) -> Filter<Self> {
        Self::filter(move |_| Self::KIND.column("is_acknowledged").eq(is_acknowledged))
    }

    pub fn of_owner(owner: i64) -> Filter<Self> {
        Self::filter(move |_| Self::KIND.column("owner_id").eq(owner))
    }

    /// Added at this moment or later.
    pub fn created_from(time: i64) -> Filter<Self> {
        Self::filter(move |_| Self::KIND.column("created_at").gte(time))
    }

    /// Added at this moment or earlier.
    pub fn created_until(time: i64) -> Filter<Self> {
        Self::filter(move |_| Self::KIND.column("created_at").lte(time))
    }

    /// Ended at this moment or earlier. An old installation can have tasks that
    /// ended at an unknown time.
    pub fn finished_until(time: i64) -> Filter<Self> {
        let open = [TaskStatus::Pending, TaskStatus::Started].map(TaskStatus::name);
        Self::filter(move |_| {
            let finished_at = || Self::KIND.column("finished_at");
            let is_open = Self::KIND.column("status").is_in(open);
            is_open
                .not()
                .and(finished_at().is_null().or(finished_at().lte(time)))
        })
    }

    /// Looks for a part of the file name, and of the words for the kind and for
    /// the trigger.
    pub fn named(text: String) -> Filter<Self> {
        let folded = depaper_database::folded(&text);
        let is_in = |name: &str| words(name).to_lowercase().contains(&folded);
        let kinds = TaskKind::ALL.iter().map(|kind| kind.name());
        let kinds: Vec<_> = kinds.filter(|name| is_in(name)).collect();
        let triggers = Trigger::ALL.iter().map(|trigger| trigger.name());
        let triggers: Vec<_> = triggers.filter(|name| is_in(name)).collect();
        let text = TextMatch::Contains(text);
        Filter::new(move |reader, _| {
            let file_name = text.condition(Self::KIND.column("file_name_fold"));
            Condition::any()
                .add(Condition::all().add(file_name).add(shows_input(reader)))
                .add(Self::KIND.column("kind").is_in(kinds.clone()))
                .add(Self::KIND.column("trigger_source").is_in(triggers.clone()))
        })
    }

    /// Looks for a part of the message. A number also finds the new document
    /// and the one that has the file already.
    pub fn with_result(text: String) -> Filter<Self> {
        let number: Option<i64> = text.trim().parse().ok();
        let text = TextMatch::Contains(text);
        Filter::new(move |reader, _| {
            let message = text.condition(result_column(reader, "message_fold"));
            let shown = Condition::all()
                .add(shows(reader, DOCUMENT))
                .add(shows(reader, DUPLICATE_OF));
            let mut found = Condition::any().add(shown.add(message));
            for column in [DOCUMENT, DUPLICATE_OF] {
                found = found.add_option(number.map(|number| {
                    let is_same = Self::KIND.column(column).eq(number);
                    Condition::all().add(is_same).add(shows(reader, column))
                }));
            }
            found
        })
    }

    fn filter(rule: impl Fn(&Actor) -> Expr + Send + Sync + 'static) -> Filter<Self> {
        Filter::new(move |reader, _| Condition::all().add(rule(reader)))
    }

    /// Takes away what the reader may not know.
    fn show(&mut self, reader: &Actor) {
        self.input = object(&self.input_text);
        self.result = self.result_text.as_deref().map(object);
        let is_own = reader.limited_user().is_none() || self.owner_id == reader.user_id();
        if !is_own {
            // Nobody has looked whether the reader can see this one.
            self.input.remove("document_id");
            self.input.remove("source_path");
            if let Some(result) = &mut self.result {
                result.remove("scan_original");
                result.remove("failed");
            }
        }
        if self.shows_duplicate {
            self.tell_about_the_trash();
        }
        if self.shows_document && self.shows_duplicate {
            return;
        }
        let words = match self.shows_duplicate {
            true => HIDDEN,
            false
                if self
                    .result
                    .as_ref()
                    .and_then(|r| r.get("duplicate_in_trash"))
                    == Some(&Value::Bool(true)) =>
            {
                "A deleted document you cannot see has the same file."
            }
            false => DUPLICATE,
        };
        let message = match self.file_name() {
            Some(name) if is_own => format!("{name}: {words}"),
            _ => words.into(),
        };
        if !is_own {
            self.input.clear();
        }
        if !self.shows_document {
            self.document_id = None;
        }
        if !self.shows_duplicate {
            self.duplicate_of_id = None;
        }
        if let Some(result) = &mut self.result {
            for field in ["error_message", "reason"] {
                if let Some(text) = result.get_mut(field) {
                    *text = message.as_str().into();
                }
            }
            if !self.shows_document {
                result.remove("document_id");
                // It has words of the document.
                result.remove("missing");
            }
            if !self.shows_duplicate {
                result.remove("duplicate_of");
                result.remove("duplicate_in_trash");
            }
        }
        self.result.take_if(|result| result.is_empty());
    }

    /// The user can do something about a duplicate in the trash. The stored
    /// words do not say it, because filters look at them for every reader.
    fn tell_about_the_trash(&mut self) {
        let Some(result) = &mut self.result else {
            return;
        };
        if result.get("duplicate_in_trash") != Some(&Value::Bool(true)) {
            return;
        }
        if self.duplicate_is_active {
            // A restored document or version opens from the document list again.
            result.insert("duplicate_in_trash".into(), false.into());
            return;
        }
        if let Some(Value::String(message)) = result.get_mut("error_message") {
            message.push_str(IN_TRASH);
        }
    }

    /// The file of an import.
    pub fn file_name(&self) -> Option<&str> {
        self.input.get("filename")?.as_str()
    }

    /// What the new document does not have from its file.
    pub fn missing(&self) -> Vec<Text> {
        let result = self.result.as_ref();
        let missing = result.and_then(|result| result.get("missing"));
        missing.map(missing_texts).unwrap_or_default()
    }

    /// Why there is no success.
    pub fn message(&self) -> Option<&str> {
        let result = self.result.as_ref()?;
        let message = result.get("error_message").or_else(|| result.get("reason"));
        message?.as_str()
    }
}

/// The name of a kind, a trigger or a status in words, for example
/// `API Upload`.
pub fn words(name: &str) -> String {
    let words = name.split('_').map(|word| match word {
        "ai" | "api" | "llm" | "ui" => word.to_uppercase(),
        _ => {
            let mut letters = word.chars();
            let first = letters.next().map(|letter| letter.to_ascii_uppercase());
            first.into_iter().chain(letters).collect()
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// What the database has as JSON. The queue has written it.
fn object(text: &str) -> Map<String, Value> {
    serde_json::from_str(text).unwrap_or_default()
}

const DOCUMENT: &str = "document_id";
const DUPLICATE_OF: &str = "duplicate_of_id";

fn never() -> Expr {
    Expr::val(1).eq(0)
}

fn is_own(reader: &Actor) -> Expr {
    TaskRecord::KIND.column("owner_id").eq(reader.user_id())
}

/// A refused import can match a deleted version of an active document. The
/// task records both numbers because a later merge can move the file.
fn matching_duplicate(reader: &Actor, with_trash: bool) -> Condition {
    let document = || TaskRecord::KIND.column(DUPLICATE_OF);
    let file = || TaskRecord::KIND.column("duplicate_file_id");
    let documents = |access| {
        Query::select()
            .expr(Kind::Document.column("id"))
            .from(Alias::new(Kind::Document.place().table))
            .cond_where(access)
            .take()
    };
    let mut files = Query::select()
        .expr(column(FILES, "id"))
        .from(Alias::new(FILES))
        .and_where(column(FILES, "document_id").eq(document()))
        .take();
    // Older records lack the file number. Only someone who can see the
    // document even in the trash may see those results.
    if with_trash {
        let own = documents(reader.condition(Access::Share, Kind::Document));
        return Condition::all()
            .add(document().in_subquery(own))
            .add(file().is_null().or(file().in_subquery(files)));
    }
    let active = Condition::all()
        .add(Kind::Document.column("deleted_at").is_null())
        .add(reader.condition(Access::See, Kind::Document));
    files.and_where(column(FILES, "deleted_at").is_null());
    Condition::all()
        .add(document().in_subquery(documents(active)))
        .add(file().in_subquery(files))
}

/// Whether the reader may know the document in this column. Only the owner of
/// the task still sees the number of one that is gone, because nobody knows who
/// could see it.
fn shows(reader: &Actor, name: &'static str) -> Condition {
    if reader.limited_user().is_none() {
        return Condition::all();
    }
    let id = || TaskRecord::KIND.column(name);
    // It can also be the number of a later version.
    let files = || {
        Query::select()
            .expr(column(FILES, "id"))
            .from(Alias::new(FILES))
            .take()
    };
    let mut shown = Condition::any().add(id().is_null());
    // An uploader can keep the number of their own past import. A refused
    // upload gives no such right to the number of somebody else's document.
    if name == DOCUMENT {
        shown = shown.add(is_own(reader).and(id().not_in_subquery(files())));
    }
    if reader.may(Right::To(Action::View, Kind::Document)) {
        if name == DUPLICATE_OF {
            return shown
                .add(matching_duplicate(reader, true))
                .add(matching_duplicate(reader, false));
        }
        let documents = Query::select()
            .expr(Kind::Document.column("id"))
            .from(Alias::new(Kind::Document.place().table))
            .cond_where(reader.condition(Access::See, Kind::Document))
            .take();
        let mut visible = files();
        visible.and_where(column(FILES, "document_id").in_subquery(documents));
        shown = shown.add(id().in_subquery(visible));
    }
    shown
}

fn shows_input(reader: &Actor) -> Condition {
    let all = Condition::all()
        .add(shows(reader, DOCUMENT))
        .add(shows(reader, DUPLICATE_OF));
    Condition::any().add(is_own(reader)).add(all)
}

/// A file check counts the whole archive. Even the message of a failed
/// check can give the numbers, so apply the same rule to a result search.
fn result_column(reader: &Actor, name: &'static str) -> Expr {
    let value = Kind::Task.column(name);
    if reader.may(Right::ViewGlobalStatistics) {
        return value;
    }
    let other = Kind::Task.column("kind").ne(TaskKind::SanityCheck.name());
    Expr::case(other, value).into()
}

impl Object for TaskRecord {
    const KIND: Kind = Kind::Task;
    type Details = TaskDetails;

    fn columns(reader: &Actor) -> Vec<Column> {
        let mut columns: Vec<_> = [
            "id",
            "task_id",
            "kind",
            "trigger_source",
            "status",
            "created_at",
            "started_at",
            "finished_at",
            "duration_seconds",
            "wait_seconds",
            "is_acknowledged",
            "owner_id",
            DOCUMENT,
            DUPLICATE_OF,
        ]
        .map(|name| Column::stored(Self::KIND, name))
        .into();
        columns.push(Column::computed("input_text", Self::KIND.column("input")));
        columns.push(Column::computed(
            "result_text",
            result_column(reader, "result"),
        ));
        for (name, stored) in [
            ("shows_document", DOCUMENT),
            ("shows_duplicate", DUPLICATE_OF),
        ] {
            let shown = Expr::case(shows(reader, stored), true).finally(false);
            columns.push(Column::computed(name, shown.into()));
        }
        let active = Expr::case(matching_duplicate(reader, false), true).finally(false);
        columns.push(Column::computed("duplicate_is_active", active.into()));
        columns
    }

    fn id(&self) -> i64 {
        self.id
    }

    async fn complete(
        connection: &mut Connection,
        reading: &Reading<'_, Self>,
        tasks: &mut [Self],
    ) -> Result<(), Error> {
        for task in &mut *tasks {
            task.show(reading.actor);
        }
        // A workflow can give a folder task an owner for notifications.
        // Only the actual sender or an administrator can have its original.
        let scans: Vec<_> = tasks
            .iter()
            .filter(|task| {
                task.kind == TaskKind::ConsumeFile
                    && task.finished_at.is_some()
                    && (reading.actor.is_superuser() || task.owner_id == reading.actor.user_id())
            })
            .map(|task| task.id)
            .collect();
        if !scans.is_empty() {
            let mut query = Query::select()
                .column(Alias::new("task_id"))
                .from(Alias::new("depaper_scan_sources"))
                .and_where(
                    connection
                        .system()
                        .id_in_set(Expr::col(Alias::new("task_id")), &scans),
                )
                .take();
            if let Some(user) = reading.actor.limited_user() {
                query.and_where(Expr::col(Alias::new("sender_id")).eq(user));
            }
            let allowed: Vec<(i64,)> = connection.fetch_all(&query).await?;
            for task in &mut *tasks {
                if let Some(result) = &mut task.result {
                    if allowed.contains(&(task.id,)) {
                        result.entry("scan_original").or_insert(true.into());
                    } else {
                        result.remove("scan_original");
                    }
                }
            }
        }
        let ids: Vec<_> = tasks
            .iter()
            .filter_map(|task| task.duplicate_of_id)
            .collect();
        if !reading.details.duplicates || ids.is_empty() {
            return Ok(());
        }
        // The numbers are those that the reader may know.
        let id = Kind::Document.column("id");
        let duplicates = Query::select()
            .exprs(["id", "title", "deleted_at"].map(|name| Kind::Document.column(name)))
            .from(Alias::new(Kind::Document.place().table))
            .and_where(connection.system().id_in_set(id, &ids))
            .take();
        let duplicates: Vec<DuplicateOfTask> = connection.fetch_all(&duplicates).await?;
        for task in tasks {
            let mut found = duplicates.iter();
            let found = found.find(|found| Some(found.id) == task.duplicate_of_id);
            task.duplicate = found.cloned();
        }
        Ok(())
    }
}

/// The tasks whose results a user has seen.
pub enum SeenTasks<'a> {
    /// One number that is wrong refuses all of them.
    These(&'a [i64]),
    /// All tasks that pass the filters. The ones that somebody has noted before
    /// do not count.
    Matching(Vec<Filter<TaskRecord>>),
}

impl Archive {
    /// Name, storage ID and checksum of the original scan. Other readers can
    /// see tasks without owners, but only an administrator can have those files.
    pub async fn original_scan(
        &self,
        actor: &Actor,
        id: i64,
    ) -> Result<(String, String, String), Error> {
        let task = self.get::<TaskRecord>(actor, id, false).await?.object;
        if !actor.is_superuser() && (task.owner_id.is_none() || task.owner_id != actor.user_id()) {
            return Err(Error::NotFound);
        }
        let source = Query::select()
            .columns(["storage_id", "checksum", "sender_id"].map(Alias::new))
            .from(Alias::new("depaper_scan_sources"))
            .and_where(Expr::col(Alias::new("task_id")).eq(id))
            .take();
        let mut connection = self.database().connection().await?;
        let (stored, checksum, sender): (String, String, Option<i64>) = connection
            .fetch_optional(&source)
            .await?
            .ok_or(Error::NotFound)?;
        if !actor.is_superuser() && (sender.is_none() || sender != actor.user_id()) {
            return Err(Error::NotFound);
        }
        let name = task.file_name().unwrap_or("scan").to_owned();
        Ok((name, stored, checksum))
    }

    /// Takes back pending readings and explicitly selected page operations.
    /// A superuser can include tasks of other users in the same request.
    pub async fn cancel_tasks(
        &self,
        actor: &Actor,
        ids: Option<&[i64]>,
        everyone: bool,
    ) -> Result<u64, Error> {
        for action in [Action::View, Action::Change] {
            actor.require(Right::To(action, Kind::Task))?;
        }
        if actor.user_id().is_none() || (everyone && !actor.is_superuser()) {
            return Err(not_allowed());
        }
        let count = repeated(|| async {
            let mut transaction = self.database().begin().await?;
            let table = || Alias::new(Kind::Task.place().table);
            let column = |name| Kind::Task.column(name);
            let mut selected = Condition::all();
            if !everyone {
                selected = selected.add(is_own(actor));
            }
            if let Some(ids) = ids {
                selected = selected.add(transaction.system().id_in_set(column("id"), ids));
            }
            let reason = "This task was canceled before it started.";
            let readings = selected
                .clone()
                .add(column("kind").eq(TaskKind::ReprocessDocument.name()));
            let mut count = revoke_pending(&mut transaction, readings, reason).await?;
            if ids.is_some() {
                let waiting = Query::select()
                    .column(Asterisk)
                    .from(table())
                    .cond_where(selected.clone())
                    .and_where(column("status").eq(TaskStatus::Pending.name()))
                    .and_where(column("kind").eq(TaskKind::BulkUpdate.name()))
                    .lock(LockType::Update)
                    .take();
                let tasks: Vec<Task> = transaction.fetch_all(&waiting).await?;
                for task in tasks {
                    if let Some(assignment) = pages::Assignment::of(&task) {
                        let one = Condition::all().add(column("id").eq(task.id));
                        let changed = revoke_pending(&mut transaction, one, reason).await?;
                        if changed != 0 {
                            pages::failed(&mut transaction, &task, &assignment, reason).await?;
                            count += changed;
                        }
                    }
                }
            }
            transaction.commit().await?;
            Ok::<_, Error>(count)
        })
        .await?;
        if count != 0 {
            self.ring();
            self.task_bell().ring();
        }
        Ok(count)
    }

    /// Notes that a user has seen the results of these tasks. Returns how many
    /// they are.
    pub async fn acknowledge_tasks(
        &self,
        actor: &Actor,
        tasks: SeenTasks<'_>,
    ) -> Result<u64, Error> {
        for action in [Action::View, Action::Change] {
            actor.require(Right::To(action, Kind::Task))?;
        }
        let mut transaction = self.database().begin().await?;
        let id = || Kind::Task.column("id");
        let usable = || actor.condition(Access::Change, Kind::Task);
        let ids: Vec<i64> = match tasks {
            SeenTasks::These(tasks) => {
                let found = Query::select()
                    .expr(id().count())
                    .from(Alias::new(Kind::Task.place().table))
                    .cond_where(usable())
                    .and_where(transaction.system().id_in_set(id(), tasks))
                    .take();
                let (found,): (i64,) = transaction.fetch_one(&found).await?;
                // A repeated number counts once here.
                if found.unsigned_abs() != tasks.len() as u64 {
                    return Err(Problems::one("tasks", Text::TasksNotUnique).into());
                }
                tasks.to_vec()
            }
            SeenTasks::Matching(filters) => {
                let mut found = filtered(&mut transaction, actor, &filters).await?;
                found
                    .expr(id())
                    .cond_where(usable())
                    .and_where(Kind::Task.column("is_acknowledged").eq(false));
                let found: Vec<(i64,)> = transaction.fetch_all(&found).await?;
                found.into_iter().map(|(id,)| id).collect()
            }
        };
        if !ids.is_empty() {
            let update = Query::update()
                .table(Alias::new(Kind::Task.place().table))
                .value(Alias::new("is_acknowledged"), true)
                .and_where(transaction.system().id_in_set(id(), &ids))
                .take();
            transaction.execute(&update).await?;
        }
        transaction.commit().await?;
        Ok(ids.len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_becomes_words() {
        for (name, expected) in [
            ("consume_file", "Consume File"),
            ("api_upload", "API Upload"),
            ("web_ui", "Web UI"),
            ("llm_index", "LLM Index"),
            ("success", "Success"),
        ] {
            assert_eq!(words(name), expected);
        }
    }
}
