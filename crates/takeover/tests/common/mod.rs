//! An installation of paperless-ngx v3.6.3 for each test. tests/reference
//! explains where the data comes from.

#![allow(dead_code, reason = "not every test file needs everything")]

#[path = "../../../database/tests/common/mod.rs"]
mod database;
#[path = "../../../core/tests/common/log.rs"]
mod log;

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use depaper_database::{Database, DatabaseSettings, Snapshot, System};
use depaper_takeover::{Error, Places, check, prepare};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode};
use sqlx::{
    AssertSqlSafe, ConnectOptions, Connection, MySqlConnection, PgConnection, SqliteConnection,
};

#[allow(unused_imports, reason = "not every test file needs all")]
pub use database::{
    TestDatabase, check_lengths, check_path_keys, layout, ptah, ptah_program, random_password,
    reveals, run_ptah,
};
#[allow(unused_imports, reason = "not every test file needs it")]
pub use log::Log;

pub const POSTGRES: &str = include_str!("../data/postgres.sql");
pub const SQLITE: &str = include_str!("../data/sqlite.sql");
pub const MARIADB: &str = include_str!("../data/mariadb.sql");

/// The originals of all documents and versions in the old databases.
pub const ORIGINALS: [&str; 10] = [
    "1999/A text.txt",
    "2024/Kontoauszug März 2024.pdf",
    "2024/Kontoauszug März 2024_v2.pdf",
    "2024/Kontoauszug März 2024_v3.pdf",
    "2024/Kontoauszug März 2024_v4.pdf",
    "2024/Kontoauszug März_01.pdf",
    "2026/In the trash.txt",
    "2026/Invoice 1.txt",
    "archive/none/Picture.png",
    "archive/Äcme & Söhne/by workflow.txt",
];

