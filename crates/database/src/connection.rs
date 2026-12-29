use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use std::{fmt, io};

use sea_query::{
    Alias, InsertStatement, MysqlQueryBuilder, PostgresQueryBuilder, SqliteQueryBuilder, Value,
};
use sea_query_sqlx::{SqlxBinder, SqlxValues};
use sqlx::mysql::{MySqlConnectOptions, MySqlRow, MySqlSslMode};
use sqlx::pool::{PoolConnection, PoolOptions};
use sqlx::postgres::{PgConnectOptions, PgRow, PgSslMode};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteRow, SqliteSynchronous};
use sqlx::{
    AssertSqlSafe, ConnectOptions as _, Connection as _, FromRow, MySql, MySqlConnection,
    MySqlPool, PgConnection, PgPool, Postgres, Row as _, SqlSafeStr as _, Sqlite, SqliteConnection,
    SqlitePool,
};

use tokio::sync::Semaphore;
use tokio::time::{sleep, timeout};

use crate::changes::Changes;
use crate::changes::Rank;
use crate::file_identity::FileIdentity;
use crate::turns::{Line, Place};
use crate::{ClientCertificate, Connections, DatabaseSettings, Encryption, Error, ServerSettings};

/// How long somebody waits for the turn. Nearly all of this is before the first
/// connection of a request, because it goes before new ones after that.
const LONGEST_TURN: Duration = Duration::from_secs(20);

/// How long somebody whose turn it is waits for the database to accept a new
/// connection, at least.
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(10);

/// How often somebody who waits for a new connection looks for one that is free again.
const LOOK_FOR_FREE: Duration = Duration::from_millis(100);

/// How long a server may take for the check of a connection that comes back.
const RETURN_TIMEOUT: Duration = Duration::from_secs(2);

/// How long a server has for its answer when the pool got no connection.
const REFUSAL_TIMEOUT: Duration = Duration::from_secs(2);

/// How long to wait before a second try with encryption.
const PAUSE_AFTER_DROP: Duration = Duration::from_secs(1);

/// From this size on, Depaper asks MariaDB whether a statement is too large. The
/// question costs nothing beside so many bytes, and one connection can have
/// another limit than the next. Smaller statements fit into any usual limit.
const LARGE_STATEMENT: usize = 64 * 1024;

/// How many steps SQLite does between two looks at the clock. One step can
/// compare a long text, so more of them would make the limit inexact.
const SQLITE_STEPS: i32 = 1000;

/// A request can try again after the other server releases a row. A job that
/// has already processed a file keeps the database's usual wait.
const LOCK_SECONDS: u64 = 5;

/// Depaper never holds a read lock on rows that it only looked at, so
/// MariaDB gets the isolation level that PostgreSQL uses by default. Strict
/// mode refuses a value that does not fit instead of cutting it.
///
/// The server ends a transaction that says nothing for a minute, on both
/// systems. A computer that loses its power or its network in the middle of a
/// transaction does not close the connection. Its locks would stay for hours,
/// and the others would wait for them. Depaper does nothing else during a
/// transaction, so a living one is never silent for so long.
const MARIADB_SESSION: &str = "SET SESSION idle_transaction_timeout = 60; \
     SET SESSION TRANSACTION ISOLATION LEVEL READ COMMITTED; \
     SET SESSION sql_mode = 'STRICT_ALL_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_ENGINE_SUBSTITUTION'";

/// PostgreSQL compiles a query when it expects much work (JIT). Its estimate is
/// far too high for the counts and the rights in a list, and compiling them
/// takes longer than running them.
const POSTGRES_SESSION: &str = "SET SESSION idle_in_transaction_session_timeout = '60s'; \
     SET SESSION jit = off";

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
pub struct Database(pub(crate) Pool, Lines);

/// The lines in front of the pool.
#[derive(Clone, Debug)]
struct Lines {
    connections: Line,
    writers: Line,
    /// How long somebody waits for the turn to write.
    longest_for_writer: Duration,
    /// The name of the database in an error.
    target: Arc<str>,
    /// Why the server gave no connection at the newest attempt. Such attempts
    /// keep their places for long, so this is also the reason for the others who
    /// wait for a place.
    away: Arc<Mutex<Option<String>>>,
    /// One place, for the work that opens a new connection.
    opening: Arc<Semaphore>,
}

impl Lines {
    fn away(&self) -> MutexGuard<'_, Option<String>> {
        self.away.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn no_connection(&self, reason: String) -> Error {
        let target = Arc::clone(&self.target);
        Error::NoConnection { target, reason }
    }

