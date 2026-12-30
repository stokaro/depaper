//! The own profile through the API: the checks of #79.

mod common;
#[path = "../../core/tests/common/log.rs"]
mod log;
#[path = "common/mailbox.rs"]
mod mailbox;

use common::browser::{Browser, LOGIN};
use common::{Answer, App, Server, TestDatabase, User, random_password};
use depaper_database::System;
use log::Log;
use mailbox::{Behavior, Catcher, NAME, PUBLIC, letters, server_with_mail};
use serde_json::{Value, json};

const PROFILE: &str = "/api/profile/";
const TOKEN: &str = "/api/profile/generate_auth_token/";
const PROVIDERS: &str = "/api/profile/social_account_providers/";
const UNLINK: &str = "/api/profile/disconnect_social_account/";
const APP: &str = "/api/profile/totp/";

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

impl User<'_> {
    async fn change(&self, json: Value) -> Answer {
        self.send("PATCH", PROFILE, json).await
    }
}

async fn status_with(server: &Server, token: &str) -> u16 {
    let request = server.get(PROFILE);
    let request = request.header("authorization", format!("Token {token}"));
    request.send().await.status.as_u16()
}

#[tokio::test]
async fn the_profile_lists_only_the_addresses_and_names_in_name_order() {
    let identity = r#"{"openid_connect":{"APPS":[
        {"provider_id":"yard","name":"Yard","client_id":"test","secret":"invented-key",
         "settings":{"server_url":"https://identity.example.org/accounts"}},
        {"provider_id":"oak","name":"Apple Tree","client_id":"test2","secret":"another-key",
         "settings":{"server_url":"https://id.example.org"}}
    ]}}"#;
    let variables = [
        (
            "PAPERLESS_APPS",
            "allauth.socialaccount.providers.openid_connect",
        ),
        ("PAPERLESS_SOCIALACCOUNT_PROVIDERS", identity),
    ];
    let server = Server::with(TestDatabase::create(System::Sqlite).await, &variables).await;
    server.get(PROVIDERS).send().await.refused(401);
    let anna = server.user("anna", &[]).await;
    assert_eq!(
        anna.get(PROVIDERS).await.ok(),
        &json!([
            {"name":"Apple Tree","login_url":"/accounts/oidc/oak/login/?process=connect"},
            {"name":"Yard","login_url":"/accounts/oidc/yard/login/?process=connect"}
        ])
    );
}

#[tokio::test]
async fn a_user_without_any_right_reads_and_changes_the_own_account() {
    let server = server().await;
    let anna = server.user("anna", &[]).await;
    server.get(PROFILE).send().await.refused(401);
    let changes =
        json!({ "first_name": "Anna", "last_name": "Example", "email": "anna@example.org" });
    let answer = anna.change(changes).await;
    let expected = json!({
        "email": "anna@example.org",
        "password": "**********",
        "first_name": "Anna",
        "last_name": "Example",
        "auth_token": anna.token,
        "social_accounts": [],
        "has_usable_password": true,
        "is_mfa_enabled": false,
    });
    assert_eq!(answer.ok(), &expected);
    // What a client got can go back, and nothing else changes.
    assert_eq!(anna.change(expected.clone()).await.ok(), &expected);
    let partly = anna.change(json!({ "first_name": "" })).await;
    assert_eq!(
        (&partly.json["first_name"], &partly.json["last_name"]),
        (&json!(""), &json!("Example"))
    );
    assert_eq!(anna.get(PROFILE).await.ok(), &partly.json);
    anna.send("PUT", PROFILE, json!({})).await.refused(405);
    assert_eq!(anna.get(PROVIDERS).await.ok(), &json!([]));
}

