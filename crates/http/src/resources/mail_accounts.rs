//! Mail accounts. No answer has a password.

use std::time::Duration;

use axum::Json;
use axum::http::StatusCode;
use depaper_core::{
    Action, Error, Kind, MailAccount, MailAccountInput, Order, PlacesById, Right, Secret,
};
use depaper_mail::MailboxError;
use schemars::JsonSchema;
use serde::Serialize;
use tokio::sync::Semaphore;

use super::second_factor::Nothing;
use crate::api::{
    Body, Call, EditableResource, Endpoint, Failure, Fields, Filters, Input, Permission, Resource,
};
use crate::texts::Text;

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "MailAccount")]
pub(crate) struct MailAccountJson {
    id: i64,
    name: String,
    imap_server: String,
    /// Only an account of an old installation can lack it.
    imap_port: Option<i32>,
    /// 1 no encryption, 2 TLS from the start, 3 STARTTLS
    imap_security: i32,
    username: String,
    /// Always the same ten asterisks. A client can send them back, and the stored
    /// password stays.
    password: &'static str,
    character_set: String,
    /// Whether the password is an access token
    is_token: bool,
    /// 1 IMAP, 2 Gmail, 3 Outlook
    account_type: i32,
    /// When the access token ends
    expiration: Option<String>,
}

impl Resource for MailAccount {
    const PATHS: [&'static str; 2] = ["mail_accounts/", "mail_accounts/{id}/"];
    type Json = MailAccountJson;
    const ORDERS: &'static [(&'static str, Order<Self>)] = &[];
    const DEFAULT_ORDER: &'static [Order<Self>] = &[Self::BY_ID];

    fn json(self, call: &Call) -> Result<MailAccountJson, Failure> {
        Ok(MailAccountJson {
            id: self.id,
            name: self.name,
            imap_server: self.imap_server,
            imap_port: self.imap_port,
            imap_security: self.imap_security,
            username: self.username,
            password: Secret::MASK,
            character_set: self.character_set,
            is_token: self.is_token,
            account_type: self.account_type,
            expiration: self.token_expires_at.map(|time| call.local_time(time)),
        })
    }

    fn filters(_: &mut Filters<'_, Self>) {}
}

impl EditableResource for MailAccount {
    /// v3.6.3 keeps the owner of an account, unlike that of a rule.
    const PUT_REMOVES_OWNER: bool = false;

    fn input(fields: &mut Fields<'_>) -> MailAccountInput {
        let name = fields.field("name").required().text(Self::LONGEST);
        MailAccountInput {
            name,
            ..login_input(fields)
        }
    }
}

/// Everything about an account except for its name.
fn login_input(fields: &mut Fields<'_>) -> MailAccountInput {
    let mut text = |name| {
        let field = fields.field(name).required();
        field.text(MailAccount::LONGEST)
    };
    let (imap_server, username) = (text("imap_server"), text("username"));
    MailAccountInput {
        name: None,
        refresh_token: None,
        imap_server,
        username,
        imap_port: fields.field("imap_port").required().number_in(PORTS),
        imap_security: fields.field("imap_security").one_of(&MailAccount::SECURITY),
        password: fields
            .field("password")
            .about(
                "The password or the access token. With nothing but asterisks, the stored one \
                 stays. It is needed again after a change of `imap_server`, `imap_port` or \
                 `imap_security`.",
            )
            .required()
            .text(LONGEST_PASSWORD)
            .map(Secret::new),
        is_token: fields.field("is_token").boolean(),
        character_set: fields.field("character_set").text(MailAccount::LONGEST),
        account_type: fields.field("account_type").one_of(&MailAccount::TYPES),
        token_expires_at: fields.field("expiration").time_or_null(),
    }
}

/// An access token can be long. Its encrypted form must fit into a column of
/// MariaDB with 65,535 bytes.
const LONGEST_PASSWORD: usize = 8192;

