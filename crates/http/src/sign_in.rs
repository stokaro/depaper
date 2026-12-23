//! Signing in and out with a browser. The addresses are the ones of the
//! reference, because bookmarks, proxies and password managers know them.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::header::{ALLOW, CACHE_CONTROL, LOCATION, SET_COOKIE};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use depaper_config::Rate;
use depaper_core::{Actor, PasswordCheck, same_account};
use url::Position;

use crate::address::Visit;
use crate::api::{self, Query, Values};
use crate::pages::{Form, NOT_STORED, Page, server_problem};
use crate::random::random_text;
use crate::{State, authentication, redirect};

const LOGIN: [&str; 2] = ["/accounts/login/", "/api/auth/login/"];
const LOGOUT: [&str; 2] = ["/accounts/logout/", "/api/auth/logout/"];
const INACTIVE: &str = "/accounts/account_inactive/";

/// Where the browser goes when it has asked for no page.
const START: &str = "/dashboard";

/// How often somebody may try a wrong password for one account. The API does
/// not count with this limit.
pub(crate) const ATTEMPTS: Rate = Rate {
    count: 5,
    period: Duration::from_secs(5 * 60),
};

/// A name, a password and an address need less.
const LARGEST_FORM: usize = 64 * 1024;

const WRONG: &str = "The user name or the password is wrong.";

/// The paths of the pages without a session.
pub(crate) fn router(state: &Arc<State>) -> Router {
    let mut router = Router::new();
    for path in LOGIN {
        let state = Arc::clone(state);
        let answer = move |request| async move { sign_in(&state, request).await };
        router = router.route(path, any(answer));
    }
    for path in LOGOUT {
        let state = Arc::clone(state);
        let answer = move |request| async move { sign_out(&state, request).await };
        router = router.route(path, any(answer));
    }
    let state = Arc::clone(state);
    let inactive = move || async move { inactive(&state).await };
    router.route(INACTIVE, any(inactive))
}

/// The address of the sign-in page that leads back to a path.
pub(crate) fn address(state: &State, next: &str) -> String {
    let next: String = form_urlencoded::byte_serialize(next.as_bytes()).collect();
    let next = next.replace("%2F", "/");
    format!("{}{}?next={next}", state.base(), LOGIN[0])
}

/// Where a browser goes after the sign-in.
#[derive(Debug, PartialEq, Eq)]
struct Destination {
    address: String,
    /// The start of the address if it is on another server.
    other_server: Option<String>,
}

impl Destination {
    /// Follows `next` only to this server, or to a host that an administrator
    /// has named. Anybody can send a link with a `next` to a user.
    fn read(state: &State, visit: &Visit, next: Option<&str>) -> Self {
        let next = next.and_then(|next| Self::checked(state, visit, next));
        next.unwrap_or_else(|| Self {
            address: format!("{}{START}", state.base()),
            other_server: None,
        })
    }

    fn checked(state: &State, visit: &Visit, next: &str) -> Option<Self> {
        let own = visit.origin.as_ref()?;
        if !next.starts_with('/') && !next.contains("://") {
            return None;
        }
        // The answer has the address in the form that this function has checked.
        // A browser could read the original in another way than the checks.
        let url = own.join(next).ok()?;
        let is_web = matches!(url.scheme(), "http" | "https");
        if !is_web || !url.username().is_empty() || url.password().is_some() {
            return None;
        }
        if url.origin() == own.origin() {
            let path = &url[Position::BeforePath..];
            // `/.//evil.test` is a path here, but the rest would name a host.
            return (!path.starts_with("//")).then(|| Self {
                address: path.into(),
                other_server: None,
            });
        }
        let is_public = state.settings.proxy.url.as_ref();
        let is_public = is_public.is_some_and(|public| public.origin() == url.origin());
        let is_named = url.port().is_none()
            && url
                .host_str()
                .is_some_and(|host| state.addresses.names_host(host));
        let loses_https = own.scheme() == "https" && url.scheme() == "http";
        (is_public || is_named && !loses_https).then(|| Self {
            other_server: Some(url.origin().ascii_serialization()),
            address: url.into(),
        })
    }
}

async fn sign_in(state: &State, request: Request) -> Response {
    let mut answer = match *request.method() {
        Method::GET | Method::HEAD => show_form(state, request).await,
        Method::POST => check_form(state, request).await,
        _ => return only("GET, POST, HEAD, OPTIONS", request.method()),
    };
    let headers = answer.headers_mut();
    let not_stored = HeaderValue::from_static(NOT_STORED);
    headers.insert(CACHE_CONTROL, not_stored);
    answer
}