    fn went_away(&self, error: &sqlx::Error) -> Error {
        let reason = error.to_string();
        *self.away() = Some(reason.clone());
        self.no_connection(reason)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Pool {
    Sqlite(SqlitePool, SqliteFile),
    Postgres(PgPool),
    MariaDb(MySqlPool),
}

impl Pool {
    fn most_connections(&self) -> u32 {
        match self {
            Self::Sqlite(pool, _) => pool.options().get_max_connections(),
            Self::Postgres(pool) => pool.options().get_max_connections(),
            Self::MariaDb(pool) => pool.options().get_max_connections(),
        }
    }

    /// The other connection, if there is one, is only for the health check.
    fn connections_for_work(&self) -> u32 {
        let all = self.most_connections();
        all - u32::from(all >= 4)
    }
}

/// The file that the connections have open.
#[derive(Clone, Debug)]
pub(crate) struct SqliteFile {
    pub(crate) path: PathBuf,
    identity: FileIdentity,
}

/// One connection from the pool. Functions that query the database take
/// `&mut Connection`, so that a caller can run them inside a transaction.
/// `execute` and `insert` are for statements that change something, and the
/// others are not: [`Changes`] depends on that.
///
/// A caller may drop the future of a statement, for example with a time limit
/// around it. A transaction is undone then. But nobody knows the end of a
/// `commit` that was dropped, and MariaDB can need a new connection. So let a
/// statement come to its end where you can.
///
/// The next one gets the turn when this connection goes back to the pool.
pub struct Connection(
    pub(crate) Link,
    #[expect(
        dead_code,
        reason = "its end matters, and that is after the one of the link"
    )]
    Turn,
);

struct Turn {
    _connection: Place,
    _writer: Option<Place>,
}

pub(crate) enum Link {
    Sqlite(Held<Sqlite>),
    Postgres(Held<Postgres>),
    MariaDb(Held<MySql>),
}

pub(crate) enum Held<DB: sqlx::Database> {
    Plain(PoolConnection<DB>),
    Transaction(sqlx::Transaction<'static, DB>),
    /// Each statement may run for this time.
    Limited(PoolConnection<DB>, Duration),
}

impl<DB: sqlx::Database> Held<DB> {
    pub(crate) fn raw(&mut self) -> &mut DB::Connection {
        match self {
            Self::Plain(connection) | Self::Limited(connection, _) => connection,
            Self::Transaction(transaction) => transaction,
        }
    }

    fn is_final(&self) -> bool {
        !matches!(self, Self::Transaction(_))
    }

    async fn commit(self) -> Result<(), sqlx::Error> {
        match self {
            Self::Plain(_) | Self::Limited(..) => Ok(()),
            Self::Transaction(transaction) => transaction.commit().await,
        }
    }
}

/// A group of changes that all happen or do not happen. Without a call of
/// `commit` the changes are undone.
pub struct Transaction(Connection);

/// Notes a change that is final. After a lost connection, nobody knows whether
/// it is.
fn settled<T>(result: Result<T, Error>) -> Result<T, Error> {
    let is_undone = |error: &Error| {
        let was_sent = !matches!(error, Error::StatementTooLarge { .. });
        !was_sent || error.trouble().is_some() || error.is_answer()
    };
    if !result.as_ref().is_err_and(is_undone) {
        Changes::finish();
    }
    result
}

impl Held<Sqlite> {
    /// SQLite has no limit of its own. It asks this function again and again
    /// whether the statement may go on.
    async fn start_time(&mut self) -> Result<(), sqlx::Error> {
        if let Self::Limited(connection, limit) = self {
            let (start, limit) = (Instant::now(), *limit);
            let mut handle = connection.lock_handle().await?;
            handle.set_progress_handler(SQLITE_STEPS, move || start.elapsed() < limit);
        }
        Ok(())
    }
}

impl Held<MySql> {
    /// The limit is a part of the statement, so it ends with it.
    fn limited(&self, sql: String) -> String {
        match self {
            Self::Limited(_, limit) => {
                let seconds = limit.as_secs_f64();
                format!("SET STATEMENT max_statement_time = {seconds} FOR {sql}")
            }
            Self::Plain(_) | Self::Transaction(_) if Changes::is_request() => {
                format!("SET STATEMENT innodb_lock_wait_timeout = {LOCK_SECONDS} FOR {sql}")
            }
            Self::Plain(_) | Self::Transaction(_) => sql,
        }
    }

    /// Refuses a statement that is larger than the limit of the server.
    ///
    /// The server would close the connection. `sqlx` 0.9.1 can then ask `rustls`
    /// again and again to send the rest, without a pause and without an end, and
    /// its thread does nothing else anymore. It depends on the moment and on
    /// what is between the two, and a limit of time does not help.
    async fn check_size(&mut self, sql: &str, values: &SqlxValues) -> Result<(), Error> {
        // The text of the statement and its values go separately.
        let bytes = sql.len().max(size_of(values)) + 16;
        self.check_packet_size(bytes).await
    }

