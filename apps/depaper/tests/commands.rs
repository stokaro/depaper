//! The maintenance commands under the names that scripts call: the checks of
//! #71.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod program;
mod terminal;

use std::process::{Command, Stdio};

use common::{TestDatabase, random_password, reveals};
use depaper_database::System;
use program::{MEDIA, Server, basic, get_with, program};
use terminal::Terminal;

/// The names on the search path of the container.
const SHORT_NAMES: [&str; 17] = [
    "convert_mariadb_uuid",
    "createsuperuser",
    "document_archiver",
    "document_consumer",
    "document_create_classifier",
    "document_exporter",
    "document_fuzzy_match",
    "document_importer",
    "document_index",
    "document_llmindex",
    "document_renamer",
    "document_retagger",
    "document_sanity_checker",
    "document_thumbnails",
    "mail_fetcher",
    "manage_superuser",
    "prune_audit_logs",
];

/// These work only behind `python3 manage.py`.
const LONG_NAMES: [&str; 4] = ["changepassword", "check", "invalidate_cachalot", "migrate"];

/// Runs a command to its end, without a terminal. Returns its exit code with
/// all output.
fn output(command: &mut Command) -> (Option<i32>, String) {
    let output = command.stdin(Stdio::null()).output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

fn command(test: &TestDatabase, arguments: &[&str]) -> Command {
    let mut command = program(arguments[0], &test.settings);
    command
        .args(&arguments[1..])
        .env(MEDIA, test.directory.path());
    command
}

fn has_control_characters(text: &str) -> bool {
    text.chars().any(|sign| sign.is_control() && sign != '\n')
}

#[tokio::test]
async fn every_name_has_a_help() {
    let test = TestDatabase::create(System::Sqlite).await;
    for name in SHORT_NAMES.into_iter().chain(LONG_NAMES) {
        let mut help = command(&test, &[name, "--help"]);
        // Somebody can ask for help because the settings are wrong.
        help.env("PAPERLESS_TIME_ZONE", "Mars/Olympus");
        let (code, text) = output(&mut help);
        assert_eq!(code, Some(0), "{name}: {text}");
        assert!(text.contains(&format!("Usage: depaper {name}")), "{text}");
        assert!(!has_control_characters(&text), "{text:?}");
    }
    assert!(!test.directory.path().join("depaper.sqlite3").exists());
}

#[tokio::test]
async fn invalid_index_commands_never_open_the_archive() {
    let test = TestDatabase::create(System::Sqlite).await;
    for arguments in [
        &["document_llmindex"][..],
        &["document_llmindex", "../export", "--data-only", "-x"],
        &["document_llmindex", "/does/not/exist", "--no-progress-bar"],
    ] {
        let (code, text) = output(&mut command(&test, arguments));
        assert_eq!(code, Some(2), "{arguments:?} {text}");
        if arguments.len() == 1 {
            assert!(text.contains("document_llmindex"), "{text}");
        } else if arguments.contains(&"--data-only") {
            assert!(text.contains("unexpected argument '--data-only'"), "{text}");
        } else {
            assert!(
                text.contains("invalid value") && text.contains(arguments[1]),
                "{text}"
            );
            for action in ["rebuild", "update", "compact", "migrate"] {
                assert!(text.contains(action), "{text}");
            }
        }
        assert!(!has_control_characters(&text), "{text:?}");
    }
    assert!(!test.directory.path().join("depaper.sqlite3").exists());
}

#[tokio::test]
async fn invalidating_the_read_cache_needs_no_database() {
    let test = TestDatabase::create(System::Sqlite).await;
    let (code, text) = output(&mut command(&test, &["invalidate_cachalot"]));
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("nothing to clear"), "{text}");
    assert!(!test.directory.path().join("depaper.sqlite3").exists());
    let (code, _) = output(&mut command(&test, &["invalidate_cachalot", "--unknown"]));
    assert_eq!(code, Some(2));
}

