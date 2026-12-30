//! Mail OAuth has a single callback for two providers. A session, owner,
//! provider and registration select one pending request. A query parameter
//! alone can never choose where a code goes.

use axum::http::StatusCode;
use axum::response::Response;
use depaper_config::{MailClient, MailProviders};
use depaper_core::{
    Action, Kind, MailGrant, MailProvider, MailTokenSource, MailTokens, Right, Secret,
};
use futures_util::future::BoxFuture;
use openidconnect::PkceCodeChallenge;
use schemars::SchemaGenerator;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::sync::Arc;
use std::time::Duration;
use url::Url;

use crate::api::{Answer, Call, Endpoint, Failure, Parameter, Permission};
use crate::texts::Text;

const GOOGLE: &str = "https://mail.google.com/";
const MICROSOFT: &str = "offline_access https://outlook.office.com/IMAP.AccessAsUser.All";
const ADD: Right = Right::To(Action::Add, Kind::MailAccount);

struct Registration<'a> {
    provider: MailProvider,
    callback: &'a str,
    client: &'a MailClient,
}

impl<'a> Registration<'a> {
    fn for_provider(settings: &'a MailProviders, provider: MailProvider) -> Option<Self> {
        let client = match provider {
            MailProvider::Gmail => settings.gmail.as_ref()?,
            MailProvider::Outlook => settings.outlook.as_ref()?,
        };
        Some(Self {
            provider,
            callback: settings.callback.as_deref()?,
            client,
        })
    }

    async fn binding(&self, call: &Call) -> Result<Option<String>, Failure> {
        let state = &call.request.state;
        let Some(session) = state.cookies.session(call.headers()) else {
            return Ok(None);
        };
        let Some(owner) = call.actor.user_id() else {
            return Ok(None);
        };
        // A token or HTTP Basic can identify the caller without checking the cookie.
        if crate::authentication::explicit(call.headers()) {
            let browser = crate::authentication::session(state, call.headers()).await?;
            if browser.and_then(|actor| actor.user_id()) != Some(owner) {
                return Ok(None);
            }
        }
        let server = match self.provider {
            MailProvider::Gmail => "gmail",
            MailProvider::Outlook => "outlook",
        };
        Ok(Some(
            json!([
                "mail",
                server,
                self.client.client_id,
                self.callback,
                owner,
                session
            ])
            .to_string(),
        ))
    }

    async fn offer(&self, call: &Call, settings: &mut Map<String, Value>) -> Result<(), Failure> {
        let Some(binding) = self.binding(call).await? else {
            return Ok(());
        };
        let (key, address, scope) = match self.provider {
            MailProvider::Gmail => (
                "gmail_oauth_url",
                "https://accounts.google.com/o/oauth2/v2/auth",
                GOOGLE,
            ),
            MailProvider::Outlook => (
                "outlook_oauth_url",
                "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
                MICROSOFT,
            ),
        };
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let private = Secret::new(verifier.secret().clone());
        let state = call
            .request
            .state
            .archive
            .start_provider_step(&binding, &private)
            .await?;
        let mut url = Url::parse(address).expect("fixed provider address");
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("client_id", &self.client.client_id)
                .append_pair("response_type", "code")
                .append_pair("redirect_uri", self.callback)
                .append_pair("scope", scope)
                .append_pair("state", &state)
                .append_pair("code_challenge", challenge.as_str())
                .append_pair("code_challenge_method", "S256");
            match self.provider {
                MailProvider::Gmail => {
                    query
                        .append_pair("access_type", "offline")
                        .append_pair("prompt", "consent");
                }
                MailProvider::Outlook => {
                    query.append_pair("response_mode", "query");
                }
            }
        }
        settings.insert(key.into(), Value::String(url.into()));
        Ok(())
    }
}

pub(crate) fn remove_links(settings: &mut Map<String, Value>) {
    settings.remove("gmail_oauth_url");
    settings.remove("outlook_oauth_url");
}

pub(crate) async fn offers(call: &Call, settings: &mut Map<String, Value>) -> Result<(), Failure> {
    remove_links(settings);
    if call.actor.may(ADD) {
        let config = &call.request.state.settings.mail_providers;
        for provider in [MailProvider::Gmail, MailProvider::Outlook] {
            if let Some(registration) = Registration::for_provider(config, provider) {
                registration.offer(call, settings).await?;
            }
        }
    }
    Ok(())
}

