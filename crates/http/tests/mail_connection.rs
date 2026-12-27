//! The test of a mail account, against a mail server: the checks of #120. The
//! connection itself has its tests in `crates/mail/tests`.

#[path = "../../mail/tests/common/certificates.rs"]
mod certificates;
mod common;
#[path = "../../mail/tests/common/mailbox.rs"]
mod mailbox;

use std::time::{Duration, Instant};

use common::{Answer, Server, TestDatabase, User, random_password};
use depaper_database::System;
use depaper_mail::Security;
use mailbox::{Behavior, Server as MailServer};
use serde_json::{Value, json};

const ACCOUNTS: &str = "/api/mail_accounts/";
const TEST: &str = "/api/mail_accounts/test/";
const MASK: &str = "**********";
const CERTIFICATES: &str = "PAPERLESS_EMAIL_CERTIFICATE_LOCATION";
const INTERNAL: &str = "PAPERLESS_EMAIL_ALLOW_INTERNAL_HOSTS";
const CLERK: [&str; 3] = ["view_mailaccount", "add_mailaccount", "change_mailaccount"];

async fn server(variables: &[(&str, &str)]) -> Server {
    Server::with(TestDatabase::create(System::Sqlite).await, variables).await
}

async fn mail_server(security: Security, password: &str) -> MailServer {
    MailServer::start(Behavior::new(security, format!("ada {password}"))).await
}

fn account(server: &MailServer, security: u8, password: &str) -> Value {
    json!({
        "imap_server": "localhost",
        "imap_port": server.port,
        "imap_security": security,
        "username": "ada",
        "password": password,
    })
}

fn with(mut object: Value, more: Value) -> Value {
    let more = more.as_object().unwrap().clone();
    object.as_object_mut().unwrap().extend(more);
    object
}

/// Clients show the text of such an answer as it is.
fn plain(answer: &Answer, status: u16) {
    assert_eq!(answer.status.as_u16(), status, "{}", answer.text);
    assert_eq!(answer.header("content-type"), "text/plain; charset=utf-8");
    assert!(!answer.text.is_empty());
}

/// An account in the database of this user.
async fn stored(user: &User<'_>, account: &Value) -> Value {
    let account = with(account.clone(), json!({ "name": "Box" }));
    user.create(ACCOUNTS, account).await
}

#[tokio::test]
async fn right_login_data_are_confirmed_and_nothing_is_stored() {
    let password = random_password() + "ä";
    let mails = mail_server(Security::Off, &password).await;
    let server = server(&[]).await;
    let anna = server.user("anna", &CLERK).await;
    let input = account(&mails, 1, &password);
    let answer = anna.send("POST", TEST, input.clone()).await;
    assert_eq!(answer.ok(), &json!({ "success": true }));
    let named = with(input, json!({ "name": "Box", "id": null }));
    anna.send("POST", TEST, named).await.ok();
    assert!(anna.get(ACCOUNTS).await.results().is_empty());
    assert_eq!(mails.heard().logins.len(), 2);

    let missing = anna.send("POST", TEST, json!({})).await;
    missing.wrong(&["imap_port", "imap_server", "password", "username"]);
}

#[tokio::test]
async fn each_failure_has_a_general_text() {
    let password = random_password();
    let mails = mail_server(Security::Off, &password).await;
    let server = server(&[]).await;
    let anna = server.user("anna", &CLERK).await;
    let right = account(&mails, 1, &password);
    let begin = Instant::now();
    for (change, text) in [
        (json!({ "password": random_password() }), "did not accept"),
        (json!({ "username": "bert" }), "did not accept"),
        (json!({ "imap_server": "nobody.invalid" }), "cannot sign in"),
        // Nobody listens there.
        (json!({ "imap_port": 1 }), "cannot sign in"),
        (json!({ "imap_security": 2 }), "cannot sign in"),
        (
            json!({ "imap_security": 3, "imap_port": 993 }),
            "cannot sign in",
        ),
    ] {
        let answer = anna.send("POST", TEST, with(right.clone(), change)).await;
        plain(&answer, 400);
        assert!(answer.text.contains(text), "{}", answer.text);
        // The reason is only in the log.
        for detail in ["AUTHENTICATIONFAILED", "refused", "993", &password] {
            assert!(!answer.text.contains(detail), "{}", answer.text);
        }
    }
    assert!(begin.elapsed().as_secs() < 60);
}