#[tokio::test]
async fn a_wrong_value_changes_nothing() {
    let server = server().await;
    let anna = server.user("anna", &[]).await;
    let before = anna.get(PROFILE).await.json;
    for (json, field) in [
        (
            json!({ "password": "short", "first_name": "x" }),
            "password",
        ),
        (json!({ "email": "no address", "first_name": "x" }), "email"),
        (
            json!({ "first_name": "x".repeat(151), "last_name": "x" }),
            "first_name",
        ),
        // The rules know the names after the change.
        (
            json!({ "password": "wintergarden", "last_name": "Wintergarden" }),
            "password",
        ),
    ] {
        let answer = anna.change(json).await;
        assert_eq!(answer.status, 400);
        assert!(answer.json[field].is_array(), "{}", answer.text);
    }
    assert_eq!(anna.get(PROFILE).await.json, before);
    assert_eq!(status_with(&server, &anna.token).await, 200);
}

/// Nobody gets more rights here, or another name.
#[tokio::test]
async fn everything_else_of_the_account_stays() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_tag"]).await;
    let account = format!("/api/users/{}/", anna.id);
    let before = admin.get(&account).await.json;
    let answer = anna.change(json!({
        "username": "root", "is_superuser": true, "is_staff": true, "is_active": false,
        "groups": [1], "user_permissions": ["view_user"], "is_mfa_enabled": true,
        "has_usable_password": false, "auth_token": "x", "social_accounts": [{ "id": 1 }],
    }));
    let answer = answer.await;
    assert_eq!(answer.ok()["auth_token"], anna.token);
    assert_eq!(admin.get(&account).await.json, before);
}

#[tokio::test]
async fn a_new_token_ends_the_old_one() {
    let server = server().await;
    let anna = server.user("anna", &["view_tag"]).await;
    server.test.sql("DELETE FROM depaper_api_tokens").await;
    let basic = async |method: &str, path: &str| {
        let request = server
            .request(method, path)
            .basic(&anna.name, &anna.password);
        request.send().await
    };
    assert_eq!(basic("GET", PROFILE).await.ok()["auth_token"], Value::Null);
    let first = basic("POST", TOKEN).await;
    let first = first.ok().as_str().unwrap();
    assert_eq!(status_with(&server, first).await, 200);
    assert_eq!(basic("GET", PROFILE).await.json["auth_token"], first);
    let second = server
        .request("POST", TOKEN)
        .header("authorization", format!("Token {first}"))
        .send()
        .await;
    let second = second.ok().as_str().unwrap();
    assert_ne!(first, second);
    assert_eq!(status_with(&server, first).await, 401);
    assert_eq!(status_with(&server, second).await, 200);

    // A client that does not need the token can leave it out.
    let request = server.get("/api/profile/?fields=email,first_name");
    let answer = request.basic(&anna.name, &anna.password).send().await;
    assert_eq!(answer.ok(), &json!({ "email": "", "first_name": "" }));
    let has_token = async |user: &User<'_>| {
        let request = server.get("/api/profile/?fields=has_auth_token");
        let answer = request.basic(&user.name, &user.password).send().await;
        answer.ok().clone()
    };
    assert_eq!(has_token(&anna).await, json!({ "has_auth_token": true }));
    server.test.sql("DELETE FROM depaper_api_tokens").await;
    assert_eq!(has_token(&anna).await, json!({ "has_auth_token": false }));
}

#[tokio::test]
async fn a_new_password_ends_all_sessions_and_keeps_the_token() {
    let server = server().await;
    let anna = server.user("anna", &[]).await;
    let browsers = [Browser::new(&server), Browser::new(&server)];
    for browser in &browsers {
        browser.sign_in(LOGIN, &anna.name, &anna.password).await;
        assert_eq!(browser.get(PROFILE).await.status, 200);
    }
    // Asterisks are what the server shows itself.
    let send = async |password: &str| {
        let request = browsers[0]
            .request("PATCH", PROFILE)
            .json(&json!({ "password": password }));
        let token = browsers[0].cookie("csrftoken").unwrap_or_default();
        browsers[0].send(request.header("x-csrftoken", token)).await
    };
    assert_eq!(send("**********").await.status, 200);
    assert_eq!(browsers[1].get(PROFILE).await.status, 200);

    let new = random_password();
    let answer = send(&new).await;
    assert_eq!(answer.ok()["password"], "**********");
    assert!(!answer.text.contains(&new), "{}", answer.text);
    for browser in &browsers {
        assert_eq!(browser.get(PROFILE).await.status, 401);
    }
    assert_eq!(status_with(&server, &anna.token).await, 200);
    let basic = async |password: &str| {
        let request = server.get(PROFILE).basic(&anna.name, password);
        request.send().await.status.as_u16()
    };
    assert_eq!((basic(&anna.password).await, basic(&new).await), (401, 200));
}

