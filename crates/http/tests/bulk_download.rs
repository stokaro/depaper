//! The files of many documents as one ZIP file: the checks of #95.

mod common;
#[path = "common/zip.rs"]
mod zip;

use std::collections::BTreeMap;
use std::fs;

use axum::body::Body;
use axum::http::{Request, Version};
use axum::response::Response;
use common::browser::{Browser, LOGIN};
use common::{Answer, NewDocument, NewFile, Server, TestDatabase, User, grants};
use depaper_core::{Date, Month};
use depaper_database::System;
use depaper_storage::Folder;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use zip::files_in_zip;

const DOWNLOAD: &str = "/api/documents/bulk_download/";

async fn server() -> Server {
    let mut server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let scratch = server.folder.path().join("scratch");
    server.restart(&[("PAPERLESS_SCRATCH_DIR", scratch.to_str().unwrap())]);
    server
}

fn store(server: &Server, name: &str, content: impl AsRef<[u8]>) {
    let path = server.folder.path().join("media/documents").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// A document with its original, and with an archive file if it is a picture.
async fn document(server: &Server, title: &str, mime_type: &str) -> i64 {
    let new = NewDocument {
        created: Date::from_calendar_date(2026, Month::May, 4).unwrap(),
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
        "text/plain" => "txt",
        _ => "pdf",
    };
    let original = format!("originals/{id:07}.{extension}");
    store(server, &original, format!("original {id}"));
    if new.file.has_archive_file {
        let archive = format!("archive/{id:07}.pdf");
        store(server, &archive, format!("archive {id}"));
    }
    id
}

async fn download(user: &User<'_>, request: Value) -> Answer {
    user.send("POST", DOWNLOAD, request).await
}

fn zipped(answer: &Answer) -> BTreeMap<String, String> {
    answer.ok();
    assert_eq!(answer.header("content-type"), "application/zip");
    let name = "attachment; filename=\"documents.zip\"";
    assert_eq!(answer.header("content-disposition"), name);
    files_in_zip(&answer.content)
}

fn expected(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    let files = files.iter();
    files
        .map(|(name, content)| ((*name).into(), (*content).into()))
        .collect()
}

#[tokio::test]
async fn a_user_chooses_the_files() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let scan = document(&server, "Scan", "image/png").await;
    let note = document(&server, "Note", "text/plain").await;
    let ids = [note, scan];
    let archive = expected(&[
        ("2026-05-04 Note.txt", "original 2"),
        ("2026-05-04 Scan.pdf", "archive 1"),
    ]);
    let originals = expected(&[
        ("2026-05-04 Note.txt", "original 2"),
        ("2026-05-04 Scan.png", "original 1"),
    ]);
    let both = expected(&[
        ("archive/2026-05-04 Scan.pdf", "archive 1"),
        ("originals/2026-05-04 Note.txt", "original 2"),
        ("originals/2026-05-04 Scan.png", "original 1"),
    ]);
    for (content, files) in [
        (json!({}), &archive),
        (json!({ "content": "archive" }), &archive),
        (json!({ "content": "originals" }), &originals),
        (json!({ "content": "both" }), &both),
    ] {
        for selection in [
            json!({ "documents": ids }),
            json!({ "all": true, "filters": {} }),
        ] {
            let mut request = content.clone();
            let fields = selection.as_object().unwrap().clone();
            request.as_object_mut().unwrap().extend(fields);
            let answer = download(&anna, request).await;
            assert_eq!(zipped(&answer), *files, "{content}");
        }
    }
    let one = json!({ "all": true, "filters": { "title__icontains": "scan" } });
    assert_eq!(zipped(&download(&anna, one).await).len(), 1);
    for nothing in [
        json!({ "documents": [] }),
        json!({ "all": true, "filters": {}, "excluded_documents": ids }),
    ] {
        assert_eq!(zipped(&download(&anna, nothing).await), expected(&[]));
    }
}

