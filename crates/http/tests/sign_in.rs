//! Signing in and out with a browser: the checks of #28.

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::browser::{Browser, LOGIN};
use common::{Server, TestDatabase, random_password};
use depaper_core::{NewPassword, UserInput};
use depaper_database::System;
use depaper_test_records::Place;
use serde_json::json;
use tokio::time::sleep;

const TYPES: &str = "/api/document_types/";
const LOGOUT: &str = "/accounts/logout/";
const WRONG: &str = "The user name or the password is wrong.";

async fn server_with(variables: &[(&str, &str)]) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    Server::with(database, variables).await
}

async fn server() -> Server {
    server_with(&[]).await
}

#[tokio::test]
async fn a_user_arrives_at_the_page_that_they_wanted() {
    let server = server().await;
    let user = server.user("anna", &["view_documenttype"]).await;
    let browser = Browser::new(&server);

    let page = browser.get("/documents?query=a%20b&page=2").await;
    let login = page.leads_to().to_owned();
    assert_eq!(
        login,
        "/accounts/login/?next=/documents%3Fquery%3Da%2520b%26page%3D2"
    );
    let form = browser.get(&login).await;
    assert_eq!(form.status, StatusCode::OK);
    assert_eq!(form.header("content-type"), "text/html; charset=utf-8");
    assert!(form.header("cache-control").contains("no-store"));
    assert!(form.cookie("sessionid").is_none());

    let answer = browser.submit(&form, " Anna ", &user.password).await;
    assert_eq!(answer.leads_to(), "/documents?query=a%20b&page=2");
    assert_eq!(answer.header("x-version"), "3.6.3");
    assert!(answer.header("cache-control").contains("no-store"));
    let session = answer.cookie("sessionid").unwrap();
    for part in ["Path=/", "HttpOnly", "SameSite=Lax", "Max-Age=1814400"] {
        assert!(session.contains(part), "{session}");
    }
    assert!(!session.contains("Secure"), "{session}");
    let token = answer.cookie("csrftoken").unwrap();
    assert!(
        token.contains("Max-Age=31449600") && !token.contains("HttpOnly"),
        "{token}"
    );
    browser.get(TYPES).await.ok();

    // Now the login page is not needed.
    assert_eq!(browser.get(LOGIN).await.leads_to(), "/dashboard");
    let page = format!("{LOGIN}?next=/documents/1");
    assert_eq!(browser.get(&page).await.leads_to(), "/documents/1");
}

/// `cargo xtask check` looks for the passwords of all tests in the messages and answers of the
/// servers in the test programs. Here are two texts that it has to find there.
#[tokio::test]
async fn the_search_for_secrets_reads_the_messages_and_the_answers() {
    let server = server().await;
    let user = server
        .user("anna", &["view_documenttype", "add_documenttype"])
        .await;
    let [name, password] = [(); 2].map(|()| uuid::Uuid::new_v4().simple().to_string());
    // The log names the user as somebody has typed it.
    depaper_test_records::plant(Place::Messages, &name);
    let call = server.get(TYPES).basic(&name, &password);
    assert_eq!(call.send().await.status, StatusCode::UNAUTHORIZED);
    let title = uuid::Uuid::new_v4().simple().to_string();
    depaper_test_records::plant(Place::Answers, &title);
    user.create(TYPES, json!({ "name": title })).await;
}

#[tokio::test]
async fn the_second_address_is_the_same_page() {
    let server = server().await;
    let user = server.user("anna", &[]).await;
    let browser = Browser::new(&server);
    let page = "/api/auth/login/";
    let answer = browser.sign_in(page, "anna", &user.password).await;
    assert_eq!(answer.leads_to(), "/dashboard");
    let answer = browser.get("/api/auth/logout/").await;
    assert_eq!(answer.leads_to(), "/accounts/login/?loggedout=1");
}

