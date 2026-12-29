use std::path::PathBuf;
use std::time::Duration;

/// Why a mail was not sent. No text has the password.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "PAPERLESS_EMAIL_USE_TLS and PAPERLESS_EMAIL_USE_SSL are both on, so Depaper sends no \
         mail; keep PAPERLESS_EMAIL_USE_TLS for STARTTLS, which is common on port 587, or \
         PAPERLESS_EMAIL_USE_SSL for TLS from the start, which is common on port 465"
    )]
    TwoEncryptions,

    #[error("PAPERLESS_EMAIL_FROM is not a mail address, so Depaper sends no mail: {0:?}")]
    Sender(String),

    #[error("this is not a mail address: {0:?}")]
    Recipient(String),

    #[error("the mail has no recipient")]
    NoRecipient,

    #[error("cannot read the certificates in {file:?}: {reason}")]
    Certificates { file: PathBuf, reason: String },

    #[error("the mail cannot be written: {0}")]
    Format(#[from] lettre::error::Error),

    #[error("the mail server {server} gave no answer to {step} within {patience:?}")]
    Silent {
        server: String,
        step: String,
        patience: Duration,
    },

    #[error("the mail server {server} did not take the mail within {limit:?}")]
    Slow { server: String, limit: Duration },

    /// The reason is often a text of the server.
    #[error("the mail server {server} failed at {step}: {reason}")]
    Failed {
        server: String,
        step: String,
        reason: String,
    },

    #[error("the mail server {server} refused the mail at {step}: {reason}")]
    Refused {
        server: String,
        step: String,
        reason: String,
    },

    #[error("the encryption cannot start: {0}")]
    Encryption(String),

    #[error("the encryption has a defect: {0}")]
    Defect(#[from] tokio::task::JoinError),
}

impl Error {
    /// A permanent refusal of a recipient or message. A configuration problem,
    /// including a refused login, can be fixed while the mail waits.
    #[must_use]
    pub fn refused_delivery(&self) -> bool {
        matches!(self, Self::Refused { .. })
    }
}

/// Why nobody could sign in to a mailbox. No text has the password. The user gets
/// less than the log, because the reasons can tell something about the network of
/// the server.
#[derive(Debug, thiserror::Error)]
pub enum MailboxError {
    #[error("port 993 expects TLS from the start, so STARTTLS cannot work there")]
    StartTlsOnTlsPort,

    #[error(
        "the name of the mail server {server} leads to an address that is not public, and \
         PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS does not allow it"
    )]
    Internal { server: String },

    #[error(
        "the mail server {server} takes no password without encryption; choose TLS or STARTTLS"
    )]
    NeedsEncryption { server: String },

    #[error("Depaper does not trust the certificate of the mail server {server}: {reason}")]
    Certificate { server: String, reason: String },

    /// Not because of the user name or the password.
    #[error("the mail server {server} accepts no login now: {reason}")]
    Unwilling { server: String, reason: String },

    /// The login, or a change of a mail.
    #[error("the mail server {server} refused it: {reason}")]
    Refused { server: String, reason: String },

    #[error("the mail server {server} gave no answer to {step} within {patience:?}")]
    Silent {
        server: String,
        step: String,
        patience: Duration,
    },

    /// The reason is often a text of the server.
    #[error("the mail server {server} failed at {step}: {reason}")]
    Failed {
        server: String,
        step: String,
        reason: String,
    },

    #[error("cannot read the certificates in {file:?}: {reason}")]
    Certificates { file: PathBuf, reason: String },

    #[error("the encryption cannot start: {0}")]
    Encryption(String),

    #[error("the encryption has a defect: {0}")]
    Defect(#[from] tokio::task::JoinError),
}
