//! The download, the preview and the thumbnail of a document: the checks of
//! #36.

mod common;

use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::time::{Duration, SystemTime};

use axum::body::Body;
use axum::http::Request;
use common::{NewDocument, NewFile, Server, TestDatabase, User, grants, random_password};
use depaper_core::{Date, Month};
use depaper_database::System;
use depaper_storage::Identity;
use http_body_util::BodyExt;
use serde_json::json;

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

fn store(server: &Server, name: &str, content: impl AsRef<[u8]>) {
    let path = server.folder.path().join("media/documents").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn path(id: i64, name: &str) -> String {
    format!("/api/documents/{id}/{name}")
}

fn of_type(mime_type: &str) -> NewDocument {
    NewDocument {
        file: NewFile {
            mime_type: mime_type.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[tokio::test]
async fn a_client_gets_the_archive_file_or_the_original() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let mut new = of_type("image/png");
    new.file.has_archive_file = true;
    let id = new.insert(&server.test.database).await;
    // Not valid as text, like a real picture.
    let (original, archive) = (b"\x89PNG\xff\xfe", b"%PDF \xff\xfe");
    store(&server, "originals/0000001.png", original);
    store(&server, "archive/0000001.pdf", archive);
    store(&server, "thumbnails/0000001.webp", b"RIFF");
    for name in ["download", "preview"] {
        for (query, content, media_type) in [
            ("", &archive[..], "application/pdf"),
            ("?original=true", &original[..], "image/png"),
            // Only this spelling counts, as in the reference.
            ("?original=1", archive, "application/pdf"),
            ("?original=True", archive, "application/pdf"),
        ] {
            let answer = anna.get(&path(id, &format!("{name}/{query}"))).await;
            answer.ok();
            assert_eq!(answer.content, content, "{name} {query}");
            assert_eq!(answer.header("content-type"), media_type);
            assert_eq!(answer.header("content-length"), content.len().to_string());
        }
    }
    let answer = anna.get(&path(id, "thumb/")).await;
    answer.ok();
    assert_eq!(answer.content, b"RIFF");
    assert_eq!(answer.header("content-type"), "image/webp");
    let name = "inline; filename=\"0000001.webp\"";
    assert_eq!(answer.header("content-disposition"), name);
    // Nobody knows the type before, so each wish is right.
    for accept in [
        "image/*",
        "application/pdf",
        "text/html",
        "application/json; version=9",
    ] {
        for name in ["download/", "preview/", "thumb/"] {
            let request = anna.request("GET", &path(id, name));
            request.header("accept", accept).send().await.ok();
        }
    }
    let request = anna.request("GET", &path(id, "thumb/"));
    let unknown = request.header("accept", "application/json; version=11");
    unknown.send().await.refused(406);
}

#[tokio::test]
async fn a_name_works_in_every_browser() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server
        .user("anna", &["view_document", "view_correspondent"])
        .await;
    let bank = json!({ "name": "Bänk, \"A\"" });
    let bank = admin.create("/api/correspondents/", bank).await["id"].as_i64();
    let new = NewDocument {
        created: Date::from_calendar_date(2020, Month::February, 3).unwrap(),
        correspondent: bank,
        ..NewDocument::titled("A, \"b\" \\ ü; 日本")
    };
    let id = new.insert(&server.test.database).await;
    store(&server, "originals/0000001.pdf", "x");
    let answer = admin.get(&path(id, "download/")).await;
    let simple = "2020-02-03 Bank_ -A- A_ -b- - u; .pdf";
    let exact =
        "2020-02-03%20B%C3%A4nk%2C%20-A-%20A%2C%20-b-%20-%20%C3%BC%3B%20%E6%97%A5%E6%9C%AC.pdf";
    let expected = format!("attachment; filename=\"{simple}\"; filename*=utf-8''{exact}");
    assert_eq!(answer.header("content-disposition"), expected);
    // The correspondent belongs to somebody else.
    let answer = anna.get(&path(id, "preview/")).await;
    let expected = "inline; filename=\"2020-02-03 A_ -b- - u; .pdf\"; \
                    filename*=utf-8''2020-02-03%20A%2C%20-b-%20-%20%C3%BC%3B%20%E6%97%A5%E6%9C%AC.pdf";
    assert_eq!(answer.header("content-disposition"), expected);
    let of_anna = "2020-02-03 A_ -b- - u; .pdf";
    for (query, of_admin) in [
        ("?follow_formatting=true", "0000001.pdf"),
        ("?follow_formatting=yes", "0000001.pdf"),
        ("?follow_formatting=False", simple),
        ("?follow_formatting=0", simple),
        ("?follow_formatting=", simple),
    ] {
        // The path could have the name of the correspondent.
        for (user, simple) in [(&admin, of_admin), (&anna, of_anna)] {
            let answer = user.get(&path(id, &format!("download/{query}"))).await;
            let start = format!("attachment; filename=\"{simple}\";");
            let name = answer.header("content-disposition");
            assert!(name.starts_with(&start), "{query}: {name}");
        }
    }

    let place = "UPDATE depaper_document_files SET original_path = '2018/Zähler/Rent.txt'";
    server.test.sql(place).await;
    store(&server, "originals/2018/Zähler/Rent.txt", "in a folder");
    let answer = admin
        .get(&path(id, "download/?follow_formatting=true"))
        .await;
    assert_eq!(answer.text, "in a folder");
    let expected = "attachment; filename=\"2018/Zahler/Rent.txt\"; \
                    filename*=utf-8''2018/Z%C3%A4hler/Rent.txt";
    assert_eq!(answer.header("content-disposition"), expected);
    let answer = anna.get(&path(id, "download/")).await;
    assert!(
        answer
            .header("content-disposition")
            .ends_with("%E6%9C%AC.txt")
    );

    // The path can have a label in it that the document had before.
    let removed = "UPDATE depaper_documents SET correspondent_id = NULL";
    server.test.sql(removed).await;
    for name in ["download/", "preview/"] {
        let name = format!("{name}?follow_formatting=true");
        let answer = anna.get(&path(id, &name)).await;
        let name = answer.header("content-disposition");
        assert!(name.contains("filename=\"2020-02-03 A_"), "{name}");
        assert!(!name.contains("Rent"), "{name}");
    }

    // After a way back, paperless-ngx has put a new title into the path. The
    // document in Depaper still has the old one, and also its readers.
    let followed = "UPDATE depaper_document_files SET has_followed_path = TRUE";
    server.test.sql(followed).await;
    for name in ["download/", "preview/"] {
        let answer = admin
            .get(&path(id, &format!("{name}?follow_formatting=true")))
            .await;
        assert_eq!(answer.text, "in a folder");
        let name = answer.header("content-disposition");
        assert!(name.contains("filename=\"2020-02-03 A_"), "{name}");
        assert!(!name.contains("Rent"), "{name}");
    }
}

#[tokio::test]
async fn the_ocr_editor_gets_the_selected_picture_only() {
    let server = server().await;
    let anna = server
        .user("anna", &["view_document", "view_ocrtemplate"])
        .await;
    let db = &server.test.database;
    let entry = of_type("image/png");
    let id = entry.insert(db).await;
    let version = entry.file.insert_version(db, id).await;
    let other = entry.insert(db).await;
    for file in [id, version, other] {
        store(
            &server,
            &format!("originals/{file:07}.png"),
            format!("picture {file}"),
        );
    }
    let base = format!("/api/ocr_templates/document-page-image/{id}");
    for (query, expected) in [(String::new(), version), (format!("?version={id}"), id)] {
        let page = anna.get(&format!("{base}/1/{query}")).await;
        page.ok();
        assert_eq!(page.content, format!("picture {expected}").as_bytes());
        assert!(page.headers.get("content-disposition").is_none());
        assert_eq!(page.header("content-type"), "image/png");
    }
    for path in ["2/".to_owned(), format!("1/?version={other}")] {
        assert_eq!(anna.get(&format!("{base}/{path}")).await.status, 404);
    }
    let body = json!({"document":id,"zone":{"width":2,"height":3}});
    let url = format!("/api/ocr_templates/test-zone/?version={other}");
    assert_eq!(anna.send("POST", &url, body).await.status, 404);
}

#[tokio::test]
async fn a_client_chooses_a_version() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let database = &server.test.database;
    let first = NewDocument::default().insert(database).await;
    let second = NewFile::default().insert_version(database, first).await;
    let third = NewFile::default().insert_version(database, first).await;
    let other = NewDocument::default().insert(database).await;
    for id in [first, second, third, other] {
        store(
            &server,
            &format!("originals/{id:07}.pdf"),
            format!("file {id}"),
        );
        store(
            &server,
            &format!("thumbnails/{id:07}.webp"),
            format!("file {id}"),
        );
    }
    let trash = format!(
        "UPDATE depaper_document_files SET deleted_at = 1 WHERE id = {third}; \
         UPDATE depaper_documents SET current_file_id = {second} WHERE id = {first}"
    );
    server.test.sql(&trash).await;
    for name in ["download/", "preview/", "thumb/"] {
        for (id, query, expected) in [
            (first, String::new(), second),
            (first, "?version=".into(), second),
            (first, format!("?version={first}"), first),
            (first, format!("?version={second}"), second),
            (second, String::new(), second),
            (second, format!("?version={first}"), first),
            // An entry of the trash.
            (third, String::new(), third),
        ] {
            let answer = admin.get(&path(id, &format!("{name}{query}"))).await;
            answer.ok();
            assert_eq!(answer.text, format!("file {expected}"), "{name}{query}");
        }
        for (id, query) in [
            (first, format!("?version={third}")),
            (third, format!("?version={third}")),
            (first, format!("?version={other}")),
            (first, "?version=99".into()),
            (first, "?version=abc".into()),
            (first, "?version=-1".into()),
            (first, "?version=99999999999999999999".into()),
            (99, String::new()),
        ] {
            let answer = admin.get(&path(id, &format!("{name}{query}"))).await;
            answer.refused(404);
        }
    }
}

/// The last start has not found the file, and something else is at its place.
#[tokio::test]
async fn a_lost_file_looks_like_a_missing_one() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let mut new = of_type("image/png");
    new.file.has_archive_file = true;
    let id = new.insert(&server.test.database).await;
    let get = async |name: &str| anna.get(&path(id, name)).await;
    let missing = get("download/").await;
    missing.refused(404);
    store(&server, "originals/0000001.png", "secret");
    store(&server, "archive/0000001.pdf", "secret");
    store(&server, "thumbnails/0000001.webp", "secret");
    let files = [
        ("original", "download/?original=true"),
        ("archive", "download/"),
        ("thumbnail", "thumb/"),
    ];
    for (lost, _) in files {
        let mark = format!("UPDATE depaper_document_files SET lost_files = '{lost}'");
        server.test.sql(&mark).await;
        for (name, address) in files {
            let answer = get(address).await;
            if name == lost {
                answer.refused(404);
                assert_eq!(answer.text, missing.text, "{name}");
            } else {
                answer.ok();
            }
        }
    }
    let all = "UPDATE depaper_document_files SET lost_files = 'original,archive,thumbnail'";
    server.test.sql(all).await;
    for (_, address) in files {
        get(address).await.refused(404);
    }
}

