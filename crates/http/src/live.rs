//! The live connection: messages for an open page of the web interface.
//! `docs/live-connection.md` describes them.
//!
//! What a user may know is decided in `depaper-core`. This module checks who
//! opens the connection, and writes the messages in the form for clients.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code};
use axum::extract::{FromRequestParts, Request};
use axum::http::header::ORIGIN;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use depaper_config::TimeZone;
use depaper_core::{Audience, BulkEnd, ImportStep, Listener, ListenerEnd, LiveMessage};
use serde_json::{Value, json};
use tokio::time::{MissedTickBehavior, interval, timeout};

use crate::State;
use crate::api::{Failure, local_time};

pub(crate) const PATH: &str = "/ws/status/";

/// Many proxies close a connection that is silent for a minute.
const SIGN_OF_LIFE: Duration = Duration::from_secs(30);

/// How long the client may take for one message. The connection of a computer
/// that sleeps can look open for a long time.
const LONGEST_SEND: Duration = Duration::from_secs(20);

/// How long the client may take to say goodbye.
const LONGEST_GOODBYE: Duration = Duration::from_secs(2);

/// Nobody reads what clients send, so nobody needs the memory for it.
const LARGEST_FROM_CLIENT: usize = 4096;

/// Opens the connection, or refuses it with the status 403.
///
/// Only the session of a browser counts here. A browser sends it for a page of
/// any server, and that page could read the messages. So a foreign `Origin` is
/// refused. A program that is no browser sends none.
pub(crate) async fn answer(state: Arc<State>, request: Request) -> Response {
    let (mut request, _) = request.into_parts();
    let upgrade = match WebSocketUpgrade::from_request_parts(&mut request, &()).await {
        Ok(upgrade) => upgrade,
        Err(rejection) => return rejection.into_response(),
    };
    let visit = state.visit(&request.headers, &request.extensions);
    if let Some(origin) = request.headers.get(ORIGIN)
        && !state.addresses.is_trusted_origin(origin, &visit)
    {
        state.addresses.log_refused_origin(origin, &visit);
        return StatusCode::FORBIDDEN.into_response();
    }
    // A limit for all connections, and for those of one user, belongs here,
    // before the connection opens (#254).
    let listener = match listen(&state, &request.headers).await {
        Ok(Some(listener)) => listener,
        Ok(None) => return StatusCode::FORBIDDEN.into_response(),
        Err(failure) => return failure.into_response(),
    };
    // The server waits for this place when it stops, so that the client hears
    // the reason.
    let place = state.requests.place().await;
    let zone = state.settings.time_zone.clone();
    let upgrade = upgrade
        .read_buffer_size(LARGEST_FROM_CLIENT)
        .max_message_size(LARGEST_FROM_CLIENT)
        .max_frame_size(LARGEST_FROM_CLIENT);
    upgrade.on_upgrade(async move |socket| {
        serve(socket, listener, &zone).await;
        drop(place);
    })
}

async fn listen(state: &State, headers: &HeaderMap) -> Result<Option<Listener>, Failure> {
    match state.cookies.session(headers) {
        Some(key) => Ok(state.archive.listen(key).await?),
        None => Ok(None),
    }
}

/// Sends the messages until one side ends the connection.
async fn serve(mut socket: WebSocket, mut listener: Listener, zone: &TimeZone) {
    let mut sign_of_life = interval(SIGN_OF_LIFE);
    sign_of_life.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let end = loop {
        let message = tokio::select! {
            biased;
            message = listener.next() => match message {
                Ok(message) => to_json(message, zone),
                Err(end) => break end,
            },
            // The first one comes at once.
            _ = sign_of_life.tick() => json!({ "type": "heartbeat" }),
            // A client that is silent for a long time stays, see #254.
            received = socket.recv() => match received {
                Some(Ok(_)) => continue,
                Some(Err(_)) | None => return,
            },
        };
        let sent = socket.send(Message::Text(message.to_string().into()));
        if !matches!(timeout(LONGEST_SEND, sent).await, Ok(Ok(()))) {
            return;
        }
    };
    let (code, reason) = match end {
        ListenerEnd::SessionOver => (close_code::POLICY, "The session is over."),
        ListenerEnd::TooSlow => (close_code::AGAIN, "The client is too slow."),
        ListenerEnd::ServerStops => (close_code::AWAY, "The server stops."),
    };
    let goodbye = async {
        let reason = reason.into();
        let frame = CloseFrame { code, reason };
        if socket.send(Message::Close(Some(frame))).await.is_ok() {
            while let Some(Ok(_)) = socket.recv().await {}
        }
    };
    // Whether the client has heard it does not matter.
    let _ = timeout(LONGEST_GOODBYE, goodbye).await;
}

fn to_json(message: LiveMessage, zone: &TimeZone) -> Value {
    let (kind, data) = match message {
        LiveMessage::Import(import) => {
            let mut data = audience(import.audience);
            data["filename"] = import.file_name.into();
            data["task_id"] = import.task_id.into();
            data["current_progress"] = import.step.progress().into();
            data["max_progress"] = 100.into();
            data["status"] = status(import.step).into();
            data["message"] = json!(import.step);
            data["document_id"] = import.document_id.into();
            ("status_update", data)
        }
        LiveMessage::DocumentChanged {
            id,
            modified_at,
            audience: known,
        } => {
            let mut data = audience(known);
            data["document_id"] = id.into();
            data["modified"] = local_time(modified_at, zone).into();
            ("document_updated", data)
        }
        LiveMessage::DocumentsDeleted(ids) => ("documents_deleted", json!({ "documents": ids })),
        LiveMessage::BulkOperation(operation) => {
            let (status, error) = match operation.end {
                BulkEnd::Success => ("success", String::new()),
                BulkEnd::Failure(error) => ("failure", error),
            };
            let data = json!({
                "task_id": operation.task_id,
                "status": status,
                "operation": operation.method,
                "error": error,
            });
            ("bulk_operation_status", data)
        }
    };
    json!({ "type": kind, "data": data })
}

fn audience(audience: Audience) -> Value {
    json!({
        "owner_id": audience.owner,
        "users_can_view": audience.users,
        "groups_can_view": audience.groups,
    })
}

fn status(step: ImportStep) -> &'static str {
    match (step, step.success()) {
        (ImportStep::NewFile, _) => "STARTED",
        (_, None) => "WORKING",
        (_, Some(true)) => "SUCCESS",
        (_, Some(false)) => "FAILED",
    }
}
