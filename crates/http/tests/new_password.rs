//! A new password with a link in a mail (#75). A stranger learns nothing from
//! the pages, and cannot lead the link to another server.

mod common;
#[path = "../../core/tests/common/log.rs"]
mod log;
#[path = "common/mailbox.rs"]
mod mailbox;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::browser::{Browser, CODE, LOGIN};
use common::{Answer, App, Server, TestDatabase, User, random_password};
use depaper_core::UserInput;
use depaper_database::System;
use futures_util::future::join_all;
use log::Log;
use mailbox::{Behavior, Catcher, NAME, PUBLIC, letters, server_on, server_with_mail};
use serde_json::json;
use tokio::time::{sleep, timeout};

const ASK: &str = "/accounts/password/reset/";
const SENT: &str = "/accounts/password/reset/done/";
const SAVED: &str = "/accounts/password/reset/key/done/";
const COOKIE: &str = "depaper_new_password";
const URL: (&str, &str) = ("PAPERLESS_URL", PUBLIC);

/// More than an answer needs, and less than the program waits for a lock.
const PATIENCE: Duration = Duration::from_secs(10);

async fn user<'a>(server: &'a Server, name: &str, email: &str) -> User<'a> {
    let user = server.user(name, &["view_uisettings"]).await;
    let input = UserInput {
        email: Some(email.into()),
        ..Default::default()
    };
    server
        .test
        .change::<depaper_core::User>(user.id, input)
        .await;
    user
}

async fn ask(browser: &Browser<'_>, address: &str) -> Answer {
    let page = browser.get(ASK).await;
    browser.fill_in(&page, &[("email", address)]).await
}

async fn choose(browser: &Browser<'_>, page: &Answer, passwords: [&str; 2]) -> Answer {
    let fields = [("password1", passwords[0]), ("password2", passwords[1])];
    browser.fill_in(page, &fields).await
}

/// Opens the link of a mail, up to the form.
async fn open_link(browser: &Browser<'_>, link: &str) -> Answer {
    let answer = browser.get(link).await;
    let page = browser.get(answer.leads_to()).await;
    assert!(
        page.text.contains("<h1>Choose a new password</h1>"),
        "{}",
        page.content()
    );
    page
}

#[tokio::test]
async fn a_first_proxy_visit_sets_only_the_token_in_the_password_form() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(
        &catcher,
        &[
            URL,
            ("PAPERLESS_ENABLE_HTTP_REMOTE_USER", "true"),
            ("PAPERLESS_COOKIE_PREFIX", "gate_"),
        ],
    )
    .await;
    let browser = Browser::at(&server, NAME);
    let form = browser
        .send(browser.request("GET", ASK).header("remote-user", "anna"))
        .await;
    let field = form.field("csrfmiddlewaretoken");
    assert!(browser.cookie("gate_sessionid").is_some());
    assert_eq!(
        browser.cookie("gate_csrftoken").as_deref(),
        Some(field.as_str())
    );
    assert_eq!(
        form.cookies()
            .iter()
            .filter(|c| c.starts_with("gate_csrftoken="))
            .count(),
        1
    );
}

/// A stranger can ask for mails as often as they like, and the answer comes
/// before the work. The work must not pass the requests that wait.
#[tokio::test]
async fn a_mail_waits_for_the_database_like_a_request() {
    const LISTS: usize = 40;
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(&catcher, &[URL]).await;
    let token = format!("Token {}", server.superuser("admin").await.token);
    user(&server, "anna", "anna@example.org").await;
    let browser = Browser::at(&server, NAME);
    let page = browser.get(ASK).await;
    let database = &server.test.database;
    let mut in_use = Vec::new();
    for _ in 0..database.most_connections() {
        in_use.push(database.connection().await.unwrap());
    }
    let done = AtomicUsize::new(0);
    let list = async || {
        sleep(Duration::from_millis(100)).await;
        let list = server.request_to(NAME, "GET", "/api/tags/");
        list.header("authorization", &token).send().await.ok();
        done.fetch_add(1, Ordering::Relaxed);
    };
    let mail = async {
        let answer = browser.fill_in(&page, &[("email", "anna@example.org")]);
        assert_eq!(answer.await.leads_to(), SENT);
        let before = done.load(Ordering::Relaxed);
        letters(&catcher, 1).await;
        (before, done.load(Ordering::Relaxed))
    };
    let requests = async { tokio::join!(mail, join_all((0..LISTS).map(|_| list()))) };
    let turns = async {
        sleep(Duration::from_millis(300)).await;
        loop {
            in_use.pop();
            in_use.push(database.connection().await.unwrap());
            sleep(Duration::from_millis(20)).await;
        }
    };
    let ((before, after), _) = tokio::select! {
        done = requests => done,
        () = turns => unreachable!(),
    };
    assert!(before < LISTS / 2 && after > LISTS / 2, "{before}, {after}");
}

