//! The first administrator, and the way back without one: the checks of #82,
//! with the log line of a wrong password from #24.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod program;
mod terminal;

use std::process::{Command, Stdio};

use common::{TestDatabase, random_password, reveals};
use depaper_database::System;
use program::{MEDIA, Server, basic, get_with, post, program};
use serde_json::json;
use terminal::Terminal;

const NAME: &str = "PAPERLESS_ADMIN_USER";
const PASSWORD: &str = "PAPERLESS_ADMIN_PASSWORD";

/// Whether the superuser can sign in. Another user gets 403 for this path.
fn status(address: &str, name: &str, password: &str) -> String {
    let answer = get_with(address, "/api/users/", &basic(name, password));
    answer.split(' ').nth(1).unwrap().to_owned()
}

/// Runs a command to its end, and returns its exit code with all output.
fn output(command: &mut Command) -> (Option<i32>, String) {
    let output = command.output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

fn create(test: &TestDatabase, arguments: &[&str]) -> Command {
    let mut command = command("createsuperuser", test);
    command.args(arguments);
    command
}

/// A command that ends by itself.
fn command(name: &str, test: &TestDatabase) -> Command {
    let mut command = program(name, &test.settings);
    command.env(MEDIA, test.directory.path());
    command
}

on_every_system! {
    async fn the_environment_creates_the_first_administrator(test: TestDatabase) {
        let password = random_password();
        let start = |password: &str| {
            let mut program = program("serve", &test.settings);
            program.env(NAME, "admin").env(PASSWORD, password);
            Server::run(&mut program)
        };
        let mut server = start(&password);
        let (log, address) = server.read_until("listening on ");
        assert!(log.contains("created the administrator `admin`"), "{log}");
        assert_eq!(status(&address, "admin", &password), "200");
        let answer = get_with(&address, "/api/users/", &basic("admin", &password));
        assert!(answer.contains(r#""email":"root@localhost""#), "{answer}");
        assert!(answer.contains(r#""is_staff":true,"is_superuser":true"#), "{answer}");
        server.signal("-TERM");
        assert!(server.wait_for_end().success());
        let rest = server.rest_of_log();
        assert!(!reveals(&log, &password) && !reveals(&rest, &password), "{log}{rest}");

        // Another password in the environment changes nothing.
        let other = random_password();
        let server = start(&other);
        let (log, address) = server.read_until("listening on ");
        assert!(log.contains("the user `admin` exists"), "{log}");
        assert_eq!(status(&address, "admin", &password), "200");
        assert_eq!(status(&address, "admin", &other), "401");
        assert!(!reveals(&log, &other), "{log}");
    }
}

#[tokio::test]
async fn an_existing_account_stays_as_it_is() {
    let test = TestDatabase::create(System::Sqlite).await;
    let password = random_password();
    let mut anna = create(&test, &["--noinput", "--username", "anna"]);
    let (code, log) = output(anna.env("DJANGO_SUPERUSER_PASSWORD", &password));
    assert_eq!(code, Some(0), "{log}");
    test.run_sql("UPDATE depaper_users SET is_superuser = FALSE, is_staff = FALSE")
        .await;
    let mut command = command("manage_superuser", &test);
    command.env(PASSWORD, random_password());
    let (code, log) = output(command.env(NAME, "anna"));
    assert_eq!(code, Some(0), "{log}");
    assert!(log.contains("the user `anna` exists"), "{log}");

    let mut serve = program("serve", &test.settings);
    let server = Server::run(serve.env(NAME, "anna").env(PASSWORD, random_password()));
    let address = server.wait_for("listening on ");
    assert_eq!(status(&address, "anna", &password), "403");
}

/// Everybody who can open the server can take it over until then.
#[tokio::test]
async fn the_log_says_who_becomes_the_administrator() {
    const NOTE: &str = "the first person who signs up at /accounts/signup/ becomes the";
    let test = TestDatabase::create(System::Sqlite).await;
    let start = || Server::run(&mut program("serve", &test.settings));
    let server = start();
    let (log, address) = server.read_until("listening on ");
    assert!(log.contains(NOTE), "{log}");
    let page = get_with(&address, "/accounts/signup/", "");
    assert!(page.contains("<h1>Create the first account</h1>"), "{page}");
    drop(server);

    let mut anna = create(&test, &["--noinput", "--username", "anna"]);
    let (code, log) = output(anna.env("DJANGO_SUPERUSER_PASSWORD", random_password()));
    assert_eq!(code, Some(0), "{log}");
    let (log, _) = start().read_until("listening on ");
    assert!(!log.contains(NOTE), "{log}");
}

#[tokio::test]
async fn a_missing_password_does_not_stop_the_start() {
    let test = TestDatabase::create(System::Sqlite).await;
    let server = Server::run(program("serve", &test.settings).env(NAME, "admin"));
    let (log, address) = server.read_until("listening on ");
    assert!(log.contains("PAPERLESS_ADMIN_PASSWORD is not set"), "{log}");
    assert_eq!(status(&address, "admin", &random_password()), "401");
}

#[tokio::test]
async fn an_unusual_name_does_not_stop_the_start() {
    let password = random_password();
    for (given, name) in [
        ("my admin", "my admin"),
        (" admin ", "admin"),
        ("a:b", "a:b"),
    ] {
        let test = TestDatabase::create(System::Sqlite).await;
        let mut serve = program("serve", &test.settings);
        let server = Server::run(serve.env(NAME, given).env(PASSWORD, &password));
        let (log, address) = server.read_until("listening on ");
        assert!(
            log.contains(&format!("created the administrator `{name}`")),
            "{log}"
        );
        let is_unusual = log.contains(&format!("the name `{name}` works, but"));
        assert_eq!(is_unusual, name != "admin", "{log}");
        let json = json!({ "username": name, "password": password });
        let answer = post(&address, "/api/token/", &json);
        assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
    }
    // The command is for a new name, so it keeps the rule.
    let test = TestDatabase::create(System::Sqlite).await;
    let (code, log) = output(&mut create(&test, &["--noinput", "--username", "my admin"]));
    assert_eq!(code, Some(1), "{log}");
}

#[tokio::test]
async fn the_command_alone_creates_admin() {
    let test = TestDatabase::create(System::Sqlite).await;
    let password = random_password();
    let run = |name: &str| {
        let mut command = command("manage_superuser", &test);
        command.env(PASSWORD, &password);
        if !name.is_empty() {
            command.env(NAME, name);
        }
        let (code, log) = output(&mut command);
        assert_eq!(code, Some(0), "{log}");
        assert!(!reveals(&log, &password), "{log}");
        log
    };
    assert!(run("").contains("created the administrator `admin`"));
    assert!(run("").contains("the user `admin` exists"));
    assert!(run("ben").contains("there is a superuser"));
}

#[tokio::test]
async fn a_command_creates_another_superuser() {
    let test = TestDatabase::create(System::Sqlite).await;
    let arguments = [
        "--noinput",
        "--username",
        "ben",
        "--email",
        "ben@example.test",
    ];
    let (code, log) = output(&mut create(&test, &arguments));
    assert_eq!(code, Some(0), "{log}");
    assert!(log.contains("nobody can sign in as `ben`"), "{log}");
    let (code, log) = output(&mut create(&test, &arguments));
    assert_eq!(code, Some(1), "{log}");
    assert!(log.contains("Another user has this name"), "{log}");
    // The second source of the password.
    let password = random_password();
    let mut third = create(&test, &["--no-input", "--username", "third"]);
    let (code, log) = output(third.env("PAPERLESS_ADMIN_PASSWORD", &password));
    assert_eq!(code, Some(0), "{log}");
    assert!(!log.contains("nobody can sign in"), "{log}");

    let (code, log) = output(&mut create(&test, &["--noinput"]));
    assert_eq!(code, Some(1), "{log}");
    let (code, log) = output(create(&test, &[]).stdin(Stdio::null()));
    assert!(code == Some(1) && log.contains("--noinput"), "{log}");

    // While the server runs, and with a superuser in the database.
    let server = Server::start("serve", &test.settings);
    let address = server.wait_for("listening on ");
    assert_eq!(status(&address, "third", &password), "200");
    let first = random_password();
    let mut second = create(&test, &["--noinput", "--username", "second"]);
    second.env("PAPERLESS_ADMIN_PASSWORD", &password);
    let (code, log) = output(second.env("DJANGO_SUPERUSER_PASSWORD", &first));
    assert_eq!(code, Some(0), "{log}");
    assert!(!reveals(&log, &first), "{log}");
    assert_eq!(status(&address, "second", &first), "200");
    assert_eq!(status(&address, "ben", &random_password()), "401");
}

#[tokio::test]
async fn a_terminal_does_not_show_the_password() {
    let test = TestDatabase::create(System::Sqlite).await;
    let password = random_password();
    let mut terminal = Terminal::start(&create(&test, &[]));
    terminal.answer("User name: ", "anna");
    terminal.answer("Mail address: ", "anna@example.org");
    terminal.answer("Password: ", &password[..5]);
    terminal.answer("Password again: ", &password[..5]);
    terminal.answer("anyway? [y/N] ", "n");
    terminal.answer("Password: ", &password);
    terminal.answer("Password again: ", &password);
    let (is_success, shown) = terminal.end();
    assert!(is_success, "{shown}");
    assert!(!shown.contains(&password[..5]), "{shown}");
    let server = Server::start("serve", &test.settings);
    let address = server.wait_for("listening on ");
    assert_eq!(status(&address, "anna", &password), "200");
}

#[tokio::test]
async fn a_wrong_password_has_a_line_in_the_log() {
    let test = TestDatabase::create(System::Sqlite).await;
    let mut serve = program("serve", &test.settings);
    let server = Server::run(serve.env("PAPERLESS_ALLOWED_HOSTS", "localhost"));
    let address = server.wait_for("listening on ");
    let password = random_password();
    assert_eq!(status(&address, "anna", &password), "401");
    assert_eq!(
        status(&address, "x` from IP `9.9.9.9`.\ny", &password),
        "401"
    );
    let (before, line) = server.read_until(" INFO paperless.auth: ");
    let expected = "Login failed for user `anna` from private IP `127.0.0.1`.";
    assert_eq!((before.as_str(), line.as_str()), ("", expected));
    let (before, line) = server.read_until(" INFO paperless.auth: ");
    let expected = "Login failed for user `x_ from IP _9.9.9.9_._y` from private IP `127.0.0.1`.";
    assert_eq!((before.as_str(), line.as_str()), ("", expected));
}

#[tokio::test]
async fn a_wrong_code_has_the_same_line() {
    let test = TestDatabase::create(System::Sqlite).await;
    let password = random_password();
    let mut anna = create(&test, &["--noinput", "--username", "anna"]);
    let (code, log) = output(anna.env("DJANGO_SUPERUSER_PASSWORD", &password));
    assert_eq!(code, Some(0), "{log}");
    test.run_sql(
        "INSERT INTO depaper_second_factors (user_id, kind, secret, created_at) \
         SELECT id, 'totp', '{\"secret\": \"ABCDEFGHABCDEFGH\"}', 0 FROM depaper_users \
         WHERE username = 'anna'",
    )
    .await;
    let mut serve = program("serve", &test.settings);
    let server = Server::run(serve.env("PAPERLESS_ALLOWED_HOSTS", "localhost"));
    let address = server.wait_for("listening on ");
    // A client asks without a code first, so this is no attempt.
    let mut json = json!({ "username": "anna", "password": password });
    let answer = post(&address, "/api/token/", &json);
    assert!(answer.contains("MFA code is required"), "{answer}");
    json["code"] = "wrong".into();
    let answer = post(&address, "/api/token/", &json);
    assert!(answer.contains("Invalid MFA code"), "{answer}");
    let (before, line) = server.read_until(" INFO paperless.auth: ");
    let expected = "Login failed for user `anna` from private IP `127.0.0.1`.";
    assert_eq!((before.as_str(), line.as_str()), ("", expected));
    server.signal("-TERM");
    let rest = server.rest_of_log();
    assert!(!rest.contains("paperless.auth"), "{rest}");
}
