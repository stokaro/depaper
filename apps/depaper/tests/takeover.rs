//! The program on an existing installation of paperless-ngx v3.6.3.

#[path = "../../../crates/takeover/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "program/mod.rs"]
mod started;

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use common::{Installation, ptah_program, random_password};
use depaper_database::{DatabaseSettings, System};
use ring::pbkdf2;
use serde_json::Value;
use started::{Server, basic, get_with};

fn program(old: &Installation, arguments: &[&str]) -> Command {
    let places = &old.places;
    let mut program = Command::new(env!("CARGO_BIN_EXE_depaper"));
    program
        .args(arguments)
        .env_clear()
        .env("DEPAPER_PTAH", ptah_program())
        .env("PAPERLESS_DATA_DIR", &places.data_directory)
        .env("PAPERLESS_MEDIA_ROOT", &places.media_directory);
    if let DatabaseSettings::Postgres(server) = &places.database {
        program
            .env("PAPERLESS_DBHOST", &server.host)
            .env("PAPERLESS_DBPORT", server.port.to_string())
            .env("PAPERLESS_DBNAME", &server.name)
            .env("PAPERLESS_DBUSER", &server.user)
            .env("PAPERLESS_DBPASS", server.password.expose());
    }
    program
}

fn log(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

on_both_systems! {
    async fn a_killed_takeover_ends_with_the_next_start(old: Installation) {
        let before = old.old_content().await;
        let output = program(&old, &["migrate"]).output().unwrap();
        let text = log(&output);
        assert!(output.status.success(), "{text}");
        assert!(text.contains("documents 7,") && text.contains("notes 3,"), "{text}");
        let complete = old.content().await;

        // The first run also applied the migrations, so a second one is measured.
        let begin_again = "UPDATE depaper_installation SET takeover = 'started'";
        old.test.run_sql(begin_again).await;
        let start = Instant::now();
        assert!(program(&old, &["migrate"]).output().unwrap().status.success());
        let mut whole = start.elapsed();

        let mut killed = 0;
        for step in 1..=12 {
            old.test.run_sql(begin_again).await;
            let start = Instant::now();
            let mut process = program(&old, &["migrate"]).stderr(Stdio::null()).spawn().unwrap();
            let status = loop {
                if let Some(status) = process.try_wait().unwrap() {
                    break status;
                }
                if start.elapsed() > whole * step / 13 {
                    process.kill().unwrap();
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            };
            if status.success() {
                // The computer has less to do now.
                whole = start.elapsed();
            } else {
                killed += 1;
            }
        }
        assert!(killed > 3, "{killed}");
        // The last kill can leave the mark of the beginning.
        let output = program(&old, &["migrate"]).output().unwrap();
        assert!(output.status.success(), "{}", log(&output));
        assert!(old.content().await == complete, "the result is another one");
        assert!(old.old_content().await == before, "the old tables have changed");
    }
}

#[tokio::test]
async fn the_commands_decide_between_two_archives() {
    let old = Installation::empty(System::Sqlite).await;
    let run = |arguments: &[&str]| {
        let output = program(&old, arguments).output().unwrap();
        (output.status.success(), log(&output))
    };
    assert!(run(&["migrate"]).0);
    old.add_old_database().await;
    let (started, text) = run(&["migrate"]);
    assert!(
        !started && text.contains("depaper old-database ignore"),
        "{text}"
    );

    let (done, text) = run(&["old-database", "take-over"]);
    assert!(!done && text.contains("--delete-depaper-data"), "{text}");
    assert!(run(&["old-database", "ignore"]).0);
    assert!(run(&["migrate"]).0);
    assert_eq!(old.content().await, [""; 0]);

    assert!(run(&["old-database", "take-over", "--delete-depaper-data"]).0);
    assert!(run(&["migrate"]).0);
    assert_eq!(old.rows("id", "depaper_documents").await.len(), 7);
}

/// The answers of the old installation, see `crates/takeover/tests/reference`.
const ANSWERS: &str = include_str!("../../../crates/takeover/tests/data/answers.json");

/// Random letters and digits that need no quoting.
fn random_name() -> String {
    random_password()[..32].to_owned()
}

/// The form of a password in the old database.
fn old_hash(password: &str) -> String {
    let rounds = NonZeroU32::new(1000).unwrap();
    let salt = random_name();
    let mut hash = [0; 32];
    let algorithm = pbkdf2::PBKDF2_HMAC_SHA256;
    pbkdf2::derive(
        algorithm,
        rounds,
        salt.as_bytes(),
        password.as_bytes(),
        &mut hash,
    );
    format!("pbkdf2_sha256${rounds}${salt}${}", STANDARD.encode(hash))
}

/// The status and the content of an answer.
fn answer(address: &str, path: &str, credential: &str) -> (u64, Value) {
    let answer = get_with(address, path, credential);
    let status = answer.split(' ').nth(1).unwrap().parse().unwrap();
    let (_, content) = answer.split_once("\r\n\r\n").unwrap();
    let mut content = serde_json::from_str(content).unwrap();
    sort_permissions(&mut content);
    (status, content)
}

/// The order of these lists has no meaning, and the recording has them sorted.
fn sort_permissions(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                match value {
                    Value::Array(codes) if name.ends_with("permissions") => {
                        codes.sort_unstable_by_key(Value::to_string);
                    }
                    value => sort_permissions(value),
                }
            }
        }
        Value::Array(values) => values.iter_mut().for_each(sort_permissions),
        _ => {}
    }
}

