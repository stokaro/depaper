//! Creates one database for each test, on each supported system.

mod password;

use std::path::PathBuf;
use std::process::Command;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{
    ClientCertificate, Database, DatabaseSettings, Error, Password, PathColumn, Ptah,
    ServerSettings, SetupLock, System, migrate, path_key, register, settle_encryption,
};
use sqlx::{AssertSqlSafe, Connection, MySqlConnection, PgConnection, SqliteConnection};
use tempfile::TempDir;
use uuid::Uuid;

#[allow(unused_imports, reason = "not every test file needs both")]
pub use password::{random_password, reveals};

/// Runs a test on every supported system. The servers come from
/// dev/compose.yaml, so only the test for SQLite runs without preparation.
#[macro_export]
macro_rules! on_every_system {
    ($($(#[$attribute:meta])* async fn $name:ident($database:ident: TestDatabase) $body:block)*) => {$(
        mod $name {
            use super::*;

            async fn test($database: TestDatabase) $body

            #[tokio::test]
            async fn sqlite() {
                test(TestDatabase::create(depaper_database::System::Sqlite).await).await;
            }

            #[tokio::test]
            #[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
            async fn postgres() {
                test(TestDatabase::create(depaper_database::System::Postgres).await).await;
            }

            #[tokio::test]
            #[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
            async fn mariadb() {
                test(TestDatabase::create(depaper_database::System::MariaDb).await).await;
            }
        }
    )*};
}

/// Each path has its key. A wrong one makes a name free that a document has.
/// The result is the number of rows.
#[allow(dead_code, reason = "not every test file needs it")]
pub async fn check_path_keys(database: &Database) -> usize {
    let [original, archive] = PathColumn::ALL;
    let columns = [
        original.name(),
        original.key(),
        archive.name(),
        archive.key(),
    ];
    let rows = Query::select()
        .columns(columns.map(Alias::new))
        .from(Alias::new("depaper_document_files"))
        .take();
    type Row = (Option<String>, Option<i64>, Option<String>, Option<i64>);
    let mut connection = database.connection().await.unwrap();
    let rows: Vec<Row> = connection.fetch_all(&rows).await.unwrap();
    for (original, original_key, archive, archive_key) in &rows {
        for (path, key) in [(original, original_key), (archive, archive_key)] {
            let expected = path.as_deref().map_or(0, path_key);
            assert_eq!(*key, Some(expected), "{path:?}");
        }
    }
    rows.len()
}

/// No text has a wrong length, because it would stay in the statistics for ever.
/// The result is the number of files without a length: an older version has written
/// them, and the server has not counted their texts yet.
#[allow(dead_code, reason = "not every test file needs it")]
pub async fn check_lengths(database: &Database) -> usize {
    let file = |name| Expr::col((Alias::new("depaper_document_files"), Alias::new(name)));
    let text = |name| Expr::col((Alias::new("depaper_document_texts"), Alias::new(name)));
    let rows = Query::select()
        .exprs([file("id"), file("character_count"), text("content")])
        .from(Alias::new("depaper_document_files"))
        .left_join(
            Alias::new("depaper_document_texts"),
            text("file_id").eq(file("id")),
        )
        .take();
    let mut connection = database.connection().await.unwrap();
    let rows: Vec<(i64, Option<i64>, Option<String>)> = connection.fetch_all(&rows).await.unwrap();
    for (id, length, content) in &rows {
        let expected = content.as_deref().unwrap_or_default().chars().count();
        if length.is_some() {
            assert_eq!(*length, i64::try_from(expected).ok(), "file {id}");
        }
    }
    rows.iter()
        .filter(|(_, length, _)| length.is_none())
        .count()
}

/// Creates the tables, or brings them to the newest state, as a server does it
/// without an old database.
#[allow(dead_code, reason = "not every test file needs it")]
pub async fn prepare(
    settings: &DatabaseSettings,
    ptah: &Ptah,
    version: &str,
) -> Result<Database, Error> {
    let settings = settle_encryption(settings).await?;
    let mut lock = SetupLock::acquire(&settings).await?;
    let database = migrate(&settings, ptah).await?;
    lock.check().await?;
    register(&mut database.connection().await?, version).await?;
    Ok(database)
}

/// An empty database. The user has the rights that the usual container images
/// give, and on PostgreSQL only the right to create tables.
pub struct TestDatabase {
    pub settings: DatabaseSettings,
    #[allow(dead_code, reason = "it keeps the SQLite file until the test ends")]
    pub directory: TempDir,
}

impl TestDatabase {
    pub async fn create(system: System) -> Self {
        let directory = tempfile::tempdir().unwrap();
        // The name starts with a letter, and a test run can be told apart.
        let name = format!("depaper_test_{}", Uuid::new_v4().simple());
        let settings = match system {
            System::Sqlite => DatabaseSettings::sqlite(directory.path().join("depaper.sqlite3")),
            System::Postgres => {
                let server = server("DEPAPER_TEST_POSTGRES", "127.0.0.1:55432", &name);
                postgres(
                    "postgres",
                    &server,
                    &[
                        format!(
                            "CREATE ROLE {name} LOGIN PASSWORD '{}'",
                            server.password.expose().replace('\'', "''")
                        ),
                        format!("CREATE DATABASE {name}"),
                    ],
                )
                .await;
                postgres(
                    &name,
                    &server,
                    &[format!("GRANT ALL ON SCHEMA public TO {name}")],
                )
                .await;
                DatabaseSettings::Postgres(server)
            }
            System::MariaDb => {
                let server = server("DEPAPER_TEST_MARIADB", "127.0.0.1:53306", &name);
                mariadb(
                    &server,
                    &[
                        format!("CREATE DATABASE {name}"),
                        format!(
                            "CREATE USER {name} IDENTIFIED BY '{}'",
                            // A backslash is special in a MariaDB text.
                            server
                                .password
                                .expose()
                                .replace('\\', r"\\")
                                .replace('\'', "''")
                        ),
                        format!("GRANT ALL ON {name}.* TO {name}"),
                    ],
                )
                .await;
                DatabaseSettings::MariaDb(server)
            }
        };
        Self {
            settings,
            directory,
        }
    }

    /// A database with the tables of `tests/model`.
    #[allow(dead_code, reason = "not every test file needs the model")]
    pub async fn with_model(&self) -> Database {
        let database = Database::connect(&self.settings).await.unwrap();
        ptah()
            .await
            .migrate(
                &self.settings,
                &layout("tests/model", self.settings.system()),
            )
            .await
            .unwrap();
        database
    }
}

impl TestDatabase {
    /// Runs SQL that is not part of the access layer.
    #[allow(dead_code, reason = "not every test file needs it")]
    pub async fn run_sql(&self, statement: &str) {
        let statements = [statement.to_owned()];
        match &self.settings {
            DatabaseSettings::Sqlite { file, .. } => {
                // A change that a test has canceled can still go on. The program
                // waits as long for it.
                let options = sqlx::sqlite::SqliteConnectOptions::new()
                    .filename(file)
                    .busy_timeout(DatabaseSettings::SQLITE_TIMEOUT);
                let mut connection = SqliteConnection::connect_with(&options).await.unwrap();
                sqlx::raw_sql(AssertSqlSafe(statement))
                    .execute(&mut connection)
                    .await
                    .unwrap();
            }
            DatabaseSettings::Postgres(server) => postgres(&server.name, server, &statements).await,
            DatabaseSettings::MariaDb(server) => {
                let statement = format!("USE {}; {statement}", server.name);
                mariadb(server, &[statement]).await;
            }
        }
    }
}

impl TestDatabase {
    /// The server ends all connections, also those with an open transaction.
    /// SQLite has no server.
    #[allow(dead_code, reason = "not every test file needs it")]
    pub async fn end_connections(&self) {
        let statement = match &self.settings {
            DatabaseSettings::Sqlite { .. } => return,
            DatabaseSettings::Postgres(_) => {
                "SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
                 WHERE datname = current_database() AND pid <> pg_backend_pid()"
            }
            DatabaseSettings::MariaDb(server) => &format!("KILL CONNECTION USER {}", server.name),
        };
        self.run_sql(statement).await;
    }
}

/// Removes what `create` added to the server, also after a failed test.
impl Drop for TestDatabase {
    fn drop(&mut self) {
        // The data folder of a program with SQLite is this one.
        depaper_test_records::keep_log_files(self.directory.path());
        let settings = self.settings.clone();
        let removal = async move {
            match &settings {
                DatabaseSettings::Sqlite { .. } => {}
                DatabaseSettings::Postgres(server) => {
                    let name = &server.name;
                    let statements = [
                        format!("DROP DATABASE {name} WITH (FORCE)"),
                        format!("DROP ROLE {name}"),
                    ];
                    postgres("postgres", server, &statements).await;
                }
                DatabaseSettings::MariaDb(server) => {
                    let name = &server.name;
                    // A connection with an open transaction would block the
                    // removal of its tables.
                    let statements = [
                        format!("KILL USER {name}"),
                        format!("DROP DATABASE {name}"),
                        format!("DROP USER {name}"),
                    ];
                    mariadb(server, &statements).await;
                }
            }
        };
        // The runtime of the test cannot wait for a future here.
        let removed = std::thread::spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(removal);
        });
        assert!(
            removed.join().is_ok() || std::thread::panicking(),
            "a test database remains"
        );
    }
}

