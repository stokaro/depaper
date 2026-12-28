//! Share links to several documents in one ZIP file: the checks of #188.

mod common;
#[path = "common/zip.rs"]
mod zip;

use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;

use common::{Answer, NewDocument, NewFile, Server, TestDatabase, User, grants};
use depaper_database::System;
use depaper_tasks::{Jobs, Limits, Patience};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::sleep;
use zip::files_in_zip;

const BUNDLES: &str = "/api/share_link_bundles/";
const INVALID: &str = "/accounts/login/?sharelink_notfound=1";
const EXPIRED: &str = "/accounts/login/?sharelink_expired=1";

/// The permissions of a user who gives files to others.
const SHARES: [&str; 8] = [
    "view_document",
    "change_document",
    "delete_document",
    "view_paperlesstask",
    "view_sharelinkbundle",
    "add_sharelinkbundle",
    "delete_sharelinkbundle",
    "view_sharelink",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

/// The queue of the server, which the tests turn on and off.
struct Queue {
    stop: oneshot::Sender<()>,
    end: JoinHandle<()>,
}

impl Queue {
    async fn start(server: &Server) -> Self {
        let limits = Limits {
            at_once: 1,
            time: Duration::from_secs(60),
            patience: Patience::default(),
        };
        let queue = server.imports.queue(limits, Jobs::default()).await.unwrap();
        let (stop, stopped) = oneshot::channel();
        let end = tokio::spawn(queue.run(async {
            let _ = stopped.await;
        }));
        Self { stop, end }
    }

    async fn stop(self) {
        let _ = self.stop.send(());
        self.end.await.unwrap();
    }
}

fn store(server: &Server, name: &str, content: &str) {
    let path = server.folder.path().join("media/documents").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// The ZIP files in the media folder, without the marker of the folder.
fn zip_files(server: &Server) -> Vec<String> {
    let folder = server.folder.path();
    let folder = folder.join("media/documents/share_link_bundles");
    let Ok(files) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    names.filter(|name| name != ".depaper-archive").collect()
}

/// A document of this user. A picture has an archive file too.
async fn document(server: &Server, title: &str, owner: i64, mime_type: &str) -> i64 {
    let new = NewDocument {
        owner: Some(owner),
        file: NewFile {
            mime_type: mime_type.into(),
            has_archive_file: mime_type.starts_with("image/"),
            ..Default::default()
        },
        ..NewDocument::titled(title)
    };
    let id = new.insert(&server.test.database).await;
    let extension = match mime_type {
        "image/png" => "png",
        _ => "pdf",
    };
    store(
        server,
        &format!("originals/{id:07}.{extension}"),
        &format!("original {id}"),
    );
    if new.file.has_archive_file {
        store(
            server,
            &format!("archive/{id:07}.pdf"),
            &format!("archive {id}"),
        );
    }
    id
}

async fn pdf(server: &Server, title: &str, owner: i64) -> i64 {
    document(server, title, owner, "application/pdf").await
}

async fn version(server: &Server, document: i64) -> i64 {
    let file = NewFile::default();
    let id = file.insert_version(&server.test.database, document).await;
    store(
        server,
        &format!("originals/{id:07}.pdf"),
        &format!("original {id}"),
    );
    id
}

async fn bundle(user: &User<'_>, documents: &[i64]) -> Value {
    user.create(BUNDLES, json!({ "document_ids": documents }))
        .await
}

fn one(bundle: &Value) -> String {
    format!("{BUNDLES}{}/", bundle["id"])
}

/// The bundle when the queue has done its work.
async fn packed(user: &User<'_>, bundle: &Value) -> Value {
    for _ in 0..600 {
        let found = user.get(&one(bundle)).await.ok().clone();
        if !["pending", "processing"].contains(&found["status"].as_str().unwrap()) {
            return found;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("the bundle is not ready after 30 seconds");
}

async fn rebuild(user: &User<'_>, bundle: &Value) -> Answer {
    let path = format!("{}rebuild/", one(bundle));
    user.request("POST", &path).send().await
}

async fn visit(server: &Server, bundle: &Value) -> Answer {
    let address = format!("/share/{}", bundle["slug"].as_str().unwrap());
    server.get(&address).send().await
}

/// The files that a visitor gets.
async fn files(server: &Server, bundle: &Value) -> BTreeMap<String, String> {
    let answer = visit(server, bundle).await;
    assert_eq!(answer.status.as_u16(), 200, "{}", answer.text);
    files_in_zip(&answer.content)
}

fn contents(files: &BTreeMap<String, String>) -> Vec<&str> {
    files.values().map(String::as_str).collect()
}

/// The status and the text for a visitor, or where the visitor has to go.
async fn seen(server: &Server, bundle: &Value) -> (u16, String) {
    let answer = visit(server, bundle).await;
    let status = answer.status.as_u16();
    match status {
        302 => (status, answer.header("location").to_owned()),
        _ => (status, answer.text),
    }
}

#[tokio::test]
async fn several_documents_have_one_address() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let bill = pdf(&server, "Bill", anna.id).await;
    let scan = document(&server, "Scan", anna.id, "image/png").await;
    let same = pdf(&server, "Bill", anna.id).await;
    let request = json!({ "document_ids": [scan, bill, same], "expiration_days": 7 });
    let new = anna.create(BUNDLES, request).await;
    for (field, value) in [
        ("status", json!("pending")),
        ("documents", json!([scan, bill, same])),
        ("document_count", json!(3)),
        ("file_version", json!("archive")),
        ("size_bytes", Value::Null),
        ("built_at", Value::Null),
        ("last_error", Value::Null),
    ] {
        assert_eq!(new[field], value, "{field}");
    }
    assert!(new["expiration"].is_string());
    assert_eq!(new["slug"].as_str().unwrap().len(), 50);

    let waiting = visit(&server, &new).await;
    assert_eq!(waiting.status.as_u16(), 202);
    assert_eq!(waiting.header("retry-after"), "30");
    assert_eq!(waiting.header("cache-control"), "no-store");
    assert!(waiting.text.contains("still packs"), "{}", waiting.text);
    assert!(zip_files(&server).is_empty());

    let queue = Queue::start(&server).await;
    let ready = packed(&anna, &new).await;
    assert_eq!(ready["status"], "ready");
    assert!(ready["built_at"].is_string());
    let slug = new["slug"].as_str().unwrap();
    assert_eq!(zip_files(&server), [format!("{slug}.zip")]);

    let answer = visit(&server, &new).await;
    assert_eq!(
        answer.content.len(),
        ready["size_bytes"].as_u64().unwrap() as usize
    );
    for (header, value) in [
        ("content-type", "application/zip"),
        ("cache-control", "no-store"),
        ("x-robots-tag", "noindex"),
        ("accept-ranges", "bytes"),
    ] {
        assert_eq!(answer.header(header), value, "{header}");
    }
    let name = format!("paperless-share-{}.zip", &slug[..12]);
    let name = format!("attachment; filename=\"{name}\"; filename*=utf-8''{name}");
    assert_eq!(answer.header("content-disposition"), name);
    let files = files_in_zip(&answer.content);
    let names: Vec<_> = files.keys().map(String::as_str).collect();
    let expected = [
        "2024-03-31 Bill.pdf",
        "2024-03-31 Bill_01.pdf",
        "2024-03-31 Scan.pdf",
    ];
    assert_eq!(names, expected);
    let expected = [
        format!("original {bill}"),
        format!("original {same}"),
        format!("archive {scan}"),
    ];
    assert_eq!(contents(&files), expected);
    let address = format!("/share/{slug}");
    let part = server
        .get(&address)
        .header("range", "bytes=0-3")
        .send()
        .await;
    assert_eq!((part.status.as_u16(), &*part.text), (206, "PK\u{3}\u{4}"));

    let task = anna.get("/api/tasks/?task_type=build_share_link").await;
    let task = &task.results()[0];
    assert_eq!(
        (&task["status"], &task["owner"]),
        (&json!("success"), &Value::Null)
    );
    assert_eq!(task["input_data"], json!({}));
    let owned = format!("/api/tasks/?task_type=build_share_link&owner={}", anna.id);
    assert_eq!(anna.get(&owned).await.ok()["count"], 0);

    let originals = json!({ "document_ids": [scan], "file_version": "original" });
    let originals = anna.create(BUNDLES, originals).await;
    packed(&anna, &originals).await;
    let files = self::files(&server, &originals).await;
    let scan = ("2024-03-31 Scan.png".into(), format!("original {scan}"));
    assert_eq!(files, BTreeMap::from([scan]));
    queue.stop().await;
}

#[tokio::test]
async fn the_file_name_only_includes_a_correspondent_the_creator_can_see() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let clinic = admin
        .create("/api/correspondents/", json!({ "name": "Clinic" }))
        .await;
    let mut rights = SHARES.to_vec();
    rights.push("view_correspondent");
    let anna = server.user("anna", &rights).await;
    let new = NewDocument {
        owner: Some(admin.id),
        correspondent: clinic["id"].as_i64(),
        file: NewFile {
            has_archive_file: false,
            ..Default::default()
        },
        ..NewDocument::titled("Bill")
    };
    let id = new.insert(&server.test.database).await;
    store(&server, &format!("originals/{id:07}.pdf"), "same file");
    let allow = json!({ "set_permissions": grants(&[anna.id], &[]) });
    admin
        .send("PATCH", &format!("/api/documents/{id}/"), allow)
        .await
        .ok();
    let queue = Queue::start(&server).await;
    for (creator, name) in [
        (&admin, "2024-03-31 Clinic Bill.pdf"),
        (&anna, "2024-03-31 Bill.pdf"),
    ] {
        let link = creator
            .create(BUNDLES, json!({ "document_ids": [id] }))
            .await;
        assert_eq!(packed(creator, &link).await["status"], "ready");
        let expected = BTreeMap::from([(name.to_owned(), "same file".to_owned())]);
        assert_eq!(files(&server, &link).await, expected);
    }
    queue.stop().await;
}

#[tokio::test]
async fn a_wrong_order_makes_no_bundle() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let berta = server
        .user("berta", &["view_document", "add_sharelinkbundle"])
        .await;
    let own = pdf(&server, "Own", anna.id).await;
    for wrong in [
        json!({}),
        json!({ "document_ids": [] }),
        json!({ "document_ids": [own, own] }),
        json!({ "document_ids": [own, 4711] }),
        json!({ "document_ids": "x" }),
    ] {
        anna.send("POST", BUNDLES, wrong)
            .await
            .wrong(&["document_ids"]);
    }
    for (field, value) in [
        ("expiration_days", json!(0)),
        ("expiration_days", json!(-1)),
        ("expiration_days", json!("soon")),
        ("file_version", json!("both")),
    ] {
        let mut request = json!({ "document_ids": [own] });
        request[field] = value;
        anna.send("POST", BUNDLES, request).await.wrong(&[field]);
    }
    let unknown = berta
        .send("POST", BUNDLES, json!({ "document_ids": [4711] }))
        .await;
    let hidden = berta
        .send("POST", BUNDLES, json!({ "document_ids": [own] }))
        .await;
    hidden.wrong(&["document_ids"]);
    assert_eq!(hidden.text.replace(&own.to_string(), "4711"), unknown.text);
    let reader = server
        .user("reader", &["view_document", "view_sharelinkbundle"])
        .await;
    reader
        .send("POST", BUNDLES, json!({ "document_ids": [own] }))
        .await
        .refused(403);
    let admin = server.superuser("admin").await;
    let new = bundle(&anna, &[own]).await;
    for method in ["PUT", "PATCH"] {
        admin.send(method, &one(&new), json!({})).await.refused(405);
    }
    assert_eq!(anna.get(BUNDLES).await.ids().len(), 1);
}

#[tokio::test]
async fn a_finished_file_stays_until_somebody_packs_again() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let [one, two] = [
        pdf(&server, "One", anna.id).await,
        pdf(&server, "Two", anna.id).await,
    ];
    let always = version(&server, two).await;
    let queue = Queue::start(&server).await;
    // The second one is the first file of its document for ever.
    let new = bundle(&anna, &[one, always]).await;
    packed(&anna, &new).await;
    let before = visit(&server, &new).await.content;
    let newest = version(&server, two).await;
    let newer = version(&server, one).await;
    let title = json!({ "title": "Another title" });
    let path = format!("/api/documents/{one}/");
    anna.send("PATCH", &path, title).await.ok();
    assert_eq!(visit(&server, &new).await.content, before);

    let first = zip_files(&server);
    let ordered = rebuild(&anna, &new).await;
    assert_eq!(ordered.ok()["slug"], new["slug"]);
    let ready = packed(&anna, &new).await;
    assert_eq!(ready["status"], "ready");
    let files = files(&server, &new).await;
    assert_eq!(
        contents(&files),
        [format!("original {newer}"), format!("original {always}")]
    );
    assert_eq!(zip_files(&server), first);
    assert_ne!(always, newest);
    queue.stop().await;
}

