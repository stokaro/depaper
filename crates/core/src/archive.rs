use depaper_database::Database;
use ring::hmac;

use crate::Error;
use crate::password::Passwords;

/// The archive: everything that a user or the server itself can do with it.
/// Clones share one state.
#[derive(Clone, Debug)]
pub struct Archive {
    database: Database,
    passwords: Passwords,
    secret_key: hmac::Key,
}

impl Archive {
    pub fn new(database: Database) -> Self {
        Self {
            database,
            passwords: Passwords::new(),
            secret_key: hmac::Key::new(hmac::HMAC_SHA256, &[]),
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

    pub(crate) fn passwords(&self) -> &Passwords {
        &self.passwords
    }

    pub(crate) fn secret_key(&self) -> &hmac::Key {
        &self.secret_key
    }
}
