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
async fn only_the_provider_can_create_the_first_account_when_passwords_are_off() {
    let service = Provider::start().await;
    let server = signup(&service, &[]).await;
    let browser = Browser::new(&server);
    let login = browser.get(LOGIN).await;
    assert!(login.content().contains(START));
    assert!(!login.content().contains("/accounts/signup/"));
    let local = browser.get("/accounts/signup/").await;
    assert!(local.content().contains("Nobody can sign up"));
}

#[tokio::test]
async fn an_explicit_issuer_must_match_exactly() {
    let service = Provider::with_issuer(true).await;
    let settings = service
        .configuration()
        .replace("/.well-known/openid-configuration", "");
    let server = Server::with(
        TestDatabase::create(System::Sqlite).await,
        &[
            APPS,
            (CONFIG, &settings),
            ("PAPERLESS_REDIRECT_LOGIN_TO_SSO", "true"),
        ],
    )
    .await;
    let browser = Browser::new(&server);
    let answer = browser.get(LOGIN).await;
    assert_eq!(answer.leads_to(), FAILED);
    assert!(browser.get(FAILED).await.content().contains(LOGIN));
}

#[tokio::test]
async fn discovery_can_describe_an_issuer_with_a_final_slash() {
    let service = Provider::with_issuer(true).await;
    let server = linked(&service).await;
    let browser = Browser::new(&server);
    let callback = service.answer(&begin(&browser).await, json!({}));
    assert_eq!(browser.get(&callback).await.leads_to(), "/documents/41");
}

#[tokio::test]
async fn canceling_the_local_code_does_not_restart_the_provider_visit() {
    let service = Provider::start().await;
    let server = signup(&service, &[("PAPERLESS_REDIRECT_LOGIN_TO_SSO", "true")]).await;
    let user = server.user("anna", &[]).await;
    let app = common::App::random();
    server.test.sql(&format!(
        "INSERT INTO depaper_social_accounts (user_id, provider, provider_uid, details, linked_at) \
        VALUES ({}, 'mill', '001', '{{}}', 1)", user.id
    )).await;
    server
        .test
        .sql(&format!(
            "INSERT INTO depaper_second_factors (user_id, kind, secret, created_at) \
        VALUES ({}, 'totp', '{{\"secret\":\"{}\"}}', 0)",
            user.id,
            app.secret()
        ))
        .await;
    let browser = Browser::new(&server);
    let service_page = browser.get(&format!("{LOGIN}?next=/documents/41")).await;
    let callback = service.answer(service_page.leads_to(), json!({}));
    let step = browser.get(&callback).await;
    let form = browser.get(step.leads_to()).await;
    let canceled = browser.fill_in(&form, &[("cancel", "1")]).await;
    let back = browser.get(canceled.leads_to()).await;
    assert_eq!(back.status.as_u16(), 200);
    assert_eq!(back.field("next"), "/documents/41");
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
    let profile = browser.get("/api/profile/").await;
    assert_eq!(profile.ok()["social_accounts"][0]["provider"], "mill");
    assert_eq!(profile.ok()["social_accounts"][0]["name"], "001");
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

#[tokio::test]
async fn only_the_signed_authentication_methods_can_replace_the_code() {
    let service = Provider::start().await;
    let server = linked(&service).await;
    let app = common::App::random();
    server
        .test
        .sql(&format!(
            "INSERT INTO depaper_second_factors (user_id, kind, secret, created_at) \
        SELECT id, 'totp', '{{\"secret\":\"{}\"}}', 0 FROM depaper_users WHERE username='anna'",
            app.secret()
        ))
        .await;
    for (methods, destination) in [
        (json!(["pwd"]), common::browser::CODE),
        (json!(["pwd", "mfa"]), "/documents/41"),
    ] {
        let browser = Browser::new(&server);
        let callback = service.answer(&begin(&browser).await, json!({"amr":methods}));
        let back = browser.get(&callback).await;
        assert!(back.leads_to().starts_with(destination));
        assert_eq!(
            browser.cookie("sessionid").is_some(),
            destination == "/documents/41"
        );
    }
}

#[tokio::test]
async fn automatic_sign_in_stops_after_sign_out_or_cancellation() {
    let service = Provider::start().await;
    let server = Server::with(
        TestDatabase::create(System::Sqlite).await,
        &[
            APPS,
            (CONFIG, &service.configuration()),
            ("PAPERLESS_REDIRECT_LOGIN_TO_SSO", "true"),
        ],
    )
    .await;
    let browser = Browser::new(&server);
    let logged_out = browser.get(&format!("{LOGIN}?loggedout=1")).await;
    assert_eq!(logged_out.status.as_u16(), 200);
    assert!(logged_out.content().contains("The mill"));
    let start = browser.get(LOGIN).await;
    let state = url::Url::parse(start.leads_to())
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "state")
        .unwrap()
        .1
        .into_owned();
    let canceled = browser
        .get(&format!(
            "{START}callback/?error=access_denied&state={state}"
        ))
        .await;
    assert_eq!(canceled.leads_to(), "/accounts/3rdparty/login/cancelled/");
    let page = browser.get(canceled.leads_to()).await;
    assert!(page.content().contains("/accounts/login/?loggedout=1"));
    assert!(browser.cookie("sessionid").is_none());
}

