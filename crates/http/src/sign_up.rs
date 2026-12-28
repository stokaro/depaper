//! Signing up with a browser, and the link that confirms a mail address.

use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, Request};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::any;
use depaper_core::{Confirmation, Error, NewAccount, SignUp, SignUpRules, escaped};

use crate::account_mail::send_confirmation;
use crate::address::Visit;
use crate::api::is_mail_address;
use crate::forms::{Mistake, Visitor, form, password_fields};
use crate::pages::{Field, FieldKind, Form, Page, not_stored};
use crate::sign_in::{self, CONFIRMED, Destination, Session, page_methods};
use crate::texts::Text;
use crate::{State, authentication, redirect};

pub(crate) const SIGN_UP: &str = "/accounts/signup/";
const CONFIRM: &str = "/accounts/confirm-email/";

pub(crate) fn router(state: &Arc<State>) -> Router {
    let (for_form, for_start, for_link) = (Arc::clone(state), Arc::clone(state), Arc::clone(state));
    let sign_up = move |request| async move { not_stored(sign_up(&for_form, request).await) };
    let start = move || async move { redirect(&sign_in::start(&for_start)) };
    let confirm = move |Path(key): Path<String>, request| async move {
        not_stored(confirm(&for_link, &key, request).await)
    };
    Router::new()
        .route(SIGN_UP, any(sign_up))
        .route(CONFIRM, any(start))
        .route("/accounts/confirm-email/{key}/", any(confirm))
}

/// The address without the start of the server that a mail has.
pub(crate) fn confirmation_address(key: &str) -> String {
    format!("{CONFIRM}{key}/")
}

/// Who can make an account at this moment.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Offer {
    /// The archive is empty, and its first account can do everything.
    First,
    Open,
    Closed,
}

impl Offer {
    pub async fn now(state: &State) -> Result<Self, Error> {
        let sign_in = &state.settings.sign_in;
        if sign_in.disable_passwords && !sign_in.providers.is_empty() {
            // Even the first local registration would open a session and
            // skip the only sign-in method the operator has enabled.
            return Ok(Self::Closed);
        }
        Ok(match state.archive.is_new().await? {
            true => Self::First,
            false if rules(state).is_open => Self::Open,
            false => Self::Closed,
        })
    }

    /// The title of the page, and the text of a link to it.
    pub fn title(self) -> Text {
        match self {
            Self::First => Text::FirstAccount,
            Self::Open | Self::Closed => Text::SignUp,
        }
    }
}

pub(crate) fn rules(state: &State) -> SignUpRules<'_> {
    let (accounts, sign_in) = (&state.settings.accounts, &state.settings.sign_in);
    SignUpRules {
        // A session after the form would go around the setting.
        is_open: accounts.allow_sign_up && !sign_in.disable_passwords,
        groups: &accounts.default_groups,
    }
}

/// The page for signing up, with what the user has typed before.
struct SignUpPage<'a> {
    state: &'a State,
    visitor: &'a Visitor,
    offer: Offer,
    to: Destination,
}

async fn sign_up(state: &Arc<State>, request: Request) -> Response {
    if let Some(refusal) = page_methods(request.method()) {
        return refusal;
    }
    let visitor = match Visitor::read(state, request).await {
        Ok(visitor) => visitor,
        Err(answer) => return answer,
    };
    let next = match visitor.field("next") {
        "" => visitor.query.get("next"),
        next => Some(next),
    };
    let to = Destination::read(state, &visitor.visit, next);
    match authentication::session(state, visitor.headers()).await {
        Ok(Some(_)) => return sign_in::go_to(&to),
        Ok(None) => {}
        Err(failure) => {
            return crate::pages::server_problem(state, visitor.headers(), failure);
        }
    }
    let offer = match Offer::now(state).await {
        Ok(offer) => offer,
        Err(error) => return visitor.failed(state, error),
    };
    let page = SignUpPage {
        state,
        visitor: &visitor,
        offer,
        to,
    };
    if offer == Offer::Closed {
        return page.closed().await;
    }
    if !visitor.is_sending {
        return page.answer(StatusCode::OK, None).await;
    }
    if let Err(mistake) = visitor.check_origin(state) {
        return page.answer(StatusCode::FORBIDDEN, Some(mistake)).await;
    }
    let new = match page.read() {
        Ok(new) => new,
        Err(mistake) => return page.answer(StatusCode::OK, Some(mistake)).await,
    };
    // The answer says whether a name or an address is in use, and the hash of a
    // password is slow.
    if let Err(text) = state.account_mail.count_client(visitor.visit.client) {
        let mistake = Mistake::of_no_field(text);
        return page.answer(StatusCode::OK, Some(mistake)).await;
    }
    match state.archive.sign_up(new, rules(state)).await {
        Ok(Some(account)) => finish(state, &visitor, account, &page.to, None).await,
        // Somebody else was faster.
        Ok(None) => page.closed().await,
        Err(Error::Invalid(problems)) => {
            let mistake = Mistake::of_input(problems);
            page.answer(StatusCode::OK, Some(mistake)).await
        }
        Err(error) => visitor.failed(state, error),
    }
}