#[tokio::test]
async fn nobody_is_led_to_a_foreign_address() {
    let variables = [
        ("PAPERLESS_URL", "https://docs.example.com"),
        (
            "PAPERLESS_ALLOWED_HOSTS",
            "depaper.test,archive.example.com",
        ),
    ];
    let server = server_with(&variables).await;
    let user = server.user("anna", &[]).await;
    for (next, expected) in [
        ("https://evil.test/", "/dashboard"),
        ("//evil.test/", "/dashboard"),
        ("/\\evil.test/", "/dashboard"),
        ("/\t/evil.test/", "/dashboard"),
        ("\t//evil.test/", "/dashboard"),
        ("/.//evil.test/", "/dashboard"),
        ("/a/..//evil.test/", "/dashboard"),
        ("http:evil.test", "/dashboard"),
        ("http:///evil.test", "/dashboard"),
        ("javascript:alert(1)", "/dashboard"),
        ("javascript://depaper.test/%0aalert(1)", "/dashboard"),
        ("https://docs.example.com@evil.test/", "/dashboard"),
        ("https://evil.test\\@docs.example.com/", "/dashboard"),
        ("http://a:b@depaper.test/", "/dashboard"),
        ("http://depaper.test:81/", "/dashboard"),
        ("http://docs.example.com/", "http://docs.example.com/"),
        ("documents", "/dashboard"),
        ("", "/dashboard"),
        ("/documents/1?a=b#c", "/documents/1?a=b#c"),
        ("/a\r\nset-cookie: b=c", "/aset-cookie:%20b=c"),
        ("http://depaper.test/a", "/a"),
        ("https://docs.example.com/a", "https://docs.example.com/a"),
        (
            "https://archive.example.com/a",
            "https://archive.example.com/a",
        ),
    ] {
        let query = url::form_urlencoded::byte_serialize(next.as_bytes()).collect::<String>();
        let browser = Browser::new(&server);
        let page = format!("{LOGIN}?next={query}");
        let answer = browser.sign_in(&page, "anna", &user.password).await;
        assert_eq!(answer.leads_to(), expected, "{next:?}");
        // The way of a user who is signed in already.
        assert_eq!(browser.get(&page).await.leads_to(), expected, "{next:?}");
    }
}

#[tokio::test]
async fn a_star_in_the_list_of_hosts_is_not_a_place_to_go() {
    let server = server_with(&[("PAPERLESS_ALLOWED_HOSTS", "*")]).await;
    let user = server.user("anna", &[]).await;
    let page = format!("{LOGIN}?next=https://evil.test/");
    let browser = Browser::new(&server);
    let answer = browser.sign_in(&page, "anna", &user.password).await;
    assert_eq!(answer.leads_to(), "/dashboard");
}

#[tokio::test]
async fn a_stranger_does_not_learn_which_accounts_exist() {
    let server = server().await;
    server.user("anna", &[]).await;
    let wrong = random_password();
    for name in ["anna", "nobody"] {
        let browser = Browser::new(&server);
        let answer = browser.sign_in(LOGIN, name, &wrong).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert!(answer.text.contains(WRONG), "{}", answer.content());
        // The name stays, so that only the password is missing.
        assert_eq!(answer.text.matches(name).count(), 1);
        assert!(!answer.text.contains(&wrong));
        assert!(browser.cookie("sessionid").is_none());
        assert_eq!(answer.header("x-version"), "");
    }
}

