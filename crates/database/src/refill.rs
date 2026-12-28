//! What a process needs to fill the tables of Depaper from another source.

use sea_query::{Alias, Expr, ExprTrait, Query};
use sqlx::AssertSqlSafe;

use crate::connection::Link;
use crate::{Connection, Error};

/// The tables that do not belong to the content: the row about the
/// installation, and the records of the migrations.
const KEPT: [&str; 2] = ["depaper_installation", "depaper_schema_migrations"];

impl Connection {
    /// Deletes all rows of all tables of Depaper, except the row about the
    /// installation. The tables of other programs stay as they are.
    pub async fn empty_all_tables(&mut self) -> Result<(), Error> {
        let sql = match self.0 {
            Link::Sqlite(_) => "SELECT name FROM sqlite_master WHERE type = 'table'",
            Link::Postgres(_) => {
                "SELECT table_name::text FROM information_schema.tables \
                 WHERE table_schema = current_schema() AND table_type = 'BASE TABLE'"
            }
            Link::MariaDb(_) => {
                "SELECT table_name FROM information_schema.tables \
                 WHERE table_schema = DATABASE() AND table_type = 'BASE TABLE'"
            }
        };
        let tables: Vec<String> = match &mut self.0 {
            Link::Sqlite(held) => sqlx::query_scalar(sql).fetch_all(held.raw()).await?,
            Link::Postgres(held) => sqlx::query_scalar(sql).fetch_all(held.raw()).await?,
            Link::MariaDb(held) => sqlx::query_scalar(sql).fetch_all(held.raw()).await?,
        };
        let tables = tables.iter().filter(|table| {
            table.starts_with("depaper_") && !KEPT.iter().any(|kept| table.starts_with(kept))
        });
        // The tables refer to each other, so no order of single statements
        // works without a setting.
        match &mut self.0 {
            Link::Sqlite(held) => {
                let mut sql = "PRAGMA defer_foreign_keys = ON;".to_owned();
                sql.extend(tables.map(|table| format!("DELETE FROM \"{table}\";")));
                sqlx::raw_sql(AssertSqlSafe(sql))
                    .execute(held.raw())
                    .await?;
            }
            Link::Postgres(held) => {
                let tables: Vec<_> = tables.map(|table| format!("\"{table}\"")).collect();
                let sql = format!("TRUNCATE {}", tables.join(", "));
                sqlx::raw_sql(AssertSqlSafe(sql))
                    .execute(held.raw())
                    .await?;
            }
            Link::MariaDb(held) => {
                let mut sql = "SET SESSION foreign_key_checks = 0;".to_owned();
                sql.extend(tables.map(|table| format!("DELETE FROM `{table}`;")));
                sql.push_str("SET SESSION foreign_key_checks = 1");
                sqlx::raw_sql(AssertSqlSafe(sql))
                    .execute(held.raw())
                    .await?;
            }
        }
        Ok(())
    }

    /// The database gives the next row of the table a number above `last`.
    /// `last` must not be lower than the numbers in the table.
    ///
    /// On MariaDB this ends a transaction, so call it outside of one.
    pub async fn raise_counter(&mut self, table: &'static str, last: i64) -> Result<(), Error> {
        if last < 1 {
            return Ok(());
        }
        match &mut self.0 {
            Link::Sqlite(held) => {
                for sql in [
                    "INSERT INTO sqlite_sequence (name, seq) SELECT $1, 0 \
                     WHERE NOT EXISTS (SELECT 1 FROM sqlite_sequence WHERE name = $1)",
                    "UPDATE sqlite_sequence SET seq = MAX(seq, $2) WHERE name = $1",
                ] {
                    sqlx::query(sql)
                        .bind(table)
                        .bind(last)
                        .execute(held.raw())
                        .await?;
                }
            }
            Link::Postgres(held) => {
                sqlx::query("SELECT setval(pg_get_serial_sequence($1, 'id'), $2)")
                    .bind(table)
                    .bind(last)
                    .execute(held.raw())
                    .await?;
            }
            Link::MariaDb(held) => {
                let sql = format!("ALTER TABLE `{table}` AUTO_INCREMENT = {}", last + 1);
                sqlx::raw_sql(AssertSqlSafe(sql))
                    .execute(held.raw())
                    .await?;
            }
        }
        Ok(())
    }

    /// The same inside of a transaction that has added rows with their numbers, and in a table
    /// that had rows before. The counter never gets lower.
    pub async fn keep_counter_above(
        &mut self,
        table: &'static str,
        last: i64,
    ) -> Result<(), Error> {
        // SQLite and MariaDB have raised their counters with the first row of a higher number.
        if let Link::Postgres(held) = &mut self.0
            && last > 0
        {
            sqlx::query(
                "SELECT setval(name, GREATEST($2, COALESCE(pg_sequence_last_value(name), 0))) \
                 FROM (SELECT pg_get_serial_sequence($1, 'id')::regclass AS name) AS counter",
            )
            .bind(table)
            .bind(last)
            .execute(held.raw())
            .await?;
        }
        Ok(())
    }

    /// The next document gets a number above `last`. A document has no counter
    /// of the database, because its first file has the same number.
    pub async fn raise_document_counter(&mut self, last: i64) -> Result<(), Error> {
        let statement = Query::update()
            .table(Alias::new("depaper_installation"))
            .value(Alias::new("last_document_id"), last)
            .and_where(Expr::col(Alias::new("last_document_id")).lt(last))
            .take();
        self.execute(&statement).await?;
        Ok(())
    }
}
