//! Read forms for one document or a selection.
use axum::Json;
use depaper_core::{Action, BulkAction, BulkEdit, Kind, Right, Trigger};
use schemars::JsonSchema;
use serde::Serialize;

use super::bulk::{StartedJson, trigger};
use super::files::{version_id, version_parameter};
use super::selection::TargetRequest;
use crate::api::{Body, Call, Endpoint, Failure, Fields, Input, Permission};

pub(super) fn endpoints() -> [Endpoint<Call>; 2] {
    let permission = Permission::Always(Right::To(Action::Change, Kind::Document));
    [
        Endpoint::new("documents/{id}/run-zone-ocr/", permission)
            .post("run_zone_ocr", one)
            .parameters(vec![version_parameter()]),
        Endpoint::new("documents/run_zone_ocr/", permission).post("run_zone_ocr_bulk", many),
    ]
}

struct Request {
    template: Option<i64>,
    trigger: Trigger,
}

impl Input for Request {
    fn name() -> String {
        "RunZoneOcr".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            template: fields
                .field("template")
                .about("Run this template even if disabled. Omit it to use matching templates.")
                .or_null(|field| field.id())
                .flatten(),
            trigger: trigger(fields),
        }
    }
}

struct Selection {
    target: TargetRequest,
    request: Request,
}

impl Input for Selection {
    const IS_JSON_ONLY: bool = true;

    fn name() -> String {
        "RunZoneOcrBulk".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            target: TargetRequest::read(fields),
            request: Request::read(fields),
        }
    }
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "ZoneOcrResult")]
#[serde(untagged)]
enum Run {
    Started(StartedJson),
    Skipped {
        result: &'static str,
        reason: &'static str,
    },
}

async fn one(call: Call, body: Body<Request>) -> Result<Json<Run>, Failure> {
    let request = body.read(&call.request).await?;
    let id = call.request.id()?;
    let version = version_id(&call)?;
    let imports = &call.request.state.imports;
    let task = imports
        .run_zone_ocr(&call.actor, id, version, request.template, request.trigger)
        .await?;
    Ok(Json(match task {
        Some(id) => Run::Started(StartedJson::new(id)),
        None => Run::Skipped {
            result: "skipped",
            reason: "no_template",
        },
    }))
}

async fn many(call: Call, body: Body<Selection>) -> Result<Json<StartedJson>, Failure> {
    let Selection { target, request } = body.read(&call.request).await?;
    let selection = target.selection(&call).await?;
    let edit = BulkEdit {
        method: "run_zone_ocr",
        action: BulkAction::ReadZones {
            template: request.template,
            version: None,
        },
        trigger: request.trigger,
    };
    let archive = &call.request.state.archive;
    Ok(Json(StartedJson::new(
        archive
            .start_bulk_edit(&call.actor, &selection, &edit)
            .await?,
    )))
}