pub(super) fn endpoints() -> [Endpoint<Call>; 2] {
    // The test of the login data, before or after somebody saves them. Which right
    // somebody needs depends on the content.
    let test = Endpoint::new("mail_accounts/test/", Permission::SignedIn)
        .plain_failures()
        .post("create", test);
    let right = Permission::Always(Right::To(Action::Add, Kind::MailAccount));
    let fetch = Endpoint::new("mail_accounts/{id}/process/", right).post("process", fetch);
    [test, fetch]
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "StartedMailFetch")]
struct StartedJson {
    /// Always `OK`. The list of tasks has the result later
    result: &'static str,
}

/// Fetches the mails of one account soon.
async fn fetch(call: Call, _: Body<Nothing>) -> Result<Json<StartedJson>, Failure> {
    let id = call.request.id()?;
    let archive = &call.request.state.archive;
    archive.request_mail_fetch(&call.actor, id).await?;
    Ok(Json(StartedJson { result: "OK" }))
}

/// How many tests run at the same moment, for one user and for all. A mail server
/// can make each of them take two minutes.
const TESTS_OF_USER: usize = 2;
const TESTS: usize = 20;

/// When somebody without a place should try again.
const WAIT: Duration = Duration::from_secs(30);

/// The places for these tests.
pub(crate) struct MailTests {
    of_user: PlacesById,
    all: Semaphore,
}

impl MailTests {
    pub fn new() -> Self {
        Self {
            of_user: PlacesById::new(TESTS_OF_USER),
            all: Semaphore::new(TESTS),
        }
    }
}

struct LoginTest {
    id: Option<i64>,
    account: MailAccountInput,
}

impl Input for LoginTest {
    fn name() -> String {
        "MailAccountTest".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        let id = fields
            .field("id")
            .about("The ID of an existing account. Its password counts if this one has nothing but asterisks.");
        let id = id.or_null(|field| field.id()).flatten();
        // Clients send the name too, and a test does not need it.
        fields.field("name").text_or_null(MailAccount::LONGEST);
        let account = login_input(fields);
        Self { id, account }
    }
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "MailAccountTestResult")]
struct TestResult {
    success: bool,
}

async fn test(call: Call, body: Body<LoginTest>) -> Result<Json<TestResult>, Failure> {
    let LoginTest { id, account } = body.read(&call.request).await?;
    let state = &call.request.state;
    // The test can also wait for a provider to renew a token.
    let places = &state.mail_tests;
    let _own = match call.actor.user_id() {
        Some(user) => Some(places.of_user.try_enter(user).ok_or(Failure::TooMany {
            wait: WAIT.as_secs(),
        })?),
        None => None,
    };
    let _place = places
        .all
        .try_acquire()
        .map_err(|_| Failure::Refused(StatusCode::SERVICE_UNAVAILABLE, Text::ServerOverloaded))?;
    let login = state.archive.mail_login(&call.actor, id, account).await;
    let login = login.map_err(|error| match error {
        // An account that does not exist gets the same answer as a hidden one.
        Error::NotFound | Error::Forbidden(_) => {
            Failure::Plain(StatusCode::FORBIDDEN, Text::ObjectNotAllowed)
        }
        error => error.into(),
    })?;
    let login = login.for_server()?;
    let opened = state.mailboxes.open(&login).await;
    match opened {
        Ok(mailbox) => {
            mailbox.close().await;
            Ok(Json(TestResult { success: true }))
        }
        Err(error) => {
            tracing::warn!(
                user = call.actor.user_id(),
                "a test of a mail account failed: {error}"
            );
            let detail = match error {
                MailboxError::Refused { .. } => Text::MailLoginRefused,
                MailboxError::Unwilling { .. } => Text::MailServerUnwilling,
                MailboxError::NeedsEncryption { .. } => Text::MailServerNeedsEncryption,
                MailboxError::Certificate { .. } => Text::MailServerNotTrusted,
                _ => Text::MailServerFailed,
            };
            Err(Failure::Plain(StatusCode::BAD_REQUEST, detail))
        }
    }
}

const PORTS: std::ops::RangeInclusive<i32> = 1..=65_535;