#[tokio::test]
async fn the_page_shows_no_text_of_a_visitor_as_markup() {
    let server = server().await;
    server.user("anna", &[]).await;
    let markup = r#""><script>alert(1)</script>'"#;
    let next = url::form_urlencoded::byte_serialize(markup.as_bytes()).collect::<String>();
    let page = format!("{LOGIN}?next=/{next}");
    let answer = Browser::new(&server)
        .sign_in(&page, markup, &random_password())
        .await;
    assert!(
        answer.text.contains("&lt;script&gt;"),
        "{}",
        answer.content()
    );
    // The page has one script of its own, and only that one has the word of the policy.
    assert_eq!(answer.text.matches("<script").count(), 1);
    let policy = answer.header("content-security-policy");
    let (_, nonce) = policy
        .split_once("default-src 'none'; script-src 'nonce-")
        .unwrap();
    let (nonce, rest) = nonce.split_once('\'').unwrap();
    assert!(nonce.len() >= 20, "{policy}");
    assert!(rest.starts_with("; style-src 'nonce-"), "{policy}");
    let own = format!(r#"<script nonce="{nonce}">"#);
    assert!(answer.text.contains(&own), "{}", answer.content());
}

#[tokio::test]
async fn too_many_wrong_passwords_close_the_page_but_not_the_api() {
    let server = server().await;
    let user = server.user("anna", &["view_documenttype"]).await;
    let other = server.user("bert", &[]).await;
    let browser = Browser::new(&server);
    for name in ["anna", "ANNA", " anna", "Anna ", "anna"] {
        let answer = browser.sign_in(LOGIN, name, &random_password()).await;
        assert!(answer.text.contains(WRONG), "{}", answer.content());
    }
    let answer = browser.sign_in(LOGIN, "anna", &user.password).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(
        answer.text.contains("too many attempts"),
        "{}",
        answer.content()
    );
    assert!(browser.cookie("sessionid").is_none());

    let basic = server.get(TYPES).basic("anna", &user.password).send();
    basic.await.ok();
    let answer = browser.sign_in(LOGIN, "bert", &other.password).await;
    assert_eq!(answer.leads_to(), "/dashboard");
}

#[tokio::test]
async fn a_right_password_starts_the_count_again() {
    let server = server().await;
    let user = server.user("anna", &[]).await;
    for _ in 0..3 {
        for _ in 0..4 {
            let browser = Browser::new(&server);
            browser.sign_in(LOGIN, "anna", &random_password()).await;
        }
        let browser = Browser::new(&server);
        let answer = browser.sign_in(LOGIN, "anna", &user.password).await;
        assert_eq!(answer.leads_to(), "/dashboard");
    }
}

/// A busy server and a database with a problem are no fault of the user.
#[tokio::test]
async fn an_attempt_without_a_check_does_not_count() {
    let server = server().await;
    let user = server.user("anna", &[]).await;
    let browser = Browser::new(&server);
    let form = browser.get(LOGIN).await;
    let rename = async |from: &str, to: &str| {
        let sql = format!("ALTER TABLE {from} RENAME TO {to}");
        server.test.sql(&sql).await;
    };
    rename("depaper_users", "away").await;
    for _ in 0..7 {
        let answer = browser.submit(&form, "anna", &user.password).await;
        assert_eq!(answer.status, 500, "{}", answer.content());
    }
    rename("away", "depaper_users").await;
    let answer = browser.submit(&form, "anna", &user.password).await;
    assert_eq!(answer.leads_to(), "/dashboard");
}

/// Sends this password five times and leaves while the server waits for a
/// table. Then the right password follows.
async fn sign_in_after_cuts(table: &str, password: Option<&str>) -> String {
    let database = TestDatabase::create(System::Postgres).await;
    let server = Server::new(database).await;
    let user = server.user("anna", &[]).await;
    let password = password.unwrap_or(&user.password);
    let browser = Browser::new(&server);
    let form = browser.get(LOGIN).await;

    let lock = format!("LOCK TABLE {table} IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(60)");
    let of_table = format!("pg_locks WHERE relation = '{table}'::regclass AND");
    let owner = format!("{of_table} granted AND mode = 'AccessExclusiveLock'");
    let waiting = format!("{of_table} NOT granted");
    let cuts = async {
        server.wait_for(1, &owner).await;
        for number in 1..=5 {
            tokio::select! {
                answer = browser.submit(&form, "anna", password) => {
                    panic!("nothing waits: {}", answer.content())
                }
                () = server.wait_for(number, &waiting) => {}
            }
        }
    };
    tokio::select! {
        () = server.test.sql(&lock) => panic!("the lock ended too early"),
        () = cuts => {}
    }
    // The server notices now that the last client is gone.
    sleep(Duration::from_millis(100)).await;
    let release = format!("SELECT pg_terminate_backend(pid) FROM {owner}");
    server.test.sql(&release).await;
    let answer = browser.submit(&form, "anna", &user.password).await;
    match answer.status {
        StatusCode::FOUND => answer.leads_to().to_owned(),
        _ => answer.content().to_owned(),
    }
}

/// The user has clicked several times, or has lost the connection.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn an_attempt_that_ends_before_the_check_does_not_count_on_postgres() {
    let answer = sign_in_after_cuts("depaper_users", None).await;
    assert_eq!(answer, "/dashboard");
}

/// Otherwise somebody could try passwords without a limit.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn an_attempt_that_ends_after_the_check_counts_on_postgres() {
    // The page with the answer needs this table for its title.
    let answer = sign_in_after_cuts("depaper_configuration", Some(&random_password())).await;
    assert!(answer.contains("too many attempts"), "{answer}");
}