const FILES: [(&str, &str); 3] = [
    ("originals/0000001.txt", "download/?original=true"),
    ("archive/0000001.pdf", "download/"),
    ("thumbnails/0000001.webp", "thumb/"),
];

/// A document with the notes about its three files, each with the content
/// "right".
async fn with_notes(server: &Server) -> i64 {
    let mut new = of_type("text/plain");
    new.file.has_archive_file = true;
    let id = new.insert(&server.test.database).await;
    let identities = FILES.map(|(name, _)| {
        store(server, name, "right");
        identity(server, name)
    });
    // Calculated with another program.
    let checksum = "27042f4e6eca7d0b2a7ee4026df2ecfa51d3339e6d122aa099118ecd8563bad9";
    let known = format!(
        "INSERT INTO depaper_file_identities (file_id, original, archive, thumbnail, \
         thumbnail_checksum) VALUES ({id}, '{}', '{checksum}'); \
         UPDATE depaper_document_files SET checksum = '{checksum}', archive_checksum = '{checksum}'",
        identities.join("', '")
    );
    server.test.sql(&known).await;
    id
}

fn identity(server: &Server, name: &str) -> String {
    let path = server.folder.path().join("media/documents").join(name);
    let identity = Identity::of(&fs::metadata(path).unwrap());
    identity.as_str().to_owned()
}

