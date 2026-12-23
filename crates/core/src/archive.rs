use depaper_database::{Connection, Database};
use ring::hmac;

use crate::object::Change;
use crate::password::Passwords;
use crate::{Actor, Error};

/// The archive: everything that a user or the server itself can do with it.
/// Clones share one state.
#[derive(Clone, Debug)]
pub struct Archive {
    database: Database,
    passwords: Passwords,
    secret_key: hmac::Key,
    keeps_history: bool,
}

impl Archive {
    pub fn new(database: Database) -> Self {
        Self {
            database,
            passwords: Passwords::new(),
            secret_key: hmac::Key::new(hmac::HMAC_SHA256, &[]),
            keeps_history: true,
        }
    }

    /// Decides whether changes of documents get into the history. Entries that
    /// exist stay.
    #[must_use]
    pub fn with_history(self, keeps_history: bool) -> Self {
        Self {
            keeps_history,
            ..self
        }
    }

    /// Ties the sessions to the key of the installation, so that another key
    /// ends them. The server needs it. A command that starts no session does
    /// not.
    pub fn with_secret_key(mut self, key: &str) -> Self {
        self.secret_key = hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes());
        self
    }

    /// Asks the database whether it answers.
    pub async fn ping(&self) -> Result<(), Error> {
        Ok(self.database.ping().await?)
    }

    /// Ends all connections. Every later request fails.
    pub async fn close(&self) {
        self.database.close().await;
    }

    pub(crate) fn database(&self) -> &Database {
        &self.database
    }

    pub(crate) fn change<'a>(
        &self,
        connection: &'a mut Connection,
        actor: &'a Actor,
    ) -> Change<'a> {
        Change {
            connection,
            actor,
            keeps_history: self.keeps_history,
        }
    }

    pub(crate) fn passwords(&self) -> &Passwords {
        &self.passwords
    }

    pub(crate) fn secret_key(&self) -> &hmac::Key {
        &self.secret_key
    }
}
