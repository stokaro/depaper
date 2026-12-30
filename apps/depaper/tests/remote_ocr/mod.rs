//! The service and every test document stay on this machine.
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use depaper_database::System;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::common::TestDatabase;
use crate::installation::{Client, Installation, SOON};
use crate::{programs, sample};

const KEY: &str = "invented-local-reading-key";
const TEXT: &str = "  Six copper lamps\nOn shelf 21  \n";
const MODEL: &str = "/office/documentintelligence/documentModels/prebuilt-read";
const API: &str = "api-version=2024-11-30";

#[derive(Clone, Default)]
struct Calls(Arc<Mutex<Vec<(String, bool, Bytes)>>>);

impl Calls {
    fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    fn check(&self, source: &[u8]) {
        let calls = self.0.lock().unwrap();
        assert_eq!(calls.len(), 4);
        assert!(calls.iter().all(|(_, key, _)| *key));
        assert_eq!(
            calls[0].0,
            format!("POST {MODEL}:analyze?{API}&outputContentFormat=text&output=pdf")
        );
        let request: Value = serde_json::from_slice(&calls[0].2).unwrap();
        assert_eq!(request, json!({"base64Source": STANDARD.encode(source)}));
        let result = format!("GET {MODEL}/analyzeResults/local-123");
        assert_eq!(calls[1].0, format!("{result}?{API}"));
        assert_eq!(calls[2].0, calls[1].0);
        assert_eq!(calls[3].0, format!("{result}/pdf?{API}"));
    }
}

async fn service() -> (String, Calls) {
    returning("text-51-letters.pdf").await
}

async fn returning(name: &'static str) -> (String, Calls) {
    let port = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", port.local_addr().unwrap());
    let endpoint = format!("{host}/office/");
    let location = format!("{host}{MODEL}/analyzeResults/local-123?{API}");
    let calls = Calls::default();
    let seen = calls.clone();
    let handle = move |method: Method, uri: Uri, headers: HeaderMap, body: Bytes| {
        let key = headers
            .get("Ocp-Apim-Subscription-Key")
            .is_some_and(|value| value == KEY);
        let location = location.clone();
        let mut calls = seen.0.lock().unwrap();
        calls.push((format!("{method} {uri}"), key, body));
        let count = calls.len();
        async move {
            match count {
                1 => (StatusCode::ACCEPTED, [("Operation-Location", location)]).into_response(),
                2 => Json(json!({"status":"running"})).into_response(),
                3 => Json(json!({"status":"succeeded","analyzeResult":{"content":TEXT}}))
                    .into_response(),
                4 => ([("Content-Type", "application/pdf")], sample(name)).into_response(),
                _ => Response::builder()
                    .status(400)
                    .body(Default::default())
                    .unwrap(),
            }
        }
    };
    tokio::spawn(async move {
        axum::serve(port, Router::new().fallback(handle))
            .await
            .unwrap()
    });
    (endpoint, calls)
}

fn setup(database: &TestDatabase, endpoint: &str, mode: &str, approved: bool) -> Installation {
    let mut installation = Installation::new(&database.settings);
    let command = &mut installation.command;
    command
        .env("DEPAPER_PDFIUM", programs().pdfium)
        .env("PAPERLESS_OCR_LANGUAGE", "eng")
        .env("PAPERLESS_REMOTE_OCR_ENGINE", "azureai")
        .env("PAPERLESS_REMOTE_OCR_MODE", mode)
        .env("PAPERLESS_REMOTE_OCR_ENDPOINT", endpoint)
        .env("PAPERLESS_REMOTE_OCR_API_KEY", KEY)
        .env("PAPERLESS_REMOTE_OCR_ALLOW_INTERNAL_ENDPOINTS", "true");
    if approved {
        command.env("DEPAPER_REMOTE_OCR_APPROVAL", format!("{mode} {endpoint}"));
    }
    installation
}

fn upload(user: &Client, name: &str) -> i64 {
    let task = user.upload(name, &sample(name)).unwrap();
    let result = user.end_of(&task, SOON);
    assert_eq!(result["status"], "SUCCESS", "{result}");
    result["related_document"].as_i64().unwrap()
}

