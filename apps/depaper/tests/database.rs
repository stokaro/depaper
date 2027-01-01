//! The connection of the program to a database server.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod program;

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::{Demand, TestDatabase, random_password, reveals};
use depaper_database::{Database, DatabaseSettings, Password, System, Trouble, installation};
use program::{OwnPort, Server, failure, get, program};
use tokio::io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{JoinHandle, JoinSet};

const OPTIONS: &str = "PAPERLESS_DB_OPTIONS";

/// Runs a test on both servers.
macro_rules! on_every_server {
    ($(async fn $name:ident($database:ident: TestDatabase) $body:block)*) => {$(
        mod $name {
            use super::*;

            async fn test($database: TestDatabase) $body

            #[tokio::test(flavor = "multi_thread")]
            #[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
            async fn postgres() {
                test(TestDatabase::create(System::Postgres).await).await;
            }

            #[tokio::test(flavor = "multi_thread")]
            #[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
            async fn mariadb() {
                test(TestDatabase::create(System::MariaDb).await).await;
            }
        }
    )*};
}

/// Stands between the program and the database server. It counts connections
/// and can end them all, as a restart of the server does.
struct Relay {
    port: OwnPort,
    target: Target,
    counts: Arc<Counts>,
    task: JoinHandle<()>,
}

/// The database server, and what the relay changes.
#[derive(Clone)]
struct Target {
    address: String,
    /// The program sees a server without encryption.
    hides_encryption_of: Option<System>,
}

#[derive(Default)]
struct Counts {
    open: AtomicUsize,
    most: AtomicUsize,
}

impl Relay {
    async fn start(test: &TestDatabase) -> Self {
        Self::start_with(test, None).await
    }

    async fn start_with(test: &TestDatabase, hides_encryption_of: Option<System>) -> Self {
        let server = test.server();
        let target = Target {
            address: format!("{}:{}", server.host, server.port),
            hides_encryption_of,
        };
        let counts = Arc::default();
        let port = OwnPort::new();
        let task = Self::listen(&port, &target, &counts).await;
        Self {
            port,
            target,
            counts,
            task,
        }
    }

    async fn listen(port: &OwnPort, target: &Target, counts: &Arc<Counts>) -> JoinHandle<()> {
        let address = ("127.0.0.1", port.number);
        let listener = TcpListener::bind(address).await.unwrap();
        let (target, counts) = (target.clone(), Arc::clone(counts));
        tokio::spawn(async move {
            // The end of this set ends all connections.
            let mut connections = JoinSet::new();
            loop {
                let (client, _) = listener.accept().await.unwrap();
                connections.spawn(relay(client, target.clone(), Counted::new(&counts)));
            }
        })
    }

    /// Ends all connections, and accepts no new ones.
    async fn stop(&mut self) {
        self.task.abort();
        let _ = (&mut self.task).await;
        self.port.wait_until_free().await;
    }

    async fn restart(&mut self) {
        if !self.task.is_finished() {
            self.stop().await;
        }
        self.task = Self::listen(&self.port, &self.target, &self.counts).await;
    }

    /// Counts from now on, without the connections of the start. One of them
    /// holds the lock for the preparation. It is closed when the server
    /// listens, but the other side needs a moment to notice that.
    async fn count_from_now(&self) {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let open = self.counts.open.load(Ordering::SeqCst);
        self.counts.most.store(open, Ordering::SeqCst);
    }

    /// The settings of the test, with the relay as the server.
    fn settings(&self, test: &TestDatabase) -> DatabaseSettings {
        test.with_server(|server| {
            server.host = "127.0.0.1".into();
            server.port = self.port.number;
        })
    }
}

async fn relay(mut client: TcpStream, target: Target, _counted: Counted) {
    // With a slow server, a pool wants more connections.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut server = TcpStream::connect(target.address).await.unwrap();
    // Otherwise many small messages wait 40 milliseconds each for the other
    // side, and a start with all migrations takes half a minute.
    client.set_nodelay(true).unwrap();
    server.set_nodelay(true).unwrap();
    let hidden = match target.hides_encryption_of {
        Some(System::Postgres) => refuse_encryption(&mut client).await,
        Some(_) => remove_encryption_from_greeting(&mut client, &mut server).await,
        None => Ok(()),
    };
    if hidden.is_err() {
        return;
    }
    // An abrupt end is as good as a clean one.
    let _ = copy_bidirectional(&mut client, &mut server).await;
}

