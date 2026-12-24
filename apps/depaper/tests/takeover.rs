//! The program on an existing installation of paperless-ngx v3.6.3.

#[path = "../../../crates/takeover/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "program/mod.rs"]
mod started;

use std::collections::BTreeMap;
use std::fs;
use std::num::NonZeroU32;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use common::{Installation, ptah_program, random_password};
use depaper_database::{DatabaseSettings, System};
use ring::pbkdf2;
use serde_json::{Value, json};
use started::{Server, basic, exchange, get_with};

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

fn serve(old: &Installation) -> Server {
    Server::run(
        program(old, &["serve"])
            .env("PAPERLESS_SECRET_KEY", random_password())
            .env("PAPERLESS_BIND_ADDR", "127.0.0.1")
            .env("PAPERLESS_PORT", "0"),
    )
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

    /// The reference stores a choice with an empty ID, and settings that break
    /// other rules. A client that sends them back must not change a document.
    async fn a_change_of_a_field_keeps_old_values(old: Installation) {
        let password = random_password();
        old.run_old(&format!(
            "UPDATE auth_user SET password = '{}' WHERE id = 2;
             UPDATE documents_customfield SET extra_data = '{{\"default_currency\": \"EURO\"}}' WHERE id = 9;
             UPDATE documents_customfield SET extra_data = '{{\"select_options\": [
                 {{\"label\": \"Paid\", \"id\": \"a\"}}, {{\"label\": \"Open\", \"id\": \"\"}}]}}' WHERE id = 10;
             UPDATE documents_customfieldinstance SET value_select = '' WHERE id = 14;",
            old_hash(&password)
        )).await;
        let server = serve(&old);
        let address = server.wait_for("listening on ");
        let admin = basic("admin", &password);
        let value = || {
            let (_, document) = answer(&address, "/api/documents/1/", &admin);
            let values = document["custom_fields"].as_array().unwrap();
            values.iter().find(|value| value["field"] == 10).unwrap()["value"].clone()
        };
        assert_eq!(value(), "");
        let change = |method: &str, id: i64, change: &Value| {
            let headers = [("Authorization", &*admin), ("Content-Type", "application/json")];
            let line = format!("{method} /api/custom_fields/{id}/");
            let change = change.to_string();
            let (status, content) = exchange(&address, &line, &headers, change.as_bytes()).unwrap();
            let content: Value = serde_json::from_slice(&content).unwrap();
            assert_eq!(status, 200, "{content}");
            content
        };
        let options = json!([
            { "label": "New", "id": "" },
            { "label": "Open", "id": "" },
            { "label": "Done", "id": "a" },
        ]);
        let changed = change("PATCH", 10, &json!({ "extra_data": { "select_options": options } }));
        let options = &changed["extra_data"]["select_options"];
        assert_eq!(options[0]["id"].as_str().unwrap().len(), 16);
        assert_eq!((&options[1]["id"], &options[2]["id"]), (&json!(""), &json!("a")));
        assert_eq!(value(), "");
        // The old choice can have a new name.
        let options = json!([{ "label": "Not paid", "id": "" }]);
        change("PATCH", 10, &json!({ "extra_data": { "select_options": options } }));
        assert_eq!(value(), "");

        let (_, mut amount) = answer(&address, "/api/custom_fields/9/", &admin);
        amount["name"] = "Sum".into();
        assert_eq!(change("PUT", 9, &amount), amount);
    }

    /// Whoever goes back to the reference signs in with the old password.
    async fn a_sign_in_renews_the_password_in_depaper_only(old: Installation) {
        let password = random_password();
        let update = format!("UPDATE auth_user SET password = '{}' WHERE id = 3", old_hash(&password));
        old.run_old(&update).await;
        let before = old.old_content().await;
        let server = serve(&old);
        let address = server.wait_for("listening on ");
        let sign_in = |password| answer(&address, "/api/document_types/", &basic("anna", password)).0;
        let has_form = async |form: &str| {
            let stored = old.rows("password_hash", "depaper_users WHERE id = 3").await;
            assert!(stored[0].starts_with(form), "{stored:?}");
        };
        assert_eq!(sign_in(&password[1..]), 401);
        has_form("pbkdf2_sha256$1000$").await;
        for _ in 0..2 {
            assert_eq!(sign_in(&password), 200);
            has_form("$argon2id$").await;
        }
        assert_eq!(sign_in(&password[1..]), 401);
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

/// The files of the old documents. `fill.py` in the same folder makes them.
const FILES: [(&str, &[u8]); 6] = [
    ("1999/A text.txt", "Größe: 5 m²\n".as_bytes()),
    (
        "2024/Kontoauszug März 2024_v4.pdf",
        include_bytes!("../../../crates/takeover/tests/data/files/version-3.pdf"),
    ),
    (
        "2024/Kontoauszug März_01.pdf",
        include_bytes!("../../../crates/takeover/tests/data/files/statement.pdf"),
    ),
    ("2026/Invoice 1.txt", b"First mail"),
    (
        "archive/none/Picture.png",
        include_bytes!("../../../crates/takeover/tests/data/files/picture.png"),
    ),
    ("archive/Äcme & Söhne/by workflow.txt", b"workflow"),
];

/// The archive files of the old installation are not in the repository, because
/// other programs made them. So the test has a file of its own for each document
/// with one.
const ARCHIVE_FILES: [(u8, &str, &[u8]); 2] = [
    (
        2,
        "archive/none/Picture.pdf",
        b"archive file of the picture",
    ),
    (
        4,
        "2024/Kontoauszug März_01.pdf",
        b"archive file of the statement",
    ),
];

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
    sort_sets(&mut content);
    (status, content)
}

/// The order of these lists has no meaning.
fn sort_sets(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                match value {
                    Value::Array(items) if name.ends_with("permissions") || name == "tags" => {
                        items.sort_unstable_by_key(Value::to_string);
                    }
                    value => sort_sets(value),
                }
            }
        }
        Value::Array(values) => values.iter_mut().for_each(sort_sets),
        _ => {}
    }
}

