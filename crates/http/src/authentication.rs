//! Finds out who sends a request: by name and password, by API token, or by
//! the session of a browser.

use axum::http::header::{AUTHORIZATION, ORIGIN};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use depaper_core::{Actor, PasswordCheck, PasswordOnly};

use crate::State;
use crate::address::{Client, Visit, is_public};
use crate::api::Failure;
use crate::limit;

const TOKEN_CHALLENGE: &str = "Token";
const PASSWORD_CHALLENGE: &str = "Basic realm=\"api\"";

/// The actor of a request, or nothing if the request has no credential. The
/// first kind of credential decides, and a wrong one is an error.
pub(crate) async fn actor(
    state: &State,
    request: &Parts,
    visit: &Visit,
) -> Result<Option<Actor>, Failure> {
    // Several headers are one with a comma, as in RFC 9110. No credential has a
    // comma, so together they are wrong. It must not depend on their order who
    // sends the request.
    let headers = request.headers.get_all(AUTHORIZATION).iter();
    let header = headers.map(HeaderValue::as_bytes).collect::<Vec<_>>();
    let header = header.join(&b","[..]);
    // A character that is not possible becomes another one. So the credential
    // stays, and is wrong.
    let credential = String::from_utf8_lossy(&header);
    let credential = credential.trim();
    let (scheme, value) = credential
        .split_once(|character: char| character.is_ascii_whitespace())
        .unwrap_or((credential, ""));
    // Any other scheme counts as no credential.
    if scheme.eq_ignore_ascii_case("basic") {
        by_password(state, value.trim(), visit.client)
            .await
            .map(Some)
    } else if scheme.eq_ignore_ascii_case("token") {
        by_token(state, value.trim()).await.map(Some)
    } else {
        by_session(state, request, visit).await
    }
}

async fn by_password(state: &State, value: &str, client: Client) -> Result<Actor, Failure> {
    let wrong = |detail: &'static str| Failure::NoCredential {
        challenge: PASSWORD_CHALLENGE,
        detail: detail.into(),
    };
    let text = STANDARD
        .decode(value)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok());
    let Some((name, password)) = text.as_deref().and_then(|text| text.split_once(':')) else {
        return Err(wrong("The header Authorization is not correct."));
    };
    match check_password(state, name, password, client).await? {
        PasswordCheck::Right(actor) => Ok(actor),
        PasswordCheck::NeedsCode(_) => Err(wrong(
            "This account needs a second factor. Use an API token.",
        )),
        PasswordCheck::Wrong | PasswordCheck::Inactive => {
            Err(wrong("The user name or the password is wrong."))
        }
    }
}

/// Checks a password for every way to sign in, and writes the line in the log
/// that administrators use to block addresses.
pub(crate) async fn check_password(
    state: &State,
    name: &str,
    password: &str,
    client: Client,
) -> Result<PasswordCheck, Failure> {
    let name = name.trim();
    let client_network = client.to_count.map(limit::network);
    let archive = &state.archive;
    let result = archive
        .check_password(name, password, client_network)
        .await?;
    if let PasswordCheck::Wrong | PasswordCheck::Inactive = result {
        log_failure(name, client);
    }
    Ok(result)
}

/// Checks the code of an authenticator app after a right password, for the API.
/// A wrong one writes the same line, because somebody can guess codes too.
pub(crate) async fn check_code(
    state: &State,
    user: PasswordOnly,
    name: &str,
    code: &str,
    client: Client,
) -> Result<Option<Actor>, Failure> {
    let actor = state.archive.check_code(user, code).await?;
    if actor.is_none() {
        log_failure(name.trim(), client);
    }
    Ok(actor)
}

/// Writes the line for a failed sign-in.
pub(crate) fn log_failure(name: &str, client: Client) {
    tracing::info!(target: "paperless.auth", "{}", failed_sign_in(name, client));
}

/// The published filters for fail2ban match this text to its end.
fn failed_sign_in(name: &str, client: Client) -> String {
    let name: String = name
        .chars()
        .take(150)
        .map(|character| match character {
            '`' | '\u{2028}' | '\u{2029}' => '_',
            character if character.is_control() => '_',
            character => character,
        })
        .collect();
    match client.address {
        Some(address) if is_public(address) => {
            format!("Login failed for user `{name}` from IP `{address}`.")
        }
        Some(address) => format!("Login failed for user `{name}` from private IP `{address}`."),
        None => format!("Somebody with an unknown address tried a wrong password for `{name}`"),
    }
}