fn only(methods: &'static str, method: &Method) -> Response {
    let status = match *method {
        Method::OPTIONS => StatusCode::OK,
        _ => StatusCode::METHOD_NOT_ALLOWED,
    };
    (status, [(ALLOW, methods)]).into_response()
}

async fn show_form(state: &State, request: Request) -> Response {
    let visit = state.visit(request.headers(), request.extensions());
    let query = Query::parse(request.uri().query().unwrap_or_default());
    let to = Destination::read(state, &visit, query.get("next"));
    match authentication::session(state, request.headers()).await {
        Ok(Some(_)) => return go_to(&to),
        Ok(None) => {}
        Err(failure) => return server_problem(failure),
    }
    let mut notes = Vec::new();
    if query.get("loggedout").is_some() {
        notes.push("You are signed out.".into());
    }
    if query.get("sharelink_notfound").is_some() {
        notes.push("This share link does not exist.".into());
    }
    if query.get("sharelink_expired").is_some() {
        notes.push("This share link has expired. Ask the sender for a new one.".into());
    }
    match state.archive.is_new().await {
        Ok(true) => notes.push(
            "This archive has no account yet. Create the first one with the command \
             \"depaper createsuperuser\" on the server."
                .into(),
        ),
        Ok(false) => {}
        Err(error) => return server_problem(error.into()),
    }
    let token = state.cookies.csrf_token(request.headers());
    let form = Attempt {
        state,
        to,
        token: token.map(str::to_owned),
        username: String::new(),
    };
    form.again(StatusCode::OK, None, notes).await
}

/// What a browser has sent, for the case that it gets the form again.
struct Attempt<'a> {
    state: &'a State,
    to: Destination,
    token: Option<String>,
    username: String,
}

impl Attempt<'_> {
    async fn again(
        self,
        status: StatusCode,
        alarm: Option<String>,
        notes: Vec<String>,
    ) -> Response {
        let Some(token) = self.token.or_else(random_text) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let mut page = Page {
            heading: "Sign in",
            alarm,
            notes,
            ..Default::default()
        };
        if self.state.settings.sign_in.disable_passwords {
            page.notes.push(
                "Signing in with a password is turned off on this server. Ask your administrator \
                 how to sign in."
                    .into(),
            );
        } else {
            page.form = Some(Form {
                action: format!("{}{}", self.state.base(), LOGIN[0]),
                csrf_token: token.clone(),
                next: self.to.address,
                username: self.username,
                leads_to: self.to.other_server,
            });
        }
        let mut answer = page.answer(self.state, status).await;
        let cookie = self.state.cookies.new_csrf_token(&token);
        answer.headers_mut().append(SET_COOKIE, cookie);
        answer
    }

    /// The reference answers 200 to an attempt without success.
    async fn refused(self, alarm: impl Into<String>) -> Response {
        self.again(StatusCode::OK, Some(alarm.into()), Vec::new())
            .await
    }
}