#[tokio::test]
async fn a_link_needs_the_same_signed_in_browser_at_both_ends() {
    let service = Provider::start().await;
    let server = Server::with(
        TestDatabase::create(System::Sqlite).await,
        &[APPS, (CONFIG, &service.configuration())],
    )
    .await;
    let user = server.user("anna", &[]).await;
    let browser = Browser::new(&server);
    let address = format!("{START}?process=connect");
    assert_eq!(browser.get(&address).await.leads_to(), FAILED);
    let start = async || {
        browser.sign_in(LOGIN, "anna", &user.password).await;
        let form = browser.get(&address).await;
        let post = browser.fill_in(&form, &[]).await;
        service.answer(post.leads_to(), json!({}))
    };
    let callback = start().await;
    browser.get("/accounts/logout/").await;
    assert_eq!(browser.get(&callback).await.leads_to(), FAILED);
    assert_eq!(
        user.get("/api/profile/").await.ok()["social_accounts"],
        json!([])
    );
    let callback = start().await;
    assert_eq!(browser.get(&callback).await.leads_to(), "/dashboard");
    let profile = user.get("/api/profile/").await;
    assert_eq!(profile.ok()["social_accounts"][0]["provider"], "mill");
    assert_eq!(profile.ok()["social_accounts"][0]["name"], "Pat");
}

async fn signup(service: &Provider, options: &[(&str, &str)]) -> Server {
    let settings = service.configuration();
    let mut vars = vec![
        APPS,
        (CONFIG, settings.as_str()),
        ("PAPERLESS_DISABLE_REGULAR_LOGIN", "true"),
    ];
    vars.extend_from_slice(options);
    Server::with(TestDatabase::create(System::Sqlite).await, &vars).await
}

const AUTOMATIC: (&str, &str) = ("PAPERLESS_SOCIAL_AUTO_SIGNUP", "true");
const REGISTER: &str = "/accounts/3rdparty/signup/";

#[tokio::test]
async fn social_sign_up_is_separate_from_password_sign_up() {
    let service = Provider::start().await;
    let server = signup(
        &service,
        &[
            AUTOMATIC,
            ("PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS", "false"),
        ],
    )
    .await;
    let browser = Browser::new(&server);
    let callback = service.answer(&begin(&browser).await, json!({}));
    let refused = browser.get(&callback).await;
    assert!(refused.content().contains("Nobody can sign up"));
    assert!(server.test.archive.is_new().await.unwrap());

    let server = signup(
        &service,
        &[
            AUTOMATIC,
            ("PAPERLESS_ACCOUNT_DEFAULT_GROUPS", "team"),
            ("PAPERLESS_SOCIAL_ACCOUNT_DEFAULT_GROUPS", "review,team"),
        ],
    )
    .await;
    let team = server.test.group("team", &[]).await;
    let review = server.test.group("review", &[]).await;
    let browser = Browser::new(&server);
    let callback = service.answer(&begin(&browser).await, json!({}));
    assert_eq!(browser.get(&callback).await.leads_to(), "/documents/41");
    let profile = browser.get("/api/profile/").await;
    assert_eq!(profile.ok()["has_usable_password"], false);
    assert_eq!(profile.ok()["email"], "pat@example.test");
    assert_eq!(profile.ok()["social_accounts"][0]["name"], "Pat");
    let users = browser.get("/api/users/").await;
    let first = &users.ok()["results"][0];
    assert_eq!(first["username"], "Pat");
    assert_eq!(first["is_superuser"], true);
    assert_eq!(first["groups"], json!([team, review]));
}

#[tokio::test]
async fn an_existing_address_always_requires_a_separate_account() {
    let service = Provider::start().await;
    for options in [vec![], vec![AUTOMATIC]] {
        let server = signup(&service, &options).await;
        let local = server.user("anna", &[]).await;
        server
            .test
            .change::<depaper_core::User>(
                local.id,
                depaper_core::UserInput {
                    email: Some("pat@example.test".into()),
                    ..Default::default()
                },
            )
            .await;
        let browser = Browser::new(&server);
        let callback = service.answer(&begin(&browser).await, json!({}));
        assert_eq!(browser.get(&callback).await.leads_to(), REGISTER);
        let page = browser.get(REGISTER).await;
        assert!(page.content().contains("pat@example.test"));
        assert!(!page.content().contains(r#"type="password""#));
        let retry = browser
            .fill_in(&page, &[("username", "pat"), ("email", "pat@example.test")])
            .await;
        assert_eq!(retry.status.as_u16(), 200);
        assert!(browser.cookie("sessionid").is_none());
        let signed_in = browser
            .fill_in(
                &retry,
                &[("username", "pat"), ("email", "other@example.test")],
            )
            .await;
        assert_eq!(signed_in.leads_to(), "/documents/41");
        assert_eq!(
            local.get("/api/profile/").await.ok()["social_accounts"],
            json!([])
        );
        assert_eq!(
            browser.get("/api/profile/").await.ok()["email"],
            "other@example.test"
        );
    }
}