#[tokio::test]
async fn a_stored_password_is_only_for_its_server() {
    let password = random_password();
    let mails = mail_server(Security::Off, &password).await;
    let other = mail_server(Security::Off, &password).await;
    let server = server(&[]).await;
    let anna = server.user("anna", &CLERK).await;
    let new = stored(&anna, &account(&mails, 1, &password)).await;
    let id = json!({ "id": new["id"] });
    let masked = json!({ "id": new["id"], "password": MASK });
    let input = with(account(&mails, 1, &password), masked);
    anna.send("POST", TEST, input.clone()).await.ok();
    // The form sends the account as it got it.
    anna.send("POST", TEST, new.clone()).await.ok();
    for change in [
        json!({ "imap_port": other.port }),
        json!({ "imap_server": "127.0.0.1" }),
        json!({ "imap_security": 3 }),
    ] {
        let answer = anna.send("POST", TEST, with(input.clone(), change)).await;
        answer.wrong(&["password"]);
    }
    assert_eq!(mails.heard().connections, 2);
    assert_eq!(other.heard().connections, 0);

    let moved = with(account(&other, 1, &password), id);
    anna.send("POST", TEST, moved).await.ok();
    assert_eq!(other.heard().connections, 1);
    let other_user = with(input, json!({ "username": "bert" }));
    plain(&anna.send("POST", TEST, other_user).await, 400);
    let path = format!("{ACCOUNTS}{}/", new["id"]);
    assert_eq!(anna.get(&path).await.ok(), &new);

    // The key of the server has changed since then.
    let sealed = "UPDATE depaper_mail_accounts SET password = 'sealed:1:AAAA'";
    server.test.sql(sealed).await;
    let answer = anna.send("POST", TEST, new).await;
    answer.wrong(&["password"]);
    assert!(answer.text.contains("Enter it again"), "{}", answer.text);
}

/// The mail server takes the connections and says nothing.
#[tokio::test]
async fn one_user_cannot_take_all_places() {
    let mails = MailServer::start(Behavior {
        silent_after: Some(0),
        ..Behavior::new(Security::Off, String::new())
    });
    let mails = mails.await;
    let database = TestDatabase::create(System::Sqlite).await;
    let server = Server::with_settings(database, &[], |settings| {
        let patience = Duration::from_secs(3);
        settings.mailboxes = settings.mailboxes.clone().with_patience(patience);
    });
    let server = server.await;
    let anna = server.user("anna", &CLERK).await;
    let bert = server.user("bert", &CLERK).await;
    let input = account(&mails, 1, &random_password());
    let test = async |user: &User<'_>| user.send("POST", TEST, input.clone()).await;
    let others = async {
        while mails.heard().connections < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let third = test(&anna).await;
        third.refused(429);
        assert_eq!(third.header("retry-after"), "30");
        plain(&test(&bert).await, 400);
    };
    let (first, second, ()) = tokio::join!(test(&anna), test(&anna), others);
    plain(&first, 400);
    plain(&second, 400);
    assert_eq!(mails.heard().connections, 3);
    // The places are free again.
    plain(&test(&anna).await, 400);
}

