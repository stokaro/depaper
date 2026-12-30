//! Two explicit permissions are required even when both services use the
//! same address. No network request goes outside this fixture.

use crate::common::{Server, Test, TestDatabase, config};
use axum::{Json, Router, http::HeaderMap, routing::post};
use depaper_core::{AiError, Models};
use depaper_database::System;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

#[derive(Default)]
struct Recorder(Arc<Mutex<Vec<(HeaderMap, Value)>>>);

impl Recorder {
    async fn start(&self, ollama: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/test", listener.local_addr().unwrap());
        let requests = self.0.clone();
        let respond = move |headers: HeaderMap, Json(request): Json<Value>| async move {
            requests.lock().unwrap().push((headers, request));
            if ollama {
                Json(json!({"embeddings":[[0.0,1.0],[1.0,0.0]]}))
            } else {
                Json(json!({"data":[{"index":1,"embedding":[1,0]},{"index":0,"embedding":[0,1]}]}))
            }
        };
        let path = if ollama {
            "/test/api/embed"
        } else {
            "/test/embeddings"
        };
        let router = Router::new().route(path, post(respond));
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        base
    }
}

async fn confirm(test: &Test, service: &str, count: u64) -> String {
    let installation = depaper_database::installation(&test.database)
        .await
        .unwrap()
        .unwrap();
    depaper_core::Embeddings::approval(service, &installation.uuid, None, count)
}

fn read(values: &[(&str, &str)]) -> Models {
    Models::new(config("invented", values).language_model)
}

#[tokio::test]
async fn language_approval_does_not_authorize_an_index() {
    let calls = Recorder::default();
    let address = calls.start(false).await;
    let approval = format!("openai-like {address}");
    let mut vars = vec![
        ("PAPERLESS_AI_ENABLED", "true"),
        ("PAPERLESS_AI_LLM_BACKEND", "openai-like"),
        ("PAPERLESS_AI_LLM_ENDPOINT", address.as_str()),
        ("PAPERLESS_AI_LLM_API_KEY", "fictional"),
        (
            "PAPERLESS_AI_LLM_EXTRA_PARAMS",
            r#"{"reasoning_effort":"none"}"#,
        ),
        ("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", "openai-like"),
        ("DEPAPER_AI_LLM_APPROVAL", approval.as_str()),
    ];
    let server = Server::with(TestDatabase::create(System::Sqlite).await, &vars).await;
    let archive = &server.test.archive;
    let admin = server.superuser("ann").await;
    assert!(read(&vars).embeddings(archive).await.unwrap().is_none());
    admin
        .send(
            "PATCH",
            "/api/config/1/",
            json!({"llm_embedding_model":"mine"}),
        )
        .await
        .ok();
    assert!(calls.0.lock().unwrap().is_empty());
    let mut uncounted = vars.clone();
    uncounted.push(("DEPAPER_AI_EMBEDDING_APPROVAL", approval.as_str()));
    assert!(read(&uncounted).embeddings(archive).await.is_err());
    let bound = confirm(&server.test, &approval, 0).await;
    vars.push(("DEPAPER_AI_EMBEDDING_APPROVAL", &bound));
    let models = read(&vars);
    let embedding = models.embeddings(archive).await.unwrap().unwrap();
    assert_eq!(embedding.chunk_size(), 1024);
    let data = ["April".to_owned(), "May".to_owned()];
    let answer = embedding
        .encode(archive, &data, async || Ok(()))
        .await
        .unwrap();
    assert_eq!(answer, [[0.0, 1.0], [1.0, 0.0]]);
    {
        let calls = calls.0.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0["authorization"], "Bearer fictional");
        assert_eq!(
            calls[0].1,
            json!({"input":data,"model":"mine","encoding_format":"float"})
        );
    }
    assert!(
        embedding
            .encode(archive, &data, async || Err(AiError::Disabled))
            .await
            .is_err()
    );
    admin
        .send("PATCH", "/api/config/1/", json!({"ai_enabled":false}))
        .await
        .ok();
    assert!(models.embeddings(archive).await.unwrap().is_none());
    assert!(
        embedding
            .encode(archive, &data, async || Ok(()))
            .await
            .is_err()
    );
    assert_eq!(calls.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn embedding_keys_and_unread_files_cannot_follow_a_change_of_address() {
    let first = Recorder::default();
    let second = Recorder::default();
    let a = first.start(true).await;
    let b = second.start(true).await;
    let missing = tempfile::tempdir().unwrap();
    let path = missing.path().join("unavailable");
    let values = [
        ("PAPERLESS_AI_ENABLED", "true"),
        ("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", "ollama"),
        ("PAPERLESS_AI_LLM_ENDPOINT", a.as_str()),
        (
            "PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT_FILE",
            path.to_str().unwrap(),
        ),
        (
            "PAPERLESS_AI_LLM_EMBEDDING_API_KEY_FILE",
            path.to_str().unwrap(),
        ),
    ];
    let server = Server::with(TestDatabase::create(System::Sqlite).await, &values).await;
    let admin = server.superuser("ann").await;
    let archive = &server.test.archive;
    let approved = |address: &str| {
        let mut vars = values.to_vec();
        vars.push(("DEPAPER_AI_EMBEDDING_APPROVAL", address));
        read(&vars)
    };
    let approve_a = confirm(&server.test, &format!("ollama {a}"), 0).await;
    let approve_b = confirm(&server.test, &format!("ollama {b}"), 0).await;
    let original = approved(&approve_a);
    assert!(original.embeddings(archive).await.is_err());
    let change = async |form: Value| {
        admin.send("PATCH", "/api/config/1/", form).await.ok();
    };
    change(json!({"llm_embedding_endpoint":a})).await;
    assert!(original.embeddings(archive).await.is_err());
    change(json!({"llm_embedding_api_key":"first-key"})).await;
    let embedding = original.embeddings(archive).await.unwrap().unwrap();
    let data = ["June".to_owned(), "July".to_owned()];
    embedding
        .encode(archive, &data, async || Ok(()))
        .await
        .unwrap();
    {
        let calls = first.0.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0["authorization"], "Bearer first-key");
        assert_eq!(
            calls[0].1,
            json!({"model":"embeddinggemma","input":data,"truncate":false,"options":{"num_ctx":8192}})
        );
    }
    change(json!({"llm_embedding_endpoint":b})).await;
    assert!(original.embeddings(archive).await.is_err());
    let replacement = approved(&approve_b);
    assert!(replacement.embeddings(archive).await.is_err());
    change(json!({"llm_embedding_api_key":"second-key"})).await;
    assert!(original.embeddings(archive).await.is_err());
    let next = replacement.embeddings(archive).await.unwrap().unwrap();
    assert_ne!(embedding.fingerprint(), next.fingerprint());
    assert!(
        embedding
            .encode(archive, &data, async || Ok(()))
            .await
            .is_err()
    );
    next.encode(archive, &data, async || Ok(())).await.unwrap();
    assert_eq!(first.0.lock().unwrap().len(), 1);
    let calls = second.0.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0["authorization"], "Bearer second-key");
}

