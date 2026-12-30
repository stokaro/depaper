//! What a user could fill in for a document. The server only says it, and changes nothing.

use axum::{Json, http::StatusCode};
use depaper_core::{Action, AiError, Kind, Right, Suggestions};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{Call, Conditional, Endpoint, Failure, Permission, Validators};
use crate::texts::Text;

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

/// Model proposals for the current user. The server never applies the answer.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "AISuggestions")]
struct AiJson {
    title: String,
    tags: Vec<i64>,
    suggested_tags: Vec<String>,
    correspondents: Vec<i64>,
    suggested_correspondents: Vec<String>,
    document_types: Vec<i64>,
    suggested_document_types: Vec<String>,
    storage_paths: Vec<i64>,
    suggested_storage_paths: Vec<String>,
    dates: Vec<String>,
}

pub(super) fn ai_endpoint() -> Endpoint<Call> {
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    Endpoint::new("documents/{id}/ai_suggestions/", permission)
        .get("ai_suggestions_retrieve", ai)
        .plain_failures()
}

async fn ai(call: Call) -> Result<Json<AiJson>, Failure> {
    let id = call.request.id()?;
    let answer = call
        .request
        .state
        .settings
        .models
        .suggestions(&call.request.state.imports, &call.actor, id)
        .await
        .map_err(|error| match error {
            AiError::Disabled => Failure::Plain(StatusCode::BAD_REQUEST, Text::AiDisabled),
            AiError::Settings => Failure::invalid("ai", Text::AiSettings),
            AiError::Failed | AiError::Unavailable => {
                Failure::Service(StatusCode::BAD_GATEWAY, "ai", Text::AiServiceFailed)
            }
            AiError::Timeout => Failure::Service(
                StatusCode::SERVICE_UNAVAILABLE,
                "ai",
                Text::AiServiceTimeout,
            ),
            AiError::Archive(problem) => problem.into(),
        })?;
    Ok(Json(AiJson {
        title: answer.title,
        tags: answer.tags.ids,
        suggested_tags: answer.tags.names,
        correspondents: answer.correspondents.ids,
        suggested_correspondents: answer.correspondents.names,
        document_types: answer.document_types.ids,
        suggested_document_types: answer.document_types.names,
        storage_paths: answer.storage_paths.ids,
        suggested_storage_paths: answer.storage_paths.names,
        dates: answer.dates,
    }))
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