#[tokio::test]
async fn the_profile_says_whether_an_app_is_on() {
    let server = server().await;
    let anna = server.user("anna", &[]).await;
    let has_app = async || anna.get(PROFILE).await.ok()["is_mfa_enabled"].clone();
    let secret = anna.get(APP).await.ok()["secret"].clone();
    let code = App::with_secret(secret.as_str().unwrap()).code(0);
    anna.send("POST", APP, json!({ "secret": secret, "code": code }))
        .await
        .ok();
    assert_eq!(has_app().await, true);
    anna.delete(APP).await.ok();
    assert_eq!(has_app().await, false);
}

/// Until #77, the links come only from an old installation.
#[tokio::test]
async fn a_user_removes_only_the_own_links() {
    let server = server().await;
    let anna = server.user("anna", &[]).await;
    let bert = server.user("bert", &[]).await;
    let sql = async |statement: &str| server.test.sql(statement).await;
    for (id, user, provider, details) in [
        (
            1,
            anna.id,
            "company",
            r#"{"preferred_username": "anna.e", "email": "a@example.org"}"#,
        ),
        (
            2,
            anna.id,
            "archive",
            r#"{"userinfo": {"email": "a@example.org"}}"#,
        ),
        (3, anna.id, "other", "no JSON"),
        (4, bert.id, "company", "{}"),
    ] {
        sql(&format!(
            "INSERT INTO depaper_social_accounts (id, user_id, provider, provider_uid, details, linked_at) \
             VALUES ({id}, {user}, '{provider}', 'number {id}', '{details}', 1)"
        )).await;
    }
    let links = async |user: &User<'_>| user.get(PROFILE).await.ok()["social_accounts"].clone();
    let all = json!([
        { "id": 1, "provider": "company", "name": "anna.e" },
        { "id": 2, "provider": "archive", "name": "a@example.org" },
        { "id": 3, "provider": "other", "name": "number 3" },
    ]);
    assert_eq!(links(&anna).await, all);
    for json in [
        json!({ "id": 4 }),
        json!({ "id": 4711 }),
        json!({}),
        json!({ "id": "x" }),
    ] {
        let answer = anna.send("POST", UNLINK, json).await;
        assert_eq!(answer.status, 400);
        assert!(answer.json["id"].is_array(), "{}", answer.text);
    }
    assert_eq!(
        (links(&anna).await, links(&bert).await[0]["id"].clone()),
        (all, json!(4))
    );
    assert_eq!(
        anna.send("POST", UNLINK, json!({ "id": 2 })).await.ok(),
        &json!(2)
    );

    // The last way to sign in stays.
    sql(&format!(
        "UPDATE depaper_users SET password_hash = '!abc' WHERE id = {}",
        anna.id
    ))
    .await;
    assert_eq!(anna.get(PROFILE).await.ok()["has_usable_password"], false);
    assert_eq!(
        anna.send("POST", UNLINK, json!({ "id": 1 })).await.ok(),
        &json!(1)
    );
    let answer = anna.send("POST", UNLINK, json!({ "id": 3 })).await;
    assert_eq!(answer.status, 400);
    assert!(answer.text.contains("password"), "{}", answer.text);
    assert_eq!(links(&anna).await.as_array().unwrap().len(), 1);
    anna.change(json!({ "password": random_password() }))
        .await
        .ok();
    assert_eq!(
        anna.send("POST", UNLINK, json!({ "id": 3 })).await.ok(),
        &json!(3)
    );
}