/// paperless-ngx or somebody else has put another file there since the last
/// start.
#[tokio::test]
async fn after_a_takeover_only_known_files_are_sent() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let id = with_notes(&server).await;
    let folder = server.folder.path().join("media/documents");
    // The last one is an archive beside old data that nobody has decided about.
    let states = [
        "takeover = 'finished'",
        "takeover = 'declined'",
        "takeover = NULL, old_installation_seen = 'x'",
    ];
    for ((name, address), state) in FILES
        .into_iter()
        .zip(states)
        .chain(FILES.into_iter().rev().zip(states))
    {
        let state = format!("UPDATE depaper_installation SET {state}");
        server.test.sql(&state).await;
        let get = async || anna.get(&path(id, address)).await;
        assert_eq!(get().await.text, "right");

        // Another time, but the right content.
        let file = File::options().write(true).open(folder.join(name));
        let time = SystemTime::UNIX_EPOCH;
        file.unwrap().set_modified(time).unwrap();
        // Sending does not depend on the note about it.
        let refuse = "CREATE TRIGGER refuse BEFORE INSERT ON depaper_file_identities \
                      BEGIN SELECT RAISE(ABORT, 'refused'); END";
        server.test.sql(refuse).await;
        assert_eq!(get().await.text, "right", "{name}");
        server.test.sql("DROP TRIGGER refuse").await;
        assert_eq!(get().await.text, "right", "{name}");
        // The next request does not read all of it again.
        let forget = "UPDATE depaper_document_files SET checksum = 'x', archive_checksum = 'x'; \
                      UPDATE depaper_file_identities SET thumbnail_checksum = 'x'";
        server.test.sql(forget).await;
        assert_eq!(get().await.text, "right", "{name}");

        store(&server, name, "secret");
        let answer = get().await;
        answer.refused(404);
        assert!(!answer.text.contains("secret"));
        // The right one is back, but it counts as lost until the next start.
        let checksum = "27042f4e6eca7d0b2a7ee4026df2ecfa51d3339e6d122aa099118ecd8563bad9";
        let known = format!(
            "UPDATE depaper_document_files SET checksum = '{checksum}', \
             archive_checksum = '{checksum}'; \
             UPDATE depaper_file_identities SET thumbnail_checksum = '{checksum}'"
        );
        server.test.sql(&known).await;
        store(&server, name, "right");
        get().await.refused(404);
        let found = "UPDATE depaper_document_files SET lost_files = NULL";
        server.test.sql(found).await;
        assert_eq!(get().await.text, "right", "{name}");
    }
}

