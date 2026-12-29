use futures_util::TryStreamExt;
use futures_util::stream::BoxStream;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{
    AssertSqlSafe, ConnectOptions as _, Connection as _, MySqlConnection, PgConnection,
    SqliteConnection,
};

use crate::connection::{
    connect_error, mariadb_connection, postgres_connection, settle_encryption,
};
use crate::{DatabaseSettings, Error, Record, System};

/// One consistent state of a database, only for reading. Changes that others
/// make later are not in it. The takeover reads the old tables with it.
pub struct Snapshot(Link);

enum Link {
    Sqlite(SqliteConnection),
    Postgres(PgConnection),
    MariaDb(MySqlConnection),
}

impl Snapshot {
    /// A missing SQLite file is an error and not created.
    pub async fn open(settings: &DatabaseSettings) -> Result<Self, Error> {
        let settings = &*settle_encryption(settings).await?;
        Ok(Self(match settings {
            DatabaseSettings::Sqlite { file, timeout } => {
                let options = SqliteConnectOptions::new()
                    .filename(file)
                    .read_only(true)
                    // A row of a manifest can hold a complete book. Let the
                    // SQLite worker read only one ahead of the exporter.
                    .row_buffer_size(1)
                    .busy_timeout(*timeout)
                    // The time of a statement has the work of the caller in it, so it would
                    // look slow.
                    .disable_statement_logging();
                let first = SqliteConnection::connect_with(&options).await;
                let mut connection = first.map_err(|source| connect_error(settings, source))?;
                // The first query reads the head of the file.
                let query = sqlx::raw_sql("BEGIN; SELECT count(*) FROM sqlite_schema");
                let result = query.execute(&mut connection).await;
                result.map_err(|source| Error::Damaged {
                    path: file.clone(),
                    source: source.into(),
                })?;
                Link::Sqlite(connection)
            }
            // The caller can need hours between two rows, and a server can
            // have a limit for that.
            DatabaseSettings::Postgres(server) => {
                let mut connection = postgres_connection(settings, server).await?;
                sqlx::raw_sql(
                    "SET statement_timeout = 0; SET idle_in_transaction_session_timeout = 0; \
                     BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY",
                )
                .execute(&mut connection)
                .await?;
                Link::Postgres(connection)
            }
            DatabaseSettings::MariaDb(server) => {
                let mut connection = mariadb_connection(settings, server).await?;
                // A server can have another level for all its connections, and
                // then each statement would see a new state. With this
                // collation, texts are the same only if all characters are.
                sqlx::raw_sql(
                    "SET SESSION wait_timeout = 31536000, net_write_timeout = 31536000, \
                     max_statement_time = 0, idle_transaction_timeout = 0, \
                     idle_readonly_transaction_timeout = 0; \
                     SET NAMES utf8mb4 COLLATE utf8mb4_nopad_bin; \
                     SET SESSION TRANSACTION ISOLATION LEVEL REPEATABLE READ; \
                     START TRANSACTION WITH CONSISTENT SNAPSHOT, READ ONLY",
                )
                .execute(&mut connection)
                .await?;
                Link::MariaDb(connection)
            }
        }))
    }

    pub fn system(&self) -> System {
        match self.0 {
            Link::Sqlite(_) => System::Sqlite,
            Link::Postgres(_) => System::Postgres,
            Link::MariaDb(_) => System::MariaDb,
        }
    }

    /// The rows of a query, one after the other, so that a large table does
    /// not have to fit into the memory. `sql` must not contain data. A `CAST` can
    /// have the types `BIGINT` and `TEXT` on every system.
    pub fn rows<T: Record + 'static>(&mut self, sql: String) -> BoxStream<'_, Result<T, Error>> {
        let sql = match self.system() {
            System::Sqlite | System::Postgres => sql,
            System::MariaDb => {
                let sql = sql.replace(" AS BIGINT)", " AS SIGNED)");
                sql.replace(" AS TEXT)", " AS CHAR)")
            }
        };
        let query = AssertSqlSafe(sql);
        match &mut self.0 {
            Link::Sqlite(link) => Box::pin(sqlx::query_as(query).fetch(link).err_into()),
            Link::Postgres(link) => Box::pin(sqlx::query_as(query).fetch(link).err_into()),
            Link::MariaDb(link) => Box::pin(sqlx::query_as(query).fetch(link).err_into()),
        }
    }

    pub async fn all<T: Record + 'static>(&mut self, sql: String) -> Result<Vec<T>, Error> {
        self.rows(sql).try_collect().await
    }

    /// The tables that a statement without a schema name finds, and their
    /// columns.
    pub async fn columns(&mut self) -> Result<Vec<(String, String)>, Error> {
        let sql = match self.system() {
            System::Sqlite => {
                "SELECT tables.name, columns.name FROM sqlite_master AS tables \
                 JOIN pragma_table_xinfo(tables.name) AS columns WHERE tables.type = 'table'"
            }
            System::Postgres => {
                "SELECT table_name::text, column_name::text FROM information_schema.columns \
                 WHERE table_schema = ANY (current_schemas(false))"
            }
            System::MariaDb => {
                "SELECT table_name, column_name FROM information_schema.columns \
                 WHERE table_schema = DATABASE()"
            }
        };
        self.all(sql.into()).await
    }
}