/// Signs the new user in, or asks for the confirmation of the address first.
pub(crate) async fn finish(
    state: &Arc<State>,
    visitor: &Visitor,
    account: NewAccount,
    to: &Destination,
    method: Option<(&str, &str)>,
) -> Response {
    if notify(state, &visitor.visit, visitor.headers(), &account).await {
        return confirm_first(state, visitor.headers()).await;
    }
    let age = state.settings.sign_in.session_age;
    match state
        .archive
        .start_client_session(
            depaper_core::LoginClient::Browser,
            &account.actor,
            age,
            method,
        )
        .await
    {
        Ok(Some(key)) => Session { key }.answer(state, visitor.headers(), to),
        // Somebody has changed the account already.
        Ok(None) => redirect(&sign_in::start(state)),
        Err(error) => visitor.failed(state, error),
    }
}

impl SignUpPage<'_> {
    /// What the user has typed, if everything is there.
    fn read(&self) -> Result<SignUp, Mistake> {
        let visitor = self.visitor;
        let (username, email) = (visitor.field("username"), visitor.field("email").trim());
        // The sign-in ignores spaces around a name too.
        let username = username.trim();
        if username.is_empty() {
            return Err(Mistake {
                text: Text::NameMissing,
                fields: &["username"],
            });
        }
        let wrong_address = |text| Mistake {
            text,
            fields: &["email"],
        };
        if email.is_empty() && self.state.account_mail.needs_confirmation() {
            return Err(wrong_address(Text::MailAddressMissing));
        }
        if !email.is_empty() && !is_mail_address(email) {
            return Err(wrong_address(Text::NoMailAddress));
        }
        Ok(SignUp {
            username: username.into(),
            email: email.into(),
            password: visitor.new_password()?.into(),
        })
    }

    async fn answer(&self, status: StatusCode, mistake: Option<Mistake>) -> Response {
        let page = |token| Page {
            lead: Some(match self.offer {
                Offer::First => Text::FirstAccountLead,
                Offer::Open | Offer::Closed => Text::SignUpLead,
            }),
            alarm: mistake.as_ref().map(|mistake| mistake.text.clone()),
            form: Some(self.form(token, mistake.as_ref())),
            links: vec![(self.to.after(self.state, sign_in::LOGIN[0]), Text::ToSignIn)],
            ..Page::new(self.offer.title())
        };
        self.visitor.form_page(self.state, status, page).await
    }

    fn form(&self, token: String, mistake: Option<&Mistake>) -> Form {
        let needs_address = self.state.account_mail.needs_confirmation();
        let username = Field {
            name: "username",
            label: Text::UserName,
            hint: None,
            kind: FieldKind::UserName,
            value: self.visitor.field("username").trim().into(),
            is_wrong: Mistake::is_in(mistake, "username"),
        };
        let email = Field {
            name: "email",
            label: Text::MailAddress,
            hint: (!needs_address).then_some(Text::MailAddressHint),
            kind: FieldKind::MailAddress {
                is_optional: !needs_address,
            },
            value: self.visitor.field("email").trim().into(),
            is_wrong: Mistake::is_in(mistake, "email"),
        };
        let [password, repeated] = password_fields(mistake);
        let fields = vec![username, email, password, repeated];
        let action = format!("{}{SIGN_UP}", self.state.base());
        Form {
            next: self.to.address.clone(),
            leads_to: self.to.other_server.clone(),
            ..form(action, token, fields, Text::CreateAccount)
        }
    }

    async fn closed(&self) -> Response {
        let page = Page {
            lead: Some(Text::SignUpClosed),
            links: vec![(sign_in::start(self.state), Text::ToSignIn)],
            ..Page::new(Text::SignUp)
        };
        self.visitor.page(self.state, page).await
    }
}