    async fn check_packet_size(&mut self, bytes: usize) -> Result<(), Error> {
        if bytes < LARGE_STATEMENT {
            return Ok(());
        }
        let limit = sqlx::query_scalar("SELECT CAST(@@max_allowed_packet AS UNSIGNED)");
        let (bytes, limit) = (bytes as u64, limit.fetch_one(self.raw()).await?);
        match bytes < limit {
            true => Ok(()),
            false => Err(Error::StatementTooLarge { bytes, limit }),
        }
    }
}

/// How many bytes the values need on their way to MariaDB, or a few more.
fn size_of(SqlxValues(values): &SqlxValues) -> usize {
    let size = |value: &Value| match value {
        Value::String(Some(text)) => text.len(),
        Value::Bytes(Some(bytes)) => bytes.len(),
        _ => 0,
    };
    // A time needs most beside them, with its type and its length.
    values.iter().map(|value| size(value) + 16).sum()
}

impl Database {
    /// Connects, and refuses a server that Depaper does not support. A missing
    /// SQLite file is created.
    pub async fn connect(settings: &DatabaseSettings) -> Result<Self, Error> {
        let settings = &*settle_encryption(settings).await?;
        // The first connection is not from the pool, because a pool hides why
        // a connection failed.
        match settings {
            DatabaseSettings::Sqlite { file, timeout } => {
                let options = SqliteConnectOptions::new()
                    .filename(file)
                    .create_if_missing(true)
                    .journal_mode(SqliteJournalMode::Wal)
                    // A power failure must not lose a change that was reported
                    // as saved. The faster level NORMAL allows that with WAL.
                    .synchronous(SqliteSynchronous::Full)
                    .busy_timeout(*timeout)
                    .foreign_keys(true)
                    // Without this, the texts of a removed document stay in the
                    // file until something else needs their place.
                    .pragma("secure_delete", "ON");
                let first = SqliteConnection::connect_with(&options).await;
                first
                    .map_err(|source| connect_error(settings, source))?
                    .close()
                    .await?;
                let identity = FileIdentity::at(file)
                    .await
                    .map_err(|source| sqlite_file_gone(file, Some(source)))?;
                let path = file.clone();
                let pool = Pool::Sqlite(
                    // When the file is removed later, a new and empty one must
                    // not take its place.
                    pool_options(Connections::default(), ACQUIRE_TIMEOUT)
                        .after_release(|connection: &mut SqliteConnection, _| {
                            Box::pin(async move {
                                // The next use has no limit, or its own one.
                                connection.lock_handle().await?.remove_progress_handler();
                                Ok(true)
                            })
                        })
                        .connect_lazy_with(options.create_if_missing(false)),
                    SqliteFile { path, identity },
                );
                // SQLite itself would wait as long for a lock.
                Ok(Self::new(pool, settings, 1, LONGEST_TURN.max(*timeout)))
            }
            DatabaseSettings::Postgres(server) => {
                let first = postgres_connection(settings, server).await?;
                first.close().await?;
                let connections = without_presence(server.connections);
                let pool = pool_options(connections, server.connect_timeout);
                let pool = pool.after_connect(|connection, _| {
                    Box::pin(async move {
                        sqlx::raw_sql(POSTGRES_SESSION)
                            .execute(connection)
                            .await
                            .map(|_| ())
                    })
                });
                // A canceled query can leave an outstanding response. Bound the
                // wait for it before SQLx checks the connection for reuse.
                let pool = pool.after_release(|connection: &mut PgConnection, _| {
                    Box::pin(async move {
                        // This also clears a writer's limit before a background
                        // job can borrow the same connection.
                        let reset = sqlx::raw_sql("RESET lock_timeout").execute(connection);
                        timeout(RETURN_TIMEOUT, reset)
                            .await
                            .map_err(|_| sqlx::Error::PoolTimedOut)?
                            .map(|_| true)
                    })
                });
                let options = postgres_options(server);
                let pool = pool.connect_lazy_with(options);
                Ok(Self::of_server(Pool::Postgres(pool), settings))
            }
            DatabaseSettings::MariaDb(server) => {
                let mut first = mariadb_connection(settings, server).await?;
                sqlx::raw_sql(MARIADB_SESSION).execute(&mut first).await?;
                first.close().await?;
                let connections = without_presence(server.connections);
                let pool = pool_options(connections, server.connect_timeout);
                let pool = pool.after_connect(|connection, _| {
                    Box::pin(async move {
                        sqlx::raw_sql(MARIADB_SESSION)
                            .execute(connection)
                            .await
                            .map(|_| ())
                    })
                });
                let pool = pool.after_release(|connection, _| {
                    Box::pin(async move { Ok(is_in_order(connection).await) })
                });
                let options = mariadb_options(server);
                let pool = pool.connect_lazy_with(options);
                Ok(Self::of_server(Pool::MariaDb(pool), settings))
            }
        }
    }

    /// Writers can wait for a lock of each other, and keep their connections
    /// meanwhile. So some connections are only for reading.
    fn of_server(pool: Pool, settings: &DatabaseSettings) -> Self {
        let all = pool.connections_for_work();
        Self::new(pool, settings, (all - all / 3).max(1), LONGEST_TURN)
    }

    fn new(
        pool: Pool,
        settings: &DatabaseSettings,
        writers: u32,
        longest_for_writer: Duration,
    ) -> Self {
        let all = pool.most_connections();
        let of_work = pool.connections_for_work();
        let lines = Lines {
            connections: Line::new(of_work, all - of_work, "a connection"),
            writers: Line::new(writers, 0, "the turn to write"),
            longest_for_writer,
            target: settings.to_string().into(),
            away: Arc::default(),
            opening: Arc::new(Semaphore::new(1)),
        };
        Self(pool, lines)
    }

    pub fn system(&self) -> System {
        match self.0 {
            Pool::Sqlite(..) => System::Sqlite,
            Pool::Postgres(_) => System::Postgres,
            Pool::MariaDb(_) => System::MariaDb,
        }
    }

