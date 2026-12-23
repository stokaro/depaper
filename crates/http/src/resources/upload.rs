//! The upload of a new document. `docs/imports.md` explains what happens after
//! the answer.

use axum::Json;
use depaper_core::{
    Action, Document, Error, Import, ImportFile, ImportValues, Kind, Problems, Right, Trigger,
};
use serde_json::Value;

use crate::api::{
    Body, Call, Endpoint, Failure, Fields, IDEMPOTENCY_KEY, Input, Parameter, Permission, digits,
};

/// The field with the file.
const FILE: &str = "document";
/// The size of the file that the client wants to send, in bytes.
const SIZE: &str = "file_size";

pub(super) fn endpoint() -> Endpoint<Call> {
    let permission = Permission::Always(Right::To(Action::Add, Kind::Document));
    let key = Parameter::header(
        IDEMPOTENCY_KEY,
        "A random text of the client for this file, with 1 to 255 visible ASCII characters. The \
         same file with the same key is added only once, so a client can send it again after a \
         lost connection. The same key with another file gets the status 422.",
    );
    Endpoint::new("documents/post_document/", permission)
        .post("create", upload)
        .parameters(vec![key])
}

/// Answers with the number of the task when the file is on the disk and the task
/// in the database. The import comes later.
async fn upload(call: Call, body: Body<Upload>) -> Result<Json<String>, Failure> {
    let (input, file) = body.read_with_file(&call, FILE).await?;
    let size = file.content.size();
    if let Some(expected) = input.size
        && expected != size
    {
        let problem = format!("The file has {size} bytes and not {expected}.");
        return Err(Error::from(Problems::one(SIZE, problem)).into());
    }
    let import = Import {
        file: ImportFile::Received(file.content),
        name: file.name,
        trigger: match input.is_from_browser {
            true => Trigger::WebUi,
            false => Trigger::ApiUpload,
        },
        values: ImportValues {
            owner_id: call.actor.user_id(),
            ..input.values
        },
    };
    let imports = &call.request.state.imports;
    Ok(Json(imports.add(&call.actor, import).await?))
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
        let size = fields.field(SIZE).number_or_null(0..=i64::MAX).flatten();
        let mut reference = |name| fields.field(name).or_null(|field| field.id()).flatten();
        let correspondent_id = reference("correspondent");
        let document_type_id = reference("document_type");
        let storage_path_id = reference("storage_path");
        let number = 0..=Document::LARGEST_SERIAL_NUMBER;
        let number = fields.field("archive_serial_number").number_or_null(number);
        Self {
            size: size.map(i64::unsigned_abs),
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
                owner_id: None,
            },
            is_from_browser: fields.field("from_webui").boolean().unwrap_or(false),
        }
    }
}

/// A list of IDs adds the fields without a value. An object has the values.
/// `null` is like a missing field.
fn custom_fields(json: Value) -> Result<Vec<(i64, Value)>, String> {
    let problem = || "Send a list of IDs, or an object with a value for each ID.".to_owned();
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
