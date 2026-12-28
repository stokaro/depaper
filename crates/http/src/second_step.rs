//! The page for the code of an authenticator app, after the right password.
//!
//! Until the code is right, the browser has only the key of a sign-in that
//! waits. It is in a cookie, like the key of a session, but it opens nothing.

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::http::header::SET_COOKIE;
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use depaper_core::{CodeCheck, PasswordOnly, go_first, same_account};

use crate::address::Visit;
use crate::api::{Query, Values};
use crate::pages::{Field, FieldKind, Form, Page, not_stored, server_problem};
use crate::random::random_text;
use crate::sign_in::{self, Destination, LARGEST_FORM, OVER, Session, only, untrusted};
use crate::texts::Text;
use crate::{State, authentication, redirect};

const ADDRESS: &str = "/accounts/2fa/authenticate/";

pub(crate) fn router(state: &Arc<State>) -> Router {
    let state = Arc::clone(state);
    let answer = move |request: Request| async move {
        match *request.method() {
            Method::GET | Method::HEAD | Method::POST => {
                not_stored(second_step(&state, request).await)
            }
            _ => only("GET, POST, HEAD, OPTIONS", request.method()),
        }
    };
    Router::new().route(ADDRESS, any(answer))
}

/// Leads a user who has given the right password to this page. The answer is
/// nothing if the password has changed since its check.
pub(crate) async fn begin(
    state: &State,
    user: &PasswordOnly,
    to: &Destination,
    provider: Option<(&str, &str)>,
) -> Result<Option<Response>, depaper_core::Error> {
    let Some(key) = state
        .archive
        .wait_for_client_code(depaper_core::LoginClient::Browser, user, provider)
        .await?
    else {
        return Ok(None);
    };
    let mut answer = redirect(&to.after(state, ADDRESS));
    let cookie = state.cookies.new_second_step(&key);
    answer.headers_mut().append(SET_COOKIE, cookie);
    Ok(Some(answer))
}

/// A user who has given the right password.
struct Step<'a> {
    state: &'a State,
    headers: &'a HeaderMap,
    to: Destination,
    /// The key of the sign-in that waits.
    key: &'a str,
    name: String,
}

async fn second_step(state: &State, request: Request) -> Response {
    let is_reading = request.method() != Method::POST;
    let visit = state.visit(request.headers(), request.extensions());
    let (parts, content) = request.into_parts();
    let headers = &parts.headers;
    let form = match is_reading {
        true => Ok(Values::default()),
        false => Values::read_up_to(LARGEST_FORM, headers, content).await,
    };
    let form = match form {
        Ok(form) => form,
        Err(failure) => return server_problem(state, headers, failure),
    };
    // The limit for codes needs the name of the user, which the database has.
    if form.get("code").is_some() {
        go_first();
    }
    let query = Query::parse(parts.uri.query().unwrap_or_default());
    let next = form.get("next").and_then(serde_json::Value::as_str);
    let to = Destination::read(state, &visit, next.or(query.get("next")));
    match authentication::session(state, headers).await {
        Ok(Some(_)) => return sign_in::go_to(&to),
        Ok(None) => {}
        Err(failure) => return server_problem(state, headers, failure),
    }
    let key = state.cookies.second_step(headers).unwrap_or_default();
    let name = match state.archive.second_step(key).await {
        Ok(Some(name)) => name,
        // Only somebody who sends a code wonders where the page has gone.
        Ok(None) => return to_sign_in(state, headers, &to, !is_reading),
        Err(error) => return server_problem(state, headers, error.into()),
    };
    let step = Step {
        state,
        headers,
        to,
        key,
        name,
    };
    match is_reading {
        true => step.page(StatusCode::OK, None).await,
        false => step.check(&visit, &form).await,
    }
}

