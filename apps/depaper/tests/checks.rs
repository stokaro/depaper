//! The checks of the installation at the start and in the command `check`:
//! those of #68. image/test/run.sh has the ones that need a mount.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod program;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{TestDatabase, random_password};
use depaper_database::System;
use program::{MEDIA, Server, failure, program};

const LANGUAGE: &str = "PAPERLESS_OCR_LANGUAGE";
const CONSUMPTION: &str = "PAPERLESS_CONSUMPTION_DIR";
const HISTORY: &str = "PAPERLESS_AUDIT_LOG_ENABLED";

fn output(command: &mut Command) -> (Option<i32>, String) {
    let output = command.output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

/// A folder with programs that have the right names. Tesseract knows two
/// languages.
fn programs(place: &Path) -> PathBuf {
    let folder = place.join("programs");
    fs::create_dir(&folder).unwrap();
    for name in ["file", "qpdf", "tesseract", "ZXingReader", "pdfium"] {
        let program = folder.join(name);
        let list = "#!/bin/sh\necho 'List of available languages (2):'\necho deu\necho eng\n";
        fs::write(&program, list).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }
    folder
}

/// A command with all programs that Depaper looks for.
fn complete(name: &str, test: &TestDatabase) -> Command {
    let mut command = program(name, &test.settings);
    let programs = programs(test.directory.path());
    command
        .env("DEPAPER_PDFIUM", programs.join("pdfium"))
        .env("PATH", programs)
        .env(MEDIA, test.directory.path());
    command
}

fn contains(log: &str, parts: &[&str]) {
    for part in parts {
        assert!(log.contains(part), "\"{part}\" is not in:\n{log}");
    }
}

/// Nobody has to repair an installation one mistake at a time.
#[tokio::test]
async fn all_problems_come_at_once() {
    let test = TestDatabase::create(System::Sqlite).await;
    let missing = test.directory.path().join("missing");
    let mut serve = complete("serve", &test);
    serve
        .env_remove("PAPERLESS_SECRET_KEY")
        .env("PAPERLESS_TIME_ZONE", "Mars/Olympus")
        .env("PAPERLESS_OCR_MODE", "always")
        .env(LANGUAGE, "eng+xyz")
        .env(CONSUMPTION, &missing)
        .env("PAPERLESS_TRASH_DIR", missing.join("trash"))
        .env("DEPAPER_WEB_DIR", missing.join("web"));
    let expected = [
        "PAPERLESS_TIME_ZONE is \"Mars/Olympus\"",
        "PAPERLESS_OCR_MODE is \"always\"",
        "PAPERLESS_SECRET_KEY is not set",
        "not installed: xyz;",
        "correct PAPERLESS_CONSUMPTION_DIR",
        "correct PAPERLESS_TRASH_DIR",
        "DEPAPER_WEB_DIR is not a built web interface",
    ];
    contains(&failure(&mut serve), &expected);
    // Everything else is right, so the database is a part of it too.
    serve
        .env("PAPERLESS_TIME_ZONE", "Europe/Berlin")
        .env("PAPERLESS_OCR_MODE", "auto")
        .env("PAPERLESS_DBHOST", "127.0.0.1")
        .env("PAPERLESS_DBPORT", "1");
    let log = failure(&mut serve);
    contains(&log, &expected[2..]);
    contains(&log, &["127.0.0.1:1"]);
    assert!(!test.directory.path().join("depaper.sqlite3").exists());
}

#[tokio::test]
async fn a_folder_must_be_there_and_writable() {
    let test = TestDatabase::create(System::Sqlite).await;
    let place = test.directory.path();
    let (file, closed) = (place.join("file"), place.join("closed"));
    fs::write(&file, "").unwrap();
    fs::create_dir(&closed).unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o555)).unwrap();
    let is_root = fs::metadata(&closed).unwrap().uid() == 0;
    for setting in [
        "PAPERLESS_DATA_DIR",
        "PAPERLESS_MEDIA_ROOT",
        CONSUMPTION,
        "PAPERLESS_TRASH_DIR",
        "PAPERLESS_EMPTY_TRASH_DIR",
    ] {
        let check = |folder: &Path, reason: &str| {
            let log = failure(complete("check", &test).env(setting, folder));
            contains(&log, &[&format!("{folder:?}"), reason, setting]);
            fs::remove_dir_all(place.join("programs")).unwrap();
        };
        check(&place.join("missing"), "does not exist");
        check(&file, "is not a folder");
        // Root can write everywhere.
        if !is_root {
            check(&closed, "cannot write to the folder");
        }
    }
    // The test of a folder leaves nothing in it.
    let mut names: Vec<_> = fs::read_dir(place)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["closed", "file"]);
}

