//! Turning the authenticator app on and off through the API: the checks of #76.
//! `second_step.rs` has those for the page with the code.

mod common;
#[path = "../../core/tests/common/log.rs"]
mod log;

use common::browser::{Browser, CODE, LOGIN};
use common::{App, Server, TestDatabase, User, random_password};
use depaper_database::System;
use log::Log;
use serde_json::{Value, json};

const APP: &str = "/api/profile/totp/";
const TOKEN: &str = "/api/token/";
const TYPES: &str = "/api/document_types/";
const USERS: &str = "/api/users/";

async fn server_with(variables: &[(&str, &str)]) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    Server::with(database, variables).await
}

async fn server() -> Server {
    server_with(&[("PAPERLESS_TOKEN_THROTTLE_RATE", "1000/min")]).await
}

/// What a user has on the phone and on paper.
struct Protected {
    app: App,
    secret: String,
    /// The code that has turned the protection on.
    first_code: String,
    recovery_codes: Vec<String>,
}

async fn turn_on(user: &User<'_>) -> Protected {
    let secret = user.get(APP).await.ok()["secret"].clone();
    let secret = secret.as_str().unwrap().to_owned();
    let app = App::with_secret(&secret);
    let first_code = app.code(0);
    let json = json!({ "secret": secret, "code": first_code });
    let answer = user.send("POST", APP, json).await;
    assert_eq!(answer.ok()["success"], true);
    let codes = answer.json["recovery_codes"].as_array().unwrap();
    let codes = codes.iter().map(|code| code.as_str().unwrap().to_owned());
    Protected {
        app,
        secret,
        first_code,
        recovery_codes: codes.collect(),
    }
}

/// The status of a request with the name and the password.
async fn basic(server: &Server, user: &User<'_>) -> u16 {
    let request = server.get(TYPES).basic(&user.name, &user.password);
    request.send().await.status.as_u16()
}

/// Whether the sign-in on the page asks for a code.
async fn asks_for_code(server: &Server, user: &User<'_>) -> bool {
    let browser = Browser::new(server);
    let answer = browser.sign_in(LOGIN, &user.name, &user.password).await;
    let is_asked = answer.leads_to().starts_with(CODE);
    assert_eq!(is_asked, browser.cookie("sessionid").is_none());
    is_asked
}

#[tokio::test]
async fn a_right_code_turns_the_protection_on() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_documenttype"]).await;
    let has_app = async || {
        let user = admin.get(&format!("{USERS}{}/", anna.id)).await;
        user.ok()["is_mfa_enabled"].as_bool().unwrap()
    };
    server.get(APP).send().await.refused(401);
    let [first, second] = [anna.get(APP).await, anna.get(APP).await];
    let secret = first.ok()["secret"].as_str().unwrap();
    assert_ne!(second.ok()["secret"], secret);
    let address = format!("otpauth://totp/anna?secret={secret}&issuer=Depaper");
    assert_eq!(first.json["url"], address);
    let picture = first.json["qr_svg"].as_str().unwrap();
    assert!(picture.starts_with("<svg xmlns="), "no picture");
    assert!(first.header("cache-control").contains("no-store"));

    let app = App::with_secret(secret);
    let wrong = App::with_secret(second.json["secret"].as_str().unwrap()).code(0);
    let send = async |json: Value| anna.send("POST", APP, json).await;
    let answer = send(json!({ "secret": secret, "code": wrong })).await;
    let refused = json!({ "success": false, "recovery_codes": null });
    assert_eq!(answer.ok(), &refused);
    for (json, fields) in [
        (json!({}), &["code", "secret"][..]),
        (json!({ "secret": secret }), &["code"]),
        (json!({ "secret": secret, "code": null }), &["code"]),
        (json!({ "code": "123456" }), &["secret"]),
        (
            json!({ "code": "123456", "secret": "a secret" }),
            &["secret"],
        ),
    ] {
        send(json).await.wrong(fields);
    }
    assert!(!has_app().await);
    assert_eq!(basic(&server, &anna).await, 200);
    assert!(!asks_for_code(&server, &anna).await);

    let answer = send(json!({ "secret": secret, "code": app.code(0) })).await;
    assert_eq!(answer.ok()["success"], true);
    let codes = answer.json["recovery_codes"].as_array().unwrap();
    assert_eq!(codes.len(), 10);
    assert!(has_app().await);
    assert_eq!(basic(&server, &anna).await, 401);
    assert!(asks_for_code(&server, &anna).await);
    // An app that has the token already goes on.
    anna.get(TYPES).await.ok();

    // A second one needs the end of the first one.
    let other = anna.get(APP).await.ok()["secret"].clone();
    let code = App::with_secret(other.as_str().unwrap()).code(0);
    let answer = send(json!({ "secret": other, "code": code })).await;
    answer.wrong(&["non_field_errors"]);
    // Many apps show the code with a space, and people type it.
    let code = app.code(1);
    let code = format!(" {} {}", &code[..3], &code[3..]);
    let login = json!({ "username": "anna", "password": anna.password, "code": code });
    server.post(TOKEN, &login).send().await.ok();
}