#[tokio::test]
async fn a_document_that_is_gone_for_good_is_in_no_file() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let [one, two] = [
        pdf(&server, "One", anna.id).await,
        pdf(&server, "Two", anna.id).await,
    ];
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[one, two]).await;
    packed(&anna, &new).await;
    // Nobody packs it again now, so everything that follows is the work of the request.
    queue.stop().await;
    let empty = json!({ "action": "empty" });
    anna.delete(&format!("/api/documents/{one}/")).await;
    assert_eq!(visit(&server, &new).await.status, 200);
    anna.send("POST", "/api/trash/", empty.clone()).await.ok();
    assert_eq!(seen(&server, &new).await.0, 202);
    assert!(zip_files(&server).is_empty());

    let queue = Queue::start(&server).await;
    packed(&anna, &new).await;
    assert_eq!(
        contents(&files(&server, &new).await),
        [format!("original {two}")]
    );
    anna.delete(&format!("/api/documents/{two}/")).await;
    anna.send("POST", "/api/trash/", empty).await.ok();
    let failed = packed(&anna, &new).await;
    assert_eq!(failed["status"], "failed");
    assert_eq!(failed["last_error"]["exception_type"], "NoDocuments");
    assert_eq!(failed["last_error"]["bundle_id"], new["id"]);
    assert_eq!(
        (&failed["documents"], &failed["document_count"]),
        (&json!([]), &json!(0))
    );
    assert_eq!(seen(&server, &new).await.0, 503);
    assert!(zip_files(&server).is_empty());
    queue.stop().await;
}