    /// A connection for reading. Whoever changes something takes a transaction,
    /// or a `writer`.
    pub async fn connection(&self) -> Result<Connection, Error> {
        let turn = self.turn(Rank::of_this_work(), false).await?;
        self.plain(turn).await
    }

    /// A connection for changes that do not belong together. Each statement is a
    /// change of its own.
    pub async fn writer(&self) -> Result<Connection, Error> {
        let turn = self.turn(Rank::of_this_work(), true).await?;
        let mut connection = self.plain(turn).await?;
        if Changes::is_request()
            && let Link::Postgres(held) = &mut connection.0
        {
            let limit = format!("SET lock_timeout = '{LOCK_SECONDS}s'");
            sqlx::raw_sql(AssertSqlSafe(limit))
                .execute(held.raw())
                .await?;
        }
        Ok(connection)
    }

    async fn plain(&self, turn: Turn) -> Result<Connection, Error> {
        let link = match &self.0 {
            Pool::Sqlite(pool, _) => Link::Sqlite(Held::Plain(pool.acquire().await?)),
            Pool::Postgres(pool) => Link::Postgres(Held::Plain(self.acquired(pool).await?)),
            Pool::MariaDb(pool) => Link::MariaDb(Held::Plain(self.acquired(pool).await?)),
        };
        Ok(Connection(link, turn))
    }

    /// What the pool of a database server gives, a new connection or one that is free
    /// again. A pool that gets no connection only says that its time is over, so this asks
    /// the server for the reason.
    async fn acquired<DB: sqlx::Database>(
        &self,
        pool: &sqlx::Pool<DB>,
    ) -> Result<PoolConnection<DB>, Error> {
        // Nearly all work of the server waits here at some point. Without the box, the stack
        // of a test with several works in one thread is too small for all these futures.
        let first = Box::pin(free_or_new(pool, &self.1.opening));
        let given = match timeout(pool.options().get_acquire_timeout(), first).await {
            Ok(given) => given,
            Err(_) => Err(sqlx::Error::PoolTimedOut),
        };
        let error = match given {
            Ok(connection) => {
                *self.1.away() = None;
                return Ok(connection);
            }
            Err(sqlx::Error::PoolTimedOut) => refusal::<DB>(&pool.connect_options())
                .await
                .unwrap_or(sqlx::Error::PoolTimedOut),
            Err(error) => error,
        };
        Err(self.1.went_away(&error))
    }

    /// `begin` is for a transaction with its own limits.
    async fn transaction<DB: sqlx::Database>(
        &self,
        pool: &sqlx::Pool<DB>,
        begin: Option<String>,
    ) -> Result<sqlx::Transaction<'static, DB>, Error> {
        let connection = self.acquired(pool).await?;
        let begin = begin.map(|begin| AssertSqlSafe(begin).into_sql_str());
        // The pool begins its transactions with the same function.
        let transaction = sqlx::Transaction::begin(connection, begin).await;
        transaction.map_err(|error| self.1.went_away(&error))
    }

    /// Waits until the current work may take a connection from the pool.
    async fn turn(&self, rank: Rank, is_writer: bool) -> Result<Turn, Error> {
        let turn = self.next_turn(rank, is_writer).await;
        turn.map_err(|error| match self.1.away().clone() {
            Some(reason) => self.1.no_connection(reason),
            None => error,
        })
    }

    /// The turn to write comes first, so nobody waits for it with a connection.
    async fn next_turn(&self, mut rank: Rank, is_writer: bool) -> Result<Turn, Error> {
        let lines = &self.1;
        let mut writer = None;
        if is_writer {
            writer = Some(lines.writers.place(rank, lines.longest_for_writer).await?);
            rank = rank.min(Rank::Writer);
        }
        let connection = lines.connections.place(rank, LONGEST_TURN).await?;
        Rank::rise();
        Ok(Turn {
            _connection: connection,
            _writer: writer,
        })
    }

    /// A connection only for reading. The database itself ends each statement
    /// that runs longer than the limit, also when nobody waits for it anymore.
    /// Then the error is `is_out_of_time`.
    pub async fn reader(&self, limit: Duration) -> Result<Connection, Error> {
        let turn = self.turn(Rank::of_this_work(), false).await?;
        let link = match &self.0 {
            Pool::Sqlite(pool, _) => Link::Sqlite(Held::Limited(pool.acquire().await?, limit)),
            // The setting ends with the transaction.
            Pool::Postgres(pool) => {
                let begin = format!(
                    "BEGIN READ ONLY; SET LOCAL statement_timeout = {}",
                    limit.as_millis()
                );
                let transaction = self.transaction(pool, Some(begin)).await?;
                Link::Postgres(Held::Transaction(transaction))
            }
            Pool::MariaDb(pool) => {
                let connection = self.acquired(pool).await?;
                Link::MariaDb(Held::Limited(connection, limit))
            }
        };
        Ok(Connection(link, turn))
    }

