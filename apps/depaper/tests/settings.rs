//! The settings of the program: where they come from, and what the log says.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod program;

use std::net::TcpListener;
use std::path::PathBuf;

use common::{TestDatabase, random_password, reveals};
use depaper_database::System;
use program::{Server, failure, get, program};

/// A port that no program uses at the moment.
fn free_port() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port().to_string()
}

fn file(test: &TestDatabase, name: &str, content: &str) -> PathBuf {
    let path = test.directory.path().join(name);
    std::fs::write(&path, content).unwrap();
    path
}

#[tokio::test]
async fn the_server_does_not_start_without_a_key_of_its_own() {
    let test = TestDatabase::create(System::Sqlite).await;
    let log = failure(program("serve", &test.settings).env_remove("PAPERLESS_SECRET_KEY"));
    assert!(log.contains("PAPERLESS_SECRET_KEY is not set"), "{log}");
    for key in ["", "  ", "change-me"] {
        let log = failure(program("serve", &test.settings).env("PAPERLESS_SECRET_KEY", key));
        assert!(log.contains("PAPERLESS_SECRET_KEY"), "{log}");
    }
}

/// A job that prepares the database does not have to know the key.
#[tokio::test]
async fn migrate_works_without_a_key() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut migrate = program("migrate", &test.settings);
    let status = migrate.env_remove("PAPERLESS_SECRET_KEY").status().unwrap();
    assert!(status.success());
}

#[tokio::test]
async fn every_wrong_value_is_named_in_the_log() {
    let test = TestDatabase::create(System::Sqlite).await;
    let log = failure(
        program("serve", &test.settings)
            .env("PAPERLESS_OCR_DESKEW", "maybe")
            .env("PAPERLESS_OCR_MODE", "always")
            .env("PAPERLESS_PORT", "80000"),
    );
    for text in [
        "PAPERLESS_OCR_DESKEW is \"maybe\", but it must be true, 1, t, y or yes for on, or false, 0, f, n or no for off",
        "PAPERLESS_OCR_MODE is \"always\", but it must be auto, redo, force or off",
        "PAPERLESS_PORT is \"80000\", but it must be a port number",
    ] {
        assert!(log.contains(text), "{log}");
    }
}

#[tokio::test]
async fn the_environment_wins_over_the_configuration_file() {
    let test = TestDatabase::create(System::Sqlite).await;
    let (in_file, in_environment) = (free_port(), free_port());
    let path = file(
        &test,
        "paperless.conf",
        &format!("PAPERLESS_PORT={in_file}\n"),
    );
    let mut serve = program("serve", &test.settings);
    serve.env("PAPERLESS_CONFIGURATION_PATH", path);

    let server = Server::run(serve.env("PAPERLESS_PORT", &in_environment));
    assert_eq!(
        server.wait_for("listening on "),
        format!("127.0.0.1:{in_environment}")
    );
    let server = Server::run(serve.env_remove("PAPERLESS_PORT"));
    assert_eq!(
        server.wait_for("listening on "),
        format!("127.0.0.1:{in_file}")
    );
}

#[tokio::test]
async fn a_secret_file_wins_over_the_variable() {
    let test = TestDatabase::create(System::Sqlite).await;
    let port = free_port();
    let path = file(&test, "port", &format!("{port}\n"));
    let mut serve = program("serve", &test.settings);
    let server = Server::run(serve.env("PAPERLESS_PORT_FILE", path));
    assert_eq!(
        server.wait_for("listening on "),
        format!("127.0.0.1:{port}")
    );
}

#[tokio::test]
async fn a_missing_secret_file_is_named_and_does_not_stop_the_start() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut serve = program("serve", &test.settings);
    serve.env("PAPERLESS_ADMIN_PASSWORD_FILE", "/nonexistent/password");
    let server = Server::run(&mut serve);
    server.wait_for(" WARN depaper: PAPERLESS_ADMIN_PASSWORD_FILE has no effect");
    server.wait_for("listening on ");
}

#[tokio::test]
async fn names_without_an_effect_are_in_the_log() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut serve = program("serve", &test.settings);
    serve
        .env("PAPERLESS_OCR_LANGUGE", "deu")
        .env("PAPERLESS_OCR_LANGUAGE", "deu")
        .env("PAPERLESS_THUMBNAIL_FONT_NAME", "/does/not/exist")
        .env("PAPERLESS_CONSUMER_ENABLE_BARCODES", "true")
        .env("PAPERLESS_TASK_WORKERS", "2")
        .env("PAPERLESS_NLTK_DIR", "/does/not/exist")
        .env("PAPERLESS_REDIS", "redis://broker:6379");
    let server = Server::run(&mut serve);
    let broker = server.wait_for("INFO depaper: Depaper works without a message broker");
    assert!(broker.contains(": PAPERLESS_REDIS;"), "{broker}");
    let not_needed = server.wait_for("INFO depaper: Depaper does not need these settings");
    assert!(not_needed.ends_with(": PAPERLESS_NLTK_DIR"), "{not_needed}");
    let unknown = server.wait_for("WARN depaper: Depaper does not know these settings");
    assert!(unknown.ends_with(": PAPERLESS_OCR_LANGUGE"), "{unknown}");
    let planned =
        server.wait_for("WARN depaper: this version of Depaper does not use these settings yet: ");
    assert_eq!(
        planned,
        "PAPERLESS_CONSUMER_ENABLE_BARCODES, PAPERLESS_TASK_WORKERS"
    );
    let font = server.wait_for("/does/not/exist");
    assert!(font.contains("the font that Depaper has itself"), "{font}");
    server.wait_for("listening on ");
}