#[tokio::test]
async fn a_test_needs_the_right_to_save_the_account() {
    let password = random_password();
    let mails = mail_server(Security::Off, &password).await;
    let server = server(&[]).await;
    let anna = server.user("anna", &CLERK).await;
    let bert = server.user("bert", &CLERK).await;
    let viewer = server.user("clara", &["view_mailaccount"]).await;
    let adder = server.user("dora", &["add_mailaccount"]).await;
    let new = stored(&anna, &account(&mails, 1, &password)).await;
    let input = account(&mails, 1, &password);
    let existing = with(input.clone(), json!({ "id": new["id"] }));

    adder.send("POST", TEST, input.clone()).await.ok();
    let connections = mails.heard().connections;
    plain(&viewer.send("POST", TEST, input.clone()).await, 403);
    for user in [&viewer, &adder, &bert] {
        plain(&user.send("POST", TEST, existing.clone()).await, 403);
    }
    let unknown = with(input.clone(), json!({ "id": 4711 }));
    plain(&anna.send("POST", TEST, unknown).await, 403);
    let nobody = server.post(TEST, &input).send().await;
    assert_eq!(nobody.status.as_u16(), 401);
    assert_eq!(mails.heard().connections, connections);
}

#[tokio::test]
async fn the_settings_decide_about_authorities_and_internal_servers() {
    let password = random_password();
    let mails = mail_server(Security::Tls, &password).await;
    let authority = mails.authority.to_str().unwrap();
    let mut server = server(&[]).await;
    let input = account(&mails, 2, &password);
    for (variables, status) in [
        (&[][..], 400),
        (&[(CERTIFICATES, authority)], 200),
        (&[(CERTIFICATES, authority), (INTERNAL, "false")], 400),
    ] {
        server.restart(variables);
        let name = format!("admin{}", variables.len());
        let admin = server.superuser(&name).await;
        let answer = admin.send("POST", TEST, input.clone()).await;
        assert_eq!(answer.status.as_u16(), status, "{}", answer.text);
        // Everything that the user has typed is right.
        let is_about_certificate = answer.text.contains("certificate");
        assert_eq!(
            is_about_certificate,
            variables.is_empty(),
            "{}",
            answer.text
        );
    }
    assert_eq!(mails.heard().logins.len(), 1);
}

/// The one who shares an account does not share the right to fetch its mails.
#[tokio::test]
async fn a_fetch_is_for_the_owner_of_the_account() {
    let password = random_password();
    let mails = mail_server(Security::Off, &password).await;
    let server = server(&[]).await;
    let anna = server.user("anna", &CLERK).await;
    let bert = server.user("bert", &CLERK).await;
    let reader = server
        .user("reader", &["view_mailaccount", "change_mailaccount"])
        .await;
    let admin = server.superuser("admin").await;
    let own = stored(&anna, &account(&mails, 1, &password)).await;
    let path = format!("{ACCOUNTS}{}/", own["id"]);
    let process = format!("{path}process/");
    let status = async |user: &User<'_>| {
        let answer = user.send("POST", &process, json!({})).await;
        answer.status.as_u16()
    };
    // For Bert, there is no such account.
    assert_eq!(status(&bert).await, 404);
    let everybody = json!({ "users": [bert.id, reader.id], "groups": [] });
    let shared = json!({ "set_permissions": { "view": everybody, "change": everybody } });
    anna.send("PATCH", &path, shared).await.ok();
    assert_eq!(status(&bert).await, 403);
    assert_eq!(status(&reader).await, 403);
    for user in [&anna, &admin] {
        let answer = user.send("POST", &process, json!({})).await;
        assert_eq!(answer.ok(), &json!({ "result": "OK" }));
    }
    let free = json!({ "owner": null });
    anna.send("PATCH", &path, free).await.ok();
    assert_eq!(status(&bert).await, 200);
    assert_eq!(status(&reader).await, 403);
    let tasks = admin.get("/api/tasks/?ordering=date_created").await;
    let tasks: Vec<_> = tasks.results().iter().collect();
    assert_eq!(tasks.len(), 3);
    for (task, owner) in tasks.into_iter().zip([anna.id, admin.id, bert.id]) {
        assert_eq!(task["task_type"], "mail_fetch");
        assert_eq!(task["trigger_source"], "manual");
        assert_eq!(task["owner"], owner);
        assert_eq!(task["input_data"], json!({ "account_ids": [own["id"]] }));
    }
    let missing = format!("{ACCOUNTS}4711/process/");
    admin.send("POST", &missing, json!({})).await.refused(404);
}