/// Nobody else writes into the media folder then, so the reference and Depaper
/// send what is there.
#[tokio::test]
async fn without_a_takeover_a_file_can_change() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let id = with_notes(&server).await;
    for (name, address) in FILES {
        store(&server, name, "changed by hand");
        let answer = anna.get(&path(id, address)).await;
        assert_eq!(answer.text, "changed by hand");
    }
}

/// Something else is at the place of a file.
#[tokio::test]
async fn a_folder_a_link_or_an_empty_thumbnail_is_a_missing_file() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let id = with_notes(&server).await;
    let folder = server.folder.path().join("media/documents");
    for (name, address) in FILES {
        let place = folder.join(name);
        fs::remove_file(&place).unwrap();
        fs::create_dir(&place).unwrap();
        anna.get(&path(id, address)).await.refused(404);
        fs::remove_dir(&place).unwrap();
        symlink("/etc/hostname", &place).unwrap();
        anna.get(&path(id, address)).await.refused(404);
        fs::remove_file(&place).unwrap();
        store(&server, name, "");
        let answer = anna.get(&path(id, address)).await;
        let expected = if address == "thumb/" { 404 } else { 200 };
        assert_eq!(answer.status, expected, "{name}");
    }
}

#[tokio::test]
async fn a_stranger_gets_the_same_answer_for_each_request() {
    let server = server().await;
    let rights = ["view_document", "change_document", "delete_document"];
    let anna = server.user("anna", &rights).await;
    let bert = server.user("bert", &rights).await;
    let carl = server.user("carl", &["view_tag"]).await;
    let new = NewDocument {
        owner: Some(anna.id),
        ..Default::default()
    };
    let id = new.insert(&server.test.database).await;
    store(&server, "originals/0000001.pdf", "secret");
    store(&server, "thumbnails/0000001.webp", "secret");
    let tag_of = async |user: &User<'_>, name| {
        let answer = user.get(&path(id, name)).await;
        answer.header("etag").to_owned()
    };
    for name in ["download/", "preview/", "thumb/"] {
        server.get(&path(id, name)).send().await.refused(401);
        carl.get(&path(id, name)).await.refused(403);
        let tag = tag_of(&anna, name).await;
        let usual = bert.get(&path(id, name)).await;
        usual.refused(403);
        for (header, value) in [
            ("if-none-match", tag.as_str()),
            ("if-none-match", "*"),
            ("if-modified-since", "Fri, 01 Jan 2100 00:00:00 GMT"),
            ("range", "bytes=0-1"),
            ("range", "bytes=99-"),
        ] {
            let request = bert.request("GET", &path(id, name));
            let answer = request.header(header, value).send().await;
            answer.refused(403);
            assert_eq!(
                (&answer.text, &answer.headers),
                (&usual.text, &usual.headers)
            );
        }
        for query in ["?version=1", "?version=99", "?version=x&original=true"] {
            let answer = bert.get(&path(id, &format!("{name}{query}"))).await;
            assert_ne!(answer.status, 200, "{query}");
            assert!(!answer.headers.contains_key("content-disposition"));
        }
    }

    // The trash shows a document to its owner only.
    let share = json!({ "set_permissions": grants(&[bert.id], &[bert.id]) });
    anna.send("PATCH", &path(id, ""), share).await.ok();
    bert.get(&path(id, "preview/")).await.ok();
    anna.delete(&path(id, "")).await;
    anna.get(&path(id, "")).await.refused(404);
    for name in ["download/", "preview/", "thumb/"] {
        anna.get(&path(id, name)).await.ok();
        bert.get(&path(id, name)).await.refused(403);
    }
}

