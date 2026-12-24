//! The language of the errors of the API, and the cookie that keeps the language
//! of a user for the pages without a user.

mod common;

use common::browser::{Browser, LOGIN};
use common::{Answer, NewDocument, Server, TestDatabase, User};
use depaper_core::Kind;
use depaper_database::System;
use serde_json::{Value, json};

const TAGS: &str = "/api/tags/";
const SETTINGS: &str = "/api/ui_settings/";
const BOTH: [&str; 2] = ["view_uisettings", "add_uisettings"];

/// A German browser that does not know English.
const GERMAN: (&str, &str) = ("accept-language", "de-AT,de;q=0.9");

async fn server_with(variables: &[(&str, &str)]) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    Server::with(database, variables).await
}

async fn server() -> Server {
    server_with(&[]).await
}

async fn german(user: &User<'_>, method: &str, path: &str) -> Answer {
    let call = user.request(method, path).header(GERMAN.0, GERMAN.1);
    call.send().await
}

/// Checks that the answer says which language it has, and what decides that.
fn is_in(answer: &Answer, language: &str) {
    assert_eq!(answer.header("content-language"), language, "{answer:?}");
    let vary = answer.headers.get_all("vary").iter();
    let vary: Vec<_> = vary.map(|names| names.to_str().unwrap()).collect();
    for name in ["Accept-Language", "Cookie", "Origin"] {
        let mut names = vary.iter().flat_map(|names| names.split(", "));
        assert!(names.any(|one| one == name), "{name}: {vary:?}");
    }
    // Fluent puts these around a value for a page. A client of the API would
    // have them in its text.
    assert!(
        !answer.text.contains(['\u{2068}', '\u{2069}']),
        "{answer:?}"
    );
}

fn detail(answer: &Answer, status: u16) -> &str {
    answer.refused(status);
    answer.json["detail"].as_str().unwrap()
}

#[tokio::test]
async fn an_error_of_a_field_is_in_the_language_of_the_browser() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let send = async |path: &str, json: Value, language: Option<&str>| {
        let call = user.request("POST", path).json(&json);
        let call = match language {
            Some(language) => call.header("accept-language", language),
            None => call,
        };
        call.send().await
    };
    for (path, json, field, english, german) in [
        (
            TAGS,
            json!({}),
            "name",
            "This field is required.",
            "Dieses Feld ist erforderlich.",
        ),
        // From the part of the server that knows nothing about HTTP.
        (
            TAGS,
            json!({ "name": "a", "parent": 999 }),
            "parent",
            "There is no tag with the ID 999.",
            "Es gibt kein Schlagwort mit der ID 999.",
        ),
        // A long number stays as it is.
        (
            TAGS,
            json!({ "name": "a", "parent": 9_007_199_254_740_993_i64 }),
            "parent",
            "There is no tag with the ID 9007199254740993.",
            "Es gibt kein Schlagwort mit der ID 9007199254740993.",
        ),
        (
            TAGS,
            json!({ "name": "x".repeat(129) }),
            "name",
            "This text has more than 128 characters.",
            "Dieser Text hat mehr als 128 Zeichen.",
        ),
        (
            "/api/groups/",
            json!({ "name": "a", "permissions": ["fly_tag"] }),
            "permissions",
            "There is no permission \"fly_tag\".",
            "Es gibt kein Recht „fly_tag“.",
        ),
    ] {
        for (language, expected, code) in [
            (None, english, "en"),
            (Some("en-GB, de;q=0.5"), english, "en"),
            (Some("vi"), english, "en"),
            (Some("de-AT"), german, "de"),
        ] {
            let answer = send(path, json.clone(), language).await;
            answer.wrong(&[field]);
            assert_eq!(answer.json[field], json!([expected]), "{language:?}");
            is_in(&answer, code);
        }
    }
}

#[tokio::test]
async fn an_error_deep_in_the_content_keeps_its_place() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let rights = json!({ "view": { "users": [1, "x"] }, "fly": 1 });
    let call = user.request("POST", TAGS).header(GERMAN.0, GERMAN.1);
    let answer = call.json(&json!({ "name": "a", "set_permissions": rights }));
    let answer = answer.send().await;
    answer.wrong(&["set_permissions"]);
    let problems = &answer.json["set_permissions"];
    let expected = "Das muss die ID eines Objekts sein, eine ganze Zahl.";
    assert_eq!(problems["view"]["users"]["1"], json!([expected]));
    assert_eq!(problems["fly"], "Dieses Feld gibt es nicht.");
}

