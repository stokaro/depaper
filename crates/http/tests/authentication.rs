//! Who a request comes from: the checks of #24.

mod common;

use std::cell::RefCell;
use std::time::Duration;

use axum::http::StatusCode;
use common::{Answer, App, Server, TestDatabase, User, random_password};
use depaper_core::UserInput;
use depaper_database::System;
use futures_util::future::join_all;
use serde_json::json;

const TYPES: &str = "/api/document_types/";
const TOKEN: &str = "/api/token/";
const RIGHTS: [&str; 2] = ["view_documenttype", "add_documenttype"];

async fn server_with(variables: &[(&str, &str)]) -> Server {
    let database = TestDatabase::create(System::Sqlite).await;
    Server::with(database, variables).await
}

async fn server() -> Server {
    // Most tests need more tokens than a client in one minute.
    server_with(&[("PAPERLESS_TOKEN_THROTTLE_RATE", "1000/min")]).await
}

async fn session(server: &Server, user: &User<'_>) -> String {
    let age = Duration::from_secs(60);
    let actor = server.test.actor(user.id).await;
    let session = server.test.archive.start_session(&actor, age).await;
    format!("sessionid={}", session.unwrap().unwrap())
}

fn challenged(answer: &Answer, challenge: &str) {
    answer.refused(401);
    assert_eq!(answer.header("www-authenticate"), challenge);
}

#[tokio::test]
async fn three_credentials_open_the_api() {
    let server = server().await;
    let user = server.user("anna", &RIGHTS).await;
    let session = format!("a=b; {}", session(&server, &user).await);

    user.get(TYPES).await.ok();
    for name in ["anna", " Anna "] {
        server
            .get(TYPES)
            .basic(name, &user.password)
            .send()
            .await
            .ok();
    }
    server
        .get(TYPES)
        .header("cookie", &session)
        .send()
        .await
        .ok();
    let lowercase = format!("token  {}", user.token);
    server
        .get(TYPES)
        .header("authorization", &lowercase)
        .send()
        .await
        .ok();

    challenged(&server.get(TYPES).send().await, "Token");
    challenged(
        &server
            .get(TYPES)
            .header("cookie", "sessionid=x")
            .send()
            .await,
        "Token",
    );
    // The first credential decides, so a valid session does not help.
    let with = async |credential: &str| {
        let request = server.get(TYPES).header("authorization", credential);
        request.header("cookie", &session).send().await
    };
    for wrong in [
        "Token",
        &format!("Token {}", random_password()),
        &format!("Token {}", user.token.to_uppercase()),
    ] {
        challenged(&with(wrong).await, "Token");
    }
    let basic = "Basic realm=\"api\"";
    for wrong in ["Basic", "Basic ???", "Basic YW5uYQ=="] {
        challenged(&with(wrong).await, basic);
    }
    let spaces = format!(" {}", user.password);
    for (name, password) in [
        ("anna", &user.password[1..]),
        ("anna", &spaces),
        ("nobody", &user.password),
    ] {
        challenged(&server.get(TYPES).basic(name, password).send().await, basic);
    }
    // Another scheme is no credential.
    for other in ["Bearer x", "Digest x", ""] {
        with(other).await.ok();
        let request = server.get(TYPES).header("authorization", other);
        challenged(&request.send().await, "Token");
    }
}

