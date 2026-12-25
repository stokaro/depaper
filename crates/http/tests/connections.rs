//! Many connections from one address, as another user sees it. The limits of
//! time are tested in the crate itself.

// Only Linux has more than one local address without a preparation.
#![cfg(target_os = "linux")]

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use common::{NewDocument, NewFile, Server, TestDatabase};
use depaper_database::System;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpSocket, TcpStream};
use tokio::time::{sleep, timeout};

/// Connects from one of the local addresses.
async fn connect(from: &str, to: SocketAddr) -> TcpStream {
    let socket = TcpSocket::new_v4().unwrap();
    socket.bind(format!("{from}:0").parse().unwrap()).unwrap();
    socket.connect(to).await.unwrap()
}

/// Sends a request on a connection of its own and returns the whole answer.
async fn ask(from: &str, to: SocketAddr, request: &str, content: &str) -> String {
    let mut stream = connect(from, to).await;
    let length = content.len();
    let request = format!(
        "{request}host: a\r\nconnection: close\r\ncontent-length: {length}\r\n\r\n{content}"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    let read = stream.read_to_string(&mut answer);
    timeout(Duration::from_secs(20), read)
        .await
        .unwrap()
        .unwrap();
    answer
}

/// How many of them the server leaves open. It closes the others a moment after
/// it has taken a new one, so this waits until at most `most` are left.
async fn count_open(streams: &mut [TcpStream], most: usize) -> usize {
    for _ in 0..100 {
        let mut count = 0;
        for stream in &mut *streams {
            let read = timeout(Duration::from_millis(1), stream.read(&mut [0])).await;
            count += usize::from(read.is_err());
        }
        if count <= most {
            return count;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("the server leaves more than {most} connections open");
}

#[tokio::test]
async fn a_crowd_at_one_address_does_not_stop_others() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.superuser("anna").await;
    let limits = [
        ("DEPAPER_MAX_CONNECTIONS", "30"),
        ("DEPAPER_MAX_CONNECTIONS_PER_ADDRESS", "20"),
    ];
    let running = server.run(&limits).await;
    let mut crowd = Vec::new();
    for _ in 0..100 {
        // Half of a head, so each one waits for the rest.
        let mut stream = connect("127.0.0.1", running.address).await;
        stream.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
        crowd.push(stream);
    }
    assert_eq!(count_open(&mut crowd, 20).await, 20);

    let token = format!("authorization: Token {}\r\n", user.token);
    let health = "GET /healthz HTTP/1.1\r\n";
    let list = format!("GET /api/documents/ HTTP/1.1\r\n{token}");
    let sign_in = "POST /api/token/ HTTP/1.1\r\ncontent-type: application/json\r\n";
    let name = serde_json::json!({ "username": user.name, "password": user.password });
    let tag = format!("POST /api/tags/ HTTP/1.1\r\n{token}content-type: application/json\r\n");
    for (request, content) in [
        (health, ""),
        (&list, ""),
        (sign_in, &name.to_string()),
        (&tag, r#"{"name": "Rent"}"#),
    ] {
        let answer = ask("127.0.0.2", running.address, request, content).await;
        assert!(answer.starts_with("HTTP/1.1 20"), "{request}: {answer}");
    }
    // The first address can still use the server too: its silent connections go.
    let answer = ask("127.0.0.1", running.address, health, "").await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    count_open(&mut crowd, 19).await;
}

/// Each one sends the start of a content, and never the rest.
async fn push(crowd: &mut Vec<TcpStream>, to: SocketAddr, path: &str, kind: &str) {
    let request = format!(
        "POST {path} HTTP/1.1\r\nhost: a\r\ncontent-type: {kind}\r\ncontent-length: 1000\r\n\r\na"
    );
    for _ in 0..10 {
        for from in ["127.0.0.1", "127.0.0.3"] {
            let mut stream = connect(from, to).await;
            stream.write_all(request.as_bytes()).await.unwrap();
            crowd.push(stream);
        }
    }
}

#[tokio::test]
async fn contents_that_never_come_do_not_fill_the_server() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.superuser("anna").await;
    let limits = [
        ("DEPAPER_MAX_CONNECTIONS", "20"),
        ("DEPAPER_MAX_CONNECTIONS_PER_ADDRESS", "10"),
    ];
    let running = server.run(&limits).await;
    // An upload is on its way, and its user may send it. It comes from an address
    // of the crowd, and the oldest one there loses its connection first. The
    // form has no file, because only the tests of `apps/depaper` can store one.
    let mut upload = connect("127.0.0.1", running.address).await;
    let parts =
        "--x\r\ncontent-disposition: form-data; name=\"title\"\r\n\r\nThe rent\r\n--x--\r\n";
    let (first, last) = parts.split_at(60);
    let head = format!(
        "POST /api/documents/post_document/ HTTP/1.1\r\nhost: a\r\nconnection: close\r\n\
         authorization: Token {}\r\ncontent-type: multipart/form-data; boundary=x\r\n\
         content-length: {}\r\n\r\n",
        user.token,
        parts.len()
    );
    upload.write_all(head.as_bytes()).await.unwrap();
    upload.write_all(first.as_bytes()).await.unwrap();
    // The server must see the start before the crowd comes.
    sleep(Duration::from_secs(1)).await;

    let form = "application/x-www-form-urlencoded";
    let mut crowd = Vec::new();
    for (path, kind) in [
        ("/accounts/login/", form),
        ("/api/token/", "application/json"),
        (
            "/api/documents/post_document/",
            "multipart/form-data; boundary=x",
        ),
    ] {
        push(&mut crowd, running.address, path, kind).await;
        let start = std::time::Instant::now();
        for _ in 0..5 {
            let health = "GET /healthz HTTP/1.1\r\n";
            let answer = ask("127.0.0.2", running.address, health, "").await;
            assert!(answer.starts_with("HTTP/1.1 200"), "{path}: {answer}");
        }
        let time = start.elapsed();
        assert!(time < Duration::from_secs(10), "{path}: {time:?}");
    }

    // The server has to read all of it for this answer.
    upload.write_all(last.as_bytes()).await.unwrap();
    let mut answer = String::new();
    upload.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 400"), "{answer}");
    assert!(answer.contains(r#"{"document":["#), "{answer}");
}

/// How many bytes the system holds for a client that does not take them.
fn waiting_bytes(server: SocketAddr, client: SocketAddr) -> u64 {
    let table = std::fs::read_to_string("/proc/self/net/tcp").unwrap();
    let ends = [server, client].map(|end| format!(":{:04X}", end.port()));
    let mut lines = table
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>());
    let line = lines.find(|line| line[1].ends_with(&ends[0]) && line[2].ends_with(&ends[1]));
    let line = line.expect("the connection is open");
    let (waiting, _) = line[4].split_once(':').unwrap();
    u64::from_str_radix(waiting, 16).unwrap()
}

/// Asks for a long answer and takes only a little of it.
async fn ask_and_wait(from: &str, to: SocketAddr, path: &str, head: &str) -> TcpStream {
    let socket = TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(4096).unwrap();
    socket.bind(format!("{from}:0").parse().unwrap()).unwrap();
    let mut stream = socket.connect(to).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nhost: a\r\nconnection: close\r\n{head}\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    stream
}

#[tokio::test]
async fn long_answers_stay_only_for_users() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.superuser("anna").await;
    let letter = "a".repeat(6_000_000);
    let document = NewDocument {
        file: NewFile {
            text: letter.clone(),
            ..Default::default()
        },
        ..Default::default()
    };
    let document = document.insert(&server.test.database).await;
    let limits = [
        ("DEPAPER_MAX_CONNECTIONS", "20"),
        ("DEPAPER_MAX_CONNECTIONS_PER_ADDRESS", "10"),
    ];
    let running = server.run(&limits).await;
    let to = running.address;
    let path = format!("/api/documents/{document}/");
    let token = format!("authorization: Token {}\r\n", user.token);
    let mut download = ask_and_wait("127.0.0.1", to, &path, &token).await;
    let mut start = [0; 12];
    download.read_exact(&mut start).await.unwrap();
    assert_eq!(&start, b"HTTP/1.1 200");
    sleep(Duration::from_secs(1)).await;
    // So the server knows how much of the answer is still on its way.
    let waiting = waiting_bytes(to, download.local_addr().unwrap());
    assert!((1..1_000_000).contains(&waiting), "{waiting} bytes");

    // Nobody has to sign in for the description of the API.
    let mut crowd = Vec::new();
    for _ in 0..10 {
        for from in ["127.0.0.1", "127.0.0.3"] {
            crowd.push(ask_and_wait(from, to, "/api/schema/?format=json", "").await);
        }
    }
    for _ in 0..5 {
        let answer = ask("127.0.0.2", to, "GET /healthz HTTP/1.1\r\n", "").await;
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    }
    let mut rest = String::new();
    download.read_to_string(&mut rest).await.unwrap();
    assert!(rest.contains(&letter), "only {} bytes", rest.len());
}

/// The start of a form for the sign-in, and the rest of it.
fn sign_in_form(visitor: &str) -> (String, &'static str) {
    let head = format!(
        "POST /accounts/login/ HTTP/1.1\r\nhost: a\r\nconnection: close\r\n\
         x-forwarded-for: {visitor}\r\ncontent-type: application/x-www-form-urlencoded\r\n\
         content-length: 23\r\n\r\nlogin="
    );
    (head, "nobody&password=a")
}

#[tokio::test]
async fn the_visitors_of_a_proxy_do_not_share_one_limit() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let proxy = "127.0.0.4";
    let limits = [
        ("DEPAPER_MAX_CONNECTIONS", "20"),
        ("DEPAPER_MAX_CONNECTIONS_PER_ADDRESS", "3"),
        ("PAPERLESS_TRUSTED_PROXIES", proxy),
    ];
    let running = server.run(&limits).await;
    let mut idle = Vec::new();
    for (from, count) in [(proxy, 10), ("127.0.0.1", 10)] {
        let mut streams = Vec::new();
        for _ in 0..count {
            let mut stream = connect(from, running.address).await;
            let health = b"GET /healthz HTTP/1.1\r\nhost: a\r\n\r\n";
            stream.write_all(health).await.unwrap();
            assert!(stream.read(&mut [0; 4096]).await.unwrap() > 0);
            streams.push(stream);
        }
        idle.push(streams);
    }
    assert_eq!(count_open(&mut idle[1], 3).await, 3);
    assert_eq!(count_open(&mut idle[0], 10).await, 10);
    drop(idle);

    // A visitor with a slow line has the oldest request, and another one fills
    // the server.
    let (head, rest) = sign_in_form("192.0.2.1");
    let mut calm = connect(proxy, running.address).await;
    calm.write_all(head.as_bytes()).await.unwrap();
    sleep(Duration::from_millis(500)).await;
    let mut crowd = Vec::new();
    for _ in 0..60 {
        let mut stream = connect(proxy, running.address).await;
        let (head, _) = sign_in_form("192.0.2.2");
        stream.write_all(head.as_bytes()).await.unwrap();
        crowd.push(stream);
    }
    assert_eq!(count_open(&mut crowd, 19).await, 19);
    calm.write_all(rest.as_bytes()).await.unwrap();
    let mut answer = String::new();
    calm.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
}