#[tokio::test]
async fn each_code_works_once() {
    let server = server().await;
    let anna = server.user("anna", &["view_documenttype"]).await;
    let protected = turn_on(&anna).await;
    let token = async |code: &str| {
        let login = json!({ "username": "anna", "password": anna.password, "code": code });
        server.post(TOKEN, &login).send().await
    };
    let sign_in = async |code: &str| {
        let browser = Browser::new(&server);
        let form = browser.first_step(LOGIN, "anna", &anna.password).await;
        browser.submit_code(&form, code).await;
        browser.cookie("sessionid").is_some()
    };
    // Somebody could have seen the code during the setup.
    token(&protected.first_code)
        .await
        .wrong(&["non_field_errors"]);
    assert!(!sign_in(&protected.first_code).await);
    let next = protected.app.code(1);
    assert_eq!(token(&next).await.ok()["token"], anna.token);
    assert!(!sign_in(&next).await);

    let [first, .., last] = &protected.recovery_codes[..] else {
        panic!("there are too few codes");
    };
    // They are only for the page.
    token(first).await.wrong(&["non_field_errors"]);
    for code in [first, last] {
        assert!(sign_in(code).await);
        assert!(!sign_in(code).await);
    }
}

#[tokio::test]
async fn the_password_alone_changes_nothing() {
    let server = server().await;
    let anna = server.user("anna", &[]).await;
    let protected = turn_on(&anna).await;
    let browser = Browser::new(&server);
    browser.first_step(LOGIN, "anna", &anna.password).await;
    let token = browser.cookie("csrftoken").unwrap();
    let json = json!({ "secret": protected.secret, "code": protected.app.code(1) });
    let deactivate = format!("{USERS}{}/deactivate_totp/", anna.id);
    for (method, path) in [
        ("GET", APP),
        ("POST", APP),
        ("DELETE", APP),
        ("POST", &deactivate),
    ] {
        let request = browser.request(method, path).json(&json);
        let answer = request.header("x-csrftoken", &token).send().await;
        answer.refused(401);
        let request = server.request(method, path).json(&json);
        let answer = request.basic("anna", &anna.password).send().await;
        answer.refused(401);
    }
    assert!(asks_for_code(&server, &anna).await);
}

#[tokio::test]
async fn a_user_turns_the_protection_off() {
    let server = server().await;
    let anna = server.user("anna", &["view_documenttype"]).await;
    let bert = server.user("bert", &[]).await;
    anna.delete(APP).await.refused(404);
    let old = turn_on(&anna).await;
    let of_bert = turn_on(&bert).await;
    assert_eq!(anna.delete(APP).await.ok(), &json!(true));
    anna.delete(APP).await.refused(404);
    assert_eq!(basic(&server, &anna).await, 200);
    assert!(!asks_for_code(&server, &anna).await);
    assert_eq!(basic(&server, &bert).await, 401);

    // The old paper is worth nothing, also with a new app.
    let new = turn_on(&anna).await;
    let browser = Browser::new(&server);
    let form = browser.first_step(LOGIN, "anna", &anna.password).await;
    for wrong in [&old.recovery_codes[0], &of_bert.recovery_codes[0]] {
        browser.submit_code(&form, wrong).await;
        assert!(browser.cookie("sessionid").is_none());
    }
    browser.submit_code(&form, &new.recovery_codes[0]).await;
    assert!(browser.cookie("sessionid").is_some());
}

#[tokio::test]
async fn only_a_superuser_helps_others() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_documenttype"]).await;
    let rights = ["view_user", "add_user", "change_user", "delete_user"];
    let manager = server.user("manager", &rights).await;
    let path = |id: i64| format!("{USERS}{id}/deactivate_totp/");
    let send = async |user: &User<'_>, id: i64| user.send("POST", &path(id), json!({})).await;
    turn_on(&anna).await;
    turn_on(&manager).await;
    server
        .request("POST", &path(anna.id))
        .send()
        .await
        .refused(401);
    for id in [anna.id, manager.id, admin.id, 4711] {
        send(&manager, id).await.refused(403);
    }
    send(&anna, anna.id).await.refused(403);
    assert_eq!(basic(&server, &anna).await, 401);
    admin.get(&path(anna.id)).await.refused(405);

    // Clients send this request without a content too.
    let answer = admin.request("POST", &path(anna.id)).send().await;
    assert_eq!(answer.ok(), &json!(true));
    assert_eq!(basic(&server, &anna).await, 200);
    assert_eq!(basic(&server, &manager).await, 401);
    for id in [anna.id, admin.id, 4711] {
        send(&admin, id).await.refused(404);
    }
    let wrong = format!("{USERS}anna/deactivate_totp/");
    admin.send("POST", &wrong, json!({})).await.refused(404);
}