#[tokio::test]
async fn an_inactive_user_gets_a_page_and_no_session() {
    let server = server().await;
    let user = server.user("anna", &[]).await;
    let input = UserInput {
        is_active: Some(false),
        ..Default::default()
    };
    server
        .test
        .change::<depaper_core::User>(user.id, input)
        .await;
    let browser = Browser::new(&server);
    let answer = browser.sign_in(LOGIN, "anna", &user.password).await;
    let page = answer.leads_to().to_owned();
    assert_eq!(page, "/accounts/account_inactive/");
    assert!(browser.cookie("sessionid").is_none());
    let page = browser.get(&page).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text.contains("not active"), "{}", page.content());

    // Only somebody who knows the password learns this.
    let answer = browser.sign_in(LOGIN, "anna", &random_password()).await;
    assert!(answer.text.contains(WRONG), "{}", answer.content());
}

#[tokio::test]
async fn a_form_of_another_page_is_refused() {
    let server = server().await;
    let user = server.user("anna", &[]).await;
    let password = &*user.password;
    let fields = |token| {
        [
            ("csrfmiddlewaretoken", token),
            ("login", "anna"),
            ("password", password),
        ]
    };
    let browser = Browser::new(&server);
    browser.get(LOGIN).await;
    let token = browser.cookie("csrftoken").unwrap();

    let foreign = random_password();
    let without_cookie = server.request("POST", LOGIN);
    let wrong_token = browser.request("POST", LOGIN);
    let foreign_origin = browser
        .request("POST", LOGIN)
        .header("origin", "http://evil.test");
    let null_origin = browser.request("POST", LOGIN).header("origin", "null");
    for (call, token) in [
        (without_cookie, &token),
        (wrong_token, &foreign),
        (foreign_origin, &token),
        (null_origin, &token),
    ] {
        let answer = call.form(&fields(token)).send().await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{}", answer.content());
        assert!(answer.cookie("sessionid").is_none());
        // The page has a new form, so the user can go on.
        assert!(answer.text.contains("<form"), "{}", answer.content());
    }
    for call in [
        browser.request("POST", LOGIN).form(&fields(&token)),
        browser
            .request("POST", LOGIN)
            .header("x-csrftoken", &token)
            .header("origin", "http://depaper.test")
            .form(&fields("")),
    ] {
        assert_eq!(call.send().await.leads_to(), "/dashboard");
    }
}

/// Somebody can put a session or a token into a foreign browser. The sign-in
/// gives new values to both.
#[tokio::test]
async fn nobody_can_choose_the_session_of_another_user() {
    let server = server().await;
    let user = server.user("anna", &["view_documenttype"]).await;
    let browser = Browser::new(&server);
    let chosen = random_password();
    browser.set_cookie("sessionid", &chosen);
    browser.set_cookie("csrftoken", &"a".repeat(64));
    let answer = browser.sign_in(LOGIN, "anna", &user.password).await;
    answer.leads_to();
    assert_ne!(browser.cookie("sessionid").unwrap(), chosen);
    assert_ne!(browser.cookie("csrftoken").unwrap(), "a".repeat(64));
    let answer = server
        .get(TYPES)
        .header("cookie", format!("sessionid={chosen}"));
    answer.send().await.refused(401);
}

#[tokio::test]
async fn signing_out_ends_the_session_on_the_server() {
    let server = server().await;
    let user = server.user("anna", &["view_documenttype"]).await;
    for method in ["GET", "POST"] {
        let browser = Browser::new(&server);
        let other = Browser::new(&server);
        browser.sign_in(LOGIN, "anna", &user.password).await;
        other.sign_in(LOGIN, "anna", &user.password).await;
        let session = format!("sessionid={}", browser.cookie("sessionid").unwrap());

        let answer = browser.send(browser.request(method, LOGOUT)).await;
        let page = answer.leads_to().to_owned();
        assert_eq!(page, "/accounts/login/?loggedout=1");
        assert!(browser.cookie("sessionid").is_none());
        let page = browser.get(&page).await;
        assert!(
            page.text.contains("You are signed out."),
            "{}",
            page.content()
        );

        // Somebody has kept the cookie.
        let answer = server.get(TYPES).header("cookie", &session).send().await;
        answer.refused(401);
        let cookie = answer.cookie("sessionid").unwrap();
        assert!(cookie.contains("Max-Age=0"), "{cookie}");
        other.get(TYPES).await.ok();
        user.get(TYPES).await.ok();
    }
    // Without a session, it is the same way.
    let answer = server.get(LOGOUT).send().await;
    assert_eq!(answer.leads_to(), "/accounts/login/?loggedout=1");
    assert!(answer.cookies().is_empty());
}

