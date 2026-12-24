//! A new password for somebody who forgot the old one, with a link in a mail.
//!
//! The link has a secret. The first request moves it into a cookie, so that it
//! does not stay in the address bar and in the history of the browser.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, Request};
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::response::Response;
use axum::routing::any;
use depaper_core::{Error, same_account};

use crate::account_mail::send_new_password;
use crate::api::is_mail_address;
use crate::forms::{Mistake, Visitor, form, password_fields};
use crate::pages::{Field, FieldKind, Page, not_stored};
use crate::sign_in::{self, page_methods};
use crate::texts::Text;
use crate::{State, redirect};

pub(crate) const ASK: &str = "/accounts/password/reset/";
const SENT: &str = "/accounts/password/reset/done/";
/// The start of every link. The cookie with the secret belongs to it.
pub(crate) const LINK: &str = "/accounts/password/reset/key/";
const SAVED: &str = "/accounts/password/reset/key/done/";

/// The end of the address without the secret.
const WITHOUT_SECRET: &str = "-set-password";

#[derive(Clone, Copy)]
enum Step {
    Ask,
    Sent,
    Saved,
    /// Any other address below the first one, for example half of a link.
    Unknown,
}

pub(crate) fn router(state: &Arc<State>) -> Router {
    let steps = [
        (ASK, Step::Ask),
        (SENT, Step::Sent),
        (SAVED, Step::Saved),
        ("/accounts/password/reset/{*rest}", Step::Unknown),
    ];
    let router = steps
        .into_iter()
        .fold(Router::new(), |router, (path, step)| {
            let state = Arc::clone(state);
            let answer =
                move |request| async move { not_stored(answer(&state, step, request).await) };
            router.route(path, any(answer))
        });
    let state = Arc::clone(state);
    let choose = move |Path(link): Path<String>, request| async move {
        not_stored(choose(&state, &link, request).await)
    };
    router.route("/accounts/password/reset/key/{link}/", any(choose))
}

/// The address without the start of the server that a mail has.
pub(crate) fn link_address(key: &str) -> String {
    format!("{LINK}{key}/")
}

/// Whether somebody can get a new password without an administrator.
pub(crate) fn is_offered(state: &State) -> bool {
    state.account_mail.is_configured() && !state.settings.sign_in.disable_passwords
}

/// Reads a request to one of these pages. The error is the complete answer, for
/// example the page that explains why there is no form.
async fn read(state: &State, request: Request) -> Result<Visitor, Response> {
    if let Some(refusal) = page_methods(request.method()) {
        return Err(refusal);
    }
    let visitor = Visitor::read(state, request).await?;
    if is_offered(state) {
        return Ok(visitor);
    }
    let page = Page {
        lead: Some(match state.settings.sign_in.disable_passwords {
            true => Text::PasswordsOff,
            false => Text::NewPasswordClosed,
        }),
        links: vec![(sign_in::start(state), Text::ToSignIn)],
        ..Page::new(Text::NewPassword)
    };
    Err(visitor.page(state, page).await)
}

async fn answer(state: &Arc<State>, step: Step, request: Request) -> Response {
    let visitor = match read(state, request).await {
        Ok(visitor) => visitor,
        Err(answer) => return answer,
    };
    let (heading, lead) = match step {
        Step::Ask => return ask(state, &visitor).await,
        Step::Unknown => return link_over(state, &visitor).await,
        Step::Sent => (Text::LinkSent, Text::LinkSentLead),
        Step::Saved => (Text::PasswordSaved, Text::PasswordSavedLead),
    };
    let page = Page {
        lead: Some(lead),
        links: vec![(sign_in::start(state), Text::ToSignIn)],
        ..Page::new(heading)
    };
    visitor.page(state, page).await
}

async fn ask(state: &Arc<State>, visitor: &Visitor) -> Response {
    let address = visitor.field("email").trim();
    let mistake = match visitor.is_sending {
        true => check_address(state, visitor, address).err(),
        false => None,
    };
    if visitor.is_sending && mistake.is_none() {
        // Nothing before the answer may look for the account.
        let (visit, headers) = (&visitor.visit, visitor.headers());
        send_new_password(state, visit, headers, address.into()).await;
        return redirect(&format!("{}{SENT}", state.base()));
    }
    let (status, mistake) = match mistake {
        Some((status, mistake)) => (status, Some(mistake)),
        None => (StatusCode::OK, None),
    };
    let field = Field {
        name: "email",
        label: Text::MailAddress,
        hint: None,
        kind: FieldKind::MailAddress { is_optional: false },
        value: address.into(),
        is_wrong: Mistake::is_in(mistake.as_ref(), "email"),
    };
    let action = format!("{}{ASK}", state.base());
    let page = |token| Page {
        lead: Some(Text::NewPasswordLead),
        alarm: mistake.map(|mistake| mistake.text),
        form: Some(form(action, token, vec![field], Text::SendLink)),
        links: vec![(sign_in::start(state), Text::ToSignIn)],
        ..Page::new(Text::NewPassword)
    };
    visitor.form_page(state, status, page).await
}

