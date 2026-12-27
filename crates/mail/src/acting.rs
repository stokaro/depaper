//! Changes a mail after its import: deletes it, moves it, or marks it.
//!
//! Everything here can run twice. A mail that is gone is no error, because somebody
//! can have moved it in the meantime, and so can the first of two runs. Only a server
//! without `MOVE` can have the mail twice in the other folder then.

use crate::folder::is_keyword;
use crate::imap::{Abilities, ImapError, Part, SHORT, quoted};
use crate::names::encoded;
use crate::{Folder, Mailbox, MailboxError};

/// How a deletion has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deleted {
    Gone,
    /// The server can only remove all marked mails of the folder at once, and
    /// somebody else has marked others. So this one is marked too, and nothing more.
    OnlyMarked,
}

impl Mailbox {
    /// Opens a folder for changes. The result is nothing if there is none with this
    /// name.
    pub async fn open_for_change(&mut self, name: &str) -> Result<Option<Folder>, MailboxError> {
        self.select("SELECT", name).await
    }

    pub async fn delete(&mut self, uid: u32) -> Result<Deleted, MailboxError> {
        let abilities = self.abilities().await?;
        self.mark(uid, &["\\Deleted"]).await?;
        if abilities.has("UIDPLUS") {
            self.act(&format!("UID EXPUNGE {uid}")).await?;
            return Ok(Deleted::Gone);
        }
        // Without the number, the command also removes what others have marked.
        let marked = self.found_by(&[Part::Text("UID SEARCH DELETED")]).await?;
        if marked.iter().any(|other| *other != uid) {
            return Ok(Deleted::OnlyMarked);
        }
        self.act("EXPUNGE").await?;
        Ok(Deleted::Gone)
    }

    /// The server refuses it if there is no such folder.
    pub async fn move_to(&mut self, uid: u32, folder: &str) -> Result<Deleted, MailboxError> {
        let abilities = self.abilities().await?;
        let folder = quoted(&encoded(folder));
        if abilities.has("MOVE") {
            self.act(&format!("UID MOVE {uid} {folder}")).await?;
            return Ok(Deleted::Gone);
        }
        self.act(&format!("UID COPY {uid} {folder}")).await?;
        self.delete(uid).await
    }

    /// Adds flags such as `\Seen`, and keywords.
    pub async fn mark(&mut self, uid: u32, flags: &[&str]) -> Result<(), MailboxError> {
        for flag in flags {
            if !is_keyword(flag.trim_start_matches('\\')) {
                return Err(self.other("a mark", &format!("{flag:?} cannot be a keyword")));
            }
        }
        let flags = flags.join(" ");
        self.act(&format!("UID STORE {uid} +FLAGS.SILENT ({flags})"))
            .await
    }

    /// Adds a label of Gmail. The server makes one that does not exist.
    pub async fn add_label(&mut self, uid: u32, label: &str) -> Result<(), MailboxError> {
        let label = quoted(&encoded(label));
        self.act(&format!("UID STORE {uid} +X-GM-LABELS.SILENT ({label})"))
            .await
    }

    /// Whether the server is one of Gmail.
    pub async fn has_labels(&mut self) -> Result<bool, MailboxError> {
        Ok(self.abilities().await?.has("X-GM-EXT-1"))
    }

    async fn act(&mut self, command: &str) -> Result<(), MailboxError> {
        match self.ask(&[Part::Text(command)], SHORT, 2).await {
            Ok(_) => Ok(()),
            // The words are the reason that a person has to know.
            Err(ImapError::Refused(words) | ImapError::Bad(words)) => Err(MailboxError::Refused {
                server: self.server.clone(),
                reason: self.password.hidden_in(&words, &self.user),
            }),
            Err(error) => Err(self.failed("a change of a mail", &error)),
        }
    }

    /// After the login, a server can offer more than before.
    async fn abilities(&mut self) -> Result<Abilities, MailboxError> {
        let abilities = self.connection.abilities();
        let answer = tokio::time::timeout(self.patience, abilities).await;
        let answer = answer.unwrap_or(Err(ImapError::Silent(self.patience)));
        self.is_open &= answer.is_ok();
        answer.map_err(|error| self.failed("the question for its abilities", &error))
    }
}