pub(crate) fn endpoint() -> Endpoint<Call> {
    Endpoint::new("oauth/callback/", Permission::SignedIn)
        .plain_failures()
        .formats(&[crate::api::ANY])
        .get("return", finish)
        .parameters(vec![
            Parameter::text("state", "The one-time value from the sign-in link"),
            Parameter::text("code", "The authorization code from the mail provider"),
            Parameter::text(
                "scope",
                "The mail scope returned by Google. Microsoft omits it.",
            ),
        ])
}

struct Back(String);

impl Answer for Back {
    const STATUS: StatusCode = StatusCode::FOUND;
    const MEDIA_TYPE: &'static str = "text/html";
    fn schema(_: &mut SchemaGenerator) -> Option<Value> {
        None
    }
    fn into_response(self) -> Response {
        crate::pages::not_stored(crate::redirect(&self.0))
    }
}

async fn finish(call: Call) -> Result<Back, Failure> {
    let state = &call.request.state;
    let refused = || Failure::Plain(StatusCode::BAD_REQUEST, Text::ObjectNotAllowed);
    if !call.actor.may(ADD) {
        return Err(refused());
    }
    let query = &call.request.query;
    let single = |key| {
        let mut items = query.all(key);
        let value = items.next()?;
        (items.next().is_none() && !value.is_empty()).then_some(value)
    };
    let provider = match query.get("scope") {
        None => MailProvider::Outlook,
        Some(_)
            if single("scope")
                .is_some_and(|s| s.split_ascii_whitespace().any(|part| part == GOOGLE)) =>
        {
            MailProvider::Gmail
        }
        _ => return Err(refused()),
    };
    let registration =
        Registration::for_provider(&state.settings.mail_providers, provider).ok_or_else(refused)?;
    let binding = registration.binding(&call).await?.ok_or_else(refused)?;
    let key = single("state").ok_or_else(refused)?;
    let verifier = state
        .archive
        .take_provider_step(key, &binding)
        .await?
        .ok_or_else(refused)?;
    let code = single("code").ok_or_else(refused)?;
    let connected = state
        .archive
        .connect_mail(
            &call.actor,
            provider,
            Secret::new(code.to_owned()),
            verifier,
        )
        .await?;
    let base = state.base();
    Ok(match connected {
        Some(id) => Back(format!("{base}/mail?oauth_success=1&account_id={id}")),
        None => {
            tracing::warn!(?provider, "the mail provider did not grant offline access");
            Back(format!("{base}/mail?oauth_success=0"))
        }
    })
}

/// The same registrations serve both workers and the browser callback.
/// Provider endpoints are fixed. Never forward a credential on a redirect.
pub fn mail_tokens(settings: &depaper_config::Settings) -> Arc<dyn MailTokenSource> {
    Arc::new(Issuer(settings.mail_providers.clone()))
}

#[derive(Debug)]
struct Issuer(MailProviders);

impl MailTokenSource for Issuer {
    fn configured(&self, provider: MailProvider) -> bool {
        Registration::for_provider(&self.0, provider).is_some()
    }

    fn request(
        &self,
        provider: MailProvider,
        grant: MailGrant,
    ) -> BoxFuture<'_, Option<MailTokens>> {
        Box::pin(async move {
            let client = Registration::for_provider(&self.0, provider)?;
            let address = match provider {
                MailProvider::Gmail => "https://oauth2.googleapis.com/token",
                MailProvider::Outlook => {
                    "https://login.microsoftonline.com/common/oauth2/v2.0/token"
                }
            };
            client.tokens(address, grant).await
        })
    }
}

#[derive(Deserialize)]
struct Granted {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: i64,
    token_type: String,
}

