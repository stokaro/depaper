//! Sign-in and registration use the same local policies and the same
//! identity checks as the browser forms. Only a completed login issues keys.

use axum::http::StatusCode;
use axum::response::Response;
use depaper_config::Provider;
use depaper_core::{Error, NewAccount, PasswordCheck, PendingProviderStep, Secret, SignUp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Answer, Pending, SignIn, error, reply};
use crate::api::{Values, is_mail_address};
use crate::provider::{
    self,
    protocol::{Connection, Person},
};
use crate::sign_in::Destination;
use crate::sign_up;

/// Only verified identity data goes into the existing, short-lived sealed
/// storage. A form can change the local name and email, never the subject.
#[derive(Serialize, Deserialize)]
struct Offer {
    source: provider::RegistrationSource,
    person: Person,
}

pub(super) struct Registration<'a> {
    provider: &'a Provider,
    person: Person,
    step: PendingProviderStep,
}

impl Registration<'_> {
    fn information(&self) -> Response {
        let person = &self.person;
        let name = person.name.as_deref().unwrap_or_default();
        let email = person.email.as_deref().unwrap_or_default();
        let mut suggestions = Vec::new();
        if is_mail_address(email) {
            suggestions.push(json!({"email":email,"primary":true,"verified":false}));
        }
        reply(
            StatusCode::OK,
            json!({"data":{
                "email":suggestions,
                "account":{
                    "uid":person.subject,
                    "display":name,
                    "provider":super::service(self.provider)
                },
                "user":{"id":null,"username":name,"display":name,"email":email,"has_usable_password":false}
            }}),
        )
    }
}

fn form_error(param: &str, code: &str, message: &str) -> Value {
    json!({"param":param,"code":code,"message":message})
}

fn no_token() -> Response {
    reply(
        StatusCode::BAD_REQUEST,
        json!({"errors":[{"param":"token","code":"invalid_token","message":"The provider could not confirm the account."}]}),
    )
}

fn closed() -> Response {
    error(
        StatusCode::FORBIDDEN,
        "signup_closed",
        "This archive is closed to new accounts.",
    )
}

fn incomplete() -> Response {
    error(
        StatusCode::BAD_REQUEST,
        "invalid_signup",
        "Check the name, email and password.",
    )
}

