//! An application can discover how to sign in before it knows the user's name.

mod common;

use common::{Server, TestDatabase};
use depaper_database::System;
use serde_json::json;

const APP: &str = "/api/auth/headless/app/v1";
const BROWSER: &str = "/api/auth/headless/browser/v1";

#[tokio::test]
async fn a_browser_uses_its_own_cookies_and_needs_the_form_token() {
    use common::browser::Browser;
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.user("bob", &[]).await;
    let browser = Browser::new(&server);
    browser.get(&format!("{BROWSER}/config")).await;
    let csrf = browser.cookie("csrftoken").unwrap();
    let form = json!({"username":user.name,"password":user.password});
    let login = format!("{BROWSER}/auth/login");
    let refused = browser
        .send(browser.request("POST", &login).json(&form))
        .await;
    assert_eq!(refused.status.as_u16(), 403);
    let response = browser
        .send(
            browser
                .request("POST", &login)
                .json(&form)
                .header("x-csrftoken", &csrf),
        )
        .await;
    assert_eq!(response.status.as_u16(), 200);
    assert_eq!(response.json["meta"], json!({"is_authenticated":true}));
    let new_csrf = browser.cookie("csrftoken").unwrap();
    assert!(csrf != new_csrf);
    assert_eq!(browser.get("/api/profile/").await.status.as_u16(), 200);
    let session = format!("{BROWSER}/auth/session");
    assert_eq!(
        browser.get(&session).await.ok()["data"]["user"]["username"],
        "bob"
    );
    assert_eq!(
        browser
            .get(&format!("{APP}/auth/session"))
            .await
            .status
            .as_u16(),
        401
    );
    let signed_out = browser
        .send(
            browser
                .request("DELETE", &session)
                .header("x-csrftoken", new_csrf),
        )
        .await;
    assert_eq!(signed_out.status.as_u16(), 401);
    assert!(browser.cookie("sessionid").is_none());
    assert_eq!(browser.get(&session).await.status.as_u16(), 401);
}

#[tokio::test]
async fn the_app_gets_credentials_only_after_the_second_step() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.user("anna", &[]).await;
    let authenticator = common::App::turn_on(&server.test, user.id).await;
    let login = format!("{APP}/auth/login");
    let form = json!({"username":user.name,"password":user.password});
    let pending = server.post(&login, &form).send().await;
    assert_eq!(pending.status.as_u16(), 401);
    assert_eq!(pending.json["meta"]["is_authenticated"], false);
    assert!(pending.json["meta"].get("access_token").is_none());
    let partial = pending.json["meta"]["session_token"].as_str().unwrap();
    assert!(
        pending.json["data"]["flows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|flow| flow["id"] == "mfa_authenticate" && flow["is_pending"] == true)
    );
    let code = format!("{APP}/auth/2fa/authenticate");
    let response = server
        .post(&code, &json!({"code":authenticator.code(1)}))
        .header("x-session-token", partial)
        .send()
        .await;
    assert_eq!(response.status.as_u16(), 200);
    assert!(response.ok()["meta"]["access_token"] == user.token);
    assert!(response.ok()["meta"]["session_token"].as_str().unwrap() != partial);
    assert_eq!(response.ok()["data"]["methods"][1]["method"], "mfa");
    assert!(response.ok()["data"]["methods"][0]["at"].is_f64());
    assert!(response.ok()["data"]["methods"][1]["id"].is_i64());
}

#[tokio::test]
async fn the_public_settings_describe_only_the_active_services() {
    let services = json!({"openid_connect":{"APPS":[
        {"provider_id":"yard","name":"Yard","client_id":"second","secret":"private-two","settings":{"server_url":"https://yard.example.test/"}},
        {"provider_id":"oak","name":"Apple Tree","client_id":"first","secret":"private-one","settings":{"server_url":"https://oak.example.test/id/.well-known/openid-configuration"}}
    ]}}).to_string();
    let server = Server::with(
        TestDatabase::create(System::Sqlite).await,
        &[
            (
                "PAPERLESS_APPS",
                "allauth.socialaccount.providers.openid_connect",
            ),
            ("PAPERLESS_SOCIALACCOUNT_PROVIDERS", &services),
            ("PAPERLESS_ACCOUNT_ALLOW_SIGNUPS", "true"),
        ],
    )
    .await;
    for prefix in [APP, BROWSER] {
        let response = server.get(&format!("{prefix}/config")).send().await;
        assert_eq!(response.status.as_u16(), 200);
        assert!(!response.text.contains("private-"));
        assert_eq!(response.ok()["status"], 200);
        let data = &response.ok()["data"];
        assert_eq!(data["account"]["login_methods"], json!(["username"]));
        assert_eq!(data["account"]["is_open_for_signup"], true);
        assert_eq!(
            data["mfa"]["supported_types"],
            json!(["recovery_codes", "totp"])
        );
        let providers = data["socialaccount"]["providers"].as_array().unwrap();
        assert_eq!(providers.len(), 2);
        for (service, (id, name, client, issuer)) in providers.iter().zip([
            ("oak", "Apple Tree", "first", "https://oak.example.test/id"),
            ("yard", "Yard", "second", "https://yard.example.test"),
        ]) {
            assert_eq!(service["id"], id);
            assert_eq!(service["name"], name);
            assert_eq!(service["client_id"], client);
            assert_eq!(
                service["openid_configuration_url"],
                format!("{issuer}/.well-known/openid-configuration")
            );
            assert!(service.get("secret").is_none());
        }
    }
}

