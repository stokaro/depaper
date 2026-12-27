//! What a user could fill in for a document. The server only says it, and changes nothing.

use axum::Json;
use depaper_core::{Action, Kind, Right, Suggestions};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{Call, Conditional, Endpoint, Failure, Permission, Validators};

/// Everything is for the asking user. Values that the document has already can be here too.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Suggestions")]
struct SuggestionsJson {
    correspondents: Vec<i64>,
    tags: Vec<i64>,
    document_types: Vec<i64>,
    storage_paths: Vec<i64>,
    /// The first dates in the text, in the order of the calendar and in the form YYYY-MM-DD
    dates: Vec<String>,
}

pub(super) fn endpoint() -> Endpoint<Call> {
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    Endpoint::new("documents/{id}/suggestions/", permission).get("suggestions_retrieve", suggest)
}

async fn suggest(call: Call) -> Result<Conditional<SuggestionsJson>, Failure> {
    let id = call.request.id()?;
    let imports = &call.request.state.imports;
    let Suggestions {
        correspondents,
        document_types,
        storage_paths,
        tags,
        dates,
        modified_at,
    } = imports.suggestions(&call.actor, id).await?;
    let json = SuggestionsJson {
        correspondents,
        tags,
        document_types,
        storage_paths,
        dates: dates.iter().map(ToString::to_string).collect(),
    };
    // The answer also changes with a rule, the learned labels and the rights of the user. None
    // of them changes the document, so its time proves nothing.
    let validators = Validators::of_answer(&json, &[], modified_at).without_time();
    Ok(match call.request.has_current(&validators) {
        true => Conditional::Current(validators),
        false => Conditional::New(Json(json), validators),
    })
}