#[tokio::test]
async fn an_old_service_cannot_replace_the_last_working_one() {
    let active = r#"{"openid_connect":{"APPS":[
        {"provider_id":"mill","name":"The mill","client_id":"test","secret":"invented-key",
         "settings":{"server_url":"https://identity.example.org/accounts"}}
    ]}}"#;
    let server = Server::with(
        TestDatabase::create(System::Sqlite).await,
        &[
            (
                "PAPERLESS_APPS",
                "allauth.socialaccount.providers.openid_connect",
            ),
            ("PAPERLESS_SOCIALACCOUNT_PROVIDERS", active),
            ("PAPERLESS_DISABLE_REGULAR_LOGIN", "true"),
        ],
    )
    .await;
    let user = server.user("anna", &[]).await;
    for (id, provider) in [(1, "mill"), (2, "previous")] {
        server.test.sql(&format!(
            "INSERT INTO depaper_social_accounts (id, user_id, provider, provider_uid, details, linked_at) \
             VALUES ({id}, {}, '{provider}', '001', '{{}}', 1)", user.id
        )).await;
    }
    assert_eq!(user.send("POST", UNLINK, json!({"id":1})).await.status, 400);
    assert_eq!(
        user.send("POST", UNLINK, json!({"id":2})).await.ok(),
        &json!(2)
    );
    assert_eq!(
        user.get(PROFILE).await.ok()["social_accounts"][0]["provider"],
        "mill"
    );
}

on_every_system! {
    async fn disabling_password_sign_in_keeps_the_last_provider(database: TestDatabase) {
        let server = Server::with(database, &[("PAPERLESS_DISABLE_REGULAR_LOGIN", "true")]).await;
        let anna = server.user("anna", &[]).await;
        for id in [1, 2] {
            server.test.sql(&format!(
                "INSERT INTO depaper_social_accounts (id, user_id, provider, provider_uid, details, linked_at) \
                 VALUES ({id}, {}, 'company{id}', 'number {id}', '{{}}', 1)",
                anna.id
            )).await;
        }
        let profile = anna.get(PROFILE).await;
        assert_eq!(profile.ok()["has_usable_password"], true);
        assert!(profile.ok().get("password_sign_in_enabled").is_none());
        let asked = anna.get("/api/profile/?fields=password_sign_in_enabled").await;
        assert_eq!(asked.ok(), &json!({ "password_sign_in_enabled": false }));
        let (one, two) = tokio::join!(
            anna.send("POST", UNLINK, json!({ "id": 1 })),
            anna.send("POST", UNLINK, json!({ "id": 2 })),
        );
        let (removed, kept) = if one.status == 200 { (one, two) } else { (two, one) };
        assert_eq!(kept.status, 400, "{}", kept.text);
        assert!(kept.json["id"][0].as_str().unwrap().contains("disabled"), "{}", kept.text);

        let after = anna.get(PROFILE).await;
        let links = after.ok()["social_accounts"].as_array().unwrap();
        assert_eq!(links.len(), 1);
        assert_ne!(&links[0]["id"], removed.ok());
    }
}

