//! The live connection as a browser sees it: the checks of #83. Who gets which
//! message is tested in `depaper-core`.

mod common;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use common::{Running, Server, TestDatabase, User, insert, random_password};
use depaper_core::UserInput;
use depaper_database::System;
use depaper_tasks::{Jobs, Limits, Patience};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
use tokio_tungstenite::tungstenite::{Error, Message};
use tokio_tungstenite::{WebSocketStream, client_async};

const PATH: &str = "/ws/status/";
const WORK: [&str; 3] = ["view_document", "change_document", "delete_document"];

/// An open connection.
struct Live(WebSocketStream<TcpStream>);

/// Opens the connection, or returns the status of the refusal.
async fn open(address: SocketAddr, path: &str, headers: &[(&str, &str)]) -> Result<Live, u16> {
    let mut request = format!("ws://{address}{path}")
        .into_client_request()
        .unwrap();
    for (name, value) in headers {
        let name = HeaderName::from_bytes(name.as_bytes()).unwrap();
        let value = HeaderValue::from_str(value).unwrap();
        request.headers_mut().insert(name, value);
    }
    let stream = TcpStream::connect(address).await.unwrap();
    match client_async(request, stream).await {
        Ok((socket, _)) => Ok(Live(socket)),
        Err(Error::Http(answer)) => Err(answer.status().as_u16()),
        Err(error) => panic!("{error}"),
    }
}

impl Live {
    /// The next message for the program. The library answers a ping itself.
    async fn next(&mut self) -> Message {
        loop {
            let next = timeout(Duration::from_secs(40), self.0.next()).await;
            let next = next.expect("the server is silent").unwrap().unwrap();
            if !matches!(next, Message::Ping(_)) {
                return next;
            }
        }
    }

    /// The next message with something in it.
    async fn message(&mut self) -> Value {
        loop {
            let message = self.next().await.into_text().unwrap();
            let message: Value = serde_json::from_str(&message).unwrap();
            if message != json!({ "type": "heartbeat" }) {
                return message;
            }
        }
    }

    /// The code of the end, which must be the next message.
    async fn end(&mut self) -> u16 {
        match self.next().await {
            Message::Close(Some(frame)) => frame.code.into(),
            other => panic!("{other:?}"),
        }
    }
}

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

/// The key of a new session.
async fn session(server: &Server, user: &User<'_>) -> String {
    let actor = server.test.actor(user.id).await;
    let age = Duration::from_secs(3600);
    let session = server.test.archive.start_session(&actor, age).await;
    session.unwrap().unwrap()
}

/// Opens the connection as the page of this server does it.
async fn browser(running: &Running, session: &str) -> Live {
    let (cookie, origin) = (
        format!("sessionid={session}"),
        format!("http://{}", running.address),
    );
    let headers = [("cookie", &*cookie), ("origin", &*origin)];
    let mut live = open(running.address, PATH, &headers).await.ok().unwrap();
    let first = live.next().await.into_text().unwrap();
    assert_eq!(first, r#"{"type":"heartbeat"}"#);
    live
}

#[tokio::test]
async fn only_a_session_opens_the_connection() {
    let server = server().await;
    server.superuser("other").await;
    let user = server.superuser("anna").await;
    let running = server.run(&[]).await;
    let token = format!("Token {}", user.token);
    for headers in [
        vec![],
        vec![("authorization", &*token)],
        vec![("cookie", "sessionid=something")],
        vec![
            ("cookie", "sessionid=something"),
            ("authorization", &*token),
        ],
    ] {
        let refused = open(running.address, PATH, &headers).await.err();
        assert_eq!(refused, Some(403), "{headers:?}");
    }
    let session = session(&server, &user).await;
    browser(&running, &session).await;
    server.test.archive.end_session(&session).await.unwrap();
    let cookie = format!("sessionid={session}");
    let ended = open(running.address, PATH, &[("cookie", &cookie)]).await;
    assert_eq!(ended.err(), Some(403));

    let inactive = UserInput {
        is_active: Some(false),
        ..Default::default()
    };
    let session = self::session(&server, &user).await;
    server
        .test
        .change::<depaper_core::User>(user.id, inactive)
        .await;
    let cookie = format!("sessionid={session}");
    let refused = open(running.address, PATH, &[("cookie", &cookie)]).await;
    assert_eq!(refused.err(), Some(403));
}

#[tokio::test]
async fn a_page_of_another_server_cannot_listen() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let session = session(&server, &user).await;
    let cookie = format!("sessionid={session}");
    let running = server
        .run(&[(
            "PAPERLESS_CSRF_TRUSTED_ORIGINS",
            "https://intranet.example.com",
        )])
        .await;
    let own = format!("http://{}", running.address);
    let port = running.address.port();
    let neighbor = format!("http://127.0.0.1:{}", port.wrapping_add(1));
    for (origin, expected) in [
        (&*own, None),
        ("https://intranet.example.com", None),
        ("http://evil.test", Some(403)),
        (&*neighbor, Some(403)),
        ("null", Some(403)),
        ("", Some(403)),
    ] {
        let headers = [("cookie", &*cookie), ("origin", origin)];
        let refused = open(running.address, PATH, &headers).await.err();
        assert_eq!(refused, expected, "{origin}");
    }
    // Every browser sends the header, so this is a program.
    let program = open(running.address, PATH, &[("cookie", &cookie)]).await;
    assert!(program.is_ok());
}

