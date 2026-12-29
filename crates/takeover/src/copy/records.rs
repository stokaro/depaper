//! The history, the records of background work and the saved settings.

use std::collections::HashMap;

use depaper_database::{FromRow, System, folded};
use serde::de::IgnoredAny;
use serde_json::{Map, json};

use super::{Copy, Known, kind as kind_of, row};
use crate::Error;
use crate::exported::EXTRAS;
use crate::old::{CONFIGURATION, Column, Kind, Task, expression};
use crate::portion::Portion;

type Json = serde_json::Value;

/// The fields of a result that Depaper keeps. The old record of a failed task
/// also has a trace of the program, which must not get into Depaper.
const RESULT_FIELDS: [&str; 8] = [
    "document_id",
    "reason",
    "duplicate_of",
    "duplicate_in_trash",
    "error_type",
    "error_message",
    "operation",
    "document_count",
];

#[derive(FromRow)]
struct Entry {
    id: i64,
    /// Empty if the database does not know the kind of the object.
    app: Option<String>,
    model: Option<String>,
    object: String,
    description: String,
    action: i64,
    recorded_at: i64,
    actor_id: Option<i64>,
    remote_address: Option<String>,
    changes: Option<String>,
    /// Only in an export of Depaper, for an entry that is not about a document as a whole.
    own_kind: Option<String>,
    own_document: Option<i64>,
    own_field: Option<i64>,
}

impl Copy<'_, '_> {
    pub async fn records(&mut self) -> Result<(), Error> {
        self.history().await?;
        self.each("ORDER BY id", |known, portion, task: Task| {
            add_task(known, portion, task);
            Ok(())
        })
        .await?;
        self.configuration().await
    }

    async fn history(&mut self) -> Result<(), Error> {
        let (system, is_own) = (self.old.system(), self.is_own);
        let own = |name, kind| match is_own {
            true => format!(
                "(SELECT CAST(value AS {kind}) FROM {EXTRAS} \
                 WHERE model = 'auditlog.logentry' AND pk = entry.id AND name = '{name}')"
            ),
            false => match (kind, system) {
                ("TEXT", System::MariaDb) => "CAST(NULL AS CHAR)".into(),
                _ => format!("CAST(NULL AS {kind})"),
            },
        };
        let sql = format!(
            "SELECT CAST(entry.id AS BIGINT) AS id, CAST(app_label AS TEXT) AS app, \
             CAST(model AS TEXT) AS model, CAST(object_pk AS TEXT) AS object, \
             CAST(object_repr AS TEXT) AS description, CAST(action AS BIGINT) AS action, \
             {} AS recorded_at, CAST(actor_id AS BIGINT) AS actor_id, {} AS remote_address, \
             {} AS changes, {} AS own_kind, {} AS own_document, {} AS own_field \
             FROM auditlog_logentry AS entry \
             LEFT JOIN django_content_type AS type ON type.id = entry.content_type_id \
             ORDER BY entry.id",
            expression(system, "timestamp", Kind::Time),
            expression(system, "remote_addr", Kind::Address),
            expression(system, "changes", Kind::Json),
            own("object_kind", "TEXT"),
            own("document", "BIGINT"),
            own("field", "BIGINT"),
        );
        self.each_of(sql, |known, portion, entry: Entry| {
            let action = match entry.action {
                0 => "create",
                1 => "update",
                2 => "delete",
                _ => {
                    known.leave_out("history entries that are not about a change");
                    return Ok(());
                }
            };
            let kind = entry.app.zip(entry.model);
            let kind = kind.and_then(|(app, model)| kind_of(&app, &model));
            let kind = entry.own_kind.clone().or(kind.map(str::to_owned));
            let object = kind.zip(entry.object.parse::<i64>().ok());
            let Some((kind, object)) = object else {
                known.leave_out("history entries about objects that Depaper does not have");
                return Ok(());
            };
            let (document, field) = match &*kind {
                _ if entry.own_kind.is_some() => (entry.own_document, entry.own_field),
                // The document can be gone, and the entry stays.
                "document" => (
                    Some(known.files.get(&object).copied().unwrap_or(object)),
                    None,
                ),
                "custom_field_value" => known.values.get(&object).copied().unzip(),
                _ => (None, None),
            };
            let changes = match &*kind {
                _ if is_own => entry.changes.unwrap_or_else(|| "{}".into()),
                "custom_field_value" => {
                    let name = field.and_then(|field| known.fields.get(&field));
                    value_change(name.map(|(name, _)| name.as_str()), &entry.description)
                }
                "document" => with_tag_ids(entry.changes, &known.tag_names),
                _ => entry.changes.unwrap_or_else(|| "{}".into()),
            };
            portion.add(
                "depaper_history_entries",
                row! {
                    id: entry.id,
                    object_kind: kind,
                    object_id: object,
                    document_id: document,
                    field_id: field,
                    action: action,
                    recorded_at: entry.recorded_at,
                    actor_id: known.reference("user", entry.actor_id),
                    remote_address: entry.remote_address,
                    changes: changes,
                },
            );
            Ok(())
        })
        .await
    }

