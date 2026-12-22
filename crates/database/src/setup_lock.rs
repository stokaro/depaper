use std::fs::{File, TryLockError};
use std::path::PathBuf;
use std::time::Duration;

use sqlx::{AssertSqlSafe, MySql, MySqlConnection, PgConnection, Postgres};

use crate::connection::{mariadb_options, postgres_options, single_connection};
use crate::{DatabaseSettings, Error};

const RETRY: Duration = Duration::from_millis(250);

/// The number of the PostgreSQL lock. It only has to differ from the numbers
/// of other programs in the same database, such as Ptah.
const POSTGRES_KEY: i64 = 0x6465_7061_7065_7201;

/// MariaDB locks belong to the whole server, so the name depends on the
/// database.
const MARIADB_NAME: &str = "CONCAT('depaper_', LEFT(SHA2(DATABASE(), 256), 40))";

/// While one process holds this lock, no other one prepares the same database.
/// The lock ends when the value is dropped, and also when the process dies.
pub struct SetupLock {
    _holder: Holder,
}

/// A lock belongs to an open file or to a connection.
enum Holder {
    Sqlite { path: PathBuf, file: File },
    Postgres(PgConnection),
    MariaDb(MySqlConnection),
}

impl SetupLock {
    /// Waits until the lock is free.
    pub async fn acquire(settings: &DatabaseSettings) -> Result<Self, Error> {
        let mut holder = match settings {
            DatabaseSettings::Sqlite { file } => {
                let path = file.with_extension("setup-lock");
                match File::options().create(true).append(true).open(&path) {
                    Ok(file) => Holder::Sqlite { path, file },
                    Err(source) => return Err(Error::LockFile { path, source }),
                }
            }
            DatabaseSettings::Postgres(server) => Holder::Postgres(
                single_connection::<Postgres>(settings, &postgres_options(server)).await?,
            ),
            DatabaseSettings::MariaDb(server) => Holder::MariaDb(
                single_connection::<MySql>(settings, &mariadb_options(server)).await?,
            ),
        };
        let mut waiting = false;
        while !holder.try_lock().await? {
            if !waiting {
                tracing::info!("waiting for another Depaper process that prepares the database");
                waiting = true;
            }
            tokio::time::sleep(RETRY).await;
        }
        Ok(Self { _holder: holder })
    }
}

impl Holder {
    async fn try_lock(&mut self) -> Result<bool, Error> {
        match self {
            Self::Sqlite { path, file } => match file.try_lock() {
                Ok(()) => Ok(true),
                Err(TryLockError::WouldBlock) => Ok(false),
                Err(TryLockError::Error(source)) => Err(Error::LockFile {
                    path: path.clone(),
                    source,
                }),
            },
            Self::Postgres(connection) => Ok(sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
                .bind(POSTGRES_KEY)
                .fetch_one(connection)
                .await?),
            Self::MariaDb(connection) => {
                let sql = format!("SELECT GET_LOCK({MARIADB_NAME}, 0) = 1");
                Ok(sqlx::query_scalar(AssertSqlSafe(sql))
                    .fetch_one(connection)
                    .await?)
            }
        }
    }
}
