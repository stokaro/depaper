//! The program as a container runtime sees it.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, ChildStderr, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use common::{TestDatabase, ptah_program, random_password, reveals};
use depaper_database::{Database, DatabaseSettings, Password, ServerSettings, SetupLock, System};

/// A running program. It ends with the test.
struct Server {
    process: Child,
    log: BufReader<ChildStderr>,
}

impl Server {
    fn start(command: &str, settings: &DatabaseSettings) -> Self {
        let mut program = Command::new(env!("CARGO_BIN_EXE_depaper"));
        program
            .arg(command)
            .env_clear()
            .env("DEPAPER_PTAH", ptah_program())
            .env("PAPERLESS_BIND_ADDR", "127.0.0.1")
            .env("PAPERLESS_PORT", "0");
        let server = match settings {
            DatabaseSettings::Sqlite { file } => {
                program.env("PAPERLESS_DATA_DIR", file.parent().unwrap());
                None
            }
            DatabaseSettings::Postgres(server) => Some(("postgresql", server)),
            DatabaseSettings::MariaDb(server) => Some(("mariadb", server)),
        };
        if let Some((engine, server)) = server {
            program
                .env("PAPERLESS_DBENGINE", engine)
                .env("PAPERLESS_DBHOST", &server.host)
                .env("PAPERLESS_DBPORT", server.port.to_string())
                .env("PAPERLESS_DBNAME", &server.name)
                .env("PAPERLESS_DBUSER", &server.user)
                .env("PAPERLESS_DBPASS", server.password.expose());
        }
        let mut process = program.stderr(Stdio::piped()).spawn().unwrap();
        let log = BufReader::new(process.stderr.take().unwrap());
        Self { process, log }
    }

    /// Reads the log until a line contains the text, and returns the rest of
    /// this line.
    fn wait_for(&mut self, text: &str) -> String {
        let mut read = String::new();
        loop {
            let mut line = String::new();
            assert_ne!(
                self.log.read_line(&mut line).unwrap(),
                0,
                "no \"{text}\" in:\n{read}"
            );
            if let Some((_, rest)) = line.split_once(text) {
                return rest.trim().to_owned();
            }
            read += &line;
        }
    }

    fn signal(&self, name: &str) {
        let status = Command::new("kill")
            .args([name, &self.process.id().to_string()])
            .status()
            .unwrap();
        assert!(status.success());
    }

    /// Docker kills a container ten seconds after the signal.
    fn wait_for_end(&mut self) -> ExitStatus {
        let start = Instant::now();
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                return status;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "the program still runs"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn rest_of_log(&mut self) -> String {
        let mut log = String::new();
        self.log.read_to_string(&mut log).unwrap();
        log
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn get(address: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

on_every_system! {
    async fn the_server_becomes_healthy_and_stops_cleanly(test: TestDatabase) {
        for signal in ["-TERM", "-INT"] {
            let mut server = Server::start("serve", &test.settings);
            let address = server.wait_for("listening on ");
            let answer = get(&address, "/healthz");
            assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
            assert!(answer.ends_with(r#"{"status":"ok"}"#), "{answer}");
            server.signal(signal);
            assert!(server.wait_for_end().success());
        }
    }
}

#[tokio::test]
async fn a_signal_during_the_preparation_ends_the_server() {
    let test = TestDatabase::create(System::Sqlite).await;
    let _held = SetupLock::acquire(&test.settings).await.unwrap();
    let mut server = Server::start("serve", &test.settings);
    server.wait_for("waiting for another Depaper process");
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

/// Scripts take the exit code 0 as a prepared database.
#[tokio::test]
async fn migrate_fails_when_a_signal_ends_it_before_the_database_is_ready() {
    let test = TestDatabase::create(System::Sqlite).await;
    let _held = SetupLock::acquire(&test.settings).await.unwrap();
    let mut server = Server::start("migrate", &test.settings);
    server.wait_for("waiting for another Depaper process");
    server.signal("-TERM");
    assert_eq!(server.wait_for_end().code(), Some(1));
    let log = server.rest_of_log();
    assert!(log.contains("before the database was ready"), "{log}");
}

#[tokio::test]
async fn an_open_connection_does_not_stop_the_server_from_ending() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut server = Server::start("serve", &test.settings);
    let address = server.wait_for("listening on ");
    let mut half_a_request = TcpStream::connect(&address).unwrap();
    half_a_request
        .write_all(b"POST /healthz HTTP/1.1\r\nContent-Length: 100\r\n")
        .unwrap();
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

#[tokio::test]
async fn migrate_prepares_the_database_and_exits() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut server = Server::start("migrate", &test.settings);
    assert!(server.wait_for_end().success());
    let database = Database::connect(&test.settings).await.unwrap();
    assert!(
        depaper_database::installation(&database)
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn the_data_directory_can_be_relative() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir(directory.path().join("data")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_depaper"))
        .arg("migrate")
        .env_clear()
        .env("DEPAPER_PTAH", ptah_program())
        .env("PAPERLESS_DATA_DIR", "data")
        .current_dir(directory.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn a_database_that_does_not_answer_is_named_without_its_password() {
    let password = random_password();
    let settings = ServerSettings {
        host: "127.0.0.1".into(),
        port: 1,
        name: "depaper".into(),
        user: "depaper".into(),
        password: Password::new(&password),
    };
    let mut server = Server::start("serve", &DatabaseSettings::Postgres(settings));
    assert_eq!(server.wait_for_end().code(), Some(1));
    let log = server.rest_of_log();
    assert!(
        log.contains("127.0.0.1:1") && log.contains("refused"),
        "{log}"
    );
    assert!(!reveals(&log, &password), "{log}");
}