#[tokio::test]
async fn the_errors_of_custom_fields_are_in_the_language_of_the_browser() {
    let server = server().await;
    let admin = server.superuser("anna").await;
    let send = async |method: &str, path: &str, json: Value| {
        let call = admin.request(method, path).header(GERMAN.0, GERMAN.1);
        let answer = call.json(&json).send().await;
        assert_eq!(answer.status, 400, "{answer:?}");
        is_in(&answer, "de");
        answer.json
    };
    let fields = "/api/custom_fields/";
    for (data_type, data, problem) in [
        (
            "monetary",
            json!({ "default_currency": "EURO" }),
            "Die Währung in `default_currency` muss 3 Zeichen haben.",
        ),
        (
            "select",
            json!({ "select_options": [{ "label": " " }] }),
            "Jede Auswahlmöglichkeit braucht einen Text in `label`.",
        ),
    ] {
        let field = json!({ "name": "Test", "data_type": data_type, "extra_data": data });
        let problems = send("POST", fields, field).await;
        assert_eq!(problems, json!({ "error": [problem] }));
    }

    let field = json!({ "name": "Test", "data_type": "date" });
    let field = admin.create(fields, field).await["id"].clone();
    let document = NewDocument::titled("a");
    let document = document.insert(&server.test.database).await;
    let values = json!([{ "field": field, "value": "1.2.24" }, { "field": 99, "value": null }]);
    let path = format!("/api/documents/{document}/");
    let problems = send("PATCH", &path, json!({ "custom_fields": values })).await;
    let date = format!("Das Feld {field} braucht ein Datum in der Form JJJJ-MM-TT.");
    let missing = "Es gibt kein eigenes Feld mit der ID 99.";
    let expected = json!({ "custom_fields": {
        "0": { "non_field_errors": [date] },
        "1": { "field": [missing] },
    } });
    assert_eq!(problems, expected);
}

#[tokio::test]
async fn the_errors_of_tasks_are_in_the_language_of_the_browser() {
    let server = server().await;
    let admin = server.superuser("anna").await;
    let run = "/api/tasks/run/";
    for (task_type, field, problem) in [
        (
            "mail_fetch",
            "error",
            json!("Diese Aufgabe kann niemand von Hand starten."),
        ),
        (
            "train_classifier",
            "error",
            json!("Diese Version von Depaper kann diese Aufgabe noch nicht ausführen."),
        ),
        (
            "nonsense",
            "task_type",
            json!(["Das ist keiner der möglichen Werte."]),
        ),
    ] {
        let call = admin.request("POST", run).header(GERMAN.0, GERMAN.1);
        let answer = call.json(&json!({ "task_type": task_type })).send().await;
        answer.wrong(&[field]);
        is_in(&answer, "de");
        assert_eq!(answer.json[field], problem);
    }
    let answer = german(&admin, "GET", "/api/tasks/summary/?days=x").await;
    answer.wrong(&["days"]);
    assert_eq!(answer.json["days"], "Das muss eine ganze Zahl sein.");

    let bert = server.user("bert", &["view_paperlesstask"]).await;
    let answer = german(&bert, "POST", run).await;
    answer.refused(403);
    let problem = "Nur ein Superuser kann diese Aufgabe starten.";
    assert_eq!(answer.json["detail"], problem);
}

/// The key `error` has one text and no list.
#[tokio::test]
async fn a_list_in_a_sentence_has_its_words_in_one_language() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let bert = server.clerk("bert", Kind::Tag).await;
    for name in ["a", "b"] {
        bert.create(TAGS, json!({ "name": name })).await;
    }
    let document = NewDocument {
        owner: Some(bert.id),
        ..NewDocument::titled("c")
    };
    document.insert(&server.test.database).await;
    let path = format!("/api/users/{}/", bert.id);
    let answer = admin.delete(&path).await;
    answer.wrong(&["error"]);
    let text = answer.json["error"].as_str().unwrap();
    let start = "This user owns objects: document (1), tag (2). Documents in the trash";
    assert!(text.starts_with(start), "{text}");
    let answer = german(&admin, "DELETE", &path).await;
    answer.wrong(&["error"]);
    let text = answer.json["error"].as_str().unwrap();
    let start = "Diesem Benutzer gehören Objekte: Dokumente (1), Schlagwörter (2). ";
    assert!(text.starts_with(start), "{text}");
}