/// What Traefik and other proxies send for a page with HTTPS.
#[tokio::test]
async fn a_proxy_can_name_the_protocol_of_the_connection() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let cookie = format!("sessionid={}", session(&server, &user).await);
    let header = r#"["HTTP_X_FORWARDED_PROTO", "https"]"#;
    let running = server.run(&[("PAPERLESS_PROXY_SSL_HEADER", header)]).await;
    let own = format!("https://{}", running.address);
    for (protocol, expected) in [
        ("https", None),
        ("wss", None),
        ("http", Some(403)),
        ("ws", Some(403)),
    ] {
        let headers = [
            ("cookie", &*cookie),
            ("origin", &*own),
            ("x-forwarded-proto", protocol),
        ];
        let refused = open(running.address, PATH, &headers).await.err();
        assert_eq!(refused, expected, "{protocol}");
    }
}

#[tokio::test]
async fn a_change_arrives_where_it_may_be_seen() {
    let server = server().await;
    let anna = server.user("anna", &WORK).await;
    let ben = server.user("ben", &WORK).await;
    let document = common::NewDocument {
        owner: Some(anna.id),
        ..Default::default()
    };
    let id = document.insert(&server.test.database).await;
    let running = server.run(&[("PAPERLESS_TIME_ZONE", "Asia/Kolkata")]).await;
    let mut of_anna = browser(&running, &session(&server, &anna).await).await;
    let mut of_ben = browser(&running, &session(&server, &ben).await).await;

    let path = format!("/api/documents/{id}/");
    anna.send("PATCH", &path, json!({ "title": "Private" }))
        .await
        .ok();
    let mut message = of_anna.message().await;
    let modified = message["data"]["modified"].take();
    let modified = modified.as_str().unwrap();
    assert!(modified.ends_with("+05:30"), "{modified}");
    let mut expected = json!({
        "type": "document_updated",
        "data": {
            "document_id": id,
            "modified": null,
            "owner_id": anna.id,
            "users_can_view": [],
            "groups_can_view": [],
        },
    });
    assert_eq!(message, expected);

    let share = json!({ "view": { "users": [ben.id], "groups": [] } });
    anna.send("PATCH", &path, json!({ "set_permissions": share }))
        .await
        .ok();
    // It is the first one for Ben.
    expected["data"]["users_can_view"] = json!([ben.id]);
    for live in [&mut of_anna, &mut of_ben] {
        let mut message = live.message().await;
        message["data"]["modified"] = Value::Null;
        assert_eq!(message, expected);
    }
    assert_eq!(anna.delete(&path).await.status, 204);
    let deleted = json!({ "type": "documents_deleted", "data": { "documents": [id] } });
    assert_eq!(of_anna.message().await, deleted);
    assert_eq!(of_ben.message().await, deleted);
}