#[tokio::test]
async fn the_command_check_changes_nothing() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut check = complete("check", &test);
    let scratch = test.directory.path().join("scratch");
    let (code, log) = output(check.env("PAPERLESS_SCRATCH_DIR", &scratch));
    assert_eq!(code, Some(0), "{log}");
    assert!(!scratch.exists());
    contains(&log, &["the checks found no error"]);
    // A person compares these before an old archive is taken over.
    let directory = test.directory.path().canonicalize().unwrap();
    let database = directory.join("depaper.sqlite3");
    let database = format!("the archive is in the SQLite file {}", database.display());
    contains(&log, &[&database, "the folder for documents is "]);
    assert!(
        !log.contains(" WARN ") || log.contains("no web interface"),
        "{log}"
    );
    assert!(!test.directory.path().join("depaper.sqlite3").exists());

    // The next start of the container creates the data folder, but not the trash.
    let missing = test.directory.path().join("missing");
    let mut in_container = complete_again("check", &test);
    in_container
        .env("DEPAPER_CONTAINER", "yes")
        .env("PAPERLESS_DATA_DIR", &missing);
    let (code, log) = output(&mut in_container);
    assert_eq!(code, Some(0), "{log}");
    let (code, log) = output(in_container.env("PAPERLESS_TRASH_DIR", missing.join("trash")));
    assert_eq!(code, Some(1), "{log}");
    contains(&log, &["does not exist", "correct PAPERLESS_TRASH_DIR"]);
    assert!(!missing.exists());

    // The same beside a running server.
    let server = Server::run(complete_again("serve", &test).env(LANGUAGE, "deu"));
    server.wait_for("listening on ");
    let (code, log) = output(&mut check);
    assert_eq!(code, Some(0), "{log}");
    let (code, log) = output(check.env(LANGUAGE, "deu+xyz"));
    assert_eq!(code, Some(1), "{log}");
    contains(&log, &["not installed: xyz;"]);
    // Nobody could repair this without the name.
    let file = test.directory.path().join("languages");
    fs::write(&file, "deu+xyz\n").unwrap();
    let variable = format!("{LANGUAGE}_FILE");
    let (code, log) = output(check.env_remove(LANGUAGE).env(&variable, file));
    assert_eq!(code, Some(1), "{log}");
    contains(&log, &[LANGUAGE, "not installed: xyz;"]);
    let (code, log) = output(
        check
            .env_remove(variable)
            .env_remove("PAPERLESS_SECRET_KEY"),
    );
    assert_eq!(code, Some(1), "{log}");
    contains(&log, &["PAPERLESS_SECRET_KEY is not set"]);
}

/// Somebody has named the file of a password in the wrong variable. Many
/// messages have a value of these settings.
#[tokio::test]
async fn no_message_has_the_content_of_a_secret_file() {
    let test = TestDatabase::create(System::Sqlite).await;
    let secret = random_password();
    let file = test.directory.path().join("password");
    fs::write(&file, format!("{secret}\n")).unwrap();
    let mut check = complete("check", &test);
    for name in [
        "PAPERLESS_DATA_DIR",
        "PAPERLESS_MEDIA_ROOT",
        CONSUMPTION,
        "PAPERLESS_TRASH_DIR",
        "PAPERLESS_EMPTY_TRASH_DIR",
        LANGUAGE,
        "PAPERLESS_DBHOST",
        "PAPERLESS_DBNAME",
        "PAPERLESS_DBUSER",
        "PAPERLESS_TIME_ZONE",
    ] {
        let variable = format!("{name}_FILE");
        check.env(&variable, &file);
        if name.starts_with("PAPERLESS_DB") {
            // Nobody listens there.
            check.env("PAPERLESS_DBHOST", "127.0.0.1");
            check.env("PAPERLESS_DBPORT", "1");
        }
        let (code, log) = output(&mut check);
        assert_eq!(code, Some(1), "{variable}: {log}");
        assert!(!log.contains(&secret), "{variable}: {log}");
        contains(&log, &[name]);
        check.env_remove(&variable);
    }
}