#[allow(dead_code, reason = "not every test file needs it")]
pub fn password_of(settings: &DatabaseSettings) -> Option<&str> {
    match settings {
        DatabaseSettings::Sqlite { .. } => None,
        DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server) => {
            Some(server.password.expose())
        }
    }
}

fn server(variable: &str, default: &str, name: &str) -> ServerSettings {
    let address = std::env::var(variable).unwrap_or_else(|_| default.into());
    let (host, port) = address.rsplit_once(':').unwrap();
    let password = Password::new(random_password());
    ServerSettings::new(host, port.parse().unwrap(), name, name, password)
}

/// What a server demands from the user of a test database.
#[allow(dead_code, reason = "not every test file needs it")]
#[derive(Clone, Copy)]
pub enum Demand {
    Encryption,
    ClientCertificate,
}

/// The certificates that the container of a server made, see
/// dev/compose.yaml.
#[allow(dead_code, reason = "not every test file needs it")]
pub struct Certificates {
    pub authority: PathBuf,
    /// The server has no certificate from this one.
    pub other_authority: PathBuf,
    pub client: ClientCertificate,
    /// For a server with the name `localhost`. It is from the right authority,
    /// but its time is over.
    pub expired: ClientCertificate,
}

#[allow(dead_code, reason = "not every test file needs them")]
impl TestDatabase {
    pub fn server(&self) -> &ServerSettings {
        match &self.settings {
            DatabaseSettings::Sqlite { .. } => panic!("SQLite has no server"),
            DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server) => server,
        }
    }

    /// The same database with changed settings.
    pub fn with_server(&self, change: impl FnOnce(&mut ServerSettings)) -> DatabaseSettings {
        let mut settings = self.settings.clone();
        match &mut settings {
            DatabaseSettings::Sqlite { .. } => panic!("SQLite has no server"),
            DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server) => {
                change(server);
            }
        }
        settings
    }

    pub async fn demand(&self, demand: Demand) {
        let user = &self.server().user;
        self.run_sql(&match (self.settings.system(), demand) {
            (System::MariaDb, Demand::Encryption) => format!("ALTER USER {user} REQUIRE SSL"),
            (System::MariaDb, Demand::ClientCertificate) => {
                format!("ALTER USER {user} REQUIRE X509")
            }
            (_, Demand::Encryption) => format!("GRANT depaper_encryption TO {user}"),
            (_, Demand::ClientCertificate) => format!("GRANT depaper_certificate TO {user}"),
        })
        .await;
    }

    /// Copies the certificates from the server into the directory of the test.
    pub async fn certificates(&self) -> Certificates {
        Certificates {
            authority: self.certificate("authority.crt").await,
            other_authority: self.certificate("other-authority.crt").await,
            client: self.certificate_and_key("client").await,
            expired: self.certificate_and_key("expired").await,
        }
    }

    async fn certificate_and_key(&self, name: &str) -> ClientCertificate {
        ClientCertificate {
            certificate: self.certificate(&format!("{name}.crt")).await,
            key: self.certificate(&format!("{name}.key")).await,
        }
    }

    async fn certificate(&self, name: &str) -> PathBuf {
        let server = self.server();
        let content: Vec<u8> = if self.settings.system() == System::Postgres {
            let mut connection = PgConnection::connect(&postgres_url("postgres", server))
                .await
                .unwrap();
            sqlx::query_scalar("SELECT pg_read_binary_file('/certificates/' || $1)")
                .bind(name)
                .fetch_one(&mut connection)
                .await
                .unwrap()
        } else {
            let mut connection = MySqlConnection::connect(&mariadb_url(server))
                .await
                .unwrap();
            sqlx::query_scalar("SELECT LOAD_FILE(CONCAT('/certificates/', ?))")
                .bind(name)
                .fetch_one(&mut connection)
                .await
                .unwrap()
        };
        let path = self.directory.path().join(name);
        std::fs::write(&path, content).unwrap();
        path
    }
}

