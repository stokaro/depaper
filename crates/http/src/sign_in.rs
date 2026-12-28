//! Signing in and out with a browser. The addresses are the ones of the
//! reference, because bookmarks, proxies and password managers know them.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::header::{ALLOW, LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use depaper_config::Rate;
use depaper_core::{PasswordCheck, go_first, same_account};
use url::Position;

use crate::account_pages::INACTIVE;
use crate::address::Visit;
use crate::api::{self, Query, Values};
use crate::authentication::Untrusted;
use crate::pages::{Field, FieldKind, Form, Page, not_stored, server_problem};
use crate::random::random_text;
use crate::sign_up::{self, Offer, SIGN_UP};
use crate::texts::Text;
use crate::{State, authentication, limit, new_password, redirect, second_step};

pub(crate) const LOGIN: [&str; 2] = ["/accounts/login/", "/api/auth/login/"];
const LOGOUT: [&str; 2] = ["/accounts/logout/", "/api/auth/logout/"];

/// Where the browser goes when it has asked for no page.
const START: &str = "/dashboard";

/// The parameter for a sign-in whose second step is over.
pub(crate) const OVER: &str = "signin_over";

/// The parameter after the confirmation of a mail address.
pub(crate) const CONFIRMED: &str = "address_confirmed";

/// How often somebody may try a wrong password or a wrong code for one account
/// on the pages. The API counts only the wrong codes, and apart from the pages.
pub(crate) const ATTEMPTS: Rate = Rate {
    count: 5,
    period: Duration::from_secs(5 * 60),
};

/// A name, a password and an address need less.
pub(crate) const LARGEST_FORM: usize = 64 * 1024;

/// The paths for signing in and out.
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
    router
}

/// The address of the sign-in page.
pub(crate) fn start(state: &State) -> String {
    format!("{}{}", state.base(), LOGIN[0])
}

/// The address of the sign-in page that leads back to a path.
pub(crate) fn address(state: &State, next: &str) -> String {
    with_next(&start(state), next)
}

fn with_next(address: &str, next: &str) -> String {
    let next: String = form_urlencoded::byte_serialize(next.as_bytes()).collect();
    let next = next.replace("%2F", "/");
    format!("{address}?next={next}")
}

/// Where a browser goes after the sign-in.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Destination {
    pub address: String,
    /// The start of the address if it is on another server.
    pub other_server: Option<String>,
}

impl Destination {
    /// Follows `next` only to this server, or to a host that an administrator
    /// has named. Anybody can send a link with a `next` to a user.
    pub fn read(state: &State, visit: &Visit, next: Option<&str>) -> Self {
        let next = next.and_then(|next| Self::checked(state, visit, next));
        next.unwrap_or_else(|| Self {
            address: format!("{}{START}", state.base()),
            other_server: None,
        })
    }

