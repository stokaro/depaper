//! Plain UTF-8 fragments with a single optional reference list. This
//! endpoint uses the event stream media type without SSE framing.
use crate::api::{Answer, Body, Call, Endpoint, Failure, Fields, Input, Permission};
use crate::texts::Text;
use axum::http::{StatusCode, header::CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use depaper_core::{Action, AiError, Chat, Error, Kind, Right};
use futures_util::stream;
use schemars::SchemaGenerator;
use serde_json::Value;
use std::convert::Infallible;

pub(super) fn endpoint() -> Endpoint<Call> {
    let permission = Permission::Always(Right::To(Action::View, Kind::Document));
    Endpoint::new("documents/chat/", permission)
        .formats(&[Stream::MEDIA_TYPE, "application/json", "text/html"])
        .post("chat", ask)
        .plain_failures()
}

struct Question {
    q: String,
    document: Option<i64>,
}

impl Input for Question {
    fn name() -> String {
        "ChatStreaming".into()
    }
    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            q: fields.field("q").required().text(4000).unwrap_or_default(),
            document: fields
                .field("document_id")
                .number_or_null(0..=i64::MAX)
                .flatten()
                .filter(|v| *v != 0),
        }
    }
}

struct Stream {
    chat: Option<Chat>,
    empty: String,
    failed: String,
    started: bool,
}

fn log(error: &AiError) {
    let reason = match error {
        AiError::Disabled => "approval changed",
        AiError::Settings => "invalid model settings",
        AiError::Timeout => "request timed out",
        AiError::Unavailable => "model unavailable",
        AiError::Failed => "invalid model response",
        AiError::Archive(_) => "document or access changed",
    };
    tracing::warn!("could not answer the document question: {reason}");
}

async fn ask(call: Call, body: Body<Question>) -> Result<Stream, Failure> {
    let input = body.read(&call.request).await?;
    let state = &call.request.state;
    let chat = match state
        .settings
        .models
        .chat(&state.archive, &call.actor, input.q, input.document)
        .await
    {
        Ok(chat) => Some(chat),
        Err(AiError::Disabled | AiError::Settings) => {
            return Err(Failure::Plain(StatusCode::BAD_REQUEST, Text::AiDisabled));
        }
        Err(AiError::Archive(Error::NotFound)) => {
            return Err(Failure::Plain(StatusCode::BAD_REQUEST, Text::NotFound));
        }
        Err(AiError::Archive(e)) => return Err(e.into()),
        Err(e) => {
            log(&e);
            None
        }
    };
    Ok(Stream {
        chat,
        empty: call.language().text(&Text::ChatNoContent),
        failed: call.language().text(&Text::ChatFailed),
        started: false,
    })
}

impl Answer for Stream {
    const STATUS: StatusCode = StatusCode::OK;
    const MEDIA_TYPE: &'static str = "text/event-stream";

    fn schema(schemas: &mut SchemaGenerator) -> Option<Value> {
        Some(schemas.subschema_for::<String>().to_value())
    }

    fn into_response(self) -> Response {
        let parts = stream::unfold(Some(self), |state| async move {
            let mut state = state?;
            let Some(chat) = state.chat.as_mut() else {
                return Some((Ok::<_, Infallible>(state.failed), None));
            };
            match chat.next_part().await {
                Ok(Some(text)) => {
                    state.started = true;
                    Some((Ok(text), Some(state)))
                }
                Ok(None) if !state.started => Some((Ok(state.empty), None)),
                Ok(None) => None,
                Err(problem) => {
                    log(&problem);
                    let prefix = if state.started { "\n\n" } else { "" };
                    Some((Ok(format!("{prefix}{}", state.failed)), None))
                }
            }
        });
        (
            [
                (CONTENT_TYPE, Self::MEDIA_TYPE),
                (
                    axum::http::HeaderName::from_static("x-accel-buffering"),
                    "no",
                ),
            ],
            axum::body::Body::from_stream(parts),
        )
            .into_response()
    }
}
