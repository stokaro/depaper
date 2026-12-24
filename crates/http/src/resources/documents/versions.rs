//! One version of a document: its label, and its way to the trash. The upload of
//! a new one is in `upload.rs`.

use axum::Json;
use depaper_core::{Kind, Version};
use schemars::JsonSchema;
use serde::Serialize;

use super::VersionJson;
use crate::api::{Body, Call, Endpoint, Failure, Fields, Input, Permission};
use crate::texts::Text;

const LABEL: &str = "version_label";

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "DeletedDocumentVersion")]
struct DeletedJson {
    result: &'static str,
    /// The version that everybody gets now
    current_version_id: i64,
}

pub(super) fn endpoint() -> Endpoint<Call> {
    let permission = Permission::ByMethod(Kind::Document);
    Endpoint::new("documents/{id}/versions/{version_id}/", permission)
        .patch("partial_update", label)
        .delete("destroy", trash)
}

async fn label(call: Call, body: Body<LabelRequest>) -> Result<Json<VersionJson>, Failure> {
    let (id, version) = (call.request.id()?, call.request.number("version_id")?);
    let archive = &call.request.state.archive;
    archive.check_version(&call.actor, id, version).await?;
    let request = body.read(&call.request).await?;
    let missing = || Failure::invalid(LABEL, Text::FieldRequired);
    let label = request.label.ok_or_else(missing)?;
    let changed = archive.label_version(&call.actor, id, version, label.as_deref());
    let changed = changed.await?;
    let document = changed.document_id;
    Ok(Json(VersionJson::new(changed, document, &call)))
}

async fn trash(call: Call) -> Result<Json<DeletedJson>, Failure> {
    let (id, version) = (call.request.id()?, call.request.number("version_id")?);
    let archive = &call.request.state.archive;
    let newest = archive.move_version_to_trash(&call.actor, id, version);
    Ok(Json(DeletedJson {
        result: "OK",
        current_version_id: newest.await?,
    }))
}

struct LabelRequest {
    /// Nothing if the field is missing.
    label: Option<Option<String>>,
}

impl Input for LabelRequest {
    fn name() -> String {
        "DocumentVersionLabel".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let label = fields
            .field(LABEL)
            .required()
            .about("Required. Null and an empty text remove the label.")
            .or_null(|field| field.text_or_empty(Version::LONGEST_LABEL));
        Self { label }
    }
}