    /// Runs one change that nobody should wait for long. The database itself
    /// gives up after about this time, for example if somebody else has a lock,
    /// and nothing changes then. Returns what `Connection::execute` does.
    pub async fn execute_within(
        &self,
        limit: Duration,
        statement: &impl SqlxBinder,
    ) -> Result<u64, Error> {
        // A server takes 0 for "no limit".
        let limit = limit.max(Duration::from_millis(1));
        let late = |_| sqlx::Error::PoolTimedOut;
        match &self.0 {
            Pool::Sqlite(pool, _) => {
                let writer = timeout(limit, self.1.writers.place(Rank::of_this_work(), limit));
                let _writer = writer.await.map_err(late)??;
                // The time to wait for a lock belongs to a connection. One from
                // the pool would keep it if somebody drops this future.
                let options = SqliteConnectOptions::clone(&pool.connect_options());
                let options = options.busy_timeout(limit);
                let mut connection = SqliteConnection::connect_with(&options).await?;
                let (sql, values) = statement.build_sqlx(SqliteQueryBuilder);
                Changes::start();
                let change = sqlx::query_with(AssertSqlSafe(sql), values);
                let result = change.execute(&mut connection).await;
                settled(result.map(|done| done.rows_affected()).map_err(Error::from))
            }
            Pool::Postgres(pool) => {
                let turn = timeout(limit, self.turn(Rank::of_this_work(), true))
                    .await
                    .map_err(late)??;
                let limit_in_server =
                    format!("BEGIN; SET LOCAL statement_timeout = {}", limit.as_millis());
                let begin = timeout(limit, self.transaction(pool, Some(limit_in_server)));
                let transaction = begin.await.map_err(late)??;
                let transaction = Link::Postgres(Held::Transaction(transaction));
                let mut transaction = Transaction(Connection(transaction, turn));
                let rows = transaction.execute(statement).await?;
                transaction.commit().await?;
                Ok(rows)
            }
            Pool::MariaDb(pool) => {
                let turn = timeout(limit, self.turn(Rank::of_this_work(), true))
                    .await
                    .map_err(late)??;
                let connection = timeout(limit, self.acquired(pool));
                let connection = connection.await.map_err(late)??;
                let connection = Link::MariaDb(Held::Limited(connection, limit));
                Connection(connection, turn).execute(statement).await
            }
        }
    }

    /// The most connections at the same time, without the one for the health
    /// check.
    pub fn most_connections(&self) -> u32 {
        self.0.connections_for_work()
    }

