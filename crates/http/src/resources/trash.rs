//! The trash. `docs/trash.md` explains who sees what in it, and what happens
//! when a document goes for good.

use axum::Json;
use axum::http::StatusCode;
use axum::response::Response;
use depaper_core::{Action, Document, Kind, Right, TrashOrder, TrashSelection};
use schemars::{JsonSchema, SchemaGenerator};
use serde::Serialize;
use serde_json::{Map, Value};

use super::documents::long::LongTexts;
use crate::api::{
    Answer, Body, Call, Endpoint, Failure, Fields, Input, PageOf, Parameter, Permission, Resource,
    Target, Version, common_parameters, page, page_size, sharing_details,
};

#[derive(Clone, Copy)]
enum TrashAction {
    Restore,
    Empty,
}

struct TrashInput {
    action: TrashAction,
    /// Nothing means everything that the user sees in the trash.
    documents: Option<Vec<i64>>,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "TrashResult")]
struct TrashResultJson {
    /// `OK`
    result: &'static str,
    /// The IDs that were restored, or that are gone now
    doc_ids: Vec<i64>,
}

pub(super) fn endpoint() -> Endpoint<Call> {
    let right = |action| Right::To(action, Kind::Document);
    let permission = Permission::GetOr(right(Action::View), right(Action::Delete));
    let mut parameters = vec![
        Parameter::text("page", "A number from 1, or `last`"),
        Parameter::number("page_size", "Entries on one page, 25 without it"),
        Parameter::text(
            "ordering",
            "One or more of deleted_at, with commas. A minus in front reverses the order. Without \
             it, the newest document comes first.",
        ),
    ];
    parameters.extend(common_parameters::<Document>(Target::List));
    Endpoint::new("trash/", permission)
        .get("list", list)
        .parameters(parameters)
        .post("create", act)
}

pub(super) fn restore_endpoints() -> [Endpoint<Call>; 2] {
    let delete = Permission::Always(Right::To(Action::Delete, Kind::Document));
    let start = Endpoint::new("trash/restore/", delete).post("start_restore", start_restore);
    let status = Endpoint::new("trash/restore/{id}/", Permission::SignedIn)
        .get("restore_status", restore_status);
    [start, status]
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "StartedRestore")]
struct StartedRestore {
    id: i64,
    task_id: String,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "RestoreStatus")]
struct RestoreStatus {
    status: &'static str,
    result: Map<String, Value>,
}

struct RestoreInput(Vec<i64>);

impl Input for RestoreInput {
    fn name() -> String {
        "RestoreFromTrash".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let ids = fields
            .field("documents")
            .required()
            .ids()
            .unwrap_or_default();
        fields.refuse_others();
        Self(ids)
    }
}

async fn start_restore(
    call: Call,
    body: Body<RestoreInput>,
) -> Result<Json<StartedRestore>, Failure> {
    let RestoreInput(ids) = body.read(&call.request).await?;
    let added = call
        .request
        .state
        .trash
        .start_restore(&call.actor, &ids)
        .await?;
    Ok(Json(StartedRestore {
        id: added.id,
        task_id: added.task_id,
    }))
}

async fn restore_status(call: Call) -> Result<Json<RestoreStatus>, Failure> {
    let id = call.request.id()?;
    let (status, result) = call
        .request
        .state
        .trash
        .restore_status(&call.actor, id)
        .await?;
    Ok(Json(RestoreStatus {
        status: status.name(),
        result,
    }))
}

struct TrashPage {
    page: PageOf<Document>,
    long: Option<LongTexts>,
}

impl Answer for TrashPage {
    const STATUS: StatusCode = StatusCode::OK;

    fn schema(schemas: &mut SchemaGenerator) -> Option<Value> {
        Json::<PageOf<Document>>::schema(schemas)
    }

    fn into_response(self) -> Response {
        match self.long {
            Some(long) => long.answer(self.page, false),
            None => Json(self.page).into_response(),
        }
    }
}

async fn list(call: Call) -> Result<TrashPage, Failure> {
    let query = &call.request.query;
    let mut orders = query.get("ordering").unwrap_or_default().split(',');
    let order = orders.find_map(|name| match name.trim() {
        "deleted_at" => Some(TrashOrder::FirstDeleted),
        "-deleted_at" => Some(TrashOrder::LastDeleted),
        _ => None,
    });
    let selection = TrashSelection {
        order: order.unwrap_or_default(),
        page: page(query)?,
        page_size: page_size(query),
        with_all_ids: call.request.version < Version::V10,
        sharing: sharing_details(query),
        details: Document::details(query, Target::List)?,
    };
    let entries = call.request.state.trash.list(&call.actor, selection);
    let mut entries = entries.await?;
    // As in v3.6.3. Both come back with the document.
    for entry in &mut entries.objects {
        entry.object.notes.clear();
        entry.object.custom_fields.clear();
    }
    Ok(TrashPage {
        long: LongTexts::of(&call, &entries),
        page: PageOf::new(entries, &call)?,
    })
}

async fn act(call: Call, body: Body<TrashInput>) -> Result<Json<TrashResultJson>, Failure> {
    let input = body.read(&call.request).await?;
    let trash = &call.request.state.trash;
    let documents = input.documents;
    let doc_ids = match input.action {
        TrashAction::Restore => {
            // The body has them, see `TrashInput::read`.
            let documents = documents.unwrap_or_default();
            trash.restore(&call.actor, &documents).await?;
            documents
        }
        TrashAction::Empty => trash.empty(&call.actor, documents.as_deref()).await?,
    };
    Ok(Json(TrashResultJson {
        result: "OK",
        doc_ids,
    }))
}

impl Input for TrashInput {
    fn name() -> String {
        "Trash".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let words = [
            ("restore", TrashAction::Restore),
            ("empty", TrashAction::Empty),
        ];
        let action = fields.field("action").required().word(&words);
        let documents = fields.field("documents").about(
            "The IDs of entries in the trash. `restore` needs them. Without them, `empty` removes \
             everything that you see in the trash.",
        );
        let documents = match action {
            Some(TrashAction::Restore) => documents.required(),
            _ => documents,
        };
        let documents = documents.ids();
        // `document` in place of `documents` would empty the whole trash.
        fields.refuse_others();
        Self {
            // With another word, nobody uses the input.
            action: action.unwrap_or(TrashAction::Restore),
            documents,
        }
    }
}
