//! The JSON sign-in endpoints have their own status envelope and use
//! either browser cookies or an application session, never both.

mod register;

use std::sync::Arc;
use std::time::Duration;

use axum::extract::Request;
use axum::http::header::{ALLOW, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing::any};
use depaper_core::{
    Actor, CodeCheck, LoginClient, LoginMethods, PasswordCheck, go_first, same_account,
};
use serde_json::{Value, json};

use crate::address::Visit;
use crate::api::{Failure, Values};
use crate::pages::not_stored;
use crate::random::random_text;
use crate::{State, authentication, limit, sign_in};

type Answer = Result<Response, Failure>;
const SESSION: &str = "x-session-token";

#[derive(Clone, Copy)]
enum Action {
    Config,
    Status,
    Login,
    Code,
    Redirect,
    Token,
    Register,
    ProviderSignup,
}

pub(crate) fn router(state: &Arc<State>) -> Router {
    let mut router = Router::new();
    for (name, client) in [("app", LoginClient::App), ("browser", LoginClient::Browser)] {
        for (path, action) in [
            ("config", Action::Config),
            ("auth/session", Action::Status),
            ("auth/login", Action::Login),
            ("auth/signup", Action::Register),
            ("auth/provider/token", Action::Token),
            ("auth/provider/signup", Action::ProviderSignup),
            ("auth/provider/redirect", Action::Redirect),
            ("auth/2fa/authenticate", Action::Code),
        ] {
            if matches!(action, Action::Redirect) && client == LoginClient::App {
                continue;
            }
            let state = Arc::clone(state);
            let handler = move |request: Request| async move {
                let answer = handle(&state, client, action, request)
                    .await
                    .unwrap_or_else(IntoResponse::into_response);
                not_stored(answer)
            };
            router = router.route(
                &format!("/api/auth/headless/{name}/v1/{path}"),
                any(handler),
            );
        }
    }
    router
}

fn reply(status: StatusCode, mut body: Value) -> Response {
    body["status"] = json!(status.as_u16());
    (status, Json(body)).into_response()
}

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    reply(status, json!({"errors":[{"code":code,"message":message}]}))
}

fn invalid() -> Response {
    error(
        StatusCode::BAD_REQUEST,
        "invalid_login",
        "Check your username and password.",
    )
}

fn service(provider: &depaper_config::Provider) -> Value {
    let issuer = provider.issuer.trim_end_matches('/');
    json!({
        "name":provider.name,"id":provider.id,"client_id":provider.client_id,
        "openid_configuration_url":format!("{issuer}/.well-known/openid-configuration"),
        "flows":["provider_redirect","provider_token"]
    })
}

enum Pending {
    Code,
    Registration,
}

fn config(state: &State, client: LoginClient) -> Response {
    let passwords = client == LoginClient::App || !state.settings.sign_in.disable_passwords;
    let login_methods = if passwords {
        json!(["username"])
    } else {
        json!([])
    };
    let settings = &state.settings;
    let mut providers: Vec<_> = settings.sign_in.providers.iter().collect();
    providers.sort_by_key(|provider| &provider.name);
    let services: Vec<_> = providers.into_iter().map(service).collect();
    reply(
        StatusCode::OK,
        json!({"data":{
            "account":{
                "authentication_method":"username","login_methods":login_methods,
                "is_open_for_signup":settings.accounts.allow_sign_up && !settings.sign_in.disable_passwords,
                "email_verification_by_code_enabled":false,"login_by_code_enabled":false,
                "password_reset_by_code_enabled":false
            },
            "mfa":{"supported_types":["recovery_codes","totp"],"passkey_login_enabled":false},
            "socialaccount":{"providers":services}
        }}),
    )
}

struct SignIn<'a> {
    state: &'a Arc<State>,
    client: LoginClient,
    headers: &'a HeaderMap,
    visit: Visit,
}