/// Its number leads to nothing afterward, as after a deletion.
#[tokio::test]
async fn a_document_that_becomes_a_version_is_gone_for_everybody_who_saw_it() {
    let server = server().await;
    let anna = server.user("anna", &WORK).await;
    let ben = server.user("ben", &WORK).await;
    let document = common::NewDocument {
        owner: Some(anna.id),
        ..Default::default()
    };
    let root = document.insert(&server.test.database).await;
    let scan = document.insert(&server.test.database).await;
    let share = json!({ "view": { "users": [ben.id], "groups": [] } });
    let path = format!("/api/documents/{scan}/");
    anna.send("PATCH", &path, json!({ "set_permissions": share }))
        .await
        .ok();
    let limits = Limits {
        at_once: 1,
        time: Duration::from_secs(60),
        patience: Patience::default(),
    };
    let queue = server.imports.queue(limits, Jobs::default()).await.unwrap();
    let queue = tokio::spawn(queue.run(std::future::pending()));
    let running = server.run(&[]).await;
    let mut of_anna = browser(&running, &session(&server, &anna).await).await;
    let mut of_ben = browser(&running, &session(&server, &ben).await).await;

    let request = json!({ "documents": [root, scan], "root_document_id": root });
    let merge = "/api/documents/merge_as_versions/";
    let answer = anna.send("POST", merge, request).await;
    let task = answer.ok()["task_id"].clone();
    let deleted = json!({ "type": "documents_deleted", "data": { "documents": [scan] } });
    // Ben cannot see the other document, so this is their only message.
    assert_eq!(of_ben.message().await, deleted);
    let mut messages = Vec::new();
    for _ in 0..3 {
        messages.push(of_anna.message().await);
    }
    assert!(messages.contains(&deleted), "{messages:?}");
    let of_type = |name| {
        messages
            .iter()
            .find(|message| message["type"] == name)
            .unwrap()
    };
    assert_eq!(of_type("document_updated")["data"]["document_id"], root);
    let expected = json!({
        "task_id": task,
        "status": "success",
        "operation": "merge_as_versions",
        "error": "",
    });
    assert_eq!(of_type("bulk_operation_status")["data"], expected);
    queue.abort();
}

/// Only a page that asks for its own uploads gets the small task records.
#[tokio::test]
async fn the_upload_panel_gets_only_its_own_imports_with_permission() {
    let server = server().await;
    let user = server.user("anna", &["view_paperlesstask"]).await;
    let other = server.user("bob", &[]).await;
    let admin = server.superuser("clare").await;
    let mut connection = server.test.database.connection().await.unwrap();
    for (id, owner) in [(1_i64, user.id), (2, other.id)] {
        let input = json!({"filename": "letter.pdf", "other": "private"});
        let result = json!({"reason": "unsupported_type", "other": "private"});
        let values = [
            ("id", id.into()),
            ("task_id", format!("file-{id}").into()),
            ("kind", "consume_file".into()),
            ("trigger_source", "api_upload".into()),
            ("status", "failure".into()),
            ("created_at", 1_i64.into()),
            ("input", input.to_string().into()),
            ("result", result.to_string().into()),
            ("owner_id", owner.into()),
            ("attempt", 1.into()),
            ("is_acknowledged", false.into()),
        ];
        insert(&mut connection, "depaper_tasks", values).await;
    }
    let running = server.run(&[]).await;
    let panel = |key: String| async move {
        let cookie = format!("sessionid={key}");
        open(
            running.address,
            "/ws/status/?imports=1",
            &[("cookie", &cookie)],
        )
        .await
        .ok()
        .unwrap()
    };
    let expected = json!({
        "type": "import_tasks",
        "data": [{
            "id": 1, "task_id": "file-1", "status": "failure",
            "input_data": { "filename": "letter.pdf" },
            "result_data": { "reason": "unsupported_type" }
        }]
    });
    let mut live = panel(session(&server, &user).await).await;
    assert_eq!(
        live.next().await.into_text().unwrap().as_str(),
        expected.to_string()
    );
    for (visitor, data) in [(&other, Value::Null), (&admin, json!([]))] {
        let mut empty = panel(session(&server, visitor).await).await;
        let first = empty.next().await.into_text().unwrap();
        assert_eq!(
            first,
            json!({"type": "import_tasks", "data": data}).to_string()
        );
    }
    let event = json!({
        "kind": "import", "task_id": "file-1", "file_name": "letter.pdf",
        "step": "unsupported_type", "document_id": null, "audience": {"owner": user.id, "users": [], "groups": []}
    });
    let values = [
        ("created_at", 1.into()),
        ("event", event.to_string().into()),
    ];
    insert(&mut connection, "depaper_live_events", values).await;
    assert_eq!(live.message().await["type"], "status_update");
    assert_eq!(live.message().await, expected);
    // A previous attempt can be too old for the first page. Its owner
    // can ask for it by ID, but never for another user's task.
    let look = json!({"type": "import_lookup", "data": ["file-1", "file-2"]});
    live.0
        .send(Message::Text(look.to_string().into()))
        .await
        .unwrap();
    let reply = timeout(Duration::from_secs(5), live.message())
        .await
        .unwrap();
    assert_eq!(
        reply,
        json!({"type":"import_lookup", "data":expected["data"]})
    );
}

