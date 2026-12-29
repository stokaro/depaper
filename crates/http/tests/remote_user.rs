//! Trusted upstream identities and automatic sign-in (#185).

mod common;

use common::browser::{Browser, LOGIN, web_folder};
use common::{App, Server, TestDatabase};
use depaper_core::UserInput;
use depaper_database::System;
use serde_json::json;

const WEB: (&str, &str) = ("PAPERLESS_ENABLE_HTTP_REMOTE_USER", "true");
const API: (&str, &str) = ("PAPERLESS_ENABLE_HTTP_REMOTE_USER_API", "true");
const AUTO: (&str, &str) = ("PAPERLESS_AUTO_LOGIN_USERNAME", "anna");
const HEADER: &str = "remote-user";
const PROFILE: &str = "/api/profile/";
const SETTINGS: &str = "/api/ui_settings/";

async fn server(variables: &[(&str, &str)]) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    Server::with(database, variables).await
}

#[tokio::test]
async fn the_page_can_trust_the_proxy_without_the_api_trusting_it() {
    for variables in [&[][..], &[WEB][..], &[API][..]] {
        let folder = tempfile::tempdir().unwrap();
        let database = TestDatabase::create(System::Sqlite).await;
        let server = Server::with_settings(database, variables, |settings| {
            settings.web = Some(web_folder(folder.path()))
        })
        .await;
        server.superuser("anna").await;
        let browser = Browser::new(&server);
        let page = browser
            .send(browser.request("GET", "/").header(HEADER, "anna"))
            .await;
        let api = server.get(PROFILE).header(HEADER, "anna").send().await;
        if variables.is_empty() {
            assert!(page.leads_to().starts_with(LOGIN));
            api.refused(401);
            assert!(browser.cookie("sessionid").is_none());
        } else {
            assert_eq!(page.status, 200);
            assert_eq!(
                page.cookies()
                    .iter()
                    .filter(|value| value.starts_with("csrftoken="))
                    .count(),
                1
            );
            assert!(browser.cookie("sessionid").is_some());
            assert_eq!(browser.get(SETTINGS).await.ok()["user"]["username"], "anna");
            if variables == [WEB] {
                api.refused(401);
            } else {
                api.ok();
            }
            let form = server.get(LOGIN).header(HEADER, "anna").send().await;
            assert_eq!(form.status, 302);
            assert!(form.cookie("sessionid").is_some());
        }
    }
}

#[tokio::test]
async fn app_requests_never_start_browser_sessions() {
    for mode in [API, AUTO] {
        let server = server(&[mode]).await;
        server.user("anna", &[]).await;
        let app = "/api/auth/headless/app/v1";
        for path in ["config", "auth/session"] {
            let reply = server
                .get(&format!("{app}/{path}"))
                .header(HEADER, "anna")
                .send()
                .await;
            assert_eq!(reply.status, if path == "config" { 200 } else { 401 });
            assert!(reply.cookie("sessionid").is_none());
            assert!(reply.cookie("csrftoken").is_none());
        }
        let browser = server
            .get("/api/auth/headless/browser/v1/auth/session")
            .header(HEADER, "anna")
            .send()
            .await;
        assert_eq!(browser.status, 200);
        assert!(browser.cookie("sessionid").is_some());
    }
}

