//! The log files for administrators. `docs/logs.md` says what is in them, and who
//! should have the right to read them.

use std::io;

use axum::Json;
use axum::body::{Body, Bytes};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use depaper_log::{Lines, Log, existing};
use futures_util::{StreamExt, stream};
use schemars::SchemaGenerator;
use serde_json::Value;

use crate::api::{Answer, Call, Endpoint, Failure, Parameter, Permission, blocking};
use crate::texts::{Text, Texts};

const LIMIT: &str = "limit";

pub(super) fn endpoints() -> [Endpoint<Call>; 2] {
    let limit = "How many lines from the end. Without it, the whole file";
    [
        Endpoint::new("logs/", Permission::Staff).get("list", list),
        Endpoint::new("logs/{id}/", Permission::Staff)
            .get("retrieve", retrieve)
            .parameters(vec![
                Parameter::part("id", "The name of a log, for example `paperless`"),
                Parameter::number(LIMIT, limit),
            ]),
    ]
}

/// The names of the logs that have a file.
async fn list(call: Call) -> Result<Json<Vec<&'static str>>, Failure> {
    let folder = call.request.state.settings.log_folder.clone();
    let found = blocking(move || existing(&folder)).await;
    let found = found.map_err(|error| unreadable(&error))?;
    Ok(Json(found.into_iter().map(Log::name).collect()))
}

async fn retrieve(call: Call) -> Result<LinesAnswer, Failure> {
    let log = call.request.part("id").and_then(Log::named);
    let log = log.ok_or_else(Failure::not_found)?;
    let limit = call.request.query.get(LIMIT).map(read_limit).transpose()?;
    let folder = call.request.state.settings.log_folder.clone();
    // A file that cannot be read fails here, and not in the middle of the answer.
    let first = blocking(move || match Lines::open(&folder, log, limit)? {
        Some(lines) => part(lines, "[").map(Some),
        None => Ok(None),
    });
    let first = first.await.map_err(|error| unreadable(&error))?;
    let (start, rest) = first.ok_or_else(Failure::not_found)?;
    Ok(LinesAnswer { start, rest })
}

fn read_limit(text: &str) -> Result<u64, Failure> {
    let problem = match text.trim().parse::<i64>() {
        Ok(limit) if limit >= 1 => return Ok(limit.unsigned_abs()),
        Ok(_) => Text::NumberTooSmall { first: 1 },
        Err(_) => Text::NoWholeNumber,
    };
    // The reference has no list here.
    Err(Failure::Invalid(
        [(LIMIT.into(), Texts::One(problem))].into(),
    ))
}

/// The server cannot open its own file, and the console has the reason.
fn unreadable(error: &io::Error) -> Failure {
    tracing::error!("cannot read the log files: {error}");
    Failure::Refused(StatusCode::INTERNAL_SERVER_ERROR, Text::LogUnreadable)
}

/// A list of texts. The server reads the rest of a large file while the client receives it,
/// because an administrator can set any size.
struct LinesAnswer {
    start: String,
    rest: Option<Lines>,
}

impl Answer for LinesAnswer {
    const STATUS: StatusCode = StatusCode::OK;

    fn schema(schemas: &mut SchemaGenerator) -> Option<Value> {
        Some(schemas.subschema_for::<Vec<String>>().to_value())
    }

    fn into_response(self) -> Response {
        let start = Bytes::from(self.start);
        let content = match self.rest {
            None => Body::from(start),
            Some(rest) => {
                let rest = stream::try_unfold(Some(rest), next_part);
                Body::from_stream(stream::iter([Ok(start)]).chain(rest))
            }
        };
        ([(CONTENT_TYPE, Self::MEDIA_TYPE)], content).into_response()
    }
}

async fn next_part(lines: Option<Lines>) -> io::Result<Option<(Bytes, Option<Lines>)>> {
    let Some(lines) = lines else {
        return Ok(None);
    };
    let next = blocking(move || part(lines, ",")).await;
    let (text, rest) = next.inspect_err(|error| {
        tracing::warn!("cannot send a log to its end: {error}");
    })?;
    Ok(Some((text.into(), rest)))
}

/// The next lines as a part of the JSON, and what is left to read. `start` stands before
/// them, and the last part has the end of the list.
fn part(mut lines: Lines, start: &str) -> io::Result<(String, Option<Lines>)> {
    let mut text = String::new();
    for line in lines.next_part()?.unwrap_or_default() {
        text += if text.is_empty() { start } else { "," };
        text += &Value::from(line).to_string();
    }
    // An empty list has a start too.
    if text.is_empty() && start == "[" {
        text += start;
    }
    Ok(match lines.is_at_end() {
        true => (text + "]", None),
        false => (text, Some(lines)),
    })
}
