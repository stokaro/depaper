//! The live connection: messages for an open page of the web interface.
//! `docs/live-connection.md` describes them.
//!
//! What a user may know is decided in `depaper-core`. This module checks who
//! opens the connection, and writes the messages in the form for clients.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code};
use axum::extract::{FromRequestParts, Request};
use axum::http::header::ORIGIN;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use depaper_config::TimeZone;
use depaper_core::{Audience, BulkEnd, ImportStep, Listener, ListenerEnd, LiveMessage};
use serde_json::{Value, json};
use tokio::time::{Instant, MissedTickBehavior, interval, timeout, timeout_at};

use crate::State;
use crate::api::{Failure, local_time};
use crate::connections::{Connection, Crowd, MOST_LIVE_OF_USER};
use crate::texts::{Language, Text, language};

pub(crate) const PATH: &str = "/ws/status/";

/// Many proxies close a connection that is silent for a minute.
const SIGN_OF_LIFE: Duration = Duration::from_secs(30);

/// Browsers and libraries answer each sign of life by themselves. A client that
/// does not answer three of them is gone, for example because a phone has
/// changed its network.
const SILENCE: Duration = Duration::from_secs(90);

/// How long the client may take for one message. The connection of a computer
/// that sleeps can look open for a long time.
const LONGEST_SEND: Duration = Duration::from_secs(20);

/// How long the client may take to say goodbye.
const LONGEST_GOODBYE: Duration = Duration::from_secs(2);

/// A panel can ask about at most 50 older imports in one message.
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
    let panel = request.uri.query() == Some("imports=1");
    let listener = match listen(&state, &request.headers, panel).await {
        Ok(Some(listener)) => listener,
        Ok(None) => return StatusCode::FORBIDDEN.into_response(),
        Err(failure) => return failure.into_response(),
    };
    // A test can call the router without a connection.
    if let Some(connection) = request.extensions.get::<Arc<Connection>>()
        && let Err(crowd) = connection.go_live(listener.user(), visit.client.to_count)
    {
        let detail = match crowd {
            Crowd::OfUser => Text::TooManyPages {
                most: MOST_LIVE_OF_USER,
            },
            Crowd::OfServer => Text::TooManyConnections,
        };
        return Failure::Refused(StatusCode::SERVICE_UNAVAILABLE, detail).into_response();
    }
    // The server waits for this place when it stops, so that the client hears
    // the reason.
    let place = state.requests.place().await;
    let zone = state.settings.time_zone.clone();
    let language = language(&state.cookies, &request.headers);
    let upgrade = upgrade
        .read_buffer_size(LARGEST_FROM_CLIENT)
        .max_message_size(LARGEST_FROM_CLIENT)
        .max_frame_size(LARGEST_FROM_CLIENT);
    upgrade.on_upgrade(async move |socket| {
        serve(socket, listener, &zone, language, panel).await;
        drop(place);
    })
}

async fn listen(
    state: &State,
    headers: &HeaderMap,
    panel: bool,
) -> Result<Option<Listener>, Failure> {
    match state.cookies.session(headers) {
        Some(key) if panel => Ok(state.archive.listen_with_imports(key).await?),
        Some(key) => Ok(state.archive.listen(key).await?),
        None => Ok(None),
    }
}

/// Where the messages come from.
trait Messages {
    fn panel(&self) -> Option<&Listener> {
        None
    }
    fn next(&mut self) -> impl Future<Output = Result<LiveMessage, ListenerEnd>> + Send;
}

impl Messages for Listener {
    fn panel(&self) -> Option<&Listener> {
        Some(self)
    }

    async fn next(&mut self) -> Result<LiveMessage, ListenerEnd> {
        Self::next(self).await
    }
}

