//! The code of an authenticator app after the password: the checks of #59 and
//! the part of #76 for the sign-in on the page.

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::browser::{Browser, CODE, LOGIN};
use common::{Answer, App, RecoveryCodes, Server, TestDatabase, User, random_password};
use depaper_core::{NewPassword, UserInput};
use depaper_database::System;
use futures_util::future::join_all;
use serde_json::json;
use tokio::time::sleep;

const TYPES: &str = "/api/document_types/";
const WAITING: &str = "depaper_second_step";

async fn server_with(variables: &[(&str, &str)]) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    Server::with(database, variables).await
}

async fn server() -> Server {
    server_with(&[]).await
}

async fn user_with_app<'a>(server: &'a Server, name: &str) -> (User<'a>, App, RecoveryCodes) {
    let user = server.user(name, &["view_documenttype"]).await;
    let app = App::turn_on(&server.test, user.id).await;
    let codes = RecoveryCodes::add(&server.test, user.id, 0).await;
    (user, app, codes)
}

fn is_refused(answer: &Answer) -> bool {
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.content());
    assert!(answer.cookie("sessionid").is_none());
    answer.text.contains("role=\"alert\"")
}

#[tokio::test]
async fn a_code_follows_the_password() {
    let server = server().await;
    let (user, _app, codes) = user_with_app(&server, "anna").await;
    let browser = Browser::new(&server);
    let page = format!("{LOGIN}?next=/documents%3Fa%3Db");
    let answer = browser.sign_in(&page, " Anna", &user.password).await;
    let target = answer.leads_to().to_owned();
    assert_eq!(target, format!("{CODE}?next=/documents%3Fa%3Db"));
    assert!(answer.header("cache-control").contains("no-store"));
    let cookie = answer.cookie(WAITING).unwrap();
    for part in ["HttpOnly", "Path=/", "SameSite=Lax", "Max-Age=600"] {
        assert!(cookie.contains(part), "{cookie}");
    }
    assert!(answer.cookie("depaper_notice").is_none());

    // There is no session yet.
    assert!(browser.cookie("sessionid").is_none());
    browser.get(TYPES).await.refused(401);
    browser.get("/documents").await.leads_to();

    let form = browser.get(&target).await;
    assert_eq!(form.status, StatusCode::OK);
    assert!(form.header("cache-control").contains("no-store"));
    for part in [
        r#"name="code""#,
        r#"autocomplete="one-time-code""#,
        r#"inputmode="numeric""#,
        "autofocus",
        "recovery codes",
        r#"name="cancel""#,
    ] {
        assert!(form.text.contains(part), "{part}: {}", form.content());
    }
    assert!(!form.text.contains("aria-invalid="), "{}", form.content());

    let wrong = "31415926";
    let answer = browser.submit_code(&form, wrong).await;
    assert!(is_refused(&answer), "{}", answer.content());
    assert!(answer.text.contains(r#"aria-invalid="true""#));
    assert!(!answer.text.contains(wrong), "{}", answer.content());
    browser.get(TYPES).await.refused(401);

    let answer = browser.submit_code(&answer, &codes.code(4)).await;
    assert_eq!(answer.leads_to(), "/documents?a=b");
    assert_eq!(answer.header("x-version"), "3.6.3");
    assert!(answer.header("cache-control").contains("no-store"));
    assert!(browser.cookie(WAITING).is_none());
    browser.get(TYPES).await.ok();
    // The page is not needed anymore.
    let answer = browser.get(&target).await;
    assert_eq!(answer.leads_to(), "/documents?a=b");
}

#[tokio::test]
async fn each_code_opens_one_session() {
    let server = server().await;
    let (user, app, codes) = user_with_app(&server, "anna").await;
    // The next code of the app, because the clock can go on in the meantime.
    for code in [app.code(1), codes.code(0)] {
        let browsers: Vec<_> = (0..3).map(|_| Browser::new(&server)).collect();
        let mut forms = Vec::new();
        for browser in &browsers {
            forms.push(browser.first_step(LOGIN, "anna", &user.password).await);
        }
        let answers = browsers.iter().zip(&forms);
        let answers = answers.map(|(browser, form)| browser.submit_code(form, &code));
        let answers = join_all(answers).await;
        let opened = answers.iter().filter(|answer| answer.status == 302).count();
        assert_eq!(opened, 1);
        let refused = answers.iter().filter(|answer| answer.status == 200);
        assert_eq!(refused.filter(|answer| is_refused(answer)).count(), 2);
    }
}

on_every_system! {
    async fn one_password_opens_one_session(database: TestDatabase) {
        let server = Server::with(database, &[]).await;
        for round in 0..10 {
            let name = format!("user{round}");
            let (user, _app, codes) = user_with_app(&server, &name).await;
            let browser = Browser::new(&server);
            let form = browser.first_step(LOGIN, &name, &user.password).await;
            // Both codes are right, but they belong to the same sign-in.
            let (first, second) = (codes.code(0), codes.code(1));
            let (one, other) = tokio::join!(
                browser.submit_code(&form, &first),
                browser.submit_code(&form, &second),
            );
            let opened = [one, other].map(|answer| answer.cookie("sessionid").is_some());
            assert_eq!(opened.into_iter().filter(|is_open| *is_open).count(), 1, "round {round}");
        }
    }
}

#[tokio::test]
async fn nobody_gives_a_code_without_the_password() {
    let server = server().await;
    let (user, app, codes) = user_with_app(&server, "anna").await;
    let (other, ..) = user_with_app(&server, "bert").await;
    let code = codes.code(0);
    let good = Browser::new(&server);
    good.first_step(LOGIN, "anna", &user.password).await;
    let waiting = good.cookie(WAITING).unwrap();
    let of_other = Browser::new(&server);
    of_other.first_step(LOGIN, "bert", &other.password).await;

    let altered = format!("{}{}", &waiting[1..], &waiting[..1]);
    let longer = format!("{waiting}0");
    let id = user.id.to_string();
    for wrong in [
        None,
        Some(""),
        Some(&altered),
        Some(&longer),
        Some(&id),
        Some("anna"),
    ] {
        let browser = Browser::new(&server);
        // The page gives the token for the form.
        browser.get(LOGIN).await;
        if let Some(wrong) = wrong {
            browser.set_cookie(WAITING, wrong);
        }
        let page = browser.get(CODE).await;
        assert_eq!(page.leads_to(), LOGIN, "{wrong:?}");
        let token = browser.cookie("csrftoken").unwrap();
        let form = [("csrfmiddlewaretoken", &*token), ("code", &code)];
        let answer = browser.request("POST", CODE).form(&form);
        let answer = browser.send(answer).await;
        assert!(answer.leads_to().starts_with(LOGIN), "{wrong:?}");
        assert!(browser.cookie("sessionid").is_none());
        let page = browser.get(answer.leads_to()).await;
        assert!(page.text.contains("password again"), "{}", page.content());
    }
    // The code of one user does not help another one.
    let form = of_other.get(CODE).await;
    for code in [&code, &app.code(1)] {
        assert!(is_refused(&of_other.submit_code(&form, code).await));
    }
    // The value is not a session either, and a session is not this value.
    let as_session = Browser::new(&server);
    as_session.set_cookie("sessionid", &waiting);
    as_session.get(TYPES).await.refused(401);
    let form = good.get(CODE).await;
    good.submit_code(&form, &code).await.leads_to();
    let as_waiting = Browser::new(&server);
    as_waiting.set_cookie(WAITING, &good.cookie("sessionid").unwrap());
    assert_eq!(as_waiting.get(CODE).await.leads_to(), LOGIN);
    // Somebody has kept the old value.
    as_waiting.set_cookie(WAITING, &waiting);
    assert_eq!(as_waiting.get(CODE).await.leads_to(), LOGIN);
}

#[tokio::test]
async fn a_change_of_the_account_ends_the_second_step() {
    let server = server().await;
    let (user, _app, codes) = user_with_app(&server, "anna").await;
    let password = random_password();
    let new_password = UserInput {
        password: Some(NewPassword::new(password.clone())),
        ..Default::default()
    };
    let inactive = UserInput {
        is_active: Some(false),
        ..Default::default()
    };
    let changes = [(&user.password, new_password), (&password, inactive)];
    for (number, (password, input)) in changes.into_iter().enumerate() {
        let browser = Browser::new(&server);
        let form = browser.first_step(LOGIN, "anna", password).await;
        server
            .test
            .change::<depaper_core::User>(user.id, input)
            .await;
        let answer = browser.submit_code(&form, &codes.code(number)).await;
        assert!(answer.leads_to().starts_with(LOGIN), "{number}");
        assert!(browser.cookie("sessionid").is_none());
        assert!(browser.cookie(WAITING).is_none());
    }
}

#[tokio::test]
async fn five_wrong_attempts_close_both_steps() {
    let server = server().await;
    let (user, app, _) = user_with_app(&server, "anna").await;
    let (other, _, codes_of_other) = user_with_app(&server, "bert").await;
    let browser = Browser::new(&server);
    browser.sign_in(LOGIN, "anna", &random_password()).await;
    // The right password does not start the count again before the code.
    for number in 0..4 {
        let browser = Browser::new(&server);
        let form = browser.first_step(LOGIN, "ANNA", &user.password).await;
        let answer = browser.submit_code(&form, &format!("99999{number}")).await;
        assert!(is_refused(&answer), "{}", answer.content());
        assert!(!answer.text.contains("too many attempts"), "{number}");
        browser.submit_code(&form, " ").await;
    }
    let closed = Browser::new(&server);
    let answer = closed.sign_in(LOGIN, "anna", &user.password).await;
    assert!(answer.text.contains("too many attempts"));
    assert!(closed.cookie(WAITING).is_none());

    // Other accounts and the API go on.
    let browser = Browser::new(&server);
    let form = browser.first_step(LOGIN, "bert", &other.password).await;
    let json = json!({ "username": "anna", "password": user.password, "code": app.code(1) });
    server.post("/api/token/", &json).send().await.ok();

    // The page of an attempt that began before is closed too.
    for number in 0..5 {
        let answer = browser.submit_code(&form, &format!("99999{number}")).await;
        assert!(!answer.text.contains("too many attempts"), "{number}");
    }
    let answer = browser.submit_code(&form, &codes_of_other.code(0)).await;
    assert!(is_refused(&answer));
    assert!(answer.text.contains("too many attempts"), "{}", answer.text);
}

/// The user has clicked several times, or has lost the connection.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_code_that_ends_before_the_check_does_not_count_on_postgres() {
    let database = TestDatabase::create(System::Postgres).await;
    let server = Server::with(database, &[]).await;
    let (user, _, codes) = user_with_app(&server, "anna").await;
    let browser = Browser::new(&server);
    let form = browser.first_step(LOGIN, "anna", &user.password).await;
    let code = codes.code(0);

    let lock = "SELECT 1 FROM depaper_users FOR UPDATE; SELECT pg_sleep(60)";
    let owner = "pg_locks WHERE relation = 'depaper_users'::regclass \
                 AND mode = 'RowShareLock' \
                 AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";
    // The same lock is no sign that a request waits. PostgreSQL gives it to the
    // statement before it runs, and a cut at this moment takes it back.
    let waiting = "pg_stat_activity \
                   WHERE datname = current_database() AND wait_event_type = 'Lock'";
    let cuts = async {
        server.wait_for(1, owner).await;
        for number in 1..=5 {
            tokio::select! {
                answer = browser.submit_code(&form, &code) => {
                    panic!("nothing waits: {}", answer.content())
                }
                () = server.wait_for(number, waiting) => {}
            }
        }
    };
    tokio::select! {
        () = server.test.sql(lock) => panic!("the lock ended too early"),
        () = cuts => {}
    }
    // The server notices now that the last client is gone.
    sleep(Duration::from_millis(100)).await;
    let release = "SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
                   WHERE datname = current_database() AND wait_event = 'PgSleep'";
    server.test.sql(release).await;
    let answer = browser.submit_code(&form, &code).await;
    assert_eq!(answer.leads_to(), "/dashboard", "{}", answer.content());
}

#[tokio::test]
async fn a_right_code_starts_the_count_again() {
    let server = server().await;
    let (user, _app, codes) = user_with_app(&server, "anna").await;
    for round in 0..3 {
        let browser = Browser::new(&server);
        let form = browser.first_step(LOGIN, "anna", &user.password).await;
        for number in 0..4 {
            let answer = browser.submit_code(&form, &format!("99999{number}")).await;
            assert!(is_refused(&answer));
        }
        let answer = browser.submit_code(&form, &codes.code(round)).await;
        assert_eq!(answer.leads_to(), "/dashboard");
    }
}

#[tokio::test]
async fn a_user_can_cancel() {
    let server = server().await;
    let (user, _app, codes) = user_with_app(&server, "anna").await;
    let page = format!("{LOGIN}?next=/documents/1");
    let cancel = async |browser: &Browser<'_>, form: &Answer| {
        let call = browser.request("POST", CODE).form(&[
            ("csrfmiddlewaretoken", &form.field("csrfmiddlewaretoken")),
            ("next", &form.field("next")),
            // What a browser sends with the second button.
            ("code", ""),
            ("cancel", "1"),
        ]);
        browser.send(call).await.leads_to().to_owned()
    };
    let sign_out = async |browser: &Browser<'_>, _: &Answer| {
        browser.get("/accounts/logout/").await.leads_to().to_owned()
    };
    for (number, is_canceled) in [(0, true), (1, false)] {
        let browser = Browser::new(&server);
        let form = browser.first_step(&page, "anna", &user.password).await;
        let waiting = browser.cookie(WAITING).unwrap();
        let (target, expected) = match is_canceled {
            true => (cancel(&browser, &form).await, &*page),
            false => (
                sign_out(&browser, &form).await,
                "/accounts/login/?loggedout=1",
            ),
        };
        assert_eq!(target, expected);
        assert!(browser.cookie(WAITING).is_none());
        assert!(browser.cookie("sessionid").is_none());
        // The end is on the server, not only in the browser.
        browser.set_cookie(WAITING, &waiting);
        let answer = browser.submit_code(&form, &codes.code(number)).await;
        assert!(answer.leads_to().starts_with(LOGIN));
        assert!(browser.cookie("sessionid").is_none());
    }
}

