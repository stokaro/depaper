use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fmt, io};

use sea_query::{
    Alias, InsertStatement, MysqlQueryBuilder, PostgresQueryBuilder, SqliteQueryBuilder,
};
use sea_query_sqlx::SqlxBinder;
use sqlx::mysql::{MySqlConnectOptions, MySqlRow};
use sqlx::pool::{PoolConnection, PoolOptions};
use sqlx::postgres::{PgConnectOptions, PgRow};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteRow, SqliteSynchronous};
use sqlx::{
    AssertSqlSafe, Connection as _, FromRow, MySql, MySqlPool, PgPool, Postgres, Sqlite, SqlitePool,
};

use crate::file_identity::FileIdentity;
use crate::{DatabaseSettings, Error, ServerSettings};

/// The most connections that one process opens.
const MAX_CONNECTIONS: u32 = 10;

/// How long a server may take to accept the first connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a query waits for a free connection.
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a SQLite connection waits for another writer.
const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(30);

/// Depaper never holds a read lock on rows that it only looked at, so
/// MariaDB gets the isolation level that PostgreSQL uses by default. Strict
/// mode refuses a value that does not fit instead of cutting it.
const MARIADB_SESSION: &str = "SET SESSION TRANSACTION ISOLATION LEVEL READ COMMITTED; \
     SET SESSION sql_mode = 'STRICT_ALL_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_ENGINE_SUBSTITUTION'";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Sqlite,
    Postgres,
    MariaDb,
}

impl fmt::Display for System {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Sqlite => "SQLite",
            Self::Postgres => "PostgreSQL",
            Self::MariaDb => "MariaDB",
        })
    }
}

/// A row that every supported system can deliver. Derive `FromRow` for it.
pub trait Record:
    for<'r> FromRow<'r, SqliteRow>
    + for<'r> FromRow<'r, PgRow>
    + for<'r> FromRow<'r, MySqlRow>
    + Send
    + Unpin
{
}

impl<T> Record for T where
    T: for<'r> FromRow<'r, SqliteRow>
        + for<'r> FromRow<'r, PgRow>
        + for<'r> FromRow<'r, MySqlRow>
        + Send
        + Unpin
{
}

/// A pool of connections to the database.
#[derive(Clone, Debug)]
pub struct Database(Pool);

#[derive(Clone, Debug)]
enum Pool {
    Sqlite(SqlitePool, SqliteFile),
    Postgres(PgPool),
    MariaDb(MySqlPool),
}

/// The file that the connections have open.
#[derive(Clone, Debug)]
struct SqliteFile {
    path: PathBuf,
    identity: FileIdentity,
}

/// One connection from the pool. Functions that query the database take
/// `&mut Connection`, so that a caller can run them inside a transaction.
pub struct Connection(Link);

enum Link {
    Sqlite(Held<Sqlite>),
    Postgres(Held<Postgres>),
    MariaDb(Held<MySql>),
}

enum Held<DB: sqlx::Database> {
    Plain(PoolConnection<DB>),
    Transaction(sqlx::Transaction<'static, DB>),
}

impl<DB: sqlx::Database> Held<DB> {
    fn raw(&mut self) -> &mut DB::Connection {
        match self {
            Self::Plain(connection) => connection,
            Self::Transaction(transaction) => transaction,
        }
    }

    async fn commit(self) -> Result<(), sqlx::Error> {
        match self {
            Self::Plain(_) => Ok(()),
            Self::Transaction(transaction) => transaction.commit().await,
        }
    }
}

/// A group of changes that all happen or do not happen. Without a call of
/// `commit` the changes are undone.
pub struct Transaction(Connection);

impl Database {
    /// Connects, and refuses a server that Depaper does not support. A missing
    /// SQLite file is created.
    pub async fn connect(settings: &DatabaseSettings) -> Result<Self, Error> {
        // The first connection is not from the pool, because a pool hides why
        // a connection failed.
        match settings {
            DatabaseSettings::Sqlite { file } => {
                let options = SqliteConnectOptions::new()
                    .filename(file)
                    .create_if_missing(true)
                    .journal_mode(SqliteJournalMode::Wal)
                    // A power failure must not lose a change that was reported
                    // as saved. The faster level NORMAL allows that with WAL.
                    .synchronous(SqliteSynchronous::Full)
                    .busy_timeout(SQLITE_BUSY_TIMEOUT)
                    .foreign_keys(true);
                single_connection::<Sqlite>(settings, &options)
                    .await?
                    .close()
                    .await?;
                let identity = FileIdentity::at(file)
                    .await
                    .map_err(|source| sqlite_file_gone(file, Some(source)))?;
                let path = file.clone();
                Ok(Self(Pool::Sqlite(
                    // When the file is removed later, a new and empty one must
                    // not take its place.
                    pool_options().connect_lazy_with(options.create_if_missing(false)),
                    SqliteFile { path, identity },
                )))
            }
            DatabaseSettings::Postgres(server) => {
                let options = postgres_options(server);
                let mut first = single_connection::<Postgres>(settings, &options).await?;
                let version: String = sqlx::query_scalar("SHOW server_version")
                    .fetch_one(&mut first)
                    .await?;
                first.close().await?;
                if !supports_postgres(&version) {
                    return Err(Error::UnsupportedServer {
                        found: format!("PostgreSQL {version}"),
                    });
                }
                Ok(Self(Pool::Postgres(
                    pool_options().connect_lazy_with(options),
                )))
            }
            DatabaseSettings::MariaDb(server) => {
                let options = mariadb_options(server);
                let mut first = single_connection::<MySql>(settings, &options).await?;
                let version: String = sqlx::query_scalar("SELECT VERSION()")
                    .fetch_one(&mut first)
                    .await?;
                if !supports_mariadb(&version) {
                    return Err(Error::UnsupportedServer { found: version });
                }
                sqlx::raw_sql(MARIADB_SESSION).execute(&mut first).await?;
                first.close().await?;
                let pool = pool_options().after_connect(|connection, _| {
                    Box::pin(async move {
                        sqlx::raw_sql(MARIADB_SESSION)
                            .execute(connection)
                            .await
                            .map(|_| ())
                    })
                });
                Ok(Self(Pool::MariaDb(pool.connect_lazy_with(options))))
            }
        }
    }