#[tokio::test]
async fn signing_out_can_lead_to_another_page() {
    let target = "https://portal.example.com/bye";
    let server = server_with(&[("PAPERLESS_LOGOUT_REDIRECT_URL", target)]).await;
    let user = server.user("anna", &[]).await;
    let browser = Browser::new(&server);
    browser.sign_in(LOGIN, "anna", &user.password).await;
    assert_eq!(browser.get(LOGOUT).await.leads_to(), target);
    assert!(browser.cookie("sessionid").is_none());
}

#[tokio::test]
async fn a_new_password_ends_every_session() {
    let server = server().await;
    let admin = server.superuser("root").await;
    let user = server.user("anna", &["view_documenttype"]).await;
    let browsers = [Browser::new(&server), Browser::new(&server)];
    for browser in &browsers {
        browser.sign_in(LOGIN, "anna", &user.password).await;
        browser.get(TYPES).await.ok();
    }
    let password = NewPassword::new(random_password());
    let input = UserInput {
        password: Some(password),
        ..Default::default()
    };
    server
        .test
        .change::<depaper_core::User>(user.id, input)
        .await;
    for browser in &browsers {
        browser.get(TYPES).await.refused(401);
        browser.get("/documents").await.leads_to();
    }
    admin.get(TYPES).await.ok();
}

/// The first sign-in with a password from an old installation stores it in
/// another form. That is no new password.
#[tokio::test]
async fn a_new_form_of_the_password_ends_no_session() {
    let server = server().await;
    let user = server.user("anna", &["view_documenttype"]).await;
    let earlier = Browser::new(&server);
    earlier.sign_in(LOGIN, "anna", &user.password).await;
    server.test.make_old(user.id, &user.password).await;
    // A browser and an app at the same moment.
    let browser = Browser::new(&server);
    let basic = server.get(TYPES).basic("anna", &user.password);
    let (page, app) = tokio::join!(browser.sign_in(LOGIN, "anna", &user.password), basic.send());
    assert_eq!(page.leads_to(), "/dashboard");
    app.ok();
    let stored = server.test.password_hash(user.id).await;
    assert!(stored.starts_with("$argon2id$"), "{stored}");
    for browser in [&earlier, &browser] {
        browser.get(TYPES).await.ok();
    }
    user.get(TYPES).await.ok();
    let answer = Browser::new(&server)
        .sign_in(LOGIN, "anna", &user.password)
        .await;
    assert_eq!(answer.leads_to(), "/dashboard");
}

/// PBKDF2 cannot tell a short password from the same one with the character 0 at
/// its end.
#[tokio::test]
async fn a_password_with_the_character_0_is_wrong_everywhere() {
    let server = server().await;
    let user = server.user("anna", &["view_documenttype"]).await;
    let password = &user.password[..20];
    let with_0 = format!("{password}\0");
    let old = server.test.make_old(user.id, password).await;
    server
        .get(TYPES)
        .basic("anna", &with_0)
        .send()
        .await
        .refused(401);
    let browser = Browser::new(&server);
    let answer = browser.sign_in(LOGIN, "anna", &with_0).await;
    assert!(answer.content().contains(WRONG), "{}", answer.content());
    browser.get(TYPES).await.refused(401);
    let input = json!({ "username": "anna", "password": with_0 });
    let token = server.request("POST", "/api/token/").json(&input).send();
    assert_eq!(token.await.status, StatusCode::BAD_REQUEST);
    assert_eq!(server.test.password_hash(user.id).await, old);

    let answer = browser.sign_in(LOGIN, "anna", password).await;
    assert_eq!(answer.leads_to(), "/dashboard");
}

