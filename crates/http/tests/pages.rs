//! The pages that the server writes itself: their languages, their layout and
//! the addresses of #59.

mod common;

use axum::http::StatusCode;
use common::browser::{Browser, CODE, LOGIN};
use common::{Answer, Server, TestDatabase, random_password};
use depaper_database::System;

const SIGN_UP: &str = "/accounts/signup/";

/// All pages that need nothing before them.
const PAGES: [&str; 12] = [
    LOGIN,
    "/api/auth/login/",
    "/accounts/account_inactive/",
    SIGN_UP,
    "/accounts/password/reset/",
    "/accounts/password/reset/done/",
    "/accounts/password/reset/key/2-abc-def/",
    "/accounts/password/reset/key/done/",
    "/accounts/3rdparty/",
    "/accounts/3rdparty/signup/",
    "/accounts/3rdparty/login/cancelled/",
    "/accounts/3rdparty/login/error/",
];

async fn server_with(variables: &[(&str, &str)]) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    Server::with(database, variables).await
}

async fn server() -> Server {
    server_with(&[]).await
}

async fn in_language(server: &Server, path: &str, accepted: &str) -> Answer {
    let call = server.get(path).header("accept-language", accepted);
    call.send().await
}

fn is_in(answer: &Answer, language: &str) -> bool {
    let start = format!(r#"<html lang="{language}" dir="ltr">"#);
    assert_eq!(
        answer.text.contains(&start),
        answer.header("content-language") == language,
        "{}",
        answer.text
    );
    answer.text.contains(&start)
}

#[tokio::test]
async fn the_language_follows_the_browser() {
    let server = server().await;
    for (accepted, expected) in [
        ("", "en"),
        ("de", "de"),
        ("de-AT", "de"),
        ("DE-at", "de"),
        ("de-Latn-DE-1996", "de"),
        ("en-US,en;q=0.9,de;q=0.8", "en"),
        ("de;q=0.8, en-GB;q=0.9", "en"),
        ("en;q=0.1,de;q=0.2", "de"),
        // Two languages without a translation before the German one.
        ("xx, vi-VN;q=0.9, de;q=0.5, en;q=0.4", "de"),
        ("xx", "en"),
        ("deutsch", "en"),
        ("de;q=0", "en"),
        ("de;q=0, en;q=0.5", "en"),
        ("*", "en"),
        ("*;q=0.9, de;q=0.5", "de"),
        ("de;q=NaN", "en"),
        ("de;q=2", "en"),
        (";;;,,=,-,q=1", "en"),
    ] {
        let page = in_language(&server, LOGIN, accepted).await;
        assert!(is_in(&page, expected), "{accepted:?}");
        let vary: Vec<_> = page.headers.get_all("vary").iter().collect();
        for name in ["Accept-Language", "Cookie", "Origin"] {
            let is_there = |value: &&axum::http::HeaderValue| {
                value.to_str().unwrap().split(", ").any(|one| one == name)
            };
            assert!(vary.iter().any(is_there), "{name}: {vary:?}");
        }
    }
    let page = in_language(&server, LOGIN, "de").await;
    assert!(page.text.contains("Benutzername"), "{}", page.content());
    assert!(!page.text.contains("User name"), "{}", page.content());
}

#[tokio::test]
async fn the_chosen_language_wins_over_the_browser() {
    let server = server_with(&[("PAPERLESS_COOKIE_PREFIX", "a_")]).await;
    for (cookie, accepted, expected) in [
        ("a_django_language=de-de", "en", "de"),
        ("a_django_language=en-gb", "de-AT", "en"),
        // An unknown code is like none.
        ("a_django_language=xx-yy", "de", "de"),
        ("a_django_language=", "de", "de"),
        // The cookie of another installation.
        ("django_language=de-de", "en", "en"),
    ] {
        let call = server.get(LOGIN).header("cookie", cookie);
        let page = call.header("accept-language", accepted).send().await;
        assert!(is_in(&page, expected), "{cookie}");
    }
}

#[tokio::test]
async fn a_strange_language_does_no_harm() {
    let server = server().await;
    let markup = r#""><script>alert(1)</script>, de;q=0.5"#;
    let page = in_language(&server, LOGIN, markup).await;
    assert!(is_in(&page, "de"));
    let long = format!("{}de", "x-".repeat(20_000));
    let page = server.get(LOGIN).header("accept-language", &long);
    let page = page.header("cookie", format!("django_language={markup}"));
    let page = page.send().await;
    assert!(is_in(&page, "en"));
    assert!(!page.text.contains("<script>"), "{}", page.content());
    let call = server.get(LOGIN).header("accept-language", b"\xff\xfe, de");
    assert_eq!(call.send().await.status, StatusCode::OK);
}

/// Messages after a form are in the language of the browser too.
#[tokio::test]
async fn an_error_is_in_the_language_of_the_page() {
    let server = server().await;
    server.user("anna", &[]).await;
    let browser = Browser::new(&server);
    browser.set_cookie("django_language", "de-de");
    let answer = browser.sign_in(LOGIN, "anna", &random_password()).await;
    assert!(is_in(&answer, "de"));
    assert!(
        answer.text.contains("Benutzername oder das Passwort"),
        "{}",
        answer.content()
    );
    for _ in 0..5 {
        browser.sign_in(LOGIN, "anna", &random_password()).await;
    }
    let answer = browser.sign_in(LOGIN, "anna", &random_password()).await;
    assert!(answer.text.contains("Minuten"), "{}", answer.content());
}

/// The API has an answer in JSON for the same problem.
#[tokio::test]
async fn a_form_that_nobody_can_read_leads_to_a_page() {
    let server = server().await;
    for (language, lead) in [
        ("en", "The server could not read this form."),
        ("de", "Der Server konnte dieses Formular nicht lesen."),
    ] {
        let form = server
            .request("POST", LOGIN)
            .content("application/json", "{");
        let page = form.header("accept-language", language).send().await;
        assert_eq!(page.status, StatusCode::BAD_REQUEST);
        assert_eq!(page.header("content-type"), "text/html; charset=utf-8");
        assert!(is_in(&page, language), "{}", page.content());
        assert!(page.text.contains(lead), "{}", page.content());
    }
}

#[tokio::test]
async fn every_address_has_a_page_with_a_way_back() {
    let server = server_with(&[("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless")]).await;
    server.user("anna", &[]).await;
    for path in PAGES {
        for language in ["en", "de"] {
            let page = in_language(&server, path, language).await;
            let expected = match path.ends_with("/error/") {
                true => StatusCode::UNAUTHORIZED,
                false => StatusCode::OK,
            };
            assert_eq!(page.status, expected, "{path}");
            assert!(is_in(&page, language), "{path}");
            assert_eq!(page.header("content-type"), "text/html; charset=utf-8");
            assert!(page.header("cache-control").contains("no-store"));
            assert!(
                page.text
                    .contains(r#"<meta name="robots" content="noindex" />"#)
            );
            for tag in ["<main>", "<h1>", "<title>"] {
                assert_eq!(page.text.matches(tag).count(), 1, "{path} {tag}");
            }
            if ![PAGES[0], PAGES[1]].contains(&path) {
                let way = format!(r#"href="/paperless{LOGIN}""#);
                assert!(page.text.contains(&way), "{path}: {}", page.content());
                assert!(!page.text.contains("<form"), "{path}");
            }
            // Nothing that the server cannot do.
            for dead in [
                "/accounts/signup/",
                "/accounts/password/",
                "/accounts/3rdparty/",
            ] {
                assert!(!page.text.contains(dead), "{path}: {}", page.content());
            }
        }
        // The page works without a second request, apart from its pictures.
        let page = server.get(path).send().await;
        assert!(!page.text.contains("<script src"), "{path}");
        assert!(!page.text.contains("rel=\"stylesheet\""), "{path}");
        // Only a field for a password needs a script. No other page may run one.
        let has_password = page.text.contains(r#"type="password""#);
        assert_eq!(page.text.contains("<script nonce="), has_password, "{path}");
        let policy = page.header("content-security-policy");
        assert_eq!(policy.contains("script-src"), has_password, "{path}");

        let head = server.request("HEAD", path).send().await;
        assert_eq!((head.status, &*head.text), (page.status, ""), "{path}");
        let other = server.request("DELETE", path).send().await;
        assert_eq!(other.status, StatusCode::METHOD_NOT_ALLOWED, "{path}");
    }
}

#[tokio::test]
async fn the_logo_replaces_the_name() {
    let title = ("PAPERLESS_APP_TITLE", "Archive \"<1>\"");
    let escaped = "Archive &quot;&lt;1&gt;&quot;";
    let server = server_with(&[title]).await;
    let page = server.get(LOGIN).send().await;
    assert!(
        page.text
            .contains(&format!(r#"<p class="name">{escaped}</p>"#)),
        "{}",
        page.content()
    );
    assert!(!page.text.contains("<img"), "{}", page.content());

    let server = server_with(&[title, ("PAPERLESS_APP_LOGO", "/logo/a.png")]).await;
    let page = server.get(LOGIN).send().await;
    assert!(
        !page.text.contains("<img"),
        "without its file, there is no picture"
    );
    assert!(
        page.text.contains(r#"<p class="name">"#),
        "{}",
        page.content()
    );
    let logos = server.folder.path().join("media/logo");
    std::fs::create_dir(&logos).unwrap();
    std::fs::write(logos.join("a.png"), "a picture").unwrap();
    let page = server.get(LOGIN).send().await;
    let logo = format!(r#"<img class="logo" src="/logo/a.png" alt="{escaped}" />"#);
    assert!(page.text.contains(&logo), "{}", page.content());
    assert!(
        !page.content().contains(r#"class="name""#),
        "{}",
        page.content()
    );
    assert!(page.text.contains(&format!("· {escaped}</title>")));
}

/// The part of the page with one field.
fn field<'a>(page: &'a Answer, name: &str) -> &'a str {
    let start = format!(r#"<input id="{name}""#);
    let (_, rest) = page.text.split_once(&start).unwrap();
    rest.split_once("/>").unwrap().0
}

/// Without a script, the button would do nothing. So only the script takes `hidden` away.
#[tokio::test]
async fn a_typed_password_has_a_button_that_waits_for_the_script() {
    let server = server_with(&[("PAPERLESS_ACCOUNT_ALLOW_SIGNUPS", "true")]).await;
    for (path, language, names) in [
        (LOGIN, "en", &["Show the password"][..]),
        (LOGIN, "de", &["Passwort zeigen"]),
        (
            SIGN_UP,
            "en",
            &["Show the password", "Show the repeated password"],
        ),
    ] {
        let page = in_language(&server, path, language).await;
        let buttons: Vec<_> = page.text.split(r#"<button class="show""#).skip(1).collect();
        assert_eq!(buttons.len(), names.len(), "{path}: {}", page.content());
        for (button, name) in buttons.iter().zip(names) {
            let (button, _) = button.split_once('>').unwrap();
            // It does not send the form.
            assert!(button.contains(r#"type="button""#), "{button}");
            assert!(button.contains(r#"aria-pressed="false""#), "{button}");
            assert!(button.contains(&format!(r#"aria-label="{name}""#)));
            assert!(button.ends_with(" hidden"), "{button}");
        }
        // Shown as a usual text, no browser may send it to a server for the spelling.
        let fields = page.text.matches(r#"type="password""#).count();
        assert_eq!(fields, names.len());
        let name = if path == LOGIN {
            "password"
        } else {
            "password1"
        };
        assert!(field(&page, name).contains(r#"spellcheck="false""#));
    }
}

#[tokio::test]
async fn the_wrong_field_has_a_mark_and_the_focus() {
    let server = server().await;
    server.user("anna", &[]).await;
    let browser = Browser::new(&server);
    let form = browser.get(LOGIN).await;
    assert!(field(&form, "login").contains(r#"autocomplete="username""#));
    assert!(field(&form, "login").contains("autofocus"));
    assert!(field(&form, "password").contains(r#"autocomplete="current-password""#));
    assert!(!form.text.contains("aria-invalid="), "{}", form.content());

    let password = random_password();
    let (both, nothing) = ("Enter your user name and your password.", String::new());
    for (name, given, is_wrong, focus, alarm) in [
        ("anna", &password, [true, true], "password", "is wrong."),
        (
            "anna",
            &nothing,
            [false, true],
            "password",
            "Enter your password.",
        ),
        (
            "",
            &password,
            [true, false],
            "login",
            "Enter your user name.",
        ),
        ("", &nothing, [true, true], "login", both),
    ] {
        let page = browser.submit(&form, name, given).await;
        let (_, text) = page.text.split_once(r#"id="alarm" role="alert">"#).unwrap();
        let (text, _) = text.split_once('<').unwrap();
        assert!(text.ends_with(alarm), "{text}");
        for (field_name, is_wrong) in ["login", "password"].into_iter().zip(is_wrong) {
            let field = field(&page, field_name);
            assert_eq!(
                field.contains(r#"aria-invalid="true""#),
                is_wrong,
                "{field}"
            );
            assert_eq!(field.contains("autofocus"), field_name == focus, "{field}");
            if is_wrong {
                assert!(field.contains(r#"aria-describedby="alarm""#), "{field}");
            }
        }
        assert!(!page.text.contains(&password[..20]));
        // The error is above the form.
        assert!(page.text.find("id=\"alarm\"") < page.text.find("<form"));
    }
}

/// Somebody reads this page, so a problem of the server is no bare line.
#[tokio::test]
async fn a_problem_of_the_server_has_a_page() {
    let server = server().await;
    let browser = Browser::new(&server);
    let form = browser.get(LOGIN).await;
    server
        .test
        .sql("ALTER TABLE depaper_users RENAME TO away")
        .await;
    browser.set_cookie("django_language", "de");
    let answer = browser.submit(&form, "anna", &random_password()).await;
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(is_in(&answer, "de"));
    assert!(answer.content().contains(LOGIN), "{}", answer.text);
    for secret in ["depaper_users", "SQL", "no such table"] {
        assert!(!answer.text.contains(secret), "{}", answer.content());
    }

    let large = browser.request("POST", CODE);
    let large = large.form(&[("code", &"1".repeat(70_000))]).send().await;
    assert_eq!(large.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(large.text.contains("<main>"), "{}", large.text);
}
