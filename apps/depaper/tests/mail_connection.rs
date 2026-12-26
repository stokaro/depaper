//! What the log of the program says about the sign-in to a mailbox.

#[path = "../../../crates/mail/tests/common/certificates.rs"]
mod certificates;
#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "../../../crates/mail/tests/common/mailbox.rs"]
mod mailbox;
#[allow(dead_code)]
mod program;

use common::{TestDatabase, random_password, reveals};
use depaper_database::System;
use depaper_mail::Security;
use program::{Server, basic, exchange, program};
use serde_json::{Value, json};

/// The mail server repeats each wrong login.
#[tokio::test(flavor = "multi_thread")]
async fn no_password_of_a_mail_account_is_in_the_most_detailed_log() {
    let test = TestDatabase::create(System::Sqlite).await;
    let admin = random_password();
    let mut serve = program("serve", &test.settings);
    serve
        .env("PAPERLESS_DEBUG", "true")
        .env("PAPERLESS_ADMIN_USER", "admin")
        .env("PAPERLESS_ADMIN_PASSWORD", &admin);
    let mut server = Server::run(&mut serve);
    let (before, address) = server.read_until("listening on ");
    assert!(before.contains(" DEBUG "), "{before}");
    let credential = basic("admin", &admin);
    let post = |path: &str, json: &Value| {
        let headers = [
            ("Authorization", &*credential),
            ("Content-Type", "application/json"),
        ];
        let content = json.to_string();
        let answer = exchange(
            &address,
            &format!("POST {path}"),
            &headers,
            content.as_bytes(),
        );
        let (status, content) = answer.unwrap();
        (status, String::from_utf8(content).unwrap())
    };

    let right = random_password();
    let behavior = mailbox::Behavior::new(Security::Off, format!("ada {right}"));
    let mails = mailbox::Server::start(behavior).await;
    let wrong = [
        (random_password(), false),
        (random_password() + "ä", false),
        (random_password(), true),
    ];
    let account = |password: &str, is_token: bool| {
        json!({
            "name": "Box",
            "imap_server": "localhost",
            "imap_port": mails.port,
            "imap_security": 1,
            "username": "ada",
            "password": password,
            "is_token": is_token,
        })
    };
    let (status, created) = post("/api/mail_accounts/", &account(&right, false));
    assert_eq!(status, 201, "{created}");
    let mut stored = account(&right, false);
    stored["password"] = json!("****");
    stored["id"] = serde_json::from_str::<Value>(&created).unwrap()["id"].clone();
    let mut answers = vec![created];
    for (account, expected) in [(account(&right, false), 200), (stored, 200)] {
        let (status, answer) = post("/api/mail_accounts/test/", &account);
        assert_eq!(status, expected, "{answer}");
        answers.push(answer);
    }
    for (password, is_token) in &wrong {
        let (status, answer) = post("/api/mail_accounts/test/", &account(password, *is_token));
        assert_eq!(status, 400, "{answer}");
        answers.push(answer);
    }
    assert_eq!(mails.heard().logins.len(), 5);

    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let log = before + &server.rest_of_log();
    // The refusals are in the log, with the words of the server.
    assert_eq!(log.matches("AUTHENTICATIONFAILED").count(), 3, "{log}");
    assert_eq!(log.matches("[hidden]").count(), 6, "{log}");
    for password in wrong.iter().map(|(password, _)| password).chain([&right]) {
        assert!(!reveals(&log, password), "a password is in the log");
        for answer in &answers {
            assert!(!reveals(answer, password), "a password is in an answer");
        }
    }
}
