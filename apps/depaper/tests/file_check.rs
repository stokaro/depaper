//! The check of the stored files, as a person starts it: with the command, by the schedule, and
//! over the API.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
#[path = "../../../crates/core/tests/common/files.rs"]
mod files;
#[allow(dead_code)]
mod program;

use std::fs;
use std::process::{Command, Stdio};

use common::{NewDocument, Test, TestDatabase};
use depaper_database::sea_query::{Alias, Order, Query};
use depaper_database::{DatabaseSettings, System};
use depaper_storage::Folder;
use files::Files;
use program::{MEDIA, Server, basic, exchange, program};
use serde_json::{Value, json};

struct Archive {
    settings: DatabaseSettings,
    test: Test,
    files: Files,
}

impl Archive {
    async fn new() -> Self {
        let database = TestDatabase::create(System::Sqlite).await;
        let settings = database.settings.clone();
        let archive = Self {
            settings,
            test: Test::new(database).await,
            files: Files::new(),
        };
        for title in ["thumbnail", "original", "archive", "whole"] {
            let database = &archive.test.database;
            let id = NewDocument::titled(title).insert(database).await;
            let name = format!("{title}.pdf");
            archive.files.give(database, id, &name).await;
        }
        archive
    }

    /// As somebody does it who wants to see whether the check works.
    fn damage(&self) {
        let path = |folder, name| self.files.path(folder, name);
        let thumbnail = path(Folder::Thumbnails, "0000001.webp");
        fs::rename(&thumbnail, thumbnail.with_extension("old")).unwrap();
        self.files
            .write(Folder::Originals, "original.pdf", "Originals of 2+");
        fs::remove_file(path(Folder::ArchiveFiles, "0000003.pdf")).unwrap();
        self.files.write(Folder::Originals, "orphan.txt", "x");
    }

    fn program(&self, command: &str) -> Command {
        let mut program = program(command, &self.settings);
        program.env(MEDIA, self.files.root().join("media"));
        program
    }

    /// The exit code, the table, and the messages.
    fn check(&self, arguments: &[&str]) -> (Option<i32>, String, String) {
        let mut command = self.program("document_sanity_checker");
        let output = command
            .args(arguments)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.code(),
            text(output.stdout),
            text(output.stderr),
        )
    }

    async fn last_task(&self) -> (String, String, Value) {
        let tasks = Query::select()
            .columns(["trigger_source", "status", "result"].map(Alias::new))
            .from(Alias::new("depaper_tasks"))
            .order_by(Alias::new("id"), Order::Desc)
            .limit(1)
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        let task: (String, String, String) = connection.fetch_one(&tasks).await.unwrap();
        (task.0, task.1, serde_json::from_str(&task.2).unwrap())
    }
}

#[tokio::test]
async fn the_command_prints_a_table() {
    let archive = Archive::new().await;
    let (code, table, log) = archive.check(&["--no-progress-bar", "--fail-on-errors"]);
    assert_eq!(
        (code, &*table),
        (Some(0), "No problems found. 4 documents checked.\n"),
        "{log}"
    );

    archive.damage();
    let (code, table, log) = archive.check(&[]);
    assert_eq!(code, Some(0), "{log}");
    let lines: Vec<_> = table.lines().collect();
    let path = |name: &str| format!("{:?}", archive.files.documents().join(name));
    assert_eq!(lines[0], "Level        Document      Problem");
    let missing = "error        #1 thumbnail  the thumbnail is missing: ";
    assert_eq!(
        lines[1],
        format!("{missing}{}", path("depaper-thumbnails/0000001.webp"))
    );
    assert!(
        lines[2].starts_with("error        #2 original   the original is damaged or was changed: ")
    );
    assert!(lines[3].starts_with("error        #3 archive    the archive file is missing: "));
    let stray = "warning      (global)      this file belongs to nothing: ";
    assert_eq!(
        lines[4],
        format!("{stray}{}", path("depaper-thumbnails/0000001.old"))
    );
    assert_eq!(lines[5], format!("{stray}{}", path("originals/orphan.txt")));
    assert_eq!(lines[6], "");
    assert_eq!(
        lines[7],
        "3 documents have errors, 0 documents have warnings, 0 documents have information, and there \
         are 2 global warnings; 4 documents checked."
    );
    assert_eq!(lines.len(), 8, "{table}");

    // A script can ask for another end.
    let (code, again, log) = archive.check(&["--fail-on-errors"]);
    assert_eq!((code, again), (Some(1), table), "{log}");
}