#[tokio::test]
async fn trash_and_restore_leave_the_ready_file_alone_until_a_rebuild() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let [one, two, three] = [
        pdf(&server, "One", anna.id).await,
        pdf(&server, "Two", anna.id).await,
        pdf(&server, "Three", anna.id).await,
    ];
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[one, two, three]).await;
    packed(&anna, &new).await;
    let orders = async || {
        let tasks = anna.get("/api/tasks/?task_type=build_share_link").await;
        tasks.ok()["count"].as_u64().unwrap()
    };
    let restore = async |documents: &[i64]| {
        let request = json!({ "action": "restore", "documents": documents });
        anna.send("POST", "/api/trash/", request).await.ok();
        packed(&anna, &new).await;
    };
    // The names in the ZIP file are in order: One, Three, Two.
    let has = async |ids: &[i64]| {
        let expected: Vec<_> = ids.iter().map(|id| format!("original {id}")).collect();
        assert_eq!(contents(&files(&server, &new).await), expected);
    };
    has(&[one, three, two]).await;
    assert_eq!(orders().await, 1);

    let original = visit(&server, &new).await.content;
    anna.delete(&format!("/api/documents/{one}/")).await;
    let shown = packed(&anna, &new).await;
    assert_eq!(shown["documents"], json!([two, three]));
    assert_eq!(shown["document_count"], 3);
    assert_eq!(visit(&server, &new).await.content, original);
    assert_eq!(orders().await, 1);

    rebuild(&anna, &new).await.ok();
    packed(&anna, &new).await;
    has(&[three, two]).await;
    let smaller = visit(&server, &new).await.content;
    restore(&[one]).await;
    assert_eq!(visit(&server, &new).await.content, smaller);
    assert_eq!(orders().await, 2);

    for id in [one, two, three] {
        anna.delete(&format!("/api/documents/{id}/")).await;
    }
    let shown = packed(&anna, &new).await;
    assert_eq!(shown["documents"], json!([]));
    assert_eq!(shown["document_count"], 3);
    assert_eq!(visit(&server, &new).await.content, smaller);
    restore(&[one, two, three]).await;
    assert_eq!(orders().await, 2);

    // A trashed version stays in the old snapshot, but not in a new one.
    let newest = version(&server, two).await;
    rebuild(&anna, &new).await.ok();
    packed(&anna, &new).await;
    has(&[one, three, newest]).await;
    let path = format!("/api/documents/{two}/versions/{newest}/");
    anna.delete(&path).await;
    has(&[one, three, newest]).await;
    rebuild(&anna, &new).await.ok();
    packed(&anna, &new).await;
    has(&[one, three, two]).await;
    restore(&[newest]).await;
    has(&[one, three, two]).await;
    queue.stop().await;
}

