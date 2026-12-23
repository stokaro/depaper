use std::path::PathBuf;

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

    #[error("cannot lock {} for the start of the server", path.display())]
    LockFile {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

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
    /// Whether the database refused a row because its value must be unique.
    pub fn is_unique_violation(&self) -> bool {
        matches!(self, Self::Query(sqlx::Error::Database(error)) if error.is_unique_violation())
    }
}
