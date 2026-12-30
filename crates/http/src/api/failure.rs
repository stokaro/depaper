//! Requests without success, and their answers.

use std::collections::BTreeMap;
use std::sync::LazyLock;
use std::time::Duration;

use axum::http::header::{RETRY_AFTER, SET_COOKIE, WWW_AUTHENTICATE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use depaper_config::Rate;
use depaper_core::{Problem, Trouble, reasons};

use super::filters::FIELD_QUERY;
use super::values::JSON;
use crate::authentication::TOKEN_CHALLENGE;
use crate::limit::Limit;
use crate::texts::{self, Text, Texts};

/// The lines in the log for each kind of trouble with the database. Every
/// request can end with it.
static LINES: LazyLock<Limit<Trouble>> = LazyLock::new(|| {
    Limit::new(Rate {
        count: 1,
        period: Duration::from_secs(60),
    })
});

/// Why a request has no success. Each one becomes an answer in the common form
/// of the API.
#[derive(Debug)]
pub enum Failure {
    /// 400 with the problems of each field.
    Invalid(BTreeMap<String, Texts>),
    /// An upstream service failed. The client displays its error by field.
    Service(StatusCode, &'static str, Text),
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
    /// The same as plain text, for the paths where clients show it as it is.
    Plain(StatusCode, Text),
    /// 500. The error goes to the log, and the client does not see it.
    Broken(depaper_core::Error),
}

impl Failure {
    pub fn not_found() -> Self {
        Self::Refused(StatusCode::NOT_FOUND, Text::NotFound)
    }

    pub fn bad_request(detail: Text) -> Self {
        Self::Refused(StatusCode::BAD_REQUEST, detail)
    }

    /// 400 with one problem of one field, or of `non_field_errors`.
    pub fn invalid(field: &str, problem: Text) -> Self {
        let problems = Texts::List(vec![problem]);
        Self::Invalid(BTreeMap::from([(field.into(), problems)]))
    }
}

impl From<depaper_core::Error> for Failure {
    fn from(error: depaper_core::Error) -> Self {
        use depaper_core::Error;
        if let Some(trouble) = error.trouble() {
            if LINES.count(trouble).is_ok() {
                let reasons = reasons(&error);
                tracing::warn!("requests get the status 503 because of the database: {reasons}");
            }
            let detail = match trouble {
                Trouble::Crowd | Trouble::Lock => Text::ServerOverloaded,
                Trouble::Away => Text::DatabaseAway,
            };
            return Self::Refused(StatusCode::SERVICE_UNAVAILABLE, detail);
        }
        if let Some(bytes) = error.exceeded_limit() {
            let detail = Text::TextTooLongForDatabase { bytes };
            return Self::Refused(StatusCode::PAYLOAD_TOO_LARGE, detail);
        }
        match error {
            Error::NotFound => Self::not_found(),
            Error::NoHistory => Self::bad_request(Text::HistoryOff),
            Error::SignInEnded => Self::NoCredential {
                challenge: TOKEN_CHALLENGE,
                detail: Text::CredentialMissing,
            },
            Error::ChangedMeanwhile => Self::Refused(StatusCode::CONFLICT, Text::ChangedMeanwhile),
            Error::ChoiceMissing => Self::Refused(StatusCode::CONFLICT, Text::ChoiceMissing),
            Error::MoreThanExpected => Self::Refused(StatusCode::CONFLICT, Text::MoreThanExpected),
            Error::OtherCount { expected, found } => {
                Self::Refused(StatusCode::CONFLICT, Text::OtherCount { expected, found })
            }
            Error::Forbidden(detail) => Self::Refused(StatusCode::FORBIDDEN, detail),
            Error::Invalid(problems) => {
                let mut fields = BTreeMap::new();
                for problem in problems {
                    add(&mut fields, problem);
                }
                Self::Invalid(fields)
            }
            Error::WrongQuery(problem) => {
                let problem = Texts::of_query(*problem);
                Self::Invalid(BTreeMap::from([(FIELD_QUERY.into(), problem)]))
            }
            Error::Busy => Self::Refused(StatusCode::SERVICE_UNAVAILABLE, Text::PasswordsBusy),
            Error::Crowded => Self::Refused(StatusCode::SERVICE_UNAVAILABLE, Text::SearchesBusy),
            Error::TooSlow(limit) => {
                tracing::warn!("a request was ended: {error}");
                let seconds = limit.as_secs();
                Self::Refused(StatusCode::SERVICE_UNAVAILABLE, Text::TooSlow { seconds })
            }
            Error::TooLarge { limit } => {
                let detail = Text::FileTooLarge { bytes: limit };
                Self::Refused(StatusCode::PAYLOAD_TOO_LARGE, detail)
            }
            Error::TooManyImports => {
                Self::Refused(StatusCode::TOO_MANY_REQUESTS, Text::TooManyImports)
            }
            Error::OtherContent => {
                Self::Refused(StatusCode::UNPROCESSABLE_ENTITY, Text::UploadKeyUsed)
            }
            Error::NoSpace => {
                tracing::error!("the disk is too full for an upload");
                Self::Refused(StatusCode::INSUFFICIENT_STORAGE, Text::DiskFull)
            }
            error if error.is_disk_full() => {
                tracing::error!("the disk is too full for a change: {}", reasons(&error));
                Self::Refused(StatusCode::INSUFFICIENT_STORAGE, Text::DiskFullForChange)
            }
            error => Self::Broken(error),
        }
    }
}

/// Adds a problem in the form that clients know.
fn add(fields: &mut BTreeMap<String, Texts>, problem: Problem) {
    let message = problem.message;
    let (field, place) = (problem.field.to_owned(), problem.place);
    match (problem.field, place) {
        // Labels have one text here in place of a list.
        ("error", _) => {
            fields.insert(field, Texts::One(message));
        }
        // A bundle has one text for an unknown document, and lists for the rest.
        ("document_ids", None) if matches!(message, Text::MissingObject { .. }) => {
            fields.insert(field, Texts::One(message));
        }
        ("extra_data", _) => fields.entry("error".into()).or_default().push(message),
        (_, None) => fields.entry(field).or_default().push(message),
        (_, Some((position, name))) => {
            let object = fields.entry(field).or_default().part(position.to_string());
            object.part(name.into()).push(message);
        }
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let refused = |status, detail| {
            let texts = Texts::Of(BTreeMap::from([("detail".into(), Texts::One(detail))]));
            json_of(status, texts)
        };
        match self {
            Self::Invalid(fields) => json_of(StatusCode::BAD_REQUEST, Texts::Of(fields)),
            Self::Service(status, field, problem) => {
                let fields = BTreeMap::from([(field.into(), Texts::List(vec![problem]))]);
                json_of(status, Texts::Of(fields))
            }
            Self::NoCredential { challenge, detail } => {
                let challenge = HeaderValue::from_static(challenge);
                let headers = [(WWW_AUTHENTICATE, challenge)];
                (headers, refused(StatusCode::UNAUTHORIZED, detail)).into_response()
            }
            Self::EndedSession { failure, cookie } => {
                let mut answer = failure.into_response();
                answer.headers_mut().append(SET_COOKIE, cookie);
                answer
            }
            Self::TooMany { wait } => {
                let detail = Text::TooManyRequests { seconds: wait };
                let headers = [(RETRY_AFTER, HeaderValue::from(wait))];
                (headers, refused(StatusCode::TOO_MANY_REQUESTS, detail)).into_response()
            }
            Self::Refused(
                status @ (StatusCode::SERVICE_UNAVAILABLE | StatusCode::TOO_MANY_REQUESTS),
                detail,
            ) => {
                let headers = [(RETRY_AFTER, HeaderValue::from_static("5"))];
                (headers, refused(status, detail)).into_response()
            }
            Self::Refused(status, detail) => refused(status, detail),
            Self::Plain(status, detail) => texts::plain(status, detail),
            Self::Broken(error) => {
                tracing::error!("a request failed: {}", reasons(&error));
                refused(StatusCode::INTERNAL_SERVER_ERROR, Text::ServerProblem)
            }
        }
    }
}

fn json_of(status: StatusCode, texts: Texts) -> Response {
    texts::answer(status, JSON, move |language| {
        texts.json(language).to_string().into_bytes()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As if the request had come after the new password.
    #[test]
    fn a_sign_in_that_has_ended_meanwhile_is_no_credential() {
        let answer = Failure::from(depaper_core::Error::SignInEnded).into_response();
        assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(answer.headers()[WWW_AUTHENTICATE], TOKEN_CHALLENGE);
    }

    #[test]
    fn the_reasons_stay_in_their_line() {
        let source = sqlx::Error::Protocol("a value `x`\nof a request".into());
        let error = depaper_core::Error::from(depaper_database::Error::from(source));
        let text = reasons(&error);
        assert!(text.starts_with("\"a database query failed: "), "{text}");
        assert!(text.ends_with(r#"a value _x_\nof a request""#), "{text}");
    }
}