/// A script in a loop must not fill the list of the tasks.
#[tokio::test]
async fn an_order_that_waits_is_enough() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let one = pdf(&server, "One", anna.id).await;
    let new = bundle(&anna, &[one]).await;
    for _ in 0..3 {
        assert_eq!(rebuild(&anna, &new).await.ok()["status"], "pending");
    }
    let tasks = anna.get("/api/tasks/?task_type=build_share_link").await;
    assert_eq!(tasks.ok()["count"], 1);
}

#[tokio::test]
async fn a_missing_file_is_no_secret_gap() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let [there, gone] = [
        pdf(&server, "There", anna.id).await,
        pdf(&server, "Gone", anna.id).await,
    ];
    let original = server
        .folder
        .path()
        .join(format!("media/documents/originals/{gone:07}.pdf"));
    fs::remove_file(original).unwrap();
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[there, gone]).await;
    let failed = packed(&anna, &new).await;
    assert_eq!(failed["status"], "failed");
    let error = &failed["last_error"];
    assert_eq!(error["exception_type"], "FileMissing");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains(&format!("document {gone} ")), "{message}");
    let folder = server.folder.path().to_str().unwrap();
    let (status, text) = seen(&server, &new).await;
    assert_eq!(status, 503);
    for text in [message, &text] {
        assert!(
            !text.contains(folder) && !text.contains("originals"),
            "{text}"
        );
    }
    assert!(zip_files(&server).is_empty());
    let task = anna.get("/api/tasks/?task_type=build_share_link").await;
    assert_eq!(task.results()[0]["status"], "failure");
    let other = server.user("other", &SHARES).await;
    let visible = other.get("/api/tasks/?task_type=build_share_link").await;
    assert_eq!(visible.results(), task.results());
    assert!(!visible.text.contains(message));
    assert_eq!(
        visible.results()[0]["result_data"]["error_message"],
        "Cannot pack the ZIP file. The bundle shows the reason."
    );

    store(&server, &format!("originals/{gone:07}.pdf"), "found again");
    rebuild(&anna, &new).await.ok();
    let ready = packed(&anna, &new).await;
    assert_eq!(
        (&ready["status"], &ready["last_error"]),
        (&json!("ready"), &Value::Null)
    );
    queue.stop().await;
}