fn is_over(page: &Answer) -> bool {
    let is_over = page
        .text
        .contains("<h1>This link does not work anymore</h1>");
    assert_eq!(is_over, !page.text.contains("<form"), "{}", page.content());
    if is_over {
        assert_eq!(page.status, StatusCode::OK);
        assert!(page.text.contains(&format!(r#"href="{ASK}""#)));
    }
    is_over
}

#[tokio::test]
async fn nobody_learns_who_has_an_account() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(&catcher, &[URL]).await;
    user(&server, "www.evil.test", "Anna@example.org").await;
    let browser = Browser::at(&server, NAME);
    let login = browser.get(LOGIN).await;
    assert!(
        login.text.contains(&format!(r#"href="{ASK}""#)),
        "{}",
        login.content()
    );

    let known = ask(&browser, "anna@example.org").await;
    let unknown = ask(&browser, "nobody@example.org").await;
    assert_eq!((known.leads_to(), unknown.leads_to()), (SENT, SENT));
    assert_eq!(
        (&known.text, known.headers.len()),
        (&unknown.text, unknown.headers.len())
    );
    let names = |answer: &Answer| {
        answer
            .headers
            .keys()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&known), names(&unknown));
    let page = browser.get(SENT).await;
    assert!(
        page.text.contains("If an account has this address"),
        "{}",
        page.content()
    );

    let mut letters = letters(&catcher, 2).await;
    letters.sort_by(|one, other| one.to.cmp(&other.to));
    let [of_anna, of_nobody] = &letters[..] else {
        unreachable!()
    };
    assert_eq!(
        (&*of_anna.to, &*of_anna.from),
        ("Anna@example.org", "archive@example.org")
    );
    assert_eq!(of_anna.subject, "[Depaper] Choose a new password");
    // A visitor could have chosen the name, and the address of somebody else.
    // The page behind the link shows it.
    for (text, is_there) in [("your account in Depaper", true), ("evil", false)] {
        assert_eq!(of_anna.text.contains(text), is_there, "{text}");
    }
    assert!(of_anna.path().starts_with("/accounts/password/reset/key/"));
    assert_eq!(of_nobody.to, "nobody@example.org");
    assert_eq!(
        of_nobody.subject,
        "[Depaper] There is no account with this address"
    );
    assert!(!of_nobody.text.contains("://"));
}

#[tokio::test]
async fn a_setting_stops_the_mail_to_unknown_addresses() {
    let catcher = Catcher::start(Behavior::default()).await;
    let silent = ("PAPERLESS_ACCOUNT_EMAIL_UNKNOWN_ACCOUNTS", "false");
    let server = server_with_mail(&catcher, &[URL, silent]).await;
    user(&server, "anna", "anna@example.org").await;
    let browser = Browser::at(&server, NAME);
    browser.set_cookie("django_language", "de-de");
    for address in ["nobody@example.org", "anna@example.org"] {
        assert_eq!(ask(&browser, address).await.leads_to(), SENT);
    }
    let letters = letters(&catcher, 1).await;
    // The mail has the language of the page.
    assert_eq!(letters[0].subject, "[Depaper] Neues Passwort wählen");
    assert!(
        letters[0]
            .text
            .contains("können Sie diese E-Mail ignorieren")
    );
}

/// A mail server that takes connections and never says anything.
#[tokio::test]
async fn a_dead_mail_server_stops_nobody() {
    let catcher = Catcher::start(Behavior {
        silent_after: Some(0),
        ..Behavior::default()
    })
    .await;
    let server = server_with_mail(&catcher, &[URL]).await;
    let anna = user(&server, "anna", "anna@example.org").await;
    let browser = Browser::at(&server, NAME);
    let start = Instant::now();
    for number in 0..8 {
        let address = format!("anna{number}@example.org");
        assert_eq!(ask(&browser, &address).await.leads_to(), SENT);
    }
    assert_eq!(ask(&browser, "anna@example.org").await.leads_to(), SENT);
    let call = server.request_to(NAME, "GET", "/api/ui_settings/");
    let call = call.header("authorization", format!("Token {}", anna.token));
    call.send().await.ok();
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn a_link_gives_one_new_password() {
    let log = Log::start();
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(&catcher, &[URL]).await;
    let anna = user(&server, "anna", "anna@example.org").await;
    let old = Browser::at(&server, NAME);
    old.sign_in(LOGIN, "anna", &anna.password).await.leads_to();
    old.get("/api/ui_settings/").await.ok();

    let browser = Browser::at(&server, NAME);
    ask(&browser, "anna@example.org").await;
    let letter = letters(&catcher, 1).await.remove(0);
    let link = letter.path();
    let secret = link.rsplit('-').next().unwrap().trim_end_matches('/');
    assert!(secret.len() >= 40);

    // The secret goes from the address bar into a cookie that no script reads.
    let answer = browser.get(link).await;
    let place = format!("/accounts/password/reset/key/{}-set-password/", anna.id);
    assert_eq!(answer.leads_to(), place);
    let cookie = answer.cookie(COOKIE).unwrap();
    for part in [
        "HttpOnly",
        "Path=/accounts/password/reset/key/;",
        "SameSite=Lax",
        "Max-Age=3600",
    ] {
        assert!(cookie.contains(part), "{cookie}");
    }
    let page = browser.get(&place).await;
    // The name has invisible characters around it.
    let lead = "This is the new password for the account \u{2068}anna\u{2069}.";
    assert!(page.text.contains(lead), "{}", page.content());
    assert!(!page.text.contains(secret));
    assert!(page.header("cache-control").contains("no-store"));

    let password = random_password();
    for (passwords, alarm) in [
        (["", ""], "Enter the password in both fields."),
        ([&*password, "other"], "The two passwords are not the same."),
        (["short", "short"], "at least 8 characters"),
        (["12345678", "12345678"], "something else than digits"),
        (["password", "password"], "Many people use this password."),
    ] {
        let answer = choose(&browser, &page, passwords).await;
        assert!(answer.alarm().contains(alarm), "{}", answer.alarm());
        assert!(!answer.text.contains(&password));
    }
    old.get("/api/ui_settings/").await.ok();

    let answer = choose(&browser, &page, [&password, &password]).await;
    assert_eq!(answer.leads_to(), SAVED);
    assert!(browser.cookie(COOKIE).is_none() && browser.cookie("sessionid").is_none());
    let saved = browser.get(SAVED).await;
    assert!(
        saved.text.contains("Your new password is saved"),
        "{}",
        saved.content()
    );
    // All sessions are over, and only the new password works.
    old.get("/api/ui_settings/").await.refused(401);
    assert!(
        browser
            .sign_in(LOGIN, "anna", &anna.password)
            .await
            .alarm()
            .contains("is wrong")
    );
    assert_eq!(
        browser.sign_in(LOGIN, "anna", &password).await.leads_to(),
        "/dashboard"
    );

    // The link worked once.
    let late = Browser::at(&server, NAME);
    assert!(is_over(&late.get(link).await));
    late.set_cookie(
        COOKIE,
        link.trim_end_matches('/').rsplit('/').next().unwrap(),
    );
    assert!(is_over(&late.get(&place).await));
    let token = late.get(LOGIN).await.field("csrfmiddlewaretoken");
    let other = random_password();
    let fields = [
        ("csrfmiddlewaretoken", &*token),
        ("password1", &other),
        ("password2", &other),
    ];
    for path in [link, &place] {
        let call = late.request("POST", path).form(&fields);
        assert!(is_over(&late.send(call).await));
    }
    assert_eq!(
        late.sign_in(LOGIN, "anna", &password).await.leads_to(),
        "/dashboard"
    );

    let has = |text: &str| !log.lines(text).is_empty();
    assert!(has("a user has set a new password"));
    for private in [secret, &password, "anna@example.org"] {
        assert!(!has(private), "{:?}", log.lines(private));
    }
}

#[tokio::test]
async fn a_strange_link_leads_to_a_new_one() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(&catcher, &[URL]).await;
    let anna = user(&server, "anna", "anna@example.org").await;
    let bob = user(&server, "bob", "bob@example.org").await;
    let browser = Browser::at(&server, NAME);
    ask(&browser, "anna@example.org").await;
    let letter = letters(&catcher, 1).await.remove(0);
    let secret = letter.path().rsplit('-').next().unwrap();
    let start = "/accounts/password/reset/key/";
    let strange = [
        format!("{start}1-abcdef/"),
        format!("{start}abc/"),
        format!("{start}{}-{secret}", bob.id),
        format!("{start}{}-set-password/", anna.id),
        format!(
            "{start}{}",
            letter
                .path()
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap()
        ),
        "/accounts/password/reset/other/".into(),
    ];
    for (number, path) in strange.iter().enumerate() {
        assert!(is_over(&browser.get(path).await), "the link {number}");
    }
    // Nobody can give the secret of one account to the page of another one.
    open_link(&browser, letter.path()).await;
    let of_bob = format!("{start}{}-set-password/", bob.id);
    assert!(is_over(&browser.get(&of_bob).await));

    // A form of another server changes nothing.
    let browser = Browser::at(&server, NAME);
    let page = open_link(&browser, letter.path()).await;
    let password = random_password();
    let fields = [
        ("csrfmiddlewaretoken", &*page.field("csrfmiddlewaretoken")),
        ("password1", &password),
        ("password2", &password),
    ];
    let place = format!("{start}{}-set-password/", anna.id);
    let call = browser.request("POST", &place).form(&fields);
    let answer = browser
        .send(call.header("origin", "https://evil.test"))
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    let answer = browser
        .request("POST", &place)
        .form(&fields[1..])
        .send()
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    choose(&browser, &page, [&password, &password])
        .await
        .leads_to();
}

#[tokio::test]
async fn a_new_password_does_not_replace_the_code() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(&catcher, &[URL]).await;
    let anna = user(&server, "anna", "anna@example.org").await;
    let app = App::turn_on(&server.test, anna.id).await;
    let bob = user(&server, "bob", "bob@example.org").await;
    let browser = Browser::at(&server, NAME);

    // Five wrong passwords. Anna has forgotten hers, and so has Bob.
    for name in ["anna", "bob"] {
        for _ in 0..5 {
            browser
                .sign_in(LOGIN, name, &random_password())
                .await
                .alarm();
        }
        let answer = browser.sign_in(LOGIN, name, &random_password()).await;
        assert!(answer.alarm().contains("too many attempts"));
    }
    let password = random_password();
    for (number, user) in [&anna, &bob].into_iter().enumerate() {
        ask(&browser, &format!("{}@example.org", user.name)).await;
        let index = 2 * number;
        let inbox = letters(&catcher, index + 1).await;
        let page = open_link(&browser, inbox[index].path()).await;
        assert_eq!(
            choose(&browser, &page, [&password, &password])
                .await
                .leads_to(),
            SAVED
        );
        let notice = &letters(&catcher, index + 2).await[index + 1];
        assert_eq!(notice.to, format!("{}@example.org", user.name));
        assert!(notice.subject.contains("password"));
    }
    // Bob can go on at once. For Anna, somebody with her mailbox could try one
    // code after the other.
    assert_eq!(
        browser.sign_in(LOGIN, "bob", &password).await.leads_to(),
        "/dashboard"
    );
    let other = Browser::at(&server, NAME);
    let answer = other.sign_in(LOGIN, "anna", &password).await;
    assert!(
        answer.alarm().contains("too many attempts"),
        "{}",
        answer.alarm()
    );

    // The server counts from zero after a restart.
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(&catcher, &[URL]).await;
    let anna = user(&server, "anna", "anna@example.org").await;
    let _ = app;
    let app = App::turn_on(&server.test, anna.id).await;
    let browser = Browser::at(&server, NAME);
    ask(&browser, "anna@example.org").await;
    let letter = letters(&catcher, 1).await.remove(0);
    let page = open_link(&browser, letter.path()).await;
    choose(&browser, &page, [&password, &password])
        .await
        .leads_to();
    let answer = browser.sign_in(LOGIN, "anna", &password).await;
    assert!(answer.leads_to().starts_with(CODE));
    assert!(browser.cookie("sessionid").is_none());
    let form = browser.get(CODE).await;
    let answer = browser.submit_code(&form, &app.code(0)).await;
    assert_eq!(answer.leads_to(), "/dashboard");
}

#[tokio::test]
async fn no_link_leads_to_the_server_of_a_stranger() {
    let forwarded = ("PAPERLESS_USE_X_FORWARD_HOST", "true");
    for (variables, expected) in [
        (vec![URL, forwarded], Some(PUBLIC)),
        (
            vec![("PAPERLESS_ALLOWED_HOSTS", "*,docs.example.org"), forwarded],
            None,
        ),
        (
            vec![("PAPERLESS_ALLOWED_HOSTS", "docs.example.org"), forwarded],
            None,
        ),
        (vec![forwarded], None),
        (vec![], None),
    ] {
        let catcher = Catcher::start(Behavior::default()).await;
        let server = server_with_mail(&catcher, &variables).await;
        user(&server, "anna", "anna@example.org").await;
        for header in ["host", "x-forwarded-host"] {
            let host = if header == "host" { "evil.test" } else { NAME };
            let browser = Browser::at(&server, host);
            let page = browser.request("GET", ASK).header(header, "evil.test");
            let page = browser.send(page).await;
            if page.status != StatusCode::OK {
                // The settings do not allow the name.
                assert_eq!(page.status, StatusCode::BAD_REQUEST);
                continue;
            }
            let token = page.field("csrfmiddlewaretoken");
            let form = [
                ("csrfmiddlewaretoken", &*token),
                ("email", "anna@example.org"),
            ];
            let call = browser.request("POST", ASK).form(&form);
            let answer = browser.send(call.header(header, "evil.test")).await;
            assert_eq!(answer.leads_to(), SENT);
        }
        let Some(expected) = expected else {
            letters(&catcher, 0).await;
            continue;
        };
        // A request with the right name shows that mail works at all.
        ask(&Browser::at(&server, NAME), "anna@example.org").await;
        let letter = letters(&catcher, 1).await.remove(0);
        let start = format!("{expected}/accounts/");
        assert!(letter.text.contains(&start), "{}", letter.text);
    }
}

/// Without PAPERLESS_URL, a name of the settings is good enough.
#[tokio::test]
async fn a_link_can_have_a_name_from_the_settings() {
    let hosts = ("PAPERLESS_ALLOWED_HOSTS", NAME);
    for (protocol, port, expected) in [
        (
            "https",
            "",
            Some("https://docs.example.org/paperless/accounts/"),
        ),
        (
            "http",
            "",
            Some("http://docs.example.org/paperless/accounts/"),
        ),
        // A visitor has written the port.
        ("https", ":8000", None),
    ] {
        let log = Log::start();
        let catcher = Catcher::start(Behavior::default()).await;
        let protocol = ("PAPERLESS_ACCOUNT_DEFAULT_HTTP_PROTOCOL", protocol);
        let base = ("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless");
        let server = server_with_mail(&catcher, &[hosts, protocol, base]).await;
        user(&server, "anna", "anna@example.org").await;
        let browser = Browser::at(&server, &format!("{NAME}{port}"));
        let page = browser.get(ASK).await;
        let answer = browser
            .fill_in(&page, &[("email", "anna@example.org")])
            .await;
        assert_eq!(answer.leads_to(), format!("/paperless{SENT}"));
        let letters = letters(&catcher, usize::from(expected.is_some())).await;
        match expected {
            Some(start) => assert!(letters[0].text.contains(start), "{}", letters[0].text),
            None => assert_eq!(
                log.lines("set PAPERLESS_URL to the public address").len(),
                1
            ),
        }
    }
}

/// A stranger could stop the mail for an address with such requests, and the
/// owner of the address would never hear of it.
#[tokio::test]
async fn a_form_without_a_mail_does_not_count_for_the_address() {
    let catcher = Catcher::start(Behavior::default()).await;
    let hosts = ("PAPERLESS_ALLOWED_HOSTS", NAME);
    let server = server_with_mail(&catcher, &[hosts]).await;
    user(&server, "anna", "anna@example.org").await;
    for host in ["docs.example.org:8000", "localhost"] {
        let stranger = Browser::at(&server, host);
        for _ in 0..4 {
            let answer = ask(&stranger, "anna@example.org").await;
            assert_eq!(answer.leads_to(), SENT, "{host}");
        }
    }
    let browser = Browser::at(&server, NAME);
    let answer = ask(&browser, "anna@example.org").await;
    assert_eq!(answer.leads_to(), SENT);
    letters(&catcher, 1).await;
}

/// Nothing can write while this test holds the lock, so a link for the account
/// cannot come into the database.
#[tokio::test]
async fn the_answer_does_not_wait_for_the_link() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(&catcher, &[URL]).await;
    user(&server, "anna", "anna@example.org").await;
    let browser = Browser::at(&server, NAME);
    let lock = server.test.database.begin().await.unwrap();
    let answer = timeout(PATIENCE, ask(&browser, "anna@example.org")).await;
    assert_eq!(answer.expect("the answer waits").leads_to(), SENT);
    letters(&catcher, 0).await;
    drop(lock);
    letters(&catcher, 1).await;
}

/// The same for the search itself: nothing can even read the accounts.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn the_answer_does_not_wait_for_the_search_on_postgres() {
    let catcher = Catcher::start(Behavior::default()).await;
    let database = TestDatabase::create(System::Postgres).await;
    let server = server_on(database, &catcher, &[URL]).await;
    user(&server, "anna", "anna@example.org").await;
    let browser = Browser::at(&server, NAME);
    let lock = "BEGIN; LOCK TABLE depaper_users IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(60)";
    let owner = "pg_locks WHERE relation = 'depaper_users'::regclass \
                 AND mode = 'AccessExclusiveLock' AND granted \
                 AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";
    let question = async {
        server.wait_for(1, owner).await;
        timeout(PATIENCE, ask(&browser, "anna@example.org")).await
    };
    tokio::select! {
        () = server.test.sql(lock) => panic!("the lock ended too early"),
        answer = question => assert_eq!(answer.expect("the answer waits").leads_to(), SENT),
    }
    letters(&catcher, 0).await;
    let release = "SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
                   WHERE datname = current_database() AND wait_event = 'PgSleep'";
    server.test.sql(release).await;
    letters(&catcher, 1).await;
}