#[tokio::test]
async fn a_session_changes_something_only_with_the_csrf_token() {
    let mut server = server().await;
    let (cookies, csrf, password, token);
    {
        let user = server.user("anna", &RIGHTS).await;
        csrf = "x".repeat(32);
        cookies = format!("{}; csrftoken={csrf}", session(&server, &user).await);
        (password, token) = (user.password.clone(), user.token.clone());
    }
    // Every request has a new name, and is refused only for the reason of the
    // test.
    let post = async |server: &Server, headers: &[(&str, &str)]| {
        let name = uuid::Uuid::new_v4().to_string();
        let mut request = server.post(TYPES, &json!({ "name": name }));
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let answer = request.send().await;
        let list = server.get(TYPES).basic("anna", &password).send().await;
        assert_eq!(
            list.names().contains(&name.as_str()),
            answer.status == StatusCode::CREATED
        );
        answer
    };
    let good = [("cookie", cookies.as_str()), ("x-csrftoken", csrf.as_str())];
    assert_eq!(post(&server, &good).await.status, StatusCode::CREATED);
    let own = [&good[..], &[("origin", "http://depaper.test")]].concat();
    assert_eq!(post(&server, &own).await.status, StatusCode::CREATED);

    let no_cookie = cookies.split(';').next().unwrap();
    for headers in [
        &[("cookie", cookies.as_str())][..],
        &[("cookie", cookies.as_str()), ("x-csrftoken", "y")],
        &[("cookie", no_cookie), ("x-csrftoken", &csrf)],
        &[
            ("cookie", &format!("{no_cookie}; csrftoken=")),
            ("x-csrftoken", ""),
        ],
        &[&good[..], &[("origin", "http://evil.test")]].concat(),
        &[&good[..], &[("origin", "https://depaper.test")]].concat(),
        &[&good[..], &[("origin", "null")]].concat(),
    ] {
        let answer = post(&server, headers).await;
        answer.refused(403);
        assert_eq!(answer.header("x-version"), "");
    }
    // Reading needs no CSRF token.
    server
        .get(TYPES)
        .header("cookie", &cookies)
        .send()
        .await
        .ok();
    // The other credentials do not come by themselves from a browser.
    let token = format!("Token {token}");
    let other = [("cookie", cookies.as_str()), ("authorization", &token)];
    assert_eq!(post(&server, &other).await.status, StatusCode::CREATED);

    // The settings can name more origins and other cookies.
    server.restart(&[
        ("PAPERLESS_CSRF_TRUSTED_ORIGINS", "https://docs.example.com"),
        ("PAPERLESS_COOKIE_PREFIX", "a_"),
    ]);
    assert_eq!(post(&server, &good).await.status, StatusCode::UNAUTHORIZED);
    let cookies = cookies
        .replace("sessionid", "a_sessionid")
        .replace("csrftoken", "a_csrftoken");
    let trusted = [
        ("cookie", cookies.as_str()),
        ("x-csrftoken", &csrf),
        ("origin", "https://docs.example.com"),
    ];
    assert_eq!(post(&server, &trusted).await.status, StatusCode::CREATED);
}

#[tokio::test]
async fn an_open_path_refuses_a_wrong_credential() {
    let server = server().await;
    let user = server.user("anna", &[]).await;
    let login = json!({ "username": "anna", "password": user.password });
    let paths = [
        ("GET", "/api/schema/"),
        ("GET", "/api/schema/view/"),
        ("POST", TOKEN),
        ("OPTIONS", TOKEN),
    ];
    for (method, path) in paths {
        let request = || server.request(method, path).json(&login);
        let stranger = request().send().await;
        stranger.ok();
        assert_eq!(stranger.header("x-version"), "", "{path}");

        // Clients read the versions here at the start.
        let token = format!("Token {}", user.token);
        let known = [
            request().header("authorization", &token),
            request().basic("anna", &user.password),
        ];
        for request in known {
            let answer = request.send().await;
            answer.ok();
            assert_eq!(answer.header("x-version"), "3.6.3", "{path}");
            assert_eq!(answer.header("x-api-version"), "10", "{path}");
        }
        let wrong = random_password();
        let token = format!("Token {wrong}");
        let answer = request().header("authorization", &token).send().await;
        challenged(&answer, "Token");
        let answer = request().basic("anna", &wrong).send().await;
        challenged(&answer, "Basic realm=\"api\"");

        // An old cookie or another scheme is no credential.
        for (name, value) in [("cookie", "sessionid=x"), ("authorization", "Bearer x")] {
            request().header(name, value).send().await.ok();
        }
    }
    let answer = user.send("PATCH", TOKEN, json!({})).await;
    answer.refused(405);
    assert_eq!(answer.header("x-version"), "3.6.3");
    // A page of another origin cannot get the token with the session.
    let cookie = session(&server, &user).await;
    let request = server.post(TOKEN, &login).header("cookie", &cookie);
    request.send().await.refused(403);
}

