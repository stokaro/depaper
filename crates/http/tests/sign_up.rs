//! Signing up with a browser: the first account of an empty archive, the
//! accounts after it, and the confirmation of a mail address (#75).

mod common;
#[path = "common/mailbox.rs"]
mod mailbox;

use axum::http::StatusCode;
use common::browser::{Browser, LOGIN};
use common::{Answer, Server, TestDatabase, random_password};
use depaper_database::System;
use mailbox::{Behavior, Catcher, NAME, PUBLIC, letters, server_with_mail};

const SIGN_UP: &str = "/accounts/signup/";
const OPEN: (&str, &str) = ("PAPERLESS_ACCOUNT_ALLOW_SIGNUPS", "true");
const MANDATORY: (&str, &str) = ("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", "mandatory");

async fn server_with(variables: &[(&str, &str)]) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    Server::with(database, variables).await
}

/// Opens the page and sends its form.
async fn sign_up(browser: &Browser<'_>, name: &str, email: &str, password: &str) -> Answer {
    let page = browser.get(SIGN_UP).await;
    send(browser, &page, name, email, password).await
}

async fn send(
    browser: &Browser<'_>,
    page: &Answer,
    name: &str,
    email: &str,
    password: &str,
) -> Answer {
    let fields = [
        ("username", name),
        ("email", email),
        ("password1", password),
        ("password2", password),
    ];
    browser.fill_in(page, &fields).await
}

/// What the interface knows about the user of a browser.
async fn myself(browser: &Browser<'_>) -> serde_json::Value {
    browser.get("/api/ui_settings/").await.ok()["user"].clone()
}

fn is_closed(page: &Answer) -> bool {
    assert_eq!(page.status, StatusCode::OK);
    let has_form = page.text.contains("<form");
    assert_eq!(
        page.text.contains("Nobody can sign up"),
        !has_form,
        "{}",
        page.content()
    );
    !has_form
}