#[tokio::test]
async fn a_browser_asks_whether_its_copy_is_current() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let mut new = NewDocument::default();
    new.file.has_archive_file = true;
    let id = new.insert(&server.test.database).await;
    let write = |content: &str, name: &str, seconds: u64| {
        store(&server, name, content);
        let path = server.folder.path().join("media/documents").join(name);
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
            .unwrap();
    };
    let archive = "archive/0000001.pdf";
    write("one", archive, 1_750_000_000);
    write("small", "thumbnails/0000001.webp", 1_750_000_000);
    store(&server, "originals/0000001.pdf", "original");
    for name in ["preview/", "thumb/"] {
        let ask = async |headers: &[(&str, &str)]| {
            let request = admin.request("GET", &path(id, name));
            let request = headers.iter().fold(request, |request, (name, value)| {
                request.header(name, value)
            });
            request.send().await
        };
        let answer = ask(&[]).await;
        assert_eq!(answer.header("cache-control"), "no-cache");
        let modified = answer.header("last-modified").to_owned();
        assert_eq!(modified, "Sun, 15 Jun 2025 15:06:40 GMT");
        let tag = answer.header("etag").to_owned();
        assert!(tag.starts_with('"') && tag.ends_with('"'), "{tag}");
        let (weak, list) = (format!("W/{tag}"), format!("\"x\", {tag}"));
        let old = "Sun, 15 Jun 2025 15:06:39 GMT";
        for (headers, status) in [
            (&[("if-none-match", tag.as_str())][..], 304),
            (&[("if-none-match", &weak)], 304),
            (&[("if-none-match", &list)], 304),
            (&[("if-none-match", "\"x\"")], 200),
            (&[("if-modified-since", &modified)], 304),
            (&[("if-modified-since", old)], 200),
            (&[("if-modified-since", "yesterday")], 200),
            // The tag knows more than the time.
            (
                &[("if-none-match", "\"x\""), ("if-modified-since", &modified)],
                200,
            ),
            (&[("if-none-match", &tag), ("if-modified-since", old)], 304),
        ] {
            let answer = ask(headers).await;
            assert_eq!(answer.status.as_u16(), status, "{name} {headers:?}");
            assert_eq!(answer.header("etag"), tag);
            assert_eq!(answer.content.is_empty(), status == 304);
        }
    }

    let tags = async || {
        let mut tags = Vec::new();
        for name in ["preview/", "preview/?original=true", "thumb/"] {
            tags.push(admin.get(&path(id, name)).await.header("etag").to_owned());
        }
        tags
    };
    let before = tags().await;
    // Somebody makes the archive file and the thumbnail again.
    write("two", archive, 1_750_000_001);
    write("again", "thumbnails/0000001.webp", 1_750_000_001);
    let after = tags().await;
    assert_ne!(before[0], after[0]);
    assert_eq!(before[1], after[1]);
    assert_ne!(before[2], after[2]);

    // The browser would keep the old name of the file.
    let before = after;
    let title = json!({ "title": "Another title" });
    let document = format!("/api/documents/{id}/");
    admin.send("PATCH", &document, title).await.ok();
    let after = tags().await;
    assert_ne!(before[0], after[0]);
    assert_ne!(before[1], after[1]);
    assert_eq!(before[2], after[2]);

    let download = admin.get(&path(id, "download/")).await;
    for name in ["etag", "last-modified"] {
        assert_eq!(download.header(name), "");
    }
}