    /// The address of a page of the sign-in that leads to this destination at
    /// its end.
    pub fn after(&self, state: &State, page: &str) -> String {
        let page = format!("{}{page}", state.base());
        match self.address == format!("{}{START}", state.base()) {
            true => page,
            false => with_next(&page, &self.address),
        }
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

async fn sign_in(state: &Arc<State>, request: Request) -> Response {
    not_stored(match *request.method() {
        Method::GET | Method::HEAD => show_form(state, request).await,
        Method::POST => check_form(state, request).await,
        _ => return only("GET, POST, HEAD, OPTIONS", request.method()),
    })
}

pub(crate) fn only(methods: &'static str, method: &Method) -> Response {
    let status = match *method {
        Method::OPTIONS => StatusCode::OK,
        _ => StatusCode::METHOD_NOT_ALLOWED,
    };
    (status, [(ALLOW, methods)]).into_response()
}

/// The answer to a method that a page does not have.
pub(crate) fn page_methods(method: &Method) -> Option<Response> {
    let is_possible = [Method::GET, Method::HEAD, Method::POST].contains(method);
    (!is_possible).then(|| only("GET, POST, HEAD, OPTIONS", method))
}

/// The parameters with which a share link leads here that does not work. A visitor
/// reads the same words for both, and never learns the reason.
const SHARE_LINK: [&str; 2] = ["sharelink_notfound", "sharelink_expired"];

async fn show_form(state: &State, request: Request) -> Response {
    let headers = request.headers();
    let visit = state.visit(headers, request.extensions());
    let query = Query::parse(request.uri().query().unwrap_or_default());
    let to = Destination::read(state, &visit, query.get("next"));
    match authentication::session(state, headers).await {
        // Nobody sees this page then, so the interface says it.
        Ok(Some(_)) => {
            let mut answer = go_to(&to);
            if SHARE_LINK.iter().any(|name| query.get(name).is_some()) {
                let cookie = state.cookies.notice("share-link-missing");
                answer.headers_mut().append(SET_COOKIE, cookie);
            }
            return answer;
        }
        Ok(None) => {}
        Err(failure) => return server_problem(state, headers, failure),
    }
    if state.settings.sign_in.redirect_to_provider
        && query.get("loggedout").is_none()
        && query.get(OVER).is_none()
        && let Some(provider) = state.settings.sign_in.providers.first()
    {
        return crate::provider::begin(state, provider, &visit, &to, None).await;
    }
    let mut notes = Vec::new();
    for (parameter, note) in [
        ("loggedout", Text::SignedOut),
        (OVER, Text::SignInOver),
        (CONFIRMED, Text::AddressConfirmed),
        (SHARE_LINK[0], Text::ShareLinkMissing),
        (SHARE_LINK[1], Text::ShareLinkMissing),
    ] {
        if query.get(parameter).is_some() {
            notes.push(note);
        }
    }
    let form = Attempt {
        state,
        headers,
        to,
        username: String::new(),
    };
    form.again(StatusCode::OK, None, notes).await
}

/// What a browser has sent, for the case that it gets the form again.
struct Attempt<'a> {
    state: &'a State,
    headers: &'a HeaderMap,
    to: Destination,
    username: String,
}

impl Attempt<'_> {
    async fn again(
        self,
        status: StatusCode,
        alarm: Option<Text>,
        mut notes: Vec<Text>,
    ) -> Response {
        let (state, headers) = (self.state, self.headers);
        let offer = match Offer::now(state).await {
            Ok(offer) => offer,
            Err(error) => return server_problem(state, headers, error.into()),
        };
        let mut links = Vec::new();
        if offer != Offer::Closed {
            links.push((self.to.after(state, SIGN_UP), offer.title()));
        }
        if offer == Offer::First {
            notes.push(Text::NoAccountYet);
        }
        if new_password::is_offered(state) {
            let address = format!("{}{}", state.base(), new_password::ASK);
            links.push((address, Text::NewPassword));
        }
        let token = state.cookies.csrf_token(headers).map(str::to_owned);
        let Some(token) = token.or_else(random_text) else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let cookie = state.cookies.new_csrf_token(&token);
        let mut page = Page {
            alarm,
            notes,
            links,
            providers: state
                .settings
                .sign_in
                .providers
                .iter()
                .map(|provider| crate::provider::form(state, provider, &self.to, &token, false))
                .collect(),
            ..Page::new(Text::SignIn)
        };
        if state.settings.sign_in.disable_passwords {
            if page.providers.is_empty() {
                page.lead = Some(Text::PasswordsOff);
            }
        } else {
            page.lead = Some(Text::SignInLead);
            page.form = Some(self.form(token, page.alarm.as_ref()));
        }
        let mut answer = page.answer(state, headers, status).await;
        answer.headers_mut().append(SET_COOKIE, cookie);
        answer
    }

    fn form(self, csrf_token: String, alarm: Option<&Text>) -> Form {
        // The lead asks for both fields.
        let are_wrong = matches!(alarm, Some(Text::WrongPassword | Text::SignInLead));
        Form {
            action: start(self.state),
            csrf_token,
            next: self.to.address,
            leads_to: self.to.other_server,
            fields: vec![
                Field {
                    name: "login",
                    label: Text::UserName,
                    hint: None,
                    kind: FieldKind::UserName,
                    is_wrong: are_wrong || matches!(alarm, Some(Text::NameMissing)),
                    value: self.username,
                },
                Field {
                    name: "password",
                    label: Text::Password,
                    hint: None,
                    kind: FieldKind::CurrentPassword,
                    is_wrong: are_wrong || matches!(alarm, Some(Text::PasswordMissing)),
                    value: String::new(),
                },
            ],
            button: Text::SignIn,
            cancel: None,
        }
    }