#[tokio::test]
async fn a_detail_is_in_the_language_of_the_browser() {
    let server = server_with(&[("PAPERLESS_TOKEN_THROTTLE_RATE", "1/min")]).await;
    let nobody = server.user("nobody", &[]).await;
    let user = server.superuser("anna").await;
    let open = |method: &str, path: &str| {
        let call = server.request(method, path);
        call.header(GERMAN.0, GERMAN.1)
    };
    let missing = "/api/tags/999/";
    let first = open("POST", "/api/token/").json(&json!({}));
    first.send().await.wrong(&["password", "username"]);
    for (answer, status, expected) in [
        (
            open("GET", TAGS).send().await,
            401,
            "Diese Anfrage braucht Zugangsdaten",
        ),
        (german(&nobody, "GET", TAGS).await, 403, "view_tag"),
        (german(&user, "GET", missing).await, 404, "Nicht gefunden."),
        (
            german(&user, "GET", "/api/nothing/").await,
            404,
            "Nicht gefunden.",
        ),
        (
            german(&user, "PUT", TAGS).await,
            405,
            "Die Methode PUT ist hier nicht möglich.",
        ),
        (
            open("POST", "/api/token/").json(&json!({})).send().await,
            429,
            "Zu viele Anfragen.",
        ),
    ] {
        let text = detail(&answer, status);
        assert!(text.contains(expected), "{text}");
        is_in(&answer, "de");
        assert_eq!(answer.header("content-type"), "application/json");
    }
}

#[tokio::test]
async fn without_a_wish_an_error_is_english() {
    let server = server_with(&[("PAPERLESS_TOKEN_THROTTLE_RATE", "1/min")]).await;
    let nobody = server.user("nobody", &[]).await;
    let user = server.superuser("anna").await;
    let token = async || server.post("/api/token/", &json!({})).send().await;
    token().await.wrong(&["password", "username"]);
    for (answer, status, expected) in [
        (
            server.get(TAGS).send().await,
            401,
            "This request needs a credential, for example an API token.",
        ),
        (
            nobody.get(TAGS).await,
            403,
            "This needs the permission view_tag.",
        ),
        (user.get("/api/tags/999/").await, 404, "Not found."),
        (
            user.send("PUT", TAGS, json!({})).await,
            405,
            "The method PUT is not possible here.",
        ),
    ] {
        assert_eq!(detail(&answer, status), expected);
        is_in(&answer, "en");
    }
    let answer = token().await;
    let text = detail(&answer, 429);
    let start = "Too many requests. Try again in ";
    assert!(
        text.starts_with(start) && text.ends_with(" seconds."),
        "{text}"
    );
    // An answer without a text has no language.
    let list = user.get(TAGS).await;
    list.ok();
    assert_eq!(list.header("content-language"), "");
}

#[tokio::test]
async fn the_cookie_wins_over_the_browser() {
    let server = server_with(&[("PAPERLESS_COOKIE_PREFIX", "a_")]).await;
    for (cookie, accepted, language) in [
        ("a_django_language=de-de", "en", "de"),
        ("a_django_language=en-us", "de", "en"),
        ("a_django_language=xx-yy", "de", "de"),
        ("django_language=de-de", "en", "en"),
    ] {
        let call = server.get(TAGS).header("cookie", cookie);
        let answer = call.header("accept-language", accepted).send().await;
        answer.refused(401);
        is_in(&answer, language);
    }
}

#[tokio::test]
async fn an_answer_without_content_has_the_length_of_the_german_one() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let whole = german(&user, "GET", "/api/tags/999/").await;
    let head = german(&user, "HEAD", "/api/tags/999/").await;
    assert_eq!((head.status.as_u16(), head.text.as_str()), (404, ""));
    let length = whole.text.len().to_string();
    assert_eq!(whole.header("content-length"), length);
    assert_eq!(head.header("content-length"), length);
}

