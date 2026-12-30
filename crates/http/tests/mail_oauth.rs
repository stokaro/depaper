//! Connecting an IMAP account without supplying an IMAP password.

mod common;

use std::collections::BTreeMap;
use std::time::Duration;

use common::browser::Browser;
use common::{Server, TestDatabase};
use depaper_database::System;
use serde_json::json;
use url::Url;

const SETTINGS: &str = "/api/ui_settings/";
const GMAIL: &str = "gmail_oauth_url";
const OUTLOOK: &str = "outlook_oauth_url";
const VARIABLES: [(&str, &str); 5] = [
    ("PAPERLESS_URL", "https://depaper.test"),
    ("PAPERLESS_GMAIL_OAUTH_CLIENT_ID", "google-client"),
    ("PAPERLESS_GMAIL_OAUTH_CLIENT_SECRET", "test-google-secret"),
    ("PAPERLESS_OUTLOOK_OAUTH_CLIENT_ID", "outlook-client"),
    (
        "PAPERLESS_OUTLOOK_OAUTH_CLIENT_SECRET",
        "test-outlook-secret",
    ),
];

async fn visit(server: &Server, user: i64) -> Browser<'_> {
    let actor = server.test.actor(user).await;
    let key = server
        .test
        .archive
        .start_session(&actor, Duration::from_secs(300))
        .await
        .unwrap()
        .unwrap();
    let browser = Browser::new(server);
    browser.set_cookie("sessionid", &key);
    browser
}

async fn offer(browser: &Browser<'_>, field: &str) -> BTreeMap<String, String> {
    let answer = browser.get(SETTINGS).await;
    assert!(!answer.text.contains("-secret"));
    let url = Url::parse(
        answer.ok()["settings"][field]
            .as_str()
            .expect("provider URL"),
    )
    .unwrap();
    let target = match field {
        GMAIL => "https://accounts.google.com/o/oauth2/v2/auth",
        OUTLOOK => "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        _ => unreachable!(),
    };
    assert_eq!(url.as_str().split_once('?').unwrap().0, target);
    let values: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(values["response_type"], "code");
    assert_eq!(
        values["redirect_uri"],
        "https://depaper.test/api/oauth/callback/"
    );
    assert!(values["state"].len() >= 32);
    assert_eq!(values["code_challenge_method"], "S256");
    assert!(!values.contains_key("code_verifier"));
    values
}

#[tokio::test]
async fn the_server_controls_both_mail_links_and_issues_a_new_state() {
    let db = TestDatabase::create(System::Sqlite).await;
    let server = Server::with(db, &VARIABLES[..3]).await;
    let user = server.superuser("max").await;
    let browser = visit(&server, user.id).await;
    let old = json!({"settings":{"gmail_oauth_url":"old","outlook_oauth_url":"stale"}});
    user.send("POST", SETTINGS, old).await.ok();
    let settings = browser.get(SETTINGS).await;
    assert!(settings.ok()["settings"].get(OUTLOOK).is_none());
    let google = offer(&browser, GMAIL).await;
    assert_eq!(google["client_id"], "google-client");
    assert_eq!(google["scope"], "https://mail.google.com/");
    assert_eq!(google["access_type"], "offline");
    assert_eq!(google["prompt"], "consent");
    let later = offer(&browser, GMAIL).await;
    assert_ne!(google["state"], later["state"]);
    assert_ne!(google["code_challenge"], later["code_challenge"]);
}

#[tokio::test]
async fn outlook_needs_offline_access_and_a_query_return() {
    let db = TestDatabase::create(System::Sqlite).await;
    let server = Server::with(db, &VARIABLES).await;
    let user = server.superuser("alex").await;
    let browser = visit(&server, user.id).await;
    let outlook = offer(&browser, OUTLOOK).await;
    assert_eq!(outlook["client_id"], "outlook-client");
    assert_eq!(outlook["response_mode"], "query");
    assert_eq!(
        outlook["scope"],
        "offline_access https://outlook.office.com/IMAP.AccessAsUser.All"
    );
    assert_ne!(outlook["state"], offer(&browser, GMAIL).await["state"]);
}

#[derive(Default, Debug)]
struct Office(std::sync::atomic::AtomicUsize);

impl depaper_core::MailTokenSource for Office {
    fn request(
        &self,
        provider: depaper_core::MailProvider,
        grant: depaper_core::MailGrant,
    ) -> futures_util::future::BoxFuture<'_, Option<depaper_core::MailTokens>> {
        use depaper_core::{MailGrant, MailProvider, MailTokens, Secret};
        Box::pin(async move {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let MailGrant::Code { code, verifier } = grant else {
                panic!("expected a code")
            };
            assert!(verifier.expose().len() >= 43);
            match code.expose() {
                "google-code" => assert_eq!(provider, MailProvider::Gmail),
                "ms-code" => assert_eq!(provider, MailProvider::Outlook),
                "no-token" => return None,
                "online-only" => (),
                _ => panic!("unexpected exchange"),
            }
            Some(MailTokens {
                access: Secret::new("temporary-access".into()),
                refresh: (code.expose() != "online-only")
                    .then(|| Secret::new("lasting-access".into())),
                expires_at: 4_102_444_800_000_000,
            })
        })
    }
}

