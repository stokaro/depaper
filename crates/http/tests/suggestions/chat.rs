//! Invented records and a local model. No configured service sees the test.
use super::{CLERK, document};
use crate::common::{Server, Test, TestDatabase};
use axum::{Json, Router, http::StatusCode, routing::post};
use depaper_core::{Embeddings, IndexAction};
use depaper_database::System;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

const PATH: &str = "/api/documents/chat/";
const MARK: &str = "\n\n__PAPERLESS_CHAT_METADATA__";
type Log = Arc<Mutex<Vec<Value>>>;

async fn fixture(consent: bool, code: u16) -> (Server, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let calls = Log::default();
    let embedding = calls.clone();
    let language = calls.clone();
    let router = Router::new()
        .route(
            "/v1/embeddings",
            post(move |Json(body): Json<Value>| async move {
                let rows: Vec<_> = body["input"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .enumerate()
                    .map(|(i, _)| json!({"index":i,"embedding":[1,2]}))
                    .collect();
                embedding.lock().unwrap().push(body);
                Json(json!({"data":rows}))
            }),
        )
        .route(
            "/v1/chat/completions",
            post(move |Json(body): Json<Value>| async move {
                let mut log = language.lock().unwrap();
                let first = !log.iter().any(|r| r["messages"].is_array());
                log.push(body);
                if code == 206 || code == 207 {
                    return (StatusCode::OK, delayed(language.clone(), code == 207));
                }
                if code != 200 && first {
                    return (
                        StatusCode::from_u16(code).unwrap(),
                        axum::body::Body::from("private service detail"),
                    );
                }
                let mut reply = String::new();
                for text in ["April ", "__PAPERLESS_CHAT_", "METADATA__", "2025"] {
                    reply.push_str(&format!(
                        "data: {}\r\n\r\n",
                        json!({"choices":[{"index":0,"delta":{"content":text}}]})
                    ));
                }
                reply.push_str("data: [DONE]\n\n");
                (StatusCode::OK, axum::body::Body::from(reply))
            }),
        );
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    let id = depaper_database::installation(&test.database)
        .await
        .unwrap()
        .unwrap();
    let service = format!("openai-like {url}");
    let approval = Embeddings::approval(&service, &id.uuid, None, 2);
    let chat = if consent {
        format!("{service} | {service}")
    } else {
        format!("{service} | {service}/other")
    };
    let server = Server::with_test(
        test,
        &[
            ("PAPERLESS_AI_ENABLED", "true"),
            ("PAPERLESS_AI_LLM_BACKEND", "openai-like"),
            ("PAPERLESS_AI_LLM_ENDPOINT", &url),
            ("DEPAPER_AI_LLM_APPROVAL", &service),
            ("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", "openai-like"),
            ("DEPAPER_AI_EMBEDDING_APPROVAL", &approval),
            ("DEPAPER_AI_CHAT_APPROVAL", &chat),
        ],
        |_| (),
    )
    .await;
    (server, calls)
}

#[tokio::test]
async fn disabled_chat_returns_a_private_plain_error() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let admin = server.superuser("ann").await;
    let question = "What is the rent?";
    let answer = admin.send("POST", PATH, json!({"q":question})).await;
    assert_eq!(answer.status, 400);
    assert_eq!(answer.header("content-type"), "text/plain; charset=utf-8");
    assert_eq!(answer.header("cache-control"), "private, no-store");
    assert!(!answer.headers.contains_key("set-cookie"));
    assert!(!answer.text.is_empty());
    assert!(!answer.text.contains(question));
}

#[tokio::test]
async fn chat_rejects_an_unconfirmed_pair_before_sending_a_question() {
    let (server, log) = fixture(false, 200).await;
    let user = server.superuser("ann").await;
    assert_eq!(
        user.send("POST", PATH, json!({"q":"When?"})).await.status,
        400
    );
    assert!(log.lock().unwrap().is_empty());
}

async fn ready(status: u16) -> (Server, Log, i64, i64) {
    let (server, log) = fixture(true, status).await;
    let ann = server.superuser("ann").await;
    let bill = document(&server, None, "Heating bill for April").await;
    let other = document(&server, Some(ann.id), "Private lemons").await;
    ann.send(
        "POST",
        &format!("/api/documents/{bill}/notes/"),
        json!({"note":"Archive note"}),
    )
    .await
    .ok();
    assert_eq!(
        server
            .test
            .archive
            .index_embeddings(IndexAction::Update)
            .await
            .unwrap(),
        Some(2)
    );
    log.lock().unwrap().clear();
    (server, log, bill, other)
}