    pub async fn begin(&self) -> Result<Transaction, Error> {
        let turn = self.turn(Rank::of_this_work(), true).await?;
        let link = match &self.0 {
            // SQLite has one writer at a time. A transaction that starts as a
            // reader and writes later fails at once when another writer was
            // faster. One that starts as a writer waits for the writers of
            // other processes.
            Pool::Sqlite(pool, _) => {
                Link::Sqlite(Held::Transaction(pool.begin_with("BEGIN IMMEDIATE").await?))
            }
            Pool::Postgres(pool) => {
                let begin = Changes::is_request()
                    .then(|| format!("BEGIN; SET LOCAL lock_timeout = '{LOCK_SECONDS}s'"));
                Link::Postgres(Held::Transaction(self.transaction(pool, begin).await?))
            }
            Pool::MariaDb(pool) => {
                Link::MariaDb(Held::Transaction(self.transaction(pool, None).await?))
            }
        };
        Ok(Transaction(Connection(link, turn)))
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
        // Much to do is not a failure, so the health check does not wait behind
        // the requests.
        let turn = self.turn(Rank::HealthCheck, false).await?;
        let mut connection = self.plain(turn).await?;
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

/// Whether a connection that comes back can serve the next caller. The pool
/// closes the others.
///
/// `sqlx` 0.9.1 loses count of the answers of MariaDB when somebody drops the
/// future of a statement. It expects one answer to a new statement, but there
/// are two, to `PREPARE` and to `EXECUTE`. If a transaction ends between them,
/// `sqlx` waits for an answer to `ROLLBACK` that it has read already. It has no
/// limit for this, so the pool would lose the place of the connection for good.
/// A dropped `ping` leaves an answer too many, and the next statement would get
/// that one.
async fn is_in_order(connection: &mut MySqlConnection) -> bool {
    let check = sqlx::raw_sql("SELECT 1").fetch_one(connection);
    let answer = match timeout(RETURN_TIMEOUT, check).await {
        Ok(Ok(row)) => row.try_get::<i64, _>(0).ok(),
        _ => None,
    };
    if answer.is_none() {
        tracing::debug!("a connection to MariaDB is out of step, so the pool closes it");
    }
    answer == Some(1)
}

fn sqlite_file_gone(path: &Path, source: Option<io::Error>) -> Error {
    Error::SqliteFileGone {
        path: path.into(),
        source,
    }
}

fn postgres_options(server: &ServerSettings) -> PgConnectOptions {
    let mut options = PgConnectOptions::new_without_pgpass()
        .host(&server.host)
        .port(server.port)
        .database(&server.name)
        .username(&server.user)
        .password(server.password.expose())
        .application_name("depaper");
    if server.is_socket() {
        return options.ssl_mode(PgSslMode::Disable);
    }
    let (mode, authority) = match &server.encryption {
        Encryption::Off => (PgSslMode::Disable, None),
        // `settle_encryption` allows less, and says so in the log.
        Encryption::Preferred | Encryption::Required => (PgSslMode::Require, None),
        Encryption::KnownAuthority(file) => (PgSslMode::VerifyCa, Some(file)),
        Encryption::Verified(file) => (PgSslMode::VerifyFull, file.as_ref()),
    };
    options = options.ssl_mode(mode);
    if let Some(file) = authority {
        options = options.ssl_root_cert(file);
    }
    if let Some(ClientCertificate { certificate, key }) = &server.client_certificate {
        options = options.ssl_client_cert(certificate).ssl_client_key(key);
    }
    options
}

fn mariadb_options(server: &ServerSettings) -> MySqlConnectOptions {
    let (mode, authority) = match &server.encryption {
        Encryption::Off => (MySqlSslMode::Disabled, None),
        Encryption::Preferred | Encryption::Required => (MySqlSslMode::Required, None),
        Encryption::KnownAuthority(file) => (MySqlSslMode::VerifyIdentity, Some(file)),
        Encryption::Verified(file) => (MySqlSslMode::VerifyIdentity, file.as_ref()),
    };
    let mut options = MySqlConnectOptions::new()
        .host(&server.host)
        .port(server.port)
        .database(&server.name)
        .username(&server.user)
        .password(server.password.expose())
        .ssl_mode(mode);
    if let Some(file) = authority {
        options = options.ssl_ca(file);
    }
    if let Some(ClientCertificate { certificate, key }) = &server.client_certificate {
        options = options.ssl_client_cert(certificate).ssl_client_key(key);
    }
    options
}

/// Opens a connection that does not belong to a pool. An older server is refused,
/// before anybody uses a setting that it does not know. The log has no slow statements of it:
/// somebody waits for a lock with it, or reads many rows, and does other work between two.
pub(crate) async fn postgres_connection(
    settings: &DatabaseSettings,
    server: &ServerSettings,
) -> Result<PgConnection, Error> {
    let options = postgres_options(server).disable_statement_logging();
    let first = first_connection::<Postgres>(server, &options).await;
    let mut first = first.map_err(|source| connect_error(settings, source))?;
    let version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(&mut first)
        .await?;
    match supports_postgres(&version) {
        true => Ok(first),
        false => Err(Error::UnsupportedServer {
            found: format!("PostgreSQL {version}"),
        }),
    }
}

/// The same for MariaDB.
pub(crate) async fn mariadb_connection(
    settings: &DatabaseSettings,
    server: &ServerSettings,
) -> Result<MySqlConnection, Error> {
    let options = mariadb_options(server).disable_statement_logging();
    let first = first_connection::<MySql>(server, &options).await;
    let mut first = first.map_err(|source| connect_error(settings, source))?;
    let version: String = sqlx::query_scalar("SELECT VERSION()")
        .fetch_one(&mut first)
        .await?;
    match supports_mariadb(&version) {
        true => Ok(first),
        false => Err(Error::UnsupportedServer { found: version }),
    }
}

async fn first_connection<DB: sqlx::Database>(
    server: &ServerSettings,
    options: &<DB::Connection as sqlx::Connection>::Options,
) -> Result<DB::Connection, sqlx::Error> {
    let connect = DB::Connection::connect_with(options);
    timeout(server.connect_timeout, connect)
        .await
        .unwrap_or_else(|_| Err(sqlx::Error::Io(io::ErrorKind::TimedOut.into())))
}

/// `Encryption::Preferred` leaves the encryption to the server. This function
/// tries it once and returns settings that say the result. All connections use
/// them, so none of them is without encryption unless the log has a warning.
///
/// Every function of this crate that connects calls it. A caller of several
/// functions calls it first, so that all of them use the same result and the
/// warning is in the log once.
pub async fn settle_encryption(
    settings: &DatabaseSettings,
) -> Result<Cow<'_, DatabaseSettings>, Error> {
    let mut settled = settings.clone();
    let (DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server)) = &mut settled
    else {
        return Ok(Cow::Borrowed(settings));
    };
    if server.encryption != Encryption::Preferred || server.is_socket() {
        return Ok(Cow::Borrowed(settings));
    }
    server.encryption = Encryption::Required;
    let system = settings.system();
    let mut result = try_connection(system, server).await;
    // A restart of the server or a problem in the network ends a connection
    // too. Only a second time says something about the encryption.
    if result.as_ref().is_err_and(is_dropped) {
        tokio::time::sleep(PAUSE_AFTER_DROP).await;
        result = try_connection(system, server).await;
    }
    match result {
        Ok(()) => {}
        Err(error) if is_dropped(&error) || is_encryption_failure(&error) => {
            let demand = match system {
                System::Postgres => "sslmode=require",
                _ => "ssl_mode=REQUIRED",
            };
            tracing::warn!(
                "the connection to {settings} is not encrypted: {error}; {demand} in \
                 PAPERLESS_DB_OPTIONS refuses a server without encryption"
            );
            server.encryption = Encryption::Off;
        }
        Err(source) => return Err(connect_error(settings, source)),
    }
    Ok(Cow::Owned(settled))
}