#[tokio::test]
async fn an_app_gets_the_token_of_the_user() {
    let server = server().await;
    let user = server.user("anna", &RIGHTS).await;
    let json = json!({ "username": "Anna", "password": user.password, "code": "123456" });
    let answer = server.post(TOKEN, &json).send().await;
    assert_eq!(answer.ok(), &json!({ "token": user.token }));
    assert_eq!(answer.header("x-version"), "");
    let form = form_urlencoded::Serializer::new(String::new())
        .append_pair("username", "anna")
        .append_pair("password", &user.password)
        .finish();
    let request = server
        .request("POST", TOKEN)
        .content("application/x-www-form-urlencoded", &form);
    assert_eq!(request.send().await.ok()["token"], user.token);

    for (json, fields) in [
        (
            json!({ "username": "anna", "password": random_password() }),
            &["non_field_errors"][..],
        ),
        (
            json!({ "username": "x", "password": user.password }),
            &["non_field_errors"],
        ),
        (json!({ "username": "anna" }), &["password"]),
        (json!({}), &["password", "username"]),
        (
            json!({ "username": "", "password": "" }),
            &["password", "username"],
        ),
    ] {
        server.post(TOKEN, &json).send().await.wrong(fields);
    }
}

#[tokio::test]
async fn a_second_factor_closes_basic_authentication() {
    let server = server().await;
    let user = server.user("anna", &RIGHTS).await;
    let app = App::turn_on(&server.test, user.id).await;
    let answer = server.get(TYPES).basic("anna", &user.password).send().await;
    challenged(&answer, "Basic realm=\"api\"");
    let second_factor = answer.json["detail"].as_str().unwrap();
    assert!(second_factor.contains("second factor"), "{second_factor}");
    // A wrong password does not tell that there is a second factor.
    let wrong = random_password();
    let answer = server.get(TYPES).basic("anna", &wrong).send().await;
    assert!(!answer.text.contains("second factor"));
    user.get(TYPES).await.ok();
    let session = session(&server, &user).await;
    server
        .get(TYPES)
        .header("cookie", &session)
        .send()
        .await
        .ok();

    let token = async |code: Option<&str>| {
        let mut json = json!({ "username": "anna", "password": user.password });
        if let Some(code) = code {
            json["code"] = code.into();
        }
        let call = server.post(TOKEN, &json);
        call.header("accept-language", "de").send().await
    };
    // Clients know these two texts. They have no other sign that they must ask
    // for a code. So the texts are the same in every language.
    for (code, text) in [
        (None, "MFA code is required"),
        (Some("000"), "Invalid MFA code"),
    ] {
        let answer = token(code).await;
        answer.wrong(&["non_field_errors"]);
        assert_eq!(answer.json["non_field_errors"], json!([text]));
    }
    let json = json!({ "username": "anna", "password": random_password() });
    let wrong = server.post(TOKEN, &json).send().await;
    wrong.wrong(&["non_field_errors"]);
    assert!(!wrong.text.contains("MFA"), "{}", wrong.text);
    let code = app.code(0);
    assert_eq!(token(Some(&code)).await.ok()["token"], user.token);
    token(Some(&code)).await.wrong(&["non_field_errors"]);
}

#[tokio::test]
async fn an_inactive_user_has_no_access() {
    let server = server().await;
    server.superuser("other").await;
    let user = server.superuser("anna").await;
    let session = session(&server, &user).await;
    let input = UserInput {
        is_active: Some(false),
        ..Default::default()
    };
    server
        .test
        .change::<depaper_core::User>(user.id, input)
        .await;
    for path in [TYPES, "/api/users/", "/api/groups/1/"] {
        user.get(path).await.refused(401);
        server
            .get(path)
            .basic("anna", &user.password)
            .send()
            .await
            .refused(401);
        server
            .get(path)
            .header("cookie", &session)
            .send()
            .await
            .refused(401);
    }
    let json = json!({ "username": "anna", "password": user.password });
    server
        .post(TOKEN, &json)
        .send()
        .await
        .wrong(&["non_field_errors"]);
}