#[tokio::test]
async fn the_creator_loses_access_while_the_worker_waits_for_the_disk() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let berta = server.user("berta", &SHARES).await;
    let doc = pdf(&server, "The contract", berta.id).await;
    let path = format!("/api/documents/{doc}/");
    berta
        .send(
            "PATCH",
            &path,
            json!({ "set_permissions": grants(&[anna.id], &[]) }),
        )
        .await
        .ok();
    let new = bundle(&anna, &[doc]).await;
    // The worker has read the permissions but cannot open the draft yet.
    let lock = server.imports.media().lock(Duration::from_secs(2)).unwrap();
    let queue = Queue::start(&server).await;
    server
        .test
        .wait_for(1, "depaper_share_link_bundles WHERE status = 'processing'")
        .await;
    server
        .test
        .sql("UPDATE depaper_object_user_grants SET can_view = false")
        .await;
    version(&server, doc).await;
    drop(lock);
    let failed = packed(&anna, &new).await;
    assert_eq!(failed["last_error"]["exception_type"], "PermissionDenied");
    assert_eq!(seen(&server, &new).await.0, 503);
    queue.stop().await;
}

#[tokio::test]
async fn a_hidden_version_in_the_trash_is_skipped_when_rebuilding() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let berta = server.user("berta", &SHARES).await;
    let own = pdf(&server, "One", anna.id).await;
    let doc = pdf(&server, "Two", berta.id).await;
    let pinned = version(&server, doc).await;
    let path = format!("/api/documents/{doc}/");
    berta
        .send(
            "PATCH",
            &path,
            json!({ "set_permissions": grants(&[anna.id], &[]) }),
        )
        .await
        .ok();
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[own, pinned]).await;
    packed(&anna, &new).await;
    berta.delete(&format!("{path}versions/{pinned}/")).await;
    berta
        .send(
            "PATCH",
            &path,
            json!({ "set_permissions": grants(&[], &[]) }),
        )
        .await
        .ok();
    rebuild(&anna, &new).await.ok();
    assert_eq!(packed(&anna, &new).await["status"], "ready");
    assert_eq!(
        contents(&files(&server, &new).await),
        [format!("original {own}")]
    );
    queue.stop().await;
}

#[tokio::test]
async fn purging_an_unshared_version_keeps_the_snapshot() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let doc = pdf(&server, "One", anna.id).await;
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[doc]).await;
    packed(&anna, &new).await;
    let before = visit(&server, &new).await.content;
    queue.stop().await;
    let middle = version(&server, doc).await;
    version(&server, doc).await;
    anna.delete(&format!("/api/documents/{doc}/versions/{middle}/"))
        .await;
    anna.send("POST", "/api/trash/", json!({"action":"empty"}))
        .await
        .ok();
    let response = visit(&server, &new).await;
    assert_eq!(response.status, 200);
    assert_eq!(before, response.content);
}