#[tokio::test]
async fn a_user_chooses_how_the_files_are_packed() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let id = document(&server, "Note", "text/plain").await;
    let text = "The same words again. ".repeat(2_000);
    store(&server, &format!("originals/{id:07}.txt"), &text);
    // The numbers are those of the ZIP format.
    for (compression, method) in [
        (json!({}), 0),
        (json!({ "compression": "none" }), 0),
        (json!({ "compression": "deflated" }), 8),
        (json!({ "compression": "bzip2" }), 12),
        (json!({ "compression": "lzma" }), 14),
    ] {
        let mut request = compression.clone();
        request["documents"] = json!([id]);
        let answer = download(&anna, request).await;
        assert_eq!(zipped(&answer), expected(&[("2026-05-04 Note.txt", &text)]));
        assert_eq!(answer.content[8..10], [method, 0], "{compression}");
        let is_small = answer.content.len() < text.len() / 10;
        assert_eq!(is_small, method != 0, "{compression}");
    }
    // A large file keeps the method the caller chose.
    let text = "0123456789".repeat(100_000);
    store(&server, &format!("originals/{id:07}.txt"), &text);
    let answer = download(&anna, json!({ "documents": [id] })).await;
    assert_eq!(answer.content[8..10], [0, 0]);
    assert!(answer.content.len() > text.len());
    assert_eq!(zipped(&answer), expected(&[("2026-05-04 Note.txt", &text)]));
    for accept in ["application/json; version=10", "application/zip", "*/*"] {
        let call = anna.request("POST", DOWNLOAD);
        let call = call.json(&json!({ "documents": [id] }));
        zipped(&call.header("accept", accept).send().await);
    }
    for (field, value) in [("content", "x"), ("compression", "zip")] {
        let request = json!({ "documents": [id], field: value });
        download(&anna, request).await.wrong(&[field]);
    }
}

#[tokio::test]
async fn each_file_has_its_own_name() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_document"]).await;
    let bank = json!({ "name": "Bank" });
    let bank = admin.create("/api/correspondents/", bank).await["id"].clone();
    for title in ["Rent", "rent", "Rent"] {
        document(&server, title, "application/pdf").await;
    }
    let names = async |user: &User<'_>, follow_formatting: bool| {
        let request = json!({
            "all": true, "filters": {}, "follow_formatting": follow_formatting
        });
        let files = zipped(&download(user, request).await);
        files.into_keys().collect::<Vec<_>>()
    };
    let usual = [
        "2026-05-04 Rent.pdf",
        "2026-05-04 Rent_02.pdf",
        "2026-05-04 rent_01.pdf",
    ];
    assert_eq!(names(&admin, false).await, usual);

    // An old installation can have such paths, and Windows cannot write them.
    let paths = format!(
        "UPDATE depaper_document_files SET original_path = '2026/B\u{e4}nk Inc. /Rent.pdf' WHERE id = 1; \
         UPDATE depaper_document_files SET original_path = 'a:b/c\\d \"e\"?.p|df' WHERE id = 2; \
         UPDATE depaper_documents SET correspondent_id = {bank} WHERE id = 1"
    );
    server.test.sql(&paths).await;
    store(
        &server,
        "originals/2026/B\u{e4}nk Inc. /Rent.pdf",
        "original 1",
    );
    store(&server, "originals/a:b/c\\d \"e\"?.p|df", "original 2");
    let paths = [
        "0000003.pdf",
        "2026/B\u{e4}nk Inc/Rent.pdf",
        "a-b/c-d -e--.p-df",
    ];
    assert_eq!(names(&admin, true).await, paths);
    let usual = [
        "2026-05-04 Bank Rent.pdf",
        "2026-05-04 Rent.pdf",
        "2026-05-04 rent.p-df",
    ];
    assert_eq!(names(&admin, false).await, usual);
    // The path has the name of a correspondent that this user cannot see. The
    // documents without an owner could have such names too.
    let usual = [
        "2026-05-04 Rent.pdf",
        "2026-05-04 Rent_01.pdf",
        "2026-05-04 rent.p-df",
    ];
    assert_eq!(names(&anna, true).await, usual);

    // A ZIP file has at most 64 folders in each other here.
    let deep = "a/".repeat(70) + "b.pdf";
    let path = format!("UPDATE depaper_document_files SET original_path = '{deep}' WHERE id = 3");
    server.test.sql(&path).await;
    store(&server, &format!("originals/{deep}"), "original 3");
    assert!(
        names(&admin, true)
            .await
            .contains(&"document-3.pdf".to_owned())
    );
}

