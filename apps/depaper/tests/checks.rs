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