#[tokio::test]
async fn token_requests_have_a_limit_for_each_address() {
    let mut server = server_with(&[]).await;
    let password = server.user("anna", &[]).await.password;
    let json = json!({ "username": "anna", "password": password });
    for number in 1..=5 {
        // The header does not help without a trusted proxy.
        let forwarded = format!("192.0.2.{number}");
        let request = server
            .post(TOKEN, &json)
            .header("x-forwarded-for", &forwarded);
        request.send().await.ok();
    }
    let answer = server
        .post(TOKEN, &json)
        .header("x-forwarded-for", "192.0.2.6")
        .send()
        .await;
    answer.refused(429);
    let wait: u32 = answer.header("retry-after").parse().unwrap();
    assert!((1..=60).contains(&wait), "{wait}");
    server
        .post(TOKEN, &json)
        .from("192.0.2.7")
        .send()
        .await
        .ok();
    // Other paths have no limit.
    server
        .get(TYPES)
        .basic("anna", &password)
        .send()
        .await
        .refused(403);

    server.restart(&[
        ("PAPERLESS_TOKEN_THROTTLE_RATE", "1/hour"),
        ("PAPERLESS_TRUSTED_PROXIES", "10.0.0.1"),
    ]);
    let send = async |connection: &str, forwarded: &str| {
        let request = server.post(TOKEN, &json).from(connection);
        request
            .header("x-forwarded-for", forwarded)
            .send()
            .await
            .status
    };
    assert_eq!(send("10.0.0.1", "192.0.2.1").await, StatusCode::OK);
    assert_eq!(send("10.0.0.1", "192.0.2.2").await, StatusCode::OK);
    assert_eq!(
        send("10.0.0.1", "1.1.1.1, 192.0.2.2").await,
        StatusCode::TOO_MANY_REQUESTS
    );
    // Not from the proxy.
    assert_eq!(send("10.0.0.2", "192.0.2.3").await, StatusCode::OK);
    assert_eq!(
        send("10.0.0.2", "192.0.2.4").await,
        StatusCode::TOO_MANY_REQUESTS
    );

    // The proxy writes the address into another header.
    server.restart(&[
        ("PAPERLESS_TOKEN_THROTTLE_RATE", "1/hour"),
        ("PAPERLESS_TRUSTED_PROXIES", "10.0.0.1"),
        ("PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER", "X-Real-IP"),
    ]);
    for (connection, header, expected) in [
        ("10.0.0.1", "192.0.2.1", 200),
        ("10.0.0.1", "192.0.2.2", 200),
        ("10.0.0.1", "192.0.2.2", 429),
        // Everybody else can write such a header.
        ("10.0.0.2", "192.0.2.3", 200),
        ("10.0.0.2", "192.0.2.4", 429),
        ("10.0.0.1", "", 200),
        ("10.0.0.1", "", 429),
    ] {
        let request = server.post(TOKEN, &json).from(connection);
        let answer = request.header("x-real-ip", header).send().await;
        assert_eq!(answer.status, expected, "{connection} {header}");
    }

    // No setting names the IP address of a proxy.
    for (name, value) in [
        ("PAPERLESS_ALLAUTH_TRUSTED_PROXY_COUNT", "1"),
        (
            "PAPERLESS_ALLAUTH_TRUSTED_CLIENT_IP_HEADER",
            "X-Forwarded-For",
        ),
        ("PAPERLESS_TRUSTED_PROXIES", "traefik"),
        ("PAPERLESS_TRUSTED_PROXIES", "172.16.0.0/12"),
    ] {
        server.restart(&[("PAPERLESS_TOKEN_THROTTLE_RATE", "1/hour"), (name, value)]);
        let send = async |forwarded: &str| {
            let request = server.post(TOKEN, &json).from("10.0.0.1");
            request
                .header("x-forwarded-for", forwarded)
                .send()
                .await
                .status
        };
        assert_eq!(send("192.0.2.1").await, StatusCode::OK, "{value}");
        let second = send("192.0.2.2").await;
        assert_eq!(second, StatusCode::TOO_MANY_REQUESTS, "{value}");
    }
}