#[tokio::test]
async fn chat_filters_the_prompt_and_the_final_references() {
    let (server, log, bill, other) = ready(200).await;
    let user = server.user("ada", &CLERK).await;
    let ask = async |data: Value| user.send("POST", PATH, data).await;
    assert_eq!(user.get(PATH).await.status, 405);
    for (data, key) in [
        (json!({}), "q"),
        (json!({"q":" "}), "q"),
        (json!({"q":"ü".repeat(4001)}), "q"),
        (json!({"q":"When?", "document_id":"abc"}), "document_id"),
    ] {
        let result = ask(data).await;
        assert_eq!(result.status, 400);
        assert!(result.json[key].is_array(), "{}", result.text);
    }
    assert_eq!(
        server.post(PATH, &json!({"q":"When?"})).send().await.status,
        401
    );
    let visitor = server.user("joe", &[]).await;
    assert_eq!(
        visitor
            .send("POST", PATH, json!({"q":"When?"}))
            .await
            .status,
        403
    );
    // Object visibility is part of the lookup. A private document must
    // be indistinguishable from a missing one.
    let hidden = ask(json!({"q":"When?","document_id":other})).await;
    let absent = ask(json!({"q":"When?","document_id":89104})).await;
    assert_eq!(hidden.status, 400);
    assert_eq!(absent.status, 400);
    assert_eq!(hidden.text, absent.text);
    assert!(log.lock().unwrap().is_empty());
    let answer = ask(json!({"q":"When?","document_id":0})).await;
    assert_eq!(answer.status, 200, "{}", answer.text);
    assert!(
        answer.headers["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/event-stream")
    );
    let (text, tail) = answer.text.split_once(MARK).unwrap();
    assert_eq!(text, "April 2025");
    let meta: Value = serde_json::from_str(tail).unwrap();
    assert_eq!(meta["references"].as_array().unwrap().len(), 1);
    assert_eq!(meta["references"][0]["id"], bill);
    assert!(meta["references"][0]["title"].is_string());
    {
        let calls = log.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0]["input"], json!(["When?"]));
        assert_eq!(calls[1]["stream"], true);
        let data = calls[1].to_string();
        assert!(data.contains("Heating bill"));
        assert!(!data.contains("Private lemons"));
        assert!(!data.contains("Archive note"));
    }
    let ann = server.superuser("ben").await;
    assert_eq!(
        ann.send(
            "POST",
            PATH,
            json!({"q":"ü".repeat(4000),"document_id":bill})
        )
        .await
        .status,
        200
    );
    let prompt = log.lock().unwrap().last().unwrap().to_string();
    assert!(prompt.contains("Archive note"));
    assert!(!prompt.contains("When?"));
    assert!(!prompt.contains("Private lemons"));
    assert_eq!(
        ann.delete(&format!("/api/documents/{bill}/")).await.status,
        204
    );
    log.lock().unwrap().clear();
    assert_eq!(
        ask(json!({"q":"When?","document_id":bill})).await.status,
        400
    );
    assert!(log.lock().unwrap().is_empty());
    let none = ask(json!({"q":"When?"})).await;
    assert_eq!(none.status, 200);
    assert!(!none.text.is_empty() && !none.text.contains(MARK));
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .all(|body| body["messages"].is_null())
    );
}

#[tokio::test]
async fn chat_retries_once_with_less_context_only_on_a_length_error() {
    for code in [400, 500] {
        let (server, log, _, _) = ready(code).await;
        let ann = server.superuser("ben").await;
        let answer = ann.send("POST", PATH, json!({"q":"When?"})).await;
        assert_eq!(answer.status, 200);
        assert!(!answer.text.contains("private service detail"));
        let calls = log.lock().unwrap();
        if code == 400 {
            assert_eq!(calls.len(), 3);
            assert!(calls[2].to_string().len() < calls[1].to_string().len());
            assert!(answer.text.contains(MARK));
        } else {
            assert_eq!(calls.len(), 2);
            assert!(!answer.text.is_empty() && !answer.text.contains(MARK));
        }
    }
}

