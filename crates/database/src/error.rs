use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sqlx::error::DatabaseError;
use sqlx::mysql::MySqlDatabaseError;
use sqlx::sqlite::SqliteError;

use crate::{Reason, System};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot connect to {target}")]
    Connect {
        target: String,
        #[source]
        source: Reason,
    },

    #[error("the database server refused the sign-in to {target}")]
    SignIn {
        target: String,
        #[source]
        source: Reason,
    },

    #[error(
        "the database server reports version \"{found}\", but Depaper needs PostgreSQL 14 or later, \
         or MariaDB 10.11 or later"
    )]
    UnsupportedServer { found: String },

    #[error("a database query failed")]
    Query(#[source] Reason),

    /// The program may open one more connection, and the server gives none.
    #[error("there is no connection to {target}: {reason}")]
    NoConnection { target: Arc<str>, reason: String },

    #[error("nobody gave {needed} back within {waited:.0?}, and {others} others wait for it too")]
    NoTurn {
        needed: &'static str,
        waited: Duration,
        others: usize,
    },

    #[error(
        "cannot read the SQLite file {}; if it is damaged, restore it from a backup",
        path.display()
    )]
    Damaged {
        path: PathBuf,
        #[source]
        source: Reason,
    },

    #[error(
        "the SQLite file {} is not there or is not the one that Depaper opened; \
         start Depaper again when the right file is there",
        path.display()
    )]
    SqliteFileGone {
        path: PathBuf,
        #[source]
        source: Option<std::io::Error>,
    },

    #[error(
        "cannot lock {}; SQLite needs a file system that supports locks, such as a local disk",
        path.display()
    )]
    LockFile {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// Nothing was sent, so nothing has changed.
    #[error(
        "this change has about {bytes} bytes, and MariaDB takes less than {limit}, which is its \
         max_allowed_packet"
    )]
    StatementTooLarge { bytes: u64, limit: u64 },

    #[error(
        "the lock for the preparation of the database is lost, so another Depaper process may \
         prepare it now; start Depaper again"
    )]
    SetupLockLost {
        #[source]
        source: Option<Reason>,
    },

    #[error(
        "another Depaper process has begun to take the old database over, so this one stops; \
         run only one"
    )]
    AttemptLost,

    #[error("cannot unpack the migrations of the database schema")]
    UnpackMigrations(#[source] std::io::Error),

    #[error(
        "the program {} does not start; install Ptah {version}, or set DEPAPER_PTAH to its path",
        program.display()
    )]
    PtahMissing {
        program: PathBuf,
        version: &'static str,
        #[source]
        source: std::io::Error,
    },

    #[error("{} is Ptah {found}, but this version of Depaper needs Ptah {expected}", program.display())]
    PtahVersion {
        program: PathBuf,
        found: String,
        expected: &'static str,
    },

    #[error("Ptah gave an answer that Depaper cannot read: {answer}")]
    PtahAnswer {
        answer: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("the migration of the {system} schema failed: {reason}")]
    Migration { system: System, reason: String },
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self::Query(error.into())
    }
}

impl Error {
    /// What the database has answered to a statement.
    fn answer(&self) -> Option<&(dyn DatabaseError + 'static)> {
        match self {
            Self::Query(reason) => reason.answer(),
            _ => None,
        }
    }

    /// Whether SQLite could not open or create one of its files. It does not
    /// say why, but it is nearly always about the rights.
    pub fn is_closed_file(&self) -> bool {
        let (Self::Connect { source, .. } | Self::Query(source)) = self else {
            return false;
        };
        let error = source.answer();
        let error = error.filter(|error| error.try_downcast_ref::<SqliteError>().is_some());
        let code = error.and_then(|error| error.code()?.parse::<u32>().ok());
        // The lowest byte is SQLITE_READONLY or SQLITE_CANTOPEN.
        code.is_some_and(|code| [8, 14].contains(&(code & 0xff)))
    }

    /// Whether the database refused a row because its value must be unique.
    pub fn is_unique_violation(&self) -> bool {
        self.answer()
            .is_some_and(DatabaseError::is_unique_violation)
    }