fn check_document(user: &Client, id: i64, name: &str) {
    let path = format!("/api/documents/{id}/");
    assert_eq!(user.json(&path, &[])["content"], TEXT);
    assert_eq!(
        user.get(&format!("{path}download/?original=true"), &[]),
        (200, sample(name))
    );
    assert_eq!(
        user.get(&format!("{path}download/"), &[]),
        (200, sample("text-51-letters.pdf"))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_approved_service_reads_a_scan_but_skips_a_pdf_with_text() {
    let (endpoint, calls) = service().await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "always", true);
    installation
        .command
        .env("PAPERLESS_ARCHIVE_FILE_GENERATION", "auto");
    let server = installation.start();
    let user = installation.client(&server);
    upload(&user, "text-51-letters.pdf");
    assert_eq!(calls.count(), 0);
    let name = "scan-gray.pdf";
    let id = upload(&user, name);
    calls.check(&sample(name));
    check_document(&user, id, name);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_gets_the_service_pdf_even_with_archive_files_off() {
    let (endpoint, calls) = service().await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "always", true);
    installation
        .command
        .env("PAPERLESS_ARCHIVE_FILE_GENERATION", "never");
    let server = installation.start();
    let user = installation.client(&server);
    let id = upload(&user, "page.png");
    calls.check(&sample("page.png"));
    check_document(&user, id, "page.png");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inherited_service_settings_do_not_authorize_a_transfer() {
    let (endpoint, calls) = service().await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "always", false);
    let server = installation.start();
    let user = installation.client(&server);
    upload(&user, "scan-gray.pdf");
    assert_eq!(calls.count(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_the_matching_start_workflow_requests_ocr() {
    let (endpoint, calls) = service().await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "workflow_only", true);
    let server = installation.start();
    let user = installation.client(&server);
    user.create(
        "/api/workflows/",
        &json!({
            "name":"Read invoices", "enabled": true,
            "triggers":[{"type":1,"filter_filename":"page.png"}],
            "actions":[{"type":7}]
        }),
    );
    upload(&user, "scan-gray.pdf");
    assert_eq!(calls.count(), 0);
    let id = upload(&user, "page.png");
    calls.check(&sample("page.png"));
    check_document(&user, id, "page.png");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_to_read_again_uses_the_service_for_that_document() {
    let (endpoint, calls) = service().await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "workflow_only", true);
    let server = installation.start();
    let user = installation.client(&server);
    let name = "scan-gray.pdf";
    let id = upload(&user, name);
    assert_eq!(calls.count(), 0);
    let done = again(&user, id);
    assert_eq!(done["status"], "SUCCESS", "{done}");
    calls.check(&sample(name));
    check_document(&user, id, name);
}

fn again(user: &Client, id: i64) -> Value {
    let body = json!({"documents":[id],"remote_ocr":true}).to_string();
    let headers = [
        ("Authorization", user.token.as_str()),
        ("Content-Type", "application/json"),
    ];
    let (status, response) = crate::program::exchange(
        &user.address,
        "POST /api/documents/reprocess/",
        &headers,
        body.as_bytes(),
    )
    .unwrap();
    assert_eq!(status, 200);
    let record: Value = serde_json::from_slice(&response).unwrap();
    let parent = record["task_id"].as_str().unwrap();
    assert_eq!(user.end_of(parent, SOON)["status"], "SUCCESS");
    let path = format!("/api/tasks/?task_type=reprocess_document&parent_task_id={parent}");
    let jobs = user.json(&path, &[]);
    let child = jobs["results"][0]["task_id"].as_str().unwrap();
    user.end_of(child, SOON)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn errors_and_redirects_neither_trigger_local_ocr_nor_expose_the_key() {
    let (other, receiver) = service().await;
    for status in [
        StatusCode::UNAUTHORIZED,
        StatusCode::TEMPORARY_REDIRECT,
        StatusCode::ACCEPTED,
    ] {
        let port = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = format!("http://{}", port.local_addr().unwrap());
        let target = format!(
            "{other}documentintelligence/documentModels/prebuilt-read/analyzeResults/id?{API}"
        );
        let seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let received = seen.clone();
        let answer = move || {
            received.store(true, std::sync::atomic::Ordering::SeqCst);
            let target = target.clone();
            async move {
                (
                    status,
                    [("Location", target.clone()), ("Operation-Location", target)],
                    KEY,
                )
            }
        };
        tokio::spawn(async move {
            axum::serve(port, Router::new().fallback(answer))
                .await
                .unwrap()
        });
        let database = TestDatabase::create(System::Sqlite).await;
        let mut installation = setup(&database, &host, "always", true);
        let mut server = installation.start();
        let user = installation.client(&server);
        let task = user.upload("page.png", &sample("page.png")).unwrap();
        let done = user.end_of(&task, SOON);
        assert!(seen.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(done["status"], "FAILURE", "{done}");
        assert!(!done.to_string().contains(KEY));
        assert_eq!(user.json("/api/documents/", &[])["count"], 0);
        assert_eq!(receiver.count(), 0);
        assert_eq!(installation.uploads(), 1);
        server.signal("-TERM");
        server.wait_for_end();
        assert!(!server.rest_of_log().contains(KEY));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_saved_without_the_requester_stays_local_with_a_warning() {
    let (endpoint, calls) = service().await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "workflow_only", true);
    let mut server = installation.start();
    let user = installation.client(&server);
    let id = upload(&user, "scan-gray.pdf");
    database
        .run_sql(
            "CREATE TRIGGER older_request AFTER INSERT ON depaper_tasks
             WHEN NEW.kind = 'reprocess_document' BEGIN
             UPDATE depaper_tasks SET private_input=json_remove(NEW.private_input, '$.requester')
             WHERE id=NEW.id;
             END",
        )
        .await;
    let done = again(&user, id);
    assert_eq!(calls.count(), 0);
    assert_eq!(done["status"], "SUCCESS", "{done}");
    server.signal("-TERM");
    server.wait_for_end();
    let log = server.rest_of_log();
    assert!(log.contains("the original requester was not recorded"));
    assert!(!log.contains(KEY));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn losing_the_requester_before_the_child_starts_cancels_the_transfer() {
    let (endpoint, calls) = service().await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "workflow_only", true);
    let server = installation.start();
    let user = installation.client(&server);
    let name = "scan-gray.pdf";
    let id = upload(&user, name);
    let before = user.json(&format!("/api/documents/{id}/"), &[]);
    database
        .run_sql(
            "CREATE TRIGGER lose_owner AFTER INSERT ON depaper_tasks
        WHEN NEW.kind = 'reprocess_document' BEGIN
        UPDATE depaper_tasks SET owner_id=NULL WHERE id=NEW.id;
        END",
        )
        .await;
    let done = again(&user, id);
    assert_eq!(calls.count(), 0);
    assert_eq!(done["status"], "FAILURE", "{done}");
    assert_eq!(
        user.json(&format!("/api/documents/{id}/"), &[])["content"],
        before["content"]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reassigning_the_task_does_not_transfer_an_ocr_request() {
    for administrator in [false, true] {
        let (endpoint, calls) = service().await;
        let database = TestDatabase::create(System::Sqlite).await;
        let mut installation = setup(&database, &endpoint, "workflow_only", true);
        let server = installation.start();
        let user = installation.client(&server);
        let id = upload(&user, "scan-gray.pdf");
        user.create(
            "/api/users/",
            &json!({
                "username": "reader", "password": crate::common::random_password(),
                "user_permissions": ["view_document"], "is_superuser": administrator
            }),
        );
        database
        .run_sql(
            "CREATE TRIGGER reader AFTER INSERT ON depaper_tasks
             WHEN NEW.kind = 'reprocess_document' BEGIN
             UPDATE depaper_tasks SET owner_id=(SELECT id FROM depaper_users WHERE username='reader')
             WHERE id=NEW.id;
             END",
        )
        .await;
        let done = again(&user, id);
        assert_eq!(calls.count(), 0);
        assert_eq!(done["status"], "FAILURE", "{done}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_version_must_still_be_current_after_the_worker_copies_it() {
    let (endpoint, calls) = service().await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "workflow_only", true);
    let server = installation.start();
    let user = installation.client(&server);
    let id = upload(&user, "scan-gray.pdf");
    // The worker records the attempt after copying the original.
    database
        .run_sql(
            "CREATE TRIGGER newer AFTER UPDATE OF private_input ON depaper_tasks
             WHEN NEW.kind = 'reprocess_document' AND NEW.private_input IS NOT NULL BEGIN
             INSERT INTO depaper_document_files
               (id, document_id, version_number, added_at, mime_type, checksum)
               SELECT 987, document_id, 1, added_at+1, mime_type, checksum
               FROM depaper_document_files WHERE version_number=0;
             UPDATE depaper_documents SET current_file_id=987;
             END",
        )
        .await;
    let done = again(&user, id);
    assert_eq!(calls.count(), 0);
    assert_eq!(done["status"], "FAILURE", "{done}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_short_or_damaged_service_copy_does_not_replace_an_existing_archive() {
    for answer in ["text-51-letters.pdf", "damaged-end.pdf"] {
        let (endpoint, calls) = returning(answer).await;
        let database = TestDatabase::create(System::Sqlite).await;
        let mut installation = setup(&database, &endpoint, "workflow_only", true);
        installation
            .command
            .env("PAPERLESS_ARCHIVE_FILE_GENERATION", "always")
            .env("PAPERLESS_OCR_OUTPUT_TYPE", "pdf");
        let server = installation.start();
        let user = installation.client(&server);
        let name = "mixed.pdf";
        let id = upload(&user, name);
        let url = format!("/api/documents/{id}/download/");
        let old = user.get(&url, &[]);
        assert_eq!(old.0, 200);
        let done = again(&user, id);
        calls.check(&sample(name));
        assert_eq!(done["status"], "FAILURE", "{done}");
        assert!(user.get(&url, &[]) == old);
        assert!(user.get(&format!("{url}?original=true"), &[]) == (200, sample(name)));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_readable_service_pdf_does_not_hide_a_damaged_picture() {
    let (endpoint, calls) = service().await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "always", true);
    let server = installation.start();
    let user = installation.client(&server);
    let mut scan = sample("page.png");
    scan.truncate(scan.len() * 6 / 10);
    let task = user.upload("cut-scan.png", &scan).unwrap();
    let done = user.end_of(&task, SOON);
    calls.check(&scan);
    assert_eq!(done["status"], "SUCCESS", "{done}");
    let jobs = user.json(&format!("/api/tasks/?task_id={task}"), &[]);
    let warnings = &jobs["results"][0]["result_data"]["missing"];
    assert_eq!(
        warnings,
        &json!([concat!(
            "The file is damaged. A part of page 1 is missing or can be wrong, ",
            "for example a number. Compare it with the original."
        )]),
        "{jobs}"
    );
    let id = done["related_document"].as_i64().unwrap();
    assert_eq!(
        user.get(&format!("/api/documents/{id}/download/?original=true"), &[]),
        (200, scan)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_service_does_not_clear_a_warning_about_the_original() {
    let (endpoint, calls) = returning("mixed.pdf").await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "always", true);
    installation
        .command
        .env("PAPERLESS_ARCHIVE_FILE_GENERATION", "always");
    let server = installation.start();
    let user = installation.client(&server);
    let name = "damaged-end.pdf";
    let task = user.upload(name, &sample(name)).unwrap();
    let done = user.end_of(&task, SOON);
    calls.check(&sample(name));
    assert_eq!(done["status"], "SUCCESS", "{done}");
    let jobs = user.json(&format!("/api/tasks/?task_id={task}"), &[]);
    assert_eq!(
        jobs["results"][0]["result_data"]["missing"],
        json!([concat!(
            "The file ends too early, so pages or parts of them can be missing. ",
            "Compare the document with the paper, or with another copy of the file."
        )]),
        "{jobs}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bad_local_language_only_matters_to_the_local_reader() {
    let (endpoint, calls) = service().await;
    let database = TestDatabase::create(System::Sqlite).await;
    let mut installation = setup(&database, &endpoint, "always", true);
    let server = installation.start();
    let user = installation.client(&server);
    database.run_sql(r#"INSERT OR REPLACE INTO depaper_configuration (name,value) VALUES ('language','"deu eng"')"#).await;
    let id = upload(&user, "page.png");
    calls.check(&sample("page.png"));
    check_document(&user, id, "page.png");
    let task = user
        .upload("text-51-letters.pdf", &sample("text-51-letters.pdf"))
        .unwrap();
    let done = user.end_of(&task, SOON);
    assert_eq!(done["status"], "FAILURE", "{done}");
    assert_eq!(calls.count(), 4);
}
