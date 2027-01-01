//! What the server writes into its log files, and what never gets there. The tests of
//! `depaper-log` have the form of the files, and the ones of `depaper-http` the API.

#![allow(
    clippy::duplicate_mod,
    reason = "both mail servers of the tests need the certificates"
)]

#[path = "../../../crates/mail/tests/common/certificates.rs"]
mod certificates;
#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod installation;
#[allow(dead_code)]
#[path = "../../../crates/mail/tests/common/mod.rs"]
mod letters;
#[allow(dead_code)]
#[path = "../../../crates/mail/tests/common/mailbox.rs"]
mod mailbox;
#[allow(dead_code)]
mod program;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use common::{TestDatabase, random_password, reveals};
use depaper_database::System;
use depaper_mail::Security;
use depaper_test_records::Place;
use installation::{Client, Installation, SOON};
use program::{Server, basic, get_with, program, send};
use serde_json::{Value, json};
use url::form_urlencoded::{Serializer, byte_serialize};

async fn installation() -> (TestDatabase, Installation) {
    installation_with(System::Sqlite).await
}

async fn installation_with(system: System) -> (TestDatabase, Installation) {
    let database = TestDatabase::create(system).await;
    let mut installation = Installation::new(&database.settings);
    let folder = installation.folder.path().join("a new/log");
    installation.command.env("PAPERLESS_LOGGING_DIR", folder);
    (database, installation)
}

fn folder(installation: &Installation) -> std::path::PathBuf {
    installation.folder.path().join("a new/log")
}

/// The content of all files in the folder, also the older ones.
fn all(folder: &Path) -> String {
    let files = fs::read_dir(folder).unwrap();
    let read = |file: std::io::Result<fs::DirEntry>| fs::read_to_string(file.unwrap().path());
    files.map(|file| read(file).unwrap()).collect()
}

fn lines(client: &Client, log: &str) -> Vec<String> {
    let lines = client.json(&format!("/api/logs/{log}/?limit=5000"), &[]);
    serde_json::from_value(lines).unwrap()
}