    /// Whether the database ended a statement because of the limit of
    /// `Database::reader`. For `Database::execute_within`, SQLite says instead
    /// that the file is locked.
    pub fn is_out_of_time(&self) -> bool {
        let Some(error) = self.answer() else {
            return false;
        };
        if let Some(error) = error.try_downcast_ref::<MySqlDatabaseError>() {
            return error.number() == 1969;
        }
        // PostgreSQL has a text as its code, and SQLite a number.
        matches!(error.code().as_deref(), Some("57014" | "9"))
    }

    /// Whether the disk of the database has no space for a change.
    pub fn is_disk_full(&self) -> bool {
        let Some(error) = self.answer() else {
            return false;
        };
        if let Some(error) = error.try_downcast_ref::<MySqlDatabaseError>() {
            // "Disk full" and "The table is full". InnoDB reports the second.
            return matches!(error.number(), 1021 | 1114);
        }
        matches!(error.code().as_deref(), Some("53100" | "13"))
    }

    /// Why the database does not do its work at the moment, although nothing is
    /// wrong with the statement. The transaction is undone, and the same one can
    /// succeed later.
    pub fn trouble(&self) -> Option<Trouble> {
        let error = match self {
            Self::NoConnection { .. } => return Some(Trouble::Away),
            Self::NoTurn { .. } => return Some(Trouble::Crowd),
            Self::Query(reason) if matches!(reason.error(), sqlx::Error::PoolTimedOut) => {
                return Some(Trouble::Crowd);
            }
            _ => self.answer()?,
        };
        let mariadb = error.try_downcast_ref::<MySqlDatabaseError>();
        match mariadb.map(MySqlDatabaseError::number) {
            // "Record has changed since last read".
            Some(1020) => return Some(Trouble::Crowd),
            Some(1205) => return Some(Trouble::Lock),
            _ => {}
        }
        match &*error.code().unwrap_or_default() {
            "40P01" | "40001" => Some(Trouble::Crowd),
            "55P03" => Some(Trouble::Lock),
            code => is_locked_sqlite(code).then_some(Trouble::Lock),
        }
    }

    /// Whether the server gave an answer about the statement. Otherwise there is
    /// no connection, or the server starts, stops or has no place for one more
    /// connection, and the same statement can work later.
    pub(crate) fn is_answer(&self) -> bool {
        let Some(error) = self.answer() else {
            return false;
        };
        let code = error.code().unwrap_or_default();
        !is_locked_sqlite(&code) && !ends_connection(&code) && code != "53300"
    }

    /// What this error means for somebody who can run the same transaction again.
    ///
    /// Name each variant here. A new one can be an error that never passes, and
    /// a task that tries again without an end stops the work of everybody.
    pub fn meaning(&self) -> Meaning {
        match self {
            Self::Query(reason) => match reason.error() {
                sqlx::Error::Database(answer) => match &*answer.code().unwrap_or_default() {
                    _ if self.is_conflict() => Meaning::Conflict,
                    // "Connection was killed". It shares its code with others.
                    _ if mariadb_number(&**answer) == Some(1927) => Meaning::Cut,
                    code if is_locked_sqlite(code) => Meaning::Away,
                    // The server starts, or has no place for one more connection.
                    "57P03" | "53300" | "08004" => Meaning::Away,
                    code if ends_connection(code) => Meaning::Cut,
                    _ => Meaning::Refusal,
                },
                sqlx::Error::Io(_) | sqlx::Error::Protocol(_) | sqlx::Error::WorkerCrashed => {
                    Meaning::Cut
                }
                sqlx::Error::PoolTimedOut | sqlx::Error::Tls(_) => Meaning::Away,
                // The others are about the statement or the program. `sqlx` can
                // get more of them, and this is the safe side.
                _ => Meaning::Refusal,
            },
            Self::Connect { .. }
            | Self::SignIn { .. }
            | Self::NoConnection { .. }
            | Self::NoTurn { .. }
            | Self::SqliteFileGone { .. } => Meaning::Away,
            Self::StatementTooLarge { bytes, limit } => Meaning::TooLarge {
                bytes: *bytes,
                limit: *limit,
            },
            Self::UnsupportedServer { .. }
            | Self::Damaged { .. }
            | Self::LockFile { .. }
            | Self::SetupLockLost { .. }
            | Self::AttemptLost
            | Self::UnpackMigrations(_)
            | Self::PtahMissing { .. }
            | Self::PtahVersion { .. }
            | Self::PtahAnswer { .. }
            | Self::Migration { .. } => Meaning::Refusal,
        }
    }