/// The sign-in begins with the password again.
fn to_sign_in(state: &State, headers: &HeaderMap, to: &Destination, is_over: bool) -> Response {
    let mut address = to.after(state, sign_in::LOGIN[0]);
    let separator = if address.contains('?') { '&' } else { '?' };
    if is_over {
        address += &format!("{separator}{OVER}=1");
    } else if state.settings.sign_in.redirect_to_provider
        && !state.settings.sign_in.providers.is_empty()
    {
        // Give the user a choice after canceling, just as after signing out.
        address += &format!("{separator}loggedout=1");
    }
    let mut answer = redirect(&address);
    if state.cookies.second_step(headers).is_some() {
        let cookie = state.cookies.no_second_step();
        answer.headers_mut().append(SET_COOKIE, cookie);
    }
    answer
}

impl Step<'_> {
    async fn check(self, visit: &Visit, form: &Values) -> Response {
        let field = |name| form.get(name).and_then(serde_json::Value::as_str);
        let (state, headers) = (self.state, self.headers);
        let token = field("csrfmiddlewaretoken");
        if let Err(reason) = authentication::check_origin(state, headers, visit, token) {
            let alarm = untrusted(reason);
            return self.page(StatusCode::FORBIDDEN, Some(alarm)).await;
        }
        if field("cancel").is_some() {
            return match state.archive.end_second_step(self.key).await {
                Ok(()) => to_sign_in(state, headers, &self.to, false),
                Err(error) => server_problem(state, headers, error.into()),
            };
        }
        let code = field("code").unwrap_or_default();
        if code.trim().is_empty() {
            return self.page(StatusCode::OK, Some(Text::CodeMissing)).await;
        }

        // Wrong codes and wrong passwords count together, and only a complete
        // sign-in starts the count again. So somebody who knows the password
        // cannot try more codes with it.
        let account = same_account(&self.name);
        let started = match sign_in::start_attempt(state, &account) {
            Ok(started) => started,
            Err(alarm) => return self.page(StatusCode::OK, Some(alarm)).await,
        };
        let age = state.settings.sign_in.session_age;
        let check = state.archive.finish_second_step(self.key, code, age).await;
        // As with a password, nothing may wait between the check and this line.
        if let Ok(CodeCheck::Right(_) | CodeCheck::Wrong) = check {
            started.end();
        }
        match check {
            Ok(CodeCheck::Right(key)) => {
                state.sign_in_limit.forget(&account);
                Session { key }.answer(state, headers, &self.to)
            }
            Ok(CodeCheck::Wrong) => {
                authentication::log_failure(&self.name, visit.client);
                self.page(StatusCode::OK, Some(Text::WrongCode)).await
            }
            Ok(CodeCheck::Over) => to_sign_in(state, headers, &self.to, true),
            Err(error) => server_problem(state, headers, error.into()),
        }
    }

    async fn page(self, status: StatusCode, alarm: Option<Text>) -> Response {
        let (state, headers) = (self.state, self.headers);
        let token = state.cookies.csrf_token(headers).map(str::to_owned);
        let Some(token) = token.or_else(random_text) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let cookie = state.cookies.new_csrf_token(&token);
        let code = Field {
            name: "code",
            label: Text::Code,
            hint: Some(Text::CodeHint),
            kind: FieldKind::Code,
            value: String::new(),
            is_wrong: matches!(alarm, Some(Text::WrongCode | Text::CodeMissing)),
        };
        let page = Page {
            lead: Some(Text::CodeLead { name: self.name }),
            alarm,
            form: Some(Form {
                action: format!("{}{ADDRESS}", state.base()),
                csrf_token: token,
                next: self.to.address,
                leads_to: self.to.other_server,
                fields: vec![code],
                button: Text::Continue,
                cancel: Some(Text::Cancel),
            }),
            ..Page::new(Text::EnterCode)
        };
        let mut answer = page.answer(state, headers, status).await;
        answer.headers_mut().append(SET_COOKIE, cookie);
        answer
    }
}
