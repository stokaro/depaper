//! Documents. `docs/documents.md` explains the rules behind a change.

pub(crate) mod files;
mod filters;
mod search;
mod selection;

use axum::Json;
use depaper_core::{
    CustomValue, Document, DocumentDetails, DocumentInput, Duplicate, FieldValue, Found, Kind,
    Note, Order, SharingInput, Text, Version,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::api::{
    Body, Call, Changed, Deleted, Endpoint, Failure, Fields, Filters, Input, Parameter, Permission,
    Query, Resource, Target, common_parameters, digits, is_wanted, readable, sharing,
};

/// The characters of `content` with `truncate_content`.
const BEGINNING: u32 = 550;

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Document")]
pub(crate) struct DocumentJson {
    id: i64,
    title: String,
    /// The text of the newest version, or of the one in the parameter `version`
    content: String,
    correspondent: Option<i64>,
    document_type: Option<i64>,
    storage_path: Option<i64>,
    tags: Vec<i64>,
    /// The date of the document
    #[schemars(extend("format" = "date"))]
    created: String,
    /// The same as `created`, for old clients
    #[schemars(extend("format" = "date", "deprecated" = true))]
    created_date: String,
    #[schemars(extend("format" = "date-time"))]
    added: String,
    #[schemars(extend("format" = "date-time"))]
    modified: String,
    /// Null outside of the trash
    #[schemars(extend("format" = "date-time"))]
    deleted_at: Option<String>,
    archive_serial_number: Option<i64>,
    /// The name of the file at the upload
    original_file_name: Option<String>,
    /// Null without an archive file
    archived_file_name: Option<String>,
    /// The type of the original
    mime_type: String,
    /// Null for a file without pages
    page_count: Option<i32>,
    /// Null, because only main documents have an address
    root_document: Option<i64>,
    /// Missing with `permissions`
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool")]
    is_shared_by_requester: Option<bool>,
    /// The oldest one first. Empty without the permission to view notes.
    notes: Vec<NoteJson>,
    custom_fields: Vec<FieldValueJson>,
    /// Other documents with the same file, also in the trash. Always empty in a
    /// list.
    duplicate_documents: Vec<DuplicateJson>,
    /// The newest one first
    versions: Vec<VersionJson>,
    /// Only in a list with a search
    #[serde(rename = "__search_hit__", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "search::HitJson")]
    search_hit: Option<search::HitJson>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DocumentNote")]
struct NoteJson {
    id: i64,
    note: String,
    /// `plain` or `markdown`
    format: String,
    #[schemars(extend("format" = "date-time"))]
    created: String,
    /// Null if the account is gone, or if the user may not see it
    user: Option<NoteUserJson>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DocumentNoteUser")]
struct NoteUserJson {
    id: i64,
    username: String,
    /// The names are missing without the permission to view users.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String")]
    first_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String")]
    last_name: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DocumentCustomField")]
struct FieldValueJson {
    /// The ID of the custom field
    field: i64,
    #[schemars(with = "FieldValueSchema")]
    value: Value,
}

/// What a value can be. The type of the custom field decides.
#[derive(JsonSchema)]
#[schemars(inline)]
#[expect(dead_code, reason = "it is only a description")]
struct FieldValueSchema(
    #[schemars(extend(
        "type" = null,
        "nullable" = true,
        "anyOf" = [
            { "type": "string" },
            { "type": "boolean" },
            { "type": "number" },
            { "type": "array", "items": { "type": "integer" } },
        ],
    ))]
    String,
);

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DuplicateDocument")]
struct DuplicateJson {
    id: i64,
    title: String,
    #[schemars(extend("format" = "date-time"))]
    deleted_at: Option<String>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DocumentVersion")]
struct VersionJson {
    id: i64,
    /// Whether it is the first file. It has the ID of the document.
    is_root: bool,
    /// Null for the first file
    version_index: Option<i32>,
    version_label: Option<String>,
    #[schemars(extend("format" = "date-time"))]
    added: String,
    /// SHA-256 of the original
    checksum: String,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "RootDocument")]
struct RootJson {
    root_id: i64,
}

pub(super) fn endpoints() -> [Endpoint<Call>; 7] {
    let permission = Permission::ByMethod(Kind::Document);
    let list = Endpoint::new(Document::PATHS[0], permission)
        .get("list", selection::list)
        .parameters(selection::parameters());
    let [_, one] = readable::<Document>();
    let parameters = || common_parameters::<Document>(Target::One);
    let one = one
        .put("update", update)
        .parameters(parameters())
        .patch("partial_update", update)
        .parameters(parameters())
        .delete("destroy", trash);
    let root = Endpoint::new("documents/{id}/root/", permission).get("retrieve", root);
    let [download, preview, thumbnail] = files::endpoints();
    let counts = selection::endpoint();
    [list, one, root, download, preview, thumbnail, counts]
}

async fn update(
    call: Call,
    body: Body<DocumentRequest>,
) -> Result<Json<Changed<Document>>, Failure> {
    let id = call.request.id()?;
    let details = DocumentDetails {
        // Only `GET` shows them.
        duplicates: false,
        ..Document::details(&call.request.query, Target::One)?
    };
    let archive = &call.request.state.archive;
    let opened = archive.open::<Document>(&call.actor, id).await?;
    let request = body.read(&call.request).await?;
    if let Some(fields) = &request.custom_fields {
        check_custom_fields(opened.current(), fields)?;
    }
    let written = opened.change(&request.input, &request.sharing, details);
    Changed::new(written.await?, &call).map(Json)
}

async fn trash(call: Call) -> Result<Deleted, Failure> {
    let id = call.request.id()?;
    let archive = &call.request.state.archive;
    archive.move_to_trash(&call.actor, id).await?;
    Ok(Deleted)
}

async fn root(call: Call) -> Result<Json<RootJson>, Failure> {
    let id = call.request.id()?;
    let archive = &call.request.state.archive;
    let root_id = archive.document_of_file(&call.actor, id).await?;
    Ok(Json(RootJson { root_id }))
}

struct DocumentRequest {
    input: DocumentInput,
    sharing: SharingInput,
    /// The IDs of the fields, and their values
    custom_fields: Option<Vec<(i64, Value)>>,
}

impl Input for DocumentRequest {
    fn name() -> String {
        "Document".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let mut reference = |name| fields.field(name).required().or_null(|field| field.id());
        let correspondent_id = reference("correspondent");
        let document_type_id = reference("document_type");
        let storage_path_id = reference("storage_path");
        let title = fields.field("title").text_or_empty(Document::LONGEST_TITLE);
        let created = fields.field("created").date();
        let created_date = fields.field("created_date").date();
        let remove_inbox_tags = fields
            .field("remove_inbox_tags")
            .or_null(|field| field.boolean());
        let custom_fields = fields.field("custom_fields").objects(|fields| {
            let field = fields.field("field").required().id();
            let value = fields.field("value").any();
            (field.unwrap_or_default(), value.unwrap_or_default())
        });
        Self {
            input: DocumentInput {
                title,
                content: fields.field("content").long_text(),
                created: created.or(created_date),
                correspondent_id,
                document_type_id,
                storage_path_id,
                archive_serial_number: fields
                    .field("archive_serial_number")
                    .number_or_null(0..=Document::LARGEST_SERIAL_NUMBER),
                tags: fields.field("tags").required().ids(),
                remove_inbox_tags: remove_inbox_tags.flatten().unwrap_or(false),
            },
            sharing: sharing(fields),
            custom_fields,
        }
    }
}

/// Clients send a whole document back. So the current values are fine, and any
/// other ones must not get lost silently.
fn check_custom_fields(current: &Found<Document>, fields: &[(i64, Value)]) -> Result<(), Failure> {
    let current = &current.object.custom_fields;
    let is_current = |(field, value): &(i64, Value)| {
        let current = current.iter().find(|current| current.field_id == *field);
        current.is_some_and(|current| is_same(&value_json(current.value.clone()), value))
    };
    if fields.len() == current.len() && fields.iter().all(is_current) {
        return Ok(());
    }
    let problem = "Depaper cannot change custom fields yet. Leave this field out of the request.";
    Err(Failure::Invalid(Map::from_iter([(
        "custom_fields".into(),
        json!([problem]),
    )])))
}

/// A client can write 3.0 as 3.
fn is_same(one: &Value, other: &Value) -> bool {
    match (one.as_f64(), other.as_f64()) {
        (Some(one), Some(other)) => one.total_cmp(&other).is_eq(),
        _ => one == other,
    }
}

fn value_json(value: Option<CustomValue>) -> Value {
    match value {
        None => Value::Null,
        Some(CustomValue::Text(text)) => text.into(),
        Some(CustomValue::Date(date)) => date.to_string().into(),
        Some(CustomValue::Boolean(value)) => value.into(),
        Some(CustomValue::Integer(number)) => number.into(),
        Some(CustomValue::Number(number)) => number.into(),
        Some(CustomValue::Documents(ids)) => ids.into(),
    }
}

impl Resource for Document {
    const PATHS: [&'static str; 2] = ["documents/", "documents/{id}/"];
    type Json = DocumentJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = filters::ORDERS;
    const DEFAULT_ORDER: &'static [Order<Self>] =
        &[Self::BY_CREATED.descending(), Self::BY_ID.descending()];
    const SELECTS_FIELDS: bool = true;
    const FIXED_FIELD: Option<&'static str> = Some("__search_hit__");

    fn json(self, call: &Call) -> Result<DocumentJson, Failure> {
        let has_permissions = call.is_change() || call.request.query.is_on("full_perms");
        let first = self.first_file();
        let archived = first.is_some_and(|file| file.archive_path.is_some());
        let archived_file_name = archived.then(|| self.file_name("pdf"));
        let created = self.created.to_string();
        let id = self.id;
        Ok(DocumentJson {
            id,
            original_file_name: first.and_then(|file| file.original_name.clone()),
            mime_type: first.map(|file| file.mime_type.clone()).unwrap_or_default(),
            archived_file_name,
            title: self.title,
            content: self.content,
            correspondent: self.correspondent_id,
            document_type: self.document_type_id,
            storage_path: self.storage_path_id,
            tags: self.tags,
            created_date: created.clone(),
            created,
            added: call.local_time(self.added_at),
            modified: call.local_time(self.modified_at),
            deleted_at: self.deleted_at.map(|time| call.local_time(time)),
            archive_serial_number: self.archive_serial_number,
            page_count: self.page_count,
            root_document: None,
            is_shared_by_requester: (!has_permissions).then_some(self.is_shared_by_reader),
            notes: self
                .notes
                .into_iter()
                .map(|note| NoteJson::new(note, call))
                .collect(),
            custom_fields: self
                .custom_fields
                .into_iter()
                .map(FieldValueJson::from)
                .collect(),
            duplicate_documents: self
                .duplicates
                .into_iter()
                .map(|duplicate| DuplicateJson::new(duplicate, call))
                .collect(),
            versions: self
                .versions
                .into_iter()
                .map(|version| VersionJson::new(version, id, call))
                .collect(),
            search_hit: self.hit.map(search::HitJson::from),
        })
    }

    fn filters(filters: &mut Filters<'_, Self>) {
        filters::read(filters);
    }

    fn details(query: &Query, target: Target) -> Result<DocumentDetails, Failure> {
        let is_one = target == Target::One;
        let version = query.get("version").filter(|_| is_one);
        let version = version.map(|version| digits(version).ok_or_else(Failure::not_found));
        Ok(DocumentDetails {
            text: match query.is_on("truncate_content") {
                _ if !is_wanted(query, "content") => Text::None,
                true => Text::Beginning(BEGINNING),
                false => Text::All,
            },
            version: version.transpose()?,
            duplicates: is_one && is_wanted(query, "duplicate_documents"),
        })
    }

    fn parameters(target: Target) -> Vec<Parameter> {
        let text = format!("Shortens `content` to {BEGINNING} characters");
        let mut parameters = vec![Parameter::boolean("truncate_content", text)];
        if target == Target::One {
            let text = "The ID of the version that `content` and `page_count` belong to";
            parameters.push(Parameter::number("version", text));
        }
        parameters
    }
}

impl NoteJson {
    fn new(note: Note, call: &Call) -> Self {
        Self {
            id: note.id,
            note: note.content,
            format: note.format,
            created: call.local_time(note.created_at),
            user: note.author.map(|author| {
                let [first_name, last_name] = match author.names {
                    Some(names) => names.map(Some),
                    None => [None, None],
                };
                NoteUserJson {
                    id: author.id,
                    username: author.username,
                    first_name,
                    last_name,
                }
            }),
        }
    }
}

impl From<FieldValue> for FieldValueJson {
    fn from(field: FieldValue) -> Self {
        Self {
            field: field.field_id,
            value: value_json(field.value),
        }
    }
}

impl DuplicateJson {
    fn new(duplicate: Duplicate, call: &Call) -> Self {
        Self {
            id: duplicate.id,
            title: duplicate.title,
            deleted_at: duplicate.deleted_at.map(|time| call.utc_time(time)),
        }
    }
}

impl VersionJson {
    fn new(version: Version, document: i64, call: &Call) -> Self {
        Self {
            id: version.id,
            is_root: version.id == document,
            version_index: (version.id != document).then_some(version.version_number),
            version_label: version.version_label,
            added: call.utc_time(version.added_at),
            checksum: version.checksum,
        }
    }
}
