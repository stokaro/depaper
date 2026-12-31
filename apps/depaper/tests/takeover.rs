//! The program on an existing installation of paperless-ngx v3.6.3.

#[allow(dead_code)]
#[path = "../../../crates/core/tests/common/codes.rs"]
mod codes;
#[path = "../../../crates/takeover/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "program/mod.rs"]
mod started;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::num::NonZeroU32;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant, SystemTime};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use codes::{App, RecoveryCodes};
use common::{Installation, ptah_program, random_password};
use depaper_core::{Actor, Archive, MailAccount};
use depaper_database::{Database, DatabaseSettings, System};
use depaper_storage::{Folder, MediaStore};
use ring::pbkdf2;
use serde_json::{Value, json};
use started::{Server, basic, exchange, get, get_with, post, send};

fn program(old: &Installation, arguments: &[&str]) -> Command {
    let places = &old.places;
    let mut program = Command::new(env!("CARGO_BIN_EXE_depaper"));
    program
        .args(arguments)
        .env_clear()
        .env("DEPAPER_PTAH", ptah_program())
        .env("PAPERLESS_DATA_DIR", &places.data_directory)
        .env("PAPERLESS_MEDIA_ROOT", &places.media_directory);
    let server = match &places.database {
        DatabaseSettings::Sqlite { .. } => None,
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
    program
}

fn serve(old: &Installation) -> Server {
    serve_with_key(old, &random_password())
}

fn serve_with_key(old: &Installation, key: &str) -> Server {
    Server::run(
        program(old, &["serve"])
            .env("PAPERLESS_SECRET_KEY", key)
            .env("PAPERLESS_BIND_ADDR", "127.0.0.1")
            .env("PAPERLESS_PORT", "0")
            .env(
                "PAPERLESS_SCRATCH_DIR",
                old.places.data_directory.join("scratch"),
            ),
    )
}

fn log(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

on_every_old_system! {
    async fn a_killed_takeover_ends_with_the_next_start(old: Installation) {
        let before = old.old_content().await;
        let output = program(&old, &["migrate"]).output().unwrap();
        let text = log(&output);
        assert!(output.status.success(), "{text}");
        assert!(text.contains("documents 7,") && text.contains("notes 3,"), "{text}");
        // This installation has no setting for office files.
        assert!(text.contains("new with Depaper: files of Word,"), "{text}");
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

    /// `migrate` has no key, so the takeover copies the passwords in clear text.
    async fn the_first_start_encrypts_the_passwords_of_mail_accounts(old: Installation) {
        let (password, token) = (random_name(), random_name());
        old.run_old(&format!(
            "UPDATE paperless_mail_mailaccount SET password = '{password}', refresh_token = '{token}'"
        )).await;
        let before = old.old_content().await;
        let output = program(&old, &["migrate"]).output().unwrap();
        assert!(output.status.success(), "{}", log(&output));
        let secrets = async || old.rows("password, refresh_token", "depaper_mail_accounts").await;
        let copied = format!("clear:{password}|clear:{token}");
        assert_eq!(secrets().await, [copied.clone(), copied]);

        let mut server = serve(&old);
        let (first, _) = server.read_until("the passwords of 2 mail accounts are encrypted now");
        server.wait_for("listening on ");
        for row in secrets().await {
            let (password, token) = row.split_once('|').unwrap();
            assert!(password.starts_with("sealed:1:") && token.starts_with("sealed:1:"), "{row}");
        }
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        let text = log(&output) + &first + &server.rest_of_log();
        for secret in [&password, &token, "sealed:1:"] {
            assert!(!text.contains(secret), "a secret is in the log");
        }
        assert!(old.old_content().await == before, "the old tables have changed");

        // Another key: the server starts, and says what is lost.
        let server = serve(&old);
        server.wait_for("nobody can read the stored passwords of 2 mail accounts");
        server.wait_for("listening on ");
    }

    /// A password can look like a mark of Depaper, and it can have any letters.
    async fn an_unusual_password_of_a_mail_account_is_the_same_after_the_first_start(old: Installation) {
        let secret = random_name();
        let passwords = [
            (11, format!("sealed:1:{secret}")),
            (12, format!("clear:{secret}")),
            (13, String::new()),
            (14, format!("Schlüssel 密码 🔑 ' \" \\ % {secret} ")),
        ];
        for (id, password) in &passwords {
            let password = old.quoted(password);
            old.run_old(&format!(
                "INSERT INTO paperless_mail_mailaccount (id, name, imap_server, imap_port,
                     imap_security, username, password, is_token, character_set, account_type,
                     refresh_token)
                 VALUES ({id}, 'Account {id}', 'mail', 993, 2, 'box', {password}, FALSE, 'UTF-8', 1,
                     {password})"
            )).await;
        }
        let output = program(&old, &["migrate"]).output().unwrap();
        assert!(output.status.success(), "{}", log(&output));
        let stored = async |id: &i64, column: &str| {
            old.rows(column, &format!("depaper_mail_accounts WHERE id = {id}")).await.remove(0)
        };
        for (id, password) in &passwords {
            for column in ["password", "refresh_token"] {
                assert_eq!(stored(id, column).await, format!("clear:{password}"));
            }
        }

        let key = random_password();
        let mut server = serve_with_key(&old, &key);
        server.wait_for("the passwords of 6 mail accounts are encrypted now");
        server.wait_for("listening on ");
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        let database = Database::connect(&old.places.database).await.unwrap();
        let archive = Archive::new(database).with_secret_key(&key);
        let system = Actor::system();
        for (id, password) in &passwords {
            for column in ["password", "refresh_token"] {
                assert!(stored(id, column).await.starts_with("sealed:1:"));
            }
            let account = archive.open::<MailAccount>(&system, *id).await.unwrap();
            let found = account.password().await.unwrap().unwrap();
            assert_eq!(found.expose(), password);
        }
    }

    /// `answers.json` has what the old installation answered.
    async fn workflows_have_the_same_answers(old: Installation) {
        let answers = include_str!("../../../crates/takeover/tests/data/answers.json");
        let answers: BTreeMap<String, Value> = serde_json::from_str(answers).unwrap();
        // The test database has other secrets than the answers.
        let secrets = |id: i64, place: &str| {
            let action = &answers[&format!("admin /api/workflow_actions/{id}/")]["body"];
            action.pointer(place).unwrap().to_string()
        };
        let (headers, passwords) = (secrets(4, "/webhook/headers"), secrets(5, "/passwords"));
        old.run_old(&format!(
            "UPDATE documents_workflowactionwebhook SET headers = '{headers}' WHERE id = 1;
             UPDATE documents_workflowaction SET passwords = '{passwords}' WHERE id = 5"
        )).await;
        let mut users = BTreeMap::new();
        for (id, name) in [(2, "admin"), (3, "anna"), (4, "bert")] {
            let password = random_password();
            let hash = old_hash(&password);
            old.run_old(&format!("UPDATE auth_user SET password = '{hash}' WHERE id = {id} AND username = '{name}'")).await;
            users.insert(name, basic(name, &password));
        }
        let server = serve(&old);
        let (first, _) = server.read_until("the passwords and headers of 2 workflow actions are encrypted");
        assert!(first.contains("workflows that are turned on: 1."), "{first}");
        let (start, address) = server.read_until("listening on ");
        // Depaper has everything that this workflow needs.
        assert!(!start.contains("workflows with an event"), "{start}");
        let mut compared = 0;
        for (request, expected) in &answers {
            let (user, path) = request.split_once(' ').unwrap();
            if !path.starts_with("/api/workflow") {
                continue;
            }
            let (status, answer) = answer(&address, path, &users[user]);
            assert_eq!(json!(status), expected["status"], "{request}");
            if status == 200 {
                let mut body = expected["body"].clone();
                // Only workflow 2 has both delivery actions. Neither approval
                // can come from the old installation, even for a disabled rule.
                let deliveries = match path {
                    "/api/workflows/2/" => Some(&mut body),
                    "/api/workflows/?page_size=1000" => {
                        assert_eq!(body["results"][0]["id"], 2);
                        Some(&mut body["results"][0])
                    }
                    _ => None,
                };
                if let Some(workflow) = deliveries {
                    workflow["mail_needs_review"] = json!(true);
                    workflow["webhook_needs_review"] = json!(true);
                }
                assert_eq!(in_order(answer), in_order(body), "{request}");
            }
            compared += 1;
        }
        assert!(compared > 20, "{compared}");
        for (table, column) in [("actions", "passwords"), ("webhooks", "headers")] {
            let stored = old.rows(column, &format!("depaper_workflow_{table} WHERE {column} IS NOT NULL")).await;
            let secret = &answers["admin /api/workflow_actions/5/"]["body"]["passwords"][0];
            assert!(stored[0].contains("sealed:1:") && !stored[0].contains(secret.as_str().unwrap()));
        }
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

/// The IDs in a field with several ones have no order.
fn in_order(mut answer: Value) -> Value {
    match &mut answer {
        Value::Array(items) if items.iter().all(Value::is_i64) => {
            items.sort_by_key(Value::as_i64);
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| *item = in_order(item.take())),
        Value::Object(object) => {
            object
                .values_mut()
                .for_each(|value| *value = in_order(value.take()));
        }
        _ => {}
    }
    answer
}

fn write_files(old: &Installation) {
    for (name, content) in FILES {
        fs::write(old.original(name), content).unwrap();
    }
    let archive = old.places.media_directory.join("documents/archive");
    for (_, name, content) in ARCHIVE_FILES {
        let path = archive.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}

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

/// Gives an account of the old installation a password and a token.
async fn give_credentials(old: &Installation, user: i64) -> (String, String) {
    let (password, token) = (random_password(), random_name());
    old.run_old(&format!(
        "UPDATE auth_user SET password = '{}' WHERE id = {user};
         DELETE FROM authtoken_token WHERE user_id = {user};
         INSERT INTO authtoken_token VALUES ('{token}', '2026-12-22 23:11:28', {user});",
        old_hash(&password)
    ))
    .await;
    (password, format!("Token {token}"))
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
/// suggestions for a document, are resources of their own.
fn is_known(path: &str) -> bool {
    let known = [
        "config",
        "correspondents",
        "custom_fields",
        "document_types",
        "documents",
        "groups",
        "mail_accounts",
        "mail_rules",
        "ocr_templates",
        "processed_mail",
        "saved_views",
        "share_links",
        "storage_paths",
        "tags",
        "tasks",
        "trash",
        "ui_settings",
        "users",
    ];
    let parts: Vec<_> = path.split('/').collect();
    match parts[..] {
        ["", "api", "documents", _, part, ""] => {
            ["history", "notes", "share_links"].contains(&part)
        }
        ["", "api", resource, _] | ["", "api", resource, _, ""] => known.contains(&resource),
        _ => false,
    }
}

/// The history of the reference has only the start of a value with a colon.
/// The takeover knows the rest.
fn complete_link(path: &str, expected: &mut Value) {
    if path != "/api/documents/1/history/" {
        return;
    }
    let entries = expected.as_array_mut().unwrap().iter_mut();
    let mut changes = entries.filter_map(|entry| entry.pointer_mut("/changes/custom_fields"));
    let link = changes.find(|change| change["field"] == "A url").unwrap();
    assert_eq!(link["value"], "https");
    link["value"] = "https://example.test/a?b=c".into();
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

/// Another server has another address and other variables.
fn compare_configurations(content: &mut Value, expected: &mut Value) {
    // The reference has no description of the effective settings. Check the addition
    // separately, then compare every shared field as before.
    let settings = content[0]
        .as_object_mut()
        .unwrap()
        .remove("settings_in_use")
        .unwrap();
    let settings = settings.as_object().unwrap();
    assert_eq!(settings.len(), 45);
    for (name, setting) in settings {
        assert!(content[0].get(name).is_some(), "{name}");
        assert!(
            setting["variable"]
                .as_str()
                .unwrap()
                .starts_with("PAPERLESS_")
        );
        assert!(setting["has_effect"].is_boolean());
        assert_eq!(
            setting["source"].is_string(),
            setting["has_effect"].as_bool().unwrap()
        );
        if name.ends_with("_api_key") || name == "user_args" {
            assert_eq!(setting["value"], Value::Null);
        }
    }
    for configuration in [&mut *content, expected] {
        let fields = configuration[0].as_object_mut().unwrap();
        assert!(fields.remove("externally_configured_variables").is_some());
        let logo = fields["app_logo"].as_str().unwrap();
        let (_, path) = logo.split_once("/logo/").unwrap();
        fields["app_logo"] = path.into();
    }
}

/// The takeover leaves out the tags of an added version and the time of its last
/// change. Both belong to the document (#5).
fn forget_values_of_versions(path: &str, expected: &mut Value, content: &Value) {
    if !path.starts_with("/api/trash/") {
        return;
    }
    let entries = expected["results"].as_array_mut().unwrap();
    for (entry, own) in entries
        .iter_mut()
        .zip(content["results"].as_array().unwrap())
    {
        if !entry["root_document"].is_null() {
            entry["tags"] = json!([]);
            entry["modified"] = own["modified"].clone();
        }
    }
}

/// Takes the additions of Depaper out of an answer, after a look at their values.
fn remove_additions(path: &str, content: &mut Value) {
    if path == "/api/ui_settings/" {
        let settings = content["settings"].as_object_mut().unwrap();
        let own = settings.remove("depaper_version").unwrap();
        assert_eq!(own, env!("CARGO_PKG_VERSION"));
        assert_eq!(settings.remove("trash_cleanup_enabled").unwrap(), true);
        assert_eq!(settings.remove("time_zone").unwrap(), "UTC");
        assert_eq!(settings.remove("public_address").unwrap(), Value::Null);
        assert_eq!(settings.remove("zone_ocr").unwrap(), true);
        assert_eq!(
            settings.remove("workflow_parts").unwrap(),
            json!({ "triggers": [1, 2, 3, 4, 5], "actions": [1, 2, 3, 4, 6, 7, 8], "skip_at_start": true, "approved_suggestions": [] })
        );
    }
    let documents = match content.get("results").is_some() {
        true => content["results"].as_array_mut().unwrap().iter_mut(),
        false => std::slice::from_mut(content).iter_mut(),
    };
    for document in documents {
        // The fields of a document belong to its first file.
        let of_first = [
            document["mime_type"].clone(),
            document["archived_file_name"].is_string().into(),
        ];
        let is_document = document["root_document"].is_null();
        let versions = document.get_mut("versions").and_then(Value::as_array_mut);
        for version in versions.into_iter().flatten() {
            let version = version.as_object_mut().unwrap();
            let own =
                ["mime_type", "has_archive_version"].map(|name| version.remove(name).unwrap());
            if is_document && version["is_root"] == true {
                assert_eq!(own, of_first, "{path}");
            }
        }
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

/// Compares what the old installation said about its files.
fn assert_same_details(
    address: &str,
    user: &str,
    token: &str,
    answers: &BTreeMap<String, Value>,
) -> usize {
    let mut compared = 0;
    let (_, settings) = answer(address, "/api/ui_settings/", token);
    for (request, expected) in answers {
        let path = request.strip_prefix(&format!("{user} "));
        let Some(path) = path.filter(|path| path.ends_with("/metadata/")) else {
            continue;
        };
        let (status, content) = answer(address, path, token);
        assert_eq!(expected["status"], status, "{request}");
        let mut expected = expected["body"].clone();
        // No text here is long enough for a guess, and the reference calls the
        // word "workflow" Polish.
        expected["lang"] = "en".into();
        let has_id = |id: u8| path == format!("/api/documents/{id}/metadata/");
        if let Some((_, _, file)) = ARCHIVE_FILES.iter().find(|(id, ..)| has_id(*id)) {
            // These are no real PDFs.
            expected["archive_size"] = file.len().into();
            expected["archive_metadata"] = json!([]);
        }
        // Only the owner sees the path, and only if all names of the labels.
        let (_, document) = answer(address, path.trim_end_matches("metadata/"), token);
        let is_owner = document["owner"] == settings["user"]["id"];
        let is_seen = |(kind, label): (&str, &Value)| {
            label.is_null() || answer(address, &format!("/api/{kind}/{label}/"), token).0 == 200
        };
        let labels = [
            ("correspondents", &document["correspondent"]),
            ("document_types", &document["document_type"]),
            ("storage_paths", &document["storage_path"]),
        ];
        let tags = document["tags"].as_array().into_iter().flatten();
        let mut labels = labels.into_iter().chain(tags.map(|tag| ("tags", tag)));
        let is_shown = user == "admin" || is_owner && labels.all(is_seen);
        for path in ["media_filename", "archive_media_filename"] {
            if !is_shown && expected[path].is_string() {
                expected[path] = "".into();
            }
        }
        assert_eq!(content, expected, "{request}");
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
    write_files(&old);
    let mut credentials = Vec::new();
    for (name, id) in [("admin", 2), ("anna", 3), ("bert", 4)] {
        let (password, token) = give_credentials(&old, id).await;
        credentials.push((name, basic(name, &password), token));
    }
    // The test data has the same word for each secret, also for these two, which
    // the reference did not have when it gave its answers.
    old.run_old(
        "UPDATE paperless_applicationconfiguration \
         SET llm_embedding_api_key = NULL, remote_ocr_api_key = NULL",
    )
    .await;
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
            remove_additions(path, &mut content);
            assert_eq!(expected["status"], status, "{request}");
            if status == 200 {
                let mut expected = expected["body"].clone();
                sort_sets(&mut expected);
                put_accents_in_order(path, &mut expected);
                correct_count(&mut expected);
                complete_link(path, &mut expected);
                if path.starts_with("/api/config/") {
                    compare_configurations(&mut content, &mut expected);
                }
                forget_values_of_versions(path, &mut expected, &content);
                assert_eq!(content, expected, "{request}");
            }
            compared += 1;
        }
        if name == "admin" {
            assert_eq!(assert_same_files(&address, &token, &answers), 12);
        }
        let details = if name == "admin" { 6 } else { 2 };
        assert!(assert_same_details(&address, name, &token, &answers) >= details);
        let (_, all) = answer(&address, "/api/documents/", &token);
        assert_eq!(all["count"], found_by_search(&address, &token), "{name}");
        assert_eq!(answer(&address, "/api/document_types/", &password).0, 200);
        let wrong = basic(name, &random_password());
        assert_eq!(answer(&address, "/api/document_types/", &wrong).0, 401);
    }
    assert!(compared >= 159, "{compared}");
}

/// Letters and mails have the addresses of these links.
#[tokio::test]
async fn an_old_share_link_works_as_long_as_its_creator_can_open_the_document() {
    let old = Installation::old(System::Sqlite).await;
    write_files(&old);
    let (_, token) = give_credentials(&old, 2).await;
    // The first link is from `admin`, and the second one from `anna`.
    let deactivate = "UPDATE auth_user SET is_active = 0 WHERE id = 3";
    old.run_old(deactivate).await;
    let server = serve(&old);
    server.wait_for("1 of 2 share links do not work, because the account of the creator");
    let address = server.wait_for("listening on ");

    let answers: BTreeMap<String, Value> = serde_json::from_str(ANSWERS).unwrap();
    let visit = |id: i64| {
        let link = &answers[&format!("admin /api/share_links/{id}/")]["body"];
        let line = format!("GET /share/{}", link["slug"].as_str().unwrap());
        exchange(&address, &line, &[], b"").unwrap()
    };
    let headers = [
        ("Authorization", &*token),
        ("Content-Type", "application/json"),
    ];
    let download = |path: &str| {
        let line = format!("GET /api/documents/{path}");
        exchange(&address, &line, &headers[..1], b"").unwrap()
    };
    let first = download("1/download/?original=true");
    assert_eq!((first.0, visit(1)), (200, first));
    assert_eq!(visit(2).0, 302);
    let line = "PATCH /api/users/3/";
    let active = exchange(&address, line, &headers, br#"{"is_active": true}"#).unwrap();
    assert_eq!(active.0, 200);
    let second = download("2/download/");
    assert_eq!((second.0, visit(2)), (200, second));
}

/// The files of one document, as a client gets them. A refused one is its
/// status.
fn files_of(address: &str, id: i64, token: &str) -> [Result<Vec<u8>, u16>; 3] {
    ["download/?original=true", "download/", "thumb/"].map(|name| {
        let line = format!("GET /api/documents/{id}/{name}");
        match exchange(address, &line, &[("Authorization", token)], b"").unwrap() {
            (200, content) => Ok(content),
            (status, _) => Err(status),
        }
    })
}

/// A document that somebody adds in paperless-ngx, with the files that v3.6.3
/// writes for it. We saw the names in a running instance: it takes a free one
/// for the original, and always the number for the thumbnail.
async fn add_in_paperless(old: &Installation, id: i64, name: &str, content: &str) {
    old.run_old(&format!(
        "INSERT INTO documents_document (id, title, content, mime_type, checksum, created, \
         modified, added, filename, owner_id) VALUES ({id}, 'Payslip', '', 'text/plain', \
         'other {id}', '2026-12-23', '2026-12-23 10:00:00', '2026-12-23 10:00:00', '{name}', 2)"
    ))
    .await;
    let path = old.original(name);
    assert!(!path.exists());
    std::fs::write(path, content).unwrap();
    let thumbnails = old.places.media_directory.join("documents/thumbnails");
    std::fs::create_dir_all(&thumbnails).unwrap();
    std::fs::write(thumbnails.join(format!("{id:07}.webp")), content).unwrap();
}

on_every_old_system! {
    /// A user tries Depaper, works in v3.6.3 again, and comes back. Both have
    /// the same media folder and count from the same number, so two documents
    /// have one number, and two owners.
    async fn nobody_gets_a_file_of_the_other_program_after_a_way_back(old: Installation) {
        let (_, anna) = give_credentials(&old, 3).await;
        let texts = ["2023/Letter of anna.txt", "2023/Note of anna.txt"];
        for (id, name) in [(3, texts[0]), (5, texts[1])] {
            std::fs::create_dir_all(old.original(name).parent().unwrap()).unwrap();
            std::fs::write(old.original(name), format!("text {id} of anna")).unwrap();
            old.run_old(&format!(
                "UPDATE documents_document SET owner_id = 3, filename = '{name}' WHERE id = {id}"
            )).await;
        }
        let mut server = serve(&old);
        let address = server.wait_for("listening on ");
        for name in ["one", "two"] {
            let form = format!(
                "--part\r\nContent-Disposition: form-data; name=\"document\"; \
                 filename=\"{name}.txt\"\r\n\r\ntext {name} of anna\r\n--part--\r\n"
            );
            let headers = [
                ("Authorization", &*anna),
                ("Content-Type", "multipart/form-data; boundary=part"),
            ];
            let line = "POST /api/documents/post_document/";
            assert_eq!(exchange(&address, line, &headers, form.as_bytes()).unwrap().0, 200);
            server.wait_for("imported a document");
        }
        let last = old.rows("takeover_last_document_id", "depaper_installation").await;
        let last: i64 = last[0].parse().unwrap();
        let own = [last + 1, last + 2];
        let before = own.map(|id| files_of(&address, id, &anna));
        for (files, name) in before.iter().zip(["one", "two"]) {
            assert_eq!(files[0], Ok(format!("text {name} of anna").into_bytes()));
            assert!(files[2].is_ok());
        }
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        // The administrator adds two private documents. Anna renames one of her
        // old ones and deletes the other one, and two more private documents
        // get the free names.
        for id in own {
            add_in_paperless(&old, id, &format!("{id:07}_01.txt"), "private").await;
        }
        let new_name = "2023/New name.txt";
        std::fs::rename(old.original(texts[0]), old.original(new_name)).unwrap();
        std::fs::remove_file(old.original(texts[1])).unwrap();
        old.drop_foreign_keys().await;
        old.run_old(&format!(
            "UPDATE documents_document SET filename = '{new_name}' WHERE id = 3;
             DELETE FROM documents_document WHERE id = 5"
        )).await;
        for (id, name) in [(last + 3, texts[0]), (last + 4, texts[1])] {
            add_in_paperless(&old, id, name, "private").await;
        }

        let mut server = serve(&old);
        let (log, address) = server.read_until("listening on ");
        for (id, before) in own.into_iter().zip(before) {
            assert_eq!(files_of(&address, id, &anna), before, "{id}");
        }
        let letter = files_of(&address, 3, &anna);
        assert_eq!(letter[0], Ok(b"text 3 of anna".into()));
        assert_eq!(letter[1], letter[0]);
        assert_eq!(files_of(&address, 5, &anna)[..2], [Err(404), Err(404)]);
        for name in texts {
            assert_eq!(std::fs::read(old.original(name)).unwrap(), b"private");
        }
        let names = format!("{}, {}, {}, {}", last + 1, last + 2, last + 3, last + 4);
        assert!(log.contains(&format!("4 documents and versions that paperless-ngx added after \
                                       the takeover: those with the IDs {names}.")), "{log}");
        assert!(log.contains("files of 1 document or version are lost: those with the ID 5."), "{log}");
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
    }

    /// v3.6.3 worked with another data folder, so nothing there tells the start
    /// that it has replaced a file.
    async fn the_server_sends_no_file_that_it_does_not_know(old: Installation) {
        let (_, anna) = give_credentials(&old, 3).await;
        let documents = old.places.media_directory.join("documents");
        let thumbnail = documents.join("thumbnails/0000003.webp");
        fs::create_dir_all(thumbnail.parent().unwrap()).unwrap();
        fs::write(&thumbnail, "page of anna").unwrap();
        let name = &old.old_rows("filename", "documents_document WHERE id = 3").await[0];
        let media = MediaStore::find(&old.places.media_directory).unwrap();
        let checksum = media.checksum(Folder::Originals, name).unwrap().sha256;
        old.run_old(&format!(
            "UPDATE documents_document SET owner_id = 3, checksum = '{checksum}' WHERE id = 3"
        )).await;
        let mut server = serve(&old);
        let address = server.wait_for("listening on ");
        let files = files_of(&address, 3, &anna);
        assert_eq!(files[2], Ok(b"page of anna".into()));

        fs::write(&thumbnail, "private page").unwrap();
        let changed = files_of(&address, 3, &anna);
        assert_eq!(changed, [files[0].clone(), files[1].clone(), Err(404)]);
        server.wait_for("is not the file that Depaper knows. paperless-ngx has replaced it");// The server has noted it, so the next start names it.
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        let mut server = serve(&old);
        let (log, address) = server.read_until("listening on ");
        assert!(log.contains("files of 1 document or version are lost: those with the ID 3."), "{log}");
        assert_eq!(files_of(&address, 3, &anna), changed);
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        // The right one is back, with another time.
        fs::write(&thumbnail, "page of anna").unwrap();
        let mut server = serve(&old);
        let (log, address) = server.read_until("listening on ");
        assert!(!log.contains("are lost"), "{log}");
        assert_eq!(files_of(&address, 3, &anna), files);
        let original = File::options().write(true).open(old.original(name)).unwrap();
        original.set_modified(SystemTime::UNIX_EPOCH).unwrap();
        let note = "depaper_file_identities WHERE file_id = 3";
        let before = old.rows("original", note).await;
        assert_eq!(files_of(&address, 3, &anna), files);
        assert_ne!(old.rows("original", note).await, before);
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
    }

    /// v3.6.3 keeps its logo in the same folder.
    async fn a_new_logo_replaces_no_file_of_the_other_program(old: Installation) {
        let (_, admin) = give_credentials(&old, 2).await;
        let folder = old.places.media_directory.join("logo");
        fs::create_dir_all(&folder).unwrap();
        for name in ["logo.png", "first.png"] {
            fs::write(folder.join(name), "old").unwrap();
        }
        let send = |address: &str, name: &str| {
            let form = format!(
                "--part\r\nContent-Disposition: form-data; name=\"app_logo\"; \
                 filename=\"{name}\"\r\n\r\n<svg xmlns=\"http://www.w3.org/2000/svg\">\
                 <path d=\"M0 0h9v9z\"/></svg>\r\n--part--\r\n"
            );
            let headers = [
                ("Authorization", &*admin),
                ("Content-Type", "multipart/form-data; boundary=part"),
            ];
            let line = "PATCH /api/config/1/";
            let (status, content) = exchange(address, line, &headers, form.as_bytes()).unwrap();
            assert_eq!(status, 200);
            let saved: Value = serde_json::from_slice(&content).unwrap();
            let logo = saved["app_logo"].as_str().unwrap();
            folder.join(logo.rsplit('/').next().unwrap())
        };
        let assert_old = |name: &str| {
            assert_eq!(fs::read(folder.join(name)).unwrap(), b"old", "{name}");
        };

        let mut server = serve(&old);
        let address = server.wait_for("listening on ");
        let first = send(&address, "first.svg");
        assert!(first.exists());
        assert_old("logo.png");
        assert_old("first.png");
        let second = send(&address, "second.svg");
        assert!(second.exists() && !first.exists());
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        // The administrator deletes the logo of Depaper, and v3.6.3 gives its
        // name to another one.
        fs::remove_file(&second).unwrap();
        fs::write(&second, "old").unwrap();
        let mut server = serve(&old);
        let address = server.wait_for("listening on ");
        let third = send(&address, "third.svg");
        assert!(third.exists());
        for name in ["logo.png", "first.png", "second.png"] {
            assert_old(name);
        }
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
    }

    /// Somebody who goes back to v3.6.3 finds every file, also those of the
    /// documents that Depaper has removed for good.
    async fn a_removed_document_keeps_the_files_that_the_old_program_needs(old: Installation) {
        let (_, admin) = give_credentials(&old, 2).await;
        let (old_file, new_file) = (old.original("1999/A text.txt"), old.original("New.txt"));
        let thumbnail = old.places.media_directory.join("documents/thumbnails/0000003.webp");
        fs::create_dir_all(thumbnail.parent().unwrap()).unwrap();
        fs::write(&thumbnail, "page of anna").unwrap();
        let mut server = serve(&old);
        let address = server.wait_for("listening on ");
        fs::write(&new_file, "new").unwrap();
        let send = |method: &str, path: &str, json: &Value| {
            let headers = [("Authorization", &*admin), ("Content-Type", "application/json")];
            let line = format!("{method} {path}");
            exchange(&address, &line, &headers, json.to_string().as_bytes()).unwrap().0
        };
        assert_eq!(send("DELETE", "/api/documents/3/", &json!({})), 204);
        let empty = json!({ "action": "empty", "documents": [3] });
        assert_eq!(send("POST", "/api/trash/", &empty), 200);
        server.wait_for("A text.txt\" belongs to a removed document, but the old database still names it");
        assert!(old_file.exists());
        assert_eq!(old.rows("id", "depaper_documents WHERE id = 3").await, [""; 0]);
        let report = || {
            let output = program(&old, &["old-database", "report"]).output().unwrap();
            assert!(output.status.success(), "{}", log(&output));
            String::from_utf8(output.stdout).unwrap()
        };
        assert!(thumbnail.exists());
        let lines = [&old_file, &thumbnail].map(|file| format!("  3: {file:?}\n"));
        for line in &lines {
            assert!(report().contains(line), "{}", report());
        }
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        old.run_old("ALTER TABLE documents_document RENAME TO away").await;
        let mut server = serve(&old);
        server.wait_for("listening on ");
        let start = Instant::now();
        while old_file.exists() || thumbnail.exists() {
            assert!(start.elapsed() < Duration::from_secs(30));
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(new_file.exists());
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        for line in &lines {
            assert!(!report().contains(line), "{}", report());
        }
    }

    /// v3.6.3 shows the state of the takeover after a way back. So the files of
    /// its versions stay, and Depaper sends them as before.
    async fn a_new_version_leaves_the_old_ones_alone(old: Installation) {
        let (_, admin) = give_credentials(&old, 2).await;
        // Version 2 has the number 9 and is in the trash.
        let names = "id, filename";
        let names = old.old_rows(names, "documents_document WHERE id IN (1, 8, 9, 10) ORDER BY id").await;
        let files: Vec<_> = names.iter().map(|row| {
            let (id, name) = row.split_once('|').unwrap();
            let (path, content) = (old.original(name), format!("file {id}"));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &content).unwrap();
            let time = path.metadata().unwrap().modified().unwrap();
            (id.to_owned(), path, content, time)
        }).collect();
        let before = old.old_content().await;
        let mut server = serve(&old);
        let address = server.wait_for("listening on ");
        let send = |method: &str, path: &str, json: Value| {
            let headers = [("Authorization", &*admin), ("Content-Type", "application/json")];
            let line = format!("{method} {path}");
            exchange(&address, &line, &headers, json.to_string().as_bytes()).unwrap()
        };
        let file = |query: &str| {
            let line = format!("GET /api/documents/1/download/{query}");
            let headers = [("Authorization", &*admin)];
            let (status, content) = exchange(&address, &line, &headers, b"").unwrap();
            (status, String::from_utf8_lossy(&content).into_owned())
        };
        let shown = || {
            let (_, document) = answer(&address, "/api/documents/1/", &admin);
            let versions = document["versions"].as_array().unwrap().iter();
            versions.map(|version| version["version_index"].clone()).collect::<Vec<_>>()
        };
        assert_eq!(shown(), [json!(3), json!(1), Value::Null]);
        assert_eq!(file("").1, "file 10");

        let form = "--part\r\nContent-Disposition: form-data; name=\"document\"; \
                    filename=\"new.txt\"\r\n\r\ntext of a new version\r\n--part--\r\n";
        let headers = [
            ("Authorization", &*admin),
            ("Content-Type", "multipart/form-data; boundary=part"),
        ];
        let line = "POST /api/documents/1/update_version/";
        assert_eq!(exchange(&address, line, &headers, form.as_bytes()).unwrap().0, 200);
        server.wait_for("added a version to a document");
        assert_eq!(shown(), [json!(4), json!(3), json!(1), Value::Null]);
        assert_eq!(file("").1, "text of a new version");
        for (id, _, content, _) in files.iter().filter(|(id, ..)| id != "9") {
            let query = format!("?version={id}&original=true");
            assert_eq!(file(&query), (200, content.clone()));
        }

        // An old version can go and come back, or go for good.
        let label = json!({ "version_label": "old" });
        assert_eq!(send("PATCH", "/api/documents/1/versions/8/", label).0, 200);
        for id in [8, 10] {
            let path = format!("/api/documents/1/versions/{id}/");
            assert_eq!(send("DELETE", &path, json!({})).0, 200);
        }
        assert_eq!(shown(), [json!(4), Value::Null]);
        let back = json!({ "action": "restore", "documents": [8, 9] });
        assert_eq!(send("POST", "/api/trash/", back).0, 200);
        assert_eq!(shown(), [json!(4), json!(2), json!(1), Value::Null]);
        assert_eq!(file("?version=9&original=true").1, "file 9");
        let empty = json!({ "action": "empty", "documents": [10] });
        assert_eq!(send("POST", "/api/trash/", empty).0, 200);
        server.wait_for("belongs to a removed document, but the old database still names it");
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        assert!(old.old_content().await == before, "the old tables have changed");
        for (id, path, content, time) in &files {
            assert_eq!(&fs::read_to_string(path).unwrap(), content, "{id}");
            assert_eq!(path.metadata().unwrap().modified().unwrap(), *time, "{id}");
        }
    }

    /// Somebody downloads the documents there that are missing here, and needs
    /// their numbers just then.
    async fn the_report_works_beside_the_old_program(old: Installation) {
        let run = |arguments: &[&str]| program(&old, arguments).output().unwrap();
        assert!(run(&["migrate"]).status.success());
        let schedule = old.places.data_directory.join("celerybeat-schedule.db");
        let schedule = File::create(schedule).unwrap();
        add_in_paperless(&old, 100, "new.txt", "private").await;
        let letter = &old.old_rows("filename", "documents_document WHERE id = 5").await[0];
        fs::remove_file(old.original(letter)).unwrap();
        assert!(run(&["migrate"]).status.success());

        schedule.lock().unwrap();
        let before = old.content().await;
        let refused = run(&["migrate"]);
        assert!(!refused.status.success());
        assert!(log(&refused).contains("another program"), "{}", log(&refused));
        let output = run(&["old-database", "report"]);
        assert!(output.status.success(), "{}", log(&output));
        let report = String::from_utf8(output.stdout).unwrap();
        assert!(report.contains("  document 5, original: "), "{report}");
        assert!(report.ends_with(" IDs:\n  100\n"), "{report}");
        // Another program that reads it can end first.
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let mut unread = program(&old, &["old-database", "report"]);
        let unread = unread.stdout(writer).stderr(Stdio::piped()).spawn().unwrap();
        let unread = unread.wait_with_output().unwrap();
        assert_eq!(unread.status.code(), Some(1));
        assert!(log(&unread).contains("cannot write the report"), "{}", log(&unread));
        assert!(old.content().await == before);

        let ignored = run(&["old-database", "ignore"]);
        assert!(ignored.status.success(), "{}", log(&ignored));
        drop(schedule);
        let next = run(&["migrate"]);
        assert!(next.status.success());
        for text in ["IDs 100", "ID 100", "ID 5"] {
            assert!(!log(&next).contains(text), "{}", log(&next));
        }
    }
}

/// The text between two others.
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let (_, rest) = text
        .split_once(start)
        .unwrap_or_else(|| panic!("no {start} in {text}"));
    rest.split(end).next().unwrap()
}

/// Sends the form of a page of the sign-in with the cookies of the browser.
fn submit(address: &str, path: &str, cookies: &str, fields: &str) -> String {
    let content = format!(
        "csrfmiddlewaretoken={}&{fields}",
        between(cookies, "csrftoken=", ";")
    );
    let headers = format!(
        "Cookie: {cookies}\r\nContent-Type: application/x-www-form-urlencoded\r\n\
         Content-Length: {}\r\n",
        content.len()
    );
    send(address, &format!("POST {path}"), &headers, &content)
}

/// Signs in on the page with a recovery code. The result is the last answer.
fn sign_in_with(address: &str, name: &str, password: &str, code: &str) -> String {
    let page = get(address, "/accounts/login/");
    let mut cookies = format!("csrftoken={};", between(&page, "csrftoken=", ";"));
    let fields = format!("login={name}&password={password}");
    let answer = submit(address, "/accounts/login/", &cookies, &fields);
    let waiting = between(&answer, "depaper_second_step=", ";");
    cookies += &format!(" depaper_second_step={waiting}");
    let path = "/accounts/2fa/authenticate/";
    submit(address, path, &cookies, &format!("code={code}"))
}

#[tokio::test]
async fn an_authenticator_app_and_its_recovery_codes_stay() {
    let old = Installation::old(System::Sqlite).await;
    let (app, recovery) = (App::random(), RecoveryCodes::random());
    let password = random_name();
    // tina has an app, and has used the second recovery code.
    old.run_old(&format!(
        "UPDATE auth_user SET password = '{}' WHERE username = 'tina';
         UPDATE mfa_authenticator SET data = '{{\"secret\": \"{}\"}}'
            WHERE user_id = 6 AND type = 'totp';
         UPDATE mfa_authenticator SET data = '{}'
            WHERE user_id = 6 AND type = 'recovery_codes';",
        old_hash(&password),
        app.secret(),
        recovery.stored(1 << 1),
    ))
    .await;
    let server = serve(&old);
    let address = server.wait_for("listening on ");

    let list = "/api/document_types/";
    assert_eq!(answer(&address, list, &basic("tina", &password)).0, 401);
    let mut login = json!({ "username": "tina", "password": password });
    let refused = post(&address, "/api/token/", &login);
    assert!(refused.starts_with("HTTP/1.1 400 "), "{refused}");
    login["code"] = app.code(0).into();
    let token = post(&address, "/api/token/", &login);
    assert!(token.starts_with("HTTP/1.1 200 "), "{token}");
    let token = between(&token, "\"token\":\"", "\"");
    assert_eq!(answer(&address, list, &format!("Token {token}")).0, 200);
    // Each code works once.
    let refused = post(&address, "/api/token/", &login);
    assert!(refused.starts_with("HTTP/1.1 400 "), "{refused}");

    for (number, is_new) in [(1, false), (2, true), (2, false)] {
        let answer = sign_in_with(&address, "tina", &password, &recovery.code(number));
        let session = answer.contains("sessionid=");
        assert_eq!(session, is_new, "{number}: {answer}");
        let status = if is_new { "302" } else { "200" };
        assert_eq!(answer.split(' ').nth(1), Some(status), "{number}");
    }
}
