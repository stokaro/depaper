//! Sends mail through the SMTP server of the settings, and signs in to the IMAP
//! servers of the mail accounts.
//!
//! [`Mailer::send`] waits until the server has the mail. A server can be slow
//! or away, so a request must not wait for it when somebody else depends on
//! the answer. Nothing here sends a mail again after a failure.

mod acting;
mod address;
mod error;
mod fetched;
mod folder;
mod imap;
mod mail;
mod mailbox;
mod mailer;
mod names;
mod settings;

pub use acting::Deleted;
pub use address::is_public;
pub use error::{Error, MailboxError};
pub use folder::{Folder, HeaderLines, PIECE, Search, is_keyword};
pub use mail::{Attachment, Mail};
pub use mailbox::{MailLogin, Mailbox, Mailboxes, Security};
pub use mailer::Mailer;
pub use settings::{Encryption, MailSettings, Password};