#[tokio::test]
async fn the_newest_version_counts() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document(&server, "Rent", "application/pdf").await;
    let database = &server.test.database;
    let newest = NewFile::default().insert_version(database, id).await;
    store(&server, &format!("originals/{newest:07}.pdf"), "newest");
    let answer = download(&admin, json!({ "documents": [id] })).await;
    assert_eq!(
        zipped(&answer),
        expected(&[("2026-05-04 Rent.pdf", "newest")])
    );
    // A version is no document.
    let request = json!({ "documents": [newest] });
    download(&admin, request).await.wrong(&["documents"]);
}

#[tokio::test]
async fn one_hidden_document_is_enough_to_refuse_all() {
    let server = server().await;
    let anna = server
        .user("anna", &["view_document", "change_document"])
        .await;
    let berta = server.user("berta", &["view_document"]).await;
    let own = document(&server, "Own", "application/pdf").await;
    let hidden = document(&server, "Hidden", "application/pdf").await;
    let owner = format!(
        "UPDATE depaper_documents SET owner_id = {} WHERE id = {hidden}",
        anna.id
    );
    server.test.sql(&owner).await;
    let both = json!({ "documents": [own, hidden] });
    download(&berta, both.clone()).await.refused(403);
    assert_eq!(zipped(&download(&anna, both.clone()).await).len(), 2);
    // A filter finds only what the user can see.
    let all = json!({ "all": true, "filters": {} });
    assert_eq!(zipped(&download(&berta, all).await).len(), 1);
    let share = json!({ "set_permissions": grants(&[berta.id], &[]) });
    let path = format!("/api/documents/{hidden}/");
    anna.send("PATCH", &path, share).await.ok();
    assert_eq!(zipped(&download(&berta, both.clone()).await).len(), 2);

    for wrong in [
        json!([own, 99]),
        json!([own, own]),
        json!([99, 99]),
        json!("x"),
    ] {
        let request = json!({ "documents": wrong });
        download(&berta, request).await.wrong(&["documents"]);
    }
    let trash = format!("UPDATE depaper_documents SET deleted_at = 1 WHERE id = {own}");
    server.test.sql(&trash).await;
    download(&anna, both.clone()).await.wrong(&["documents"]);
    let other = server.user("other", &["change_document"]).await;
    // Also without any document, because the account may see none at all.
    for request in [both.clone(), json!({ "documents": [] })] {
        download(&other, request).await.refused(403);
    }
    server.post(DOWNLOAD, &both).send().await.refused(401);
}

#[tokio::test]
async fn a_wrong_request_gets_no_file() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let id = document(&server, "Rent", "application/pdf").await;
    assert_eq!(download(&anna, json!({})).await.status.as_u16(), 400);
    for (field, value) in [
        ("content", "everything"),
        ("compression", "best"),
        ("follow_formatting", "maybe"),
    ] {
        let mut request = json!({ "documents": [id] });
        request[field] = value.into();
        download(&anna, request).await.wrong(&[field]);
    }
    anna.get(DOWNLOAD).await.refused(405);
}

/// paperless-ngx or somebody else can have put another file there.
#[tokio::test]
async fn after_a_takeover_only_known_files_count() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let known = document(&server, "Known", "application/pdf").await;
    let other = document(&server, "Other", "application/pdf").await;
    let media = server.imports.media();
    let checksum = media.checksum(Folder::Originals, &format!("{known:07}.pdf"));
    let checksum = checksum.unwrap().sha256;
    let notes = format!(
        "UPDATE depaper_installation SET takeover = 'finished'; \
         UPDATE depaper_document_files SET checksum = '{checksum}' WHERE id = {known}"
    );
    server.test.sql(&notes).await;
    let request = json!({ "documents": [known, other] });
    let files = zipped(&download(&admin, request).await);
    assert_eq!(files["2026-05-04 Known.pdf"], "original 1");
    let list = &files["missing-files.txt"];
    assert!(list.ends_with("2026-05-04 Other.pdf\n"), "{list}");
    assert_eq!(files.len(), 2);
}

