//! The log files through the API. `apps/depaper/tests/log_files.rs` has the tests of
//! what the server writes into them.

mod common;

use std::fs;

use common::{Server, TestDatabase, User};
use depaper_database::System;
use serde_json::{Value, json};

const LIST: &str = "/api/logs/";

/// A server with an empty folder for its log files. It writes nothing there.
async fn server(folder: &tempfile::TempDir) -> Server {
    let place = folder.path().to_str().unwrap();
    let variables = [("PAPERLESS_LOGGING_DIR", place)];
    Server::with(TestDatabase::create(System::Sqlite).await, &variables).await
}

async fn mark<'a>(server: &'a Server, name: &str, is_staff: bool, is_superuser: bool) -> User<'a> {
    let user = server.user(name, &[]).await;
    let update = format!(
        "UPDATE depaper_users SET is_staff = {is_staff}, is_superuser = {is_superuser} \
         WHERE username = '{name}'"
    );
    server.test.sql(&update).await;
    user
}

#[tokio::test]
async fn an_administrator_reads_the_last_lines() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&folder).await;
    let ada = mark(&server, "ada", true, false).await;
    assert_eq!(ada.get(LIST).await.ok(), &json!([]));
    ada.get("/api/logs/mail/").await.refused(404);

    let write = |name: &str, text: &str| fs::write(folder.path().join(name), text).unwrap();
    write("celery.log", "");
    write("paperless.log", "one\n  two  \nthe \"third\" ü\n");
    write("paperless.log.1", "older\n");
    write("other.log", "secret\n");
    assert_eq!(ada.get(LIST).await.ok(), &json!(["paperless", "celery"]));
    let all = json!(["one", "  two", "the \"third\" ü"]);
    let answer = ada.get("/api/logs/paperless/").await;
    assert_eq!(answer.ok(), &all);
    assert_eq!(answer.header("content-type"), "application/json");
    for (limit, first) in [("1", 2), ("2", 1), ("3", 0), ("4", 0), ("9000000000000", 0)] {
        let answer = ada
            .get(&format!("/api/logs/paperless/?limit={limit}"))
            .await;
        assert_eq!(
            answer.ok(),
            &json!(all.as_array().unwrap()[first..]),
            "{limit}"
        );
    }
    assert_eq!(ada.get("/api/logs/celery/").await.ok(), &json!([]));
    assert_eq!(ada.get("/api/logs/celery/?limit=5").await.ok(), &json!([]));
}

#[tokio::test]
async fn a_large_file_arrives_complete() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&folder).await;
    let ada = mark(&server, "ada", true, false).await;
    let lines: Vec<_> = (0..40_000)
        .map(|number| format!("the line {number}"))
        .collect();
    fs::write(folder.path().join("mail.log"), lines.join("\n") + "\n").unwrap();
    assert!(ada.get("/api/logs/mail/").await.ok() == &json!(lines));
    let last = ada.get("/api/logs/mail/?limit=20000").await;
    assert!(last.ok() == &json!(lines[20_000..]));
}

#[tokio::test]
async fn a_wrong_number_or_name_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&folder).await;
    let ada = mark(&server, "ada", true, false).await;
    for name in ["paperless.log", "db.sqlite3"] {
        fs::write(folder.path().join(name), "a line\n").unwrap();
    }
    for limit in ["0", "-1", "", "abc", "1.5", "99999999999999999999"] {
        let answer = ada
            .get(&format!("/api/logs/paperless/?limit={limit}"))
            .await;
        answer.wrong(&["limit"]);
        assert!(answer.json["limit"].is_string(), "{}", answer.text);
    }
    for name in [
        "nosuch",
        "paperless.log",
        "Paperless",
        "db.sqlite3",
        "..%2Fdb",
        "..",
        "%2Fetc%2Fpasswd",
        "paperless%00",
    ] {
        ada.get(&format!("/api/logs/{name}/")).await.refused(404);
    }
}

/// The lines have the names of files and documents of all users.
#[tokio::test]
async fn only_staff_reads_the_logs() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&folder).await;
    fs::write(folder.path().join("paperless.log"), "a line\n").unwrap();
    let everything = ["view_system_monitoring", "view_logentry", "view_document"];
    let monitor = server.user("monitor", &everything).await;
    let root = mark(&server, "root", false, true).await;
    for path in [LIST, "/api/logs/paperless/", "/api/logs/nosuch/"] {
        for user in [&monitor, &root] {
            let answer = user.get(path).await;
            answer.refused(403);
            assert_eq!(answer.json["detail"], "Only staff can see this.", "{path}");
        }
        server.get(path).send().await.refused(401);
    }
    let staff = mark(&server, "staff", true, false).await;
    assert_eq!(staff.get(LIST).await.ok(), &json!(["paperless"]));
    for method in ["POST", "PUT", "PATCH", "DELETE"] {
        for path in [LIST, "/api/logs/paperless/"] {
            staff.send(method, path, Value::Null).await.refused(405);
        }
    }
}

/// The disk can have a mistake, and nobody must take an empty list for the truth.
#[tokio::test]
async fn a_file_that_cannot_be_read_is_no_empty_log() {
    let folder = tempfile::tempdir().unwrap();
    let server = server(&folder).await;
    let ada = mark(&server, "ada", true, false).await;
    fs::create_dir(folder.path().join("mail.log")).unwrap();
    for path in ["/api/logs/mail/", "/api/logs/mail/?limit=5"] {
        let answer = ada.get(path).await;
        answer.refused(500);
        let detail = answer.json["detail"].as_str().unwrap();
        assert!(detail.contains("console"), "{path}: {detail}");
    }
}