    /// Whether another transaction at the same time is the likely reason: the
    /// database ended a deadlock, a row changed while a statement read it, or a
    /// row that this one refers to is gone. Then the same transaction can
    /// succeed when it runs again.
    ///
    /// A lock that nobody released in time is no conflict. The next try would
    /// wait for as long again.
    pub fn is_conflict(&self) -> bool {
        let Some(error) = self.answer() else {
            return false;
        };
        // PostgreSQL has a code of its own for a deadlock. MariaDB uses the
        // one for all conflicts of transactions.
        let is_deadlock = matches!(error.code().as_deref(), Some("40P01" | "40001"));
        // "Record has changed since last read". MariaDB reports it with the
        // setting innodb_snapshot_isolation, which new versions turn on.
        let mariadb = error.try_downcast_ref::<MySqlDatabaseError>();
        let has_changed = mariadb.is_some_and(|error| error.number() == 1020);
        is_deadlock || has_changed || error.is_foreign_key_violation()
    }
}

/// See [`Error::meaning`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// Another change at the same time was the reason. The next try can succeed
    /// at once.
    Conflict,
    /// The connection ended during the work. The database starts again, or it
    /// ends the connection because of this very change.
    Cut,
    /// The database is not there, or it has too much to do. Nothing is wrong
    /// with the change, and this can last.
    Away,
    /// The change is larger than the limit of the database, so it never works.
    TooLarge { bytes: u64, limit: u64 },
    /// Everything else. The next try probably has the same end.
    Refusal,
}

/// See [`Error::trouble`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trouble {
    /// Too many want something at the same time.
    Crowd,
    /// Somebody keeps a lock for too long, perhaps another program.
    Lock,
    /// There is no connection, and no new one comes.
    Away,
}

fn mariadb_number(answer: &(dyn DatabaseError + 'static)) -> Option<u16> {
    let error = answer.try_downcast_ref::<MySqlDatabaseError>();
    error.map(MySqlDatabaseError::number)
}

/// Whether the connection is over after this answer. The server stops, or it
/// could not read the statement.
fn ends_connection(code: &str) -> bool {
    code.starts_with("08") || code.starts_with("57P")
}

/// Whether another process kept the file locked for too long. SQLite has numbers
/// as codes, and the last eight bits are 5 then. The codes of the servers have
/// five characters.
fn is_locked_sqlite(code: &str) -> bool {
    code.parse::<u32>()
        .is_ok_and(|code| code < 10_000 && code & 0xff == 5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_database_that_is_away_can_last() {
        let io = || sqlx::Error::Io(std::io::ErrorKind::ConnectionReset.into());
        let target = || String::from("PostgreSQL");
        for (error, meaning) in [
            (Error::from(io()), Meaning::Cut),
            (sqlx::Error::Protocol(String::new()).into(), Meaning::Cut),
            (sqlx::Error::WorkerCrashed.into(), Meaning::Cut),
            (sqlx::Error::PoolTimedOut.into(), Meaning::Away),
            (
                Error::Connect {
                    target: target(),
                    source: io().into(),
                },
                Meaning::Away,
            ),
            (
                Error::NoTurn {
                    needed: "a connection",
                    waited: Duration::ZERO,
                    others: 1,
                },
                Meaning::Away,
            ),
            (
                Error::StatementTooLarge { bytes: 9, limit: 8 },
                Meaning::TooLarge { bytes: 9, limit: 8 },
            ),
            // The same statement has the same end.
            (sqlx::Error::RowNotFound.into(), Meaning::Refusal),
            (
                sqlx::Error::Decode("a wrong type".into()).into(),
                Meaning::Refusal,
            ),
            (sqlx::Error::PoolClosed.into(), Meaning::Refusal),
            (
                Error::Damaged {
                    path: PathBuf::new(),
                    source: io().into(),
                },
                Meaning::Refusal,
            ),
        ] {
            assert_eq!(error.meaning(), meaning, "{error:?}");
        }
    }
}
