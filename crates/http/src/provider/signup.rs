//! A new identity needs a new account. An email address can suggest form
//! contents but can never make a link to a local user.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::response::Response;
use depaper_config::Provider;
use depaper_core::{Error, Secret, SignUpRules};
use serde::{Deserialize, Serialize};

use super::protocol::Person;
use super::{failed, rules};
use crate::api::is_mail_address;
use crate::forms::{Mistake, Visitor, form};
use crate::pages::{Field, FieldKind, Page, server_problem};
use crate::sign_in::{self, Destination};
use crate::texts::Text;
use crate::{State, authentication, redirect, sign_up};

pub(super) const ADDRESS: &str = "/accounts/3rdparty/signup/";
const STEP: &str = "sign up";

#[derive(Serialize, Deserialize)]
struct Offer {
    service: String,
    issuer: String,
    client: String,
    person: Person,
    next: String,
    expires: u64,
}

fn seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

async fn closed(state: &State, visitor: &Visitor) -> Response {
    let page = Page {
        lead: Some(Text::SignUpClosed),
        links: vec![(
            format!("{}?loggedout=1", sign_in::start(state)),
            Text::ToSignIn,
        )],
        ..Page::new(Text::SignUp)
    };
    visitor.page(state, page).await
}

pub(super) async fn offer(
    state: &Arc<State>,
    visitor: &Visitor,
    provider: &Provider,
    person: Person,
    to: &Destination,
) -> Response {
    let settings = &state.settings.sign_in;
    if !settings.provider_sign_up {
        return closed(state, visitor).await;
    }
    let offer = Offer {
        service: provider.id.clone(),
        issuer: provider.issuer.clone(),
        client: provider.client_id.clone(),
        person,
        next: to.address.clone(),
        expires: seconds() + depaper_core::SECOND_STEP.as_secs(),
    };
    if settings.automatic_sign_up
        && let Ok(answer) = offer
            .create(state, provider, visitor, to, offer.name(), offer.email())
            .await
    {
        return answer;
    }
    let answer = redirect(&format!("{}{ADDRESS}", state.base()));
    offer.wait(state, answer).await
}

pub(super) async fn page(state: &Arc<State>, request: Request) -> Response {
    if let Some(refusal) = sign_in::page_methods(request.method()) {
        return refusal;
    }
    let visitor = match Visitor::read(state, request).await {
        Ok(visitor) => visitor,
        Err(answer) => return answer,
    };
    let headers = visitor.headers();
    match authentication::session(state, headers).await {
        Ok(Some(_)) => return redirect(&sign_in::start(state)),
        Ok(None) => {}
        Err(problem) => return server_problem(state, headers, problem),
    }
    if !state.settings.sign_in.provider_sign_up {
        return closed(state, &visitor).await;
    }
    if visitor.is_sending
        && let Err(mistake) = visitor.check_origin(state)
    {
        let page = Page {
            alarm: Some(mistake.text),
            ..Page::new(Text::SignUp)
        };
        return page.answer(state, headers, StatusCode::FORBIDDEN).await;
    }
    let Some(key) = state.cookies.provider_signup(headers) else {
        return failed(state, "no pending sign-up");
    };
    let Ok(Some(private)) = state.archive.take_provider_step(key, STEP).await else {
        return failed(state, "expired sign-up");
    };
    let Ok(offer) = serde_json::from_str::<Offer>(private.expose()) else {
        return failed(state, "invalid sign-up");
    };
    if offer.expires <= seconds() {
        return failed(state, "expired sign-up");
    }
    let Some(provider) =
        state.settings.sign_in.providers.iter().find(|p| {
            p.id == offer.service && p.issuer == offer.issuer && p.client_id == offer.client
        })
    else {
        return failed(state, "provider changed");
    };
    let to = Destination::read(state, &visitor.visit, Some(&offer.next));
    let (name, email, mistake) = if visitor.is_sending {
        let name = visitor.field("username").trim();
        let email = visitor.field("email").trim();
        match offer
            .create(state, provider, &visitor, &to, name, email)
            .await
        {
            Ok(mut answer) => {
                answer
                    .headers_mut()
                    .append(SET_COOKIE, state.cookies.set_provider_signup(None));
                return answer;
            }
            Err(mistake) => (name, email, Some(mistake)),
        }
    } else {
        (offer.name(), offer.email(), None)
    };
    let name = Field {
        name: "username",
        label: Text::UserName,
        hint: None,
        kind: FieldKind::UserName,
        value: name.into(),
        is_wrong: Mistake::is_in(mistake.as_ref(), "username"),
    };
    let email = Field {
        name: "email",
        label: Text::MailAddress,
        hint: None,
        kind: FieldKind::MailAddress { is_optional: false },
        value: email.into(),
        is_wrong: Mistake::is_in(mistake.as_ref(), "email"),
    };
    let action = format!("{}{ADDRESS}", state.base());
    let answer = visitor
        .form_page(state, StatusCode::OK, |token| Page {
            alarm: mistake.map(|problem| problem.text),
            form: Some(form(action, token, vec![name, email], Text::CreateAccount)),
            links: vec![(
                format!("{}?loggedout=1", sign_in::start(state)),
                Text::ToSignIn,
            )],
            ..Page::new(Text::SignUp)
        })
        .await;
    offer.wait(state, answer).await
}

impl Offer {
    fn name(&self) -> &str {
        self.person.name.as_deref().unwrap_or_default().trim()
    }

    fn email(&self) -> &str {
        self.person.email.as_deref().unwrap_or_default().trim()
    }

    async fn wait(&self, state: &State, mut answer: Response) -> Response {
        let Ok(details) = serde_json::to_string(self) else {
            return failed(state, "cannot prepare sign-up");
        };
        let Ok(key) = state
            .archive
            .start_provider_step(STEP, &Secret::new(details))
            .await
        else {
            return failed(state, "cannot remember sign-up");
        };
        answer
            .headers_mut()
            .append(SET_COOKIE, state.cookies.set_provider_signup(Some(&key)));
        answer
    }

    async fn create(
        &self,
        state: &Arc<State>,
        provider: &Provider,
        visitor: &Visitor,
        to: &Destination,
        name: &str,
        email: &str,
    ) -> Result<Response, Mistake> {
        if name.is_empty() {
            return Err(Mistake {
                text: Text::NameMissing,
                fields: &["username"],
            });
        }
        if !is_mail_address(email) {
            let text = if email.is_empty() {
                Text::MailAddressMissing
            } else {
                Text::NoMailAddress
            };
            return Err(Mistake {
                text,
                fields: &["email"],
            });
        }
        state
            .account_mail
            .count_client(visitor.visit.client)
            .map_err(Mistake::of_no_field)?;
        let settings = &state.settings.sign_in;
        let mut groups = state.settings.accounts.default_groups.clone();
        groups.extend_from_slice(&settings.provider_groups);
        let signup = SignUpRules {
            is_open: settings.provider_sign_up,
            groups: &groups,
        };
        let identity = self.person.identity(provider);
        let result = state
            .archive
            .sign_up_with_provider(name, email, signup, identity, rules(state))
            .await;
        match result {
            Ok(Some(account)) => Ok(sign_up::finish(state, visitor, account, to).await),
            Ok(None) => Ok(failed(state, "identity already in use")),
            Err(Error::Invalid(problems)) => Err(Mistake::of_input(problems)),
            Err(error) => Ok(visitor.failed(state, error)),
        }
    }
}
