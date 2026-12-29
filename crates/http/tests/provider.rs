//! Browser sign-in with a provider and a link that a takeover can bring.

mod common;
#[path = "common/mailbox.rs"]
mod mailbox;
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

const APP_LOGIN: &str = "/api/auth/headless/app/v1/auth/provider/token";
const APP_SIGNUP: &str = "/api/auth/headless/app/v1/auth/provider/signup";
const APP_SESSION: &str = "/api/auth/headless/app/v1/auth/session";
const SESSION: &str = "x-session-token";

fn identity(service: &Provider) -> serde_json::Value {
    json!({"provider":"mill", "process":"login",
        "token":{"client_id":"archive","id_token":service.sign(json!({})),"access_token":"sample"}
    })
}

fn needs_signup(reply: &common::Answer) {
    assert_eq!(reply.status.as_u16(), 401);
    assert_eq!(reply.json["meta"]["is_authenticated"], false);
    assert!(reply.json["meta"].get("access_token").is_none());
    assert!(
        reply.json["data"]["flows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|flow| flow["id"] == "provider_signup" && flow["is_pending"] == true)
    );
}

async fn start_signup(server: &Server, service: &Provider) -> String {
    let reply = server.post(APP_LOGIN, &identity(service)).send().await;
    needs_signup(&reply);
    reply.json["meta"]["session_token"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn the_app_can_supply_missing_details_before_the_first_sign_in() {
    let service = Provider::public().await;
    let server = signup(&service, &[]).await;
    let key = start_signup(&server, &service).await;
    let status = server.get(APP_SESSION).header(SESSION, &key).send().await;
    needs_signup(&status);
    assert!(status.json["meta"].get("session_token").is_none());
    assert!(server.test.archive.is_new().await.unwrap());
    server
        .get("/api/profile/")
        .header(SESSION, &key)
        .send()
        .await
        .refused(401);
    let details = server.get(APP_SIGNUP).header(SESSION, &key).send().await;
    let data = &details.ok()["data"];
    assert_eq!(data["user"]["username"], "Pat");
    assert_eq!(data["user"]["email"], "pat@example.test");
    assert_eq!(data["account"]["uid"], "001");
    assert_eq!(data["account"]["provider"]["id"], "mill");
    assert_eq!(data["email"][0]["verified"], false);
    assert!(data["account"]["provider"].get("secret").is_none());
    assert!(data.get("groups").is_none());
    assert!(details.json.get("meta").is_none());
    let missing = server
        .post(APP_SIGNUP, &json!({"email":"no"}))
        .header(SESSION, &key)
        .send()
        .await;
    assert_eq!(missing.status.as_u16(), 400);
    assert_eq!(missing.json["errors"][0]["param"], "username");
    assert_eq!(missing.json["errors"][1]["param"], "email");
    assert!(server.test.archive.is_new().await.unwrap());

    let details =
        json!({"username":"alex", "email":"alex@example.test", "provider":"other", "uid":"002"});
    let done = server
        .post(APP_SIGNUP, &details)
        .header(SESSION, &key)
        .send()
        .await;
    assert_eq!(done.status.as_u16(), 200);
    assert_eq!(done.ok()["data"]["user"]["username"], "alex");
    assert_eq!(done.ok()["data"]["user"]["email"], "alex@example.test");
    assert_eq!(done.ok()["data"]["user"]["has_usable_password"], false);
    assert_eq!(done.ok()["data"]["methods"][0]["provider"], "mill");
    assert_eq!(done.ok()["data"]["methods"][0]["uid"], "001");
    assert!(done.ok()["meta"]["access_token"].is_string());
    assert_ne!(done.ok()["meta"]["session_token"].as_str().unwrap(), key);
    let replay = server
        .post(APP_SIGNUP, &details)
        .header(SESSION, &key)
        .send()
        .await;
    assert_eq!(replay.status.as_u16(), 409);
    let status = server.get(APP_SESSION).header(SESSION, &key).send().await;
    assert_eq!(status.status.as_u16(), 410);
    let again = server.post(APP_LOGIN, &identity(&service)).send().await;
    assert_eq!(again.ok()["data"]["user"]["username"], "alex");
}

#[tokio::test]
async fn a_pending_provider_signup_can_be_canceled_or_expire() {
    let service = Provider::start().await;
    let server = signup(&service, &[]).await;
    for cancel in [true, false] {
        let key = start_signup(&server, &service).await;
        if cancel {
            let end = server
                .request("DELETE", APP_SESSION)
                .header(SESSION, &key)
                .send()
                .await;
            assert_eq!(end.status.as_u16(), 401);
        } else {
            server
                .test
                .sql("UPDATE depaper_provider_sign_ins SET expires_at = 1")
                .await;
        }
        let info = server.get(APP_SIGNUP).header(SESSION, &key).send().await;
        assert_eq!(info.status.as_u16(), 409);
        let done = server
            .post(
                APP_SIGNUP,
                &json!({"username":"new","email":"a@example.test"}),
            )
            .header(SESSION, &key)
            .send()
            .await;
        assert_eq!(done.status.as_u16(), 409);
        assert!(server.test.archive.is_new().await.unwrap());
    }
}

#[tokio::test]
async fn the_application_can_correct_an_occupied_name_without_linking_accounts() {
    let service = Provider::start().await;
    let server = signup(&service, &[AUTOMATIC]).await;
    let existing = server.user("Pat", &[]).await;
    let key = start_signup(&server, &service).await;
    let reserved = json!({"username":"Pat","email":"pat@example.test"});
    let taken = server
        .post(APP_SIGNUP, &reserved)
        .header(SESSION, &key)
        .send()
        .await;
    assert_eq!(taken.status.as_u16(), 400);
    assert!(taken.json.get("meta").is_none());
    let new = json!({"username":"new","email":"pat@example.test"});
    let done = server
        .post(APP_SIGNUP, &new)
        .header(SESSION, &key)
        .send()
        .await;
    assert_eq!(done.ok()["data"]["user"]["username"], "new");
    assert_eq!(
        existing.get("/api/profile/").await.ok()["social_accounts"],
        json!([])
    );
}

on_every_system! {
    async fn only_one_client_can_finish_a_pending_registration(database: TestDatabase) {
        let service = Provider::public().await;
        let server = Server::with(database, &[APPS, (CONFIG, &service.configuration())]).await;
        let key = start_signup(&server, &service).await;
        let who = |name| json!({"username":name, "email":format!("{name}@example.test")});
        let first = server.post(APP_SIGNUP, &who("one")).header(SESSION, &key);
        let second = server.post(APP_SIGNUP, &who("two")).header(SESSION, &key);
        let (one, two) = tokio::join!(first.send(), second.send());
        let (winner, other) = if one.status.is_success() { (one,two) } else { (two,one) };
        assert_eq!(winner.status.as_u16(), 200);
        assert!(winner.ok()["meta"]["access_token"].is_string());
        assert_eq!(other.status.as_u16(), 409);
        assert!(other.json.get("meta").is_none());
        let next = server.post(APP_LOGIN, &identity(&service)).send().await;
        assert_eq!(next.ok()["data"]["user"]["id"], winner.ok()["data"]["user"]["id"]);
    }
}

#[tokio::test]
async fn provider_signup_waits_for_required_email_confirmation() {
    use mailbox::{Behavior, Catcher, NAME, PUBLIC, letters, server_with_mail};
    let service = Provider::start().await;
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(
        &catcher,
        &[
            APPS,
            (CONFIG, &service.configuration()),
            ("PAPERLESS_URL", PUBLIC),
            ("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", "mandatory"),
        ],
    )
    .await;
    let login = || {
        server
            .request_to(NAME, "POST", APP_LOGIN)
            .json(&identity(&service))
    };
    let first = login().send().await;
    needs_signup(&first);
    let key = first.json["meta"]["session_token"].as_str().unwrap();
    let pending = server
        .request_to(NAME, "POST", APP_SIGNUP)
        .json(&json!({"username":"alex","email":"new@example.test"}))
        .header(SESSION, key)
        .send()
        .await;
    assert_eq!(pending.status.as_u16(), 401);
    assert_eq!(pending.json["meta"], json!({"is_authenticated":false}));
    assert_eq!(pending.json["data"]["flows"][0]["id"], "verify_email");
    let retry = login().send().await;
    assert!(!retry.status.is_success());
    assert!(retry.json.get("meta").is_none());
    let letter = letters(&catcher, 1).await.remove(0);
    assert_eq!(letter.to, "new@example.test");
    assert_eq!(letter.from, "archive@example.org");
    assert!(letter.subject.contains("Confirm your mail address"));
    let browser = Browser::at(&server, NAME);
    let page = browser.get(letter.path()).await;
    browser.fill_in(&page, &[]).await.leads_to();
    let done = login().send().await;
    assert!(done.ok()["meta"]["access_token"].is_string());
}

#[tokio::test]
async fn a_browser_finishes_its_own_provider_form_with_a_cookie_and_csrf() {
    let service = Provider::public().await;
    let server = signup(&service, &[]).await;
    let browser = Browser::new(&server);
    let path = "/api/auth/headless/browser/v1/auth/provider/signup";
    let token = "/api/auth/headless/browser/v1/auth/provider/token";
    browser.get("/api/auth/headless/browser/v1/config").await;
    let csrf = browser.cookie("csrftoken").unwrap();
    let app_key = start_signup(&server, &service).await;
    browser.set_cookie("depaper_second_step", &app_key);
    assert_eq!(browser.get(path).await.status.as_u16(), 409);
    let started = browser
        .send(
            browser
                .request("POST", token)
                .json(&identity(&service))
                .header("x-csrftoken", &csrf),
        )
        .await;
    needs_signup(&started);
    assert!(started.json["meta"].get("session_token").is_none());
    let key = browser.cookie("depaper_second_step").unwrap();
    assert_eq!(
        server
            .get(APP_SIGNUP)
            .header(SESSION, key)
            .send()
            .await
            .status
            .as_u16(),
        409
    );
    assert_eq!(
        browser.get(path).await.ok()["data"]["account"]["uid"],
        "001"
    );
    let form = json!({"username":"alex","email":"a@example.test"});
    let refused = browser
        .send(browser.request("POST", path).json(&form))
        .await;
    assert_eq!(refused.status.as_u16(), 403);
    let done = browser
        .send(
            browser
                .request("POST", path)
                .json(&form)
                .header("x-csrftoken", &csrf),
        )
        .await;
    assert_eq!(done.ok()["meta"], json!({"is_authenticated":true}));
    assert!(browser.cookie("sessionid").is_some());
    assert!(browser.cookie("depaper_second_step").is_none());
}

#[tokio::test]
async fn changed_provider_settings_require_a_new_visit() {
    let service = Provider::start().await;
    let config = service.configuration();
    let mut other: serde_json::Value = serde_json::from_str(&config).unwrap();
    other["openid_connect"]["APPS"][0]["settings"]["fetch_userinfo"] = json!(false);
    let other = other.to_string();
    let claim = ("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM", "roles");
    let closed = ("PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS", "false");
    for (settings, expected) in [
        (vec![APPS, (CONFIG, config.as_str()), claim], 409),
        (vec![APPS, (CONFIG, other.as_str())], 409),
        (vec![APPS, (CONFIG, config.as_str()), closed], 403),
    ] {
        let mut server = signup(&service, &[]).await;
        let key = start_signup(&server, &service).await;
        server.restart(&settings);
        let info = server.get(APP_SIGNUP).header(SESSION, &key).send().await;
        assert_eq!(info.status.as_u16(), expected);
        let input = json!({"username":"alex", "email":"alex@example.test"});
        let done = server
            .post(APP_SIGNUP, &input)
            .header(SESSION, &key)
            .send()
            .await;
        assert_eq!(done.status.as_u16(), expected);
        assert!(server.test.archive.is_new().await.unwrap());
    }
}

#[tokio::test]
async fn a_changed_group_claim_also_ends_the_html_registration() {
    let service = Provider::start().await;
    let mut server = signup(&service, &[]).await;
    let browser = Browser::new(&server);
    let callback = service.answer(&begin(&browser).await, json!({}));
    assert_eq!(browser.get(&callback).await.leads_to(), REGISTER);
    let cookie = browser.cookie("depaper_provider_signup").unwrap();
    server.restart(&[
        APPS,
        (CONFIG, &service.configuration()),
        ("PAPERLESS_SOCIAL_ACCOUNT_SYNC_GROUPS_CLAIM", "roles"),
    ]);
    let browser = Browser::new(&server);
    browser.set_cookie("depaper_provider_signup", &cookie);
    assert_eq!(browser.get(REGISTER).await.leads_to(), FAILED);
    assert!(server.test.archive.is_new().await.unwrap());
}

#[tokio::test]
async fn an_application_uses_the_same_checks_and_throttle_as_other_clients() {
    let service = Provider::start().await;
    let server = linked(&service).await;
    for (client, changes, expected) in [
        ("other", json!({}), 400),
        ("archive", json!({"aud":"other"}), 400),
        ("archive", json!({"iss":"https://other.example.test"}), 400),
        ("archive", json!({"exp":1}), 400),
        ("archive", json!({"nonce":"browser-visit"}), 400),
        ("archive", json!({}), 429),
    ] {
        let form = json!({
            "provider":"mill", "process":"login",
            "token":{"client_id":client,"id_token":service.sign(changes),"access_token":"sample"}
        });
        let result = server.post(APP_LOGIN, &form).send().await;
        assert_eq!(result.status.as_u16(), expected);
        assert!(result.cookies().is_empty());
        assert!(!result.text.contains("invented-client-secret"));
        assert!(result.json.get("meta").is_none());
    }
}

#[tokio::test]
async fn an_application_can_use_its_registered_provider() {
    let service = Provider::start().await;
    let server = linked(&service).await;
    let form = json!({
        "provider":"mill", "process":"login",
        "token":{"client_id":"archive","id_token":service.sign(json!({})),"access_token":"sample"}
    });
    let result = server.post(APP_LOGIN, &form).send().await;
    assert_eq!(result.status.as_u16(), 200);
    assert!(result.cookies().is_empty());
    let data = &result.ok()["data"];
    assert_eq!(data["user"]["username"], "anna");
    assert_eq!(data["methods"][0]["method"], "socialaccount");
    assert_eq!(data["methods"][0]["provider"], "mill");
    assert!(result.ok()["meta"]["access_token"].is_string());
}

#[tokio::test]
async fn an_app_checks_the_local_code_for_a_linked_account() {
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
    let form = json!({
        "provider":"mill","process":"login",
        "token":{"client_id":"archive","id_token":service.sign(json!({})),"access_token":"sample"}
    });
    let pending = server.post(APP_LOGIN, &form).send().await;
    assert_eq!(pending.status.as_u16(), 401);
    assert!(pending.json["meta"].get("access_token").is_none());
    let partial = pending.json["meta"]["session_token"].as_str().unwrap();
    let result = server
        .post(
            "/api/auth/headless/app/v1/auth/2fa/authenticate",
            &json!({"code":app.code(1)}),
        )
        .header("x-session-token", partial)
        .send()
        .await;
    assert_eq!(result.status.as_u16(), 200);
    assert!(result.ok()["meta"]["access_token"].is_string());
    let methods = &result.ok()["data"]["methods"];
    assert_eq!(methods[0]["provider"], "mill");
    assert_eq!(methods[1]["type"], "totp");
}

#[tokio::test]
async fn a_browser_can_start_a_provider_visit_with_the_application_form() {
    let service = Provider::start().await;
    let server = linked(&service).await;
    let browser = Browser::new(&server);
    browser.get("/api/auth/headless/browser/v1/config").await;
    let token = browser.cookie("csrftoken").unwrap();
    let route = "/api/auth/headless/browser/v1/auth/provider/redirect";
    let mut fields = vec![
        ("provider", "mill"),
        ("process", "login"),
        ("callback_url", "/documents/41"),
    ];
    let refused = browser
        .send(browser.request("POST", route).form(&fields))
        .await;
    assert_eq!(refused.status.as_u16(), 403);
    fields.push(("csrfmiddlewaretoken", &token));
    let redirect = browser
        .send(browser.request("POST", route).form(&fields))
        .await;
    let callback = service.answer(redirect.leads_to(), json!({}));
    let result = browser.get(&callback).await;
    assert_eq!(result.leads_to(), "/documents/41");
    assert!(browser.cookie("sessionid").is_some());
    let status = browser
        .get("/api/auth/headless/browser/v1/auth/session")
        .await;
    assert_eq!(status.ok()["data"]["methods"][0]["provider"], "mill");
}

#[tokio::test]
async fn an_app_can_establish_a_new_identity_only_if_permitted() {
    let service = Provider::start().await;
    let form = json!({"provider":"mill", "process":"login",
        "token":{"client_id":"archive","id_token":service.sign(json!({})),"access_token":"sample"}
    });
    let server = signup(
        &service,
        &[
            AUTOMATIC,
            ("PAPERLESS_SOCIALACCOUNT_ALLOW_SIGNUPS", "false"),
        ],
    )
    .await;
    let refused = server.post(APP_LOGIN, &form).send().await;
    assert_eq!(refused.status.as_u16(), 403);
    assert!(server.test.archive.is_new().await.unwrap());
    let server = signup(&service, &[AUTOMATIC]).await;
    let registered = server.post(APP_LOGIN, &form).send().await;
    assert_eq!(registered.status.as_u16(), 200);
    assert_eq!(registered.ok()["data"]["user"]["username"], "Pat");
    assert_eq!(
        registered.ok()["data"]["user"]["has_usable_password"],
        false
    );
    assert_eq!(registered.ok()["data"]["methods"][0]["uid"], "001");
    assert!(registered.ok()["meta"]["access_token"].is_string());
}

#[tokio::test]
async fn ending_a_browser_sign_in_cancels_the_provider_visit() {
    let service = Provider::start().await;
    let server = linked(&service).await;
    let browser = Browser::new(&server);
    let callback = service.answer(&begin(&browser).await, json!({}));
    let csrf = browser.cookie("csrftoken").unwrap();
    let end = browser
        .send(
            browser
                .request("DELETE", "/api/auth/headless/browser/v1/auth/session")
                .header("x-csrftoken", csrf),
        )
        .await;
    assert_eq!(end.status.as_u16(), 401);
    assert_eq!(browser.get(&callback).await.leads_to(), FAILED);
    assert!(browser.cookie("sessionid").is_none());
}

#[tokio::test]
async fn a_provider_request_reports_each_required_field() {
    let service = Provider::start().await;
    let server = linked(&service).await;
    let answer = server.post(APP_LOGIN, &json!({})).send().await;
    assert_eq!(answer.status.as_u16(), 400);
    let errors = answer.json["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["param"].as_str().unwrap(), e["code"].as_str().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(
        errors,
        [
            ("provider", "required"),
            ("process", "required"),
            ("token", "required"),
            ("token", "invalid_token")
        ]
    );
}

#[tokio::test]
async fn a_public_client_with_pkce_does_not_need_a_secret() {
    let service = Provider::public().await;
    let server = linked(&service).await;
    let form = json!({"provider":"mill", "process":"login",
        "token":{"client_id":"archive","id_token":service.sign(json!({})),"access_token":"sample"}
    });
    let signed = server.post(APP_LOGIN, &form).send().await;
    assert_eq!(signed.status.as_u16(), 200);
    let browser = Browser::new(&server);
    let config = browser.get("/api/auth/headless/browser/v1/config").await;
    assert_eq!(config.ok()["data"]["account"]["login_methods"], json!([]));
    let callback = service.answer(&begin(&browser).await, json!({}));
    assert_eq!(browser.get(&callback).await.leads_to(), "/documents/41");
}

#[tokio::test]
async fn the_public_client_can_send_a_signed_identity_alone() {
    let service = Provider::public().await;
    let server = linked(&service).await;
    let form = json!({"provider":"mill", "process":"login",
        "token":{"client_id":"archive","id_token":service.sign(json!({}))}
    });
    let signed = server.post(APP_LOGIN, &form).send().await;
    assert_eq!(signed.status.as_u16(), 200);
    assert_eq!(signed.ok()["data"]["user"]["username"], "anna");
    assert_eq!(signed.ok()["data"]["methods"][0]["uid"], "001");
}
