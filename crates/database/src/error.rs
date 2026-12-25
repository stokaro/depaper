use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sqlx::mysql::MySqlDatabaseError;
use sqlx::sqlite::SqliteError;

use crate::System;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot connect to {target}")]
    Connect {
        target: String,
        #[source]
        source: sqlx::Error,
    },

    #[error("the database server refused the sign-in to {target}")]
    SignIn {
        target: String,
        #[source]
        source: sqlx::Error,
    },

    #[error(
        "the database server reports version \"{found}\", but Depaper needs PostgreSQL 14 or later, \
         or MariaDB 10.11 or later"
    )]
    UnsupportedServer { found: String },

    #[error("a database query failed")]
    Query(#[from] sqlx::Error),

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
        source: sqlx::Error,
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
        source: Option<sqlx::Error>,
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

impl Error {
    /// Whether SQLite could not open or create one of its files. It does not
    /// say why, but it is nearly always about the rights.
    pub fn is_closed_file(&self) -> bool {
        let (Self::Connect { source, .. } | Self::Query(source)) = self else {
            return false;
        };
        let error = source.as_database_error();
        let error = error.filter(|error| error.try_downcast_ref::<SqliteError>().is_some());
        let code = error.and_then(|error| error.code()?.parse::<u32>().ok());
        // The lowest byte is SQLITE_READONLY or SQLITE_CANTOPEN.
        code.is_some_and(|code| [8, 14].contains(&(code & 0xff)))
    }

    /// Whether the database refused a row because its value must be unique.
    pub fn is_unique_violation(&self) -> bool {
        matches!(self, Self::Query(sqlx::Error::Database(error)) if error.is_unique_violation())
    }

    /// Whether the database ended a statement because of the limit of
    /// `Database::reader`. For `Database::execute_within`, SQLite says instead
    /// that the file is locked.
    pub fn is_out_of_time(&self) -> bool {
        let Self::Query(sqlx::Error::Database(error)) = self else {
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
        let Self::Query(sqlx::Error::Database(error)) = self else {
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
            Self::NoTurn { .. } | Self::Query(sqlx::Error::PoolTimedOut) => {
                return Some(Trouble::Crowd);
            }
            Self::Query(sqlx::Error::Database(error)) => error,
            _ => return None,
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
    pub fn is_answer(&self) -> bool {
        let Self::Query(sqlx::Error::Database(error)) = self else {
            return false;
        };
        let code = error.code().unwrap_or_default();
        let has_no_connection = ["08", "57P", "53300"]
            .iter()
            .any(|class| code.starts_with(class));
        !is_locked_sqlite(&code) && !has_no_connection
    }

    /// Whether the connection ended during the statement. A database that
    /// starts again is the usual reason.
    pub fn is_connection_lost(&self) -> bool {
        match self {
            Self::Query(sqlx::Error::Io(_) | sqlx::Error::Protocol(_)) => true,
            Self::Query(sqlx::Error::Database(error)) => {
                let mariadb = error.try_downcast_ref::<MySqlDatabaseError>();
                mariadb.is_some_and(|error| error.number() == 1153)
            }
            _ => false,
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
        let Self::Query(sqlx::Error::Database(error)) = self else {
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

/// Whether another process kept the file locked for too long. SQLite has numbers
/// as codes, and the last eight bits are 5 then. The codes of the servers have
/// five characters.
fn is_locked_sqlite(code: &str) -> bool {
    code.parse::<u32>()
        .is_ok_and(|code| code < 10_000 && code & 0xff == 5)
}