#[tokio::test]
async fn account_notices_follow_the_owner_and_omit_credentials() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(
        &catcher,
        &[("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", "none")],
    )
    .await;
    let anna = server.user("anna", &[]).await;
    let send = async |method: &str, path: &str, data: Value| {
        anna.request(method, path)
            .from("203.0.113.7")
            .json(&data)
            .send()
            .await
            .ok()
            .clone()
    };
    // No previous address to notify. An invalid edit and an unchanged
    // profile do not count as changes.
    let old = "first@example.org";
    let current = "second@example.org";
    anna.change(json!({"email":old})).await.ok();
    anna.change(json!({"email":"invalid"}))
        .await
        .wrong(&["email"]);
    anna.change(json!({"email":old,"password":"**********"}))
        .await
        .ok();
    letters(&catcher, 0).await;
    send("PATCH", PROFILE, json!({"email":current})).await;
    let password = random_password();
    send("PATCH", PROFILE, json!({"password":password})).await;
    let secret = anna.get(APP).await.ok()["secret"]
        .as_str()
        .unwrap()
        .to_owned();
    let code = App::with_secret(&secret).code(0);
    let enabled = send("POST", APP, json!({"secret":secret,"code":code})).await;
    send("DELETE", APP, json!({})).await;
    let token = send("POST", TOKEN, json!({})).await;
    let messages = letters(&catcher, 4).await;
    let mut sensitive = vec![
        &*password,
        &*anna.password,
        &*anna.token,
        token.as_str().unwrap(),
        &secret,
        &code,
    ];
    sensitive.extend(
        enabled["recovery_codes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap()),
    );
    for (topic, address) in [
        ("email address", old),
        ("password", current),
        ("second factor", current),
        ("API token", current),
    ] {
        let message = messages.iter().find(|m| m.subject.contains(topic)).unwrap();
        assert_eq!(message.to, address);
        assert!(message.text.contains("203.0.113.7"));
        assert!(message.text.contains("UTC"));
        assert!(message.text.contains("administrator"));
        assert!(!message.text.contains("://"));
        for value in &sensitive {
            assert!(!message.text.contains(value) && !message.subject.contains(value));
        }
    }
}

#[tokio::test]
async fn an_administrator_causes_notices_in_the_users_saved_language() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(
        &catcher,
        &[("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", "none")],
    )
    .await;
    let admin = server.superuser("alex").await;
    let owner = server
        .user("anna", &["add_uisettings", "view_uisettings"])
        .await;
    owner
        .send(
            "POST",
            "/api/ui_settings/",
            json!({"settings":{"language":"de-de"}}),
        )
        .await
        .ok();
    let address = "anna@example.org";
    owner.change(json!({"email":address})).await.ok();
    let path = format!("/api/users/{}/", owner.id);
    for _ in 0..2 {
        admin
            .request("PATCH", &path)
            .from("192.0.2.1")
            .json(&json!({"password":random_password()}))
            .send()
            .await
            .ok();
    }
    let secret = owner.get(APP).await.ok()["secret"].clone();
    let code = App::with_secret(secret.as_str().unwrap()).code(0);
    owner
        .send("POST", APP, json!({"secret":secret,"code":code}))
        .await
        .ok();
    admin
        .request("POST", &format!("{path}deactivate_totp/"))
        .from("192.0.2.1")
        .send()
        .await
        .ok();
    admin
        .request("PATCH", &path)
        .from("192.0.2.1")
        .json(&json!({"email":"other@example.org"}))
        .send()
        .await
        .ok();
    // The second password change is within five minutes of the first.
    let messages = letters(&catcher, 3).await;
    for topic in ["Passwort", "E-Mail-Adresse", "Faktor"] {
        let message = messages.iter().find(|m| m.subject.contains(topic)).unwrap();
        assert_eq!(message.to, address);
        assert!(message.text.contains("192.0.2.1"));
        assert!(message.text.contains("Administrator"));
    }
}