#[tokio::test]
async fn a_list_names_the_files_that_are_missing() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let scan = document(&server, "Scan", "image/png").await;
    let note = document(&server, "Note", "text/plain").await;
    let remove = |name: &str| {
        let folder = server.folder.path().join("media/documents");
        fs::remove_file(folder.join(name)).unwrap();
    };
    remove("archive/0000001.pdf");
    let both = json!({ "documents": [scan, note], "content": "both" });
    let request = admin.request("POST", DOWNLOAD).json(&both);
    let files = zipped(&request.header("accept-language", "de").send().await);
    let names: Vec<_> = files.keys().map(String::as_str).collect();
    let expected = [
        "missing-files.txt",
        "originals/2026-05-04 Note.txt",
        "originals/2026-05-04 Scan.png",
    ];
    assert_eq!(names, expected);
    let list = &files["missing-files.txt"];
    let line = "\n\nDokument 1: archive/2026-05-04 Scan.pdf\n";
    assert!(list.ends_with(line), "{list}");
    assert!(!list.contains("0000001"), "{list}");

    // An empty ZIP file would hide that everything is missing.
    let archive = json!({ "documents": [scan] });
    download(&admin, archive).await.refused(404);
    remove("originals/0000001.png");
    remove("originals/0000002.txt");
    download(&admin, both).await.refused(404);
}

/// The interface sends a form, so that the browser saves the file without a script. Such a
/// form has the CSRF token in a field, because it cannot have the header.
#[tokio::test]
async fn a_form_of_the_interface_has_the_token_in_a_field() {
    let server = server().await;
    let anna = server.user("anna", &["view_document", "add_tag"]).await;
    let scan = document(&server, "Scan", "image/png").await;
    let note = document(&server, "Note", "text/plain").await;
    let browser = Browser::new(&server);
    browser.sign_in(LOGIN, "anna", &anna.password).await;
    let token = browser.cookie("csrftoken").unwrap();
    let ids = [scan.to_string(), note.to_string()];
    let some = [
        ("documents", &*ids[0]),
        ("documents", &*ids[1]),
        ("content", "both"),
    ];
    let whole_list = [
        ("all", "true"),
        ("filters", r#"{"title__icontains":"scan"}"#),
        ("excluded_documents", &*ids[1]),
        ("follow_formatting", "true"),
    ];
    // A browser sends this for a form.
    let accept = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";
    let own = "http://depaper.test";
    let send = async |fields: &[(&str, &str)], token: &str, origin: &str| {
        let fields = [fields, &[("csrfmiddlewaretoken", token)]].concat();
        let call = browser.request("POST", DOWNLOAD).form(&fields);
        call.header("origin", origin)
            .header("accept", accept)
            .send()
            .await
    };
    assert_eq!(zipped(&send(&some, &token, own).await).len(), 3);
    let expected = expected(&[("2026-05-04 Scan.pdf", "archive 1")]);
    assert_eq!(zipped(&send(&whole_list, &token, own).await), expected);
    // The interface reads this in a frame.
    let wrong = send(&[("documents", "99")], &token, own).await;
    wrong.wrong(&["documents"]);
    assert_eq!(wrong.header("content-type"), "application/json");
    assert_eq!(wrong.header("x-frame-options"), "SAMEORIGIN");

    for (token, origin) in [
        ("", own),
        ("x", own),
        (&*token, "http://evil.test"),
        (&*token, "https://depaper.test"),
        (&*token, "null"),
    ] {
        send(&some, token, origin).await.refused(403);
    }
    // A proxy with a sign-in of its own can add this. It is no credential here.
    let both = [&some[..], &[("csrfmiddlewaretoken", &*token)]].concat();
    let call = browser.request("POST", DOWNLOAD).form(&both);
    zipped(&call.header("authorization", "Bearer x").send().await);

    let form = |method, path| browser.request(method, path).form(&some);
    form("POST", DOWNLOAD).send().await.refused(403);
    // A header that is wrong stays wrong.
    let call = browser.request("POST", DOWNLOAD).form(&both);
    call.header("x-csrftoken", "x").send().await.refused(403);
    // Without a session, the token is of no use.
    let stranger = server.request("POST", DOWNLOAD).form(&both);
    let cookie = format!("csrftoken={token}");
    stranger.header("cookie", cookie).send().await.refused(401);
}

#[tokio::test]
async fn a_filtered_list_in_a_form_can_span_several_pages() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    for _ in 0..61 {
        document(&server, "Rent", "text/plain").await;
    }
    document(&server, "Food", "text/plain").await;
    let fields = [
        ("all", "true"),
        ("filters", r#"{"title__icontains":"rent"}"#),
        ("excluded_documents", "3"),
    ];
    let answer = anna.request("POST", DOWNLOAD).form(&fields).send().await;
    let files = zipped(&answer);
    assert_eq!(files.len(), 60);
    assert!(!files.values().any(|text| text == "original 3"));
    assert_eq!(files["2026-05-04 Rent_59.txt"], "original 61");
}

#[tokio::test]
async fn the_report_keeps_its_name_and_uses_the_requested_compression() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let present = document(&server, "Present", "text/plain").await;
    let missing = document(&server, "Missing", "text/plain").await;
    server
        .test
        .sql("UPDATE depaper_document_files SET original_path = 'missing-files.txt' WHERE id = 1")
        .await;
    store(&server, "originals/missing-files.txt", "a document");
    fs::remove_file(
        server
            .folder
            .path()
            .join("media/documents/originals/0000002.txt"),
    )
    .unwrap();
    let request =
        json!({"documents":[present,missing],"follow_formatting":true,"compression":"bzip2"});
    let answer = download(&admin, request).await;
    let files = zipped(&answer);
    assert!(
        files["missing-files.txt"].contains("Document 2:"),
        "{files:?}"
    );
    assert_eq!(files["missing-files_01.txt"], "a document");
    let headers: Vec<_> = answer
        .content
        .windows(10)
        .filter(|header| header.starts_with(b"PK\x03\x04"))
        .map(|header| header[8])
        .collect();
    assert_eq!(headers, [12, 12]);
}