/// The resources that Depaper has. Paths below a single object, such as the
/// notes of a document, are resources of their own.
fn is_known(path: &str) -> bool {
    let known = [
        "correspondents",
        "custom_fields",
        "document_types",
        "documents",
        "groups",
        "storage_paths",
        "tags",
        "tasks",
        "ui_settings",
        "users",
    ];
    let parts: Vec<_> = path.split('/').collect();
    matches!(parts[..], ["", "api", resource, _] | ["", "api", resource, _, ""]
        if known.contains(&resource))
}

/// The reference counts 6 documents with the inbox tag for the superuser, but
/// shows only 4. The others are added versions, and #37 does not count them.
fn correct_count(answer: &mut Value) {
    let tags = match answer.get_mut("results") {
        Some(Value::Array(results)) => &mut results[..],
        _ => std::slice::from_mut(answer),
    };
    for tag in tags {
        if tag["slug"] == "inbox" && tag["document_count"] == 6 {
            tag["document_count"] = 4.into();
        }
    }
}

/// Depaper has another order on purpose: Ä is next to A and not behind Z. Only
/// the list of the correspondents has such a name.
fn put_accents_in_order(path: &str, answer: &mut Value) {
    if path.starts_with("/api/correspondents/?") {
        let results = answer["results"].as_array_mut().unwrap();
        results.sort_by_key(|result| result["name"] != "Äcme & Söhne");
    }
}

/// Compares the files that the old installation sent with the ones of Depaper.
fn assert_same_files(address: &str, token: &str, answers: &BTreeMap<String, Value>) -> usize {
    let mut compared = 0;
    for (request, expected) in answers {
        let Some((path, query)) = request
            .strip_prefix("admin ")
            .and_then(|path| path.split_once("/download/"))
        else {
            continue;
        };
        let line = format!("GET {path}/download/{query}");
        let headers = [("Authorization", token)];
        let (status, content) = exchange(address, &line, &headers, b"").unwrap();
        assert_eq!(expected["status"], status, "{request}");
        let archive_file = ARCHIVE_FILES
            .iter()
            .find(|(id, ..)| query.is_empty() && path.ends_with(&format!("/{id}")));
        if let Some((_, _, expected)) = archive_file {
            assert_eq!(content, *expected, "{request}");
        } else {
            let sum = ring::digest::digest(&ring::digest::SHA256, &content);
            let sum: String = sum
                .as_ref()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(expected["sha256"], sum, "{request}");
        }
        compared += 1;
    }
    compared
}

/// The number of documents that the search finds. The start builds the index.
fn found_by_search(address: &str, credential: &str) -> Value {
    let start = Instant::now();
    loop {
        let (_, list) = answer(address, "/api/documents/?query=*", credential);
        if list.get("search_warning").is_none() {
            return list["count"].clone();
        }
        assert!(start.elapsed() < Duration::from_secs(120), "{list}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[tokio::test]
async fn everybody_signs_in_and_gets_the_same_answers() {
    let old = Installation::old(System::Sqlite).await;
    for (name, content) in FILES {
        fs::write(old.original(name), content).unwrap();
    }
    let archive = old.places.media_directory.join("documents/archive");
    for (_, name, content) in ARCHIVE_FILES {
        let path = archive.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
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
    let server = serve(&old);
    let address = server.wait_for("listening on ");

    let answers: BTreeMap<String, Value> = serde_json::from_str(ANSWERS).unwrap();
    let mut compared = 0;
    for (name, password, token) in credentials {
        for (request, expected) in &answers {
            let (user, path) = request.split_once(' ').unwrap();
            if user != name || !is_known(path) {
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
                let mut expected = expected["body"].clone();
                sort_sets(&mut expected);
                put_accents_in_order(path, &mut expected);
                correct_count(&mut expected);
                assert_eq!(content, expected, "{request}");
            }
            compared += 1;
        }
        if name == "admin" {
            assert_eq!(assert_same_files(&address, &token, &answers), 12);
        }
        let (_, all) = answer(&address, "/api/documents/", &token);
        assert_eq!(all["count"], found_by_search(&address, &token), "{name}");
        assert_eq!(answer(&address, "/api/document_types/", &password).0, 200);
        let wrong = basic(name, &random_password());
        assert_eq!(answer(&address, "/api/document_types/", &wrong).0, 401);
    }
    assert!(compared >= 121, "{compared}");
}