#[tokio::test]
async fn a_form_of_another_page_is_refused() {
    let server = server().await;
    let (user, _app, codes) = user_with_app(&server, "anna").await;
    let browser = Browser::new(&server);
    let form = browser.first_step(LOGIN, "anna", &user.password).await;
    let token = form.field("csrfmiddlewaretoken");
    let code = codes.code(0);
    let foreign = random_password();
    let post = |token: &str, second: (&str, &str)| {
        let fields = [("csrfmiddlewaretoken", token), second];
        browser.request("POST", CODE).form(&fields)
    };
    for call in [
        post("", ("code", &code)),
        post(&foreign, ("code", &code)),
        post(&token, ("code", &code)).header("origin", "http://evil.test"),
        post(&foreign, ("cancel", "1")),
    ] {
        let answer = call.send().await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{}", answer.content());
        assert!(
            answer
                .cookies()
                .iter()
                .all(|cookie| cookie.starts_with("csrftoken="))
        );
        assert!(answer.text.contains("<form"), "{}", answer.content());
    }
    // Nothing of this has used the code or ended the attempt.
    let answer = browser.submit_code(&form, &code).await;
    assert_eq!(answer.leads_to(), "/dashboard");
}

#[tokio::test]
async fn the_code_does_not_lead_to_a_foreign_address() {
    let variables = [
        ("PAPERLESS_URL", "https://docs.example.com"),
        ("PAPERLESS_ALLOWED_HOSTS", "depaper.test"),
    ];
    let server = server_with(&variables).await;
    let (user, _app, codes) = user_with_app(&server, "anna").await;
    let own = "https://docs.example.com/a";
    for (number, (next, expected)) in [
        ("https://evil.test/", "/dashboard"),
        ("//evil.test/", "/dashboard"),
        ("/\\evil.test/", "/dashboard"),
        (own, own),
    ]
    .into_iter()
    .enumerate()
    {
        let query: String = url::form_urlencoded::byte_serialize(next.as_bytes()).collect();
        let browser = Browser::new(&server);
        let page = format!("{LOGIN}?next={query}");
        browser.first_step(&page, "anna", &user.password).await;
        // Somebody has changed the address of the second page, and its form.
        let form = browser.get(&format!("{CODE}?next={query}")).await;
        assert_eq!(form.field("next"), expected);
        let policy = form.header("content-security-policy");
        assert!(!policy.contains("evil.test"), "{policy}");
        let call = browser.request("POST", CODE).form(&[
            ("csrfmiddlewaretoken", &form.field("csrfmiddlewaretoken")),
            ("next", next),
            ("code", &codes.code(number)),
        ]);
        assert_eq!(browser.send(call).await.leads_to(), expected, "{next}");
    }
}

