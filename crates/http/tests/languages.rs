//! The language of the errors of the API.

mod common;

use common::browser::LOGIN;
use common::{Answer, NewDocument, Server, TestDatabase, User};
use depaper_core::Kind;
use depaper_database::System;
use serde_json::{Value, json};

const TAGS: &str = "/api/tags/";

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
    let path = "/api/documents/?query=created:foo";
    for (language, expected) in [
        ("en", "created: \"foo\" is not a date. Write for example "),
        (
            "de",
            "created: „foo“ ist kein Datum. Schreiben Sie zum Beispiel ",
        ),
    ] {
        let call = user.request("GET", path);
        let answer = call.header("accept-language", language).send().await;
        answer.wrong(&["query"]);
        let text = answer.json["query"][0].as_str().unwrap();
        assert!(text.starts_with(expected), "{text}");
        is_in(&answer, language);
    }
}
