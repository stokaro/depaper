//! Sends mail through the SMTP server of the settings.
//!
//! [`Mailer::send`] waits until the server has the mail. A server can be slow
//! or away, so a request must not wait for it when somebody else depends on
//! the answer. Nothing here sends a mail again after a failure.

mod error;
mod mail;
mod mailer;
mod settings;

pub use error::Error;
pub use mail::{Attachment, Mail};
pub use mailer::Mailer;
pub use settings::{Encryption, MailSettings, Password};
