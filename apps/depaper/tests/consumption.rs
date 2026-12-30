//! The consumption folder of a server, and the command that does the same.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod installation;
#[allow(dead_code)]
mod program;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::TestDatabase;
use depaper_database::System;
use installation::{Client, Installation, SOON};
use program::{Server, failure, get, program};
use serde_json::{Value, json};

const FOLDER: &str = "PAPERLESS_CONSUMPTION_DIR";

#[test]
fn a_streamed_answer_is_complete_only_after_the_last_chunk() {
    let reply = b"2\r\nab\r\nA\r\n0123456789\r\n0\r\n\r\n";
    assert_eq!(program::chunks(reply).unwrap(), b"ab0123456789");
    for cut in 0..reply.len() {
        assert_eq!(program::chunks(&reply[..cut]), None, "{cut}");
    }
}
const DELAY: Duration = Duration::from_millis(500);

/// Bytes that have no known type.
const NOISE: [u8; 6] = [0x81, 0x9e, 0x03, 0xf5, 0x00, 0xc4];

/// An installation with a consumption folder.
fn installation(database: &TestDatabase) -> (Installation, PathBuf) {
    let mut installation = Installation::new(&database.settings);
    let folder = installation.folder.path().join("consume");
    fs::create_dir(&folder).unwrap();
    installation.command.env(FOLDER, &folder).env(
        "PAPERLESS_CONSUMER_STABILITY_DELAY",
        DELAY.as_secs_f64().to_string(),
    );
    // Without notifications the default 45-second pause outlasts the wait for a log line.
    #[cfg(not(target_os = "linux"))]
    installation
        .command
        .env("PAPERLESS_CONSUMER_POLLING_INTERVAL", "0.1");
    (installation, folder)
}

fn put(folder: &Path, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
    let path = folder.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    path
}

/// Waits until so many imports have ended, and returns all of them.
fn ended(client: &Client, count: usize) -> Vec<Value> {
    let start = Instant::now();
    loop {
        let tasks = client.tasks();
        let has_ended =
            |task: &&Value| !matches!(task["status"].as_str(), Some("pending" | "started"));
        if tasks.len() >= count && tasks.iter().filter(has_ended).count() == tasks.len() {
            assert_eq!(tasks.len(), count, "{tasks:#?}");
            return tasks;
        }
        assert!(start.elapsed() < SOON, "{tasks:#?}");
        sleep(Duration::from_millis(50));
    }
}

/// The same without a pause, for a test that wants the next moment.
fn ended_soon(client: &Client, count: usize) -> Vec<Value> {
    let start = Instant::now();
    loop {
        let tasks = client.tasks();
        let successes = tasks.iter().filter(|task| task["status"] == "success");
        if successes.count() >= count {
            return tasks;
        }
        assert!(start.elapsed() < SOON, "{tasks:#?}");
        sleep(Duration::from_millis(5));
    }
}

/// Longer than a watcher needs for a file.
fn wait_in_vain() {
    sleep(DELAY * 4);
}

fn is_gone(path: &Path) -> bool {
    let start = Instant::now();
    while path.exists() && start.elapsed() < SOON {
        sleep(Duration::from_millis(20));
    }
    !path.exists()
}

/// The names of the tags of a document, in their order.
fn tags(client: &Client, document: &Value) -> Vec<String> {
    let document = client.json(&format!("/api/documents/{document}/"), &[]);
    let tags = document["tags"].as_array().unwrap().iter();
    let mut names: Vec<_> = tags
        .map(|tag| {
            let tag = client.json(&format!("/api/tags/{tag}/"), &[]);
            assert_eq!(tag["owner"], Value::Null);
            tag["name"].as_str().unwrap().to_owned()
        })
        .collect();
    names.sort();
    names
}

/// Runs a command to its end. Returns the exit code and the log.
fn run(command: &mut Command) -> (Option<i32>, String) {
    let output = command.stdin(Stdio::null()).output().unwrap();
    let log = String::from_utf8(output.stderr).unwrap();
    (output.status.code(), log)
}