/// A client that loads a file in parts has to know whether all of them belong to
/// the same file.
#[tokio::test]
async fn only_another_content_gives_a_file_another_mark() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let mut new = NewDocument::default();
    new.file.has_archive_file = true;
    let id = new.insert(&server.test.database).await;
    store(&server, "originals/0000001.pdf", "original");
    store(&server, "archive/0000001.pdf", "archive");
    let ask = async |name: &str, header: (&str, &str)| {
        let request = admin.request("GET", &path(id, name));
        request.header(header.0, header.1).send().await
    };
    // The marks of the archive file and of the original.
    let marks = async || {
        let mut marks = Vec::new();
        for query in ["", "?original=true"] {
            let preview = format!("preview/{query}");
            let whole = ask(&preview, ("accept", "*/*")).await;
            let mark = whole.header("depaper-file-mark").to_owned();
            assert!(!mark.is_empty());
            let part = ask(&preview, ("range", "bytes=2-4")).await;
            assert_eq!(part.status, 206);
            let current = ask(&preview, ("if-none-match", whole.header("etag"))).await;
            assert_eq!(current.status, 304);
            let download = ask(&format!("download/{query}"), ("range", "bytes=5-")).await;
            assert_eq!(download.status, 206);
            for answer in [part, current, download] {
                assert_eq!(answer.header("depaper-file-mark"), mark);
            }
            marks.push((mark, whole.header("etag").to_owned()));
        }
        marks
    };
    let first = marks().await;
    assert_ne!(first[0].0, first[1].0);

    let title = json!({ "title": "Another title" });
    admin.send("PATCH", &path(id, ""), title).await.ok();
    let renamed = marks().await;
    for (before, after) in first.iter().zip(&renamed) {
        assert_eq!(before.0, after.0);
        assert_ne!(before.1, after.1);
    }

    store(&server, "archive/0000001.pdf", "another archive file");
    let other = marks().await;
    assert_ne!(renamed[0].0, other[0].0);
    assert_eq!(renamed[1].0, other[1].0);
}

