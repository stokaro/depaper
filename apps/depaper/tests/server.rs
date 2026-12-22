//! The program as a container runtime sees it.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod program;

use std::io::Write;
use std::net::TcpStream;
use std::process::Command;

use common::{TestDatabase, ptah_program, random_password, reveals};
use depaper_database::{Database, DatabaseSettings, Password, ServerSettings, SetupLock, System};
use program::{Server, get};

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