fn import_script(place: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::write(place, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(place, fs::Permissions::from_mode(0o700)).unwrap();
}

#[tokio::test]
async fn import_scripts_run_only_after_approval_and_keep_the_unedited_input() {
    let database = TestDatabase::create(System::Sqlite).await;
    let (mut installation, folder) = installation(&database);
    let path = installation.folder.path().join("before import");
    import_script(
        &path,
        r#"
test "$#" = 0
test -z "${PAPERLESS_SECRET_KEY+x}"
test -z "${PAPERLESS_ADMIN_PASSWORD+x}"
test -n "$TASK_ID"
test "${DOCUMENT_WORKING_PATH##*/}" = "a; touch x.txt"
cmp "$DOCUMENT_SOURCE_PATH" "$DOCUMENT_WORKING_PATH"
printf 'After the script' > "$DOCUMENT_WORKING_PATH"
"#,
    );
    installation
        .command
        .env("PAPERLESS_PRE_CONSUME_SCRIPT", &path);
    let mut server = installation.start();
    let user = installation.client(&server);
    let source = put(&folder, "a; touch x.txt", "Before approval");
    let first = &ended(&user, 1)[0];
    assert_eq!(first["status"], "success", "{first:#}");
    let document = &first["related_document_ids"][0];
    assert_eq!(
        user.json(&format!("/api/documents/{document}/"), &[])["content"],
        "Before approval"
    );
    assert!(is_gone(&source));
    server.signal("-TERM");
    assert!(server.wait_for_end().success());

    installation
        .command
        .env("DEPAPER_ENABLE_CONSUME_SCRIPTS", "true");
    let mut server = installation.start();
    let user = installation.client(&server);
    let source = put(&folder, "a; touch x.txt", "The first version");
    let second = &ended(&user, 2)[1];
    assert_eq!(second["status"], "success", "{second:#}");
    let document = &second["related_document_ids"][0];
    let get = |path: String| user.get(&path, &[]);
    let stored = get(format!("/api/documents/{document}/download/?original=true"));
    assert_eq!(stored, (200, b"After the script".to_vec()));
    assert_eq!(
        user.json(&format!("/api/documents/{document}/"), &[])["content"],
        "After the script"
    );
    let saved = get(format!("/api/tasks/{}/original/", second["id"]));
    assert_eq!(saved, (200, b"The first version".to_vec()));
    assert!(is_gone(&source));

    import_script(
        &path,
        "printf 'A discarded edit' > \"$DOCUMENT_WORKING_PATH\"; exit 3",
    );
    let failed = put(&folder, "failed.txt", "Do not lose this");
    let task = &ended(&user, 3)[2];
    assert_eq!(task["status"], "failure", "{task:#}");
    assert!(
        task["result_data"].to_string().contains("exit code 3"),
        "{task:#}"
    );
    assert_eq!(fs::read(&failed).unwrap(), b"Do not lose this");
    assert_eq!(user.json("/api/documents/", &[])["count"], 2);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

#[tokio::test]
async fn import_scripts_refuse_missing_programs_and_invalid_output() {
    let database = TestDatabase::create(System::Sqlite).await;
    let (mut installation, folder) = installation(&database);
    let script = installation.folder.path().join("pre");
    installation
        .command
        .env("DEPAPER_ENABLE_CONSUME_SCRIPTS", "true")
        .env("PAPERLESS_PRE_CONSUME_SCRIPT", &script);
    let mut server = installation.start();
    let user = installation.client(&server);
    let id = user.upload("missing.txt", b"Keep the upload").unwrap();
    let record = user.end_of(&id, SOON);
    assert_eq!(record["status"], "FAILURE");
    let tasks = user.tasks();
    let error = &tasks[0]["result_data"]["error_message"];
    assert!(
        error
            .as_str()
            .unwrap()
            .contains("PAPERLESS_PRE_CONSUME_SCRIPT"),
        "{error}"
    );
    assert_eq!(installation.uploads(), 1);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());

    import_script(
        &script,
        r#"
case "$DOCUMENT_WORKING_PATH" in
    *link.txt)
        mv "$DOCUMENT_WORKING_PATH" "$TMPDIR/safe.txt"
        ln -s "$TMPDIR/safe.txt" "$DOCUMENT_WORKING_PATH" ;;
    *format.txt)
        printf '%%PDF-1.6\n%%EOF\n' > "$DOCUMENT_WORKING_PATH" ;;
esac"#,
    );
    let mut server = installation.start();
    let user = installation.client(&server);
    for (number, name) in ["link.txt", "format.txt"].iter().enumerate() {
        let path = put(&folder, name, "A new letter");
        let task = &ended(&user, number + 2)[number + 1];
        assert_eq!(task["status"], "failure", "{task:#}");
        let reason = task["result_data"]["error_message"].as_str().unwrap();
        assert!(reason.contains("PAPERLESS_PRE_CONSUME_SCRIPT"), "{reason}");
        assert_eq!(fs::read_to_string(path).unwrap(), "A new letter");
    }
    assert_eq!(user.json("/api/documents/", &[])["count"], 0);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

