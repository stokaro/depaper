//! The server behind a proxy: the checks of #31. `dev/proxies` has the tests
//! with real proxies.

mod common;

use axum::http::StatusCode;
use common::browser::{Browser, LOGIN};
use common::{Answer, Call, Server, TestDatabase};
use depaper_database::System;
use serde_json::json;

const TYPES: &str = "/api/document_types/";
const HTTPS: (&str, &str) = (
    "PAPERLESS_PROXY_SSL_HEADER",
    r#"["HTTP_X_FORWARDED_PROTO", "https"]"#,
);

async fn server_with(variables: &[(&str, &str)]) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    Server::with(database, variables).await
}

async fn status_for(server: &Server, host: &str, path: &str) -> u16 {
    let answer = server.request_to(host, "GET", path).send().await;
    answer.status.as_u16()
}

#[tokio::test]
async fn only_known_hosts_get_an_answer() {
    let server = server_with(&[
        ("PAPERLESS_URL", "https://docs.example.com"),
        ("PAPERLESS_ALLOWED_HOSTS", ".example.org"),
    ])
    .await;
    for path in ["/healthz", "/api/schema/?format=json", LOGIN] {
        for host in [
            "docs.example.com",
            "DOCS.example.com:8443",
            "docs.example.com.",
            "localhost:8000",
            "127.0.0.1",
            "[::1]:8000",
            "example.org",
            "a.b.example.org",
        ] {
            assert_eq!(status_for(&server, host, path).await, 200, "{host} {path}");
        }
        for host in [
            "evil.test",
            "docs.example.com.evil.test",
            "evilexample.org",
            "example.com",
            "127.0.0.2",
            "docs.example.com@evil.test",
            "docs.example.com/",
            "",
        ] {
            assert_eq!(status_for(&server, host, path).await, 400, "{host} {path}");
        }
    }
}

#[tokio::test]
async fn every_host_is_right_without_a_list() {
    let server = server_with(&[]).await;
    assert_eq!(status_for(&server, "anything.test", "/healthz").await, 200);
    assert_eq!(status_for(&server, "not a host", "/healthz").await, 400);
}

#[tokio::test]
async fn a_forwarded_host_is_checked_too() {
    let server = server_with(&[
        ("PAPERLESS_URL", "https://docs.example.com"),
        ("PAPERLESS_USE_X_FORWARD_HOST", "true"),
        ("PAPERLESS_TRUSTED_PROXIES", "10.0.0.1"),
    ])
    .await;
    let get = |from, forwarded: &'static str| {
        let call = server.request_to("localhost", "GET", "/healthz").from(from);
        call.header("x-forwarded-host", forwarded).send()
    };
    // The proxy, and somebody who connects past it.
    for from in ["10.0.0.1", "10.0.0.2"] {
        assert_eq!(get(from, "docs.example.com").await.status, 200);
        assert_eq!(get(from, "evil.test").await.status, 400);
    }
}

#[tokio::test]
async fn links_have_the_protocol_that_the_visitor_used() {
    let server = server_with(&[HTTPS, ("PAPERLESS_TRUSTED_PROXIES", "10.0.0.0/8")]).await;
    let user = server.superuser("anna").await;
    for name in ["a", "b"] {
        user.create(TYPES, json!({ "name": name })).await;
    }
    let path = format!("{TYPES}?page_size=1");
    for (from, protocol, expected) in [
        ("10.1.2.3", Some("https"), "https"),
        ("10.1.2.3", Some("http"), "http"),
        ("10.1.2.3", None, "http"),
        // The list of the proxies is only about the address of the client.
        ("192.0.2.1", Some("https"), "https"),
    ] {
        let mut call = user.request("GET", &path).from(from);
        if let Some(protocol) = protocol {
            call = call.header("x-forwarded-proto", protocol);
        }
        let next = call.send().await.ok()["next"].clone();
        assert_eq!(
            next,
            format!("{expected}://depaper.test{TYPES}?page=2&page_size=1")
        );
    }
}