fn check_address(
    state: &State,
    visitor: &Visitor,
    address: &str,
) -> Result<(), (StatusCode, Mistake)> {
    let forbidden = |mistake| (StatusCode::FORBIDDEN, mistake);
    visitor.check_origin(state).map_err(forbidden)?;
    let text = match address {
        "" => Some(Text::MailAddressMissing),
        address if !is_mail_address(address) => Some(Text::NoMailAddress),
        _ => None,
    };
    if let Some(text) = text {
        let fields = &["email"];
        return Err((StatusCode::OK, Mistake { text, fields }));
    }
    let limits = &state.account_mail;
    let result = limits.count_client(visitor.visit.client);
    let result = result.and_then(|()| limits.count_address(address));
    result.map_err(|text| (StatusCode::OK, Mistake::of_no_field(text)))
}

/// The page behind the link. A program that looks at the links in a mail opens
/// it too, so only a new password uses the link up.
async fn choose(state: &State, address: &str, request: Request) -> Response {
    let visitor = match read(state, request).await {
        Ok(visitor) => visitor,
        Err(answer) => return answer,
    };
    let of_cookie = address.strip_suffix(WITHOUT_SECRET);
    let link = match of_cookie {
        Some(user) => {
            let link = state.cookies.new_password(visitor.headers());
            // Another account can have the newer cookie.
            let is_same = |link: &&str| link.split('-').next() == Some(user);
            link.filter(is_same).unwrap_or_default()
        }
        None => address,
    };
    let name = match state.archive.account_of_link(link).await {
        Ok(Some(name)) => name,
        Ok(None) => return link_over(state, &visitor).await,
        Err(error) => return visitor.failed(state, error),
    };
    let user = link.split('-').next().unwrap_or_default();
    let without_secret = format!("{}{LINK}{user}{WITHOUT_SECRET}/", state.base());
    if of_cookie.is_none() && !visitor.is_sending {
        let mut answer = redirect(&without_secret);
        let cookie = state.cookies.keep_new_password(link, state.base());
        answer.headers_mut().append(SET_COOKIE, cookie);
        return answer;
    }
    let (status, mistake) = match visitor.is_sending {
        false => (StatusCode::OK, None),
        true => match save(state, &visitor, link).await {
            Ok(answer) => return answer,
            Err((status, mistake)) => (status, Some(mistake)),
        },
    };
    let page = |token| Page {
        lead: Some(Text::ChoosePasswordLead { name }),
        alarm: mistake.as_ref().map(|mistake| mistake.text.clone()),
        form: Some(form(
            without_secret,
            token,
            password_fields(mistake.as_ref()).into(),
            Text::SavePassword,
        )),
        ..Page::new(Text::ChoosePassword)
    };
    visitor.form_page(state, status, page).await
}

/// The error leads to the form again.
async fn save(
    state: &State,
    visitor: &Visitor,
    link: &str,
) -> Result<Response, (StatusCode, Mistake)> {
    let forbidden = |mistake| (StatusCode::FORBIDDEN, mistake);
    visitor.check_origin(state).map_err(forbidden)?;
    let password = visitor.new_password();
    let password = password.map_err(|mistake| (StatusCode::OK, mistake))?;
    match state.archive.renew_password(link, password.into()).await {
        Ok(Some(renewed)) => {
            // Somebody who has only the mailbox could try codes without an end
            // if each new password started the count again.
            if !renewed.needs_code {
                state.sign_in_limit.forget(&same_account(&renewed.username));
            }
            tracing::info!("a user has set a new password with a link from a mail");
            let mut answer = redirect(&format!("{}{SAVED}", state.base()));
            let cookie = state.cookies.no_new_password(state.base());
            answer.headers_mut().append(SET_COOKIE, cookie);
            Ok(answer)
        }
        Ok(None) => Ok(link_over(state, visitor).await),
        Err(Error::Invalid(problems)) => Err((StatusCode::OK, Mistake::of_input(problems))),
        Err(error) => Ok(visitor.failed(state, error)),
    }
}

async fn link_over(state: &State, visitor: &Visitor) -> Response {
    let page = Page {
        lead: Some(Text::LinkOverLead),
        links: vec![
            (format!("{}{ASK}", state.base()), Text::AskForLink),
            (sign_in::start(state), Text::ToSignIn),
        ],
        ..Page::new(Text::LinkOver)
    };
    let mut answer = visitor.page(state, page).await;
    if state.cookies.new_password(visitor.headers()).is_some() {
        let cookie = state.cookies.no_new_password(state.base());
        answer.headers_mut().append(SET_COOKIE, cookie);
    }
    answer
}
