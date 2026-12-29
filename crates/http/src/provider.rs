//! Browser visits to an OpenID Connect service. A direct visit asks for
//! confirmation. A link needs the same signed-in session at both ends.

pub(crate) mod protocol;
mod signup;

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::http::header::SET_COOKIE;
use axum::http::{Method, StatusCode};
use axum::response::Response;
use axum::routing::any;
use depaper_config::Provider;
use depaper_core::{PasswordCheck, ProviderRules, Secret};
use serde::{Deserialize, Serialize};

use self::protocol::{Connection, Proof};
use crate::account_pages::INACTIVE;
use crate::address::Visit;
use crate::forms::Visitor;
use crate::pages::{Form, Page, not_stored, server_problem};
use crate::sign_in::{self, Destination, Session};
use crate::texts::Text;
use crate::{State, authentication, redirect, second_step, sign_up};

const FAILED: &str = "/accounts/3rdparty/login/error/";
const CANCELED: &str = "/accounts/3rdparty/login/cancelled/";

fn path(provider: &Provider) -> String {
    format!("/accounts/oidc/{}/login/", provider.id)
}

pub(crate) fn router(state: &Arc<State>) -> Router {
    let mut router = Router::new();
    for (index, provider) in state.settings.sign_in.providers.iter().enumerate() {
        let start = path(provider);
        for (address, returning) in [(start.clone(), false), (format!("{start}callback/"), true)] {
            let state = Arc::clone(state);
            let handler = move |request: Request| async move {
                let provider = &state.settings.sign_in.providers[index];
                not_stored(visit(&state, provider, request, returning).await)
            };
            router = router.route(&address, any(handler));
        }
    }
    if !state.settings.sign_in.providers.is_empty() {
        let state = Arc::clone(state);
        let page = move |request| async move { not_stored(signup::page(&state, request).await) };
        router = router.route(signup::ADDRESS, any(page));
    }
    router
}

fn failed(state: &State, reason: &'static str) -> Response {
    tracing::warn!("provider sign-in stopped: {reason}");
    redirect(&format!("{}{FAILED}", state.base()))
}

pub(crate) fn form(
    state: &State,
    provider: &Provider,
    to: &Destination,
    token: &str,
    link: bool,
) -> Form {
    let mut action = format!("{}{}", state.base(), path(provider));
    let name = provider.name.clone();
    let button = if link {
        action.push_str("?process=connect");
        Text::LinkService { name }
    } else {
        Text::SignInWith { name }
    };
    Form {
        action,
        csrf_token: token.into(),
        next: to.address.clone(),
        leads_to: url::Url::parse(&provider.issuer)
            .ok()
            .map(|url| url.origin().ascii_serialization()),
        fields: Vec::new(),
        button,
        cancel: None,
    }
}

async fn visit(
    state: &Arc<State>,
    provider: &Provider,
    request: Request,
    returning: bool,
) -> Response {
    match *request.method() {
        Method::GET => {}
        Method::POST | Method::HEAD if !returning => {}
        _ if returning => return sign_in::only("GET, OPTIONS", request.method()),
        _ => return sign_in::only("GET, POST, HEAD, OPTIONS", request.method()),
    }
    let visitor = match Visitor::read(state, request).await {
        Ok(visitor) => visitor,
        Err(answer) => return answer,
    };
    if returning {
        return finish(state, provider, &visitor).await;
    }
    let headers = visitor.headers();
    let link = visitor.query.get("process") == Some("connect");
    let session = match authentication::session(state, headers).await {
        Ok(Some(_)) if link => state.cookies.session(headers),
        Ok(Some(_)) => return redirect(&sign_in::start(state)),
        Ok(None) if link => return failed(state, "linking needs a signed-in account"),
        Ok(None) => None,
        Err(error) => return server_problem(state, headers, error),
    };
    let next = if visitor.is_sending {
        Some(visitor.field("next"))
    } else {
        visitor.query.get("next")
    };
    let to = Destination::read(state, &visitor.visit, next);
    let (status, alarm) = if visitor.is_sending {
        match visitor.check_origin(state) {
            Ok(()) => return begin(state, provider, &visitor.visit, &to, session).await,
            Err(mistake) => (StatusCode::FORBIDDEN, Some(mistake.text)),
        }
    } else {
        (StatusCode::OK, None)
    };
    visitor
        .form_page(state, status, |token| Page {
            providers: vec![form(state, provider, &to, &token, link)],
            links: vec![(
                format!("{}?loggedout=1", sign_in::start(state)),
                Text::ToSignIn,
            )],
            alarm,
            ..Page::new(Text::OtherService)
        })
        .await
}