/// Docker can give a proxy another address, and an old list has the wrong one.
#[tokio::test]
async fn a_list_without_the_proxy_does_not_stop_the_work() {
    let server = server_with(&[
        HTTPS,
        ("PAPERLESS_ALLOWED_HOSTS", "docs.example.com"),
        ("PAPERLESS_TRUSTED_PROXIES", "172.20.0.5"),
        ("PAPERLESS_USE_X_FORWARD_HOST", "true"),
    ])
    .await;
    let user = server.superuser("anna").await;
    let browser = Browser::at(&server, "localhost");
    let from_proxy = |method, path: &str| {
        browser
            .request(method, path)
            .from("172.20.0.9")
            .header("x-forwarded-for", "192.0.2.1")
            .header("x-forwarded-host", "docs.example.com")
            .header("x-forwarded-proto", "https")
            .header("origin", "https://docs.example.com")
    };
    let form = browser.send(from_proxy("GET", LOGIN)).await;
    let token = form.field("csrfmiddlewaretoken");
    let answer = from_proxy("POST", LOGIN).form(&[
        ("csrfmiddlewaretoken", &token),
        ("login", "anna"),
        ("password", &user.password),
    ]);
    assert_eq!(browser.send(answer).await.leads_to(), "/dashboard");
    let token = browser.cookie("csrftoken").unwrap();
    let change = from_proxy("POST", TYPES).header("x-csrftoken", token);
    let answer = change.json(&json!({ "name": "a" })).send().await;
    assert_eq!(answer.status, 201, "{}", answer.text);
}

/// Sends a request that names another address for this server.
async fn forged(call: Call<'_>) -> Answer {
    let call = call.header("x-forwarded-host", "evil.test");
    let call = call.header("x-forwarded-port", "444");
    let answer = call.header("x-forwarded-proto", "https").send().await;
    // No cache on the way can give the answer to somebody else.
    let caching = answer.header("cache-control");
    let is_seen = answer.text.contains("evil.test") || answer.text.contains("https://");
    assert!(!is_seen || caching.contains("no-store"), "{caching}");
    assert!(!caching.contains("public"), "{caching}");
    for name in ["location", "set-cookie", "access-control-allow-origin"] {
        for value in answer.headers.get_all(name) {
            let value = value.to_str().unwrap();
            assert!(!value.contains("evil.test"), "{name}: {value}");
            assert!(!value.contains("; Secure"), "{name}: {value}");
        }
    }
    answer
}

/// Everybody who reaches the server can write the headers of a proxy. What
/// they change is in the answer to the same request, and nowhere else.
#[tokio::test]
async fn a_forged_address_reaches_only_its_sender() {
    let server = server_with(&[
        HTTPS,
        ("PAPERLESS_USE_X_FORWARD_HOST", "true"),
        ("PAPERLESS_USE_X_FORWARD_PORT", "true"),
    ])
    .await;
    let user = server.superuser("anna").await;
    for name in ["a", "b"] {
        let call = user.request("POST", TYPES).json(&json!({ "name": name }));
        assert_eq!(forged(call).await.status, 201);
    }
    let settings = json!({ "settings": { "a": 1 } });
    let call = user.request("POST", "/api/ui_settings/").json(&settings);
    forged(call).await.ok();
    let list = format!("{TYPES}?page_size=1");
    let answer = forged(user.request("GET", &list)).await;
    let next = answer.ok()["next"].as_str().unwrap().to_owned();
    assert!(next.starts_with("https://evil.test:444/"), "{next}");
    // A cookie that the server does not know, so the answer has another one.
    let without_session = |path| server.get(path).header("cookie", "sessionid=x");
    for path in ["/", LOGIN, "/accounts/logout/", TYPES] {
        forged(without_session(path)).await;
    }
    let browser = Browser::new(&server);
    browser.sign_in(LOGIN, "anna", &user.password).await;
    let next = format!("{LOGIN}?next=https://evil.test:444/a");
    let answer = forged(browser.request("GET", &next)).await;
    assert_eq!(answer.leads_to(), "/a");

    for path in [&list, "/api/ui_settings/", LOGIN, "/api/schema/"] {
        let answer = user.get(path).await;
        assert!(!answer.text.contains("evil.test"), "{path} {}", answer.text);
    }
    let next = user.get(&list).await.ok()["next"].clone();
    assert!(next.as_str().unwrap().starts_with("http://depaper.test/"));
}