#[tokio::test]
async fn ending_an_app_session_leaves_the_api_token_alone() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.user("anna", &[]).await;
    let config = server.get(&format!("{APP}/config")).send().await;
    let data = &config.ok()["data"];
    assert_eq!(data["account"]["is_open_for_signup"], false);
    assert_eq!(data["socialaccount"]["providers"], json!([]));
    let session = format!("{APP}/auth/session");
    let start = server.get(&session).send().await;
    assert_eq!(start.status.as_u16(), 401);
    assert_eq!(start.json["data"]["flows"], json!([{"id":"login"}]));
    let login = format!("{APP}/auth/login");
    let form = json!({"username":user.name,"password":user.password});
    let signed = server.post(&login, &form).send().await;
    assert_eq!(signed.status.as_u16(), 200);
    assert!(signed.cookies().is_empty());
    let meta = &signed.ok()["meta"];
    assert_eq!(meta["is_authenticated"], true);
    assert!(meta["access_token"] == user.token);
    let key = meta["session_token"].as_str().unwrap();
    let read = server
        .get(&session)
        .header("x-session-token", key)
        .send()
        .await;
    assert_eq!(read.status.as_u16(), 200);
    assert_eq!(read.ok()["data"]["user"]["id"], user.id);
    assert_eq!(read.ok()["data"]["methods"][0]["method"], "password");
    assert_eq!(read.ok()["meta"], json!({"is_authenticated":true}));
    let end = server
        .request("DELETE", &session)
        .header("x-session-token", key)
        .send()
        .await;
    assert_eq!(end.status.as_u16(), 401);
    assert_eq!(end.json, start.json);
    assert!(
        server
            .test
            .archive
            .client_session(depaper_core::LoginClient::App, key)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(user.get("/api/profile/").await.status.as_u16(), 200);
}

#[tokio::test]
async fn only_an_open_archive_allows_an_application_to_register_a_password() {
    let path = format!("{APP}/auth/signup");
    let form = json!({"username":"james","password":"one long example passphrase"});
    let closed = Server::new(TestDatabase::create(System::Sqlite).await).await;
    assert_eq!(closed.post(&path, &form).send().await.status.as_u16(), 403);
    assert!(closed.test.archive.is_new().await.unwrap());
    let open = Server::with(
        TestDatabase::create(System::Sqlite).await,
        &[("PAPERLESS_ACCOUNT_ALLOW_SIGNUPS", "true")],
    )
    .await;
    let registered = open.post(&path, &form).send().await;
    assert_eq!(registered.status.as_u16(), 200);
    assert!(registered.ok()["meta"]["access_token"].is_string());
    let signed = open
        .post(&format!("{APP}/auth/login"), &form)
        .header(
            "x-session-token",
            registered.ok()["meta"]["session_token"].as_str().unwrap(),
        )
        .send()
        .await;
    assert_eq!(signed.status.as_u16(), 409);
    assert_eq!(signed.json, json!({"status":409}));
}

#[tokio::test]
async fn an_application_can_cancel_a_pending_code() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.user("anna", &[]).await;
    let app = common::App::turn_on(&server.test, user.id).await;
    let form = json!({"username":user.name,"password":user.password});
    let pending = server
        .post(&format!("{APP}/auth/login"), &form)
        .send()
        .await;
    let partial = pending.json["meta"]["session_token"].as_str().unwrap();
    let session = format!("{APP}/auth/session");
    let read = server
        .get(&session)
        .header("x-session-token", partial)
        .send()
        .await;
    assert_eq!(read.status.as_u16(), 401);
    assert_eq!(read.json["meta"], json!({"is_authenticated":false}));
    let end = server
        .request("DELETE", &session)
        .header("x-session-token", partial)
        .send()
        .await;
    assert_eq!(end.status.as_u16(), 401);
    let response = server
        .post(
            &format!("{APP}/auth/2fa/authenticate"),
            &json!({"code":app.code(1)}),
        )
        .header("x-session-token", partial)
        .send()
        .await;
    assert_eq!(response.status.as_u16(), 410);
    assert!(response.json["meta"].get("access_token").is_none());
}