#[tokio::test]
async fn the_first_visitor_becomes_the_administrator() {
    let server = server_with(&[]).await;
    let first = Browser::new(&server);
    let login = first.get(LOGIN).await;
    assert!(login.text.contains("This archive has no account yet."));
    assert!(!login.text.contains("createsuperuser"));
    assert!(
        login.text.contains(&format!(r#"href="{SIGN_UP}""#)),
        "{}",
        login.content()
    );
    let late = Browser::new(&server);
    let late_page = late.get(SIGN_UP).await;

    let page = first.get(SIGN_UP).await;
    assert!(page.text.contains("<h1>Create the first account</h1>"));
    let password = random_password();
    let answer = send(&first, &page, " root ", "", &password).await;
    assert_eq!(answer.leads_to(), "/dashboard");
    assert!(answer.header("cache-control").contains("no-store"));
    let user = myself(&first).await;
    assert_eq!(
        (&user["username"], &user["is_superuser"]),
        (&"root".into(), &true.into())
    );
    assert_eq!(user["is_staff"], true);

    // The second visitor finds the form closed, and so does one who has opened
    // it before.
    let second = Browser::new(&server);
    assert!(is_closed(&second.get(SIGN_UP).await));
    assert!(!second.get(LOGIN).await.text.contains(SIGN_UP));
    let answer = send(&late, &late_page, "eve", "", &random_password()).await;
    assert!(is_closed(&answer));
    assert!(answer.cookie("sessionid").is_none());
    let count = "/api/users/?page_size=1";
    assert_eq!(first.get(count).await.ok()["count"], 1);

    // The password works for the next sign-in too.
    let again = Browser::new(&server);
    let answer = again.sign_in(LOGIN, "root", &password).await;
    assert_eq!(answer.leads_to(), "/dashboard");
    // Somebody who is signed in needs no account.
    assert_eq!(first.get(SIGN_UP).await.leads_to(), "/dashboard");
}

#[tokio::test]
async fn of_two_first_visitors_one_becomes_the_administrator() {
    let server = server_with(&[]).await;
    let (one, other) = (Browser::new(&server), Browser::new(&server));
    let pages = (one.get(SIGN_UP).await, other.get(SIGN_UP).await);
    let (first, second) = (random_password(), random_password());
    let answers = tokio::join!(
        send(&one, &pages.0, "anna", "", &first),
        send(&other, &pages.1, "eve", "", &second),
    );
    let mut statuses = [answers.0.status.as_u16(), answers.1.status.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 302]);
    let winner = if answers.0.status == StatusCode::FOUND {
        &one
    } else {
        &other
    };
    let users = winner.get("/api/users/").await;
    assert_eq!(users.ok()["count"], 1);
}

#[tokio::test]
async fn a_document_closes_the_form() {
    let server = server_with(&[]).await;
    let document = common::NewDocument::titled("A");
    document.insert(&server.test.database).await;
    let browser = Browser::new(&server);
    assert!(is_closed(&browser.get(SIGN_UP).await));
    let login = browser.get(LOGIN).await;
    assert!(
        !login.text.contains("no account yet"),
        "{}",
        login.content()
    );
}

#[tokio::test]
async fn a_setting_opens_the_form_for_everybody() {
    let groups = ("PAPERLESS_ACCOUNT_DEFAULT_GROUPS", "new,missing");
    let mut server = server_with(&[OPEN, groups]).await;
    let admin = server.superuser("root").await;
    let group = server
        .test
        .group("new", &["view_document", "view_uisettings"])
        .await;
    let browser = Browser::new(&server);
    let page = format!("{LOGIN}?next=/documents");
    let login = browser.get(&page).await;
    let link = format!(r#"<a href="{SIGN_UP}?next=/documents">Sign up</a>"#);
    assert!(login.text.contains(&link), "{}", login.content());

    let page = browser.get(&format!("{SIGN_UP}?next=/documents")).await;
    let answer = send(
        &browser,
        &page,
        "anna",
        "anna@example.org",
        &random_password(),
    )
    .await;
    assert_eq!(answer.leads_to(), "/documents");
    let anna = myself(&browser).await;
    assert_eq!(
        (&anna["is_superuser"], &anna["is_staff"]),
        (&false.into(), &false.into())
    );
    let path = format!("/api/users/{}/", anna["id"]);
    let user = admin.get(&path).await;
    assert_eq!(user.ok()["groups"], serde_json::json!([group]));
    assert_eq!(user.ok()["user_permissions"], serde_json::json!([]));
    assert_eq!(user.ok()["email"], "anna@example.org");
    drop(admin);

    // The session after the form would go around this setting.
    server.restart(&[OPEN, ("PAPERLESS_DISABLE_REGULAR_LOGIN", "true")]);
    assert!(is_closed(&Browser::new(&server).get(SIGN_UP).await));
}

#[tokio::test]
async fn a_wrong_form_says_what_to_change() {
    let server = server_with(&[OPEN]).await;
    server.user("bob", &[]).await;
    let browser = Browser::new(&server);
    let good = random_password();
    let first = sign_up(&Browser::new(&server), "anna", "anna@example.org", &good).await;
    first.leads_to();
    let page = browser.get(SIGN_UP).await;
    for (name, email, passwords, wrong, alarm) in [
        ("", "", [&*good, &good], "username", "Enter your user name."),
        (
            "a b",
            "",
            [&good, &good],
            "username",
            "A name has at most 150 characters",
        ),
        (
            "BOB",
            "",
            [&good, &good],
            "username",
            "Another user has this name.",
        ),
        (
            "carl",
            "carl",
            [&good, &good],
            "email",
            "This is not a mail address.",
        ),
        (
            "carl",
            "ANNA@example.org",
            [&good, &good],
            "email",
            "Another user has this mail address.",
        ),
        (
            "carl",
            "",
            ["", ""],
            "password1",
            "Enter the password in both fields.",
        ),
        (
            "carl",
            "",
            [&good, ""],
            "password2",
            "Enter the password in both fields.",
        ),
        (
            "carl",
            "",
            [&good, "other"],
            "password1",
            "The two passwords are not the same.",
        ),
        (
            "carl",
            "",
            ["short", "short"],
            "password1",
            "at least 8 characters",
        ),
        (
            "carl",
            "",
            ["12345678", "12345678"],
            "password1",
            "something else than digits",
        ),
        (
            "carl",
            "",
            ["password", "password"],
            "password1",
            "Many people use this password.",
        ),
        (
            "carl.smith",
            "",
            ["carl.smith", "carl.smith"],
            "password1",
            "too similar",
        ),
    ] {
        let fields = [
            ("username", name),
            ("email", email),
            ("password1", passwords[0]),
            ("password2", passwords[1]),
        ];
        let answer = browser.fill_in(&page, &fields).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert!(
            answer.alarm().contains(alarm),
            "{} instead of {alarm}",
            answer.alarm()
        );
        let (_, field) = answer
            .text
            .split_once(&format!(r#"<input id="{wrong}""#))
            .unwrap();
        let (field, _) = field.split_once("/>").unwrap();
        assert!(field.contains(r#"aria-invalid="true""#), "{field}");
        // What the user has typed is there, but never a password.
        assert!(
            answer
                .text
                .contains(&format!(r#"name="username" value="{name}""#))
        );
        assert!(!answer.text.contains(&good));
        assert!(answer.cookie("sessionid").is_none());
    }
    let german = browser
        .request("GET", SIGN_UP)
        .header("accept-language", "de");
    let german = german.send().await;
    for text in [
        "Registrieren",
        "Passwort wiederholen",
        "Das Feld kann leer bleiben.",
    ] {
        assert!(german.text.contains(text), "{}", german.content());
    }
}

#[tokio::test]
async fn a_page_of_another_server_creates_no_account() {
    let server = server_with(&[OPEN]).await;
    let password = random_password();
    let fields = [
        ("username", "eve"),
        ("password1", &*password),
        ("password2", &password),
    ];
    let without_token = server.request("POST", SIGN_UP).form(&fields).send().await;
    assert_eq!(without_token.status, StatusCode::FORBIDDEN);
    let browser = Browser::new(&server);
    let token = browser.get(SIGN_UP).await.field("csrfmiddlewaretoken");
    let fields = [&fields[..], &[("csrfmiddlewaretoken", &token)]].concat();
    let call = browser.request("POST", SIGN_UP).form(&fields);
    let foreign = browser
        .send(call.header("origin", "https://evil.test"))
        .await;
    assert_eq!(foreign.status, StatusCode::FORBIDDEN);
    assert!(foreign.cookie("sessionid").is_none());
    assert!(server.test.archive.is_new().await.unwrap());
}

#[tokio::test]
async fn one_client_cannot_try_names_without_an_end() {
    let server = server_with(&[OPEN]).await;
    server.user("bob", &[]).await;
    let browser = Browser::new(&server);
    let page = browser.get(SIGN_UP).await;
    let password = random_password();
    for _ in 0..20 {
        let answer = send(&browser, &page, "bob", "", &password).await;
        assert!(answer.alarm().contains("Another user has this name."));
    }
    let answer = send(&browser, &page, "bob", "", &password).await;
    assert!(
        answer.alarm().contains("too many requests"),
        "{}",
        answer.alarm()
    );
    // Another client is not affected.
    let page = browser.get(SIGN_UP).await;
    let fields = [
        ("csrfmiddlewaretoken", &*page.field("csrfmiddlewaretoken")),
        ("username", "carl"),
        ("password1", &password),
        ("password2", &password),
    ];
    let other = browser
        .request("POST", SIGN_UP)
        .form(&fields)
        .from("10.1.1.1");
    other.send().await.leads_to();
}

#[tokio::test]
async fn a_new_user_can_confirm_the_address() {
    let catcher = Catcher::start(Behavior::default()).await;
    let title = ("PAPERLESS_APP_TITLE", "Our archive");
    let server = server_with_mail(&catcher, &[("PAPERLESS_URL", PUBLIC), title]).await;
    let browser = Browser::at(&server, NAME);
    let password = random_password();
    // The user can work without it.
    let answer = sign_up(&browser, "www.evil.test", "Anna@example.org", &password).await;
    assert_eq!(answer.leads_to(), "/dashboard");
    let letter = letters(&catcher, 1).await.remove(0);
    assert_eq!(
        (&*letter.to, &*letter.from),
        ("Anna@example.org", "archive@example.org")
    );
    assert_eq!(letter.subject, "[Our archive] Confirm your mail address");
    // A stranger can get this mail, so it has no text of the visitor.
    assert!(!letter.text.contains("evil"), "{}", letter.text);

    let path = letter.path();
    let reader = Browser::at(&server, NAME);
    let page = reader.get(path).await;
    assert!(page.text.contains("Anna@example.org"), "{}", page.content());
    assert_eq!(reader.get(path).await.status, StatusCode::OK);
    let answer = reader.fill_in(&page, &[]).await;
    assert_eq!(answer.leads_to(), "/accounts/login/?address_confirmed=1");
    let login = reader.get(answer.leads_to()).await;
    assert!(
        login.text.contains("Your mail address is confirmed."),
        "{}",
        login.content()
    );

    let again = reader.fill_in(&page, &[]).await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    for old in [path, "/accounts/confirm-email/abc/"] {
        let page = reader.get(old).await;
        assert_eq!(page.status, StatusCode::OK);
        assert!(
            page.text.contains("This link does not work"),
            "{}",
            page.content()
        );
        assert!(!page.text.contains("<form"));
    }
    assert_eq!(
        reader.get("/accounts/confirm-email/").await.leads_to(),
        LOGIN
    );
}

#[tokio::test]
async fn a_setting_asks_for_the_confirmation_first() {
    let catcher = Catcher::start(Behavior::default()).await;
    let server = server_with_mail(&catcher, &[("PAPERLESS_URL", PUBLIC), OPEN, MANDATORY]).await;
    let admin = server.superuser("root").await;
    let browser = Browser::at(&server, NAME);
    let password = random_password();
    let answer = sign_up(&browser, "anna", "", &password).await;
    assert_eq!(answer.alarm(), "Enter your mail address.");
    let answer = sign_up(&browser, "anna", "anna@example.org", &password).await;
    assert!(
        answer.text.contains("<h1>Confirm your mail address</h1>"),
        "{}",
        answer.content()
    );
    assert!(answer.cookie("sessionid").is_none());
    letters(&catcher, 1).await;

    // The right password brings another link, and no session.
    let answer = browser.sign_in(LOGIN, "anna", &password).await;
    assert!(
        answer.text.contains("<h1>Confirm your mail address</h1>"),
        "{}",
        answer.content()
    );
    assert!(answer.cookie("sessionid").is_none());
    let call = server.request_to(NAME, "GET", "/api/documents/");
    call.basic("anna", &password).send().await.refused(401);
    let call = server.request_to(NAME, "POST", "/api/token/");
    let call = call.json(&serde_json::json!({ "username": "anna", "password": password }));
    assert_eq!(call.send().await.status, StatusCode::BAD_REQUEST);
    let letters = letters(&catcher, 2).await;
    // A wrong one tells nothing.
    let answer = browser.sign_in(LOGIN, "anna", &random_password()).await;
    assert!(answer.alarm().contains("is wrong"));

    let page = browser.get(letters[1].path()).await;
    browser.fill_in(&page, &[]).await.leads_to();
    let answer = browser.sign_in(LOGIN, "anna", &password).await;
    assert_eq!(answer.leads_to(), "/dashboard");
    // The account of an administrator needs nothing.
    let answer = Browser::at(&server, NAME)
        .sign_in(LOGIN, "root", &admin.password)
        .await;
    assert_eq!(answer.leads_to(), "/dashboard");
}

#[tokio::test]
async fn no_mail_leaves_without_a_reason() {
    let catcher = Catcher::start(Behavior::default()).await;
    let none = ("PAPERLESS_ACCOUNT_EMAIL_VERIFICATION", "none");
    let server = server_with_mail(&catcher, &[("PAPERLESS_URL", PUBLIC), OPEN, none]).await;
    let browser = Browser::at(&server, NAME);
    sign_up(&browser, "anna", "anna@example.org", &random_password())
        .await
        .leads_to();
    // Without a server for mail, nobody has to confirm anything.
    let server = server_with(&[OPEN, MANDATORY]).await;
    let browser = Browser::new(&server);
    let answer = sign_up(&browser, "anna", "anna@example.org", &random_password()).await;
    assert_eq!(answer.leads_to(), "/dashboard");
    letters(&catcher, 0).await;
}
