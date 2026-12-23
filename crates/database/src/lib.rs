//! Access to the database of Depaper and the migrations of its schema.
//!
//! Depaper runs on SQLite, PostgreSQL and MariaDB. Queries are written once
//! with `sea_query`. This crate renders them for the connected system.
//! `docs/decisions/database.md` has the reasons and the rules.

mod connection;
mod error;
mod file_identity;
mod id_set;
mod installation;
mod migration;
mod ptah;
mod settings;
mod setup_lock;

pub use connection::{Connection, Database, Record, System, Transaction};
pub use error::Error;
pub use installation::{Installation, installation};
pub use migration::prepare;
pub use ptah::{Outcome, Ptah};
pub use sea_query;
pub use settings::{
    ClientCertificate, Connections, DatabaseSettings, Encryption, Password, ServerSettings,
};
pub use setup_lock::SetupLock;
pub use sqlx::FromRow;