#[tokio::test]
async fn a_refused_account_notice_logs_no_address_or_reply() {
    let log = Log::start();
    let catcher = Catcher::start(Behavior {
        refuses: Some(("RCPT TO:", "550 rejected mailbox {}")),
        ..Behavior::default()
    })
    .await;
    let server = server_with_mail(
        &catcher,
        &[("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", "none")],
    )
    .await;
    let owner = server.user("anna", &[]).await;
    owner
        .change(json!({"email":"before@example.org"}))
        .await
        .ok();
    owner
        .change(json!({"email":"after@example.org"}))
        .await
        .ok();
    for _ in 0..100 {
        let all = log.lines("").join("\n");
        assert!(!all.contains("before@example.org") && !all.contains("rejected mailbox"));
        if all.contains("account notice failed") && all.contains("refused") {
            assert_eq!(owner.get(PROFILE).await.ok()["email"], "after@example.org");
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("no refusal in the log");
}

#[tokio::test]
async fn a_combined_change_only_notifies_the_previous_owner() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(
        &catcher,
        &[("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", "none")],
    )
    .await;
    let owner = server.user("anna", &[]).await;
    owner
        .change(json!({"email":"before@example.org","password":random_password()}))
        .await
        .ok();
    // Neither change has a previous address. Neither uses the next slot.
    letters(&catcher, 0).await;
    owner
        .change(json!({"email":"after@example.org","password":random_password()}))
        .await
        .ok();
    let sent = letters(&catcher, 2).await;
    assert!(
        sent.iter()
            .all(|message| message.to == "before@example.org")
    );
    let subjects: Vec<_> = sent.iter().map(|message| &message.subject).collect();
    assert!(
        sent.iter()
            .any(|message| message.subject.contains("email address")),
        "{subjects:?}"
    );
    assert!(
        sent.iter()
            .any(|message| message.subject.contains("password"))
    );
}

#[tokio::test]
async fn changing_a_password_does_not_wait_for_mail() {
    use std::time::Duration;
    let catcher = Catcher::start(Behavior {
        silent_after: Some(0),
        ..Behavior::default()
    })
    .await;
    let server = server_with_mail(
        &catcher,
        &[("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", "none")],
    )
    .await;
    let owner = server.user("anna", &[]).await;
    owner
        .change(json!({"password":random_password()}))
        .await
        .ok();
    owner.change(json!({"email":"anna@example.org"})).await.ok();
    letters(&catcher, 0).await;
    let new = random_password();
    let change = owner.change(json!({"password":new}));
    tokio::time::timeout(Duration::from_secs(10), change)
        .await
        .unwrap()
        .ok();
    server
        .get(PROFILE)
        .basic(&owner.name, &new)
        .send()
        .await
        .ok();
}

/// Whoever finds an open browser can change the account. Then an administrator sees when it was,
/// and from where.
#[tokio::test]
async fn the_log_has_each_change_that_opens_or_closes_an_account() {
    let log = Log::start();
    let server = server().await;
    let admin = server.superuser("admin").await;
    let mut anna = server.user("anna", &[]).await;
    let new = random_password();
    let send = async |user: &User<'_>, method: &str, path: &str, json: &Value| {
        let request = user.request(method, path).from("203.0.113.7").json(json);
        request.send().await.ok().clone()
    };
    send(
        &anna,
        "PATCH",
        PROFILE,
        &json!({ "first_name": "Anna", "email": "" }),
    )
    .await;
    assert_eq!(log.lines("anna"), [""; 0]);
    send(
        &anna,
        "PATCH",
        PROFILE,
        &json!({ "email": "a@example.org", "password": new }),
    )
    .await;
    let secret = send(&anna, "GET", APP, &json!({})).await["secret"].clone();
    let turn_on = async || {
        let code = App::with_secret(secret.as_str().unwrap()).code(0);
        send(
            &anna,
            "POST",
            APP,
            &json!({ "secret": secret, "code": code }),
        )
        .await
    };
    turn_on().await;
    send(&anna, "DELETE", APP, &json!({})).await;
    send(
        &admin,
        "PATCH",
        &format!("/api/users/{}/", anna.id),
        &json!({ "password": random_password() }),
    )
    .await;
    let token = send(&anna, "POST", TOKEN, &json!({})).await;
    let previous = anna.token;
    anna.token = token.as_str().unwrap().to_owned();
    let link = format!(
        "INSERT INTO depaper_social_accounts (id, user_id, provider, provider_uid, details, linked_at) \
         VALUES (1, {}, 'company', '1', '{{}}', 1)",
        anna.id
    );
    server.test.sql(&link).await;
    send(&anna, "POST", UNLINK, &json!({ "id": 1 })).await;
    // A filter that blocks what stands between two backticks finds nothing here.
    let from = "from 203.0.113.7";
    assert_eq!(
        log.lines("anna"),
        [
            format!("\"anna\" has set a new password, {from}"),
            format!("\"anna\" has changed the mail address, {from}"),
            format!("\"anna\" has turned off the second factor, {from}"),
            format!("\"admin\" has set a new password for \"anna\", {from}"),
            format!("\"anna\" has created a new API token, {from}"),
            format!("\"anna\" has removed a link to an identity provider, {from}"),
        ]
    );
    let all = log.lines("").join("\n");
    for secret in [&*new, &previous, &anna.token, "a@example.org"] {
        assert!(!all.contains(secret), "{all}");
    }
}