/// The lines as soon as one has the text. The last line of a task comes after its record.
async fn lines_with(client: &Client, log: &str, text: &str) -> Vec<String> {
    let start = Instant::now();
    loop {
        let lines = lines(client, log);
        if lines.iter().any(|line| line.contains(text)) {
            return lines;
        }
        assert!(start.elapsed() < SOON, "no {text:?} in {lines:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Whether the line begins with a time, a level and a source.
fn is_complete(line: &str) -> bool {
    let parts: Vec<_> = line.splitn(4, "] ").collect();
    let [time, level, source, text] = parts[..] else {
        return false;
    };
    let time = time.strip_prefix('[').unwrap_or_default();
    let form = "0000-00-00 00:00:00,000";
    let digits = |text: &str| text.replace(|one: char| one.is_ascii_digit(), "0");
    digits(time) == form
        && ["[DEBUG", "[INFO", "[WARNING", "[ERROR"].contains(&level)
        && source.starts_with("[paperless.")
        && !text.is_empty()
}

#[tokio::test]
async fn an_administrator_sees_why_an_import_failed() {
    let (_database, mut installation) = installation().await;
    let server = installation.start();
    let ada = installation.client(&server);
    let names = ada.json("/api/logs/", &[]);
    assert_eq!(names, json!(["paperless"]), "nothing has happened yet");

    let broken = ada.upload("broken.pdf", b"%PDF-1.7 and no more").unwrap();
    assert_eq!(ada.end_of(&broken, SOON)["status"], "FAILURE");
    let good = ada.upload("good.txt", b"the text of a document").unwrap();
    assert_eq!(ada.end_of(&good, SOON)["status"], "SUCCESS");
    assert_eq!(ada.json("/api/logs/", &[]), json!(["paperless", "celery"]));

    let id = |task: &str, end| format!("[INFO] [paperless.tasks] [{}] {end}", &task[..8]);
    let tasks = lines_with(&ada, "celery", &id(&good, "a task succeeded")).await;
    let application = lines_with(&ada, "paperless", "a task failed: ").await;
    let of = |task: &str| -> Vec<_> {
        let id = format!("] [{}] ", &task[..8]);
        let lines = application.iter().filter(|line| line.contains(&id));
        lines.cloned().collect()
    };
    let failure = of(&broken).join("\n");
    assert!(
        failure.contains("[WARNING] [paperless.consumer] ["),
        "{failure}"
    );
    assert!(failure.contains("a task failed: "), "{failure}");
    // Each line about a file belongs to its import, also from another thread.
    for (file, task) in [("broken.pdf", &broken), ("good.txt", &good)] {
        let about = application.iter().filter(|line| line.contains(file));
        let about: Vec<_> = about.cloned().collect();
        assert!(!about.is_empty(), "{application:?}");
        let own = of(task);
        for line in about {
            assert!(own.contains(&line), "{line}");
        }
    }
    let first = id(&broken, "a task starts");
    assert!(tasks.iter().any(|line| line.contains(&first)), "{tasks:?}");
    for line in application.iter().chain(&tasks) {
        assert!(is_complete(line), "{line}");
    }
    let limited = ada.json("/api/logs/paperless/?limit=2", &[]);
    assert_eq!(limited.as_array().unwrap().len(), 2);
}

/// Several imports at once and a command beside the server write to the same files.
#[tokio::test]
async fn the_files_turn_over_and_keep_each_line_whole() {
    let (_database, mut installation) = installation().await;
    installation
        .command
        .env("PAPERLESS_LOGROTATE_MAX_SIZE", "1000")
        .env("PAPERLESS_LOGROTATE_MAX_BACKUPS", "3")
        .env("PAPERLESS_DEBUG", "true");
    let server = installation.start();
    let ada = installation.client(&server);
    let upload = |number| {
        let text = format!("the text of the document {number}");
        ada.upload(&format!("{number}.txt"), text.as_bytes())
            .unwrap()
    };
    let tasks: Vec<_> = (0..20).map(upload).collect();
    let mut command = std::process::Command::new(installation.command.get_program());
    for (name, value) in installation.command.get_envs() {
        command.env(name, value.unwrap());
    }
    let status = command
        .args(["document_index", "reindex", "--if-needed"])
        .status();
    assert!(status.unwrap().success());
    for task in &tasks {
        assert_eq!(ada.end_of(task, SOON)["status"], "SUCCESS");
    }
    let folder = folder(&installation);
    let mut names = BTreeSet::new();
    for file in fs::read_dir(&folder).unwrap() {
        let file = file.unwrap();
        let name = file.file_name().into_string().unwrap();
        for line in fs::read_to_string(file.path()).unwrap().lines() {
            assert!(is_complete(line), "{name}: {line}");
        }
        names.insert(name);
    }
    let allowed = |name: &String| {
        name == "depaper.lock"
            || ["paperless", "celery"].iter().any(|log| {
                let rest = name.strip_prefix(&format!("{log}.log"));
                rest.is_some_and(|rest| ["", ".1", ".2", ".3"].contains(&rest))
            })
    };
    assert!(names.iter().all(allowed), "{names:?}");
    for name in ["celery.log.3", "paperless.log.3"] {
        assert!(names.contains(name), "{names:?}");
    }
}

/// The part of a page for a form, as a browser sends it.
fn fill_in(address: &str, path: &str, cookies: &str, fields: &[(&str, &str)]) -> String {
    let page = send(
        address,
        &format!("GET {path}"),
        &format!("Cookie: {cookies}\r\n"),
        "",
    );
    let (_, token) = page
        .split_once("name=\"csrfmiddlewaretoken\" value=\"")
        .unwrap();
    let mut own: Vec<_> = page
        .lines()
        .filter_map(|line| line.split_once(": "))
        .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
        .filter_map(|(_, cookie)| cookie.split(';').next())
        .collect();
    own.push(cookies);
    let content = Serializer::new(String::new())
        .append_pair("csrfmiddlewaretoken", token.split('"').next().unwrap())
        .extend_pairs(fields)
        .finish();
    let headers = format!(
        "Cookie: {}\r\nOrigin: http://{address}\r\n\
         Content-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n",
        own.join("; "),
        content.len()
    );
    send(address, &format!("POST {path}"), &headers, &content)
}

/// The most detailed log goes into files that others read. This puts in each kind of value
/// that must not get there, and looks for it.
#[tokio::test(flavor = "multi_thread")]
async fn no_secret_and_no_text_of_a_document_is_in_the_files() {
    let (_database, mut installation) = installation().await;
    let catcher = letters::Server::start(letters::Behavior {
        offers_login: true,
        ..Default::default()
    })
    .await;
    let outgoing = random_password();
    let key = random_password();
    installation
        .command
        .env("PAPERLESS_DEBUG", "true")
        .env("PAPERLESS_SECRET_KEY", &key)
        .env("PAPERLESS_ADMIN_MAIL", "ada@example.org")
        .env("PAPERLESS_EMAIL_HOST", "localhost")
        .env("PAPERLESS_EMAIL_PORT", catcher.port.to_string())
        .env("PAPERLESS_EMAIL_HOST_USER", "archive@example.org")
        .env("PAPERLESS_EMAIL_HOST_PASSWORD", &outgoing)
        .env("PAPERLESS_EMAIL_FROM", "archive@example.org")
        .env("PAPERLESS_URL", "http://archive.example.org")
        .env("PAPERLESS_ALLOWED_HOSTS", "*");
    let mut server = installation.start();
    let ada = installation.client(&server);
    let address = &*ada.address;
    let mut secrets = vec![outgoing, key, installation.password.clone()];
    let token = ada.token.strip_prefix("Token ").unwrap();
    secrets.push(token.to_owned());

    // A wrong password, a session, and the page for it.
    let wrong = random_password();
    get_with(address, "/api/tags/", &basic("ada", &wrong));
    let login = [("login", "ada"), ("password", &*wrong)];
    fill_in(address, "/accounts/login/", "", &login);
    let login = [("login", "ada"), ("password", &*installation.password)];
    let answer = fill_in(address, "/accounts/login/", "", &login);
    let session = answer.split_once("sessionid=").unwrap().1;
    let session = session.split(';').next().unwrap().to_owned();
    secrets.extend([wrong, session]);

    // A link for a new password, and the way behind it.
    let reset = "/accounts/password/reset/";
    fill_in(address, reset, "", &[("email", "ada@example.org")]);
    let start = Instant::now();
    // The token notice and the reset link can arrive in either order.
    let letters = loop {
        let mails = catcher.heard().mails;
        if mails.len() >= 2 {
            break mails;
        }
        assert!(start.elapsed() < SOON, "missing notice or reset link");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(letters.len(), 2);
    let letters = letters
        .into_iter()
        .map(|mail| String::from_utf8(mail).unwrap().replace("=\r\n", ""))
        .collect::<Vec<_>>();
    assert!(
        letters
            .iter()
            .any(|letter| letter.contains("new API token"))
    );
    let (_, link) = letters
        .iter()
        .find_map(|letter| letter.split_once("/accounts/password/reset/key/"))
        .unwrap();
    let link = link
        .split_whitespace()
        .next()
        .unwrap()
        .trim_end_matches('/');
    let answer = send(address, &format!("GET {reset}key/{link}/"), "", "");
    assert!(answer.starts_with("HTTP/1.1 30"), "{answer}");
    secrets.extend(
        link.split('-')
            .filter(|part| part.len() > 12)
            .map(Into::into),
    );
    assert!(secrets.len() > 6, "{link}");

    // A mail server that repeats what it hears, with a right and a wrong password.
    let right = random_password();
    let behavior = mailbox::Behavior::new(Security::Off, format!("ada {right}"));
    let mails = mailbox::Server::start(behavior).await;
    let headers = [
        ("Authorization", &*ada.token),
        ("Content-Type", "application/json"),
    ];
    for (name, password) in [("Right", right), ("Wrong", random_password())] {
        let account = json!({
            "name": name,
            "imap_server": "localhost",
            "imap_port": mails.port,
            "imap_security": 1,
            "username": "ada",
            "password": password,
        });
        let content = account.to_string();
        let line = "POST /api/mail_accounts/test/";
        program::exchange(address, line, &headers, content.as_bytes()).unwrap();
        ada.create("/api/mail_accounts/", &account);
        secrets.push(password);
    }

    // The text of a document, with a rule that finds a word of it. It is no password, because
    // the answers of the API have it.
    let text = uuid::Uuid::new_v4().simple().to_string();
    ada.create(
        "/api/tags/",
        &json!({ "name": "Fits", "match": "pelican", "matching_algorithm": 1 }),
    );
    let content = format!("a pelican and {text}");
    let task = ada.upload("a.txt", content.as_bytes()).unwrap();
    assert_eq!(ada.end_of(&task, SOON)["status"], "SUCCESS");
    // Whoever has the address of a public link can read the document.
    let document = ada.json("/api/documents/", &[])["results"][0]["id"].clone();
    ada.create("/api/share_links/", &json!({ "document": document }));
    let link = ada.json("/api/share_links/", &[])["results"][0]["slug"].clone();
    let link = link.as_str().unwrap();
    for path in [format!("/share/{link}"), format!("/share/{link}x")] {
        let answer = send(address, &format!("GET {path}"), "", "");
        assert!(
            answer.contains("pelican") || answer.contains("sharelink"),
            "{answer}"
        );
    }
    secrets.push(link.to_owned());
    let query: String = byte_serialize(text.as_bytes()).collect();
    ada.get(&format!("/api/documents/?query={query}"), &[]);
    secrets.push(text);

    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let log = all(&folder(&installation));
    // The messages about all of it are there.
    for part in [
        "Login failed",
        "AUTHENTICATIONFAILED",
        "[hidden]",
        "\"Fits\" fits",
    ] {
        assert!(log.contains(part), "{part}: {log}");
    }
    for (number, secret) in secrets.iter().enumerate() {
        assert!(!reveals(&log, secret), "the secret {number} is in the log");
    }
    assert!(
        !log.contains("BEGIN IMMEDIATE") && !log.contains("sqlx"),
        "{log}"
    );
}

/// PostgreSQL repeats a refused row in the details of its error.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_text_that_the_database_refuses_is_not_in_the_files_with_postgres() {
    let (database, mut installation) = installation_with(System::Postgres).await;
    let server = installation.start();
    let ada = installation.client(&server);
    let refuse = "ALTER TABLE depaper_document_texts ADD CHECK (content NOT LIKE '%pelican%')";
    database.run_sql(refuse).await;
    let text = uuid::Uuid::new_v4().simple().to_string();
    let content = format!("{text} is a pelican");
    let task = ada.upload("a.txt", content.as_bytes()).unwrap();
    assert_eq!(ada.end_of(&task, SOON)["status"], "FAILURE");
    let log = all(&folder(&installation));
    assert!(log.contains("the database refuses an import: "), "{log}");
    // Another thread says this one, a little later.
    let what = "removed a file of an unfinished import";
    let lines = lines_with(&ada, "paperless", what).await;
    let line = lines.iter().find(|line| line.contains(what)).unwrap();
    let id = format!("[DEBUG] [paperless.consumer] [{}] ", &task[..8]);
    assert!(line.contains(&id), "{line}");
    assert!(
        !reveals(&log, &text),
        "the text of the document is in the log"
    );
}

/// `cargo xtask check` looks for the passwords of all tests in the output and in the log files
/// of the program, and in its answers. Here is a text that it has to find in all of them.
#[tokio::test]
async fn the_search_for_secrets_reads_the_console_the_files_and_the_answers() {
    let (_database, mut installation) = installation().await;
    let server = installation.start();
    let ada = installation.client(&server);
    for place in [Place::Console, Place::LogFiles, Place::Answers] {
        let name = uuid::Uuid::new_v4().simple().to_string();
        depaper_test_records::plant(place, &name);
        // The log names the user as somebody has typed it.
        let refused = get_with(
            &ada.address,
            "/api/tags/",
            &basic(&name, &random_password()),
        );
        assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");
        server.wait_for(&name);
        ada.create("/api/tags/", &json!({ "name": name }));
    }
}

#[tokio::test]
async fn the_server_works_without_log_files() {
    let (_database, mut installation) = installation().await;
    let place = installation.folder.path().join("file");
    fs::write(&place, "").unwrap();
    installation.command.env("PAPERLESS_LOGGING_DIR", &place);
    let server = installation.start();
    let line = server.wait_for("Depaper cannot write log files in the folder ");
    assert!(line.contains("PAPERLESS_LOGGING_DIR"), "{line}");
    let ada = installation.client(&server);
    let (status, _) = ada.get("/api/logs/mail/", &[]);
    assert!([404, 500].contains(&status), "{status}");
}

/// A wrong path must not become a new folder with an empty archive.
#[tokio::test]
async fn a_missing_data_folder_stays_missing() {
    let database = TestDatabase::create(System::Sqlite).await;
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("data");
    let mut command = program("serve", &database.settings);
    command
        .env("PAPERLESS_DATA_DIR", &data)
        .env("PAPERLESS_LOGGING_DIR", data.join("log"));
    let mut server = Server::run(&mut command);
    assert!(!server.wait_for_end().success());
    assert!(!data.exists());
}

/// `depaper check` promises to change nothing.
#[tokio::test]
async fn a_check_writes_no_files() {
    let (_database, mut installation) = installation().await;
    let folder = folder(&installation);
    let program = installation.command.get_program().to_owned();
    let mut check = std::process::Command::new(program);
    for (name, value) in installation.command.get_envs() {
        check.env(name, value.unwrap());
    }
    let mut check = Server::run(check.arg("check"));
    assert!(check.wait_for_end().success());
    assert!(!folder.exists() && !folder.parent().unwrap().exists());
    installation.start().wait_for("listening on ");
    let value: Value = json!(fs::read_dir(&folder).unwrap().count());
    assert_eq!(value, 2, "the lock and the log of the application");
}
