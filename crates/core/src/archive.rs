use depaper_database::Database;

use crate::Error;
use crate::password::Passwords;

/// The archive: everything that a user or the server itself can do with it.
/// Clones share one state.
#[derive(Clone, Debug)]
pub struct Archive {
    database: Database,
    passwords: Passwords,
}

impl Archive {
    pub fn new(database: Database) -> Self {
        Self {
            database,
            passwords: Passwords::new(),
        }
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
}