// The recorder has written the first part but will never write the
// rest. A client must be able to read it and release the connection.
fn delayed(events: Log, resume: bool) -> axum::body::Body {
    struct Sent(Log);
    impl Drop for Sent {
        fn drop(&mut self) {
            self.0.lock().unwrap().push(json!("dropped"));
        }
    }
    use futures_util::{StreamExt, stream};
    let sent = Sent(events.clone());
    let start = stream::iter([Ok::<_, std::convert::Infallible>(
        "data: {\"choices\":[{\"delta\":{\"content\":\"April\"}}]}\n\n",
    )]);
    let rest = stream::once(async move {
        let _retain = sent;
        if !resume {
            return std::future::pending::<Result<&'static str, std::convert::Infallible>>().await;
        }
        while !events.lock().unwrap().iter().any(|e| e == "resume") {
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        }
        Ok("data: {\"choices\":[{\"delta\":{\"content\":\"revoked\"}}]}\n\ndata: [DONE]\n\n")
    });
    axum::body::Body::from_stream(start.chain(rest))
}

#[tokio::test]
async fn chat_releases_an_unfinished_answer_on_disconnect() {
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;
    use tokio::time::{Duration, sleep, timeout};
    let (server, log, _, _) = ready(206).await;
    let user = server.superuser("ben").await;
    let request = Request::post(PATH)
        .header("host", "depaper.test")
        .header("authorization", format!("Token {}", user.token))
        .header("content-type", "application/json")
        .header("accept", "text/event-stream; version=10")
        .header("accept-encoding", "gzip")
        .body(Body::from(json!({"q":"When?"}).to_string()))
        .unwrap();
    let answer = server.raw(request).await;
    assert_eq!(answer.status(), 200);
    assert!(!answer.headers().contains_key("content-encoding"));
    let mut body = answer.into_body();
    let piece = timeout(Duration::from_secs(8), body.frame())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .into_data()
        .unwrap();
    assert_eq!(piece, "April");
    assert_ne!(log.lock().unwrap().last().unwrap(), "dropped");
    drop(body);
    timeout(Duration::from_secs(5), async {
        loop {
            if log.lock().unwrap().last().is_some_and(|v| v == "dropped") {
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn chat_rechecks_a_revocation_even_between_two_quick_fragments() {
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;
    let (server, log, bill, _) = ready(207).await;
    let user = server.superuser("ben").await;
    let request = Request::post(PATH)
        .header("host", "depaper.test")
        .header("authorization", format!("Token {}", user.token))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"q":"When?","document_id":bill}).to_string(),
        ))
        .unwrap();
    let mut body = server.raw(request).await.into_body();
    assert_eq!(
        body.frame().await.unwrap().unwrap().into_data().unwrap(),
        "April"
    );
    assert_eq!(
        user.delete(&format!("/api/documents/{bill}/")).await.status,
        204
    );
    log.lock().unwrap().push(json!("resume"));
    let rest = body.collect().await.unwrap().to_bytes();
    let text = std::str::from_utf8(&rest).unwrap();
    assert!(!text.contains("revoked") && !text.contains(MARK), "{text}");
}

#[tokio::test]
async fn chat_needs_no_embedding_for_an_archive_of_empty_scans() {
    let (server, log) = fixture(true, 200).await;
    let user = server.superuser("ann").await;
    document(&server, None, "  ").await;
    document(&server, None, "  \n").await;
    server
        .test
        .archive
        .index_embeddings(IndexAction::Update)
        .await
        .unwrap();
    let answer = user.send("POST", PATH, json!({"q":"When?"})).await;
    assert_eq!(answer.status, 200);
    assert!(
        answer.text.contains("no matching content"),
        "{}",
        answer.text
    );
    assert!(log.lock().unwrap().is_empty());
}

#[tokio::test]
async fn chat_requests_a_missing_index_once() {
    let (server, log) = fixture(true, 200).await;
    document(&server, None, "April").await;
    document(&server, None, "May").await;
    let user = server.superuser("ann").await;
    // The test server also starts a watcher. Mark its startup job done
    // to model an idle server which has lost the index since that run.
    server
        .wait_for(
            1,
            "depaper_tasks WHERE kind = 'llm_index' AND status = 'pending'",
        )
        .await;
    server
        .test
        .sql("UPDATE depaper_tasks SET status = 'success' WHERE kind = 'llm_index'")
        .await;
    for _ in 0..2 {
        let answer = user.send("POST", PATH, json!({"q":"When?"})).await;
        assert_eq!(answer.status, 200);
        assert!(
            answer.text.contains("no matching content"),
            "{}",
            answer.text
        );
    }
    assert!(log.lock().unwrap().is_empty());
    assert!(
        !server
            .test
            .archive
            .plan_embeddings(depaper_tasks::Trigger::System)
            .await
            .unwrap()
    );
}