#[tokio::test]
async fn a_client_reads_a_part_of_a_file() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = NewDocument::default().insert(&server.test.database).await;
    store(&server, "originals/0000001.pdf", "0123456789");
    let ask = async |method, name: &str, headers: &[(&str, &str)]| {
        let request = admin.request(method, &path(id, name));
        let request = headers.iter().fold(request, |request, (name, value)| {
            request.header(name, value)
        });
        request.send().await
    };
    for name in ["download/", "preview/"] {
        for (range, status, part, content) in [
            ("bytes=2-4", 206, "bytes 2-4/10", "234"),
            ("bytes=7-", 206, "bytes 7-9/10", "789"),
            ("bytes=-2", 206, "bytes 8-9/10", "89"),
            ("bytes=5-500", 206, "bytes 5-9/10", "56789"),
            ("bytes=0-1,4-5", 200, "", "0123456789"),
            ("pages=1", 200, "", "0123456789"),
        ] {
            let answer = ask("GET", name, &[("range", range)]).await;
            assert_eq!(answer.status.as_u16(), status, "{range}");
            assert_eq!(answer.header("content-range"), part);
            assert_eq!(answer.header("accept-ranges"), "bytes");
            assert_eq!(answer.text, content);
            assert_eq!(answer.header("content-length"), content.len().to_string());
        }
        let behind = ask("GET", name, &[("range", "bytes=10-")]).await;
        behind.refused(416);
        assert_eq!(behind.header("content-range"), "bytes */10");

        let head = ask("HEAD", name, &[("range", "bytes=2-4")]).await;
        head.ok();
        assert_eq!(
            (head.header("content-length"), head.content.len()),
            ("10", 0)
        );
        assert_ne!(head.header("content-disposition"), "");
    }
    let tag = ask("GET", "preview/", &[]).await.header("etag").to_owned();
    for (tag, status) in [(tag.as_str(), 206), ("\"old\"", 200)] {
        let headers = [("range", "bytes=2-4"), ("if-range", tag)];
        let answer = ask("GET", "preview/", &headers).await;
        assert_eq!(answer.status.as_u16(), status);
    }
    // An empty file has no part.
    store(&server, "originals/0000001.pdf", "");
    let answer = ask("GET", "preview/", &[]).await;
    answer.ok();
    assert_eq!(
        (answer.header("content-length"), answer.content.len()),
        ("0", 0)
    );
}

#[tokio::test]
async fn a_stored_page_or_script_cannot_act_as_the_user() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let text = "text/plain; charset=utf-8";
    let mut id = 0;
    for (stored, extension, shown, saved) in [
        (
            "text/html",
            "html",
            "text/html; charset=utf-8",
            "text/html; charset=utf-8",
        ),
        ("image/svg+xml", "svg", "image/svg+xml", "image/svg+xml"),
        (
            "application/xhtml+xml",
            "xhtml",
            "application/xhtml+xml",
            "application/xhtml+xml",
        ),
        (
            "text/xml",
            "xml",
            "text/xml; charset=utf-8",
            "text/xml; charset=utf-8",
        ),
        ("text/javascript", "js", text, text),
        ("application/javascript", "js", text, text),
        ("text/csv", "csv", text, "text/csv; charset=utf-8"),
        ("text/plain", "txt", text, text),
        ("image/png", "png", "image/png", "image/png"),
        (
            "application/pdf",
            "pdf",
            "application/pdf",
            "application/pdf",
        ),
    ] {
        id = of_type(stored).insert(&server.test.database).await;
        let place = format!("{id}.{extension}");
        server
            .test
            .sql(&format!(
                "UPDATE depaper_document_files SET original_path = '{place}' WHERE id = {id}"
            ))
            .await;
        store(
            &server,
            &format!("originals/{place}"),
            "<script>alert(1)</script>",
        );
        for (name, media_type) in [("preview/", shown), ("download/", saved)] {
            let answer = admin.get(&path(id, name)).await;
            answer.ok();
            assert_eq!(answer.header("content-type"), media_type, "{stored} {name}");
            assert_eq!(answer.header("x-content-type-options"), "nosniff");
            let policy = answer.header("content-security-policy");
            let is_closed = policy.contains("default-src 'none'")
                && policy.ends_with("; sandbox")
                && !policy.contains("allow-");
            assert_eq!(is_closed, stored != "application/pdf", "{stored}: {policy}");
        }
    }
    let wrong =
        format!("UPDATE depaper_document_files SET mime_type = 'x\r\ny: z' WHERE id = {id}");
    server.test.sql(&wrong).await;
    let answer = admin.get(&path(id, "preview/")).await;
    assert_eq!(answer.header("content-type"), "application/octet-stream");
}