#[tokio::test]
async fn everybody_signs_in_and_gets_the_same_answers() {
    let old = Installation::old(System::Sqlite).await;
    let mut credentials = Vec::new();
    for (name, id) in [("admin", 2), ("anna", 3), ("bert", 4)] {
        let (password, token) = (random_password(), random_name());
        old.run_old(&format!(
            "UPDATE auth_user SET password = '{}' WHERE id = {id};
             DELETE FROM authtoken_token WHERE user_id = {id};
             INSERT INTO authtoken_token VALUES ('{token}', '2026-12-22 23:11:28', {id});",
            old_hash(&password)
        ))
        .await;
        credentials.push((name, basic(name, &password), format!("Token {token}")));
    }
    let server = Server::run(
        program(&old, &["serve"])
            .env("PAPERLESS_SECRET_KEY", random_password())
            .env("PAPERLESS_BIND_ADDR", "127.0.0.1")
            .env("PAPERLESS_PORT", "0"),
    );
    let address = server.wait_for("listening on ");

    let answers: BTreeMap<String, Value> = serde_json::from_str(ANSWERS).unwrap();
    let mut compared = 0;
    for (name, password, token) in credentials {
        for (request, expected) in &answers {
            let (user, path) = request.split_once(' ').unwrap();
            let resources = [
                "/api/users/",
                "/api/groups/",
                "/api/document_types/",
                "/api/ui_settings/",
            ];
            if user != name || !resources.iter().any(|resource| path.starts_with(resource)) {
                continue;
            }
            let (status, mut content) = answer(&address, path, &token);
            if path == "/api/ui_settings/" {
                let settings = content["settings"].as_object_mut().unwrap();
                let own = settings.remove("depaper_version").unwrap();
                assert_eq!(own, env!("CARGO_PKG_VERSION"));
            }
            assert_eq!(expected["status"], status, "{request}");
            if status == 200 {
                assert_eq!(content, expected["body"], "{request}");
            }
            compared += 1;
        }
        assert_eq!(answer(&address, "/api/document_types/", &password).0, 200);
        let wrong = basic(name, &random_password());
        assert_eq!(answer(&address, "/api/document_types/", &wrong).0, 401);
    }
    assert!(compared >= 23, "{compared}");
}