/// Old notes tell the users of MariaDB to run it before an update.
#[tokio::test]
async fn the_command_for_uuids_has_nothing_to_do() {
    let test = TestDatabase::create(System::Sqlite).await;
    let (code, text) = output(&mut command(&test, &["convert_mariadb_uuid"]));
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("nothing to convert"), "{text}");
    let (code, text) = output(&mut command(&test, &["convert_mariadb_uuid", "--all"]));
    assert_eq!(code, Some(2), "{text}");
}

#[tokio::test]
async fn other_names_and_wrong_options_change_nothing() {
    let test = TestDatabase::create(System::Sqlite).await;
    for name in ["shell", "dbshell", "runserver", "document_expoter"] {
        let (code, text) = output(&mut command(&test, &[name]));
        assert_eq!(code, Some(2), "{text}");
        let expected = format!("Depaper has no command {name:?}");
        assert!(text.contains(&expected), "{text}");
    }
    for arguments in [
        &["migrate", "--bogus"][..],
        &["check", "--bogus"],
        &["changepassword", "anna", "--bogus"],
        &["changepassword"],
        &["createsuperuser", "--bogus"],
        &["manage_superuser", "--bogus"],
        &["document_index", "reindex", "--bogus"],
        &["document_retagger", "--id-range", "5"],
        &["document_retagger", "--id-range", "a", "b"],
        &["document_retagger", "--id-range", "1", "3", "7"],
        &["prune_audit_logs", "--bogus"],
        &["document_archiver", "-d", "x"],
        &["document_archiver", "--processes", "x"],
        &["document_thumbnails", "-f"],
    ] {
        let (code, text) = output(&mut command(&test, arguments));
        assert_eq!(code, Some(2), "{arguments:?} {text}");
        assert!(!has_control_characters(&text), "{text:?}");
    }
    assert!(!test.directory.path().join("depaper.sqlite3").exists());
}

#[tokio::test]
async fn a_command_without_a_terminal_writes_plain_lines() {
    let test = TestDatabase::create(System::Sqlite).await;
    for arguments in [
        &["migrate"][..],
        &["migrate", "--noinput"],
        &["migrate", "--no-input"],
        &["manage_superuser"],
        &["document_index", "reindex"],
        &["document_retagger"],
        &[
            "document_retagger",
            "-c",
            "-T",
            "-t",
            "-s",
            "--suggest",
            "--no-progress-bar",
            "--base-url",
            "https://archive.example.test",
        ],
        &["prune_audit_logs"],
        &["prune_audit_logs", "--no-progress-bar"],
        &["document_archiver", "--no-progress-bar"],
        &["document_thumbnails", "--processes", "1"],
        &[
            "document_fuzzy_match",
            "--processes",
            "1",
            "--no-progress-bar",
        ],
        &["check"],
    ] {
        let (code, text) = output(&mut command(&test, arguments));
        assert_eq!(code, Some(0), "{arguments:?} {text}");
        assert!(!has_control_characters(&text), "{text:?}");
    }
}

/// The status of a request that only somebody with an account can send.
fn status(address: &str, name: &str, password: &str) -> String {
    let answer = get_with(address, "/api/tags/", &basic(name, password));
    answer.split(' ').nth(1).unwrap().to_owned()
}