#[tokio::test]
async fn the_api_keeps_a_session_and_switches_only_to_an_active_account() {
    let server = server(&[API]).await;
    let anna = server.superuser("anna").await;
    server.user("ben", &["view_uisettings"]).await;
    let _app = App::turn_on(&server.test, anna.id).await;
    let browser = Browser::new(&server);
    let read = async |name: &str| {
        browser
            .send(browser.request("GET", SETTINGS).header(HEADER, name))
            .await
    };
    assert_eq!(read("anna").await.ok()["user"]["username"], "anna");
    let old = browser.cookie("sessionid").unwrap();
    assert_eq!(read("").await.ok()["user"]["username"], "anna");
    server
        .get(PROFILE)
        .basic("anna", &anna.password)
        .send()
        .await
        .refused(401);
    let create = || {
        browser
            .request("POST", "/api/tags/")
            .json(&json!({"name":"invoice"}))
    };
    create().send().await.refused(403);
    create()
        .header(HEADER, "anna")
        .header("origin", "https://other.example.org")
        .send()
        .await
        .refused(403);
    assert_eq!(create().header(HEADER, "anna").send().await.status, 201);
    assert_eq!(read("ben").await.ok()["user"]["username"], "ben");
    assert_ne!(browser.cookie("sessionid").unwrap(), old);
    assert!(
        server
            .test
            .archive
            .by_session(&old)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(browser.get(SETTINGS).await.ok()["user"]["username"], "ben");
    browser.get("/api/tags/").await.refused(403);
    let inactive = server.user("inactive", &[]).await;
    server
        .test
        .change::<depaper_core::User>(
            inactive.id,
            UserInput {
                is_active: Some(false),
                ..Default::default()
            },
        )
        .await;
    read("inactive").await.refused(401);
}

#[tokio::test]
async fn a_static_prefix_never_shadows_a_registered_api_route() {
    let server = server(&[API, ("PAPERLESS_STATIC_URL", "/api/documents/")]).await;
    server.superuser("anna").await;
    server.user("ben", &[]).await;
    let browser = Browser::new(&server);
    browser
        .send(browser.request("GET", PROFILE).header(HEADER, "anna"))
        .await
        .ok();
    let call = browser
        .request("GET", "/api/documents/")
        .header(HEADER, "ben");
    browser.send(call).await.refused(403);
}

#[tokio::test]
async fn a_custom_header_is_only_for_the_connection_from_the_proxy() {
    let server = server(&[
        API,
        ("PAPERLESS_HTTP_REMOTE_USER_HEADER_NAME", "HTTP_X_AUTH_USER"),
        ("PAPERLESS_TRUSTED_PROXIES", "192.0.2.0/24"),
    ])
    .await;
    server.superuser("anna").await;
    let request = || server.get(PROFILE).from("192.0.2.2");
    let name = "x-auth-user";
    for ignored in ["remote-user", "x_auth_user", "x_auth-user", "x-auth_user"] {
        request().header(ignored, "anna").send().await.refused(401);
    }
    request()
        .header(name, "anna")
        .from("198.51.100.3")
        .header("x-forwarded-for", "192.0.2.2")
        .send()
        .await
        .refused(401);
    request()
        .header(name, "anna")
        .header(name, "ben")
        .send()
        .await
        .refused(401);
    request()
        .header(name, "anna")
        .header("x-forwarded-for", "198.51.100.3")
        .send()
        .await
        .ok();
}

#[tokio::test]
async fn automatic_sign_in_needs_an_active_account_and_leaves_token_checks_alone() {
    let server = server(&[AUTO]).await;
    server.get(PROFILE).send().await.refused(401);
    server.get(LOGIN).send().await.ok();
    let anna = server.superuser("anna").await;
    let other = server.user("ben", &["view_uisettings"]).await;
    let page = server.get(SETTINGS).send().await;
    assert_eq!(page.ok()["user"]["username"], "anna");
    assert!(page.cookie("sessionid").is_some());
    assert_eq!(other.get(SETTINGS).await.ok()["user"]["username"], "ben");
    server
        .post(
            "/api/token/",
            &json!({"username":"anna","password":"incorrect example"}),
        )
        .send()
        .await
        .wrong(&["non_field_errors"]);
    server
        .post("/api/tags/", &json!({"name":"invoice"}))
        .send()
        .await
        .refused(403);
    server.superuser("clare").await;
    server
        .test
        .change::<depaper_core::User>(
            anna.id,
            UserInput {
                is_active: Some(false),
                ..Default::default()
            },
        )
        .await;
    server.get(PROFILE).send().await.refused(401);
}

on_every_system! {
    async fn concurrent_first_visits_give_one_account_without_a_password_or_permissions(database:TestDatabase) {
        let server=Server::with(database,&[API]).await;
        let visit=async || {
            let client=Browser::new(&server);
            let page = client.send(client.request("GET", PROFILE).header(HEADER, "new")).await;
            assert_eq!(page.ok()["has_usable_password"],false);
            server.test.archive.by_session(&client.cookie("sessionid").unwrap()).await.unwrap().unwrap()
        };
        let (one,two)=tokio::join!(visit(),visit());
        assert_eq!(one.name(),Some("new"));
        assert_eq!(one.user_id(),two.user_id());
        assert!(!one.is_staff()&&!one.is_superuser());
        server.get("/api/documents/").header(HEADER,"new").send().await.refused(403);
    }
}
