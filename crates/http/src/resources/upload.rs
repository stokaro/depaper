//! The upload of a new document, and of a new version of one.
//! `docs/imports.md` explains what happens after the answer.

use axum::Json;
use depaper_core::{
    Action, Document, Import, ImportTarget, ImportValues, Kind, Right, Trigger, Version,
};
use serde_json::Value;

use crate::api::{
    Body, Call, Endpoint, Failure, Fields, File, IDEMPOTENCY_KEY, Input, Parameter, Permission,
    digits,
};
use crate::texts::Text;

/// The field with the file.
const FILE: &str = "document";
/// The size of the file that the client wants to send, in bytes.
const SIZE: &str = "file_size";

pub(super) fn endpoints() -> [Endpoint<Call>; 3] {
    let permission = Permission::Always(Right::To(Action::Add, Kind::Document));
    let parameters = || {
        vec![Parameter::header(
            IDEMPOTENCY_KEY,
            "A random text of the client for this file, with 1 to 255 visible ASCII characters. \
             The same file with the same key is added only once, so a client can send it again \
             after a lost connection. The same key with another file, or for another document, \
             gets the status 422.",
        )]
    };
    [
        Endpoint::new("documents/post_document/", permission)
            .post("create", upload)
            .parameters(parameters()),
        Endpoint::new("documents/{id}/update_version/", permission)
            .post("create", upload_version)
            .parameters(parameters()),
        Endpoint::new("documents/{id}/versions/add/", permission)
            .post("create", upload_to_document)
            .parameters(parameters()),
    ]
}

/// Answers with the number of the task when the file is on the disk and the task
/// in the database. The import comes later.
async fn upload(call: Call, body: Body<Upload>) -> Result<Json<String>, Failure> {
    let (input, file) = body.read_with_file(&call, FILE).await?;
    let trigger = match input.is_from_browser {
        true => Trigger::WebUi,
        false => Trigger::ApiUpload,
    };
    let values = ImportValues {
        owner_id: call.actor.user_id(),
        ..input.values
    };
    add(&call, file, input.size, trigger, values.into()).await
}

/// The same for a file that becomes the newest version of a document.
async fn upload_version(call: Call, body: Body<UploadVersion>) -> Result<Json<String>, Failure> {
    receive_version(call, body, None).await
}

/// A pending browser upload must not follow the file into a different document.
async fn upload_to_document(
    call: Call,
    body: Body<UploadVersion>,
) -> Result<Json<String>, Failure> {
    let expected = call.request.id()?;
    receive_version(call, body, Some(expected)).await
}

async fn receive_version(
    call: Call,
    body: Body<UploadVersion>,
    expected: Option<i64>,
) -> Result<Json<String>, Failure> {
    let archive = &call.request.state.archive;
    // Nobody sends a large file for nothing.
    let document = archive.document_for_version(&call.actor, call.request.id()?);
    let document = document.await?;
    if expected.is_some_and(|id| id != document) {
        return Err(Failure::not_found());
    }
    let (input, file) = body.read_with_file(&call, FILE).await?;
    let label = input.label;
    let target = ImportTarget::Version { document, label };
    // The reference says this for each client.
    add(&call, file, input.size, Trigger::WebUi, target).await
}

async fn add(
    call: &Call,
    file: File,
    expected: Option<u64>,
    trigger: Trigger,
    target: ImportTarget,
) -> Result<Json<String>, Failure> {
    let bytes = file.content.size();
    if let Some(expected) = expected
        && expected != bytes
    {
        let problem = Text::OtherFileSize { bytes, expected };
        return Err(Failure::invalid(SIZE, problem));
    }
    let import = Import {
        file: file.content,
        name: file.name,
        trigger,
        target,
    };
    let imports = &call.request.state.imports;
    // Both URLs have resolved the target before reading the file. Check it
    // again in case a merge took place during the transfer.
    Ok(Json(imports.add_for_document(&call.actor, import).await?))
}

struct UploadVersion {
    size: Option<u64>,
    label: Option<String>,
}

impl Input for UploadVersion {
    fn name() -> String {
        "DocumentVersion".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        fields.field(FILE).required().file();
        Self {
            size: size(fields),
            label: fields
                .field("version_label")
                .text_or_empty(Version::LONGEST_LABEL),
        }
    }
}

fn size(fields: &mut Fields<'_>) -> Option<u64> {
    let size = fields.field(SIZE).number_or_null(0..=i64::MAX).flatten();
    size.map(i64::unsigned_abs)
}

struct Upload {
    size: Option<u64>,
    values: ImportValues,
    is_from_browser: bool,
}

impl Input for Upload {
    fn name() -> String {
        "PostDocument".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        fields.field(FILE).required().file();
        let size = size(fields);
        let mut reference = |name| fields.field(name).or_null(|field| field.id()).flatten();
        let correspondent_id = reference("correspondent");
        let document_type_id = reference("document_type");
        let storage_path_id = reference("storage_path");
        let number = 0..=Document::LARGEST_SERIAL_NUMBER;
        let number = fields.field("archive_serial_number").number_or_null(number);
        Self {
            size,
            values: ImportValues {
                title: fields.field("title").long_text(),
                created: fields.field("created").date(),
                correspondent_id,
                document_type_id,
                storage_path_id,
                tags: fields.field("tags").ids().unwrap_or_default(),
                archive_serial_number: number.flatten(),
                custom_fields: fields
                    .field("custom_fields")
                    .json(custom_fields)
                    .unwrap_or_default(),
                ..Default::default()
            },
            is_from_browser: fields.field("from_webui").boolean().unwrap_or(false),
        }
    }
}

/// A list of IDs adds the fields without a value. An object has the values.
/// `null` is like a missing field.
fn custom_fields(json: Value) -> Result<Vec<(i64, Value)>, Text> {
    let problem = || Text::CustomFieldsForm;
    match json {
        Value::Null => Ok(Vec::new()),
        Value::Array(ids) => {
            let ids = ids.iter();
            let fields = ids.map(|id| Some((id.as_i64()?, Value::Null)));
            fields.collect::<Option<_>>().ok_or_else(problem)
        }
        Value::Object(values) => {
            let values = values.into_iter();
            let fields = values.map(|(id, value)| Some((digits(&id)?, value)));
            fields.collect::<Option<_>>().ok_or_else(problem)
        }
        _ => Err(problem()),
    }
}