#[tokio::test]
async fn the_base_path_is_in_every_address() {
    let server = server_with(&[("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless")]).await;
    let user = server.superuser("anna").await;
    for name in ["a", "b"] {
        user.create(TYPES, json!({ "name": name })).await;
    }
    for start in ["", "/paperless"] {
        let path = format!("{start}{TYPES}?page_size=1");
        let next = user.get(&path).await.ok()["next"].clone();
        assert_eq!(
            next,
            "http://depaper.test/paperless/api/document_types/?page=2&page_size=1"
        );
        let answer = server.get(&format!("{start}/documents?a=b")).send().await;
        let login = "/paperless/accounts/login/?next=/paperless/documents%3Fa%3Db";
        assert_eq!(answer.leads_to(), login);

        let browser = Browser::new(&server);
        let page = format!("{start}{LOGIN}");
        let answer = browser.sign_in(&page, "anna", &user.password).await;
        assert_eq!(answer.leads_to(), "/paperless/dashboard");
        let session = answer.cookie("sessionid").unwrap();
        assert!(session.contains("Path=/;"), "{session}");
        let answer = browser.get(&format!("{start}/accounts/logout/")).await;
        let login = "/paperless/accounts/login/?loggedout=1";
        assert_eq!(answer.leads_to(), login);
    }
    assert_eq!(
        server.get("/paperless").send().await.leads_to(),
        "/paperless/"
    );
    // Another path that starts with the same letters.
    let other = server.get("/paperlessx/a").send().await;
    assert_eq!(
        other.leads_to(),
        "/paperless/accounts/login/?next=/paperless/paperlessx/a"
    );
    // The answer is about the path that the client asked for.
    let page = server.get("/paperless/accounts/login/").send().await;
    assert!(page.text.contains(r#"action="/paperless/accounts/login/""#));
}

#[tokio::test]
async fn only_listed_origins_can_read_answers() {
    let server = server_with(&[
        ("PAPERLESS_URL", "https://docs.example.com"),
        ("PAPERLESS_CORS_ALLOWED_HOSTS", "https://app.example.com"),
    ])
    .await;
    let user = server.superuser("anna").await;
    let host = "docs.example.com";
    for (origin, is_listed) in [
        ("https://app.example.com", true),
        ("https://docs.example.com", true),
        ("http://app.example.com", false),
        ("https://evil.test", false),
        ("http://localhost:8000", false),
        ("null", false),
    ] {
        let question = server
            .request_to(host, "OPTIONS", TYPES)
            .header("origin", origin)
            .header("access-control-request-method", "PATCH");
        let answer = server.request_to(host, "GET", TYPES);
        let answer = answer
            .header("origin", origin)
            .header("authorization", format!("Token {}", user.token));
        let (question, answer) = (question.send().await, answer.send().await);
        assert_eq!(question.status, StatusCode::OK);
        answer.ok();
        let expected = if is_listed { origin } else { "" };
        for answer in [&question, &answer] {
            assert_eq!(answer.header("access-control-allow-origin"), expected);
            let credentials = answer.header("access-control-allow-credentials");
            assert_eq!(credentials, if is_listed { "true" } else { "" });
            let mut vary = answer.headers.get_all("vary").iter();
            assert!(vary.any(|name| name == "Origin"), "{:?}", answer.headers);
        }
        let methods = question.header("access-control-allow-methods");
        assert_eq!(methods.contains("PATCH"), is_listed, "{methods}");
        assert_eq!(answer.header("access-control-allow-methods"), "");
    }
}

#[tokio::test]
async fn every_answer_has_the_headers_for_safety() {
    let server = server_with(&[("PAPERLESS_URL", "https://docs.example.com")]).await;
    for (host, path) in [
        ("localhost", "/healthz"),
        ("localhost", LOGIN),
        ("localhost", "/documents"),
        ("localhost", TYPES),
        ("localhost", "/logo/none.png"),
        ("evil.test", "/"),
    ] {
        let answer = server.request_to(host, "GET", path).send().await;
        for (name, value) in [
            ("x-frame-options", "SAMEORIGIN"),
            ("x-content-type-options", "nosniff"),
            ("referrer-policy", "same-origin"),
            ("cross-origin-opener-policy", "same-origin"),
        ] {
            assert_eq!(answer.header(name), value, "{path}");
        }
    }
}

/// A cache on the way must not give the answer for one visitor to the next one.
/// Without the header, some caches store also the answer to a wrong request.
#[tokio::test]
async fn no_cache_stores_an_answer_that_is_not_a_file() {
    let server = server_with(&[
        ("PAPERLESS_URL", "https://docs.example.com"),
        ("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless"),
    ])
    .await;
    for (host, method, path, status) in [
        ("evil.test", "GET", "/icon.svg", 400),
        ("evil.test", "GET", "/", 400),
        ("evil.test", "GET", TYPES, 400),
        ("localhost", "GET", "/assets/none.js", 404),
        ("localhost", "GET", "/logo/none.png", 404),
        ("localhost", "GET", "/api/none/", 404),
        ("localhost", "PUT", LOGIN, 405),
        ("localhost", "GET", "/paperless", 302),
        ("localhost", "GET", "/documents", 302),
        ("localhost", "GET", "/healthz", 200),
        ("localhost", "GET", LOGIN, 200),
        ("localhost", "GET", "/api/schema/?format=json", 200),
    ] {
        let answer = server.request_to(host, method, path).send().await;
        assert_eq!(answer.status, status, "{host} {method} {path}");
        let caching = answer.header("cache-control");
        assert!(caching.contains("no-store"), "{method} {path}: {caching}");
    }
}

async fn attempt(server: &Server, from: &str, forwarded: String) -> u16 {
    let wrong = json!({ "username": "nobody", "password": common::random_password() });
    let call = server.post("/api/token/", &wrong).from(from);
    let answer = call.header("x-forwarded-for", forwarded).send().await;
    answer.status.as_u16()
}

#[tokio::test]
async fn a_visitor_cannot_avoid_the_token_limit() {
    let limit = ("PAPERLESS_TOKEN_THROTTLE_RATE", "2/min");
    let proxy = ("PAPERLESS_TRUSTED_PROXIES", "10.0.0.1");
    // Without a proxy, and with a visitor who does not come through it.
    for variables in [vec![limit], vec![limit, proxy]] {
        let server = server_with(&variables).await;
        for (number, status) in [400, 400, 429, 429].into_iter().enumerate() {
            let forwarded = format!("198.51.100.{number}");
            let answer = attempt(&server, "192.0.2.1", forwarded).await;
            assert_eq!(answer, status, "{variables:?}");
        }
    }
    // The proxy adds the address on the right. The list can have more addresses
    // than there are proxies.
    for list in [
        "10.0.0.1",
        "10.0.0.1,fd00::1",
        "127.0.0.1,172.18.0.1,10.0.0.1",
        "192.168.0.0/16,10.0.0.0/8",
    ] {
        let server = server_with(&[limit, ("PAPERLESS_TRUSTED_PROXIES", list)]).await;
        for (number, status) in [400, 400, 429, 429].into_iter().enumerate() {
            let forwarded = format!("198.51.100.{number}, 192.0.2.1");
            let answer = attempt(&server, "10.0.0.1", forwarded).await;
            assert_eq!(answer, status, "{list}");
        }
        // An honest visitor has an own limit.
        let honest = attempt(&server, "10.0.0.1", "198.51.100.77".into()).await;
        assert_eq!(honest, 400, "{list}");
    }
    // Docker can show the visitors with its gateway, which is in the network of
    // the proxy.
    for list in ["10.0.0.0/8", "127.0.0.1,10.0.0.0/8"] {
        let server = server_with(&[limit, ("PAPERLESS_TRUSTED_PROXIES", list)]).await;
        for (number, status) in [400, 400, 429, 429].into_iter().enumerate() {
            let forwarded = format!("198.51.100.{number}, 10.0.0.254");
            let answer = attempt(&server, "10.0.0.1", forwarded).await;
            assert_eq!(answer, status, "{list}");
        }
    }
}

#[tokio::test]
async fn a_change_needs_a_known_origin() {
    let server = server_with(&[
        HTTPS,
        ("PAPERLESS_TRUSTED_PROXIES", "10.0.0.1"),
        ("PAPERLESS_CSRF_TRUSTED_ORIGINS", "https://portal.test"),
    ])
    .await;
    let user = server.superuser("anna").await;
    let browser = Browser::new(&server);
    browser.sign_in(LOGIN, "anna", &user.password).await;
    let mut number = 0;
    let mut create = |origin: &str, protocol: &str| {
        number += 1;
        let token = browser.cookie("csrftoken").unwrap();
        let call = browser.request("POST", TYPES).from("10.0.0.1");
        call.header("origin", origin)
            .header("x-forwarded-proto", protocol)
            .header("x-csrftoken", token)
            .json(&json!({ "name": number.to_string() }))
            .send()
    };
    for (origin, protocol, status) in [
        ("https://depaper.test", "https", 201),
        ("http://depaper.test", "http", 201),
        ("https://portal.test", "https", 201),
        ("http://depaper.test", "https", 403),
        ("https://evil.test", "https", 403),
        ("null", "https", 403),
    ] {
        let answer = create(origin, protocol).await;
        assert_eq!(answer.status, status, "{origin} {}", answer.text);
    }
}

/// `next` never leads from HTTPS to HTTP.
#[tokio::test]
async fn a_sign_in_over_https_stays_there() {
    let server = server_with(&[
        HTTPS,
        ("PAPERLESS_TRUSTED_PROXIES", "10.0.0.1"),
        ("PAPERLESS_ALLOWED_HOSTS", "depaper.test,other.test"),
    ])
    .await;
    let user = server.user("anna", &[]).await;
    let browser = Browser::new(&server);
    browser.sign_in(LOGIN, "anna", &user.password).await;
    for (next, expected) in [
        ("http://other.test/", "/dashboard"),
        ("http://depaper.test/a", "/dashboard"),
        ("https://other.test/", "https://other.test/"),
        ("https://depaper.test/a", "/a"),
    ] {
        let page = browser.request("GET", &format!("{LOGIN}?next={next}"));
        let page = page.from("10.0.0.1").header("x-forwarded-proto", "https");
        assert_eq!(page.send().await.leads_to(), expected, "{next}");
    }
}