    pub fn system(&self) -> System {
        match self.0 {
            Pool::Sqlite(..) => System::Sqlite,
            Pool::Postgres(_) => System::Postgres,
            Pool::MariaDb(_) => System::MariaDb,
        }
    }

    pub async fn connection(&self) -> Result<Connection, Error> {
        Ok(Connection(match &self.0 {
            Pool::Sqlite(pool, _) => Link::Sqlite(Held::Plain(pool.acquire().await?)),
            Pool::Postgres(pool) => Link::Postgres(Held::Plain(pool.acquire().await?)),
            Pool::MariaDb(pool) => Link::MariaDb(Held::Plain(pool.acquire().await?)),
        }))
    }

    pub async fn begin(&self) -> Result<Transaction, Error> {
        Ok(Transaction(Connection(match &self.0 {
            // SQLite has one writer at a time. A transaction that starts as a
            // reader and writes later fails at once when another writer was
            // faster. One that starts as a writer waits for its turn.
            Pool::Sqlite(pool, _) => {
                Link::Sqlite(Held::Transaction(pool.begin_with("BEGIN IMMEDIATE").await?))
            }
            Pool::Postgres(pool) => Link::Postgres(Held::Transaction(pool.begin().await?)),
            Pool::MariaDb(pool) => Link::MariaDb(Held::Transaction(pool.begin().await?)),
        })))
    }

    /// Asks the database for an answer, without reading any table.
    pub async fn ping(&self) -> Result<(), Error> {
        // SQLite goes on with an open file that has no name anymore. What it
        // writes there is lost at the end of the process.
        if let Pool::Sqlite(_, SqliteFile { path, identity }) = &self.0 {
            match FileIdentity::at(path).await {
                Ok(found) if found == *identity => {}
                other => return Err(sqlite_file_gone(path, other.err())),
            }
        }
        let mut connection = self.connection().await?;
        match &mut connection.0 {
            Link::Sqlite(held) => held.raw().ping().await?,
            Link::Postgres(held) => held.raw().ping().await?,
            Link::MariaDb(held) => held.raw().ping().await?,
        }
        Ok(())
    }

    /// Waits until all connections are back in the pool, and closes them.
    pub async fn close(&self) {
        match &self.0 {
            Pool::Sqlite(pool, _) => pool.close().await,
            Pool::Postgres(pool) => pool.close().await,
            Pool::MariaDb(pool) => pool.close().await,
        }
    }
}

fn sqlite_file_gone(path: &Path, source: Option<io::Error>) -> Error {
    Error::SqliteFileGone {
        path: path.into(),
        source,
    }
}

pub(crate) fn postgres_options(server: &ServerSettings) -> PgConnectOptions {
    PgConnectOptions::new_without_pgpass()
        .host(&server.host)
        .port(server.port)
        .database(&server.name)
        .username(&server.user)
        .password(server.password.expose())
        .application_name("depaper")
}

pub(crate) fn mariadb_options(server: &ServerSettings) -> MySqlConnectOptions {
    MySqlConnectOptions::new()
        .host(&server.host)
        .port(server.port)
        .database(&server.name)
        .username(&server.user)
        .password(server.password.expose())
}

/// Opens a connection that does not belong to a pool.
pub(crate) async fn single_connection<DB: sqlx::Database>(
    settings: &DatabaseSettings,
    options: &<DB::Connection as sqlx::Connection>::Options,
) -> Result<DB::Connection, Error> {
    let connection = tokio::time::timeout(CONNECT_TIMEOUT, DB::Connection::connect_with(options));
    connection
        .await
        .unwrap_or_else(|_| Err(sqlx::Error::Io(io::ErrorKind::TimedOut.into())))
        .map_err(|source| Error::Connect {
            target: settings.to_string(),
            source,
        })
}

fn pool_options<DB: sqlx::Database>() -> PoolOptions<DB> {
    PoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .acquire_timeout(ACQUIRE_TIMEOUT)
}

/// Renders a statement for the connected system and runs it with a method of
/// `sqlx`. The last argument names a method of the result.
macro_rules! run {
    ($connection:expr, $statement:expr, $query:path, $method:ident $(, $result:ident)?) => {
        match &mut $connection.0 {
            Link::Sqlite(held) => {
                let (sql, values) = $statement.build_sqlx(SqliteQueryBuilder);
                $query(AssertSqlSafe(sql), values).$method(held.raw()).await? $(.$result())?
            }
            Link::Postgres(held) => {
                let (sql, values) = $statement.build_sqlx(PostgresQueryBuilder);
                $query(AssertSqlSafe(sql), values).$method(held.raw()).await? $(.$result())?
            }
            Link::MariaDb(held) => {
                let (sql, values) = $statement.build_sqlx(MysqlQueryBuilder);
                $query(AssertSqlSafe(sql), values).$method(held.raw()).await? $(.$result())?
            }
        }
    };
}

impl Connection {
    pub fn system(&self) -> System {
        match self.0 {
            Link::Sqlite(_) => System::Sqlite,
            Link::Postgres(_) => System::Postgres,
            Link::MariaDb(_) => System::MariaDb,
        }
    }