/// A visitor can sign up with the address of somebody else, and take a token.
#[tokio::test]
async fn the_owner_of_the_address_shuts_the_visitor_out() {
    let catcher = Catcher::start(Behavior::default()).await;
    let open = ("PAPERLESS_ACCOUNT_ALLOW_SIGNUPS", "true");
    let server = server_with_mail(&catcher, &[URL, open]).await;
    let visitor = Browser::at(&server, NAME);
    let password = random_password();
    let page = visitor.get("/accounts/signup/").await;
    let fields = [
        ("username", "eve"),
        ("email", "anna@example.org"),
        ("password1", &password),
        ("password2", &password),
    ];
    visitor.fill_in(&page, &fields).await.leads_to();
    letters(&catcher, 1).await;
    let call = server.request_to(NAME, "POST", "/api/token/");
    let call = call.json(&json!({ "username": "eve", "password": password }));
    let token = call.send().await.ok()["token"].clone();
    let with_token = async || {
        let call = server.request_to(NAME, "GET", "/api/tags/");
        let token = format!("Token {}", token.as_str().unwrap());
        call.header("authorization", token).send().await.status
    };
    assert_eq!(with_token().await, StatusCode::OK);
    let token_notice = &letters(&catcher, 2).await[1];
    assert!(token_notice.subject.contains("API token"));

    let anna = Browser::at(&server, NAME);
    ask(&anna, "anna@example.org").await;
    let inbox = letters(&catcher, 3).await;
    let page = open_link(&anna, inbox[2].path()).await;
    let own = random_password();
    choose(&anna, &page, [&own, &own]).await.leads_to();
    let changed = &letters(&catcher, 4).await[3];
    assert_eq!(changed.to, "anna@example.org");
    assert!(changed.subject.contains("password"));
    assert_eq!(with_token().await, StatusCode::UNAUTHORIZED);
    visitor.get("/api/ui_settings/").await.refused(401);
}

