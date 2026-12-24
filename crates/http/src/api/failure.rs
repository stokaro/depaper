//! Requests without success, and their answers.

use std::borrow::Cow;

use axum::Json;
use axum::http::header::{RETRY_AFTER, SET_COOKIE, WWW_AUTHENTICATE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use depaper_core::{Problem, reasons};
use serde_json::{Map, Value, json};

type Text = Cow<'static, str>;

/// Why a request has no success. Each one becomes an answer in the common form
/// of the API.
#[derive(Debug)]
pub enum Failure {
    /// 400 with the problems of each field.
    Invalid(Map<String, Value>),
    /// 401. The challenge tells the client which credential it can send.
    NoCredential {
        challenge: &'static str,
        detail: Text,
    },
    /// 401 for a session that is over. The browser gets a cookie that removes it.
    EndedSession {
        failure: Box<Failure>,
        cookie: HeaderValue,
    },
    /// 429 with the seconds until the next try.
    TooMany { wait: u64 },
    /// Any other status, with the key `detail`.
    Refused(StatusCode, Text),
    /// 500. The error goes to the log, and the client does not see it.
    Broken(depaper_core::Error),
}

impl Failure {
    pub fn not_found() -> Self {
        Self::Refused(StatusCode::NOT_FOUND, "Not found.".into())
    }

    pub fn bad_request(detail: impl Into<Text>) -> Self {
        Self::Refused(StatusCode::BAD_REQUEST, detail.into())
    }
}

impl From<depaper_core::Error> for Failure {
    fn from(error: depaper_core::Error) -> Self {
        use depaper_core::Error;
        match error {
            Error::NotFound => Self::not_found(),
            Error::Forbidden(detail) => Self::Refused(StatusCode::FORBIDDEN, detail),
            Error::Invalid(problems) => {
                let mut fields = Map::new();
                for problem in problems {
                    add(&mut fields, problem);
                }
                Self::Invalid(fields)
            }
            Error::Busy => {
                let detail = "The server checks many passwords at the moment. Try again later.";
                Self::Refused(StatusCode::SERVICE_UNAVAILABLE, detail.into())
            }
            Error::Crowded => {
                let detail = "Too many slow searches run at the moment. Try again later.";
                Self::Refused(StatusCode::SERVICE_UNAVAILABLE, detail.into())
            }
            Error::TooSlow(limit) => {
                tracing::warn!("a request was ended: {error}");
                let detail = format!(
                    "The server needs more than {} seconds for this. Use fewer words or filters, \
                     or try again later.",
                    limit.as_secs()
                );
                Self::Refused(StatusCode::SERVICE_UNAVAILABLE, detail.into())
            }
            Error::TooLarge { limit } => {
                let detail = format!("The file is larger than {limit} bytes.");
                Self::Refused(StatusCode::PAYLOAD_TOO_LARGE, detail.into())
            }
            Error::TooManyImports => {
                let detail = "Too many of your files wait for their import. Try again later.";
                Self::Refused(StatusCode::TOO_MANY_REQUESTS, detail.into())
            }
            Error::OtherContent => {
                let detail = "This user has sent another file with the same Idempotency-Key. This \
                              file was not stored.";
                Self::Refused(StatusCode::UNPROCESSABLE_ENTITY, detail.into())
            }
            Error::NoSpace => {
                tracing::error!("the disk is too full for an upload");
                let detail = "The server has no space left for this file.";
                Self::Refused(StatusCode::INSUFFICIENT_STORAGE, detail.into())
            }
            error if error.is_disk_full() => {
                tracing::error!("the disk is too full for a change: {}", reasons(&error));
                let detail = "The server has no space left for this change.";
                Self::Refused(StatusCode::INSUFFICIENT_STORAGE, detail.into())
            }
            error => Self::Broken(error),
        }
    }
}

/// Adds a problem in the form that clients know.
fn add(fields: &mut Map<String, Value>, problem: Problem) {
    let message = Value::from(problem.message);
    let messages = match (problem.field, problem.place) {
        // Labels have one text here in place of a list.
        ("error", _) => {
            fields.insert(problem.field.into(), message);
            return;
        }
        ("extra_data", _) => fields.entry("error").or_insert_with(|| json!([])),
        (field, None) => fields.entry(field).or_insert_with(|| json!([])),
        (field, Some((position, name))) => {
            let list = fields.entry(field).or_insert_with(|| json!({}));
            let Some(list) = list.as_object_mut() else {
                return;
            };
            let object = list
                .entry(position.to_string())
                .or_insert_with(|| json!({}));
            let Some(object) = object.as_object_mut() else {
                return;
            };
            object.entry(name).or_insert_with(|| json!([]))
        }
    };
    if let Value::Array(messages) = messages {
        messages.push(message);
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let detail = |detail: Text| Json(json!({ "detail": detail }));
        match self {
            Self::Invalid(fields) => (StatusCode::BAD_REQUEST, Json(fields)).into_response(),
            Self::NoCredential {
                challenge,
                detail: text,
            } => {
                let challenge = HeaderValue::from_static(challenge);
                let headers = [(WWW_AUTHENTICATE, challenge)];
                (StatusCode::UNAUTHORIZED, headers, detail(text)).into_response()
            }
            Self::EndedSession { failure, cookie } => {
                let mut answer = failure.into_response();
                answer.headers_mut().append(SET_COOKIE, cookie);
                answer
            }
            Self::TooMany { wait } => {
                let text = format!("Too many requests. Try again in {wait} seconds.");
                let headers = [(RETRY_AFTER, HeaderValue::from(wait))];
                (StatusCode::TOO_MANY_REQUESTS, headers, detail(text.into())).into_response()
            }
            Self::Refused(
                status @ (StatusCode::SERVICE_UNAVAILABLE | StatusCode::TOO_MANY_REQUESTS),
                text,
            ) => {
                let headers = [(RETRY_AFTER, HeaderValue::from_static("5"))];
                (status, headers, detail(text)).into_response()
            }
            Self::Refused(status, text) => (status, detail(text)).into_response(),
            Self::Broken(error) => {
                tracing::error!("a request failed: {}", reasons(&error));
                let text = "The server has a problem. Its log has the reason.";
                (StatusCode::INTERNAL_SERVER_ERROR, detail(text.into())).into_response()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reasons_stay_in_their_line() {
        let source = sqlx::Error::Protocol("a value `x`\nof a request".into());
        let error = depaper_core::Error::from(depaper_database::Error::from(source));
        let text = reasons(&error);
        assert!(text.starts_with("\"a database query failed: "), "{text}");
        assert!(text.ends_with(r#"a value _x_\nof a request""#), "{text}");
    }
}