on_every_system! {
    async fn read_cache_settings_do_not_hide_a_renamed_tag(test: TestDatabase) {
        let password = random_password();
        let mut serve = command(&test, &["serve"]);
        serve
            .env("PAPERLESS_ADMIN_USER", "anna")
            .env("PAPERLESS_ADMIN_PASSWORD", &password)
            .env("PAPERLESS_DB_READ_CACHE_ENABLED", "true")
            .env("PAPERLESS_READ_CACHE_TTL", "3600")
            .env("PAPERLESS_READ_CACHE_REDIS_URL", "redis://unused.invalid/1");
        let server = Server::run(&mut serve);
        let (log, address) = server.read_until("listening on ");
        assert_eq!(log.matches("database read cache").count(), 1);
        test.run_sql(
            "INSERT INTO depaper_tags (id, name, name_sort, name_fold, color, is_inbox_tag, \
             match_text, match_algorithm, match_ignores_case) \
             VALUES (1, 'Old', 'old', 'old', '', FALSE, '', 0, TRUE)"
        ).await;
        let tag = || get_with(&address, "/api/tags/1/", &basic("anna", &password));
        assert!(tag().contains("\"Old\""));
        test.run_sql(
            "UPDATE depaper_tags SET name = 'New', name_sort = 'new', name_fold = 'new' WHERE id = 1"
        ).await;
        let (code, text) = output(&mut command(&test, &["invalidate_cachalot"]));
        assert_eq!(code, Some(0), "{text}");
        assert!(tag().contains("\"New\""));
    }

    async fn the_history_loses_entries_without_an_object(test: TestDatabase) {
        let (code, text) = output(&mut command(&test, &["migrate"]));
        assert_eq!(code, Some(0), "{text}");
        test.run_sql(
            "INSERT INTO depaper_tags (id, name, name_sort, name_fold, color, is_inbox_tag, \
             match_text, match_algorithm, match_ignores_case) \
             VALUES (1, 'a', 'a', 'a', '', FALSE, '', 0, TRUE)"
        ).await;
        test.run_sql(
            "INSERT INTO depaper_history_entries (object_kind, object_id, action, recorded_at, \
             changes) VALUES ('tag', 1, 'update', 1, '{}'), ('tag', 4711, 'update', 1, '{}'), \
             ('document', 4712, 'update', 1, '{}')"
        ).await;
        // The server runs meanwhile.
        let mut serve = command(&test, &["serve"]);
        let server = Server::run(&mut serve);
        server.wait_for("listening on ");
        for (lines, gone) in [(vec!["tag 4711", "document 4712"], 2), (vec![], 0)] {
            let (code, text) = output(&mut command(&test, &["prune_audit_logs"]));
            assert_eq!(code, Some(0), "{text}");
            let about = "an entry is gone, because its object does not exist: ";
            let found: Vec<_> = text.lines().filter_map(|line| line.split_once(about)).collect();
            assert_eq!(found.iter().map(|(_, object)| *object).collect::<Vec<_>>(), lines, "{text}");
            assert!(text.contains(&format!("deleted history entries: {gone}")), "{text}");
        }
    }

    async fn a_user_gets_another_password(test: TestDatabase) {
        let (old, new) = (random_password(), random_password());
        let mut create = command(&test, &["createsuperuser", "--noinput", "--username", "anna"]);
        let (code, text) = output(create.env("DJANGO_SUPERUSER_PASSWORD", &old));
        assert_eq!(code, Some(0), "{text}");
        let mut serve = command(&test, &["serve"]);
        let server = Server::run(&mut serve);
        let address = server.wait_for("listening on ");
        assert_eq!(status(&address, "anna", &old), "200");

        // The server runs meanwhile.
        let mut terminal = Terminal::start(&command(&test, &["changepassword", "anna"]));
        terminal.answer("New password: ", &new[..5]);
        terminal.answer("New password again: ", &new[..5]);
        terminal.answer("anyway? [y/N] ", "n");
        terminal.answer("New password: ", &new);
        terminal.answer("New password again: ", &new);
        let (is_success, shown) = terminal.end();
        assert!(is_success, "{shown}");
        assert!(shown.contains("`anna` has a new password"), "{shown}");
        assert!(!reveals(&shown, &new) && !shown.contains(&new[..5]), "{shown}");
        assert_eq!(status(&address, "anna", &new), "200");
        assert_eq!(status(&address, "anna", &old), "401");
    }
}

#[tokio::test]
async fn a_password_needs_a_user_and_a_terminal() {
    let test = TestDatabase::create(System::Sqlite).await;
    let (code, text) = output(&mut command(&test, &["changepassword", "nobody"]));
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("there is no user `nobody`"), "{text}");

    let mut create = command(
        &test,
        &["createsuperuser", "--noinput", "--username", "anna"],
    );
    assert_eq!(output(&mut create).0, Some(0));
    let (code, text) = output(&mut command(&test, &["changepassword", "anna"]));
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("there is no terminal"), "{text}");
}
