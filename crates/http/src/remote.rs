//! The server accepts an identity only after the host and the connection
//! address have been checked. The identity starts a normal browser session.

use std::{net::SocketAddr, sync::Arc};

use axum::{
    Router,
    extract::{ConnectInfo, MatchedPath, Request, State as Shared},
    http::{
        HeaderMap, StatusCode,
        header::{ORIGIN, SET_COOKIE},
    },
    middleware::{self, Next},
    response::{IntoResponse, Response},
};

use crate::{State, api::Failure, authentication, sign_in::Session, texts::Text};

/// Only an assertion on this request replaces a CSRF token. A session from a
/// previous assertion and an automatic session still require one.
#[derive(Clone, Copy)]
pub(crate) struct Asserted;

pub(crate) fn around(router: Router, state: &Arc<State>) -> Router {
    let sign_in = &state.settings.sign_in;
    let proxy = sign_in.remote_user || sign_in.remote_user_api;
    if !proxy && sign_in.auto_login.is_none() {
        return router;
    }
    if proxy {
        tracing::warn!(
            "proxy sign-in is enabled. Block direct access and replace the identity header at the proxy. The proxy must authenticate users and check second factors"
        );
        if state.settings.proxy.trusted_proxies.is_empty() {
            tracing::warn!(
                "PAPERLESS_TRUSTED_PROXIES is empty. Every connection can name any user"
            );
        }
    }
    if sign_in.auto_login.is_some() {
        tracing::warn!(
            "PAPERLESS_AUTO_LOGIN_USERNAME is set. Every visitor can use that account, including all its administrator privileges. Restrict access to this server"
        );
    }
    router.layer(middleware::from_fn_with_state(Arc::clone(state), answer))
}

async fn answer(Shared(state): Shared<Arc<State>>, mut request: Request, next: Next) -> Response {
    let mut cookies = HeaderMap::new();
    if let Err(failure) = identify(&state, &mut request, &mut cookies).await {
        return failure.into_response();
    }
    let mut response = next.run(request).await;
    for cookie in cookies.get_all(SET_COOKIE) {
        // A form can already have issued its own fresh CSRF token. The
        // browser must receive the one embedded in the form. Likewise a
        // handler that ended the session must get the last word.
        let name = cookie.as_bytes().split(|&b| b == b'=').next();
        let existing = response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .any(|sent| sent.as_bytes().split(|&b| b == b'=').next() == name);
        if !existing {
            response.headers_mut().append(SET_COOKIE, cookie.clone());
        }
    }
    response
}

fn assertion<'a>(
    state: &State,
    request: &'a Request,
    api: bool,
) -> Result<Option<&'a str>, Failure> {
    let settings = &state.settings.sign_in;
    if !(settings.remote_user_api || settings.remote_user && !api) {
        return Ok(None);
    }
    if !state.settings.proxy.trusted_proxies.is_empty() {
        let peer = request.extensions().get::<ConnectInfo<SocketAddr>>();
        if !peer.is_some_and(|peer| state.addresses.is_proxy(peer.0.ip().to_canonical())) {
            return Ok(None);
        }
    }
    let mut all = request.headers().get_all(&settings.remote_header).iter();
    let Some(value) = all.next() else {
        return Ok(None);
    };
    let invalid = || authentication::missing(state, request.headers());
    let name = std::str::from_utf8(value.as_bytes()).map_err(|_| invalid())?;
    if all.next().is_some() || name.contains(',') {
        return Err(invalid());
    }
    Ok((!name.is_empty()).then_some(name))
}

async fn identify(
    state: &State,
    request: &mut Request,
    cookies: &mut HeaderMap,
) -> Result<(), Failure> {
    let path = request.uri().path();
    let api = path.starts_with("/api/");
    if matches!(
        path,
        "/healthz"
            | "/favicon.ico"
            | "/manifest.webmanifest"
            | "/logo/"
            | "/logo"
            | "/accounts/logout/"
            | "/api/auth/logout/"
    ) || path.starts_with("/logo/")
        || path.starts_with("/api/auth/headless/app/")
        // Only the fallback can serve a static file. An operator can put
        // the static URL under a registered API or account route.
        || (request.extensions().get::<MatchedPath>().is_none()
            && state.web.file_name(path).is_some())
    {
        return Ok(());
    }
    let rules = &state.settings.sign_in;
    let name = assertion(state, request, api)?;
    if name.is_none()
        && (rules.auto_login.is_none()
            || path == "/api/token/"
            || api && authentication::explicit(request.headers()))
    {
        return Ok(());
    }
    let current = authentication::session(state, request.headers()).await?;
    if let Some(name) = name {
        if api
            && !request.method().is_safe()
            && let Some(origin) = request.headers().get(ORIGIN)
        {
            let visit = state.visit(request.headers(), request.extensions());
            if !state.addresses.is_trusted_origin(origin, &visit) {
                return Err(Failure::Refused(StatusCode::FORBIDDEN, Text::UnknownOrigin));
            }
        }
        let same = current.as_ref().and_then(depaper_core::Actor::name) == Some(name);
        if !same {
            if let Some(previous) = state.cookies.session(request.headers()) {
                state.archive.end_session(previous).await?;
            }
            let Some(key) = state.archive.proxy_session(name, rules.session_age).await? else {
                return Err(authentication::missing(state, request.headers()));
            };
            install(state, request, cookies, key)?;
        }
        request.extensions_mut().insert(Asserted);
    } else if current.is_none()
        && let Some(name) = &rules.auto_login
        && let Some(key) = state
            .archive
            .automatic_session(name, rules.session_age)
            .await?
    {
        install(state, request, cookies, key)?;
    }
    Ok(())
}

fn install(
    state: &State,
    request: &mut Request,
    cookies: &mut HeaderMap,
    key: String,
) -> Result<(), Failure> {
    let session = Session { key };
    session.set_cookies(state, request.headers(), cookies)?;
    state
        .cookies
        .replace_session(request.headers_mut(), &session.key);
    Ok(())
}