async fn check_form(state: &State, request: Request) -> Response {
    let visit = state.visit(request.headers(), request.extensions());
    let (parts, content) = request.into_parts();
    let form = match Values::read_up_to(LARGEST_FORM, &parts.headers, content).await {
        Ok(form) => form,
        Err(failure) => return server_problem(failure),
    };
    let field = |name| form.get(name).and_then(serde_json::Value::as_str);
    let query = Query::parse(parts.uri.query().unwrap_or_default());
    let to = Destination::read(state, &visit, field("next").or(query.get("next")));
    match authentication::session(state, &parts.headers).await {
        Ok(Some(_)) => return go_to(&to),
        Ok(None) => {}
        Err(failure) => return server_problem(failure),
    }
    let username = field("login").unwrap_or_default().trim().to_owned();
    let password = field("password").unwrap_or_default().to_owned();
    let mut attempt = Attempt {
        state,
        to,
        token: state.cookies.csrf_token(&parts.headers).map(str::to_owned),
        username,
    };
    let token = field("csrfmiddlewaretoken");
    if let Err(reason) = authentication::check_origin(state, &parts.headers, &visit, token) {
        return attempt
            .again(StatusCode::FORBIDDEN, Some(reason.into()), Vec::new())
            .await;
    }
    if state.settings.sign_in.disable_passwords {
        return attempt.again(StatusCode::OK, None, Vec::new()).await;
    }
    if attempt.username.is_empty() || password.is_empty() {
        return attempt
            .refused("Enter your user name and your password.")
            .await;
    }

    // The attempt counts before the check. So many attempts at the same moment
    // are not more attempts than the limit.
    let account = same_account(&attempt.username);
    let started = match state.sign_in_limit.start(account.clone()) {
        Ok(started) => started,
        Err(wait) => {
            let minutes = wait.as_secs().div_ceil(60).max(1);
            let unit = if minutes == 1 { "minute" } else { "minutes" };
            let alarm = format!(
                "There were too many attempts for this account. Try again in {minutes} {unit}."
            );
            return attempt.refused(alarm).await;
        }
    };
    let check =
        authentication::check_password(state, &attempt.username, &password, visit.client).await;
    // Nothing may wait between the check and this line. Otherwise a client that
    // leaves in time could try passwords without a limit.
    if check.is_ok() {
        started.end();
    }
    match check {
        Ok(PasswordCheck::Right(actor)) => {
            state.sign_in_limit.forget(&account);
            match start_session(state, &actor, &attempt.to).await {
                Some(answer) => answer,
                None => attempt.refused(WRONG).await,
            }
        }
        // The page for the code comes with #76. Until then, nobody gets past the
        // second factor.
        Ok(PasswordCheck::NeedsCode(_)) => {
            let alarm = "This account needs a code from an authenticator app. This version of \
                         Depaper cannot ask for it on this page yet.";
            attempt.refused(alarm).await
        }
        Ok(PasswordCheck::Inactive) => redirect(&format!("{}{INACTIVE}", state.base())),
        Ok(PasswordCheck::Wrong) => attempt.refused(WRONG).await,
        Err(failure) => {
            // The server was busy, and did not look at the password. So the
            // attempt does not count.
            attempt.username.clear();
            server_problem(failure)
        }
    }
}

/// Answers with a new session. The key is always a new one, so nobody can
/// prepare a session for somebody else.
async fn start_session(state: &State, actor: &Actor, to: &Destination) -> Option<Response> {
    let sign_in = &state.settings.sign_in;
    let key = match state
        .archive
        .start_session(actor, sign_in.session_age)
        .await
    {
        Ok(key) => key?,
        Err(error) => return Some(server_problem(error.into())),
    };
    let Some(token) = random_text() else {
        return Some(StatusCode::INTERNAL_SERVER_ERROR.into_response());
    };
    let age = sign_in.remember.then_some(sign_in.session_age);
    let mut answer = go_to(to);
    let headers = answer.headers_mut();
    headers.append(SET_COOKIE, state.cookies.new_csrf_token(&token));
    headers.append(SET_COOKIE, state.cookies.new_session(&key, age));
    Some(answer)
}

/// The answer to a user who is signed in now.
fn go_to(to: &Destination) -> Response {
    let mut answer = redirect(&to.address);
    api::add_versions(answer.headers_mut());
    answer
}

/// A plain link signs out too, because portals use one.
async fn sign_out(state: &State, request: Request) -> Response {
    if ![Method::GET, Method::POST].contains(request.method()) {
        return only("GET, POST, OPTIONS", request.method());
    }
    let mut answer = redirect(&format!("{}{}?loggedout=1", state.base(), LOGIN[0]));
    let headers = answer.headers_mut();
    if let Some(address) = &state.settings.sign_in.logout_redirect_url {
        match HeaderValue::from_str(address) {
            Ok(address) => {
                headers.insert(LOCATION, address);
            }
            Err(_) => tracing::warn!("PAPERLESS_LOGOUT_REDIRECT_URL is not a correct address"),
        }
    }
    if let Some(key) = state.cookies.session(request.headers()) {
        if let Err(error) = state.archive.end_session(key).await {
            // The cookie stays, so that the user can try again.
            return server_problem(error.into());
        }
        headers.append(SET_COOKIE, state.cookies.no_session());
    }
    answer
}

async fn inactive(state: &State) -> Response {
    let page = Page {
        heading: "This account is not active",
        notes: vec!["You cannot sign in. Ask your administrator to turn the account on.".into()],
        link: Some((
            format!("{}{}", state.base(), LOGIN[0]),
            "Use another account",
        )),
        ..Default::default()
    };
    page.answer(state, StatusCode::OK).await
}
