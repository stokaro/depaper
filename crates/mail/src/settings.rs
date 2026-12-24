use std::fmt;
use std::net::IpAddr;
use std::path::PathBuf;

use lettre::Address;
use lettre::message::Mailbox;

use crate::Error;

/// How to reach the server for outgoing mail. The defaults are the ones of an
/// installation without mail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailSettings {
    pub host: String,
    pub port: u16,
    /// Empty without a login.
    pub user: String,
    pub password: Password,
    /// An address, or a name with an address in angle brackets.
    pub sender: Option<String>,
    pub encryption: Encryption,
    /// Certificates of authorities that count in addition to those of the
    /// system.
    pub certificates: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encryption {
    #[default]
    Off,
    /// The connection starts without encryption, and the login waits for it.
    StartTls,
    /// From the first byte.
    Tls,
    /// The settings ask for both kinds, which no server can have on one port.
    Both,
}

/// A password that does not appear in debug output, so that a log of the
/// settings is safe.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    pub fn new(password: impl Into<String>) -> Self {
        Self(password.into())
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[hidden]")
    }
}

const THIS_COMPUTER: &str = "localhost";

impl Default for MailSettings {
    fn default() -> Self {
        Self {
            host: THIS_COMPUTER.into(),
            port: 25,
            user: String::new(),
            password: Password::default(),
            sender: None,
            encryption: Encryption::Off,
            certificates: None,
        }
    }
}

impl MailSettings {
    /// Whether an administrator has set mail up. Without it, no function
    /// should offer to send something.
    pub fn is_configured(&self) -> bool {
        self.host != THIS_COMPUTER || !self.user.is_empty()
    }

    /// What an administrator should know before the first mail fails.
    pub fn warnings(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        if !self.is_configured() {
            return warnings;
        }
        if self.encryption == Encryption::Both {
            warnings.push(Error::TwoEncryptions.to_string());
        }
        match self.sender() {
            Err(error) => warnings.push(error.to_string()),
            Ok(sender) if self.sender.is_none() && self.user_address().is_none() => {
                warnings.push(format!(
                    "PAPERLESS_EMAIL_FROM is not set, so mails come from {}; many mail servers \
                     refuse an address that they do not know",
                    sender.email
                ));
            }
            Ok(_) => {}
        }
        if self.encryption == Encryption::Off && self.has_login() && !self.is_on_this_computer() {
            warnings.push(
                "the password in PAPERLESS_EMAIL_HOST_PASSWORD goes over the network without \
                 encryption; set PAPERLESS_EMAIL_USE_TLS or PAPERLESS_EMAIL_USE_SSL if the mail \
                 server supports it"
                    .into(),
            );
        }
        warnings
    }

    pub(crate) fn has_login(&self) -> bool {
        !self.user.is_empty() && !self.password.expose().is_empty()
    }

    fn is_on_this_computer(&self) -> bool {
        let address: Result<IpAddr, _> = self.host.parse();
        self.host == THIS_COMPUTER || address.is_ok_and(|address| address.is_loopback())
    }

    pub(crate) fn sender(&self) -> Result<Mailbox, Error> {
        if let Some(sender) = &self.sender {
            return sender.parse().map_err(|_| Error::Sender(sender.clone()));
        }
        if let Some(address) = self.user_address() {
            return Ok(address.into());
        }
        // Every mail needs a sender. Among the names that Depaper knows, the
        // mail server accepts its own most likely.
        let domain = match self.host.parse() {
            Ok(IpAddr::V4(address)) => format!("[{address}]"),
            Ok(IpAddr::V6(address)) => format!("[IPv6:{address}]"),
            Err(_) => self.host.clone(),
        };
        let address = Address::new("depaper", &domain);
        Ok(address.map_err(|_| Error::Sender(String::new()))?.into())
    }

    /// Many servers take the mail address as the name of the user.
    fn user_address(&self) -> Option<Address> {
        self.user.parse().ok()
    }
}