#[tokio::test]
async fn the_creator_needs_access_at_rebuild_time() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let berta = server.user("berta", &SHARES).await;
    let admin = server.superuser("admin").await;
    let own = pdf(&server, "Own", anna.id).await;
    let of_berta = pdf(&server, "Hers", berta.id).await;
    let path = format!("/api/documents/{of_berta}/");
    let share = async |users: &[i64]| {
        let permissions = json!({ "set_permissions": grants(users, &[]) });
        berta.send("PATCH", &path, permissions).await.ok();
    };
    share(&[anna.id]).await;
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[own, of_berta]).await;
    packed(&anna, &new).await;
    let original = visit(&server, &new).await.content;
    let state = async || {
        let details = admin
            .get(&format!("{}?bundle_details=true", one(&new)))
            .await;
        details.ok()["bundle_details"].clone()
    };
    assert_eq!(files(&server, &new).await.len(), 2);
    let creator = json!({ "id": anna.id, "username": "anna" });
    let details = |state| json!({ "state": state, "creator": creator, "can_be_deleted": true });
    assert_eq!(state().await, details("works"));

    share(&[]).await;
    assert_eq!(visit(&server, &new).await.content, original);
    assert_eq!(state().await, details("works"));
    share(&[anna.id]).await;
    assert_eq!(files(&server, &new).await.len(), 2);
    // A change of permissions cannot alter a finished ZIP.
    berta.delete(&path).await;
    packed(&anna, &new).await;
    let can_view = async |can: bool| {
        let sql = format!("UPDATE depaper_object_user_grants SET can_view = {can}");
        server.test.sql(&sql).await;
    };
    can_view(false).await;
    assert_eq!(visit(&server, &new).await.content, original);
    can_view(true).await;
    let restore = json!({ "action": "restore", "documents": [of_berta] });
    berta.send("POST", "/api/trash/", restore).await.ok();
    packed(&anna, &new).await;
    assert_eq!(files(&server, &new).await.len(), 2);

    for change in [
        json!({ "is_active": false }),
        json!({ "user_permissions": ["view_sharelinkbundle"] }),
    ] {
        let account = format!("/api/users/{}/", anna.id);
        admin.send("PATCH", &account, change).await.ok();
        assert_eq!(visit(&server, &new).await.content, original);
        let again = json!({ "is_active": true, "user_permissions": SHARES });
        admin.send("PATCH", &account, again).await.ok();
        assert_eq!(files(&server, &new).await.len(), 2);
    }

    share(&[]).await;
    rebuild(&admin, &new).await.ok();
    let failed = packed(&admin, &new).await;
    assert_eq!(failed["last_error"]["exception_type"], "PermissionDenied");
    assert_eq!(seen(&server, &new).await.0, 503);
    share(&[anna.id]).await;
    assert_eq!(seen(&server, &new).await.0, 503);
    assert_eq!(state().await, details("failed"));
    queue.stop().await;
}

#[tokio::test]
async fn only_the_creator_and_superusers_have_a_bundle() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let berta = server.user("berta", &SHARES).await;
    let admin = server.superuser("admin").await;
    let document = pdf(&server, "Own", anna.id).await;
    let new = bundle(&anna, &[document]).await;
    let ids = async |user: &User<'_>| user.get(BUNDLES).await.ids();
    let id = new["id"].as_i64().unwrap();
    assert_eq!(
        (ids(&anna).await, ids(&berta).await, ids(&admin).await),
        (vec![id], vec![], vec![id])
    );
    berta.get(&one(&new)).await.refused(404);
    rebuild(&berta, &new).await.refused(404);
    berta.delete(&one(&new)).await.refused(404);
    let reader = server.user("reader", &["view_document"]).await;
    reader.get(BUNDLES).await.refused(403);

    let queue = Queue::start(&server).await;
    packed(&anna, &new).await;
    queue.stop().await;
    assert_eq!(zip_files(&server).len(), 1);
    assert_eq!(anna.delete(&one(&new)).await.status.as_u16(), 204);
    assert!(zip_files(&server).is_empty());
    assert_eq!(seen(&server, &new).await, (302, INVALID.into()));
    anna.delete(&one(&new)).await.refused(404);
}

