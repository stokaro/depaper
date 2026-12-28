use std::path::PathBuf;

use sea_query::{InsertStatement, SqliteQueryBuilder};
use sea_query_sqlx::SqlxBinder;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteSynchronous};
use sqlx::{AssertSqlSafe, Connection as _, SqliteConnection};

use crate::connection::connect_error;
use crate::{DatabaseSettings, Error};

/// A new SQLite file with tables of another program. One process fills it, and then reads
/// it with a [`Snapshot`](crate::Snapshot). After a crash, it is worth nothing.
pub struct Scratch {
    settings: DatabaseSettings,
    link: SqliteConnection,
}

impl Scratch {
    /// `tables` has the statements that make the tables. It must not contain data. The file
    /// must not exist, and the caller deletes it.
    pub async fn create(file: PathBuf, tables: String) -> Result<Self, Error> {
        let options = SqliteConnectOptions::new()
            .filename(&file)
            .create_if_missing(true)
            // Nobody needs the file after a failure, so nothing has to be safe.
            .journal_mode(SqliteJournalMode::Off)
            .synchronous(SqliteSynchronous::Off)
            // The import checks the references itself, and names the record.
            .foreign_keys(false);
        let settings = DatabaseSettings::sqlite(file);
        let link = SqliteConnection::connect_with(&options).await;
        let mut link = link.map_err(|source| connect_error(&settings, source))?;
        let tables = AssertSqlSafe(format!("{tables}; BEGIN"));
        sqlx::raw_sql(tables).execute(&mut link).await?;
        Ok(Self { settings, link })
    }

    pub async fn insert(&mut self, rows: &InsertStatement) -> Result<(), Error> {
        let (sql, values) = rows.build_sqlx(SqliteQueryBuilder);
        let query = sqlx::query_with(AssertSqlSafe(sql), values);
        query.execute(&mut self.link).await?;
        Ok(())
    }

    /// Where a [`Snapshot`](crate::Snapshot) finds the rows.
    pub async fn finish(mut self) -> Result<DatabaseSettings, Error> {
        sqlx::raw_sql("COMMIT").execute(&mut self.link).await?;
        self.link.close().await?;
        Ok(self.settings)
    }
}