#[tokio::test]
async fn each_message_has_the_form_that_clients_expect() {
    let server = server().await;
    let user = server.superuser("anna").await;
    let running = server.run(&[]).await;
    let mut live = browser(&running, &session(&server, &user).await).await;
    let mut connection = server.test.database.connection().await.unwrap();
    for (step, progress, status) in [
        ("new_file", 0, "STARTED"),
        ("parsing_document", 20, "WORKING"),
        ("generating_thumbnail", 70, "WORKING"),
        ("parse_date", 90, "WORKING"),
        ("save_document", 95, "WORKING"),
        ("finished", 100, "SUCCESS"),
        ("file_not_found", 100, "FAILED"),
        ("unsupported_type", 100, "FAILED"),
        ("document_already_exists", 100, "FAILED"),
        ("document_already_exists_in_trash", 100, "FAILED"),
        ("asn_already_exists", 100, "FAILED"),
        ("asn_already_exists_in_trash", 100, "FAILED"),
        ("asn_value_out_of_range", 100, "FAILED"),
        ("failed", 100, "FAILED"),
    ] {
        let event = json!({
            "kind": "import",
            "task_id": "0b1c",
            "file_name": "letter.pdf",
            "step": step,
            "document_id": null,
            "audience": { "owner": user.id, "users": [7], "groups": [3, 4] },
        });
        let values = [
            ("created_at", 1.into()),
            ("event", event.to_string().into()),
        ];
        insert(&mut connection, "depaper_live_events", values).await;
        let expected = json!({
            "type": "status_update",
            "data": {
                "filename": "letter.pdf",
                "task_id": "0b1c",
                "current_progress": progress,
                "max_progress": 100,
                "status": status,
                "message": step,
                "document_id": null,
                "owner_id": user.id,
                "users_can_view": [7],
                "groups_can_view": [3, 4],
            },
        });
        assert_eq!(live.message().await, expected);
    }
    for (end, status, error) in [
        (json!("success"), "success", ""),
        (
            json!({ "failure": "One is gone." }),
            "failure",
            "One is gone.",
        ),
    ] {
        let operation = json!({ "task_id": "0b1d", "method": "add_tag", "end": end });
        let event = json!({ "kind": "bulk_operation", "user": user.id, "operation": operation });
        let values = [
            ("created_at", 1.into()),
            ("event", event.to_string().into()),
        ];
        insert(&mut connection, "depaper_live_events", values).await;
        let expected = json!({
            "type": "bulk_operation_status",
            "data": {
                "task_id": "0b1d",
                "status": status,
                "operation": "add_tag",
                "error": error,
            },
        });
        assert_eq!(live.message().await, expected);
    }
}

#[tokio::test]
async fn signing_out_ends_the_connection() {
    let server = server().await;
    let anna = server.superuser("anna").await;
    let running = server.run(&[]).await;
    let first = session(&server, &anna).await;
    let mut signed_out = browser(&running, &first).await;
    let mut other_browser = browser(&running, &session(&server, &anna).await).await;
    let mut new_password = browser(&running, &session(&server, &anna).await).await;

    server.test.archive.end_session(&first).await.unwrap();
    let id = common::NewDocument::default()
        .insert(&server.test.database)
        .await;
    let path = format!("/api/documents/{id}/");
    anna.send("PATCH", &path, json!({ "title": "Other" }))
        .await
        .ok();
    assert_eq!(signed_out.end().await, 1008);
    assert_eq!(other_browser.message().await["type"], "document_updated");
    assert_eq!(new_password.message().await["type"], "document_updated");

    let password = UserInput {
        password: Some(depaper_core::NewPassword::new(random_password())),
        ..Default::default()
    };
    server
        .test
        .change::<depaper_core::User>(anna.id, password)
        .await;
    assert_eq!(other_browser.end().await, 1008);
    assert_eq!(new_password.end().await, 1008);
}