/// Nobody can say anything about files on a disk that is not there.
#[tokio::test]
async fn a_check_that_is_not_possible_fails() {
    let archive = Archive::new().await;
    let documents = archive.files.documents();
    fs::rename(&documents, documents.with_file_name("away")).unwrap();
    let (code, table, log) = archive.check(&[]);
    assert_eq!((code, &*table), (Some(1), ""), "{log}");
    assert!(log.contains("originals"), "{log}");
}

const DAMAGED: &str = "3 documents have errors, 0 documents have warnings, 0 documents have \
                       information, and there are 2 global warnings; 4 documents checked";

fn numbers() -> Value {
    json!({
        "documents_checked": 4,
        "documents_with_errors": 3,
        "documents_with_warnings": 0,
        "documents_with_information": 0,
        "global_warnings": 2,
    })
}

/// Nobody waits a week here. Instead, the check was due while the server was off.
#[tokio::test]
async fn a_run_of_the_schedule_fails_if_there_is_damage() {
    let archive = Archive::new().await;
    let mut serve = archive.program("serve");
    let mut server = Server::run(&mut serve);
    server.wait_for("listening on ");
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let due =
        "UPDATE depaper_job_runs SET due_at = due_at - 14 * 86400000000 WHERE job = 'sanity_check'";

    for is_damaged in [false, true] {
        if is_damaged {
            archive.damage();
        }
        archive.test.sql(due).await;
        let mut server = Server::run(&mut serve);
        let end = if is_damaged {
            "a task failed: "
        } else {
            "a task succeeded"
        };
        let (log, message) = server.read_until(end);
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        let (trigger, status, mut result) = archive.last_task().await;
        assert_eq!(trigger, "scheduled");
        if !is_damaged {
            assert_eq!(
                (&*status, &result["documents_checked"]),
                ("success", &json!(4)),
                "{log}"
            );
            assert!(
                log.contains("the check of the files found no problem in 4 documents"),
                "{log}"
            );
            continue;
        }
        assert_eq!(status, "failure", "{log}");
        assert!(message.contains(DAMAGED), "{message}");
        let object = result.as_object_mut().unwrap();
        assert_eq!(object.remove("error_type").unwrap(), "SanityCheckFailed");
        let message = object.remove("error_message").unwrap();
        assert_eq!(message, format!("{DAMAGED}. The log names each problem."));
        assert_eq!(result, numbers());
        for text in [
            r#"title="thumbnail""#,
            "the thumbnail is missing: ",
            r#"title="original""#,
            "the original is damaged or was changed: ",
            r#"title="archive""#,
            "the archive file is missing: ",
            "originals/orphan.txt",
            DAMAGED,
        ] {
            assert!(log.contains(text), "{text}: {log}");
        }
        assert!(!log.contains(r#"title="whole""#), "{log}");
    }
}

/// Whoever starts it by hand looks at the result, so damage is no failure of the task. This also
/// works without a schedule.
#[tokio::test]
async fn a_superuser_can_start_a_check() {
    let archive = Archive::new().await;
    archive.damage();
    let mut serve = archive.program("serve");
    let password = common::random_password();
    serve
        .env("PAPERLESS_SANITY_TASK_CRON", "disable")
        .env("PAPERLESS_ADMIN_USER", "admin")
        .env("PAPERLESS_ADMIN_PASSWORD", &password);
    let server = Server::run(&mut serve);
    let address = server.wait_for("listening on ");
    let headers = [
        ("Content-Type", "application/json"),
        ("Accept", "application/json; version=10"),
        ("Authorization", &basic("admin", &password)),
    ];
    let content = br#"{"task_type":"sanity_check"}"#;
    let answer = exchange(&address, "POST /api/tasks/run/", &headers, content);
    let (code, answer) = answer.unwrap();
    assert_eq!(code, 200, "{}", String::from_utf8_lossy(&answer));
    let (log, _) = server.read_until("a task succeeded");
    assert!(
        log.contains("the original is damaged or was changed: "),
        "{log}"
    );
    let (trigger, status, result) = archive.last_task().await;
    assert_eq!(
        (&*trigger, &*status, result),
        ("manual", "success", numbers())
    );
}