/// Why a database server cannot answer yet, for a start that waits for it. A
/// server that refuses the settings is ready: the next connection says why.
/// This writes nothing to the log, because the caller asks again and again.
pub async fn is_starting(settings: &DatabaseSettings) -> Option<String> {
    let mut settings = settings.clone();
    let system = settings.system();
    let (DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server)) = &mut settings
    else {
        return None;
    };
    let mut result = try_connection(system, server).await;
    if server.encryption == Encryption::Preferred
        && let Err(error) = &result
        && (is_dropped(error) || is_encryption_failure(error))
    {
        server.encryption = Encryption::Off;
        result = try_connection(system, server).await;
    }
    let error = result.err()?;
    let is_starting = match &error {
        // PostgreSQL answers this while it starts and while it repairs its files.
        sqlx::Error::Database(error) => error.code().is_some_and(|code| code == "57P03"),
        error => matches!(error, sqlx::Error::Io(_)) && !is_encryption_failure(error),
    };
    is_starting.then(|| error.to_string())
}

/// A pool that has begun to open a connection does not look at the others any more. On a
/// busy computer the sign-in can take many seconds, so this takes one that is free again.
///
/// Each new connection keeps a place of the pool while it opens, and nobody gets a free one
/// while all places are taken. So there is one `opening` at a time.
async fn free_or_new<DB: sqlx::Database>(
    pool: &sqlx::Pool<DB>,
    opening: &Arc<Semaphore>,
) -> Result<PoolConnection<DB>, sqlx::Error> {
    if let Some(connection) = free_connection(pool).await {
        return Ok(connection);
    }
    let opened = async {
        let place = Arc::clone(opening).acquire_owned().await;
        // The one before has perhaps no use for its connection any more.
        if let Some(connection) = free_connection(pool).await {
            return Ok(connection);
        }
        // It goes on when nobody waits for it any more, and then the pool gets the
        // connection. Otherwise the work for each sign-in would be lost, and the pool
        // would never grow. Only the pool limits this work, so nothing else belongs here.
        let new = pool.acquire();
        let new = tokio::spawn(async move {
            let _place = place;
            new.await
        });
        new.await
            .unwrap_or_else(|error| match error.try_into_panic() {
                Ok(panic) => std::panic::resume_unwind(panic),
                // The program ends.
                Err(_) => Err(sqlx::Error::PoolClosed),
            })
    };
    let free_again = async {
        loop {
            sleep(LOOK_FOR_FREE).await;
            if let Some(connection) = free_connection(pool).await {
                return connection;
            }
        }
    };
    tokio::select! {
        opened = opened => opened,
        connection = free_again => Ok(connection),
    }
}

async fn free_connection<DB: sqlx::Database>(pool: &sqlx::Pool<DB>) -> Option<PoolConnection<DB>> {
    let mut asked = Asked(Some(pool.try_acquire()?));
    asked.0.as_mut()?.ping().await.ok()?;
    asked.0.take()
}

/// A connection that was free, and whose server has not answered yet. A firewall can have
/// forgotten it, and then there will never be an answer.
struct Asked<DB: sqlx::Database>(Option<PoolConnection<DB>>);

impl<DB: sqlx::Database> Drop for Asked<DB> {
    /// A usual connection asks the server once more when it goes back to the pool, and waits
    /// for the answer without a limit. Its place would be lost.
    fn drop(&mut self) {
        if let Some(mut connection) = self.0.take() {
            tokio::spawn(timeout(RETURN_TIMEOUT, connection.return_to_pool()));
        }
    }
}

/// Why the server gives no connection, if that is still so.
async fn refusal<DB: sqlx::Database>(
    options: &<DB::Connection as sqlx::Connection>::Options,
) -> Option<sqlx::Error> {
    let attempt = async { DB::Connection::connect_with(options).await?.close().await };
    let late = |_| Err(sqlx::Error::Io(io::ErrorKind::TimedOut.into()));
    timeout(REFUSAL_TIMEOUT, attempt)
        .await
        .unwrap_or_else(late)
        .err()
}

async fn try_connection(system: System, server: &ServerSettings) -> Result<(), sqlx::Error> {
    if system == System::Postgres {
        let options = postgres_options(server);
        let first = first_connection::<Postgres>(server, &options).await?;
        first.close().await
    } else {
        let options = mariadb_options(server);
        let first = first_connection::<MySql>(server, &options).await?;
        first.close().await
    }
}

fn is_encryption_failure(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Tls(_) => true,
        sqlx::Error::Io(error) => error.kind() == io::ErrorKind::InvalidData,
        _ => false,
    }
}

/// Whether the other side ended the connection without an answer.
fn is_dropped(error: &sqlx::Error) -> bool {
    use io::ErrorKind::{BrokenPipe, ConnectionReset, UnexpectedEof};
    let sqlx::Error::Io(error) = error else {
        return false;
    };
    matches!(error.kind(), BrokenPipe | ConnectionReset | UnexpectedEof)
}

pub(crate) fn connect_error(settings: &DatabaseSettings, source: sqlx::Error) -> Error {
    let target = settings.to_string();
    // The class of the SQL standard for a refused sign-in.
    let refused = |code: &str| code.starts_with("28");
    match source.as_database_error().and_then(|error| error.code()) {
        Some(code) if refused(&code) => Error::SignIn {
            target,
            source: source.into(),
        },
        _ => Error::Connect {
            target,
            source: source.into(),
        },
    }
}