/// Sends the messages until one side ends the connection.
async fn serve(
    mut socket: WebSocket,
    mut listener: impl Messages,
    zone: &TimeZone,
    language: &Language,
    panel: bool,
) {
    let mut next_lookup = Instant::now();
    let mut sign_of_life = interval(SIGN_OF_LIFE);
    sign_of_life.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut heard = Instant::now();
    let end = loop {
        let message = tokio::select! {
            biased;
            message = listener.next() => match message {
                Ok(message) => to_json(message, zone, language, panel),
                Err(end) => break end,
            },
            // The first one comes at once.
            _ = sign_of_life.tick() => {
                if !send(&mut socket, Message::Ping(Bytes::new())).await {
                    return;
                }
                json!({ "type": "heartbeat" })
            }
            received = timeout_at(heard + SILENCE, socket.recv()) => match received {
                Ok(Some(Ok(message))) => {
                    heard = Instant::now();
                    let (true, Message::Text(request), Some(reader)) = (panel, message, listener.panel()) else { continue };
                    let Some(ids) = lookup(&request) else { continue };
                    tokio::time::sleep_until(next_lookup).await;
                    next_lookup = Instant::now() + Duration::from_millis(100);
                    let Ok(Some(tasks)) = reader.lookup_imports(ids).await else { return };
                    let mut answer = to_json(tasks, zone, language, panel);
                    answer["type"] = "import_lookup".into();
                    answer
                }
                _ => return,
            },
        };
        if !send(&mut socket, Message::Text(message.to_string().into())).await {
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

/// Whether the client took the message in time.
async fn send(socket: &mut WebSocket, message: Message) -> bool {
    matches!(
        timeout(LONGEST_SEND, socket.send(message)).await,
        Ok(Ok(()))
    )
}

fn lookup(request: &str) -> Option<Vec<String>> {
    let message: Value = serde_json::from_str(request).ok()?;
    if message.get("type")? != "import_lookup" {
        return None;
    }
    let asked = message.get("data")?.as_array()?;
    if asked.is_empty() || asked.len() > 50 {
        return None;
    }
    asked
        .iter()
        .map(|one| {
            let id = one.as_str()?;
            (!id.is_empty()
                && id.len() <= 64
                && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
            .then(|| id.to_owned())
        })
        .collect()
}

fn to_json(message: LiveMessage, zone: &TimeZone, language: &Language, panel: bool) -> Value {
    let own = matches!(message, LiveMessage::OwnImport(_));
    let (kind, data) = match message {
        LiveMessage::ImportTasks(None) => ("import_tasks", Value::Null),
        LiveMessage::ImportTasks(Some(tasks)) => {
            let rows = tasks.iter().map(|task| {
                let mut result = task.result.clone();
                if !task.missing.is_empty() {
                    result["missing"] = task
                        .missing
                        .iter()
                        .map(|text| language.plain_text(text))
                        .collect();
                }
                json!({
                    "id": task.id,
                    "task_id": task.task_id,
                    "status": task.status,
                    "input_data": { "filename": task.filename },
                    "result_data": result,
                })
            });
            ("import_tasks", rows.collect())
        }
        LiveMessage::Import(import) | LiveMessage::OwnImport(import) => {
            let mut data = audience(import.audience);
            if panel {
                data["own_import"] = own.into();
            }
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
            let mut data = json!({
                "task_id": operation.task_id,
                "status": status,
                "operation": operation.method,
                "error": error,
            });
            if let Some(failures) = operation.page_failures {
                data["page_failures"] = json!(failures);
            }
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

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::routing::get;
    use futures_util::StreamExt;
    use hyper::server::conn::http1;
    use hyper::service::service_fn;
    use hyper_util::rt::TokioIo;
    use tokio::io::{DuplexStream, duplex};
    use tokio::sync::mpsc;
    use tokio_tungstenite::{WebSocketStream, client_async};
    use tower::ServiceExt;

    use super::*;

    struct NoMessages;

    impl Messages for NoMessages {
        async fn next(&mut self) -> Result<LiveMessage, ListenerEnd> {
            std::future::pending().await
        }
    }

    /// A connection in the memory, so that the clock of a test goes on only when
    /// both sides wait. The second result gets the seconds until its end.
    async fn connect() -> (WebSocketStream<DuplexStream>, mpsc::UnboundedReceiver<u64>) {
        let (ended, end) = mpsc::unbounded_channel();
        let answer = async move |upgrade: WebSocketUpgrade| {
            upgrade.on_upgrade(async move |socket| {
                let start = Instant::now();
                serve(
                    socket,
                    NoMessages,
                    &TimeZone::UTC,
                    Language::english(),
                    false,
                )
                .await;
                let _ = ended.send(start.elapsed().as_secs());
            })
        };
        let router = Router::new().route("/", get(answer));
        let (client, server) = duplex(65_536);
        let service = service_fn(move |request| router.clone().oneshot(request));
        let server = http1::Builder::new().serve_connection(TokioIo::new(server), service);
        tokio::spawn(server.with_upgrades());
        let (client, _) = client_async("ws://a/", client).await.unwrap();
        (client, end)
    }

    #[tokio::test(start_paused = true)]
    async fn a_client_that_says_nothing_stays() {
        let (mut client, mut end) = connect().await;
        let mut count = 0;
        while count < 100 {
            // The library answers a ping while it reads.
            let message = client.next().await.unwrap().unwrap();
            count += usize::from(message.is_text());
        }
        drop(client);
        assert_eq!(end.recv().await.unwrap(), 99 * SIGN_OF_LIFE.as_secs());
    }

    #[tokio::test(start_paused = true)]
    async fn a_client_that_is_gone_loses_its_connection() {
        let (_client, mut end) = connect().await;
        assert_eq!(end.recv().await.unwrap(), 90);
    }
}