#[tokio::test]
async fn many_wrong_passwords_of_one_client_do_not_stop_the_others() {
    let server = server().await;
    let user = server.user("anna", &RIGHTS).await;
    let answers = RefCell::new(Vec::new());
    // More than the queue holds.
    let processors = std::thread::available_parallelism().unwrap().get();
    let password = random_password();
    let wrong = (0..100 * processors).map(async |_| {
        let request = server.get(TYPES).basic("admin", &password);
        let answer = request.from("192.0.2.1").send().await;
        answers.borrow_mut().push(answer);
    });
    let others = async {
        // Afterward, the wrong ones wait for a check or are refused.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let start = std::time::Instant::now();
        user.get(TYPES).await.ok();
        let time = start.elapsed();
        assert!(time < Duration::from_secs(2), "{time:?}");
        // The second address belongs to a proxy with many users.
        for address in ["192.0.2.2", "192.0.2.1"] {
            let request = server.get(TYPES).basic("anna", &user.password);
            request.from(address).send().await.ok();
        }
    };
    tokio::select! {
        _ = join_all(wrong) => panic!("the flood ends before the right passwords get in"),
        () = others => {}
    }

    let mut refused = 0;
    for answer in answers.into_inner() {
        if answer.status == StatusCode::SERVICE_UNAVAILABLE {
            assert_ne!(answer.header("retry-after"), "");
            refused += 1;
        } else {
            answer.refused(401);
        }
    }
    assert_ne!(refused, 0);
}

/// It costs nothing to send a password and to close the connection.
#[tokio::test]
async fn wrong_passwords_of_clients_that_leave_do_not_stop_the_others() {
    let server = server().await;
    let user = server.user("anna", &RIGHTS).await;
    let password = random_password();
    let json = json!({ "username": "anna", "password": password });
    let wrong = (0..300).map(async |index| {
        let request = match index % 2 {
            0 => server.get(TYPES).basic("admin", &password),
            _ => server.post(TOKEN, &json),
        };
        request.from("192.0.2.1").send().await;
    });
    let leave = tokio::time::sleep(Duration::from_millis(100));
    tokio::select! {
        _ = join_all(wrong) => panic!("the flood ends before the clients leave"),
        () = leave => {}
    }
    let start = std::time::Instant::now();
    user.get(TYPES).await.ok();
    let request = server.get(TYPES).basic("anna", &user.password);
    request.from("192.0.2.1").send().await.ok();
    let time = start.elapsed();
    assert!(time < Duration::from_secs(2), "{time:?}");
}

#[tokio::test]
async fn a_strange_header_is_a_wrong_credential() {
    let server = server().await;
    let user = server.user("anna", &RIGHTS).await;
    let cookie = session(&server, &user).await;
    for (header, challenge) in [
        (&b"Token wr\xf6ng"[..], "Token"),
        (b"Token\twrong", "Token"),
        (b"token", "Token"),
        (b"Basic \xf6", "Basic realm=\"api\""),
        (b"BASIC", "Basic realm=\"api\""),
    ] {
        let request = server.get(TYPES).header("cookie", &cookie);
        let answer = request.header("authorization", header).send().await;
        challenged(&answer, challenge);
    }
    for header in [
        format!("Token\t{}", user.token),
        format!("Token  {}", user.token),
    ] {
        let request = server.get(TYPES).header("authorization", &header);
        request.send().await.ok();
    }
    // Two headers are never right together, in any order.
    let token = format!("Token {}", user.token);
    for (first, second, challenge) in [
        (token.as_str(), "Basic eDp4", "Token"),
        ("Basic eDp4", &token, "Basic realm=\"api\""),
        (&token, &token, "Token"),
        (&token, "", "Token"),
        ("Bearer x", &token, "Token"),
    ] {
        let request = server.get(TYPES).header("authorization", first);
        let answer = request.header("authorization", second).send().await;
        challenged(&answer, challenge);
    }
    // Another scheme is not for Depaper.
    let request = server.get(TYPES).header("cookie", &cookie);
    request
        .header("authorization", b"Bearer \xf6")
        .send()
        .await
        .ok();
}