#[tokio::test]
async fn an_address_gets_only_a_few_mails() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(&catcher, &[URL]).await;
    user(&server, "anna", "anna@example.org").await;
    let browser = Browser::at(&server, NAME);
    for address in ["anna@example.org", "nobody@example.org"] {
        for _ in 0..3 {
            assert_eq!(ask(&browser, address).await.leads_to(), SENT);
        }
        let answer = ask(&browser, &address.to_uppercase()).await;
        assert!(
            answer.alarm().contains("too many requests"),
            "{}",
            answer.alarm()
        );
    }
    letters(&catcher, 6).await;
    for (address, alarm) in [
        ("", "Enter your mail address."),
        ("anna", "This is not a mail address."),
        (
            "anna@example.org\r\nBcc: eve@example.org",
            "This is not a mail address.",
        ),
        (
            "anna@example.org,eve@example.org",
            "This is not a mail address.",
        ),
    ] {
        assert_eq!(ask(&browser, address).await.alarm(), alarm);
    }
    let last = async || {
        for number in 0..20 {
            let answer = ask(&browser, &format!("a{number}@example.org")).await;
            if answer.status == StatusCode::OK {
                return answer.alarm().contains("too many requests");
            }
        }
        false
    };
    assert!(last().await, "one client has no limit");
}