    pub async fn fetch_all<T: Record>(
        &mut self,
        statement: &impl SqlxBinder,
    ) -> Result<Vec<T>, Error> {
        Ok(run!(
            self,
            statement,
            sqlx::query_as_with::<_, T, _>,
            fetch_all
        ))
    }

    pub async fn fetch_optional<T: Record>(
        &mut self,
        statement: &impl SqlxBinder,
    ) -> Result<Option<T>, Error> {
        Ok(run!(
            self,
            statement,
            sqlx::query_as_with::<_, T, _>,
            fetch_optional
        ))
    }

    pub async fn fetch_one<T: Record>(&mut self, statement: &impl SqlxBinder) -> Result<T, Error> {
        Ok(run!(
            self,
            statement,
            sqlx::query_as_with::<_, T, _>,
            fetch_one
        ))
    }

    /// Returns the number of rows that the statement selected for a change,
    /// also when a row had the new value before.
    pub async fn execute(&mut self, statement: &impl SqlxBinder) -> Result<u64, Error> {
        Ok(run!(
            self,
            statement,
            sqlx::query_with,
            execute,
            rows_affected
        ))
    }

    /// Adds one row to a table that numbers its rows in the column `id`, and
    /// returns the new number. A row that `ON CONFLICT DO NOTHING` skips has no
    /// number, and the result is the error `RowNotFound`.
    ///
    /// Do not use it with `ON CONFLICT DO UPDATE`: MariaDB returns no number for
    /// a row that has the new values already. Use `execute` and then read the
    /// row by its unique value. The count of `execute` is no help there, because
    /// MariaDB counts a changed row twice.
    pub async fn insert(&mut self, statement: &InsertStatement) -> Result<i64, Error> {
        if let Link::MariaDb(held) = &mut self.0 {
            let (sql, values) = statement.build_sqlx(MysqlQueryBuilder);
            let result = sqlx::query_with(AssertSqlSafe(sql), values)
                .execute(held.raw())
                .await?;
            return match result.last_insert_id() {
                0 => Err(sqlx::Error::RowNotFound.into()),
                id => Ok(id.cast_signed()),
            };
        }
        let (id,) = self
            .fetch_one(statement.clone().returning_col(Alias::new("id")))
            .await?;
        Ok(id)
    }
}

impl Transaction {
    pub async fn commit(self) -> Result<(), Error> {
        match self.0.0 {
            Link::Sqlite(held) => held.commit().await?,
            Link::Postgres(held) => held.commit().await?,
            Link::MariaDb(held) => held.commit().await?,
        }
        Ok(())
    }
}

impl std::ops::Deref for Transaction {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.0
    }
}

impl std::ops::DerefMut for Transaction {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.0
    }
}

/// Reads the leading numbers of a version, such as (10, 11) of
/// "10.11.6-MariaDB-log".
fn major_and_minor(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
    Some((major, minor))
}

fn supports_postgres(version: &str) -> bool {
    major_and_minor(version).is_some_and(|found| found >= (14, 0))
}

fn supports_mariadb(version: &str) -> bool {
    version.contains("MariaDB") && major_and_minor(version).is_some_and(|found| found >= (10, 11))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_from_postgresql_14_are_supported() {
        assert!(supports_postgres("14.0"));
        assert!(supports_postgres("18.1 (Debian 18.1-1.pgdg13+2)"));
        assert!(!supports_postgres("13.22"));
    }

    #[test]
    fn servers_from_mariadb_10_11_are_supported() {
        assert!(supports_mariadb("10.11.6-MariaDB-log"));
        assert!(supports_mariadb("12.3.1-MariaDB-ubu2404"));
        assert!(!supports_mariadb("10.6.20-MariaDB"));
    }

    #[test]
    fn mysql_is_refused() {
        assert!(!supports_mariadb("8.4.3"));
    }
}