    /// The old table has one row with a column for each setting.
    async fn configuration(&mut self) -> Result<(), Error> {
        let system = self.old.system();
        let mut portion = Portion::default();
        for Column { name, kind, .. } in CONFIGURATION.columns {
            let value = expression(system, name, *kind);
            let sql = format!(
                "SELECT {value} FROM {} ORDER BY id LIMIT 1",
                CONFIGURATION.name
            );
            let value = match kind {
                Kind::Bool => self.first::<bool>(sql).await?.map(Json::from),
                Kind::Int => self.first::<i64>(sql).await?.map(Json::from),
                Kind::Float => self.first::<f64>(sql).await?.map(Json::from),
                // The order and the spelling can have a meaning, so the text
                // stays as it is.
                Kind::Json => {
                    let text = self.first::<String>(sql).await?;
                    let Some(text) = text.filter(|text| text != "null") else {
                        continue;
                    };
                    if !is_json(&text) {
                        tracing::warn!("not taken over: the setting {name}, which is not JSON");
                        continue;
                    }
                    portion.add("depaper_configuration", row! { name: *name, value: text, });
                    continue;
                }
                _ => self.first::<String>(sql).await?.map(Json::from),
            };
            match value {
                None => {}
                Some(Json::String(stored))
                    if self.credentials.is_protected()
                        && matches!(
                            *name,
                            "llm_api_key" | "llm_embedding_api_key" | "remote_ocr_api_key"
                        ) =>
                {
                    // This is a sealed database value already, not a quoted JSON string.
                    portion.add("depaper_configuration", row! {name:*name, value:stored,});
                }
                Some(Json::Null) => {
                    tracing::warn!("not taken over: the setting {name}, which is not a number");
                }
                Some(value) => portion.add(
                    "depaper_configuration",
                    row! { name: *name, value: value.to_string(), },
                ),
            }
        }
        self.writer.write(portion).await
    }

    async fn first<T: 'static>(&mut self, sql: String) -> Result<Option<T>, Error>
    where
        (Option<T>,): depaper_database::Record,
    {
        let rows = self.old.all::<(Option<T>,)>(sql).await?;
        Ok(rows.into_iter().next().and_then(|(value,)| value))
    }
}

/// The old entry about a custom field value has the names of columns. The API
/// shows the name of the field and the value, which are in the description,
/// such as "Amount : EUR12.50".
fn value_change(name: Option<&str>, description: &str) -> String {
    let split = name.and_then(|name| {
        let value = description.strip_prefix(name)?.strip_prefix(" : ")?;
        Some((name, value))
    });
    let (name, value) = split
        .or_else(|| description.split_once(" : "))
        .unwrap_or((name.unwrap_or_default(), description));
    let change = json!({ "type": "custom_field", "field": name, "value": value });
    json!({ "custom_fields": change }).to_string()
}

/// The changes of a document as they are. Only the names of tags get IDs, because
/// Depaper asks by the ID whether a reader may see the name. It has to look them
/// up now: later, somebody could give a tag of their own a name, and see whether
/// the history has it. A name that no tag has, or more than one, gets no ID, and
/// then only superusers see it.
fn with_tag_ids(changes: Option<String>, tags: &HashMap<String, Option<i64>>) -> String {
    let Some(text) = changes else {
        return "{}".into();
    };
    let mut changes: Map<String, Json> = match text.contains("m2m") {
        true => serde_json::from_str(&text).unwrap_or_default(),
        // The spelling of the others stays.
        false => return text,
    };
    let Some(change) = changes.get_mut("tags").and_then(Json::as_object_mut) else {
        return text;
    };
    let names = change.get("objects").and_then(Json::as_array);
    let id = |name: &Json| *tags.get(name.as_str()?)?;
    let ids: Vec<Option<i64>> = names.into_iter().flatten().map(id).collect();
    change.insert("ids".into(), json!(ids));
    Json::Object(changes).to_string()
}

/// Whether a text is JSON. It does not have to be one that Rust can hold, such
/// as a file name with bytes that are not Unicode.
fn is_json(text: &str) -> bool {
    serde_json::from_str::<IgnoredAny>(text).is_ok()
}

fn add_task(known: &mut Known, portion: &mut Portion, task: Task) {
    let input: Map<String, Json> = serde_json::from_str(&task.input_data).unwrap_or_default();
    let old_result = task.result_data.filter(|text| text != "null");
    let mut result = match old_result.as_deref().map(serde_json::from_str::<Map<_, _>>) {
        None => Map::new(),
        Some(Ok(result)) => result,
        Some(Err(_)) => {
            known.leave_out("results of tasks that are not readable");
            Map::new()
        }
    };
    let fields = result.len();
    result.retain(|field, _| {
        let is_known = RESULT_FIELDS.contains(&field.as_str());
        if !is_known && field != "traceback" {
            known.leave_out("unknown fields in the results of tasks");
        }
        is_known
    });
    // The spelling stays as it is if the whole result does.
    let mut text_of_result = old_result.filter(|_| result.len() == fields && fields > 0);
    let mut status = task.status;
    // Nothing continues the work of the old installation.
    if matches!(status.as_str(), "pending" | "started") {
        known.change("tasks that had not ended, which are failed now");
        text_of_result = None;
        status = "failure".into();
        let message = "The task did not end before the change to Depaper.";
        result.insert("error_message".into(), message.into());
    }
    let text = |field: Option<&Json>| field.and_then(Json::as_str).map(folded);
    let number = |field: &str| result.get(field).and_then(Json::as_i64);
    let message = result.get("error_message").or_else(|| result.get("reason"));
    portion.add(
        "depaper_tasks",
        row! {
            id: task.id,
            task_id: task.task_id,
            kind: task.task_type,
            trigger_source: task.trigger_source,
            status: status,
            created_at: task.date_created,
            started_at: task.date_started,
            finished_at: task.date_done,
            duration_seconds: task.duration_seconds,
            wait_seconds: task.wait_time_seconds,
            file_name_fold: text(input.get("filename")),
            message_fold: text(message),
            document_id: number("document_id"),
            duplicate_of_id: number("duplicate_of"),
            input: task.input_data,
            result: text_of_result
                .or_else(|| (!result.is_empty()).then(|| Json::Object(result).to_string())),
            attempt: 1,
            is_acknowledged: task.acknowledged,
            owner_id: known.owner_or_superuser(task.owner_id),
        },
    );
}
