use std::fs::{File, TryLockError};
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use sqlx::{AssertSqlSafe, Executor, MySql, MySqlConnection, PgConnection, Postgres};

use crate::connection::{mariadb_options, postgres_options, single_connection};
use crate::file_identity::FileIdentity;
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
/// On a server it also ends with the connection, so long work calls `check`.
pub struct SetupLock {
    holder: Holder,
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
            // The connection has nothing to do while the lock is held, and a
            // server can have a short limit for that.
            DatabaseSettings::Postgres(server) => {
                let options = postgres_options(server);
                let mut connection = single_connection::<Postgres>(settings, &options).await?;
                connection.execute("SET idle_session_timeout = 0").await?;
                Holder::Postgres(connection)
            }
            DatabaseSettings::MariaDb(server) => {
                let options = mariadb_options(server);
                let mut connection = single_connection::<MySql>(settings, &options).await?;
                // One year is the highest value.
                connection
                    .execute("SET SESSION wait_timeout = 31536000")
                    .await?;
                Holder::MariaDb(connection)
            }
        };
        let mut waiting = false;
        while !holder.try_lock().await? {
            if !waiting {
                tracing::info!("waiting for another Depaper process that prepares the database");
                waiting = true;
            }
            tokio::time::sleep(RETRY).await;
        }
        Ok(Self { holder })
    }

    /// Fails when this process does not hold the lock anymore. Another one can
    /// prepare the database then, so the caller must not write.
    pub async fn check(&mut self) -> Result<(), Error> {
        match self.holder.holds_lock().await {
            Ok(true) => Ok(()),
            Ok(false) => Err(Error::SetupLockLost { source: None }),
            Err(source) => Err(Error::SetupLockLost {
                source: Some(source),
            }),
        }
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

    async fn holds_lock(&mut self) -> Result<bool, sqlx::Error> {
        match self {
            // The lock belongs to the file and not to its path. Without the
            // file at the path, another process would lock a new one.
            Self::Sqlite { path, file } => {
                let own = FileIdentity::of(&file.metadata()?);
                match FileIdentity::at(path).await {
                    Ok(found) => Ok(found == own),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
                    Err(error) => Err(error.into()),
                }
            }
            Self::Postgres(connection) => {
                let sql = "SELECT EXISTS (SELECT 1 FROM pg_locks WHERE locktype = 'advisory' \
                           AND pid = pg_backend_pid() AND granted AND objsubid = 1 \
                           AND (classid::bigint << 32) + objid::bigint = $1)";
                sqlx::query_scalar(sql)
                    .bind(POSTGRES_KEY)
                    .fetch_one(connection)
                    .await
            }
            Self::MariaDb(connection) => {
                let sql =
                    format!("SELECT COALESCE(IS_USED_LOCK({MARIADB_NAME}) = CONNECTION_ID(), 0)");
                sqlx::query_scalar(AssertSqlSafe(sql))
                    .fetch_one(connection)
                    .await
            }
        }
    }
}