    /// The reference answers 200 to an attempt without success.
    async fn refused(self, alarm: Text) -> Response {
        self.again(StatusCode::OK, Some(alarm), Vec::new()).await
    }
}

/// The text of a page whose form did not come from this server.
pub(crate) fn untrusted(reason: Untrusted) -> Text {
    match reason {
        Untrusted::Origin => Text::UnknownOrigin,
        Untrusted::Token => Text::CookieMissing,
    }
}

/// Counts an attempt before its check. So many attempts at the same moment are
/// not more attempts than the limit. If there were too many, the error says how
/// long to wait.
pub(crate) fn start_attempt<'a>(
    state: &'a State,
    account: &str,
) -> Result<limit::Attempt<'a, String>, Text> {
    let result = state.sign_in_limit.start(account.to_owned());
    result.map_err(|wait| Text::TooManyAttempts {
        minutes: wait.as_secs().div_ceil(60).max(1),
    })
}

async fn check_form(state: &Arc<State>, request: Request) -> Response {
    let visit = state.visit(request.headers(), request.extensions());
    let (parts, content) = request.into_parts();
    let headers = &parts.headers;
    let form = match Values::read_up_to(LARGEST_FORM, headers, content).await {
        Ok(form) => form,
        Err(failure) => return server_problem(state, headers, failure),
    };
    let field = |name| form.get(name).and_then(serde_json::Value::as_str);
    let query = Query::parse(parts.uri.query().unwrap_or_default());
    let to = Destination::read(state, &visit, field("next").or(query.get("next")));
    match authentication::session(state, headers).await {
        Ok(Some(_)) => return go_to(&to),
        Ok(None) => {}
        Err(failure) => return server_problem(state, headers, failure),
    }
    let username = field("login").unwrap_or_default().trim().to_owned();
    let password = field("password").unwrap_or_default();
    let attempt = Attempt {
        state,
        headers,
        to,
        username,
    };
    let token = field("csrfmiddlewaretoken");
    if let Err(reason) = authentication::check_origin(state, headers, &visit, token) {
        let alarm = Some(untrusted(reason));
        return attempt
            .again(StatusCode::FORBIDDEN, alarm, Vec::new())
            .await;
    }
    if state.settings.sign_in.disable_passwords {
        return attempt.again(StatusCode::OK, None, Vec::new()).await;
    }
    let missing = match (attempt.username.is_empty(), password.is_empty()) {
        (true, true) => Some(Text::SignInLead),
        (true, false) => Some(Text::NameMissing),
        (false, true) => Some(Text::PasswordMissing),
        (false, false) => None,
    };
    if let Some(alarm) = missing {
        return attempt.refused(alarm).await;
    }

    let account = same_account(&attempt.username);
    let started = match start_attempt(state, &account) {
        Ok(started) => started,
        Err(alarm) => return attempt.refused(alarm).await,
    };
    go_first();
    let check =
        authentication::check_password(state, &attempt.username, password, visit.client).await;
    // Nothing may wait between the check and this line. Otherwise a client that
    // leaves in time could try passwords without a limit. An attempt does not
    // count if the server was busy and did not look at the password, or if the
    // password was right and a code must follow.
    if !matches!(check, Ok(PasswordCheck::NeedsCode(_)) | Err(_)) {
        started.end();
    }
    let session = match check {
        Ok(PasswordCheck::Right(actor)) => {
            state.sign_in_limit.forget(&account);
            let age = state.settings.sign_in.session_age;
            let key = state
                .archive
                .start_client_session(depaper_core::LoginClient::Browser, &actor, age, None)
                .await;
            let key = key.map(|key| key.map(|key| Session { key }));
            key.map(|session| session.map(|session| session.answer(state, headers, &attempt.to)))
        }
        Ok(PasswordCheck::NeedsCode(user)) => {
            // Only the code starts the count again.
            second_step::begin(state, &user, &attempt.to, None).await
        }
        Ok(PasswordCheck::Inactive) => {
            return redirect(&format!("{}{INACTIVE}", state.base()));
        }
        Ok(PasswordCheck::Unconfirmed(waiting)) => {
            return sign_up::ask_again(state, &visit, headers, waiting).await;
        }
        Ok(PasswordCheck::Wrong) => Ok(None),
        Err(failure) => return server_problem(state, headers, failure),
    };
    match session {
        Ok(Some(answer)) => answer,
        Ok(None) => attempt.refused(Text::WrongPassword).await,
        Err(error) => server_problem(state, headers, error.into()),
    }
}