/// A client of PostgreSQL asks for encryption first.
async fn refuse_encryption(client: &mut TcpStream) -> std::io::Result<()> {
    const WISH: [u8; 8] = [0, 0, 0, 8, 4, 210, 22, 47];
    let mut start = [0; 8];
    if client.peek(&mut start).await? == start.len() && start == WISH {
        client.read_exact(&mut start).await?;
        client.write_all(b"N").await?;
    }
    Ok(())
}

/// The first packet of MariaDB says what the server can do.
async fn remove_encryption_from_greeting(
    client: &mut TcpStream,
    server: &mut TcpStream,
) -> std::io::Result<()> {
    let mut header = [0; 4];
    server.read_exact(&mut header).await?;
    let mut greeting = vec![0; usize::from(header[0])];
    server.read_exact(&mut greeting).await?;
    // The text of the version, the number of the connection and a part of a
    // random value are before the abilities.
    let version_end = greeting.iter().position(|byte| *byte == 0).unwrap();
    greeting[version_end + 4 + 8 + 1 + 2] &= !0x08;
    client.write_all(&header).await?;
    client.write_all(&greeting).await
}

struct Counted(Arc<Counts>);

impl Counted {
    fn new(counts: &Arc<Counts>) -> Self {
        let open = counts.open.fetch_add(1, Ordering::SeqCst) + 1;
        counts.most.fetch_max(open, Ordering::SeqCst);
        Self(Arc::clone(counts))
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::SeqCst);
    }
}

fn assert_healthy(address: &str) {
    let answer = get(address, "/healthz");
    assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
}

/// The most connections at one moment while 20 requests come at once.
async fn connections_for_20_requests(test: &TestDatabase, max: Option<usize>) -> usize {
    let relay = Relay::start(test).await;
    let mut serve = program("serve", &relay.settings(test));
    if let Some(max) = max {
        serve.env(OPTIONS, format!("pool.max_size={max}"));
    }
    let server = Server::run(&mut serve);
    let address = server.wait_for("listening on ");
    relay.count_from_now().await;
    std::thread::scope(|scope| {
        for _ in 0..20 {
            scope.spawn(|| assert_healthy(&address));
        }
    });
    relay.counts.most.load(Ordering::SeqCst)
}