async fn setup() -> (Server, std::sync::Arc<Office>) {
    let db = TestDatabase::create(System::Sqlite).await;
    let office = std::sync::Arc::new(Office::default());
    let server = Server::with_settings(db, &VARIABLES, |settings| {
        settings.mail_tokens = office.clone()
    })
    .await;
    (server, office)
}

const URL: &str = "/api/oauth/callback/";
const SCOPE: &str = "&scope=https%3A%2F%2Fmail.google.com%2F";
const MAIL: &str = "/api/mail_accounts/";
const RIGHTS: [&str; 3] = ["add_mailaccount", "view_mailaccount", "view_uisettings"];

#[tokio::test]
async fn each_return_creates_only_one_private_account() {
    let (server, office) = setup().await;
    let user = server.user("anna", &RIGHTS).await;
    let browser = visit(&server, user.id).await;
    let colleague = server.user("bo", &RIGHTS).await;
    for (field, code, scope, host, kind, name) in [
        (GMAIL, "google-code", SCOPE, "imap.gmail.com", 2, "Gmail"),
        (
            OUTLOOK,
            "ms-code",
            "",
            "outlook.office365.com",
            3,
            "Outlook",
        ),
    ] {
        let state = &offer(&browser, field).await["state"];
        let path = format!("{URL}?state={state}&code={code}{scope}");
        let back = browser.get(&path).await;
        let list = user.get(MAIL).await;
        let account = list.results().last().unwrap();
        assert_eq!(
            back.leads_to(),
            format!("/mail?oauth_success=1&account_id={}", account["id"])
        );
        assert_eq!(account["owner"], user.id);
        assert!(account["name"].as_str().unwrap().starts_with(name));
        assert_eq!(account["username"], "");
        assert_eq!(account["imap_server"], host);
        assert_eq!(account["imap_port"], 993);
        assert_eq!(account["imap_security"], 2);
        assert_eq!(account["is_token"], true);
        assert_eq!(account["account_type"], kind);
        assert!(account["expiration"].is_string());
        assert!(account.get("refresh_token").is_none());
        assert!(!list.text.contains("-access"));
        assert!(!back.text.contains("-access"));
        assert_eq!(browser.get(&path).await.status, 400);
    }
    assert_eq!(office.0.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(user.get(MAIL).await.results().len(), 2);
    assert!(colleague.get(MAIL).await.results().is_empty());
}

#[tokio::test]
async fn an_invalid_return_makes_no_request_to_the_provider() {
    let (server, office) = setup().await;
    let user = server.user("anna", &RIGHTS).await;
    let browser = visit(&server, user.id).await;
    let other = visit(&server, user.id).await;
    let reader = server
        .user("bo", &["view_mailaccount", "view_uisettings"])
        .await;
    let unprivileged = visit(&server, reader.id).await;
    let hidden = unprivileged.get(SETTINGS).await;
    assert!(hidden.ok()["settings"].get(GMAIL).is_none());
    let state = &offer(&browser, GMAIL).await["state"];
    let right = format!("{URL}?state={state}&code=unexpected{SCOPE}");
    for (session, path) in [
        (&other, right.clone()),
        (&unprivileged, right.clone()),
        (&browser, format!("{URL}?code=unexpected{SCOPE}")),
        (
            &browser,
            format!("{URL}?state={state}x&code=unexpected{SCOPE}"),
        ),
        (
            &browser,
            format!("{URL}?state={state}&code=unexpected&scope=unknown"),
        ),
        (&browser, format!("{URL}?state={state}&code=unexpected")),
        (
            &browser,
            format!("{URL}?state={state}&state=two&code=unexpected{SCOPE}"),
        ),
        (&browser, format!("{URL}?state={state}{SCOPE}")),
    ] {
        let refused = session.get(&path).await;
        assert_eq!(refused.status, 400);
        assert!(refused.header("content-type").starts_with("text/plain"));
        assert!(!refused.text.contains("unexpected"));
    }
    assert_eq!(office.0.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(user.get(MAIL).await.results().is_empty());
}

#[tokio::test]
async fn provider_links_need_an_active_browser_session() {
    let (server, office) = setup().await;
    let user = server.user("anna", &RIGHTS).await;
    let answer = user
        .request("GET", SETTINGS)
        .header("cookie", "sessionid=expired")
        .send()
        .await;
    assert!(answer.ok()["settings"].get(GMAIL).is_none());
    assert_eq!(office.0.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn no_mailbox_without_offline_access() {
    let (server, office) = setup().await;
    let user = server.user("anna", &RIGHTS).await;
    let browser = visit(&server, user.id).await;
    for code in ["no-token", "online-only"] {
        let state = &offer(&browser, OUTLOOK).await["state"];
        let path = format!("{URL}?state={state}&code={code}");
        let back = browser.get(&path).await;
        assert_eq!(back.leads_to(), "/mail?oauth_success=0");
        assert_eq!(browser.get(&path).await.status, 400);
    }
    assert_eq!(office.0.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert!(user.get(MAIL).await.results().is_empty());
}
