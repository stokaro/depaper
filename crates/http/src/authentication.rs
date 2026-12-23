//! Finds out who sends a request: by name and password, by API token, or by
//! the session of a browser.

use axum::http::header::{AUTHORIZATION, COOKIE, ORIGIN};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use depaper_core::{Actor, PasswordCheck, PasswordOnly};

use crate::State;
use crate::address::{Client, is_public};
use crate::api::Failure;
use crate::limit;

const TOKEN_CHALLENGE: &str = "Token";
const PASSWORD_CHALLENGE: &str = "Basic realm=\"api\"";

/// Shorter values are not from the server.
const SHORTEST_CSRF_TOKEN: usize = 32;

/// The actor of a request, or nothing if the request has no credential. The
/// first kind of credential decides, and a wrong one is an error.
pub(crate) async fn actor(
    state: &State,
    request: &Parts,
    client: Client,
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
        by_password(state, value.trim(), client).await.map(Some)
    } else if scheme.eq_ignore_ascii_case("token") {
        by_token(state, value.trim()).await.map(Some)
    } else {
        by_session(state, request).await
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
        PasswordCheck::Wrong => Err(wrong("The user name or the password is wrong.")),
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
    let check = state.archive.check_password(name, password, client_network);
    let result = check.await?;
    if let PasswordCheck::Wrong = result {
        log_failure(name, client);
    }
    Ok(result)
}

/// Checks the code of an authenticator app after a right password. A wrong one
/// writes the same line, because somebody can guess codes too.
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

fn log_failure(name: &str, client: Client) {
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

/// The answer to a request without a credential where one is necessary.
pub(crate) fn missing() -> Failure {
    Failure::NoCredential {
        challenge: TOKEN_CHALLENGE,
        detail: "This request needs a credential, for example an API token.".into(),
    }
}

/// The cookie of a session that has ended is no credential.
async fn by_session(state: &State, request: &Parts) -> Result<Option<Actor>, Failure> {
    let name = format!("{}sessionid", state.settings.proxy.cookie_prefix);
    let Some(key) = cookie(&request.headers, &name) else {
        return Ok(None);
    };
    let Some(actor) = state.archive.by_session(key).await? else {
        return Ok(None);
    };
    let is_safe = [Method::GET, Method::HEAD, Method::OPTIONS].contains(&request.method);
    if !is_safe {
        check_origin(state, &request.headers)
            .map_err(|detail| Failure::Refused(StatusCode::FORBIDDEN, detail.into()))?;
    }
    Ok(Some(actor))
}

/// A page of another origin can make the browser send the session, but it
/// cannot read the cookie with the CSRF token.
fn check_origin(state: &State, headers: &HeaderMap) -> Result<(), &'static str> {
    if let Some(origin) = headers.get(ORIGIN)
        && !state.addresses.is_trusted_origin(origin, headers)
    {
        return Err(
            "This origin may not change anything. An administrator can add it to \
             PAPERLESS_CSRF_TRUSTED_ORIGINS.",
        );
    }
    let name = format!("{}csrftoken", state.settings.proxy.cookie_prefix);
    let expected = cookie(headers, &name).filter(|token| token.len() >= SHORTEST_CSRF_TOKEN);
    let given = headers.get("x-csrftoken");
    match expected {
        Some(expected) if given.is_some_and(|given| given == expected) => Ok(()),
        _ => Err("The header X-CSRFToken must have the value of the CSRF cookie."),
    }
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let cookies = headers.get_all(COOKIE).iter();
    let mut cookies = cookies
        .filter_map(|header| header.to_str().ok())
        .flat_map(|header| header.split(';'))
        .filter_map(|cookie| cookie.split_once('='));
    let (_, value) = cookies.find(|(given, _)| given.trim() == name)?;
    Some(value.trim().trim_matches('"'))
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