impl SignIn<'_> {
    pub(super) async fn provider(&self, fields: &Values, redirect: bool) -> Answer {
        let state = self.state;
        let settings = &state.settings.sign_in;
        let field = |name| fields.get(name).and_then(Value::as_str);
        if !redirect {
            let mut errors = Vec::new();
            for param in ["provider", "process", "token"] {
                if fields
                    .get(param)
                    .is_none_or(|value| value.is_null() || value == "")
                {
                    errors
                        .push(json!({"param":param,"code":"required","message":"Enter a value."}));
                }
            }
            if !errors.is_empty() {
                if fields.get("token").is_none_or(|value| !value.is_object()) {
                    errors.push(json!({"param":"token","code":"invalid_token","message":"The provider could not confirm the account."}));
                }
                return Ok(reply(StatusCode::BAD_REQUEST, json!({"errors":errors})));
            }
        }
        let Some(service) = settings
            .providers
            .iter()
            .find(|p| Some(p.id.as_str()) == field("provider"))
        else {
            return Ok(no_token());
        };
        if field("process") != Some("login") {
            return Ok(no_token());
        }
        if redirect {
            let to = Destination::read(state, &self.visit, field("callback_url"));
            return Ok(provider::begin(state, service, &self.visit, &to, None).await);
        }
        let part = |key: &str| {
            fields
                .get("token")?
                .get(key)?
                .as_str()
                .filter(|s| !s.is_empty())
        };
        let Some(token) = part("id_token") else {
            return Ok(no_token());
        };
        if part("client_id") != Some(&service.client_id) {
            return Ok(no_token());
        }
        let person =
            match Connection::from_app(settings, service, token, part("access_token")).await {
                Err(reason) => {
                    tracing::warn!("provider sign-in failed: {reason}");
                    return Ok(no_token());
                }
                Ok(person) => person,
            };
        let checked = state
            .archive
            .provider_sign_in(person.identity(service), provider::rules(state))
            .await?;
        if matches!(checked, PasswordCheck::Wrong) {
            return self.new_identity(service, person).await;
        }
        self.begin(checked, Some((&service.id, &person.subject)))
            .await
    }

    async fn new_identity(&self, service: &Provider, person: Person) -> Answer {
        let state = self.state;
        let settings = &state.settings.sign_in;
        if !settings.provider_sign_up {
            return Ok(closed());
        }
        let name = person.name.as_deref().unwrap_or_default().trim();
        let email = person.email.as_deref().unwrap_or_default().trim();
        if settings.automatic_sign_up && !name.is_empty() && is_mail_address(email) {
            self.limit_registration()?;
            let result = provider::register(state, service, &person, name, email, None).await;
            match result {
                Ok(Some(account)) => {
                    return self
                        .registered(account, Some((&service.id, &person.subject)))
                        .await;
                }
                Ok(None) => return Ok(no_token()),
                Err(Error::Invalid(_)) => {}
                Err(error) => return Err(error.into()),
            }
        }
        let offer = Offer {
            source: provider::RegistrationSource::new(service, settings),
            person,
        };
        let details = serde_json::to_string(&offer).expect("only strings, lists and a boolean");
        let key = state
            .archive
            .start_provider_signup(self.client, &Secret::new(details))
            .await?;
        Ok(self.choices(
            StatusCode::UNAUTHORIZED,
            Some(Pending::Registration),
            Some(&key),
        ))
    }

    pub(super) async fn registration(&self, key: &str) -> Result<Option<Registration<'_>>, Error> {
        let settings = &self.state.settings.sign_in;
        if !settings.provider_sign_up {
            return Ok(None);
        }
        let Some(step) = self
            .state
            .archive
            .pending_provider_signup(self.client, key)
            .await?
        else {
            return Ok(None);
        };
        let Ok(offer) = serde_json::from_str::<Offer>(step.details().expose()) else {
            return Ok(None);
        };
        let provider = offer.source.current(settings);
        Ok(provider.map(|provider| Registration {
            provider,
            person: offer.person,
            step,
        }))
    }

    pub(super) async fn provider_signup(&self, fields: Option<&Values>) -> Answer {
        let conflict = || reply(StatusCode::CONFLICT, json!({}));
        let Some(key) = self.step() else {
            return Ok(conflict());
        };
        if !self.state.settings.sign_in.provider_sign_up {
            return Ok(closed());
        }
        let Some(registration) = self.registration(key).await? else {
            return Ok(conflict());
        };
        let Some(fields) = fields else {
            return Ok(registration.information());
        };
        let field = |name| {
            fields
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
        };
        let name = field("username");
        let email = field("email");
        let mut errors = Vec::new();
        for (param, value) in [("username", name), ("email", email)] {
            if value.is_empty() {
                errors.push(form_error(param, "required", "Enter a value."));
            }
        }
        if !email.is_empty() && !is_mail_address(email) {
            errors.push(form_error(
                "email",
                "invalid",
                "Enter a valid email address.",
            ));
        }
        if !errors.is_empty() {
            return Ok(reply(StatusCode::BAD_REQUEST, json!({"errors":errors})));
        }
        self.limit_registration()?;
        let Registration {
            provider,
            person,
            step,
        } = registration;
        match provider::register(self.state, provider, &person, name, email, Some(&step)).await {
            Ok(Some(account)) => {
                self.registered(account, Some((&provider.id, &person.subject)))
                    .await
            }
            Ok(None) => Ok(conflict()),
            Err(Error::Invalid(problems)) => {
                let errors: Vec<_> = problems
                    .into_iter()
                    .map(|problem| form_error(problem.field, "invalid", "Choose another value."))
                    .collect();
                Ok(reply(StatusCode::BAD_REQUEST, json!({"errors":errors})))
            }
            Err(error) => Err(error.into()),
        }
    }

    fn limit_registration(&self) -> Result<(), crate::api::Failure> {
        self.state
            .account_mail
            .count_client(self.visit.client)
            .map_err(|detail| crate::api::Failure::Refused(StatusCode::TOO_MANY_REQUESTS, detail))
    }

    pub(super) async fn register(&self, fields: &Values) -> Answer {
        let state = self.state;
        let rules = sign_up::rules(state);
        if !rules.is_open {
            return Ok(closed());
        }
        let field = |name| fields.get(name).and_then(Value::as_str).unwrap_or_default();
        let username = field("username").trim();
        let password = field("password");
        let email = field("email").trim();
        let mut errors = vec![];
        for (param, missing) in [
            ("username", username.is_empty()),
            ("password", password.is_empty()),
            (
                "email",
                email.is_empty() && state.account_mail.needs_confirmation(),
            ),
        ] {
            if missing {
                errors.push(json!({"param":param,"code":"required","message":"Enter a value."}));
            }
        }
        if !errors.is_empty() {
            return Ok(reply(StatusCode::BAD_REQUEST, json!({"errors":errors})));
        }
        if !email.is_empty() && !is_mail_address(email) {
            return Ok(incomplete());
        }
        self.limit_registration()?;
        let new = SignUp {
            username: username.into(),
            password: password.into(),
            email: email.into(),
        };
        match state.archive.sign_up(new, rules).await {
            Ok(Some(account)) => self.registered(account, None).await,
            Ok(None) => Ok(closed()),
            Err(Error::Invalid(_)) => Ok(incomplete()),
            Err(error) => Err(error.into()),
        }
    }

    async fn registered(&self, account: NewAccount, identity: Option<(&str, &str)>) -> Answer {
        if sign_up::notify(self.state, &self.visit, self.headers, &account).await {
            return Ok(reply(
                StatusCode::UNAUTHORIZED,
                json!({
                    "data":{"flows":[{"id":"verify_email","is_pending":true}]},
                    "meta":{"is_authenticated":false}
                }),
            ));
        }
        self.begin(PasswordCheck::Right(account.actor), identity)
            .await
    }
}