#[tokio::test]
async fn a_list_finds_bundles() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let [one, two, three] = [
        pdf(&server, "One", anna.id).await,
        pdf(&server, "Two", anna.id).await,
        pdf(&server, "Three", anna.id).await,
    ];
    let always = version(&server, three).await;
    let mut made = Vec::new();
    for (documents, days) in [
        (vec![one, two], json!(30)),
        (vec![two], Value::Null),
        (vec![always], json!(1)),
    ] {
        let request = json!({ "document_ids": documents, "expiration_days": days });
        made.push(anna.create(BUNDLES, request).await["id"].as_i64().unwrap());
    }
    server
        .test
        .sql(&format!(
            "UPDATE depaper_share_link_bundles SET status = 'failed' WHERE id = {}",
            made[1]
        ))
        .await;
    for (query, expected) in [
        ("", vec![0, 1, 2]),
        ("?ordering=-created", vec![2, 1, 0]),
        ("?ordering=expiration", vec![2, 0, 1]),
        ("?ordering=status", vec![1, 0, 2]),
        ("?status=pending", vec![0, 2]),
        ("?status=pending&status=failed", vec![0, 1, 2]),
        ("?status=ready", vec![]),
        (&*format!("?documents={two}"), vec![0, 1]),
        (&*format!("?documents={one},{always}"), vec![0, 2]),
        (&*format!("?documents={three}"), vec![]),
        ("?expiration__year=1999", vec![]),
    ] {
        let found = anna.get(&format!("{BUNDLES}{query}")).await.ids();
        let expected: Vec<_> = expected
            .into_iter()
            .map(|place: usize| made[place])
            .collect();
        assert_eq!(found, expected, "{query}");
    }
    anna.get(&format!("{BUNDLES}?status=nonsense"))
        .await
        .wrong(&["status"]);
}

#[tokio::test]
async fn a_link_ends_and_its_file_goes() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let document = pdf(&server, "Own", anna.id).await;
    let queue = Queue::start(&server).await;
    let request = json!({ "document_ids": [document], "expiration_days": 1 });
    let old = anna.create(BUNDLES, request).await;
    let new = bundle(&anna, &[document]).await;
    for bundle in [&old, &new] {
        packed(&anna, bundle).await;
    }
    queue.stop().await;
    server
        .test
        .sql(&format!(
            "UPDATE depaper_share_link_bundles SET expires_at = 1000000 WHERE id = {}",
            old["id"]
        ))
        .await;
    assert_eq!(seen(&server, &old).await, (302, EXPIRED.into()));
    let archive = &server.test.archive;
    assert_eq!(archive.remove_expired_bundles().await.unwrap(), 1);
    assert_eq!(archive.remove_expired_bundles().await.unwrap(), 0);
    assert_eq!(seen(&server, &old).await, (302, INVALID.into()));
    // The request of another user removes what an ended server has left.
    let third = bundle(&anna, &[document]).await;
    anna.delete(&one(&third)).await;
    assert_eq!(
        zip_files(&server),
        [format!("{}.zip", new["slug"].as_str().unwrap())]
    );
    assert_eq!(files(&server, &new).await.len(), 1);
}

#[tokio::test]
async fn only_an_explicit_rebuild_reopens_a_quarantined_address() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &SHARES).await;
    let one = pdf(&server, "One", anna.id).await;
    let two = pdf(&server, "Two", anna.id).await;
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[one, two]).await;
    packed(&anna, &new).await;
    server
        .test
        .sql("UPDATE depaper_share_link_bundles SET packing = 0, file_checksum = NULL")
        .await;
    assert_eq!(seen(&server, &new).await.0, 503);
    server
        .test
        .sql(
            r#"UPDATE depaper_share_link_bundles SET status = 'failed', file_path = NULL,
        last_error = '{"exception_type":"QuarantinedBundle"}'"#,
        )
        .await;
    server.test.archive.order_waiting_bundles().await.unwrap();
    anna.delete(&format!("/api/documents/{one}/")).await;
    anna.send("POST", "/api/trash/", json!({"action":"empty"}))
        .await
        .ok();
    let blocked = packed(&admin, &new).await;
    assert_eq!(blocked["last_error"]["exception_type"], "QuarantinedBundle");
    assert!(
        blocked["last_error"]["message"]
            .as_str()
            .unwrap()
            .contains("rebuild")
    );
    assert_eq!(seen(&server, &new).await.0, 503);
    assert_eq!(rebuild(&admin, &new).await.ok()["slug"], new["slug"]);
    assert_eq!(packed(&admin, &new).await["status"], "ready");
    assert_eq!(
        contents(&files(&server, &new).await),
        [format!("original {two}")]
    );
    queue.stop().await;
}

#[tokio::test]
async fn a_failure_from_an_older_installation_does_not_show_paths() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let document = pdf(&server, "One", anna.id).await;
    let new = bundle(&anna, &[document]).await;
    let error = json!({
        "message": "Could not read /private/contract.pdf",
        "exception_type": "/private/script",
        "timestamp": "/private/path",
    });
    server.test.sql(&format!(
        "UPDATE depaper_share_link_bundles SET packing = 0, status = 'failed', last_error = '{error}'"
    )).await;
    let failed = packed(&anna, &new).await;
    assert!(!failed.to_string().contains("/private/"));
    assert_eq!(failed["last_error"]["exception_type"], "PackingError");
    assert_eq!(failed["last_error"]["bundle_id"], new["id"]);
}