fn postgres_url(database: &str, server: &ServerSettings) -> String {
    format!(
        "postgres://postgres:depaper@{}:{}/{database}",
        server.host, server.port
    )
}

fn mariadb_url(server: &ServerSettings) -> String {
    format!("mysql://root:depaper@{}:{}", server.host, server.port)
}

async fn postgres(database: &str, server: &ServerSettings, statements: &[String]) {
    let mut connection = PgConnection::connect(&postgres_url(database, server))
        .await
        .unwrap();
    for statement in statements {
        sqlx::raw_sql(AssertSqlSafe(statement.as_str()))
            .execute(&mut connection)
            .await
            .unwrap();
    }
}

async fn mariadb(server: &ServerSettings, statements: &[String]) {
    let mut connection = MySqlConnection::connect(&mariadb_url(server))
        .await
        .unwrap();
    for statement in statements {
        sqlx::raw_sql(AssertSqlSafe(statement.as_str()))
            .execute(&mut connection)
            .await
            .unwrap();
    }
}

/// The program that `cargo xtask check` installs.
pub fn ptah_program() -> PathBuf {
    std::env::current_dir()
        .unwrap()
        .join("../../target/ptah/ptah")
}

pub async fn ptah() -> Ptah {
    Ptah::find(Some(ptah_program())).await.unwrap()
}