#[tokio::test]
async fn a_missing_or_forbidden_file_is_an_error_without_its_place() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = NewDocument::default().insert(&server.test.database).await;
    let secret = random_password();
    fs::write(server.folder.path().join("secret.txt"), &secret).unwrap();
    let is_silent = |text: &str| {
        let folder = server.folder.path().to_str().unwrap();
        !text.contains(folder) && !text.contains(&secret) && !text.contains("secret.txt")
    };
    for name in ["download/", "preview/", "thumb/"] {
        let answer = admin.get(&path(id, name)).await;
        answer.refused(404);
        assert!(is_silent(&answer.text), "{}", answer.text);
        assert!(!answer.headers.contains_key("content-disposition"));
    }
    for place in [
        "../../../secret.txt",
        "/etc/hostname",
        "a/../../../../secret.txt",
        "",
    ] {
        let place = format!("UPDATE depaper_document_files SET original_path = '{place}'");
        server.test.sql(&place).await;
        for query in ["", "?follow_formatting=true"] {
            let answer = admin.get(&path(id, &format!("download/{query}"))).await;
            answer.refused(500);
            assert!(is_silent(&answer.text), "{}", answer.text);
            assert!(!answer.headers.contains_key("content-disposition"));
        }
    }
    let originals = server.folder.path().join("media/documents/originals");
    fs::create_dir_all(&originals).unwrap();
    symlink(
        server.folder.path().join("secret.txt"),
        originals.join("link.pdf"),
    )
    .unwrap();
    server
        .test
        .sql("UPDATE depaper_document_files SET original_path = 'link.pdf'")
        .await;
    let answer = admin.get(&path(id, "download/")).await;
    answer.refused(404);
    assert!(is_silent(&answer.text), "{}", answer.text);
}

#[tokio::test]
async fn a_file_stays_the_same_while_a_client_reads_it() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = NewDocument::default().insert(&server.test.database).await;
    let place = server
        .folder
        .path()
        .join("media/documents/originals/0000001.pdf");
    // Larger than everything that a server reads ahead.
    let content = vec![b'a'; 3_000_000];
    store(&server, "originals/0000001.pdf", &content);
    let start = async || {
        let request = Request::get(path(id, "download/"))
            .header("host", "depaper.test")
            .header("authorization", format!("Token {}", admin.token));
        let answer = server.raw(request.body(Body::empty()).unwrap()).await;
        assert_eq!(answer.headers()["content-length"], "3000000");
        let mut body = answer.into_body();
        let first = body.frame().await.unwrap().unwrap().into_data().unwrap();
        assert!(
            first.len() < 1_000_000,
            "the server reads {} bytes at once",
            first.len()
        );
        (first.len(), body)
    };

    // The import and other writers put a new file in the place of the old one.
    let (first, rest) = start().await;
    let new = place.with_extension("new");
    fs::write(&new, vec![b'b'; 10]).unwrap();
    fs::rename(&new, &place).unwrap();
    let rest = rest.collect().await.unwrap().to_bytes();
    assert!(rest.len() + first == content.len() && rest.iter().all(|byte| *byte == b'a'));

    // A thumbnail is complete before the answer begins, because paperless-ngx
    // writes over it.
    store(&server, "thumbnails/0000001.webp", &content);
    let request = Request::get(path(id, "thumb/"))
        .header("host", "depaper.test")
        .header("range", "bytes=10-")
        .header("authorization", format!("Token {}", admin.token));
    let answer = server.raw(request.body(Body::empty()).unwrap()).await;
    store(&server, "thumbnails/0000001.webp", vec![b'b'; 3_000_000]);
    let body = answer.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body, content[10..]);

    // Another program makes the file shorter. The client must learn that.
    store(&server, "originals/0000001.pdf", &content);
    let (_, rest) = start().await;
    File::options()
        .write(true)
        .open(&place)
        .unwrap()
        .set_len(10)
        .unwrap();
    assert!(rest.collect().await.is_err());
}

#[tokio::test]
async fn an_old_address_leads_to_the_new_one() {
    let server = server().await;
    for (old, new) in [
        ("/fetch/doc/5", "/api/documents/5/download/"),
        ("/fetch/preview/5", "/api/documents/5/preview/"),
        ("/fetch/thumb/5", "/api/documents/5/thumb/"),
        ("/fetch/doc/abc", "/accounts/login/?next=/fetch/doc/abc"),
        ("/fetch/other/5", "/accounts/login/?next=/fetch/other/5"),
    ] {
        let answer = server.get(old).send().await;
        assert_eq!(answer.status, 302);
        assert_eq!(answer.header("location"), new);
    }
    let base = [("PAPERLESS_FORCE_SCRIPT_NAME", "/archive")];
    let server = Server::with(TestDatabase::create(System::Sqlite).await, &base).await;
    let answer = server.get("/fetch/doc/5").send().await;
    assert_eq!(
        answer.header("location"),
        "/archive/api/documents/5/download/"
    );
}