#[tokio::test]
async fn an_unknown_host_name_is_explained_in_the_language_of_the_browser() {
    let variables = [("PAPERLESS_ALLOWED_HOSTS", "depaper.test")];
    let server = server_with(&variables).await;
    for path in [TAGS, LOGIN] {
        for (accepted, expected) in [
            ("de", "Dieser Server hat einen anderen Namen."),
            ("en", "This server has another name."),
        ] {
            let call = server.request_to("other.test", "GET", path);
            let answer = call.header("accept-language", accepted).send().await;
            assert_eq!(answer.status.as_u16(), 400);
            assert!(answer.text.contains(expected), "{}", answer.text);
            is_in(&answer, accepted);
        }
    }
}

#[tokio::test]
async fn a_problem_of_the_search_is_in_the_language_of_the_browser() {
    let server = server().await;
    let user = server.superuser("anna").await;
    for (query, language, expected) in [
        (
            "created:foo",
            "en",
            "created: \"foo\" is not a date. Write for example ",
        ),
        (
            "created:foo",
            "de",
            "created: „foo“ ist kein Datum. Schreiben Sie zum Beispiel ",
        ),
        (
            "created:december 2026",
            "de",
            "created: Setzen Sie mehrere Wörter in Anführungszeichen: created:\"december 2026\".",
        ),
        (
            "created:[november to 2026]",
            "de",
            "created: „november“ braucht ein Jahr, weil am Ende des Bereichs ein Jahr allein \
             steht. Schreiben Sie zum Beispiel [november 2026 to 2026].",
        ),
    ] {
        let query = query.replace(' ', "%20");
        let call = user.request("GET", &format!("/api/documents/?query={query}"));
        let answer = call.header("accept-language", language).send().await;
        answer.wrong(&["query"]);
        let text = answer.json["query"][0].as_str().unwrap();
        assert!(text.starts_with(expected), "{text}");
        is_in(&answer, language);
    }
}

async fn save(user: &User<'_>, settings: Value) -> Answer {
    let json = json!({ "settings": settings });
    user.send("POST", SETTINGS, json).await
}