/// The page for a user who has given the right password, but has not confirmed
/// the mail address. The link goes to this address again.
pub(crate) async fn ask_again(
    state: &Arc<State>,
    visit: &Visit,
    headers: &HeaderMap,
    waiting: Confirmation,
) -> Response {
    confirm_later(state, visit, headers, waiting).await;
    confirm_first(state, headers).await
}

/// Sends the link after a request that has not counted for its client yet. The form for a new
/// account has, but a sign-in and a change of the own profile have not.
pub(crate) async fn confirm_later(
    state: &Arc<State>,
    visit: &Visit,
    headers: &HeaderMap,
    waiting: Confirmation,
) {
    match state.account_mail.count_client(visit.client) {
        Ok(()) => send_confirmation(state, visit, headers, waiting).await,
        Err(_) => tracing::warn!(
            "a mail to confirm an address was not sent, because there were too many requests from \
             the same client"
        ),
    }
}

async fn confirm_first(state: &State, headers: &HeaderMap) -> Response {
    let page = Page {
        lead: Some(Text::ConfirmAddressFirst),
        links: vec![(sign_in::start(state), Text::ToSignIn)],
        ..Page::new(Text::ConfirmAddress)
    };
    page.answer(state, headers, StatusCode::OK).await
}

/// A program that looks at the links in a mail opens this page too. So only the
/// button confirms the address.
async fn confirm(state: &State, key: &str, request: Request) -> Response {
    if let Some(refusal) = page_methods(request.method()) {
        return refusal;
    }
    let visitor = match Visitor::read(state, request).await {
        Ok(visitor) => visitor,
        Err(answer) => return answer,
    };
    let waiting = match state.archive.confirmation(key).await {
        Ok(Some(waiting)) => waiting,
        Ok(None) => return link_over(state, &visitor).await,
        Err(error) => return visitor.failed(state, error),
    };
    let mistake = match visitor.is_sending {
        true => visitor.check_origin(state).err(),
        false => None,
    };
    if visitor.is_sending && mistake.is_none() {
        return match state.archive.confirm_address(key).await {
            Ok(true) => redirect(&format!("{}?{CONFIRMED}=1", sign_in::start(state))),
            Ok(false) => link_over(state, &visitor).await,
            Err(error) => visitor.failed(state, error),
        };
    }
    let status = match mistake {
        Some(_) => StatusCode::FORBIDDEN,
        None => StatusCode::OK,
    };
    let action = format!("{}{}", state.base(), confirmation_address(key));
    let page = |token| Page {
        lead: Some(Text::ConfirmAddressLead {
            email: waiting.email,
            name: waiting.username,
        }),
        alarm: mistake.map(|mistake| mistake.text),
        form: Some(form(action, token, Vec::new(), Text::Confirm)),
        ..Page::new(Text::ConfirmAddress)
    };
    visitor.form_page(state, status, page).await
}

/// The statuses are the ones of the reference.
async fn link_over(state: &State, visitor: &Visitor) -> Response {
    let page = Page {
        lead: Some(Text::ConfirmAddressOver),
        links: vec![(sign_in::start(state), Text::ToSignIn)],
        ..Page::new(Text::ConfirmAddress)
    };
    let status = match visitor.is_sending {
        true => StatusCode::NOT_FOUND,
        false => StatusCode::OK,
    };
    page.answer(state, visitor.headers(), status).await
}

/// Apply the same mail and confirmation policy to HTML and JSON registrations.
pub(crate) async fn notify(
    state: &Arc<State>,
    visit: &Visit,
    headers: &HeaderMap,
    account: &NewAccount,
) -> bool {
    let id = account.actor.user_id().unwrap_or_default();
    match account.is_first {
        true => tracing::info!("a visitor has created the first account, user {id}"),
        false => tracing::info!("a visitor has signed up, user {id}"),
    }
    for group in &account.missing_groups {
        tracing::warn!(
            "user {id} did not join the group `{}` of PAPERLESS_ACCOUNT_DEFAULT_GROUPS, because \
             there is no such group",
            escaped(group)
        );
    }
    let must_confirm = state.account_mail.needs_confirmation() && account.confirmation.is_some();
    if let Some(waiting) = &account.confirmation {
        send_confirmation(state, visit, headers, waiting.clone()).await;
    }
    must_confirm
}