#[tokio::test]
async fn both_lost_files_remain_marked_after_a_takeover() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let scan = document(&server, "Scan", "image/png").await;
    server.test.sql("UPDATE depaper_installation SET takeover = 'finished'; UPDATE depaper_document_files SET checksum = 'wrong', archive_checksum = 'wrong'").await;
    download(&admin, json!({"documents":[scan],"content":"both"}))
        .await
        .refused(404);
    let version = server
        .test
        .archive
        .stored_version(&server.test.system, scan, None)
        .await
        .unwrap();
    assert_eq!(version.original(), depaper_core::Location::Lost);
    assert_eq!(version.archive(), Some(depaper_core::Location::Lost));
}

#[tokio::test]
async fn a_version_trashed_during_packing_never_leaves_the_server() {
    let server = server().await;
    let reader = server.user("reader", &["view_document"]).await;
    let id = document(&server, "Rent", "application/pdf").await;
    let newest = NewFile::default()
        .insert_version(&server.test.database, id)
        .await;
    let other = document(&server, "Other", "application/pdf").await;
    let name = format!("{newest:07}.pdf");
    store(&server, &format!("originals/{name}"), "newest");
    let checksum = server
        .imports
        .media()
        .checksum(Folder::Originals, &name)
        .unwrap()
        .sha256;
    // The second file does not match. At the point where the server notes
    // this, another request has sent the first version to the trash.
    server
        .test
        .sql(&format!(
            "UPDATE depaper_installation SET takeover = 'finished';
         UPDATE depaper_document_files SET checksum = '{checksum}' WHERE id = {newest};
         CREATE TRIGGER trashed AFTER UPDATE OF lost_files ON depaper_document_files
         WHEN NEW.id = {other} BEGIN
            UPDATE depaper_document_files SET deleted_at = 1 WHERE id = {newest};
            UPDATE depaper_documents SET current_file_id = {id} WHERE id = {id};
         END"
        ))
        .await;
    let answer = download(&reader, json!({"documents":[id,other]})).await;
    answer.refused(409);
}