#[derive(Serialize, Deserialize)]
struct Pending {
    proof: Proof,
    next: String,
    callback: String,
}

// The archive keeps only a keyed hash of this binding. No request parameter
// on the way back can turn a sign-in into a link or change its owner.
fn challenge(provider: &Provider, state: &str, session: Option<&str>) -> String {
    serde_json::json!([
        provider.id,
        provider.issuer,
        provider.client_id,
        state,
        session
    ])
    .to_string()
}

pub(crate) async fn begin(
    state: &State,
    provider: &Provider,
    visit: &Visit,
    to: &Destination,
    session: Option<&str>,
) -> Response {
    let origin = state
        .settings
        .proxy
        .url
        .as_ref()
        .map(|url| url.origin().ascii_serialization())
        .or_else(|| visit.origin());
    let Some(origin) = origin else {
        return failed(state, "no public address");
    };
    let callback = format!("{origin}{}{}callback/", state.base(), path(provider));
    let service = match Connection::discover(provider, &callback).await {
        Ok(service) => service,
        Err(reason) => return failed(state, reason),
    };
    let (url, csrf, proof) = service.start(provider);
    let request = Pending {
        proof,
        next: to.address.clone(),
        callback,
    };
    let Ok(details) = serde_json::to_string(&request) else {
        return failed(state, "cannot prepare sign-in");
    };
    let binding = challenge(provider, &csrf, session);
    let step = state
        .archive
        .start_provider_step(&binding, &Secret::new(details))
        .await;
    let Ok(cookie) = step else {
        return failed(state, "cannot store sign-in");
    };
    let mut answer = redirect(&url);
    answer
        .headers_mut()
        .append(SET_COOKIE, state.cookies.new_provider(&cookie));
    answer
}

async fn finish(state: &Arc<State>, provider: &Provider, visitor: &Visitor) -> Response {
    let headers = visitor.headers();
    let Some(cookie) = state.cookies.provider(headers) else {
        return failed(state, "no pending sign-in");
    };
    let Some(csrf) = visitor.query.get("state") else {
        return failed(state, "missing state");
    };
    let actor = match authentication::session(state, headers).await {
        Ok(actor) => actor,
        Err(error) => return server_problem(state, headers, error),
    };
    let session = actor.as_ref().and_then(|_| state.cookies.session(headers));
    let binding = challenge(provider, csrf, session);
    let Ok(Some(private)) = state.archive.take_provider_step(cookie, &binding).await else {
        return failed(state, "unknown or expired sign-in");
    };
    let Ok(pending) = serde_json::from_str::<Pending>(private.expose()) else {
        return failed(state, "invalid pending sign-in");
    };
    let mut answer = complete(state, provider, visitor, pending, actor).await;
    answer
        .headers_mut()
        .append(SET_COOKIE, state.cookies.no_provider());
    answer
}