/// Many servers put the mail for `anna+1` into the mailbox of `anna`. A stranger
/// can neither fill it with such addresses, nor keep Anna from her link.
#[tokio::test]
async fn addresses_with_a_plus_take_nothing_from_the_one_without() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(&catcher, &[URL]).await;
    user(&server, "anna", "anna@example.org").await;
    let browser = Browser::at(&server, NAME);
    for number in 0..6 {
        let address = format!("Anna+{number}@example.org");
        assert_eq!(ask(&browser, &address).await.leads_to(), SENT);
    }
    // The page does not say that the last three mails are missing.
    letters(&catcher, 3).await;
    for count in 4..=6 {
        assert_eq!(ask(&browser, "anna@example.org").await.leads_to(), SENT);
        let letter = letters(&catcher, count).await.pop().unwrap();
        assert_eq!(letter.to, "anna@example.org");
        assert_eq!(letter.subject, "[Depaper] Choose a new password");
    }
    let answer = ask(&browser, "anna@example.org").await;
    assert!(answer.alarm().contains("too many requests"));

    // The plain address does not take anything from the others either.
    for _ in 0..3 {
        assert_eq!(ask(&browser, "bob@example.org").await.leads_to(), SENT);
    }
    assert_eq!(ask(&browser, "bob+1@example.org").await.leads_to(), SENT);
    letters(&catcher, 10).await;
}