#[tokio::test]
async fn the_passage_index_retries_changes_and_uses_current_permissions() {
    use depaper_core::IndexAction::{Compact, Migrate, Rebuild, Update};
    use std::sync::atomic::{AtomicBool, Ordering};
    let failed = Arc::new(AtomicBool::new(true));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let recorder = Recorder::default();
    let requests = recorder.0.clone();
    let unavailable = failed.clone();
    let respond = move |headers: HeaderMap, Json(data): Json<Value>| {
        let acting = unavailable.load(Ordering::SeqCst);
        let rows: Vec<_> = data["input"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, _)| json!({"index":i,"embedding":[0.25,0.5]}))
            .collect();
        requests.lock().unwrap().push((headers, data));
        async move {
            if acting {
                Json(json!({"error":"offline"}))
            } else {
                Json(json!({"data":rows}))
            }
        }
    };
    let router = Router::new().route("/v1/embeddings", post(respond));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let chat = super::Recorder::default();
    let language = chat.start(json!({"title":"Electricity"})).await;
    let test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    let approved = confirm(&test, &format!("openai-like {base}"), 3).await;
    let server = Server::with_test(
        test,
        &[
            ("PAPERLESS_AI_ENABLED", "true"),
            ("PAPERLESS_AI_LLM_BACKEND", "openai-like"),
            ("PAPERLESS_AI_LLM_ENDPOINT", &language),
            (
                "DEPAPER_AI_LLM_APPROVAL",
                &format!("openai-like {language}"),
            ),
            ("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", "openai-like"),
            ("PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT", &base),
            ("PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE", "6"),
            ("DEPAPER_AI_EMBEDDING_APPROVAL", &approved),
        ],
        |_| (),
    )
    .await;
    let archive = &server.test.archive;
    let admin = server.superuser("ann").await;
    let ada = server.user("ada", &super::CLERK).await;
    // A second process can run the CLI with its own local approval
    // and create an index after this server has started.
    let local = config("invented", &[]);
    let secondary = depaper_core::SearchIndex::new(
        server.folder.path().join("secondary"),
        local.search_language,
        local.time_zone,
        local.search_threshold,
    )
    .with_embeddings(
        server.folder.path().join("depaper-llm"),
        local.language_model,
    );
    let standby = archive.clone().with_search(secondary);
    let bill = super::document(&server, Some(ada.id), "April").await;
    let other=super::document(&server,None,"Blueberries and lemons, a very different example. Five other boxes contain cherries and apples.").await;
    let private = super::document(&server, Some(admin.id), "Only Ann").await;
    let status = async || admin.get("/api/status/").await.ok()["tasks"].clone();
    assert_eq!(status().await["llmindex_status"], "WARNING");
    assert!(archive.index_embeddings(Update).await.is_err());
    let problem = status().await;
    assert_eq!(problem["llmindex_status"], "ERROR");
    assert!(!problem.to_string().contains("offline"));
    failed.store(false, Ordering::SeqCst);
    assert_eq!(archive.index_embeddings(Update).await.unwrap(), Some(3));
    let healthy = status().await;
    assert_eq!(healthy["llmindex_status"], "OK");
    assert!(healthy["llmindex_last_modified"].is_string());
    let calls = || recorder.0.lock().unwrap().len();
    let before = calls();
    assert!(
        recorder
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|(_, v)| v["input"].as_array().unwrap().len() >= 5)
    );
    for action in [Update, Compact, Migrate] {
        assert_eq!(archive.index_embeddings(action).await.unwrap(), Some(0));
        assert_eq!(calls(), before);
    }
    let ask = format!("/api/documents/{bill}/ai_suggestions/");
    let example = async |expected: bool| {
        ada.get(&ask).await.ok();
        let data = chat.0.lock().unwrap().last().unwrap().1.to_string();
        assert_eq!(data.contains("Blueberries"), expected);
        assert!(!data.contains("Only Ann"));
        assert!(!data.contains("Archive note"));
    };
    example(true).await;
    let url = format!("/api/documents/{other}/");
    admin
        .send("PATCH", &url, json!({"title":"Fruit"}))
        .await
        .ok();
    assert_eq!(archive.index_embeddings(Update).await.unwrap(), Some(1));
    admin
        .send(
            "POST",
            &format!("/api/documents/{private}/notes/"),
            json!({"note":"Archive note"}),
        )
        .await
        .ok();
    assert_eq!(archive.index_embeddings(Update).await.unwrap(), Some(1));
    assert!(
        recorder
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|(_, v)| v["input"].to_string().contains("Archive note"))
    );
    assert_eq!(admin.delete(&url).await.status.as_u16(), 204);
    assert_eq!(archive.index_embeddings(Update).await.unwrap(), Some(0));
    example(false).await;
    admin
        .send(
            "POST",
            "/api/trash/",
            json!({"action":"restore","documents":[other]}),
        )
        .await
        .ok();
    assert_eq!(archive.index_embeddings(Update).await.unwrap(), Some(1));
    admin
        .send("PATCH", &url, json!({"title":"More fruit"}))
        .await
        .ok();
    assert_eq!(archive.index_embeddings(Update).await.unwrap(), Some(1));
    example(true).await;
    admin
        .send(
            "PATCH",
            "/api/config/1/",
            json!({"llm_embedding_chunk_size":4}),
        )
        .await
        .ok();
    assert_eq!(status().await["llmindex_status"], "WARNING");
    assert_eq!(archive.index_embeddings(Update).await.unwrap(), Some(3));
    admin
        .send("PATCH", "/api/config/1/", json!({"ai_enabled":false}))
        .await
        .ok();
    let last = calls();
    assert_eq!(archive.index_embeddings(Rebuild).await.unwrap(), None);
    assert_eq!(status().await["llmindex_status"], "DISABLED");
    assert_eq!(calls(), last);
    // Trash is reversible. Final deletion also applies to the private
    // copy of the text, even after turning off the embedding service.
    let path = server.folder.path().join("depaper-llm");
    let indexed = || {
        depaper_search::vectors::Snapshot::open(&path)
            .unwrap()
            .states()
            .map(|pair| pair.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(admin.delete(&url).await.status.as_u16(), 204);
    assert_eq!(indexed(), [bill, other, private]);
    admin
        .send(
            "POST",
            "/api/trash/",
            json!({"action":"empty","documents":[other]}),
        )
        .await
        .ok();
    use tokio::time::{Duration, sleep, timeout};
    let removed = async {
        while indexed().contains(&other) {
            sleep(Duration::from_millis(100)).await;
        }
    };
    tokio::select! {
        ()=standby.watch_embeddings()=>panic!("the watcher stopped"),
        result=timeout(Duration::from_secs(5),removed)=>result.expect("deleted text is still in the index"),
    }
    assert_eq!(indexed(), [bill, private]);
    assert_eq!(calls(), last);
}

// Preserve useful responses after a provider rejects just one input.
async fn answers(malformed: bool, count: u64) -> (Server, Arc<Mutex<Vec<usize>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let saved = calls.clone();
    let respond = move |Json(data): Json<Value>| {
        let length = data["input"].as_array().unwrap().len();
        let mut history = saved.lock().unwrap();
        let first = history.is_empty();
        history.push(length);
        async move {
            if first && !malformed {
                return Json(json!({"error":"bad first record"}));
            }
            let numbers = if first {
                vec![0.0, 1.0]
            } else {
                vec![0.0, 1.0, 1.0]
            };
            let rows: Vec<_> = (0..length)
                .map(|i| json!({"index":i,"embedding":numbers}))
                .collect();
            Json(json!({"data":rows}))
        }
    };
    let router = Router::new().route("/v1/embeddings", post(respond));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    let approved = confirm(&test, &format!("openai-like {base}"), count).await;
    let server = Server::with_test(
        test,
        &[
            ("PAPERLESS_AI_ENABLED", "true"),
            ("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", "openai-like"),
            ("PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT", &base),
            ("PAPERLESS_AI_LLM_EMBEDDING_CHUNK_SIZE", "1"),
            ("DEPAPER_AI_EMBEDDING_APPROVAL", &approved),
        ],
        |_| (),
    )
    .await;
    (server, calls)
}

#[tokio::test]
async fn index_requires_the_approved_count_before_the_first_request() {
    let (server, calls) = answers(false, 0).await;
    super::document(&server, None, "A").await;
    let result = server
        .test
        .archive
        .index_embeddings(depaper_core::IndexAction::Update)
        .await;
    assert!(calls.lock().unwrap().is_empty());
    assert!(matches!(result, Err(AiError::Settings)));
    assert_eq!(
        server.test.archive.embedding_status().await,
        depaper_core::IndexHealth::Failed(None)
    );
}

#[tokio::test]
async fn index_rechecks_the_count_if_the_first_run_failed() {
    let (server, calls) = answers(false, 1).await;
    super::document(&server, None, "A").await;
    let update = async || {
        server
            .test
            .archive
            .index_embeddings(depaper_core::IndexAction::Update)
            .await
    };
    assert!(matches!(update().await, Err(AiError::Failed)));
    assert_eq!(calls.lock().unwrap().len(), 1);
    super::document(&server, None, "B").await;
    let result = update().await;
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert!(matches!(result, Err(AiError::Settings)));
}

#[tokio::test]
async fn index_one_failed_document_does_not_block_the_next() {
    let (server, calls) = answers(false, 2).await;
    for text in ["A", "B"] {
        super::document(&server, None, text).await;
    }
    let update = async || {
        server
            .test
            .archive
            .index_embeddings(depaper_core::IndexAction::Update)
            .await
    };
    assert!(update().await.is_err());
    assert_eq!(calls.lock().unwrap().len(), 2);
    assert_eq!(update().await.unwrap(), Some(1));
    assert_eq!(calls.lock().unwrap().len(), 3);
    assert_eq!(update().await.unwrap(), Some(0));
    super::document(&server, None, "C").await;
    assert_eq!(update().await.unwrap(), Some(1));
    assert_eq!(calls.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn index_a_rejected_document_cannot_set_the_vector_size() {
    let (server, calls) = answers(true, 1).await;
    super::document(&server, None, &"A".repeat(51)).await;
    let update = async || {
        server
            .test
            .archive
            .index_embeddings(depaper_core::IndexAction::Update)
            .await
    };
    assert!(update().await.is_err());
    assert_eq!(update().await.unwrap(), Some(1));
    assert_eq!(*calls.lock().unwrap(), [16, 1, 16, 1]);
}

#[tokio::test]
async fn index_an_explicitly_shared_address_also_shows_the_inherited_key_source() {
    let addr = "http://localhost:11434";
    let server = Server::with(
        TestDatabase::create(System::Sqlite).await,
        &[
            ("PAPERLESS_AI_LLM_BACKEND", "ollama"),
            ("PAPERLESS_AI_LLM_ENDPOINT", addr),
            ("PAPERLESS_AI_LLM_API_KEY", "invented"),
            ("PAPERLESS_AI_LLM_EMBEDDING_BACKEND", "ollama"),
            ("PAPERLESS_AI_LLM_EMBEDDING_ENDPOINT", addr),
        ],
    )
    .await;
    let admin = server.superuser("ann").await;
    let data = admin.get("/api/config/1/").await;
    let key = &data.ok()["settings_in_use"]["llm_embedding_api_key"];
    assert_eq!(key["source"], "environment");
    assert_eq!(key["value"], Value::Null);
}