/// Eve signs up with the own address and then writes the one of Anna into the profile. Anna cannot
/// sign up with it anymore, and takes the account over with a new password.
#[tokio::test]
async fn the_owner_of_a_new_address_shuts_the_old_user_out() {
    for verification in ["optional", "mandatory"] {
        let catcher = Catcher::start(Behavior::default()).await;
        let settings = [
            ("PAPERLESS_URL", PUBLIC),
            ("PAPERLESS_ACCOUNT_ALLOW_SIGNUPS", "true"),
            ("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", verification),
        ];
        let server = server_with_mail(&catcher, &settings).await;
        let eve = Browser::at(&server, NAME);
        let password = random_password();
        let page = eve.get("/accounts/signup/").await;
        let fields = [
            ("username", "eve"),
            ("email", "eve@example.org"),
            ("password1", &*password),
            ("password2", &password),
        ];
        eve.fill_in(&page, &fields).await;
        let page = eve.get(letters(&catcher, 1).await[0].path()).await;
        eve.fill_in(&page, &[]).await;
        let sign_in = async || {
            let request = server.request_to(NAME, "POST", "/api/token/");
            let request = request.json(&json!({ "username": "eve", "password": password }));
            let token = request.send().await.ok()["token"].clone();
            format!("Token {}", token.as_str().unwrap())
        };
        let token = sign_in().await;
        let issued = &letters(&catcher, 2).await[1];
        assert_eq!(issued.to, "eve@example.org");
        assert!(issued.subject.contains("API token"));
        let request = server.request_to(NAME, "PATCH", PROFILE);
        let request = request.header("authorization", &token);
        let answer = request.json(&json!({ "email": "anna@example.org" })).send();
        assert_eq!(answer.await.ok()["email"], "anna@example.org");
        // The new address gets a link, and its confirmation can wait.
        let mail = letters(&catcher, 4).await;
        let changed = &mail[2..];
        let old = changed.iter().find(|m| m.to == "eve@example.org").unwrap();
        assert!(old.subject.contains("email address"));
        let sent = changed.iter().find(|m| m.to == "anna@example.org").unwrap();
        assert_eq!(
            (&*sent.to, &*sent.from),
            ("anna@example.org", "archive@example.org")
        );
        assert!(sent.subject.contains("Confirm"), "{}", sent.subject);
        assert_eq!(sign_in().await, token);

        let anna = Browser::at(&server, NAME);
        let page = anna.get("/accounts/password/reset/").await;
        anna.fill_in(&page, &[("email", "anna@example.org")]).await;
        let answer = anna.get(letters(&catcher, 5).await[4].path()).await;
        let page = anna.get(answer.leads_to()).await;
        let own = random_password();
        let fields = [("password1", &*own), ("password2", &own)];
        anna.fill_in(&page, &fields).await.leads_to();
        let changed = &letters(&catcher, 6).await[5];
        assert_eq!(changed.to, "anna@example.org");
        assert!(changed.subject.contains("password"));
        let request = server.request_to(NAME, "GET", PROFILE);
        let answer = request.header("authorization", &token).send().await;
        assert_eq!(answer.status, 401, "{verification}");
    }
}