#[tokio::test]
async fn what_the_client_says_has_no_effect() {
    let server = server().await;
    let anna = server.superuser("anna").await;
    let running = server.run(&[]).await;
    let session = session(&server, &anna).await;
    let mut live = browser(&running, &session).await;
    for text in [r#"{"type":"documents_deleted"}"#, "no JSON", ""] {
        live.0.send(Message::text(text)).await.unwrap();
    }
    live.0.send(Message::binary(vec![0; 100])).await.unwrap();
    live.0.send(Message::Ping("a".into())).await.unwrap();
    assert_eq!(live.next().await, Message::Pong("a".into()));
    let id = common::NewDocument::default()
        .insert(&server.test.database)
        .await;
    let path = format!("/api/documents/{id}/");
    anna.send("PATCH", &path, json!({ "title": "Other" }))
        .await
        .ok();
    assert_eq!(live.message().await["type"], "document_updated");

    // A large one is no reason to keep it in the memory.
    let large = Message::binary(vec![0; 1024 * 1024]);
    let _ = live.0.send(large).await;
    let end = async { while let Some(Ok(_)) = live.0.next().await {} };
    timeout(Duration::from_secs(20), end).await.unwrap();
    browser(&running, &session).await;
}

#[tokio::test]
async fn the_connection_works_below_a_base_path() {
    let server = server().await;
    let anna = server.superuser("anna").await;
    let running = server
        .run(&[("PAPERLESS_FORCE_SCRIPT_NAME", "/paperless")])
        .await;
    let cookie = format!("sessionid={}", session(&server, &anna).await);
    // Some proxies remove the base path.
    for path in ["/paperless/ws/status/", PATH] {
        let live = open(running.address, path, &[("cookie", &cookie)]).await;
        assert!(live.is_ok(), "{path}");
        assert_eq!(open(running.address, path, &[]).await.err(), Some(403));
    }
}

#[tokio::test]
async fn one_user_cannot_take_the_connections_of_all() {
    let server = server().await;
    let (anna, bert) = (
        server.superuser("anna").await,
        server.superuser("bert").await,
    );
    let running = server.run(&[("DEPAPER_MAX_CONNECTIONS", "200")]).await;
    let of_anna = session(&server, &anna).await;
    let mut open = Vec::new();
    for _ in 0..50 {
        open.push(browser(&running, &of_anna).await);
    }
    let cookie = format!("sessionid={of_anna}");
    let headers = [("cookie", &*cookie)];
    let refused = self::open(running.address, PATH, &headers).await;
    assert_eq!(refused.err(), Some(503));
    browser(&running, &session(&server, &bert).await).await;
    // A tab that is closed makes room for another one.
    drop(open.pop());
    let has_room = async {
        while self::open(running.address, PATH, &headers).await.is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(Duration::from_secs(5), has_room).await.unwrap();
}

/// This test needs half a minute, like many proxies need twice that time to
/// close a silent connection.
#[tokio::test]
async fn a_sign_of_life_comes_every_30_seconds() {
    let server = server().await;
    let anna = server.superuser("anna").await;
    let running = server.run(&[]).await;
    let mut live = browser(&running, &session(&server, &anna).await).await;
    let start = Instant::now();
    let next = live.next().await.into_text().unwrap();
    assert_eq!(next, r#"{"type":"heartbeat"}"#);
    let time = start.elapsed().as_secs_f32();
    assert!((28.0..33.0).contains(&time), "{time}");
}

#[tokio::test]
async fn the_server_stops_although_browsers_are_connected() {
    let server = server().await;
    let anna = server.superuser("anna").await;
    let running = server.run(&[]).await;
    let session = session(&server, &anna).await;
    let mut live = browser(&running, &session).await;
    // This one never answers.
    let _silent = browser(&running, &session).await;
    let start = Instant::now();
    running.stop.send(()).unwrap();
    assert_eq!(live.end().await, 1001);
    running.end.await.unwrap();
    // The server waits two seconds for the goodbye of the silent one. The limit
    // for its whole end is eight seconds.
    let time = start.elapsed().as_secs_f32();
    assert!((1.9..5.0).contains(&time), "{time}");
}