/// Like `complete`, for a test that has the programs already.
fn complete_again(name: &str, test: &TestDatabase) -> Command {
    fs::remove_dir_all(test.directory.path().join("programs")).unwrap();
    complete(name, test)
}

#[tokio::test]
async fn commands_stop_on_errors() {
    let test = TestDatabase::create(System::Sqlite).await;
    for name in ["migrate", "manage_superuser"] {
        let mut command = complete(name, &test);
        // A command without this need works without the key.
        command.env_remove("PAPERLESS_SECRET_KEY");
        let log = failure(command.env(LANGUAGE, "xyz"));
        contains(&log, &["not installed: xyz;"]);
        assert!(!test.directory.path().join("depaper.sqlite3").exists());
        let (code, log) = output(command.env_remove(LANGUAGE));
        assert_eq!(code, Some(0), "{log}");
        for name in ["programs", "documents"] {
            let _ = fs::remove_dir_all(test.directory.path().join(name));
        }
        fs::remove_file(test.directory.path().join("depaper.sqlite3")).unwrap();
    }
}

#[tokio::test]
async fn a_missing_program_is_a_warning() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut serve = complete("serve", &test);
    serve
        .env("PATH", "/does/not/exist")
        .env("DEPAPER_PDFIUM", "/does/not/exist/pdfium.so")
        .env(LANGUAGE, "xyz");
    let server = Server::run(&mut serve);
    let (log, _) = server.read_until("listening on ");
    contains(
        &log,
        &[
            "WARN depaper: tesseract is not installed",
            "WARN depaper: ZXingReader is not installed",
            "WARN depaper: qpdf is not installed",
            "WARN depaper: file is not installed",
            "WARN depaper: /does/not/exist/pdfium.so is not installed",
        ],
    );
}

#[tokio::test]
async fn settings_with_a_risk_are_warnings() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut serve = complete("serve", &test);
    serve
        .env("PAPERLESS_DEBUG", "true")
        .env("PAPERLESS_OCR_MODE", "skip")
        .env("PAPERLESS_DBSSLMODE", "prefer")
        .env(HISTORY, "false")
        .env(LANGUAGE, "");
    let server = Server::run(&mut serve);
    let (log, _) = server.read_until("listening on ");
    contains(
        &log,
        &[
            "PAPERLESS_DEBUG is on",
            "PAPERLESS_OCR_MODE=skip is deprecated, write auto",
            "PAPERLESS_DBSSLMODE",
            "PAPERLESS_DB_OPTIONS",
            "PAPERLESS_OCR_LANGUAGE is empty",
        ],
    );
    assert!(!log.contains(HISTORY), "{log}");
}

/// Nobody loses access to their documents because of a template.
#[tokio::test]
async fn a_mistake_in_the_format_of_names_does_not_stop_the_start() {
    const FORMAT: &str = "PAPERLESS_FILENAME_FORMAT";
    let test = TestDatabase::create(System::Sqlite).await;
    let mut serve = complete("serve", &test);
    for (format, expected) in [
        (
            "{created_year}/{title}",
            &[
                "WARN depaper: PAPERLESS_FILENAME_FORMAT has the old form with single braces; \
               write PAPERLESS_FILENAME_FORMAT=\"{{ created_year }}/{{ title }}\"",
            ][..],
        ),
        (
            "{created_year}/{nope}",
            &[
                "PAPERLESS_FILENAME_FORMAT=\"{{ created_year }}/{{ nope }}\"",
                "WARN depaper: PAPERLESS_FILENAME_FORMAT has a mistake, so new files get their \
                 default names: \"'nope' is unknown at character 23\"",
            ],
        ),
        ("{{ title", &["PAPERLESS_FILENAME_FORMAT has a mistake"]),
        (
            "../{{ title }}",
            &["PAPERLESS_FILENAME_FORMAT has a mistake"],
        ),
        // Nobody knows the custom fields of a document at the start.
        ("{{ created_year }}/{{ custom_fields.Year.value }}", &[]),
        ("{{ created_year }}/{{ title }}", &[]),
        ("", &[]),
    ] {
        let server = Server::run(serve.env(FORMAT, format));
        let (log, _) = server.read_until("listening on ");
        contains(&log, expected);
        if expected.is_empty() {
            assert!(!log.contains(FORMAT), "{log}");
        }
    }
}