/// The migration files of a layout for one system.
pub fn layout(directory: &str, system: System) -> PathBuf {
    let system = match system {
        System::Sqlite => "sqlite",
        System::Postgres => "postgres",
        System::MariaDb => "mariadb",
    };
    std::env::current_dir()
        .unwrap()
        .join(directory)
        .join(system)
}

/// Runs Ptah like a developer does, and returns its output.
#[allow(dead_code, reason = "not every test file needs it")]
pub fn run_ptah(settings: Option<&DatabaseSettings>, arguments: &[&str]) -> std::process::Output {
    let mut command = Command::new(ptah_program());
    command.args(arguments);
    if let Some(settings) = settings {
        command.env("PTAH_DB_URL", ptah_url(settings));
    }
    command.output().unwrap()
}

fn ptah_url(settings: &DatabaseSettings) -> String {
    match settings {
        DatabaseSettings::Sqlite { file, .. } => format!("sqlite:file:{}", file.display()),
        DatabaseSettings::Postgres(server) => {
            format!(
                "postgres://postgres:depaper@{}:{}/{}",
                server.host, server.port, server.name
            )
        }
        DatabaseSettings::MariaDb(server) => {
            format!(
                "mariadb://root:depaper@{}:{}/{}",
                server.host, server.port, server.name
            )
        }
    }
}