async fn complete(
    state: &Arc<State>,
    provider: &Provider,
    visitor: &Visitor,
    pending: Pending,
    actor: Option<depaper_core::Actor>,
) -> Response {
    if let Some(error) = visitor.query.get("error") {
        if error == "access_denied" {
            tracing::warn!("provider sign-in canceled");
            return redirect(&format!("{}{CANCELED}", state.base()));
        }
        return failed(state, "provider returned an error");
    }
    let Some(code) = visitor.query.get("code").filter(|code| !code.is_empty()) else {
        return failed(state, "missing code");
    };
    let service = match Connection::discover(provider, &pending.callback).await {
        Ok(service) => service,
        Err(reason) => return failed(state, reason),
    };
    let settings = &state.settings.sign_in;
    let person = match service
        .finish(settings, provider, code, pending.proof)
        .await
    {
        Ok(person) => person,
        Err(reason) => return failed(state, reason),
    };
    let identity = person.identity(provider);
    let headers = visitor.headers();
    let to = Destination::read(state, &visitor.visit, Some(&pending.next));
    if let Some(actor) = actor {
        return match state.archive.link_provider(&actor, identity).await {
            Ok(true) => sign_in::go_to(&to),
            Ok(false) => failed(state, "identity already linked"),
            Err(error) => server_problem(state, headers, error.into()),
        };
    }
    let rules = rules(state);
    let method = Some((provider.id.as_str(), person.subject.as_str()));
    let session = match state.archive.provider_sign_in(identity, rules).await {
        Ok(PasswordCheck::Right(actor)) => {
            let key = state
                .archive
                .start_client_session(
                    depaper_core::LoginClient::Browser,
                    &actor,
                    settings.session_age,
                    method,
                )
                .await;
            key.map(|value| value.map(|key| Session { key }.answer(state, headers, &to)))
        }
        Ok(PasswordCheck::NeedsCode(user)) => second_step::begin(state, &user, &to, method).await,
        Ok(PasswordCheck::Inactive) => return redirect(&format!("{}{INACTIVE}", state.base())),
        Ok(PasswordCheck::Unconfirmed(waiting)) => {
            return sign_up::ask_again(state, &visitor.visit, headers, waiting).await;
        }
        Ok(PasswordCheck::Wrong) => {
            return signup::offer(state, visitor, provider, person, &to).await;
        }
        Err(error) => return server_problem(state, headers, error.into()),
    };
    match session {
        Ok(Some(answer)) => answer,
        Ok(None) => failed(state, "account changed"),
        Err(error) => server_problem(state, headers, error.into()),
    }
}

pub(crate) fn rules(state: &State) -> ProviderRules<'_> {
    let settings = &state.settings.sign_in;
    ProviderRules {
        sync_groups: settings.sync_groups,
        superuser_group: settings.superuser_group.as_deref(),
        staff_group: settings.staff_group.as_deref(),
    }
}

/// Settings used to interpret a verified identity. A server with a different
/// source for the account data needs a fresh visit to its provider.
#[derive(Serialize, Deserialize)]
pub(crate) struct RegistrationSource {
    service: String,
    issuer: String,
    client: String,
    group_claim: String,
    fetch_userinfo: bool,
}

impl RegistrationSource {
    pub fn new(provider: &Provider, settings: &depaper_config::SignIn) -> Self {
        Self {
            service: provider.id.clone(),
            issuer: provider.issuer.clone(),
            client: provider.client_id.clone(),
            group_claim: settings.group_claim.clone(),
            fetch_userinfo: provider.fetch_userinfo,
        }
    }

    pub fn current<'a>(&self, settings: &'a depaper_config::SignIn) -> Option<&'a Provider> {
        settings.providers.iter().find(|p| {
            p.id == self.service
                && p.issuer == self.issuer
                && p.client_id == self.client
                && p.fetch_userinfo == self.fetch_userinfo
                && settings.group_claim == self.group_claim
        })
    }
}

pub(crate) async fn register(
    state: &State,
    provider: &Provider,
    person: &protocol::Person,
    name: &str,
    email: &str,
    pending: Option<&depaper_core::PendingProviderStep>,
) -> Result<Option<depaper_core::NewAccount>, depaper_core::Error> {
    let settings = &state.settings.sign_in;
    let mut groups = state.settings.accounts.default_groups.clone();
    groups.extend_from_slice(&settings.provider_groups);
    let signup = depaper_core::SignUpRules {
        is_open: settings.provider_sign_up,
        groups: &groups,
    };
    state
        .archive
        .sign_up_with_provider(
            name,
            email,
            signup,
            person.identity(provider),
            rules(state),
            pending,
        )
        .await
}
