//! Try a rectangle before saving a template.
use axum::Json;
use depaper_core::{Action, Kind, OcrZone, Right};
use schemars::JsonSchema;
use serde::Serialize;

use super::documents::files;
use crate::api::{
    ANY, Body, Call, Content, Endpoint, Failure, Fields, FileAnswer, Input, Permission, StoredFile,
    Use, disposition,
};

pub(super) fn endpoints() -> [Endpoint<Call>; 2] {
    let permission = Permission::Always(Right::To(Action::View, Kind::OcrTemplate));
    [
        Endpoint::new(
            "ocr_templates/document-page-image/{doc_id}/{page}/",
            permission,
        )
        .get("retrieve", page)
        .formats(&[ANY])
        .parameters(vec![files::version_parameter()]),
        Endpoint::new("ocr_templates/test-zone/", permission)
            .post("create", test)
            .parameters(vec![files::version_parameter()]),
    ]
}

async fn page(call: Call) -> Result<FileAnswer, Failure> {
    call.actor
        .require(Right::To(Action::View, Kind::Document))?;
    let request = &call.request;
    let id = request.number("doc_id")?;
    let page = i32::try_from(request.number("page")?).map_err(|_| Failure::not_found())?;
    let version = files::version_id(&call)?;
    let image = request
        .state
        .imports
        .ocr_page(&call.actor, id, version, page)
        .await?;
    Ok(request
        .send(StoredFile {
            content: Content::Open(image.file),
            metadata: image.metadata,
            media_type: image.media_type,
            disposition: disposition(Use::Show, "page"),
            mark: None,
            validators: None,
        })
        .unnamed())
}

struct TestZone {
    document: i64,
    zone: OcrZone,
}

impl Input for TestZone {
    fn name() -> String {
        "OcrZoneTest".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            document: fields.field("document").required().id().unwrap_or_default(),
            zone: fields
                .field("zone")
                .required()
                .object(|values| super::ocr_templates::zone(values, true))
                .unwrap_or_default(),
        }
    }
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "OcrZoneTestResult")]
struct TestResult {
    raw_text: Option<String>,
    /// The transformed text, even if the expression rejects it.
    value: Option<String>,
    regex: String,
    /// Absent text or an empty expression gives null.
    regex_match: Option<bool>,
}

async fn test(call: Call, body: Body<TestZone>) -> Result<Json<TestResult>, Failure> {
    call.actor
        .require(Right::To(Action::View, Kind::Document))?;
    let TestZone { document, zone } = body.read(&call.request).await?;
    let regex = zone.validation_regex.clone();
    let version = files::version_id(&call)?;
    let imports = &call.request.state.imports;
    let result = imports
        .test_ocr_zone(&call.actor, document, version, zone)
        .await?;
    Ok(Json(TestResult {
        raw_text: result.raw_text,
        value: result.value,
        regex,
        regex_match: result.regex_match,
    }))
}
