use super::*;
use std::collections::BTreeMap;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn limits(internal: bool) -> Webhooks {
    Webhooks {
        schemes: vec!["https".into(), "http".into()],
        ports: Vec::new(),
        internal,
    }
}

fn request(url: String, content: WebhookContent) -> WebhookRequest {
    WebhookRequest {
        url,
        headers: BTreeMap::from([("Host".into(), "other.example.test".into())]),
        content,
        as_json: false,
    }
}

#[test]
fn the_scheme_and_the_effective_port_must_both_be_allowed() {
    let mut list = limits(false);
    list.ports = vec![443];
    assert!(list.accepts("https://example.test"));
    assert!(!list.accepts("http://example.test"));
    assert!(!list.accepts("https://example.test:9000"));
    assert!(!list.accepts("file:///example"));
    list.schemes = vec!["https".into()];
    assert!(!list.accepts("http://example.test:443"));
    assert!(!list.accepts("https://name:password@example.test"));
}

#[tokio::test]
async fn every_resolved_address_must_be_public() {
    let public = "93.184.216.34:443".parse().unwrap();
    let local = "127.0.0.1:443".parse().unwrap();
    let list = limits(false);
    assert!(list.permits(&[public]));
    assert!(!list.permits(&[public, local]));
    assert!(!list.permits(&[]));
    for url in ["http://[::1]/", "http://127.0.0.1/"] {
        let url = list.destination(url).unwrap();
        assert!(list.client(&url).await.is_err());
    }
}

#[tokio::test]
async fn a_redirect_is_a_failed_attempt_and_never_reaches_the_second_listener() {
    let first = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let second = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = first.local_addr().unwrap();
    let target = second.local_addr().unwrap();
    let receiver = tokio::spawn(async move {
        let (mut socket, _) = first.accept().await.unwrap();
        let mut data = Vec::new();
        while !data.ends_with(b"a=A+%26+B") {
            assert!(data.len() < 2048);
            assert_ne!(socket.read_buf(&mut data).await.unwrap(), 0);
        }
        let answer = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{target}/\r\nContent-Length: 0\r\n\r\n"
        );
        socket.write_all(answer.as_bytes()).await.unwrap();
        String::from_utf8(data).unwrap()
    });
    let fields = BTreeMap::from([("a".into(), "A & B".into())]);
    let message = request(
        format!("http://{address}/notice"),
        WebhookContent::Fields(fields),
    );
    let outcome = limits(true).send(message, None).await;
    let sent = receiver.await.unwrap().to_ascii_lowercase();
    assert!(matches!(outcome, WebhookResult::Rejected));
    assert!(sent.starts_with("post /notice http/1.1\r\n"));
    assert!(sent.contains(&format!("host: {address}\r\n")));
    assert!(!sent.contains("other.example.test"));
    assert!(sent.contains("content-type: application/x-www-form-urlencoded"));
    assert!(
        timeout(Duration::from_millis(100), second.accept())
            .await
            .is_err()
    );
}

#[test]
fn a_file_keeps_its_parameters_and_cannot_add_headers() {
    let fields = BTreeMap::from([("Title".into(), "Office chair".into())]);
    let file = Attachment {
        name: "scan\"\r\nTitle: other.pdf".into(),
        media_type: "application/pdf".into(),
        content: vec![0, 1, 2, 255],
    };
    let (body, kind) = multipart(fields, file).unwrap();
    let boundary = kind.strip_prefix("multipart/form-data; boundary=").unwrap();
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("name=\"Title\"\r\n\r\nOffice chair\r\n"));
    assert!(text.contains("name=\"file\"; filename=\"scan%22%0D%0ATitle: other.pdf\""));
    assert!(text.contains("Content-Type: application/pdf\r\n"));
    let last = format!("\r\n--{boundary}--\r\n");
    assert!(
        body.strip_suffix(last.as_bytes())
            .unwrap()
            .ends_with(&[0, 1, 2, 255])
    );
}