#[tokio::test]
async fn five_wrong_codes_close_the_token_request() {
    let server = server().await;
    let anna = server.user("anna", &[]).await;
    let bert = server.user("bert", &[]).await;
    let protected = turn_on(&anna).await;
    let of_bert = turn_on(&bert).await;
    let mut last = 0;
    // Each request comes from another address.
    let mut send = async |name: &str, password: &str, code: &str| {
        last += 1;
        let login = json!({ "username": name, "password": password, "code": code });
        let request = server.post(TOKEN, &login).from(&format!("192.0.2.{last}"));
        request.send().await
    };
    // A wrong password says nothing about the code, so it does not count.
    for _ in 0..6 {
        let answer = send("anna", &random_password(), "000000").await;
        answer.wrong(&["non_field_errors"]);
    }
    for name in ["anna", "ANNA", "anna", "Anna", "anna"] {
        send(name, &anna.password, "no code")
            .await
            .wrong(&["non_field_errors"]);
    }
    let answer = send("anna", &anna.password, &protected.app.code(1)).await;
    answer.refused(429);
    let wait: u64 = answer.header("retry-after").parse().unwrap();
    assert!((200..=301).contains(&wait), "{wait}");

    // Another account goes on, and a right code starts its count again.
    for code in ["1", "2", "3", "4"] {
        send("bert", &bert.password, code)
            .await
            .wrong(&["non_field_errors"]);
    }
    let code = of_bert.app.code(1);
    assert_eq!(
        send("bert", &bert.password, &code).await.ok()["token"],
        bert.token
    );
    for code in ["1", "2", "3", "4", "5"] {
        send("bert", &bert.password, code)
            .await
            .wrong(&["non_field_errors"]);
    }
    send("bert", &bert.password, "6").await.refused(429);
    // The page goes on too.
    let browser = Browser::new(&server);
    let form = browser.first_step(LOGIN, "anna", &anna.password).await;
    browser
        .submit_code(&form, &protected.recovery_codes[3])
        .await;
    assert!(browser.cookie("sessionid").is_some());
}

/// Everything that a user could see later, and the log.
#[tokio::test]
async fn nobody_reads_the_secrets_again() {
    let log = Log::start();
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_user"]).await;
    let protected = turn_on(&anna).await;
    let mut texts = Vec::new();
    let again = json!({ "secret": protected.secret, "code": protected.app.code(1) });
    let answer = anna.send("POST", APP, again).await;
    answer.wrong(&["non_field_errors"]);
    texts.push(answer.text);
    let login = json!({
        "username": "anna",
        "password": anna.password,
        "code": protected.recovery_codes[1],
    });
    let answer = server.post(TOKEN, &login).send().await;
    answer.wrong(&["non_field_errors"]);
    texts.push(answer.text);
    for (method, path, json) in [
        ("GET", APP.to_owned(), json!(null)),
        ("GET", USERS.to_owned(), json!(null)),
        ("GET", format!("{USERS}{}/", anna.id), json!(null)),
        ("GET", "/api/ui_settings/".to_owned(), json!(null)),
        (
            "PATCH",
            format!("{USERS}{}/", anna.id),
            json!({ "first_name": "Anna" }),
        ),
    ] {
        for user in [&admin, &anna] {
            texts.push(user.send(method, &path, json.clone()).await.text);
        }
    }
    // The database is broken in the middle of a request.
    server
        .test
        .sql("ALTER TABLE depaper_second_factors RENAME TO gone")
        .await;
    let again = json!({ "secret": protected.secret, "code": protected.app.code(1) });
    let answer = anna.send("POST", APP, again).await;
    answer.refused(500);
    texts.push(answer.text);
    let lines = log.lines("");
    assert!(lines.iter().any(|line| line.contains("a request failed")));
    assert!(lines.iter().any(|line| line.contains("Login failed")));
    texts.extend(lines);
    let secrets = protected.recovery_codes.iter();
    let secrets = secrets.chain([&protected.secret, &protected.first_code]);
    for secret in secrets {
        // The secret itself must not get into the log of a failed test.
        let found = texts.iter().position(|text| text.contains(secret.as_str()));
        assert_eq!(found, None, "a text has a secret");
    }
}