#[tokio::test]
async fn the_page_works_below_a_path_and_with_other_cookies() {
    let server = server_with(&[
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless"),
        ("PAPERLESS_COOKIE_PREFIX", "a_"),
        ("PAPERLESS_COOKIE_SECURE", "true"),
    ])
    .await;
    let (user, _app, codes) = user_with_app(&server, "anna").await;
    let browser = Browser::new(&server);
    let answer = browser.sign_in(LOGIN, "anna", &user.password).await;
    let target = answer.leads_to().to_owned();
    assert_eq!(target, format!("/paperless{CODE}"));
    let cookie = answer.cookie("a_depaper_second_step").unwrap();
    assert!(cookie.ends_with("; Secure"), "{cookie}");
    let form = browser.get(&target).await;
    assert!(form.text.contains(&format!(r#"action="/paperless{CODE}""#)));
    let answer = browser.submit_code(&form, &codes.code(0)).await;
    assert_eq!(answer.leads_to(), "/paperless/dashboard");
}

/// The interface reads this cookie once, and greets the user.
#[tokio::test]
async fn a_new_session_has_a_notice_for_the_interface() {
    let variables = [
        ("PAPERLESS_COOKIE_PREFIX", "a_"),
        ("PAPERLESS_COOKIE_SECURE", "true"),
    ];
    let server = server_with(&variables).await;
    let plain = server.user("bert", &[]).await;
    let (user, _app, codes) = user_with_app(&server, "anna").await;
    let browser = Browser::new(&server);
    let direct = browser.sign_in(LOGIN, "bert", &plain.password).await;
    // The user was signed in before.
    let again = browser.get(LOGIN).await;
    assert!(again.leads_to() == "/dashboard" && again.cookies().is_empty());

    let browser = Browser::new(&server);
    let form = browser.first_step(LOGIN, "anna", &user.password).await;
    let with_code = browser.submit_code(&form, &codes.code(0)).await;
    for answer in [direct, with_code] {
        let notice = answer.cookie("a_depaper_notice").unwrap();
        assert!(notice.starts_with("a_depaper_notice=signed-in; "));
        assert!(notice.contains("; Max-Age=60; Path=/; SameSite=Lax; Secure"));
        assert!(!notice.contains("HttpOnly"), "{notice}");
        assert!(answer.cookie("a_sessionid").is_some());
    }
}