impl Registration<'_> {
    // Forward neither the response nor a request error. Both may contain a code,
    // a token or a client secret. Token times use the start of the request.
    async fn tokens(&self, address: &str, grant: MailGrant) -> Option<MailTokens> {
        let mut fields = vec![
            ("client_id", self.client.client_id.as_str()),
            ("client_secret", self.client.secret.expose()),
        ];
        match &grant {
            MailGrant::Code { code, verifier } => fields.extend([
                ("grant_type", "authorization_code"),
                ("code", code.expose()),
                ("redirect_uri", self.callback),
                ("code_verifier", verifier.expose()),
            ]),
            MailGrant::Refresh(refresh) => fields.extend([
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh.expose()),
            ]),
        }
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .ok()?;
        let start = jiff::Timestamp::now().as_microsecond();
        let mut response = client.post(address).form(&fields).send().await.ok()?;
        if response.status() != StatusCode::OK {
            return None;
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if body.len().saturating_add(chunk.len()) > 65536 {
                return None;
            }
            body.extend_from_slice(&chunk);
        }
        let answer: Granted = serde_json::from_slice(&body).ok()?;
        let valid = |text: &str| {
            !text.is_empty() && text.len() <= 8192 && text.bytes().all(|b| b.is_ascii_graphic())
        };
        if !answer.token_type.eq_ignore_ascii_case("Bearer")
            || !valid(&answer.access_token)
            || answer.refresh_token.as_deref().is_some_and(|s| !valid(s))
            || answer.expires_in <= 0
        {
            return None;
        }
        let end = start.checked_add(answer.expires_in.checked_mul(1_000_000)?)?;
        let expires_at = jiff::Timestamp::from_microsecond(end)
            .ok()?
            .as_microsecond();
        Some(MailTokens {
            access: Secret::new(answer.access_token),
            refresh: answer.refresh_token.map(Secret::new),
            expires_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, response::Redirect, routing::post};
    use std::collections::BTreeMap;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn a_provider_gets_only_the_fields_of_the_grant() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let secret = crate::password::random_password();
        let client = MailClient {
            client_id: "client".to_owned(),
            secret: depaper_config::Password::new(secret.clone()),
        };
        let register = Registration {
            provider: MailProvider::Gmail,
            callback: "https://depaper.test/docs/api/oauth/callback/",
            client: &client,
        };
        let exchange = move |body: String| async move {
            let fields: BTreeMap<_, _> = form_urlencoded::parse(body.as_bytes())
                .into_owned()
                .collect();
            assert_eq!(fields["client_id"], "client");
            assert_eq!(fields["client_secret"], secret);
            let mut answer =
                json!({"access_token":"access","token_type":"bearer","expires_in":3600});
            match fields["grant_type"].as_str() {
                "authorization_code" => {
                    assert_eq!(fields.len(), 6);
                    assert_eq!(fields["code"], "value & code");
                    assert_eq!(fields["code_verifier"], "verifier");
                    assert_eq!(
                        fields["redirect_uri"],
                        "https://depaper.test/docs/api/oauth/callback/"
                    );
                    answer["refresh_token"] = json!("renew");
                }
                "refresh_token" => {
                    assert_eq!(fields.len(), 4);
                    assert_eq!(fields["refresh_token"], "renew");
                }
                _ => panic!("unexpected grant"),
            }
            Json(answer)
        };
        let router=Router::new()
            .route("/token",post(exchange))
            .route("/elsewhere",post(||async{Redirect::temporary("/token")}))
            .route("/invalid",post(||async{Json(json!({"access_token":"access","token_type":"Bearer","expires_in":i64::MAX}))}))
            .route("/large",post(||async{Json(json!({"access_token":"access","token_type":"Bearer","expires_in":60,"extra":"x".repeat(66_000)}))}));
        let handle = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let grant = MailGrant::Code {
            code: Secret::new("value & code".into()),
            verifier: Secret::new("verifier".into()),
        };
        let before = jiff::Timestamp::now().as_microsecond();
        let tokens = register
            .tokens(&format!("{base}/token"), grant)
            .await
            .unwrap();
        assert_eq!(tokens.access.expose(), "access");
        assert!(tokens.expires_at >= before + 3_600_000_000);
        let refresh = tokens.refresh.unwrap();
        let new = register
            .tokens(
                &format!("{base}/token"),
                MailGrant::Refresh(refresh.clone()),
            )
            .await
            .unwrap();
        assert!(new.refresh.is_none());
        for path in ["elsewhere", "invalid", "large"] {
            let answer = register
                .tokens(
                    &format!("{base}/{path}"),
                    MailGrant::Refresh(refresh.clone()),
                )
                .await;
            assert!(answer.is_none(), "{path}");
        }
        handle.abort();
    }
}
