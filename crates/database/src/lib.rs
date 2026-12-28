//! Access to the database of Depaper and the migrations of its schema.
//!
//! Depaper runs on SQLite, PostgreSQL and MariaDB. Queries are written once
//! with `sea_query`. This crate renders them for the connected system.
//! `docs/decisions/database.md` has the reasons and the rules.

mod calendar;
mod changes;
mod connection;
mod error;
mod escaping;
mod file_identity;
mod file_paths;
mod folding;
mod id_set;
mod installation;
mod migration;
mod presence;
mod ptah;
mod reason;
mod refill;
mod scratch;
mod settings;
mod setup_lock;
mod snapshot;
mod turns;

pub use calendar::DatePart;
pub use changes::{Changes, go_first};
pub use connection::{
    Connection, Database, Record, System, Transaction, is_starting, settle_encryption,
};
pub use error::{Error, Meaning, Trouble};
pub use escaping::{counted, escaped};
pub use file_paths::{PathColumn, folded_path, path_key};
pub use folding::{folded, folded_value, sort_key};
pub use installation::{Attempt, Installation, Takeover, installation, register};
pub use migration::{is_migrated, latest_migration, migrate};
pub use presence::{Presence, Purpose};
pub use ptah::{Outcome, Ptah};
pub use reason::Reason;
pub use scratch::Scratch;
pub use sea_query;
pub use settings::{
    ClientCertificate, Connections, DatabaseSettings, Encryption, Password, ServerSettings,
};
pub use setup_lock::SetupLock;
pub use snapshot::Snapshot;
pub use sqlx::FromRow;