/// A session that has just started. The key is always a new one, so nobody can
/// prepare a session for somebody else.
pub(crate) struct Session {
    pub key: String,
}

impl Session {
    pub fn answer(self, state: &State, headers: &HeaderMap, to: &Destination) -> Response {
        let mut answer = go_to(to);
        if self
            .set_cookies(state, headers, answer.headers_mut())
            .is_err()
        {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        answer
    }

    pub fn set_cookies(
        &self,
        state: &State,
        headers: &HeaderMap,
        added: &mut HeaderMap,
    ) -> Result<(), depaper_core::Error> {
        let token = random_text().ok_or(depaper_core::Error::NoRandomNumbers)?;
        let sign_in = &state.settings.sign_in;
        let age = sign_in.remember.then_some(sign_in.session_age);
        let cookies = &state.cookies;
        added.append(SET_COOKIE, cookies.new_csrf_token(&token));
        added.append(SET_COOKIE, cookies.new_session(&self.key, age));
        added.append(SET_COOKIE, cookies.signed_in());
        if cookies.second_step(headers).is_some() {
            added.append(SET_COOKIE, cookies.no_second_step());
        }
        Ok(())
    }
}

/// The answer to a user who is signed in now.
pub(crate) fn go_to(to: &Destination) -> Response {
    let mut answer = redirect(&to.address);
    api::add_versions(answer.headers_mut());
    answer
}

/// A plain link signs out too, because portals use one.
async fn sign_out(state: &State, request: Request) -> Response {
    if ![Method::GET, Method::POST].contains(request.method()) {
        return only("GET, POST, OPTIONS", request.method());
    }
    let mut answer = redirect(&format!("{}?loggedout=1", start(state)));
    let added = answer.headers_mut();
    if let Some(address) = &state.settings.sign_in.logout_redirect_url {
        match HeaderValue::from_str(address) {
            Ok(address) => {
                added.insert(LOCATION, address);
            }
            Err(_) => tracing::warn!("PAPERLESS_LOGOUT_REDIRECT_URL is not a correct address"),
        }
    }
    let (headers, cookies) = (request.headers(), &state.cookies);
    if let Some(key) = cookies.session(headers) {
        if let Err(error) = state.archive.end_session(key).await {
            // The cookie stays, so that the user can try again.
            return server_problem(state, headers, error.into());
        }
        added.append(SET_COOKIE, cookies.no_session());
    }
    // Somebody can also leave between the password and the code.
    cancel_provider(state, headers, added);
    if let Some(key) = cookies.second_step(headers) {
        if let Err(error) = state.archive.end_second_step(key).await {
            return server_problem(state, headers, error.into());
        }
        added.append(SET_COOKIE, cookies.no_second_step());
    }
    answer
}

pub(crate) fn cancel_provider(state: &State, headers: &HeaderMap, added: &mut HeaderMap) {
    let cookies = &state.cookies;
    // A pending visit to an identity provider ends at sign-out too.
    if cookies.provider_signup(headers).is_some() {
        added.append(SET_COOKIE, cookies.set_provider_signup(None));
    }
    if cookies.provider(headers).is_some() {
        added.append(SET_COOKIE, cookies.no_provider());
    }
}