#[tokio::test]
async fn an_address_without_a_protocol_stops_the_start() {
    let test = TestDatabase::create(System::Sqlite).await;
    let log = failure(program("serve", &test.settings).env("PAPERLESS_URL", "docs.example.com"));
    assert!(log.contains("PAPERLESS_URL must be an address"), "{log}");
}

#[tokio::test]
async fn the_web_interface_comes_from_the_folder_of_the_setting() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut serve = program("serve", &test.settings);
    serve.env(program::MEDIA, test.directory.path());
    let server = Server::run(&mut serve);
    server.wait_for("WARN depaper: there is no web interface in");
    drop(server);

    let folder = test.directory.path().join("web");
    serve.env("DEPAPER_WEB_DIR", &folder);
    let log = failure(&mut serve);
    assert!(
        log.contains("DEPAPER_WEB_DIR is not a built web interface"),
        "{log}"
    );

    std::fs::create_dir(&folder).unwrap();
    let index = include_str!("../../../web/index.html");
    std::fs::write(folder.join("index.html"), index).unwrap();
    std::fs::write(folder.join("icon.svg"), "<svg/>").unwrap();
    let server = Server::run(&mut serve);
    let address = server.wait_for("listening on ");
    let answer = get(&address, "/icon.svg");
    assert!(answer.ends_with("<svg/>"), "{answer}");
}

on_every_system! {
    async fn no_secret_is_in_the_most_detailed_log(test: TestDatabase) {
        let secret = random_password();
        let quoted = secret.replace('\\', r"\\").replace('"', "\\\"");
        let path = file(&test, "key", &format!("{secret}\n"));
        let mut serve = program("serve", &test.settings);
        serve
            .env("PAPERLESS_DEBUG", "true")
            .env("PAPERLESS_SECRET_KEY_FILE", path)
            // A user can mistake one variable for the other.
            .env("PAPERLESS_ADMIN_PASSWORD_FILE", &secret)
            .env("PAPERLESS_UNKNOWN", &secret)
            .env("PAPERLESS_REDIS", format!("redis://user:{secret}@broker:6379"));
        for name in [
            "DJANGO_SUPERUSER_PASSWORD",
            "PAPERLESS_AI_LLM_API_KEY",
            "PAPERLESS_AI_LLM_EMBEDDING_API_KEY",
            "PAPERLESS_EMAIL_HOST_PASSWORD",
            "PAPERLESS_GMAIL_OAUTH_CLIENT_SECRET",
            "PAPERLESS_OUTLOOK_OAUTH_CLIENT_SECRET",
            "PAPERLESS_READ_CACHE_REDIS_URL",
            "PAPERLESS_REMOTE_OCR_API_KEY",
        ] {
            serve.env(name, &secret);
        }
        for name in ["PAPERLESS_SOCIALACCOUNT_PROVIDERS", "PAPERLESS_AI_LLM_EXTRA_PARAMS"] {
            serve.env(name, format!(r#"{{"secret": "{quoted}"}}"#));
        }
        let mut server = Server::run(&mut serve);
        let (before, address) = server.read_until("listening on ");
        assert!(before.contains(" DEBUG "), "{before}");
        assert!(get(&address, "/healthz").ends_with(r#"{"status":"ok"}"#));
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        let log = before + &server.rest_of_log();
        assert!(!reveals(&log, &secret), "{log}");
        if let Some(password) = common::password_of(&test.settings) {
            assert!(!reveals(&log, password), "{log}");
        }
    }
}

#[tokio::test]
async fn no_secret_is_in_the_message_about_a_wrong_value() {
    let test = TestDatabase::create(System::Sqlite).await;
    let secret = random_password();
    let path = file(&test, "secret", &secret);
    let log = failure(
        program("serve", &test.settings)
            .env("PAPERLESS_DEBUG", "true")
            .env("PAPERLESS_OCR_MODE_FILE", path)
            .env("PAPERLESS_URL", format!("user:{secret}@docs.example.com"))
            .env(
                "PAPERLESS_PROXY_SSL_HEADER",
                format!("[\"{}\"]", &secret[..32]),
            )
            .env(
                "PAPERLESS_SOCIALACCOUNT_PROVIDERS",
                format!("{{\n  \"secret\": {secret}"),
            ),
    );
    for text in [
        "PAPERLESS_OCR_MODE must be auto, redo, force or off",
        "PAPERLESS_URL must be an address",
        "PAPERLESS_PROXY_SSL_HEADER must be a JSON array of two texts",
        "PAPERLESS_SOCIALACCOUNT_PROVIDERS is not valid JSON, the mistake is in line 2 at column ",
    ] {
        assert!(log.contains(text), "{log}");
    }
    assert!(!reveals(&log, &secret), "{log}");
}
