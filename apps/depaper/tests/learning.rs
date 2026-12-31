//! The server learns from its documents by itself, and with a command. `automatic.rs` has
//! the tests for what it learns.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "../../../crates/core/tests/common/documents.rs"]
mod documents;
#[allow(dead_code)]
mod program;

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use common::{TestDatabase, prepare, ptah, random_password};
use depaper_database::Database;
use depaper_storage::{Folder, default_name};
use documents::{NewDocument, NewFile};
use program::{MEDIA, Server, basic, exchange, get_with, program};
use serde_json::{Value, json};

/// All commands of a test belong to one installation, so they have the same key.
fn command(test: &TestDatabase, key: &str, name: &str) -> Command {
    // The usual schedule begins each hour, and then the task of a test can be from there.
    let hour = (jiff::Timestamp::now().as_second() / 3600 + 12) % 24;
    let mut command = program(name, &test.settings);
    command
        .env("PAPERLESS_TRAIN_TASK_CRON", format!("0 {hour} * * *"))
        .env("PAPERLESS_SECRET_KEY", key)
        .env(MEDIA, test.directory.path())
        .env("PAPERLESS_DATA_DIR", test.directory.path());
    command
}

/// Runs the training to its end. Returns the exit code with all output.
fn learn(test: &TestDatabase, key: &str) -> (Option<i32>, String) {
    let mut command = command(test, key, "document_create_classifier");
    let output = command.stdin(Stdio::null()).output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

fn model(test: &TestDatabase) -> PathBuf {
    test.directory.path().join("classification_model.depaper")
}

/// Two documents, and a tag with the automatic matching for one of them.
async fn two_documents(test: &TestDatabase, database: &Database) {
    for (id, name, is_inbox, algorithm) in [(1, "power", "FALSE", 6), (2, "inbox", "TRUE", 0)] {
        test.run_sql(&format!(
            "INSERT INTO depaper_tags (id, name, name_sort, name_fold, color, is_inbox_tag, \
             match_text, match_algorithm, match_ignores_case) \
             VALUES ({id}, '{name}', '{name}', '{name}', '', {is_inbox}, '', {algorithm}, TRUE)"
        ))
        .await;
    }
    for (text, tags) in [
        ("Invoice for the electricity in May", vec![1]),
        ("Soup with leek and potatoes", vec![]),
    ] {
        let file = NewFile {
            text: text.into(),
            ..Default::default()
        };
        let document = NewDocument {
            tags,
            file,
            ..Default::default()
        };
        let id = document.insert(database).await;
        // Without its files, the server takes the folder for a wrong one.
        let originals = test.directory.path().join(Folder::Originals.path());
        fs::create_dir_all(&originals).unwrap();
        fs::write(originals.join(default_name(id, ".pdf")), text).unwrap();
    }
}

on_every_system! {
    async fn retagging_previews_a_learned_tag_without_refreshing_the_model(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, env!("CARGO_PKG_VERSION")).await.unwrap();
        two_documents(&test, &database).await;
        let key = random_password();
        let (code, log) = learn(&test, &key);
        assert_eq!(code, Some(0), "{log}");
        let mut files = vec![];
        for entry in fs::read_dir(model(&test)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(10);
                fs::File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
                files.push((path, old));
            }
        }
        assert!(!files.is_empty());
        for _ in 0..2 {
            let file = NewFile {
                text: "Invoice for the electricity in May".into(),
                ..Default::default()
            };
            NewDocument { file, tags: vec![2], ..Default::default() }.insert(&database).await;
        }
        let output = command(&test, &key, "document_retagger")
            .args(["-T", "-i", "--suggest"]).output().unwrap();
        let log = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
        assert!(output.status.success(), "{log}");
        assert!(log.contains("Tags | add 2 | remove 0"), "{log}");
        assert!(log.contains("power"), "{log}");
        for (path, old) in files {
            assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), old);
        }
    }

    async fn the_command_learns_and_says_what_it_did(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, env!("CARGO_PKG_VERSION")).await.unwrap();
        let key = random_password();
        let (code, text) = learn(&test, &key);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains("nothing to learn: no label uses the automatic matching"), "{text}");

        two_documents(&test, &database).await;
        let (code, text) = learn(&test, &key);
        assert_eq!(code, Some(0), "{text}");
        for words in [
            "reading the documents: 0 of 2 are left",
            "learned 1 label from 2 documents, in ",
        ] {
            assert!(text.contains(words), "{words}: {text}");
        }
        let written = fs::metadata(model(&test)).unwrap().modified().unwrap();
        let (code, text) = learn(&test, &key);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains("nothing has changed since the last time"), "{text}");

        test.run_sql("INSERT INTO depaper_document_tags (document_id, tag_id) VALUES (1, 2), (2, 2)").await;
        let (code, text) = learn(&test, &key);
        assert_eq!(code, Some(1), "{text}");
        assert!(text.contains("no document in the archive is without an inbox tag"), "{text}");
        assert_eq!(fs::metadata(model(&test)).unwrap().modified().unwrap(), written);
    }

    async fn the_server_begins_to_learn_after_its_first_start(test: TestDatabase) {
        let database = prepare(&test.settings, &ptah().await, env!("CARGO_PKG_VERSION")).await.unwrap();
        two_documents(&test, &database).await;
        let (key, password) = (random_password(), random_password());
        let mut create = command(&test, &key, "createsuperuser");
        create.args(["--noinput", "--username", "anna"]).env("DJANGO_SUPERUSER_PASSWORD", &password);
        assert!(create.stdin(Stdio::null()).output().unwrap().status.success());

        let mut serve = command(&test, &key, "serve");
        let mut server = Server::run(&mut serve);
        let address = server.wait_for("listening on ");
        server.wait_for("learned 1 label from 2 documents");
        assert!(model(&test).exists());

        // An administrator can start it too. Nothing has changed.
        let credential = basic("anna", &password);
        let tasks = || {
            let answer = get_with(&address, "/api/tasks/?task_type=train_classifier", &credential);
            let (_, content) = answer.split_once("\r\n\r\n").unwrap();
            let answer: Value = serde_json::from_str(content).unwrap();
            answer["results"].as_array().unwrap_or_else(|| answer.as_array().unwrap()).clone()
        };
        let start = json!({ "task_type": "train_classifier" }).to_string();
        let headers = [("Authorization", &*credential), ("Content-Type", "application/json")];
        let answer = exchange(&address, "POST /api/tasks/run/", &headers, start.as_bytes());
        assert_eq!(answer.unwrap().0, 200);
        for _ in 0..100 {
            if tasks().iter().all(|task| task["status"] == "success") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let tasks = tasks();
        let triggers: Vec<_> = tasks.iter().map(|task| task["trigger_source"].as_str().unwrap()).collect();
        assert_eq!(triggers, ["manual", "system"], "{tasks:?}");
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        // The next start has a model already. Its schedule was due meanwhile, and it adds a
        // task only if there is something new.
        let due = "UPDATE depaper_job_runs SET due_at = due_at - 2 * 86400000000";
        for (tag, expected) in [(None, false), (Some(1), true)] {
            if let Some(tag) = tag {
                test.run_sql(&format!(
                    "INSERT INTO depaper_document_tags (document_id, tag_id) VALUES (2, {tag})"
                )).await;
            }
            test.run_sql(due).await;
            let mut serve = command(&test, &key, "serve");
            let mut server = Server::run(&mut serve);
            server.wait_for("listening on ");
            tokio::time::sleep(Duration::from_secs(7)).await;
            server.signal("-TERM");
            assert!(server.wait_for_end().success());
            let log = server.rest_of_log();
            assert_eq!(log.contains("train_classifier"), expected, "{log}");
        }
    }
}