#[tokio::test]
async fn a_session_can_end_with_the_browser() {
    let server = server_with(&[
        ("PAPERLESS_ACCOUNT_SESSION_REMEMBER", "false"),
        ("PAPERLESS_COOKIE_PREFIX", "a_"),
        ("PAPERLESS_COOKIE_SECURE", "true"),
    ])
    .await;
    let user = server.user("anna", &["add_documenttype"]).await;
    let browser = Browser::new(&server);
    let answer = browser.sign_in(LOGIN, "anna", &user.password).await;
    let session = answer.cookie("a_sessionid").unwrap();
    assert!(
        !session.contains("Max-Age") && !session.contains("Expires"),
        "{session}"
    );
    let token = answer.cookie("a_csrftoken").unwrap();
    assert!(session.contains("; Secure") && token.contains("; Secure"));

    // The interface can save a change.
    let create = browser
        .request("POST", TYPES)
        .header("x-csrftoken", browser.cookie("a_csrftoken").unwrap())
        .json(&json!({ "name": "Invoice" }));
    let answer = browser.send(create).await;
    assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.content());
}

#[tokio::test]
async fn the_password_form_can_be_off() {
    let server = server_with(&[("PAPERLESS_DISABLE_REGULAR_LOGIN", "true")]).await;
    let user = server.user("anna", &["view_documenttype"]).await;
    let browser = Browser::new(&server);
    let page = browser.get(LOGIN).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(!page.text.contains("<form"), "{}", page.content());
    assert!(page.text.contains("turned off"), "{}", page.content());

    let token = browser.cookie("csrftoken").unwrap();
    let password = &user.password;
    let call = browser.request("POST", LOGIN).form(&[
        ("csrfmiddlewaretoken", &token),
        ("login", "anna"),
        ("password", password),
    ]);
    let answer = browser.send(call).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(browser.cookie("sessionid").is_none());
    let json = json!({ "username": "anna", "password": password });
    server.post("/api/token/", &json).send().await.ok();
    server.get(TYPES).basic("anna", password).send().await.ok();
}

#[tokio::test]
async fn the_page_explains_where_a_visitor_comes_from() {
    let server = server().await;
    let fresh = server.get(LOGIN).send().await;
    assert!(fresh.text.contains("no account yet"), "{}", fresh.content());
    server.user("anna", &[]).await;
    for (query, text) in [
        ("sharelink_notfound=1", "link does not work"),
        ("sharelink_expired=1", "link does not work"),
        ("loggedout=1", "signed out"),
    ] {
        let page = server.get(&format!("{LOGIN}?{query}")).send().await;
        assert!(page.text.contains(text), "{}", page.content());
        assert!(!page.text.contains("no account yet"));
    }
}

#[tokio::test]
async fn the_page_has_the_name_and_the_logo_of_the_installation() {
    let variables = [
        ("PAPERLESS_APP_TITLE", "Archive <1>"),
        ("PAPERLESS_APP_LOGO", "/logo/a.png"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless"),
    ];
    let server = server_with(&variables).await;
    let logos = server.folder.path().join("media/logo");
    std::fs::create_dir(&logos).unwrap();
    std::fs::write(logos.join("a.png"), "a picture").unwrap();
    let page = server.get(LOGIN).send().await;
    assert!(
        page.text.contains("· Archive &lt;1&gt;</title>"),
        "{}",
        page.text
    );
    assert!(
        page.text.contains(r#"src="/paperless/logo/a.png""#),
        "{}",
        page.content()
    );
}

#[tokio::test]
async fn a_strange_form_does_no_harm() {
    let server = server().await;
    let user = server.user("anna", &[]).await;
    let browser = Browser::new(&server);
    let form = browser.get(LOGIN).await;
    let empty = String::new();
    for (name, password) in [("", &empty), ("anna", &empty), ("", &user.password)] {
        let answer = browser.submit(&form, name, password).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert!(
            answer.text.contains("role=\"alert\""),
            "{}",
            answer.content()
        );
    }
    let call = browser.request("POST", LOGIN);
    let answer = call.form(&[("login", &"a".repeat(70_000))]);
    assert_eq!(answer.send().await.status, StatusCode::PAYLOAD_TOO_LARGE);
    let call = browser.request("PUT", LOGIN).send().await;
    assert_eq!(call.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(call.header("allow"), "GET, POST, HEAD, OPTIONS");
}