/// Runs a test on every system of old installations.
#[macro_export]
macro_rules! on_every_old_system {
    ($($(#[$attribute:meta])* async fn $name:ident($installation:ident: Installation) $body:block)*) => {$(
        $(#[$attribute])*
        mod $name {
            use super::*;

            async fn test($installation: Installation) $body

            #[tokio::test]
            async fn sqlite() {
                test(Installation::old(depaper_database::System::Sqlite).await).await;
            }

            #[tokio::test]
            #[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
            async fn postgres() {
                test(Installation::old(depaper_database::System::Postgres).await).await;
            }

            #[tokio::test]
            #[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
            async fn mariadb() {
                test(Installation::old(depaper_database::System::MariaDb).await).await;
            }
        }
    )*};
}

pub struct Installation {
    pub test: TestDatabase,
    pub places: Places,
}

impl Installation {
    /// Directories and a database without anything in them.
    pub async fn empty(system: System) -> Self {
        Self::with(TestDatabase::create(system).await)
    }

    pub fn with(test: TestDatabase) -> Self {
        let directory = test.directory.path();
        let places = Places {
            database: test.settings.clone(),
            data_directory: directory.into(),
            media_directory: directory.join("media"),
            news: vec!["the server can do more".into()],
        };
        std::fs::create_dir_all(places.media_directory.join("documents/originals")).unwrap();
        Self { test, places }
    }

    /// The installation that the reference left.
    pub async fn old(system: System) -> Self {
        let installation = Self::empty(system).await;
        installation.add_old_database().await;
        installation
    }

    /// The originals are only files with the right names.
    pub async fn add_old_database(&self) {
        for name in ORIGINALS {
            let path = self.original(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, name).unwrap();
        }
        self.run_old(match self.places.database.system() {
            System::Sqlite => SQLITE,
            System::Postgres => POSTGRES,
            System::MariaDb => MARIADB,
        })
        .await;
    }

    pub fn original(&self, name: &str) -> PathBuf {
        let originals = self.places.media_directory.join("documents/originals");
        originals.join(name)
    }

    pub fn old_file(&self) -> PathBuf {
        self.places.data_directory.join("db.sqlite3")
    }

    /// A text for a statement. A backslash is special in a MariaDB text.
    pub fn quoted(&self, text: &str) -> String {
        let text = text.replace('\'', "''");
        match self.places.database.system() {
            System::MariaDb => format!("'{}'", text.replace('\\', r"\\")),
            System::Sqlite | System::Postgres => format!("'{text}'"),
        }
    }

    /// Runs SQL in the old database, as the user of the old installation.
    pub async fn run_old(&self, sql: &str) {
        match &self.places.database {
            DatabaseSettings::Sqlite { .. } => {
                let mut connection = open_sqlite(&self.old_file()).await;
                sqlx::raw_sql(AssertSqlSafe(sql))
                    .execute(&mut connection)
                    .await
                    .unwrap();
                connection.close().await.unwrap();
            }
            DatabaseSettings::Postgres(server) => {
                let options = sqlx::postgres::PgConnectOptions::new_without_pgpass()
                    .host(&server.host)
                    .port(server.port)
                    .database(&server.name)
                    .username(&server.user)
                    .password(server.password.expose())
                    .disable_statement_logging();
                let mut connection = PgConnection::connect_with(&options).await.unwrap();
                sqlx::raw_sql(AssertSqlSafe(sql))
                    .execute(&mut connection)
                    .await
                    .unwrap();
                connection.close().await.unwrap();
            }
            DatabaseSettings::MariaDb(server) => {
                let options = sqlx::mysql::MySqlConnectOptions::new()
                    .host(&server.host)
                    .port(server.port)
                    .database(&server.name)
                    .username(&server.user)
                    .password(server.password.expose())
                    .disable_statement_logging();
                let mut connection = MySqlConnection::connect_with(&options).await.unwrap();
                // The statements of the tests have the quotes and the types of the
                // other systems.
                let sql = sql.replace(" AS TEXT)", " AS CHAR)");
                // The old data can have references to nothing, see
                // `drop_foreign_keys`.
                let sql = format!(
                    "SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES'), \
                     foreign_key_checks = 0; {sql}"
                );
                sqlx::raw_sql(AssertSqlSafe(sql))
                    .execute(&mut connection)
                    .await
                    .unwrap();
                connection.close().await.unwrap();
            }
        }
    }

    /// A database of paperless-ngx on SQLite can have rows that refer to nothing.
    /// PostgreSQL prevents them, unless its rules are gone. On MariaDB, each
    /// connection of `run_old` turns them off.
    pub async fn drop_foreign_keys(&self) {
        if self.places.database.system() != System::Postgres {
            return;
        }
        self.run_old(
            "DO $$ DECLARE rule RECORD; BEGIN FOR rule IN SELECT conrelid::regclass AS name, \
             conname FROM pg_constraint WHERE contype = 'f' LOOP EXECUTE format( \
             'ALTER TABLE %s DROP CONSTRAINT %I', rule.name, rule.conname); END LOOP; END $$",
        )
        .await;
    }

    pub async fn start(&self) -> Result<Database, Error> {
        let prepared = prepare(&self.places, &ptah().await, "1.0.0").await?;
        let database = prepared.database;
        check_path_keys(&database).await;
        check_lengths(&database).await;
        Ok(database)
    }

    /// Starts, and expects a message with all of the texts.
    ///
    /// The container asks `check` before it changes the owner of a file. So if
    /// the message says that nothing has changed, `check` must say the same.
    pub async fn start_fails(&self, texts: &[&str]) {
        let files = self.files_with_data();
        let check = check(&self.places).await.map_err(|error| error.to_string());
        assert_eq!(self.files_with_data(), files);
        let Err(error) = self.start().await else {
            panic!("the start did not fail");
        };
        let error = error.to_string();
        if error.contains("Depaper has changed nothing") {
            assert_eq!(check, Err(error.clone()));
        }
        for text in texts {
            assert!(error.contains(text), "\"{text}\" is not in: {error}");
        }
    }

    /// SQLite adds two files to a database that it reads.
    fn files_with_data(&self) -> BTreeSet<OsString> {
        let entries = fs::read_dir(&self.places.data_directory).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name());
        let is_from_sqlite = |name: &OsString| {
            let name = name.to_string_lossy();
            name.ends_with("-wal") || name.ends_with("-shm")
        };
        names.filter(|name| !is_from_sqlite(name)).collect()
    }

    /// Every row of a query in the tables of Depaper, with | between columns.
    pub async fn rows(&self, columns: &str, rest: &str) -> Vec<String> {
        self.read(&self.places.database, columns, rest).await
    }

    pub async fn old_rows(&self, columns: &str, rest: &str) -> Vec<String> {
        let settings = match &self.places.database {
            DatabaseSettings::Sqlite { .. } => DatabaseSettings::sqlite(self.old_file()),
            server => server.clone(),
        };
        self.read(&settings, columns, rest).await
    }

    async fn read(&self, settings: &DatabaseSettings, columns: &str, rest: &str) -> Vec<String> {
        let system = self.places.database.system();
        let columns: Vec<_> = columns
            .split(", ")
            .map(|column| match system {
                // Truth values are numbers on the other systems.
                System::Postgres => format!(
                    "COALESCE(CASE CAST({column} AS TEXT) WHEN 'true' THEN '1' \
                     WHEN 'false' THEN '0' ELSE CAST({column} AS TEXT) END, '-')"
                ),
                System::Sqlite => format!("COALESCE(CAST({column} AS TEXT), '-')"),
                System::MariaDb => {
                    let column = column.replace('"', "`");
                    format!("COALESCE(CAST({column} AS CHAR), '-')")
                }
            })
            .collect();
        let sql = match system {
            System::MariaDb => format!("SELECT CONCAT({}) FROM {rest}", columns.join(", '|', ")),
            _ => format!("SELECT {} FROM {rest}", columns.join(" || '|' || ")),
        };
        let mut snapshot = Snapshot::open(settings).await.unwrap();
        let rows: Vec<(String,)> = snapshot.all(sql).await.unwrap();
        rows.into_iter().map(|(row,)| row).collect()
    }

    /// All tables of Depaper with all their rows, apart from the row about the
    /// installation and its migrations.
    pub async fn content(&self) -> Vec<String> {
        let mut content = Vec::new();
        for (table, columns) in self.tables(&self.places.database).await {
            if table.starts_with("depaper_")
                && !table.starts_with("depaper_installation")
                && !table.starts_with("depaper_schema_migrations")
            {
                let mut rows = self.rows(&columns, &table).await;
                rows.sort();
                content.extend(rows.into_iter().map(|row| format!("{table}: {row}")));
            }
        }
        content
    }

    /// All old tables with all their rows.
    pub async fn old_content(&self) -> Vec<String> {
        let settings = match &self.places.database {
            DatabaseSettings::Sqlite { .. } => DatabaseSettings::sqlite(self.old_file()),
            server => server.clone(),
        };
        let mut content = Vec::new();
        for (table, columns) in self.tables(&settings).await {
            if !table.starts_with("depaper_") && !table.starts_with("sqlite_") {
                content.push(format!("{table} {columns}"));
                let mut rows = self.old_rows(&columns, &table).await;
                rows.sort();
                content.extend(rows.into_iter().map(|row| format!("{table}: {row}")));
            }
        }
        content
    }

    /// The last number that the counter of a table of Depaper gave.
    pub async fn last_number(&self, table: &str) -> i64 {
        let rows = match self.places.database.system() {
            System::Sqlite => {
                let rest = format!("sqlite_sequence WHERE name = '{table}'");
                self.rows("seq", &rest).await
            }
            System::MariaDb => {
                let rest = format!(
                    "information_schema.tables WHERE table_schema = DATABASE() \
                     AND table_name = '{table}'"
                );
                self.rows("auto_increment - 1", &rest).await
            }
            System::Postgres => {
                let counter = format!("pg_get_serial_sequence('{table}', 'id')::regclass");
                self.rows(
                    "last",
                    &format!("pg_sequence_last_value({counter}) AS last"),
                )
                .await
            }
        };
        rows.first().map_or(0, |last| last.parse().unwrap_or(0))
    }

    /// No table gives a number again that one of its rows has.
    pub async fn check_counters(&self) {
        let rest = match self.places.database.system() {
            System::Sqlite => {
                "sqlite_master WHERE sql LIKE '%AUTOINCREMENT%' AND name LIKE 'depaper_%'"
            }
            System::MariaDb => {
                "(SELECT table_name AS name FROM information_schema.tables \
                 WHERE table_schema = DATABASE() AND auto_increment IS NOT NULL \
                 AND table_name LIKE 'depaper_%') AS tables"
            }
            System::Postgres => {
                "(SELECT table_name AS name FROM information_schema.columns \
                 WHERE column_name = 'id' AND column_default LIKE 'nextval%' \
                 AND table_name LIKE 'depaper_%') AS tables"
            }
        };
        let tables = self.rows("name", rest).await;
        assert!(tables.len() > 20, "{tables:?}");
        for table in tables {
            let highest = self.rows("max(id)", &table).await;
            let highest = highest[0].parse().unwrap_or(0);
            assert!(self.last_number(&table).await >= highest, "{table}");
        }
    }

    pub async fn tables(&self, settings: &DatabaseSettings) -> Vec<(String, String)> {
        if let DatabaseSettings::Sqlite { file, .. } = settings
            && !file.exists()
        {
            return Vec::new();
        }
        let mut columns = Snapshot::open(settings)
            .await
            .unwrap()
            .columns()
            .await
            .unwrap();
        columns.sort();
        let mut tables: Vec<(String, String)> = Vec::new();
        for (table, column) in columns {
            let column = match settings.system() {
                System::MariaDb => format!("`{column}`"),
                _ => format!("\"{column}\""),
            };
            match tables.last_mut() {
                Some((last, columns)) if *last == table => {
                    columns.push_str(", ");
                    columns.push_str(&column);
                }
                _ => tables.push((table, column)),
            }
        }
        tables
    }
}

/// The reference uses the write-ahead log, and one of its tables calls a
/// function that SQLite does not have.
pub async fn open_sqlite(file: &Path) -> SqliteConnection {
    let options = SqliteConnectOptions::new()
        .filename(file)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(false)
        .with_regexp()
        .disable_statement_logging();
    SqliteConnection::connect_with(&options).await.unwrap()
}

pub fn sorted(mut rows: Vec<String>) -> Vec<String> {
    rows.sort();
    rows
}