#[tokio::test]
async fn the_ai_preview_requires_an_existing_archive() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut check = complete("check", &test);
    let (code, log) = output(&mut check);
    assert_eq!(code, Some(0), "{log}");
    assert!(!log.contains("AI preview"));
    let (code, log) = output(check.arg("--ai"));
    assert_eq!(code, Some(1), "{log}");
    contains(&log, &["AI preview needs an existing Depaper database"]);
    assert!(!test.directory.path().join("depaper.sqlite3").exists());
}

#[tokio::test]
async fn the_ai_preview_follows_blank_addresses_without_contacting_the_model() {
    let test = TestDatabase::create(System::Sqlite).await;
    common::prepare(
        &test.settings,
        &common::ptah().await,
        env!("CARGO_PKG_VERSION"),
    )
    .await
    .unwrap();
    let recorder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    recorder.set_nonblocking(true).unwrap();
    let address = format!("http://{}/models/", recorder.local_addr().unwrap());
    let mut check = complete("check", &test);
    check
        .arg("--ai")
        .env("PAPERLESS_AI_ENABLED", "true")
        .env("PAPERLESS_AI_LLM_BACKEND", "ollama")
        .env("PAPERLESS_AI_LLM_ENDPOINT", &address)
        .env("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", "ollama")
        .env("PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT", " \t ");
    let (code, log) = output(&mut check);
    assert_eq!(code, Some(0), "{log}");
    contains(&log, &[&format!("Embeddings: ollama {address}")]);
    contains(
        &log,
        &[&format!(
            "DEPAPER_AI_EMBEDDING_APPROVAL: ollama {address} 0-"
        )],
    );
    assert_eq!(
        recorder.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

on_every_system! {
    async fn the_ai_preview_binds_each_workflow_to_its_version_and_endpoint(test: TestDatabase) {
        common::prepare(&test.settings, &common::ptah().await, env!("CARGO_PKG_VERSION")).await.unwrap();
        test.run_sql("INSERT INTO depaper_workflows (id, name, position, is_enabled) VALUES
            (1, 'Receipts', 1, TRUE), (2, 'Never run', 2, FALSE), (3, 'Invoices', 3, TRUE)").await;
        test.run_sql(r#"INSERT INTO depaper_workflow_actions (id, workflow_id, position, kind,
            remove_all_tags, remove_all_correspondents, remove_all_document_types, remove_all_storage_paths,
            remove_all_custom_fields, remove_all_owners, remove_all_permissions, ai_suggestion_fields,
            ai_create_missing, ai_overwrite_existing, passwords) VALUES
            (1,1,1,8,FALSE,FALSE,FALSE,FALSE,FALSE,FALSE,FALSE,'["tags","title"]',TRUE,FALSE,'["invented-password"]'),
            (2,2,1,8,FALSE,FALSE,FALSE,FALSE,FALSE,FALSE,FALSE,'["created"]',FALSE,FALSE,NULL),
            (3,3,1,8,FALSE,FALSE,FALSE,FALSE,FALSE,FALSE,FALSE,'["correspondent"]',FALSE,TRUE,NULL),
            (4,1,2,8,FALSE,FALSE,FALSE,FALSE,FALSE,FALSE,FALSE,'["storage_path"]',FALSE,TRUE,NULL)"#).await;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}",listener.local_addr().unwrap());
        let mut check = complete("check", &test);
        check.arg("--ai").env("PAPERLESS_AI_ENABLED","true")
            .env("PAPERLESS_AI_LLM_BACKEND","ollama");
        let mut preview = |path: &str| {
            let address = format!("{base}/{path}/");
            check.env("PAPERLESS_AI_LLM_ENDPOINT",&address);
            let (code, log) = output(&mut check);
            assert_eq!(code, Some(0), "{log}");
            contains(&log, &["1 \"Receipts\"", "3 \"Invoices\"", "tags, title", "storage_path",
                "create missing: yes, overwrite: no", "create missing: no, overwrite: yes",
                "Automatic suggestions", "No data sent"]);
            assert!(!log.contains("Never run") && !log.contains("invented-password"));
            let marker = format!("DEPAPER_AI_WORKFLOW_APPROVAL: ollama {address} ");
            let line = log.lines().find_map(|s| s.strip_prefix(&marker)).unwrap();
            let (one,three) = line.split_once(',').unwrap();
            assert!(one.starts_with("1-") && three.starts_with("3-") && !three.contains(','));
            [one.to_owned(), three.to_owned()]
        };
        let original = preview("model");
        assert_eq!(original, preview("model"));
        test.run_sql("UPDATE depaper_workflows SET ai_revision='other' WHERE id=1").await;
        let changed = preview("model");
        assert_ne!(original[0], changed[0]);
        assert_eq!(original[1], changed[1]);
        let moved = preview("moved");
        assert_ne!(changed[0], moved[0]);
        assert_ne!(changed[1], moved[1]);
        assert_eq!(listener.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    }
}

#[tokio::test]
async fn the_ai_preview_keeps_private_addresses_out_of_messages() {
    let test = TestDatabase::create(System::Sqlite).await;
    common::prepare(
        &test.settings,
        &common::ptah().await,
        env!("CARGO_PKG_VERSION"),
    )
    .await
    .unwrap();
    let mut check = complete("check", &test);
    check.arg("--ai").env("PAPERLESS_AI_LLM_BACKEND", "ollama");
    for url in [
        "https://name:hidden-value@example.invalid/",
        "https://example.invalid/?key=hidden-value",
        "https://example.invalid/#hidden-value",
        "ftp://hidden-value.invalid",
        "https://hidden-value.invalid/\n",
    ] {
        let (code, log) = output(check.env("PAPERLESS_AI_LLM_ENDPOINT", url));
        assert_eq!(code, Some(1), "{log}");
        contains(&log, &["llm_endpoint"]);
        assert!(!log.contains("hidden-value"));
    }
    let file = test.directory.path().join("address");
    fs::write(&file, "https://secret-host.invalid/").unwrap();
    let (code, log) = output(
        check
            .env_remove("PAPERLESS_AI_LLM_ENDPOINT")
            .env("PAPERLESS_AI_LLM_ENDPOINT_FILE", &file),
    );
    assert_eq!(code, Some(1), "{log}");
    contains(&log, &["llm_endpoint", "secret file"]);
    assert!(!log.contains("secret-host"));

    // An unreadable file must not turn a private service into a public default.
    check.env("PAPERLESS_AI_LLM_BACKEND", "openai-like").env(
        "PAPERLESS_AI_LLM_ENDPOINT_FILE",
        test.directory.path().join("missing"),
    );
    let (code, log) = output(&mut check);
    assert_eq!(code, Some(1), "{log}");
    contains(&log, &["llm_endpoint", "secret file"]);
    assert!(!log.contains("api.openai.com"));

    // A saved endpoint needs no value from the environment.
    test.run_sql(
        r#"INSERT INTO depaper_configuration (name, value) VALUES ('llm_endpoint', '"https://saved.invalid/base/"')"#,
    )
    .await;
    let (code, log) = output(&mut check);
    assert_eq!(code, Some(0), "{log}");
    contains(
        &log,
        &["Language model: openai-like https://saved.invalid/base/"],
    );
    assert!(!log.contains("api.openai.com"));
}

on_every_system! {
    async fn the_ai_preview_counts_documents_and_uses_the_effective_settings(test: TestDatabase) {
        common::prepare(&test.settings, &common::ptah().await, env!("CARGO_PKG_VERSION")).await.unwrap();
        let mut check = complete("check", &test);
        check.arg("--ai");
        let preview = |check: &mut Command, expected: &[&str]| {
            let result = check.output().unwrap();
            let text = String::from_utf8(result.stdout).unwrap();
            let log = String::from_utf8(result.stderr).unwrap();
            assert!(result.status.success(), "{log}");
            contains(&text, expected);
            contains(&text, &["opening an inbox document", "up to five similar documents", "Preview only", "No data sent"]);
            for secret in ["secret-key-one", "secret-key-two", "Private title"] {
                assert!(!text.contains(secret) && !log.contains(secret));
            }
            text
        };
        preview(&mut check, &["AI setting: off", "Language model: off", "Embeddings: off",
                              "Documents: 0 total, 0 active, 0 in the trash"]);
        test.run_sql("INSERT INTO depaper_documents (id, title, title_fold, title_sort, created, added_at, modified_at, deleted_at, current_file_id, last_version_number)
                      VALUES (1, 'Private title', 'a', 'a', '2024-01-01', 1, 1, NULL, 11, 3),
                             (2, 'b', 'b', 'b', '2024-01-02', 2, 2, 4, 12, 1),
                             (3, 'c', 'c', 'c', '2024-01-03', 3, 3, NULL, 13, 1)").await;
        check.env("PAPERLESS_AI_ENABLED","true")
            .env("PAPERLESS_AI_LLM_BACKEND","openai-like")
            .env("PAPERLESS_AI_LLM_API_KEY","secret-key-one")
            .env("PAPERLESS_AI_LLM_EMBEDDING_API_KEY","secret-key-two")
            .env("PAPERLESS_AI_LLM_EMBEDDING_BACKEND","openai-like");
        preview(&mut check, &["AI setting: on","Language model: openai-like https://api.openai.com/v1",
                              "Embeddings: openai-like https://api.openai.com/v1",
                              "Documents: 3 total, 2 active, 1 in the trash"]);
        test.run_sql(r#"INSERT INTO depaper_configuration (name, value) VALUES
            ('ai_enabled', 'false'), ('llm_backend', '"ollama"'),
            ('llm_endpoint','"https://saved.invalid/base/"'),
            ('llm_embedding_backend','null'), ('llm_embedding_endpoint','""')"#).await;
        check.env("PAPERLESS_AI_LLM_ENDPOINT", "https://not-used.invalid/");
        let text = preview(&mut check, &["AI setting: off", "Language model: ollama https://saved.invalid/base/",
            "Embeddings: openai-like https://saved.invalid/base/"]);
        assert!(!text.contains("not-used"));
        check.env("PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT","https://separate.invalid/embedding");
        preview(&mut check, &["Embeddings: openai-like https://separate.invalid/embedding",
            "DEPAPER_AI_CHAT_APPROVAL: ollama https://saved.invalid/base/ | openai-like https://separate.invalid/embedding",
            "question to both services"]);
        test.run_sql(r#"UPDATE depaper_configuration SET value = '"huggingface"' WHERE name = 'llm_embedding_backend'"#).await;
        let text = preview(&mut check, &["Embeddings: huggingface (unavailable", "Ollama"]);
        assert!(!text.contains("separate.invalid"));
    }
}

on_every_system! {
    async fn a_history_that_does_not_go_on_is_a_warning(test: TestDatabase) {
        let mut migrate = program("migrate", &test.settings);
        assert!(migrate.env(MEDIA, test.directory.path()).status().unwrap().success());
        let warning = format!("{HISTORY} is off, but the archive has a history");
        let log = |name: &str, history: &str| {
            let mut command = program(name, &test.settings);
            command.env(MEDIA, test.directory.path()).env(HISTORY, history);
            match name {
                "serve" => Server::run(&mut command).read_until("listening on ").0,
                _ => output(&mut command).1,
            }
        };
        for name in ["serve", "check"] {
            assert!(!log(name, "false").contains(&warning));
        }
        test.run_sql(
            "INSERT INTO depaper_history_entries (object_kind, document_id, object_id, action, \
             recorded_at, changes) VALUES ('document', 1, 1, 'create', 5, '{}')",
        )
        .await;
        for name in ["serve", "check"] {
            contains(&log(name, "false"), &[&warning]);
            assert!(!log(name, "true").contains(&warning));
        }
    }
}