async fn by_token(state: &State, token: &str) -> Result<Actor, Failure> {
    let actor = state.archive.by_token(token).await?;
    actor.ok_or(Failure::NoCredential {
        challenge: TOKEN_CHALLENGE,
        detail: "The API token is wrong, or its user is not active.".into(),
    })
}

/// The answer to a request without a credential where one is necessary. The
/// browser can forget the key of a session that has ended.
pub(crate) fn missing(state: &State, headers: &HeaderMap) -> Failure {
    let missing = Failure::NoCredential {
        challenge: TOKEN_CHALLENGE,
        detail: "This request needs a credential, for example an API token.".into(),
    };
    match state.cookies.session(headers) {
        None => missing,
        Some(_) => Failure::EndedSession {
            failure: Box::new(missing),
            cookie: state.cookies.no_session(),
        },
    }
}

/// The cookie of a session that has ended is no credential.
async fn by_session(
    state: &State,
    request: &Parts,
    visit: &Visit,
) -> Result<Option<Actor>, Failure> {
    let headers = &request.headers;
    let Some(actor) = session(state, headers).await? else {
        return Ok(None);
    };
    let is_safe = [Method::GET, Method::HEAD, Method::OPTIONS].contains(&request.method);
    if !is_safe {
        check_origin(state, headers, visit, None)
            .map_err(|reason| Failure::Refused(StatusCode::FORBIDDEN, reason.detail().into()))?;
    }
    Ok(Some(actor))
}

/// The user of the session that a browser sends. Before a change, `check_origin`
/// must follow.
pub(crate) async fn session(state: &State, headers: &HeaderMap) -> Result<Option<Actor>, Failure> {
    match state.cookies.session(headers) {
        Some(key) => Ok(state.archive.by_session(key).await?),
        None => Ok(None),
    }
}

/// Why a change does not come from a page of this server.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Untrusted {
    /// The header `Origin` names another server.
    Origin,
    /// The CSRF token is missing or wrong.
    Token,
}

impl Untrusted {
    /// The text for a client of the API. The pages have their own ones.
    fn detail(self) -> &'static str {
        match self {
            Self::Origin => {
                "This page has another address than the server knows. An administrator can set the \
                 public address in PAPERLESS_URL, or add this origin to \
                 PAPERLESS_CSRF_TRUSTED_ORIGINS."
            }
            Self::Token => "The header X-CSRFToken must have the value of the CSRF cookie.",
        }
    }
}

/// A page of another origin can make the browser send the session, but it
/// cannot read the cookie with the CSRF token. The interface sends the token in
/// a header, and a form in a field.
pub(crate) fn check_origin(
    state: &State,
    headers: &HeaderMap,
    visit: &Visit,
    field: Option<&str>,
) -> Result<(), Untrusted> {
    if let Some(origin) = headers.get(ORIGIN)
        && !state.addresses.is_trusted_origin(origin, visit)
    {
        state.addresses.log_refused_origin(origin, visit);
        return Err(Untrusted::Origin);
    }
    let header = headers.get("x-csrftoken");
    let header = header.and_then(|given| given.to_str().ok());
    match state.cookies.csrf_token(headers) {
        Some(expected) if [header, field].contains(&Some(expected)) => Ok(()),
        _ => Err(Untrusted::Token),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(name: &str, address: Option<&str>) -> String {
        let address = address.map(|address| address.parse().unwrap());
        failed_sign_in(
            name,
            Client {
                address,
                to_count: None,
            },
        )
    }

    #[test]
    fn the_filters_of_administrators_can_read_the_line() {
        assert_eq!(
            line("anna", Some("8.8.8.8")),
            "Login failed for user `anna` from IP `8.8.8.8`."
        );
        assert_eq!(
            line("anna", Some("192.168.1.7")),
            "Login failed for user `anna` from private IP `192.168.1.7`."
        );
        // A name cannot add a line or an address.
        assert_eq!(
            line("a` from IP `9.9.9.9`.\r\nb\u{2028}", Some("::1")),
            "Login failed for user `a_ from IP _9.9.9.9_.__b_` from private IP `::1`."
        );
        assert!(!line("anna", None).contains("Login failed"));
        assert!(line(&"x".repeat(5000), None).len() < 300);
    }
}
