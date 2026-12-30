//! Documents. `docs/documents.md` explains the rules behind a change.

mod bulk;
pub(crate) mod bulk_download;
mod chat;
mod counts;
mod email;
pub(crate) mod files;
mod filters;
mod history;
pub(crate) mod long;
mod metadata;
mod notes;
mod ocr;
mod pages;
mod search;
mod selection;
mod suggestions;
mod versions;

use axum::Json;
use depaper_core::{
    CustomValue, Document, DocumentDetails, DocumentInput, Duplicate, FieldValue, Kind, Note,
    Order, SharingInput, Text, Version,
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use crate::api::{
    Body, Call, Changed, Deleted, Endpoint, Failure, Fields, Filters, Input, Parameter, Permission,
    Query, Resource, Target, common_parameters, digits, is_wanted, readable, sharing,
};

/// The parameter of a change that must not overwrite another one.
const UNCHANGED_SINCE: &str = "unchanged_since";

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
    /// Null, because only main documents have an address. In the trash, a version
    /// that was deleted alone has the ID of its document here.
    root_document: Option<i64>,
    /// Missing with `permissions`
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(with = "bool")]
    is_shared_by_requester: Option<bool>,
    /// The oldest one first. Empty without the permission to view notes.
    notes: Vec<NoteJson>,
    custom_fields: Vec<FieldValueJson>,
    /// Other documents with the same file that you can see, also those in your
    /// trash. Always empty in a list.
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
    /// The type of the original. The one of the document belongs to the first
    /// file. Only Depaper has it.
    mime_type: String,
    /// Whether clients get the archive file of this version. Only Depaper has
    /// it.
    has_archive_version: bool,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "RootDocument")]
struct RootJson {
    root_id: i64,
}

pub(super) fn endpoints() -> [Endpoint<Call>; 31] {
    let permission = Permission::ByMethod(Kind::Document);
    let list = Endpoint::new(Document::PATHS[0], permission)
        .get("list", selection::list)
        .plain_failures()
        .parameters(selection::parameters());
    let [_, one] = readable::<Document>();
    let parameters = || {
        let mut parameters = common_parameters::<Document>(Target::One);
        let text = "The `modified` that the client knows. If the document changed since, the \
                    answer is 409, and nothing changes. Only Depaper has it.";
        parameters.push(Parameter::time(UNCHANGED_SINCE, text));
        parameters
    };
    let one = one
        .put("update", update)
        .parameters(parameters())
        .patch("partial_update", update)
        .parameters(parameters())
        .delete("destroy", trash);
    let root = Endpoint::new("documents/{id}/root/", permission).get("retrieve", root);
    let [download, preview, thumbnail] = files::endpoints();
    let counts = selection::endpoint();
    let numbers = counts::endpoint();
    let next = Endpoint::new("documents/next_asn/", permission).get("next_asn_retrieve", next);
    let version = versions::endpoint();
    let metadata = metadata::endpoint();
    let suggestions = suggestions::endpoint();
    let notes = notes::endpoint();
    let history = history::endpoint();
    let [bulk, delete, reprocess] = bulk::endpoints();
    let [ocr, ocr_bulk] = ocr::endpoints();
    let files = bulk_download::endpoint();
    let [rotate, edit, unlock, edit_one, unlock_one, merge, join] = pages::endpoints();
    let [send, send_one] = email::endpoints();
    [
        list,
        one,
        next,
        root,
        download,
        preview,
        thumbnail,
        counts,
        numbers,
        version,
        metadata,
        suggestions,
        suggestions::ai_endpoint(),
        chat::endpoint(),
        notes,
        history,
        bulk,
        delete,
        reprocess,
        ocr,
        ocr_bulk,
        rotate,
        edit,
        unlock,
        edit_one,
        unlock_one,
        merge,
        join,
        send,
        send_one,
        files,
    ]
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
    let unchanged_since = call.request.time(UNCHANGED_SINCE)?;
    let archive = &call.request.state.archive;
    let opened = archive.open::<Document>(&call.actor, id).await?;
    let mut request = body.read(&call.request).await?;
    request.input.unchanged_since = unchanged_since;
    let shown = (details, call.request.query.is_on("user_access"));
    let written = opened.change(&request.input, &request.sharing, shown);
    Changed::new(written.await?, &call).map(Json)
}

async fn trash(call: Call) -> Result<Deleted, Failure> {
    let id = call.request.id()?;
    let archive = &call.request.state.archive;
    archive.move_to_trash(&call.actor, id).await?;
    Ok(Deleted)
}

async fn next(call: Call) -> Result<Json<i64>, Failure> {
    let archive = &call.request.state.archive;
    Ok(Json(archive.next_serial_number(&call.actor).await?))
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
        // Clients send back the tags that they know, so a tag that the user
        // cannot see goes away only by its ID in here.
        let remove_tags = fields.field("remove_tags").or_null(|field| field.ids());
        let custom_fields = fields.field("custom_fields").rows(|fields| {
            let field = fields.field("field").required().id();
            let value = fields.field("value").required().any();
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
                remove_tags: remove_tags.flatten().unwrap_or_default(),
                expected_removed_tags: fields.field("expected_removed_tags")
                    .about("Only these tags may be removed, including descendants. A further removal returns 409.")
                    .ids().map(|ids| ids.into_iter().collect()),
                custom_fields,
                unchanged_since: None,
            },
            sharing: sharing(fields),
        }
    }
}

impl Resource for Document {
    const PATHS: [&'static str; 2] = ["documents/", "documents/{id}/"];
    type Json = DocumentJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = filters::ORDERS;
    const MORE_ORDERS: &'static [&'static str] = &["custom_field_<id>"];
    const DEFAULT_ORDER: &'static [Order<Self>] =
        &[Self::BY_CREATED.descending(), Self::BY_ID.descending()];
    const SELECTS_FIELDS: bool = true;
    const FIXED_FIELD: Option<&'static str> = Some("__search_hit__");

    fn other_order(name: &str) -> Result<Option<Order<Self>>, crate::texts::Text> {
        filters::field_order(name)
    }

    fn json(self, call: &Call) -> Result<DocumentJson, Failure> {
        let has_permissions = call.is_change() || call.request.query.is_on("full_perms");
        let deleted = self.deleted_version.as_ref();
        let root_document = deleted.map(|version| version.document_id);
        let first = deleted.or_else(|| self.first_file());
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
            root_document,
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
                .map(|version| VersionJson::new(version, root_document.unwrap_or(id), call))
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
                false if !is_one => Text::Page,
                false => Text::All,
            },
            version: version.transpose()?,
            duplicates: if is_one {
                is_wanted(query, "duplicate_documents")
            } else {
                query.get("fields").is_some_and(|fields| {
                    fields
                        .split(',')
                        .any(|name| name.trim() == "duplicate_documents")
                })
            },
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
            value: field.value.as_ref().map_or(Value::Null, CustomValue::json),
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
            mime_type: version.mime_type,
            has_archive_version: version.archive_path.is_some(),
        }
    }
}