async fn handle(
    state: &Arc<State>,
    client: LoginClient,
    action: Action,
    request: Request,
) -> Answer {
    let (parts, body) = request.into_parts();
    let headers = &parts.headers;
    let call = SignIn {
        state,
        client,
        headers,
        visit: state.visit(headers, &parts.extensions),
    };
    let allowed = match action {
        Action::Config => "GET, HEAD, OPTIONS",
        Action::ProviderSignup => "GET, HEAD, POST, OPTIONS",
        Action::Status => "GET, HEAD, DELETE, OPTIONS",
        Action::Login | Action::Code | Action::Token | Action::Redirect | Action::Register => {
            "POST, OPTIONS"
        }
    };
    let method = &parts.method;
    if method == Method::OPTIONS || !allowed.split(", ").any(|m| m == method.as_str()) {
        let status = if method == Method::OPTIONS {
            StatusCode::OK
        } else {
            StatusCode::METHOD_NOT_ALLOWED
        };
        let mut answer = status.into_response();
        answer
            .headers_mut()
            .insert(ALLOW, HeaderValue::from_static(allowed));
        return Ok(answer);
    }
    let browser = client == LoginClient::Browser;
    let fields = if method == Method::POST {
        Values::read_up_to(sign_in::LARGEST_FORM, headers, body).await?
    } else {
        Values::default()
    };
    let field = |name| fields.get(name).and_then(Value::as_str);
    if browser
        && !method.is_safe()
        && authentication::check_origin(state, headers, &call.visit, field("csrfmiddlewaretoken"))
            .is_err()
    {
        return Ok(error(
            StatusCode::FORBIDDEN,
            "csrf_failed",
            "Refresh this page and try again.",
        ));
    }
    if method == Method::POST {
        let client = call.visit.client.to_count.map(limit::network);
        state
            .token_limit
            .count(client)
            .map_err(|duration| Failure::TooMany {
                wait: duration.as_secs().max(1),
            })?;
        if let Some(key) = call.session()
            && state
                .archive
                .client_session(call.client, key)
                .await?
                .is_some()
        {
            return Ok(reply(StatusCode::CONFLICT, json!({})));
        }
    }
    let mut answer = match action {
        Action::Config => config(state, client),
        Action::Status if method == Method::DELETE => call.end().await?,
        Action::Status => call.status().await?,
        Action::Login => {
            call.password(
                field("username").unwrap_or_default().trim(),
                field("password").unwrap_or_default(),
            )
            .await?
        }
        Action::Code => call.confirm(field("code").unwrap_or_default()).await?,
        Action::Token | Action::Redirect => {
            call.provider(&fields, matches!(action, Action::Redirect))
                .await?
        }
        Action::Register => call.register(&fields).await?,
        Action::ProviderSignup => {
            call.provider_signup((method == Method::POST).then_some(&fields))
                .await?
        }
    };
    if browser && method.is_safe() && state.cookies.csrf_token(headers).is_none() {
        let token = random_text().ok_or(depaper_core::Error::NoRandomNumbers)?;
        answer
            .headers_mut()
            .append(SET_COOKIE, state.cookies.new_csrf_token(&token));
    }
    Ok(answer)
}