#[tokio::test]
async fn without_mail_the_pages_say_whom_to_ask() {
    let database = TestDatabase::create(System::Sqlite).await;
    let mut server = Server::with(database, &[]).await;
    server.user("anna", &[]).await;
    for (variables, reason) in [
        (&[][..], "This server cannot send mail"),
        (
            &[
                ("PAPERLESS_EMAIL_HOST", "127.0.0.1"),
                ("PAPERLESS_DISABLE_REGULAR_LOGIN", "true"),
            ],
            "Signing in with a password is turned off",
        ),
    ] {
        server.restart(variables);
        let browser = Browser::new(&server);
        assert!(!browser.get(LOGIN).await.text.contains(ASK));
        let token = browser.cookie("csrftoken").unwrap();
        let form = [
            ("csrfmiddlewaretoken", &*token),
            ("email", "anna@example.org"),
        ];
        for path in [ASK, SENT, SAVED, "/accounts/password/reset/key/1-abcdef/"] {
            for call in [
                browser.request("GET", path),
                browser.request("POST", path).form(&form),
            ] {
                let page = call.send().await;
                assert_eq!(page.status, StatusCode::OK, "{path}");
                assert!(page.text.contains(reason), "{path}: {}", page.content());
                assert!(!page.text.contains("<form"), "{path}");
            }
        }
    }
}