/// Begins a download and leaves its content for later.
async fn begin(server: &Server, user: &User<'_>, request: &Value) -> Response {
    let request = Request::post(DOWNLOAD)
        .header("host", "depaper.test")
        .header("content-type", "application/json")
        .header("authorization", format!("Token {}", user.token))
        .body(Body::from(request.to_string()));
    server.raw(request.unwrap()).await
}

#[tokio::test]
async fn the_answer_is_complete_before_the_first_byte() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document(&server, "Rent", "text/plain").await;
    let name = "originals/0000001.txt";
    let text = "rent ".repeat(200_000);
    store(&server, name, &text);
    let request = json!({ "documents": [id] });
    let answer = begin(&server, &admin, &request).await;
    assert_eq!(answer.status(), 200);
    let scratch = server.folder.path().join("scratch");
    assert_eq!(fs::read_dir(&scratch).unwrap().count(), 0);
    store(&server, name, "a later version");
    let content = answer.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(files_in_zip(&content)["2026-05-04 Rent.txt"], text);
    assert_eq!(fs::read_dir(scratch).unwrap().count(), 0);
}

#[tokio::test]
async fn a_problem_in_the_scratch_folder_gets_a_normal_error() {
    let mut server = server().await;
    let path = server.folder.path().join("a-file");
    fs::write(&path, "unchanged").unwrap();
    server.restart(&[("PAPERLESS_SCRATCH_DIR", path.to_str().unwrap())]);
    let admin = server.superuser("admin").await;
    let id = document(&server, "Rent", "text/plain").await;
    let answer = download(&admin, json!({"documents":[id]})).await;
    answer.refused(500);
    assert!(!String::from_utf8_lossy(&answer.content).contains("a-file"));
    assert_eq!(fs::read_to_string(path).unwrap(), "unchanged");
}

/// A client can tell that it received the whole file even with HTTP/1.0.
#[tokio::test]
async fn the_answer_has_the_size_of_the_finished_file() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document(&server, "Rent", "application/pdf").await;
    let request = Request::post(DOWNLOAD)
        .version(Version::HTTP_10)
        .header("host", "depaper.test")
        .header("content-type", "application/json")
        .header("authorization", format!("Token {}", admin.token))
        .body(Body::from(json!({ "documents": [id] }).to_string()));
    let answer = server.raw(request.unwrap()).await;
    assert_eq!(answer.status(), 200);
    let length = answer.headers()["content-length"]
        .to_str()
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let content = answer.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(length, content.len());
    assert_eq!(files_in_zip(&content).len(), 1);
}

#[tokio::test]
async fn only_the_frame_that_requested_the_file_gets_a_receipt() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let id = document(&server, "Rent", "text/plain").await;
    let nonce = "0123456789abcdef0123456789abcdef";
    for key in [nonce, "wrong", "1234", ""] {
        let path = format!("{DOWNLOAD}?download_id={key}");
        let answer = anna.send("POST", &path, json!({"documents":[id]})).await;
        answer.ok();
        let starts = format!("depaper_download_{nonce}=;");
        assert_eq!(answer.header("set-cookie").contains(&starts), key == nonce);
        if key == nonce {
            assert!(answer.header("set-cookie").contains("Max-Age=0"));
        }
    }
}

#[tokio::test]
async fn a_client_that_leaves_ends_the_work() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let berta = server.user("berta", &["view_document"]).await;
    let id = document(&server, "Rent", "application/pdf").await;
    let request = json!({ "documents": [id] });
    let mut running = Vec::new();
    for _ in 0..4 {
        running.push(begin(&server, &anna, &request).await);
        assert_eq!(running.last().unwrap().status(), 200);
    }
    let answer = begin(&server, &anna, &request).await;
    assert_eq!(answer.status(), 429);
    assert_eq!(answer.headers()["retry-after"], "5");
    assert_eq!(begin(&server, &berta, &request).await.status(), 200);

    running.clear();
    assert_eq!(begin(&server, &anna, &request).await.status(), 200);
    assert_eq!(
        fs::read_dir(server.folder.path().join("scratch"))
            .unwrap()
            .count(),
        0
    );
}