on_every_server! {
    async fn the_pool_has_the_size_of_the_settings(test: TestDatabase) {
        // The queue of the background work holds its lock with a connection of
        // its own, so a server needs two.
        for max in [1, 2, 3] {
            let most = connections_for_20_requests(&test, Some(max)).await;
            assert!(most <= max.max(2), "{most} connections, but the settings allow {max}");
        }
        // The requests take more connections when they can have them.
        assert!(connections_for_20_requests(&test, None).await > 2);
    }

    async fn a_request_after_a_restart_of_the_database_succeeds(test: TestDatabase) {
        let mut relay = Relay::start(&test).await;
        let server = Server::start("serve", &relay.settings(&test));
        let address = server.wait_for("listening on ");
        assert_healthy(&address);
        relay.restart().await;
        assert_healthy(&address);
    }

    // A person must not take this for a server with too much to do.
    async fn requests_and_the_log_name_a_database_that_is_away(test: TestDatabase) {
        let mut relay = Relay::start(&test).await;
        let mut server = Server::start("serve", &relay.settings(&test));
        let address = server.wait_for("listening on ");
        relay.stop().await;
        std::thread::scope(|scope| {
            // The first ones wait ten seconds for a connection. The others still
            // wait in the line after 20 seconds, and must read the same.
            for _ in 0..30 {
                scope.spawn(|| {
                    let page = get(&address, "/accounts/login/");
                    assert!(page.starts_with("HTTP/1.1 503 "), "{page}");
                    assert!(page.contains("The server cannot reach its database"), "{page}");
                });
            }
        });
        relay.restart().await;
        let page = get(&address, "/accounts/login/");
        assert!(page.starts_with("HTTP/1.1 200 "), "{page}");

        server.process.kill().unwrap();
        let log = server.rest_of_log();
        let reason = "the status 503 because of the database: \"there is no connection to the ";
        let lines: Vec<_> = log.lines().filter(|line| line.contains(reason)).collect();
        assert_eq!(lines.len(), 1, "{log}");
        assert!(lines[0].contains("Connection refused"), "{log}");
    }

    async fn a_wrong_password_is_reported_without_the_password(test: TestDatabase) {
        let password = random_password();
        let settings = test.with_server(|server| server.password = Password::new(&password));
        let log = failure(program("serve", &settings).env("PAPERLESS_DEBUG", "true"));
        assert!(log.contains("the database server refused the sign-in to the "), "{log}");
        assert!(!reveals(&log, &password), "{log}");
    }

    async fn a_long_name_from_a_secret_file_is_in_no_message(test: TestDatabase) {
        // Somebody has named the file of a key in the wrong variable, and the
        // server cuts the name in its message.
        let half = random_password();
        let key = half[..32].repeat(2);
        let file = test.directory.path().join("key");
        std::fs::write(&file, &key).unwrap();
        for name in ["PAPERLESS_DBNAME", "PAPERLESS_DBUSER"] {
            let mut check = program("check", &test.settings);
            check.env("PAPERLESS_DEBUG", "true");
            let log = failure(check.env_remove(name).env(format!("{name}_FILE"), &file));
            assert!(log.contains(&format!("[content of {name}_FILE]")), "{log}");
            assert!(!log.contains(&key[..32]), "{name}: {log}");
        }
    }

    async fn the_options_can_demand_a_server_with_a_known_certificate(test: TestDatabase) {
        test.demand(Demand::Encryption).await;
        let files = test.certificates().await;
        let settings = test.with_server(|server| server.host = "localhost".into());
        let options = |authority: &Path| {
            let authority = authority.display();
            match test.settings.system() {
                System::MariaDb => format!("ssl_mode=VERIFY_IDENTITY,ssl.ca={authority}"),
                _ => format!("sslmode=verify-full,sslrootcert={authority}"),
            }
        };
        let mut serve = program("serve", &settings);
        let server = Server::run(serve.env(OPTIONS, options(&files.authority)));
        assert_healthy(&server.wait_for("listening on "));
        let log = failure(serve.env(OPTIONS, options(&files.other_authority)));
        assert!(log.contains("invalid peer certificate"), "{log}");
    }

    async fn a_connection_without_encryption_is_in_the_log(test: TestDatabase) {
        let system = test.settings.system();
        let warnings = |migrate: &mut Command| {
            let mut migrate = Server::run(migrate);
            let status = migrate.wait_for_end();
            let log = migrate.rest_of_log();
            assert!(status.success(), "{log}");
            log.matches(" is not encrypted: ").count()
        };
        assert_eq!(warnings(&mut program("migrate", &test.settings)), 0);

        // The lock, the pool and Ptah connect, but one warning is enough.
        let relay = Relay::start_with(&test, Some(system)).await;
        let mut migrate = program("migrate", &relay.settings(&test));
        assert_eq!(warnings(&mut migrate), 1);

        let (off, demand) = match system {
            System::MariaDb => ("ssl_mode=DISABLED", "ssl_mode=REQUIRED"),
            _ => ("sslmode=disable", "sslmode=require"),
        };
        assert_eq!(warnings(migrate.env(OPTIONS, off)), 0);
        let log = failure(migrate.env(OPTIONS, demand));
        assert!(log.contains("does not support TLS"), "{log}");
    }

    async fn an_option_wins_over_an_older_variable(test: TestDatabase) {
        test.demand(Demand::Encryption).await;
        let (off, option) = match test.settings.system() {
            System::MariaDb => ("DISABLED", "ssl_mode=REQUIRED"),
            _ => ("disable", "sslmode=require"),
        };
        let mut serve = program("serve", &test.settings);
        let log = failure(serve.env("PAPERLESS_DBSSLMODE", off));
        assert!(log.contains("refused the sign-in"), "{log}");
        // The user can only sign in with encryption.
        let server = Server::run(serve.env(OPTIONS, option));
        server.wait_for("WARN depaper: PAPERLESS_DBSSLMODE has no effect");
        assert_healthy(&server.wait_for("listening on "));
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_host_and_a_password_are_enough_for_postgresql() {
    let test = TestDatabase::create(System::Postgres).await;
    let mut serve = program("serve", &test.settings);
    let server = Server::run(serve.env_remove("PAPERLESS_DBENGINE"));
    assert_healthy(&server.wait_for("listening on "));
    let database = Database::connect(&test.settings).await.unwrap();
    assert!(installation(&database).await.unwrap().is_some());
}

async fn the_older_variables_can_demand_a_known_server_and_show_a_certificate(
    system: System,
    mode: &str,
) {
    let test = TestDatabase::create(system).await;
    test.demand(Demand::ClientCertificate).await;
    let files = test.certificates().await;
    let settings = test.with_server(|server| server.host = "localhost".into());
    let mut serve = program("serve", &settings);
    serve
        .env("PAPERLESS_DBSSLMODE", mode)
        .env("PAPERLESS_DBSSLROOTCERT", &files.authority)
        .env("PAPERLESS_DBSSLCERT", &files.client.certificate)
        .env("PAPERLESS_DBSSLKEY", &files.client.key);
    let server = Server::run(&mut serve);
    let (log, address) = server.read_until("listening on ");
    assert_healthy(&address);
    for name in ["MODE", "ROOTCERT", "CERT", "KEY"] {
        let warning = format!(" WARN depaper: PAPERLESS_DBSSL{name} is deprecated");
        assert_eq!(log.matches(&warning).count(), 1, "{log}");
    }
    let log = failure(serve.env("PAPERLESS_DBSSLROOTCERT", &files.other_authority));
    assert!(log.contains("invalid peer certificate"), "{log}");
    serve.env("PAPERLESS_DBSSLROOTCERT", &files.authority);
    let log = failure(serve.env_remove("PAPERLESS_DBSSLKEY"));
    assert!(log.contains("needs two files, set both"), "{log}");
    let log = failure(serve.env_remove("PAPERLESS_DBSSLCERT"));
    assert!(log.contains("refused the sign-in"), "{log}");
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn the_older_variables_can_demand_a_known_postgresql_and_show_a_certificate() {
    let system = System::Postgres;
    the_older_variables_can_demand_a_known_server_and_show_a_certificate(system, "verify-full")
        .await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn the_older_variables_can_demand_a_known_mariadb_and_show_a_certificate() {
    let system = System::MariaDb;
    the_older_variables_can_demand_a_known_server_and_show_a_certificate(system, "VERIFY_IDENTITY")
        .await;
}

/// Otherwise everybody who waits in a crowd reads that the database is away,
/// until the next start.
async fn a_crowd_has_its_own_reason_when_the_database_is_back(system: System) {
    let test = TestDatabase::create(system).await;
    let mut relay = Relay::start(&test).await;
    let database = Database::connect(&relay.settings(&test)).await.unwrap();
    let trouble = async || database.connection().await.err().unwrap().trouble();
    relay.stop().await;
    // Nobody has to wait for the limits.
    tokio::time::pause();
    assert_eq!(trouble().await, Some(Trouble::Away));
    tokio::time::resume();
    relay.restart().await;
    let mut in_use = Vec::new();
    for _ in 0..database.most_connections() {
        in_use.push(database.connection().await.unwrap());
    }
    tokio::time::pause();
    assert_eq!(trouble().await, Some(Trouble::Crowd));
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_crowd_has_its_own_reason_when_the_database_is_back_on_postgres() {
    a_crowd_has_its_own_reason_when_the_database_is_back(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_crowd_has_its_own_reason_when_the_database_is_back_on_mariadb() {
    a_crowd_has_its_own_reason_when_the_database_is_back(System::MariaDb).await;
}