#[tokio::test]
async fn a_replacement_does_not_go_with_the_bundle() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let document = pdf(&server, "One", anna.id).await;
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[document]).await;
    packed(&anna, &new).await;
    queue.stop().await;
    let name = format!("share_link_bundles/{}", zip_files(&server)[0]);
    let path = server.folder.path().join("media/documents").join(&name);
    store(&server, &name, "unrelated");
    assert_eq!(anna.delete(&one(&new)).await.status.as_u16(), 204);
    assert_eq!(fs::read_to_string(path).unwrap(), "unrelated");
}

#[tokio::test]
async fn another_file_does_not_go_out() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let document = pdf(&server, "Own", anna.id).await;
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[document]).await;
    packed(&anna, &new).await;
    let name = format!("share_link_bundles/{}", zip_files(&server)[0]);
    let path = server.folder.path().join("media/documents").join(&name);
    let same_size = fs::read(&path).unwrap().len();
    store(&server, &name, &"x".repeat(same_size));
    assert_eq!(seen(&server, &new).await.0, 503);
    store(&server, &name, "an unfinished ZIP file");
    assert_eq!(seen(&server, &new).await.0, 503);
    fs::remove_file(server.folder.path().join("media/documents").join(name)).unwrap();
    assert_eq!(seen(&server, &new).await.0, 503);
    rebuild(&anna, &new).await.ok();
    packed(&anna, &new).await;
    assert_eq!(files(&server, &new).await.len(), 1);
    queue.stop().await;
}

/// Joining documents writes the newest version into the row of the bundle, and the ZIP file
/// still has the one from before.
#[tokio::test]
async fn a_version_that_is_gone_for_good_is_in_no_file_after_a_join() {
    purge_after_join(false).await;
}

#[tokio::test]
async fn purging_the_version_pinned_by_a_join_retires_the_old_snapshot() {
    purge_after_join(true).await;
}

async fn purge_after_join(purge_pin: bool) {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let [root, other] = [
        pdf(&server, "Root", anna.id).await,
        pdf(&server, "Other", anna.id).await,
    ];
    let packed_version = version(&server, root).await;
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[root]).await;
    packed(&anna, &new).await;
    let content = format!("original {packed_version}");
    assert_eq!(contents(&files(&server, &new).await), [&*content]);
    let pinned = version(&server, root).await;
    let request = json!({ "documents": [root, other], "root_document_id": root });
    let join = anna.send("POST", "/api/documents/merge_as_versions/", request);
    join.await.ok();
    for _ in 0..600 {
        let document = anna.get(&format!("/api/documents/{root}/")).await;
        if document.ok()["versions"].as_array().unwrap().len() == 4 {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    // Nobody packs it again now, so everything that follows is the work of the request.
    queue.stop().await;
    let removed = if purge_pin { pinned } else { packed_version };
    let path = format!("/api/documents/{root}/versions/{removed}/");
    anna.delete(&path).await;
    let empty = json!({ "action": "empty" });
    anna.send("POST", "/api/trash/", empty).await.ok();
    let (status, text) = seen(&server, &new).await;
    assert_eq!(status, 202, "{text}");
    assert!(zip_files(&server).is_empty());
}

/// The address is a secret between the creator and those who got it.
#[tokio::test]
async fn no_list_shows_the_address_to_others() {
    let server = server().await;
    let anna = server.user("anna", &SHARES).await;
    let ben = server.user("ben", &SHARES).await;
    // Everybody sees a document without an owner.
    let one_for_all = {
        let id = NewDocument::titled("One")
            .insert(&server.test.database)
            .await;
        store(&server, &format!("originals/{id:07}.pdf"), "x");
        id
    };
    let queue = Queue::start(&server).await;
    let new = bundle(&anna, &[one_for_all]).await;
    packed(&anna, &new).await;
    queue.stop().await;
    let slug = new["slug"].as_str().unwrap();
    assert!(anna.get(BUNDLES).await.text.contains(slug));
    let history = format!("/api/documents/{one_for_all}/history/");
    let links = format!("/api/documents/{one_for_all}/share_links/");
    for path in [
        BUNDLES,
        "/api/tasks/",
        "/api/share_links/",
        &history,
        &links,
    ] {
        assert!(!ben.get(path).await.text.contains(slug), "{path}");
    }
    for path in ["/api/tasks/", &history] {
        assert!(!anna.get(path).await.text.contains(slug), "{path}");
    }
}
