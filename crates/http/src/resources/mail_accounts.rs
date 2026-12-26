//! Mail accounts. No answer has a password.

use depaper_core::{MailAccount, MailAccountInput, Order, Secret};
use schemars::JsonSchema;
use serde::Serialize;

use crate::api::{Call, EditableResource, Failure, Fields, Filters, Resource};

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
        let mut text = |name| fields.field(name).required().text(Self::LONGEST);
        let (name, imap_server) = (text("name"), text("imap_server"));
        let username = text("username");
        MailAccountInput {
            name,
            imap_server,
            username,
            imap_port: fields.field("imap_port").required().number_in(PORTS),
            imap_security: fields.field("imap_security").one_of(&Self::SECURITY),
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
            character_set: fields.field("character_set").text(Self::LONGEST),
            account_type: fields.field("account_type").one_of(&Self::TYPES),
            token_expires_at: fields.field("expiration").time_or_null(),
        }
    }
}

/// An access token can be long. Its encrypted form must fit into a column of
/// MariaDB with 65,535 bytes.
const LONGEST_PASSWORD: usize = 8192;

const PORTS: std::ops::RangeInclusive<i32> = 1..=65_535;