#[tokio::test]
async fn a_saved_language_is_in_a_cookie() {
    let server = server_with(&[
        ("PAPERLESS_COOKIE_PREFIX", "a_"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless"),
    ])
    .await;
    let user = server.user("anna", &BOTH).await;
    for (stored, code) in [
        ("de-de", "de-de"),
        ("pt-BR", "pt-br"),
        // Another version of the reference can know it.
        ("xx-yy", "xx-yy"),
    ] {
        let answer = save(&user, json!({ "language": stored })).await;
        assert_eq!(answer.ok(), &json!({ "success": true }));
        let cookie = answer.cookie("a_django_language").unwrap();
        let start = format!("a_django_language={code}; Expires=");
        assert!(cookie.starts_with(&start), "{cookie}");
        // The path of the server, and not of the whole host. Scripts read it.
        let end = " GMT; Max-Age=31449600; Path=/paperless; SameSite=Lax";
        assert!(cookie.ends_with(end), "{cookie}");
        let settings = user.get(SETTINGS).await;
        assert_eq!(settings.ok()["settings"]["language"], stored);
    }
}

#[tokio::test]
async fn the_language_of_the_browser_needs_no_cookie() {
    let server = server().await;
    let user = server.user("anna", &BOTH).await;
    let answer = save(&user, json!({ "language": "" })).await;
    answer.ok();
    let cookie = answer.cookie("django_language").unwrap();
    assert!(cookie.starts_with("django_language=;"), "{cookie}");
    assert!(cookie.contains("; Max-Age=0; Path=/;"), "{cookie}");
}

#[tokio::test]
async fn only_a_language_code_gets_into_the_cookie() {
    let server = server().await;
    let user = server.user("anna", &BOTH).await;
    for settings in [
        json!({}),
        json!({ "other": "de-de" }),
        json!({ "language": null }),
        json!({ "language": 5 }),
        json!({ "language": "de-de; Domain=example.org" }),
        json!({ "language": "de\r\nX-Other: 1" }),
        json!({ "language": "dé" }),
        json!({ "language": "x".repeat(36) }),
    ] {
        let answer = save(&user, settings.clone()).await;
        answer.ok();
        assert_eq!(answer.cookies(), [""; 0], "{settings}");
        let stored = &user.get(SETTINGS).await.json["settings"];
        assert_eq!(stored["language"], settings["language"]);
    }
    let longest = "x".repeat(35);
    let answer = save(&user, json!({ "language": longest })).await;
    assert!(answer.cookie("django_language").is_some());
}

/// A second browser, or one where another user was signed in before.
#[tokio::test]
async fn a_browser_without_the_language_of_the_user_gets_it_with_the_preferences() {
    let server = server().await;
    let anna = server.user("anna", &BOTH).await;
    let carl = server.user("carl", &BOTH).await;
    save(&anna, json!({ "language": "de-DE" })).await.ok();
    let browser = Browser::new(&server);
    let error = async || browser.get("/api/nothing/").await;
    browser.sign_in(LOGIN, "anna", &anna.password).await;
    assert_eq!(error().await.header("content-language"), "en");
    let answer = browser.get(SETTINGS).await;
    answer.ok();
    let cookie = answer.cookie("django_language").unwrap();
    assert!(cookie.starts_with("django_language=de-de; "), "{cookie}");
    assert_eq!(error().await.header("content-language"), "de");
    // Once is enough.
    assert_eq!(browser.get(SETTINGS).await.cookies(), [""; 0]);

    // Without a choice of the user, the browser keeps what it has.
    browser.get("/accounts/logout/").await;
    browser.sign_in(LOGIN, "carl", &carl.password).await;
    assert_eq!(browser.get(SETTINGS).await.cookies(), [""; 0]);
    save(&carl, json!({ "language": "" })).await.ok();
    assert_eq!(browser.get(SETTINGS).await.cookies(), [""; 0]);
    save(&carl, json!({ "language": "en-gb" })).await.ok();
    browser.get(SETTINGS).await.ok();
    let cookie = browser.cookie("django_language");
    assert_eq!(cookie.as_deref(), Some("en-gb"));
}

#[tokio::test]
async fn a_program_with_a_token_gets_no_cookie_with_the_preferences() {
    let server = server().await;
    let user = server.user("anna", &BOTH).await;
    save(&user, json!({ "language": "de-de" })).await.ok();
    let answer = user.get(SETTINGS).await;
    answer.ok();
    assert_eq!(answer.cookies(), [""; 0]);
}

#[tokio::test]
async fn a_refused_request_sets_no_cookie() {
    let server = server().await;
    let reader = server.user("reader", &BOTH[..1]).await;
    let answer = save(&reader, json!({ "language": "de-de" })).await;
    answer.refused(403);
    assert_eq!(answer.cookies(), [""; 0]);
    let user = server.user("anna", &BOTH).await;
    let json = json!({ "settings": [{ "language": "de-de" }] });
    let answer = user.send("POST", SETTINGS, json).await;
    answer.wrong(&["settings"]);
    assert_eq!(answer.cookies(), [""; 0]);
}

/// The browser has no wish of its own here.
#[tokio::test]
async fn the_sign_in_page_keeps_the_language_after_the_sign_out() {
    let server = server().await;
    let user = server.user("anna", &BOTH).await;
    let browser = Browser::new(&server);
    browser.sign_in(LOGIN, "anna", &user.password).await;
    let choose = async |language: &str| {
        let token = browser.cookie("csrftoken").unwrap();
        let call = browser.request("POST", SETTINGS);
        let call = call.header("x-csrftoken", token);
        let json = json!({ "settings": { "language": language } });
        browser.send(call.json(&json)).await.ok();
    };
    choose("de-de").await;
    let error = browser.get("/api/nothing/").await;
    error.refused(404);
    assert_eq!(error.header("content-language"), "de");
    let sign_out = async || {
        let answer = browser.get("/accounts/logout/").await;
        browser.get(answer.leads_to()).await
    };
    let page = sign_out().await;
    assert!(
        page.text.contains("<html lang=\"de\""),
        "{}",
        page.content()
    );
    assert!(page.text.contains("Sie sind abgemeldet."));

    browser.sign_in(LOGIN, "anna", &user.password).await;
    choose("").await;
    assert_eq!(browser.cookie("django_language"), None);
    let page = sign_out().await;
    assert_eq!(page.header("content-language"), "en");
    assert!(page.text.contains("You are signed out."));
}