impl SignIn<'_> {
    fn session(&self) -> Option<&str> {
        match self.client {
            LoginClient::App => self.headers.get(SESSION)?.to_str().ok(),
            LoginClient::Browser => self.state.cookies.session(self.headers),
        }
    }

    fn step(&self) -> Option<&str> {
        match self.client {
            LoginClient::App => self.session(),
            LoginClient::Browser => self.state.cookies.second_step(self.headers),
        }
    }

    fn choices(
        &self,
        status: StatusCode,
        waiting: Option<Pending>,
        new_step: Option<&str>,
    ) -> Response {
        let browser = self.client == LoginClient::Browser;
        let settings = &self.state.settings;
        let mut flows = Vec::new();
        if !browser || !settings.sign_in.disable_passwords {
            flows.push(json!({"id":"login"}));
            if settings.accounts.allow_sign_up && !settings.sign_in.disable_passwords {
                flows.push(json!({"id":"signup"}));
            }
        }
        let providers: Vec<_> = settings.sign_in.providers.iter().map(|p| &p.id).collect();
        if !providers.is_empty() {
            if browser {
                flows.push(json!({"id":"provider_redirect","providers":providers}));
            }
            flows.push(json!({"id":"provider_token","providers":providers}));
        }
        match waiting {
            Some(Pending::Code) => flows.push(json!({"id":"mfa_authenticate","is_pending":true,"types":["recovery_codes","totp"]})),
            Some(Pending::Registration) => flows.push(json!({"id":"provider_signup","is_pending":true})),
            None => {}
        }
        let mut meta = json!({"is_authenticated":false});
        if !browser && let Some(key) = new_step {
            meta["session_token"] = json!(key);
        }
        let mut answer = reply(status, json!({"meta":meta,"data":{"flows":flows}}));
        if browser && let Some(key) = new_step {
            answer
                .headers_mut()
                .append(SET_COOKIE, self.state.cookies.new_second_step(key));
        }
        answer
    }

    async fn status(&self) -> Answer {
        let archive = &self.state.archive;
        if let Some(key) = self.session()
            && let Some((actor, methods)) = archive.client_session(self.client, key).await?
        {
            return self.signed_in(actor, methods, None).await;
        }
        let waiting = match self.step() {
            Some(key)
                if archive
                    .client_second_step(self.client, key)
                    .await?
                    .is_some() =>
            {
                Some(Pending::Code)
            }
            Some(key) if self.registration(key).await?.is_some() => Some(Pending::Registration),
            _ => None,
        };
        let status =
            if waiting.is_none() && self.client == LoginClient::App && self.session().is_some() {
                StatusCode::GONE
            } else {
                StatusCode::UNAUTHORIZED
            };
        Ok(self.choices(status, waiting, None))
    }

    async fn end(&self) -> Answer {
        let archive = &self.state.archive;
        if let Some(key) = self.session() {
            archive.end_client_session(self.client, key).await?;
        }
        if let Some(key) = self.step() {
            archive.end_client_code(self.client, key).await?;
        }
        let mut answer = self.choices(StatusCode::UNAUTHORIZED, None, None);
        if self.client == LoginClient::Browser {
            sign_in::cancel_provider(self.state, self.headers, answer.headers_mut());
            answer
                .headers_mut()
                .append(SET_COOKIE, self.state.cookies.no_session());
            answer
                .headers_mut()
                .append(SET_COOKIE, self.state.cookies.no_second_step());
        }
        Ok(answer)
    }

    async fn password(&self, name: &str, password: &str) -> Answer {
        let state = self.state;
        if self.client == LoginClient::Browser && state.settings.sign_in.disable_passwords {
            return Ok(invalid());
        }
        let mut errors = vec![];
        for (param, value) in [("username", name), ("password", password)] {
            if value.is_empty() {
                errors.push(json!({"param":param,"code":"required","message":"Enter a value."}));
            }
        }
        if !errors.is_empty() {
            return Ok(reply(StatusCode::BAD_REQUEST, json!({"errors":errors})));
        }
        let account = same_account(name);
        let started = state
            .sign_in_limit
            .start(account.clone())
            .map_err(|duration| Failure::TooMany {
                wait: duration.as_secs().max(1),
            })?;
        go_first();
        let checked =
            authentication::check_password(state, name, password, self.visit.client).await?;
        if !matches!(checked, PasswordCheck::NeedsCode(_)) {
            started.end();
        }
        if matches!(checked, PasswordCheck::Right(_)) {
            state.sign_in_limit.forget(&account);
        }
        self.begin(checked, None).await
    }

    async fn begin(&self, checked: PasswordCheck, provider: Option<(&str, &str)>) -> Answer {
        let state = self.state;
        let age = state.settings.sign_in.session_age;
        match checked {
            PasswordCheck::Right(actor) => {
                let Some(key) = state
                    .archive
                    .start_client_session(self.client, &actor, age, provider)
                    .await?
                else {
                    return Ok(invalid());
                };
                self.complete(&key).await
            }
            PasswordCheck::NeedsCode(pending) => {
                let Some(key) = state
                    .archive
                    .wait_for_client_code(self.client, &pending, provider)
                    .await?
                else {
                    return Ok(invalid());
                };
                Ok(self.choices(StatusCode::UNAUTHORIZED, Some(Pending::Code), Some(&key)))
            }
            PasswordCheck::Wrong | PasswordCheck::Inactive | PasswordCheck::Unconfirmed(_) => {
                Ok(invalid())
            }
        }
    }

    async fn confirm(&self, code: &str) -> Answer {
        let state = self.state;
        let archive = &state.archive;
        let Some(key) = self.step() else {
            return Ok(self.choices(StatusCode::UNAUTHORIZED, None, None));
        };
        let Some(name) = archive.client_second_step(self.client, key).await? else {
            return self.status().await;
        };
        let account = same_account(&name);
        let attempt = state
            .sign_in_limit
            .start(account.clone())
            .map_err(|duration| Failure::TooMany {
                wait: duration.as_secs().max(1),
            })?;
        let result = archive
            .finish_client_code(self.client, key, code, state.settings.sign_in.session_age)
            .await?;
        if !matches!(result, CodeCheck::Over) {
            attempt.end();
        }
        match result {
            CodeCheck::Right(key) => {
                state.sign_in_limit.forget(&account);
                self.complete(&key).await
            }
            CodeCheck::Wrong => {
                authentication::log_failure(&name, self.visit.client);
                Ok(error(
                    StatusCode::BAD_REQUEST,
                    "incorrect_code",
                    "Check the code and try again.",
                ))
            }
            CodeCheck::Over => Ok(self.choices(StatusCode::UNAUTHORIZED, None, None)),
        }
    }

    async fn complete(&self, key: &str) -> Answer {
        let Some((actor, methods)) = self.state.archive.client_session(self.client, key).await?
        else {
            return Ok(invalid());
        };
        self.signed_in(actor, methods, Some(key)).await
    }

    async fn signed_in(
        &self,
        actor: Actor,
        methods: Option<LoginMethods>,
        new_key: Option<&str>,
    ) -> Answer {
        let state = self.state;
        let profile = state.archive.profile(&actor).await?;
        let user = profile.user;
        let history = history(methods, &user.username, user.id);
        let data = json!({"user":{
            "id":user.id,"display":user.username,"username":user.username,
            "email":user.email,"has_usable_password":profile.has_password
        },"methods":history});
        let mut meta = json!({"is_authenticated":true});
        if self.client == LoginClient::App
            && let Some(key) = new_key
        {
            let Some(token) = state.archive.token_for_app(&actor, key).await? else {
                return Ok(invalid());
            };
            meta["session_token"] = json!(key);
            meta["access_token"] = json!(token);
        }
        let mut response = reply(StatusCode::OK, json!({"data":data,"meta":meta}));
        if self.client == LoginClient::Browser
            && let Some(key) = new_key
        {
            let session = sign_in::Session {
                key: key.to_owned(),
            };
            session.set_cookies(state, self.headers, response.headers_mut())?;
        }
        Ok(response)
    }
}

fn seconds(at: i64) -> f64 {
    Duration::from_micros(at.try_into().unwrap_or_default()).as_secs_f64()
}

fn history(methods: Option<LoginMethods>, username: &str, user: i64) -> Vec<Value> {
    let Some(methods) = methods else {
        return vec![];
    };
    let mut steps = vec![match methods.provider {
        Some((id, subject)) => json!({"method":"socialaccount","provider":id, "uid":subject}),
        None => json!({"method":"password","username":username}),
    }];
    steps[0]["at"] = json!(seconds(methods.started));
    if let Some(at) = methods.second {
        let kind = if methods.recovery {
            "recovery_codes"
        } else {
            "totp"
        };
        // The local key is (user, kind). Map the pair to an integer for clients.
        let id = (i128::from(user) * 2) - i128::from(!methods.recovery);
        steps.push(json!({"method":"mfa","type":kind,"at":seconds(at),"id":id}));
    }
    steps
}