#[tokio::test]
async fn import_scripts_preserve_the_supplied_file_across_a_backup_and_restore() {
    let first = TestDatabase::create(System::Sqlite).await;
    let (mut old, _) = installation(&first);
    let path = old.folder.path().join("correct");
    import_script(&path, "printf 'Revised' > \"$DOCUMENT_WORKING_PATH\"");
    old.command
        .env("PAPERLESS_PRE_CONSUME_SCRIPT", path)
        .env("DEPAPER_ENABLE_CONSUME_SCRIPTS", "true");
    let mut server = old.start();
    let user = old.client(&server);
    user.upload("notice.txt", b"Submitted").unwrap();
    let task = &ended(&user, 1)[0];
    assert_eq!(task["status"], "success", "{task:#}");
    let document = &task["related_document_ids"][0];
    server.signal("-TERM");
    assert!(server.wait_for_end().success());

    let target = tempfile::tempdir().unwrap();
    let copy = |name, db: &TestDatabase, site: &Installation| {
        let mut command = program(name, &db.settings);
        for (name, value) in site.command.get_envs() {
            if let Some(value) = value
                && matches!(
                    name.to_str(),
                    Some(
                        "PAPERLESS_MEDIA_ROOT"
                            | "PAPERLESS_CONSUMPTION_DIR"
                            | "PAPERLESS_SECRET_KEY"
                            | "PAPERLESS_SCRATCH_DIR"
                    )
                )
            {
                command.env(name, value);
            }
        }
        let (code, log) = run(command.arg(target.path()));
        assert_eq!(code, Some(0), "{log}");
    };
    copy("document_exporter", &first, &old);
    let second = TestDatabase::create(System::Sqlite).await;
    let (mut new, _) = installation(&second);
    copy("document_importer", &second, &new);
    let mut server = new.start();
    let user = old.client(&server);
    let task = &ended(&user, 1)[0];
    let path = format!("/api/tasks/{}/original/", task["id"]);
    assert_eq!(user.get(&path, &[]), (200, b"Submitted".to_vec()));
    let path = format!("/api/documents/{document}/download/?original=true");
    assert_eq!(user.get(&path, &[]), (200, b"Revised".to_vec()));
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

#[tokio::test]
async fn import_scripts_report_an_after_failure_without_retrying_the_import() {
    let database = TestDatabase::create(System::Sqlite).await;
    let (mut installation, folder) = installation(&database);
    let script = installation.folder.path().join("after import");
    let report = installation.folder.path().join("receipt");
    import_script(
        &script,
        r#"
test -r "$DOCUMENT_SOURCE_PATH"
test -s "$DOCUMENT_THUMBNAIL_PATH"
test "$DOCUMENT_ARCHIVE_PATH" = None
test "$DOCUMENT_CORRESPONDENT" = None
test "$DOCUMENT_TYPE" = None
test -z "$DOCUMENT_OWNER"
test -z "$DOCUMENT_TAGS"
test -z "${PAPERLESS_SECRET_KEY+x}"
test -n "$DOCUMENT_CREATED"
test -n "$DOCUMENT_MODIFIED"
test -n "$DOCUMENT_ADDED"
test -n "$DOCUMENT_FILE_NAME"
test "$DOCUMENT_ORIGINAL_FILENAME" = 'Mail.txt'
test "$DOCUMENT_THUMBNAIL_URL" = "/api/documents/$DOCUMENT_ID/thumb/"
test "$DOCUMENT_DOWNLOAD_URL" = "/api/documents/$DOCUMENT_ID/download/"
printf '%s %s' "$TASK_ID" "$DOCUMENT_ID" > "$RECEIPT"
for path in "$DOCUMENT_SOURCE_PATH" "$DOCUMENT_THUMBNAIL_PATH"; do
    case "$path" in
        "$TMPDIR"/*) printf 'Accidental edit' > "$path" ;;
        *) exit 26 ;;
    esac
done
exit 4"#,
    );
    installation
        .command
        .env("DEPAPER_ENABLE_CONSUME_SCRIPTS", "true")
        .env("PAPERLESS_POST_CONSUME_SCRIPT", &script)
        .env("DEPAPER_CONSUME_SCRIPT_ENV", "RECEIPT,PAPERLESS_SECRET_KEY")
        .env("RECEIPT", &report);
    let mut server = installation.start();
    let user = installation.client(&server);
    let source = put(&folder, "Mail.txt", "The delivery");
    let first = &ended(&user, 1)[0];
    assert_eq!(first["status"], "failure", "{first:#}");
    assert!(
        first["result_data"]["error_message"]
            .as_str()
            .unwrap()
            .contains("exit code 4"),
        "{first:#}"
    );
    let document = first["related_document_ids"][0].as_i64().unwrap();
    assert_eq!(
        fs::read_to_string(&report).unwrap(),
        format!("{} {document}", first["task_id"].as_str().unwrap())
    );
    assert!(is_gone(&source));
    assert_eq!(
        user.json(&format!("/api/documents/{document}/"), &[])["content"],
        "The delivery"
    );

    let download = format!("/api/documents/{document}/download/?original=true");
    assert_eq!(user.get(&download, &[]), (200, b"The delivery".to_vec()));
    let (status, thumbnail) = user.get(&format!("/api/documents/{document}/thumb/"), &[]);
    assert_eq!(status, 200);
    assert!(thumbnail.starts_with(b"RIFF"), "missing WebP thumbnail");
    import_script(&script, "test -r \"$DOCUMENT_SOURCE_PATH\"");
    let id = user.upload("second.txt", b"Another letter").unwrap();
    let second = user.end_of(&id, SOON);
    assert_eq!(second["status"], "SUCCESS", "{second:#}");
    assert_eq!(user.json("/api/documents/", &[])["count"], 2);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

#[tokio::test]
async fn import_scripts_skip_a_document_that_a_workflow_put_in_the_trash() {
    let database = TestDatabase::create(System::Sqlite).await;
    let (mut installation, _) = installation(&database);
    let script = installation.folder.path().join("after");
    let report = installation.folder.path().join("receipt");
    import_script(&script, r#"echo "$DOCUMENT_ID" > "$RECEIPT""#);
    installation
        .command
        .env("DEPAPER_ENABLE_CONSUME_SCRIPTS", "true")
        .env("PAPERLESS_POST_CONSUME_SCRIPT", &script)
        .env("DEPAPER_CONSUME_SCRIPT_ENV", "RECEIPT")
        .env("RECEIPT", &report);
    let mut server = installation.start();
    let user = installation.client(&server);
    user.create(
        "/api/workflows/",
        &json!({
            "name": "Discard", "order": 1,
            "triggers": [{"type": 2, "sources": [], "filter_filename": "discard*"}],
            "actions": [{"type": 6}]
        }),
    );
    let id = user.upload("discard.txt", b"Discard this note").unwrap();
    let task = user.end_of(&id, SOON);
    assert_eq!(task["status"], "SUCCESS", "{task:#}");
    assert_eq!(user.json("/api/trash/", &[])["count"], 1);
    assert!(!report.exists());
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

#[tokio::test]
async fn import_scripts_keep_one_document_if_the_server_stops_after_commit() {
    let database = TestDatabase::create(System::Sqlite).await;
    let (mut installation, folder) = installation(&database);
    let script = installation.folder.path().join("after");
    let receipt = installation.folder.path().join("run");
    let resume = installation.folder.path().join("finish");
    import_script(
        &script,
        r#"
test "$DOCUMENT_TAGS" = '2024,Bills'
test "$DOCUMENT_CORRESPONDENT" = None
printf '%s' "$TMPDIR" > "$RECEIPT.folder"
printf '%s\n' "$DOCUMENT_ID" >> "$RECEIPT"
for i in 1 2 3 4 5 6 7 8 9 10; do
    test ! -f "$FINISH" || exit 0
    sleep 1
done
exit 9"#,
    );
    installation
        .command
        .env("PAPERLESS_CONSUMER_RECURSIVE", "true")
        .env("PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS", "true")
        .env("DEPAPER_ENABLE_CONSUME_SCRIPTS", "true")
        .env("PAPERLESS_POST_CONSUME_SCRIPT", &script)
        .env("DEPAPER_CONSUME_SCRIPT_ENV", "RECEIPT,FINISH")
        .env("RECEIPT", &receipt)
        .env("FINISH", &resume);
    let mut server = installation.start();
    let user = installation.client(&server);
    let source = put(&folder, "Bills/2024/one.txt", "Only one bill");
    let start = Instant::now();
    while !receipt.exists() {
        assert!(start.elapsed() < SOON, "{:?}", user.tasks());
        sleep(Duration::from_millis(25));
    }
    let running = &user.tasks()[0];
    let working = PathBuf::from(fs::read_to_string(receipt.with_extension("folder")).unwrap());
    assert!(working.is_dir());
    assert_eq!(running["status"], "started");
    assert_eq!(user.json("/api/documents/", &[])["count"], 1);
    server.signal("-KILL");
    assert!(!server.wait_for_end().success());
    fs::write(&resume, b"done").unwrap();
    let mut server = installation.start();
    let user = installation.client(&server);
    let task = &ended(&user, 1)[0];
    assert_eq!(task["status"], "failure", "{task:#}");
    assert_eq!(task["result_data"]["stored"], true, "{task:#}");
    let id = &task["related_document_ids"][0];
    assert_eq!(fs::read_to_string(&receipt).unwrap(), format!("{id}\n"));
    assert_eq!(task["task_id"], running["task_id"]);
    assert!(
        !working.exists(),
        "an interrupted script left a private folder"
    );
    assert!(is_gone(&source));
    assert_eq!(
        user.get(&format!("/api/documents/{id}/download/?original=true"), &[]),
        (200, b"Only one bill".to_vec())
    );
    assert_eq!(user.json("/api/documents/", &[])["count"], 1);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

#[tokio::test]
async fn import_scripts_leave_the_source_when_the_first_script_times_out() {
    let database = TestDatabase::create(System::Sqlite).await;
    let (mut installation, folder) = installation(&database);
    let path = installation.folder.path().join("slow");
    let report = installation.folder.path().join("started");
    import_script(
        &path,
        r#"
printf 'Unfinished edit' > "$DOCUMENT_WORKING_PATH"
printf '%s' "$TASK_ID" > "$RECEIPT"
exec sleep 60"#,
    );
    installation
        .command
        .env("PAPERLESS_WORKER_TIMEOUT", "25")
        .env("DEPAPER_ENABLE_CONSUME_SCRIPTS", "true")
        .env("PAPERLESS_PRE_CONSUME_SCRIPT", &path)
        .env("DEPAPER_CONSUME_SCRIPT_ENV", "RECEIPT")
        .env("RECEIPT", &report);
    let mut server = installation.start();
    let user = installation.client(&server);
    let source = put(&folder, "slow.txt", "Keep this document");
    let task = &ended(&user, 1)[0];
    assert_eq!(task["status"], "failure", "{task:#}");
    assert_eq!(
        fs::read_to_string(report).unwrap(),
        task["task_id"].as_str().unwrap()
    );
    assert_eq!(
        task["result_data"]["error_type"], "TimeLimitExceeded",
        "{task:#}"
    );
    assert_eq!(fs::read(source).unwrap(), b"Keep this document");
    assert_eq!(user.json("/api/documents/", &[])["count"], 0);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

#[tokio::test]
async fn import_scripts_do_not_report_an_unfinished_import_when_the_script_times_out() {
    let database = TestDatabase::create(System::Sqlite).await;
    let (mut installation, folder) = installation(&database);
    let path = installation.folder.path().join("slow");
    import_script(&path, "exec sleep 60");
    installation
        .command
        .env("PAPERLESS_WORKER_TIMEOUT", "10")
        .env("DEPAPER_ENABLE_CONSUME_SCRIPTS", "true")
        .env("PAPERLESS_POST_CONSUME_SCRIPT", &path);
    let mut server = installation.start();
    let user = installation.client(&server);
    let source = put(&folder, "slow.txt", "Waiting for a receipt");
    let task = &ended(&user, 1)[0];
    assert_eq!(task["status"], "failure", "{task:#}");
    let error = &task["result_data"];
    assert_eq!(error["error_type"], "TimeLimitExceeded", "{task:#}");
    assert_eq!(error["stored"], true, "{task:#}");
    assert!(
        error["error_message"]
            .as_str()
            .unwrap()
            .contains("document was saved"),
        "{task:#}"
    );
    assert!(is_gone(&source));
    assert_eq!(user.json("/api/documents/", &[])["count"], 1);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}

on_every_system! {
    async fn import_scripts_run_for_a_version_and_keep_both_originals(database: TestDatabase) {
        let (mut installation, _) = installation(&database);
        let before = installation.folder.path().join("before");
        let after = installation.folder.path().join("after");
        let report = installation.folder.path().join("receipt");
        import_script(&before, "printf ' corrected' >> \"$DOCUMENT_WORKING_PATH\"");
        import_script(&after, r#"
test "$DOCUMENT_OWNER" = ada
printf '%s %s ' "$DOCUMENT_ID" "$DOCUMENT_ORIGINAL_FILENAME" >> "$RECEIPT"
cat "$DOCUMENT_SOURCE_PATH" >> "$RECEIPT"
echo >> "$RECEIPT""#);
        installation.command
            .env("DEPAPER_ENABLE_CONSUME_SCRIPTS", "true")
            .env("PAPERLESS_PRE_CONSUME_SCRIPT", &before)
            .env("PAPERLESS_POST_CONSUME_SCRIPT", &after)
            .env("DEPAPER_CONSUME_SCRIPT_ENV", "RECEIPT")
            .env("RECEIPT", &report);
        let mut server = installation.start();
        let user = installation.client(&server);
        user.upload("first.txt", b"First").unwrap();
        let first = &ended(&user, 1)[0];
        assert_eq!(first["status"], "success", "{first:#}");
        let document = &first["related_document_ids"][0];
        let path = format!("POST /api/documents/{document}/versions/add/");
        let (status, _) = user.send_to(&path, None, "next.txt", b"Next").unwrap();
        assert_eq!(status, 200);
        let later = &ended(&user, 2)[1];
        assert_eq!(later["status"], "success","{later:#}");
        let version = &later["related_document_ids"][0];
        assert_ne!(document, version);
        assert_eq!(fs::read_to_string(&report).unwrap(),
            format!("{document} first.txt First corrected\n{version} next.txt Next corrected\n"));
        for (task, bytes) in [(first,"First"),(later,"Next")] {
            let path = format!("/api/tasks/{}/original/", task["id"]);
            assert_eq!(user.get(&path, &[]), (200, bytes.as_bytes().to_vec()));
        }
        assert_eq!(user.json("/api/documents/", &[])["count"], 1);
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
    }

    async fn a_file_in_the_folder_becomes_a_document(database: TestDatabase) {
        let (mut installation, folder) = installation(&database);
        let waiting = [put(&folder, "a.txt", "one"), put(&folder, "b.txt", "two")];
        let mut server = installation.start();
        let ada = installation.client(&server);
        for (task, name) in ended(&ada, 2).iter().zip(["a.txt", "b.txt"]) {
            assert_eq!(task["status"], "success", "{task:#}");
            assert_eq!(task["trigger_source"], "folder_consume");
            assert_eq!(task["owner"], Value::Null);
            let expected = json!({
                "filename": name,
                "mime_type": "text/plain",
                "overrides": { "remote_ocr": false, "skip_asn_if_exists": false },
            });
            assert_eq!(task["input_data"], expected);
            let document = task["related_document_ids"][0].as_i64().unwrap();
            let document = ada.json(&format!("/api/documents/{document}/"), &[]);
            assert_eq!((&document["owner"], &document["original_file_name"]), (&Value::Null, &json!(name)));
        }
        assert!(waiting.iter().all(|path| is_gone(path)));

        // A program needs longer than the delay for this file.
        let empty = put(&folder, "empty.txt", "");
        let slow = folder.join("slow.txt");
        let mut file = File::create(&slow).unwrap();
        for _ in 0..6 {
            file.write_all(b"part ").unwrap();
            sleep(DELAY / 2);
        }
        let tasks = ended(&ada, 3);
        let document = &tasks[2]["related_document_ids"][0];
        let document = ada.json(&format!("/api/documents/{document}/"), &[]);
        assert_eq!(document["content"], "part ".repeat(6));
        assert!(empty.exists() && is_gone(&slow));
        fs::write(&empty, "content").unwrap();
        assert_eq!(ended(&ada, 4)[3]["status"], "success");
        assert!(is_gone(&empty));

        // The same name for another document.
        put(&folder, "a.txt", "three");
        assert_eq!(ended(&ada, 5)[4]["status"], "success");

        // The import cannot read this one.
        let broken = put(&folder, "broken.pdf", NOISE.repeat(50));
        let tasks = ended(&ada, 6);
        assert_eq!(tasks[5]["status"], "failure");
        let message = tasks[5]["result_data"]["error_message"].as_str().unwrap();
        assert!(message.starts_with("broken.pdf: "), "{message}");
        fs::write(&broken, NOISE.repeat(50)).unwrap();
        wait_in_vain();
        ended(&ada, 6);
        fs::write(&broken, NOISE.repeat(60)).unwrap();
        assert_eq!(ended(&ada, 7)[6]["status"], "failure");
        assert_eq!(fs::read(&broken).unwrap(), NOISE.repeat(60));
        // Who puts it there again wants another try.
        fs::remove_file(&broken).unwrap();
        sleep(DELAY);
        put(&folder, "broken.pdf", NOISE.repeat(60));
        assert_eq!(ended(&ada, 8)[7]["status"], "failure");
        server.signal("-TERM");
        assert!(server.wait_for_end().success());

        let server = installation.start();
        let ada = installation.client(&server);
        assert_eq!(ended(&ada, 9)[8]["status"], "failure");
        assert!(broken.exists());
        assert_eq!(ada.json("/api/documents/", &[])["count"], 5);
    }

    async fn a_scanner_folder_never_becomes_a_tag(database: TestDatabase) {
        let (mut installation, folder) = installation(&database);
        installation.command
            .env("PAPERLESS_CONSUMER_RECURSIVE", "true")
            .env("PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS", "true")
            .env("PAPERLESS_CONSUMER_ENABLE_COLLATE_DOUBLE_SIDED", "true")
            .env("PAPERLESS_CONSUMER_COLLATE_DOUBLE_SIDED_SUBDIR_NAME", "Pair");
        let server = installation.start();
        let ada = installation.client(&server);
        for (index, name) in ["Pair/Bills/a.txt", "Bills/Pair/b.txt"].iter().enumerate() {
            let path = put(&folder, name, "These pages cannot be paired.");
            let tasks = ended(&ada, index + 1);
            assert_eq!(tasks[index]["status"], "failure");
            assert!(path.exists());
        }
        let tags = ada.json("/api/tags/", &[]);
        assert_eq!(tags["count"], 1, "{tags:#?}");
        assert_eq!(tags["results"][0]["name"], "Bills");
        put(&folder, "Pairing/other.txt", "This is an ordinary document.");
        assert_eq!(ended(&ada, 3)[2]["status"], "success");
    }

    async fn folders_become_tags(database: TestDatabase) {
        let (mut installation, folder) = installation(&database);
        installation
            .command
            .env("PAPERLESS_CONSUMER_RECURSIVE", "true")
            .env("PAPERLESS_CONSUMER_SUBDIRS_AS_TAGS", "true")
            .env("PAPERLESS_CONSUMER_IGNORE_DIRS", r#"["private"]"#)
            .env("PAPERLESS_CONSUMER_IGNORE_PATTERNS", r#"["^skip"]"#);
        let left = [
            "a.xyz", "noextension", "._a.txt", "Thumbs.db", "@eaDir/a.txt", "private/a.txt",
            "x/private/a.txt", "skip.txt", "x/skipped.txt",
        ];
        let left = left.map(|name| put(&folder, name, name));
        let server = installation.start();
        let ada = installation.client(&server);
        put(&folder, "Bills/2024/a.txt", "one");
        let tasks = ended(&ada, 1);
        assert_eq!(tags(&ada, &tasks[0]["related_document_ids"][0]), ["2024", "Bills"]);
        put(&folder, "bills/2024/b.txt", "two");
        let tasks = ended(&ada, 2);
        assert_eq!(tags(&ada, &tasks[1]["related_document_ids"][0]), ["2024", "Bills"]);
        put(&folder, "C.TXT", "three");
        let tasks = ended(&ada, 3);
        assert_eq!(tags(&ada, &tasks[2]["related_document_ids"][0]), [""; 0]);

        // The tag of a folder brings its parents, and one without an owner is
        // better than the tag of a user.
        let own = json!({ "name": "Rent", "owner": 1 });
        ada.create("/api/tags/", &own);
        let parent = ada.json("/api/tags/?name__iexact=Bills", &[])["results"][0]["id"].take();
        let child = json!({ "name": "Rent", "owner": null, "parent": parent });
        ada.create("/api/tags/", &child);
        put(&folder, "rent/d.txt", "four");
        let tasks = ended(&ada, 4);
        assert_eq!(tags(&ada, &tasks[3]["related_document_ids"][0]), ["Bills", "Rent"]);

        // No tag can have such a long name, and the document does not wait for it.
        put(&folder, &format!("{}/2024/e.txt", "x".repeat(200)), "five");
        let tasks = ended(&ada, 5);
        assert_eq!(tags(&ada, &tasks[4]["related_document_ids"][0]), ["2024"]);

        put(&folder, "private2/a.txt", "six");
        fs::rename(folder.join("skip.txt"), folder.join("ok.txt")).unwrap();
        let tasks = ended(&ada, 7);
        let names: Vec<_> = tasks[5..].iter().map(|task| &task["input_data"]["filename"]).collect();
        assert!(names.contains(&&json!("a.txt")) && names.contains(&&json!("ok.txt")), "{names:?}");
        assert_eq!(ada.json("/api/tags/", &[])["count"], 5);
        for path in left.iter().filter(|path| !path.ends_with("skip.txt")) {
            assert!(path.exists(), "{path:?}");
        }
        assert!(folder.join("Bills/2024").is_dir());
    }

    async fn a_duplicate_can_go_away(database: TestDatabase) {
        let (mut installation, folder) = installation(&database);
        installation.command.env("PAPERLESS_CONSUMER_DELETE_DUPLICATES", "true");
        let server = installation.start();
        let ada = installation.client(&server);
        put(&folder, "a.txt", "text");
        let first = ended(&ada, 1)[0]["related_document_ids"][0].take();
        for (index, is_in_trash) in [(1, false), (2, true)] {
            let copy = put(&folder, "copy.txt", "text");
            let task = ended(&ada, index + 1)[index].take();
            assert_eq!(task["status"], "failure");
            assert_eq!(task["result_data"]["duplicate_of"], first);
            assert_eq!(task["result_data"]["duplicate_in_trash"], is_in_trash);
            assert!(is_gone(&copy));
            if !is_in_trash {
                let headers = [("Authorization", &*ada.token)];
                let path = format!("DELETE /api/documents/{first}/");
                assert_eq!(program::exchange(&ada.address, &path, &headers, b"").unwrap().0, 204);
            }
        }
    }

    /// The scanner writes the next paper when the last one is in the archive, and does
    /// not look whether its file is still there.
    async fn a_scanner_can_write_one_name_again_and_again(database: TestDatabase) {
        let (mut installation, folder) = installation(&database);
        installation.command.env("PAPERLESS_CONSUMER_STABILITY_DELAY", "0.05");
        let mut server = installation.start();
        let ada = installation.client(&server);
        let part = installation.folder.path().join("part");
        let count = 25;
        for index in 0..count {
            fs::write(&part, format!("paper {index}")).unwrap();
            fs::rename(&part, folder.join("scan.txt")).unwrap();
            for task in ended_soon(&ada, index + 1) {
                assert_eq!(task["status"], "success", "{task:#}");
            }
        }
        assert!(is_gone(&folder.join("scan.txt")));
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        let mut papers: Vec<_> = originals(installation.folder.path()).into_values().collect();
        papers.sort();
        let mut expected: Vec<_> = (0..count).map(|index| format!("paper {index}").into_bytes()).collect();
        expected.sort();
        assert_eq!(papers, expected);
    }

    /// Every file is a document, or it is still there, whenever the server dies.
    async fn a_killed_server_loses_and_doubles_nothing(database: TestDatabase) {
        let (mut installation, folder) = installation(&database);
        installation.command.env("PAPERLESS_CONSUMER_STABILITY_DELAY", "0.05");
        // Each interrupted import waits there until its lock is certainly free.
        let rounds = match database.settings.system() {
            System::Sqlite => 25,
            System::Postgres | System::MariaDb => 10,
        };
        // The first start prepares the database.
        let mut server = installation.start();
        let _ = installation.client(&server);
        server.signal("-KILL");
        server.wait_for_end();
        let mut files = BTreeMap::new();
        for round in 0..rounds {
            let server = installation.start();
            let address = server.wait_for("listening on ");
            let moment = u64::try_from(uuid::Uuid::new_v4().as_u128() % 1500).unwrap();
            let start = Instant::now();
            let mut index = 0;
            while start.elapsed() < Duration::from_millis(moment) {
                let name = format!("{round}-{index}.txt");
                // Some are so large that a kill can hit the writing.
                let lines = if index % 5 == 0 { 40_000 } else { 1 };
                let content = format!("Line of the file {name}\n").repeat(lines);
                put(&folder, &name, &content);
                files.insert(name, content);
                index += 1;
                sleep(Duration::from_millis(40));
            }
            drop(address);
            drop(server);
        }
        let mut server = installation.start();
        let ada = installation.client(&server);
        let start = Instant::now();
        let tasks = loop {
            let tasks = ada.tasks();
            let is_open = |task: &Value| matches!(task["status"].as_str(), Some("pending" | "started"));
            let mut left = fs::read_dir(&folder).unwrap().map(|file| file.unwrap().file_name());
            let failures = |name: &str| {
                let of_file = tasks.iter().filter(|task| task["input_data"]["filename"] == name);
                of_file.filter(|task| task["status"] == "failure").count()
            };
            // Only the server can be the reason for a failure here.
            if !tasks.iter().any(is_open) && left.all(|name| failures(name.to_str().unwrap()) == 3) {
                break tasks;
            }
            assert!(start.elapsed() < SOON, "{:?}", fs::read_dir(&folder).unwrap().collect::<Vec<_>>());
            // The answer has some hundred tasks, and the server has work to do.
            sleep(Duration::from_secs(1));
        };
        let documents = ada.json("/api/documents/?page_size=100000", &[]);
        let documents = documents["results"].as_array().unwrap();
        for (name, content) in &files {
            let of_file: Vec<_> = documents.iter().filter(|document| document["original_file_name"] == **name).collect();
            let path = folder.join(name);
            if path.exists() {
                assert_eq!(of_file.len(), 0, "{name}");
                assert!(fs::read_to_string(&path).unwrap() == *content, "{name}");
                continue;
            }
            assert_eq!(of_file.len(), 1, "{name}");
            let id = &of_file[0]["id"];
            let (status, stored) = ada.get(&format!("/api/documents/{id}/download/?original=true"), &[]);
            assert_eq!(status, 200);
            assert!(stored == content.as_bytes(), "{name}");
        }
        assert_eq!(documents.len() + fs::read_dir(&folder).unwrap().count(), files.len());
        let interrupted = tasks.iter().filter(|task| task["status"] == "failure").count();
        println!(
            "{} files, {interrupted} interrupted imports, {} files without a document",
            files.len(),
            files.len() - documents.len()
        );
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
    }
}

/// These do not depend on the database.
async fn sqlite() -> TestDatabase {
    TestDatabase::create(System::Sqlite).await
}

#[tokio::test]
async fn a_command_can_do_the_work_of_the_server() {
    let database = sqlite().await;
    let (mut installation, folder) = installation(&database);
    installation
        .command
        .env("PAPERLESS_CONSUMER_DISABLE", "true");
    let server = installation.start();
    let ada = installation.client(&server);
    let first = put(&folder, "a.txt", "one");
    ada.upload("upload.txt", b"text").unwrap();
    wait_in_vain();
    ended(&ada, 1);
    assert!(first.exists());

    let mut variables = Vec::new();
    for (name, value) in installation.command.get_envs() {
        variables.extend(value.map(|value| (name.to_owned(), value.to_owned())));
    }
    let command = |arguments: &[&Path]| {
        let mut command = program("document_consumer", &database.settings);
        command.args(arguments).envs(variables.clone());
        command
    };
    let (code, log) = run(command(&[]).arg("--oneshot"));
    assert_eq!(code, Some(0), "{log}");
    assert!(log.contains("1 file"), "{log}");
    ended(&ada, 2);
    assert!(is_gone(&first));

    // Another folder, which the settings do not know.
    let other = installation.folder.path().join("other");
    let files = [put(&other, "b.txt", "two"), put(&other, "c.txt", "three")];
    let (code, log) = run(command(&[&other]).arg("--oneshot"));
    assert_eq!(code, Some(0), "{log}");
    ended(&ada, 4);
    assert!(files.iter().all(|path| is_gone(path)));
    let missing = installation.folder.path().join("missing");
    let (code, log) = run(command(&[&missing]).arg("--oneshot"));
    assert_eq!(code, Some(1), "{log}");
    assert!(log.contains(missing.to_str().unwrap()), "{log}");

    // Without the option, it goes on until somebody stops it.
    let mut watcher = Server::run(&mut command(&[&other]));
    watcher.wait_for("for new documents");
    let last = put(&other, "d.txt", "four");
    ended(&ada, 5);
    assert!(is_gone(&last));
    watcher.signal("-TERM");
    assert!(watcher.wait_for_end().success());
}

/// The file that says to which folders no consumption folder may lead.
const MARKER: &str = ".depaper-archive";

/// The names and the contents of the originals.
fn originals(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let files = fs::read_dir(folder.join("media/documents/originals")).unwrap();
    let files = files.map(|file| file.unwrap().path());
    files
        .filter(|path| !path.ends_with(MARKER))
        .map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            (name, fs::read(path).unwrap())
        })
        .collect()
}

/// Depaper deletes what it has imported. So with such a setting, it would delete the
/// documents of the archive.
#[tokio::test]
async fn the_folder_must_not_lead_to_the_archive() {
    let database = sqlite().await;
    let (mut installation, folder) = installation(&database);
    let root = installation.folder.path().to_owned();
    let mut server = installation.start();
    let ada = installation.client(&server);
    for name in ["a.txt", "b.txt"] {
        ada.upload(name, name.as_bytes()).unwrap();
    }
    ended(&ada, 2);
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let before = originals(&root);
    assert_eq!(before.len(), 2);

    let link = root.join("link");
    std::os::unix::fs::symlink(root.join("media/documents"), &link).unwrap();
    let mut variables = Vec::new();
    for (name, value) in installation.command.get_envs() {
        variables.extend(value.map(|value| (name.to_owned(), value.to_owned())));
    }
    let command = |name: &str, consumption: &Path, is_recursive: bool| {
        let mut command = program(name, &database.settings);
        command
            .envs(variables.clone())
            .env(FOLDER, consumption)
            .env("PAPERLESS_CONSUMER_RECURSIVE", is_recursive.to_string());
        command
    };
    for (consumption, is_recursive) in [
        (root.join("media/documents/originals"), false),
        (root.join("media"), false),
        (link.join("originals"), false),
        (root.clone(), true),
    ] {
        let log = failure(&mut command("serve", &consumption, is_recursive));
        for text in [FOLDER, "PAPERLESS_MEDIA_ROOT"] {
            assert!(log.contains(text), "{consumption:?}: {log}");
        }
        let mut consumer = command("document_consumer", &folder, is_recursive);
        let (code, log) = run(consumer.arg(&consumption).arg("--oneshot"));
        assert_eq!(code, Some(1), "{consumption:?}: {log}");
        assert!(log.contains("PAPERLESS_MEDIA_ROOT"), "{log}");
    }

    // The media folder of an installation that these settings do not know.
    let other = root.join("other");
    fs::create_dir_all(other.join("documents/originals")).unwrap();
    fs::write(other.join("media.lock"), "").unwrap();
    let foreign = put(
        &other,
        "documents/originals/0000001.txt",
        "of the other one",
    );
    let mut consumer = command("document_consumer", &folder, false);
    let (code, log) = run(consumer
        .arg(other.join("documents/originals"))
        .arg("--oneshot"));
    assert_eq!(code, Some(1), "{log}");
    assert!(log.contains("media.lock"), "{log}");

    // Without the folders below, this one leads nowhere.
    let mut above = command("serve", &root, false);
    let mut server = Server::run(&mut above);
    let address = server.wait_for("listening on ");
    assert!(is_gone(&put(&root, "c.txt", "c.txt")));
    assert!(!address.is_empty());
    server.signal("-TERM");
    assert!(server.wait_for_end().success());

    // A mount from another computer can show the originals alone. Nothing but the
    // marker says what they are.
    let mount = folder.join("mount");
    fs::create_dir(&mount).unwrap();
    for file in fs::read_dir(root.join("media/documents/originals")).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), mount.join(file.file_name())).unwrap();
    }
    assert!(mount.join(MARKER).exists());

    // The other installation comes into the folder while the server runs, or it is
    // mounted there. Everything beside it is for the archive.
    let mut server = Server::run(&mut command("serve", &folder, true));
    server.wait_for("listening on ");
    fs::rename(&other, folder.join("other")).unwrap();
    assert!(is_gone(&put(&folder, "new/d.txt", "d.txt")));
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let log = server.rest_of_log();
    let lines = log
        .lines()
        .filter(|line| line.contains("belongs to an archive"));
    assert_eq!(lines.count(), 2, "{log}");
    assert_eq!(fs::read_dir(&mount).unwrap().count(), 4);
    let foreign = folder.join(foreign.strip_prefix(&root).unwrap());
    assert_eq!(fs::read_to_string(foreign).unwrap(), "of the other one");

    let after = originals(&root);
    assert_eq!(after.len(), 4);
    for (name, content) in before {
        assert_eq!(after.get(&name), Some(&content), "{name}");
    }
}

/// A scanner makes a pause that is longer than the delay. The first half of these files
/// could be a document of its own, and the second half would be lost.
#[tokio::test]
async fn half_a_scan_waits_for_its_end() {
    let database = sqlite().await;
    let (mut installation, folder) = installation(&database);
    let server = installation.start();
    let ada = installation.client(&server);
    let pdf = "%PDF-1.7\n%\u{e4}\n1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n2 0 obj\n<</Type/Pages\
               /Kids[3 0 R]/Count 1>>\nendobj\n3 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 99 99]>>\n\
               endobj\ntrailer\n<</Root 1 0 R/Size 4>>\n";
    let mut file = File::create(folder.join("scan.pdf")).unwrap();
    file.write_all(pdf.as_bytes()).unwrap();
    server.wait_for("scan.pdf\" has no end yet, as if somebody still writes it");
    wait_in_vain();
    assert!(ada.tasks().is_empty());
    file.write_all(b"startxref\n0\n%%EOF\n").unwrap();
    drop(file);
    let tasks = ended(&ada, 1);
    assert_eq!(tasks[0]["input_data"]["filename"], "scan.pdf");
}

/// Depaper leaves some files alone, and says so once and not at each look.
#[tokio::test]
async fn the_folder_can_need_a_look_at_an_interval() {
    let database = sqlite().await;
    let (mut installation, folder) = installation(&database);
    let link = installation.folder.path().join("link");
    std::os::unix::fs::symlink(&folder, &link).unwrap();
    let pattern = r"^(?=(a+)+$)\1x";
    installation
        .command
        .env(FOLDER, &link)
        .env(
            "PAPERLESS_CONSUMER_IGNORE_PATTERNS",
            json!([pattern]).to_string(),
        )
        .env("PAPERLESS_CONSUMER_POLLING_INTERVAL", "0.7");
    let mut server = installation.start();
    let ada = installation.client(&server);
    let secret = installation.folder.path().join("secret.txt");
    fs::write(&secret, "secret").unwrap();
    std::os::unix::fs::symlink(&secret, folder.join("link.txt")).unwrap();
    let unclear = format!("{}.txt", "a".repeat(60));
    let unclear = put(&folder, &unclear, "Is this one wanted?");
    let file = put(&folder, "a.txt", "one");
    ended(&ada, 1);
    assert!(is_gone(&file));
    wait_in_vain();
    ended(&ada, 1);
    assert!(secret.exists() && unclear.exists());
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let log = server.rest_of_log();
    for text in ["needs too many steps", "link.txt\" is a link"] {
        let lines: Vec<_> = log.lines().filter(|line| line.contains(text)).collect();
        assert_eq!(lines.len(), 1, "{log}");
    }
    let name = unclear.file_name().unwrap().to_str().unwrap();
    assert!(
        log.contains(&format!("{pattern:?}")) && log.contains(name),
        "{log}"
    );
}

/// The database can refuse a file for a reason that nobody has thought of.
#[tokio::test]
async fn a_file_that_the_database_refuses_holds_up_no_other() {
    let database = sqlite().await;
    let (mut installation, folder) = installation(&database);
    let mut server = installation.start();
    let ada = installation.client(&server);
    let refuse = "CREATE TRIGGER refuse BEFORE INSERT ON depaper_folder_files \
                  WHEN NEW.path LIKE '%bad.txt' BEGIN SELECT RAISE(ABORT, 'not this one'); END";
    database.run_sql(refuse).await;
    let bad = put(&folder, "bad.txt", "bad");
    wait_in_vain();
    for index in 1..=4 {
        let good = put(&folder, "good.txt", format!("good {index}"));
        ended(&ada, index);
        assert!(is_gone(&good));
    }
    assert!(bad.exists());
    database.run_sql("DROP TRIGGER refuse").await;
    ended(&ada, 5);
    assert!(is_gone(&bad));
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let log = server.rest_of_log();
    let lines: Vec<_> = log
        .lines()
        .filter(|line| line.contains("does not take it"))
        .collect();
    assert_eq!(lines.len(), 1, "{log}");
    assert!(
        lines[0].contains("bad.txt") && lines[0].contains("not this one"),
        "{log}"
    );
}

/// Somebody could take the archive over with the first account.
#[tokio::test]
async fn a_document_closes_the_sign_up() {
    let database = sqlite().await;
    let (mut installation, folder) = installation(&database);
    for name in ["PAPERLESS_ADMIN_USER", "PAPERLESS_ADMIN_PASSWORD"] {
        installation.command.env_remove(name);
    }
    let server = installation.start();
    let address = server.wait_for("listening on ");
    let has_form = || get(&address, "/accounts/signup/").contains("<form");
    assert!(has_form());
    assert!(is_gone(&put(&folder, "a.txt", "one")));
    assert!(!has_form());
    assert!(!get(&address, "/accounts/login/").contains("/accounts/signup/"));
}

#[tokio::test]
async fn a_wrong_setting_stops_the_start() {
    let database = sqlite().await;
    let (folder, missing) = ("PAPERLESS_CONSUMPTION_DIR", "/no/such/folder");
    let patterns = "PAPERLESS_CONSUMER_IGNORE_PATTERNS";
    for (name, value, reason) in [
        (patterns, "^skip", patterns),
        (patterns, r#"["a", "(b"]"#, "(b"),
        (patterns, r#"["a", "(b"]"#, patterns),
        (
            "PAPERLESS_CONSUMER_STABILITY_DELAY",
            "soon",
            "PAPERLESS_CONSUMER_STABILITY_DELAY",
        ),
        (
            "PAPERLESS_CONSUMER_POLLING_INTERVAL",
            "often",
            "PAPERLESS_CONSUMER_POLLING_INTERVAL",
        ),
        (folder, missing, folder),
        (folder, missing, missing),
        // Also root cannot write there.
        (folder, "/proc", folder),
    ] {
        let log = failure(program("serve", &database.settings).env(name, value));
        assert!(log.contains(reason), "{name}={value}: {log}");
    }
    // Nobody needs a folder where nobody looks.
    let mut command = program("serve", &database.settings);
    command
        .env(folder, missing)
        .env("PAPERLESS_CONSUMER_DISABLE", "true");
    let mut server = Server::run(&mut command);
    server.wait_for("listening on ");
    server.signal("-TERM");
    assert!(server.wait_for_end().success());
}