/// The lock of [`Presence`](crate::Presence) has a connection of its own. It is
/// one of those that the settings allow. A pool needs one at least.
fn without_presence(Connections { min, max }: Connections) -> Connections {
    Connections {
        min: min.saturating_sub(1),
        max: max.saturating_sub(1).max(1),
    }
}

fn pool_options<DB: sqlx::Database>(
    connections: Connections,
    connect_timeout: Duration,
) -> PoolOptions<DB> {
    PoolOptions::new()
        .min_connections(connections.min)
        .max_connections(connections.max)
        .acquire_timeout(ACQUIRE_TIMEOUT.max(connect_timeout))
}

/// Renders a statement for the connected system and runs it with a method of
/// `sqlx`. The last argument names a method of the result.
macro_rules! run {
    ($connection:expr, $statement:expr, $query:path, $method:ident $(, $result:ident)?) => {
        match &mut $connection.0 {
            Link::Sqlite(held) => {
                held.start_time().await?;
                let (sql, values) = $statement.build_sqlx(SqliteQueryBuilder);
                $query(AssertSqlSafe(sql), values).$method(held.raw()).await? $(.$result())?
            }
            Link::Postgres(held) => {
                let (sql, values) = $statement.build_sqlx(PostgresQueryBuilder);
                $query(AssertSqlSafe(sql), values).$method(held.raw()).await? $(.$result())?
            }
            Link::MariaDb(held) => {
                let (sql, values) = $statement.build_sqlx(MysqlQueryBuilder);
                let sql = held.limited(sql);
                held.check_size(&sql, &values).await?;
                $query(AssertSqlSafe(sql), values).$method(held.raw()).await? $(.$result())?
            }
        }
    };
}

impl Connection {
    /// Check the space for a later write before a job can make partial changes.
    /// The connection used for the write still checks the actual statement.
    pub async fn check_write_size(&mut self, bytes: usize) -> Result<(), Error> {
        if let Link::MariaDb(held) = &mut self.0 {
            held.check_packet_size(bytes).await?;
        }
        Ok(())
    }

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
        Changes::start();
        let result = self.run_change(statement).await;
        self.noted(result)
    }

    async fn run_change(&mut self, statement: &impl SqlxBinder) -> Result<u64, Error> {
        Ok(run!(
            self,
            statement,
            sqlx::query_with,
            execute,
            rows_affected
        ))
    }

    /// Like `execute`, but release the builder and its copy of the arguments
    /// before the driver packs them into a message or a SQLite row.
    pub async fn execute_owned(&mut self, statement: impl SqlxBinder) -> Result<u64, Error> {
        Changes::start();
        let result = async {
            // Move the statement into the expression that builds the query.
            Ok(run!(
                self,
                { statement },
                sqlx::query_with,
                execute,
                rows_affected
            ))
        }
        .await;
        self.noted(result)
    }

    /// Call this at the start of a transaction that writes many rows in parts.
    ///
    /// PostgreSQL plans a statement again for each of its first runs, and then
    /// keeps one plan for all of the others. A transaction that fills a table
    /// would keep the plan for a small one, and read the whole table for each
    /// part. The setting ends with the transaction. The other systems have no
    /// such plans.
    pub async fn expect_growing_tables(&mut self) -> Result<(), Error> {
        if let Link::Postgres(held) = &mut self.0 {
            sqlx::raw_sql("SET LOCAL plan_cache_mode = force_custom_plan")
                .execute(held.raw())
                .await?;
        }
        Ok(())
    }

    /// A change inside of a transaction is not final before its commit.
    fn noted<T>(&self, result: Result<T, Error>) -> Result<T, Error> {
        let is_final = match &self.0 {
            Link::Sqlite(held) => held.is_final(),
            Link::Postgres(held) => held.is_final(),
            Link::MariaDb(held) => held.is_final(),
        };
        match is_final {
            true => settled(result),
            false => result,
        }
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
        Changes::start();
        let result = self.run_insert(statement).await;
        self.noted(result)
    }

    async fn run_insert(&mut self, statement: &InsertStatement) -> Result<i64, Error> {
        if let Link::MariaDb(held) = &mut self.0 {
            let (sql, values) = statement.build_sqlx(MysqlQueryBuilder);
            let sql = held.limited(sql);
            held.check_size(&sql, &values).await?;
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
        let result = match self.0.0 {
            Link::Sqlite(held) => held.commit().await,
            Link::Postgres(held) => held.commit().await,
            Link::MariaDb(held) => held.commit().await,
        };
        settled(result.map_err(Error::from))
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

    /// If a commit gets no answer, the change can be there. Then nobody may tell
    /// the client that nothing has changed.
    #[tokio::test]
    async fn a_change_is_final_when_its_answer_is_lost() {
        let lost = std::io::Error::from(std::io::ErrorKind::UnexpectedEof);
        for (error, is_final) in [
            (sqlx::Error::Io(lost), true),
            (sqlx::Error::WorkerCrashed, true),
            (sqlx::Error::PoolTimedOut, false),
        ] {
            let work = async {
                Changes::start();
                settled::<()>(Err(error.into())).unwrap_err();
                Changes::are_final()
            };
            assert_eq!(Changes::default().watch(work).await, is_final);
        }
    }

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
