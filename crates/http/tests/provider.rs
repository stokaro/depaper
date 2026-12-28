//! Browser sign-in with a provider and a link that a takeover can bring.

mod common;
#[path = "common/provider.rs"]
mod service;

use common::browser::{Browser, LOGIN};
use common::{Server, TestDatabase};
use depaper_database::System;
use serde_json::json;
use service::Provider;

const START: &str = "/accounts/oidc/mill/login/";
const FAILED: &str = "/accounts/3rdparty/login/error/";
const APPS: (&str, &str) = (
    "PAPERLESS_APPS",
    "allauth.socialaccount.providers.openid_connect",
);
const CONFIG: &str = "PAPERLESS_SOCIALACCOUNT_PROVIDERS";

async fn linked(provider: &Provider) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    let server = Server::with(
        database,
        &[
            APPS,
            (CONFIG, &provider.configuration()),
            ("PAPERLESS_DISABLE_REGULAR_LOGIN", "true"),
            ("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS", "true"),
        ],
    )
    .await;
    let user = server.user("anna", &[]).await;
    server.test.sql(&format!(
        "INSERT INTO depaper_social_accounts (user_id, provider, provider_uid, details, linked_at) \
        VALUES ({}, 'mill', '001', '{{}}', 1)", user.id
    )).await;
    server
}

async fn begin(browser: &Browser<'_>) -> String {
    let form = browser.get(LOGIN).await;
    assert!(form.content().contains("The mill"));
    assert!(form.content().contains(START));
    assert!(!form.content().contains(r#"type="password""#));
    let post = browser.request("POST", START).form(&[
        ("csrfmiddlewaretoken", &form.field("csrfmiddlewaretoken")),
        ("next", "/documents/41"),
    ]);
    browser.send(post).await.leads_to().into()
}

#[tokio::test]
async fn the_provider_reaches_the_linked_account_once() {
    let service = Provider::start().await;
    let server = linked(&service).await;
    let browser = Browser::new(&server);
    assert_eq!(browser.get(START).await.status.as_u16(), 200);
    let response = browser.send(browser.request("POST", START).form(&[])).await;
    assert_eq!(response.status.as_u16(), 403);
    let callback = service.answer(&begin(&browser).await, json!({}));
    assert!(callback.starts_with("/accounts/oidc/mill/login/callback/?"));
    let other = Browser::new(&server);
    assert_eq!(other.get(&callback).await.leads_to(), FAILED);
    let back = browser.get(&callback).await;
    assert_eq!(back.leads_to(), "/documents/41");
    assert!(back.cookie("sessionid").unwrap().contains("HttpOnly"));
    assert_eq!(browser.get("/api/profile/").await.ok()["username"], "anna");
    assert!(browser.get(&callback).await.cookie("sessionid").is_none());
}

#[tokio::test]
async fn one_failed_check_is_enough_to_refuse_the_session() {
    let service = Provider::start().await;
    let server = linked(&service).await;
    for changes in [
        json!({"aud":"another"}),
        json!({"exp":1}),
        json!({"nonce":"other"}),
        json!({"iss":"https://other.example.test"}),
        json!({"azp":"another"}),
        json!({}),
    ] {
        let browser = Browser::new(&server);
        let mut callback = service.answer(&begin(&browser).await, changes.clone());
        if changes == json!({}) {
            callback.push('x');
        }
        assert_eq!(browser.get(&callback).await.leads_to(), FAILED);
        assert!(browser.cookie("sessionid").is_none());
    }
}
