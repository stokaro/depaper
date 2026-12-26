//! The technical details of the stored files: the checks of #85. The engine
//! tests of `apps/depaper` read the properties inside real files.

mod common;

use std::fs;

use common::{NewDocument, NewFile, Server, TestDatabase, grants};
use depaper_database::System;
use serde_json::{Value, json};

/// Calculated with another program.
const RIGHT: &str = "27042f4e6eca7d0b2a7ee4026df2ecfa51d3339e6d122aa099118ecd8563bad9";

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

fn store(server: &Server, name: &str, content: &str) {
    let path = server.folder.path().join("media/documents").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn path(id: i64) -> String {
    format!("/api/documents/{id}/metadata/")
}

/// A picture with an archive file, and what the answer says about it.
async fn scan(server: &Server) -> (i64, Value) {
    let text = "Sehr geehrte Frau Müller, Ihr Zähler wird am 5. Mai abgelesen. Bitte sorgen Sie \
                dafür, dass er frei zugänglich ist.";
    let new = NewDocument {
        file: NewFile {
            text: text.into(),
            checksum: Some(RIGHT.into()),
            mime_type: "image/png".into(),
            original_name: Some("Meter.png".into()),
            has_archive_file: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let id = new.insert(&server.test.database).await;
    let more = format!(
        "UPDATE depaper_document_files SET archive_checksum = 'abc' WHERE id = {id}; \
         INSERT INTO depaper_document_barcodes (file_id, position, page, value, format) VALUES \
         ({id}, 1, 1, 'ASN5', 'Code128'), ({id}, 0, 2, 'PATCHT', 'Code39')"
    );
    server.test.sql(&more).await;
    let expected = json!({
        "original_checksum": RIGHT,
        "original_size": 5,
        "original_mime_type": "image/png",
        "media_filename": "0000001.png",
        "has_archive_version": true,
        "original_metadata": [],
        "archive_checksum": "abc",
        "archive_media_filename": "0000001.pdf",
        "original_filename": "Meter.png",
        "archive_size": 7,
        "archive_metadata": [],
        "lang": "de",
        "barcodes": [
            { "page": 2, "value": "PATCHT", "format": "Code39" },
            { "page": 1, "value": "ASN5", "format": "Code128" },
        ],
    });
    store(server, "originals/0000001.png", "right");
    store(server, "archive/0000001.pdf", "no pdf!");
    (id, expected)
}

fn with(json: &Value, changes: &[(&str, Value)]) -> Value {
    let mut json = json.clone();
    for (field, value) in changes {
        json[field] = value.clone();
    }
    json
}

#[tokio::test]
async fn the_answer_describes_both_files() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let (id, expected) = scan(&server).await;
    // Nobody can read this archive file, and the answer is complete.
    assert_eq!(admin.get(&path(id)).await.ok(), &expected);

    let text = NewDocument {
        file: NewFile {
            text: String::new(),
            mime_type: "text/plain".into(),
            original_name: None,
            ..Default::default()
        },
        ..Default::default()
    };
    let text = text.insert(&server.test.database).await;
    store(&server, "originals/0000002.txt", "text");
    let answer = admin.get(&path(text)).await;
    let answer = answer.ok();
    for (field, expected) in [
        ("has_archive_version", json!(false)),
        ("archive_checksum", Value::Null),
        ("archive_size", Value::Null),
        ("archive_media_filename", Value::Null),
        ("archive_metadata", Value::Null),
        ("original_filename", Value::Null),
        ("original_size", json!(4)),
        ("original_metadata", json!([])),
        ("lang", json!("en")),
        ("barcodes", json!([])),
    ] {
        assert_eq!(answer[field], expected, "{field}");
    }
}

#[tokio::test]
async fn a_version_has_its_own_details() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let database = &server.test.database;
    let first = NewDocument::default().insert(database).await;
    let second = NewFile::default().insert_version(database, first).await;
    let other = NewDocument::default().insert(database).await;
    let file = async |id: i64, query: &str| {
        let answer = admin.get(&format!("{}{query}", path(id))).await;
        answer.ok()["media_filename"].as_str().unwrap().to_owned()
    };
    let name = |id: i64| format!("{id:07}.pdf");
    assert_eq!(file(first, "").await, name(second));
    assert_eq!(file(second, "").await, name(second));
    assert_eq!(file(first, &format!("?version={first}")).await, name(first));
    assert_eq!(file(first, "?version=").await, name(second));
    for query in [
        format!("?version={other}"),
        "?version=99".into(),
        "?version=x".into(),
    ] {
        admin
            .get(&format!("{}{query}", path(first)))
            .await
            .refused(404);
    }
    admin.get(&path(99)).await.refused(404);

    // The version alone is in the trash, and then the whole document.
    let version = format!("/api/documents/{first}/versions/{second}/");
    admin.delete(&version).await;
    assert_eq!(file(first, "").await, name(first));
    let deleted = format!("{}?version={second}", path(first));
    admin.get(&deleted).await.refused(404);
    admin.get(&path(second)).await.refused(404);
    admin.delete(&format!("/api/documents/{first}/")).await;
    for address in [path(first), path(second), deleted] {
        admin.get(&address).await.refused(404);
    }
}

#[tokio::test]
async fn a_missing_file_leaves_the_rest_of_the_answer() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let (id, all) = scan(&server).await;
    let no_original = [
        ("original_size", Value::Null),
        ("original_metadata", Value::Null),
    ];
    let no_archive = [
        ("archive_size", Value::Null),
        ("archive_metadata", Value::Null),
    ];
    let ask = async || admin.get(&path(id)).await.ok().clone();

    // Another program has written a file of its own there.
    server
        .test
        .sql("UPDATE depaper_installation SET takeover = 'finished'")
        .await;
    store(&server, "originals/0000001.png", "secret of somebody");
    // The archive file has another checksum too.
    let neither = with(&with(&all, &no_original), &no_archive);
    assert_eq!(ask().await, neither);
    // The names stay after the files are known to be lost.
    let lost = "UPDATE depaper_document_files SET lost_files = 'original,archive'";
    server.test.sql(lost).await;
    assert_eq!(ask().await, neither);

    let own = "UPDATE depaper_installation SET takeover = NULL; \
               UPDATE depaper_document_files SET lost_files = NULL";
    server.test.sql(own).await;
    store(&server, "originals/0000001.png", "right");
    assert_eq!(ask().await, all);
    let folder = server.folder.path().join("media/documents");
    fs::remove_file(folder.join("originals/0000001.png")).unwrap();
    assert_eq!(ask().await, with(&all, &no_original));
    fs::remove_file(folder.join("archive/0000001.pdf")).unwrap();
    assert_eq!(ask().await, neither);
    fs::create_dir(folder.join("archive/0000001.pdf")).unwrap();
    assert_eq!(ask().await, neither);
    // A place outside the folder is no place.
    let outside = "UPDATE depaper_document_files SET original_path = '../../secret.txt'";
    server.test.sql(outside).await;
    fs::write(server.folder.path().join("media/secret.txt"), "secret").unwrap();
    assert_eq!(ask().await["original_size"], Value::Null);
}

/// The path keeps the words of an earlier time, and other readers may not know
/// them.
#[tokio::test]
async fn a_path_with_foreign_words_is_not_in_the_answer() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let ada = server.user("ada", &["view_document"]).await;
    let ben = server.user("ben", &["view_document"]).await;
    let (id, all) = scan(&server).await;
    store(&server, "originals/Bank/Secret.png", "right");
    store(&server, "archive/Bank/Secret.pdf", "no pdf!");
    let named = "UPDATE depaper_document_files SET original_path = 'Bank/Secret.png', \
                 archive_path = 'Bank/Secret.pdf'";
    server.test.sql(named).await;
    let names = |original: &str, archive: &str| {
        with(
            &all,
            &[
                ("media_filename", original.into()),
                ("archive_media_filename", archive.into()),
            ],
        )
    };
    let shown = names("Bank/Secret.png", "Bank/Secret.pdf");
    let hidden = names("", "");
    assert_eq!(*admin.get(&path(id)).await.ok(), shown);
    for reader in [&ada, &ben] {
        assert_eq!(*reader.get(&path(id)).await.ok(), hidden);
    }
    let owner = format!(
        "UPDATE depaper_documents SET owner_id = {}; \
         INSERT INTO depaper_object_user_grants \
         (object_kind, object_id, user_id, can_view, can_change, can_delete) \
         VALUES ('document', {id}, {}, TRUE, TRUE, TRUE)",
        ada.id, ben.id
    );
    server.test.sql(&owner).await;
    assert_eq!(*ada.get(&path(id)).await.ok(), shown);
    assert_eq!(*ben.get(&path(id)).await.ok(), hidden);

    // The files do not have the names of the present state yet, so the path can
    // have a label that the owner must not see.
    let marked =
        format!("INSERT INTO depaper_unfinished_moves (document_id, mark) VALUES ({id}, 1)");
    server.test.sql(&marked).await;
    assert_eq!(*admin.get(&path(id)).await.ok(), shown);
    assert_eq!(*ada.get(&path(id)).await.ok(), hidden);
    server
        .test
        .sql("DELETE FROM depaper_unfinished_moves")
        .await;
    assert_eq!(*ada.get(&path(id)).await.ok(), shown);

    // After a way back, the path has the words of paperless-ngx.
    let followed = "UPDATE depaper_document_files SET has_followed_path = TRUE";
    server.test.sql(followed).await;
    for reader in [&admin, &ada, &ben] {
        assert_eq!(*reader.get(&path(id)).await.ok(), hidden);
    }
}

#[tokio::test]
async fn a_client_keeps_its_copy_until_something_changes() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let (id, _) = scan(&server).await;
    let ask = async |header: &str, value: &str| {
        let request = admin.request("GET", &path(id));
        request.header(header, value).send().await
    };
    let tag = async || {
        let answer = ask("if-none-match", "\"old\"").await;
        answer.ok();
        assert_eq!(answer.header("cache-control"), "no-cache");
        assert_eq!(answer.header("content-type"), "application/json");
        let (tag, time) = (answer.header("etag"), answer.header("last-modified"));
        for (header, value) in [
            ("if-none-match", tag),
            ("if-none-match", "*"),
            ("if-modified-since", time),
        ] {
            let current = ask(header, value).await;
            assert_eq!(current.status, 304, "{header}: {value}");
            assert!(current.content.is_empty());
            let validators = (current.header("etag"), current.header("last-modified"));
            assert_eq!(validators, (tag, time));
        }
        tag.to_owned()
    };
    let mut tags = vec![tag().await];
    let old = "Mon, 01 Jan 2024 00:00:00 GMT";
    ask("if-modified-since", old).await.ok();

    let new = admin.create("/api/tags/", json!({ "name": "Paid" })).await;
    let change = json!({ "tags": [new["id"]] });
    admin
        .send("PATCH", &format!("/api/documents/{id}/"), change)
        .await
        .ok();
    tags.push(tag().await);
    // Only the file itself.
    store(&server, "archive/0000001.pdf", "a longer file");
    tags.push(tag().await);
    fs::remove_file(
        server
            .folder
            .path()
            .join("media/documents/originals/0000001.png"),
    )
    .unwrap();
    tags.push(tag().await);
    server
        .test
        .sql("UPDATE depaper_document_barcodes SET value = 'ASN6' WHERE position = 1")
        .await;
    tags.push(tag().await);
    tags.sort();
    tags.dedup();
    assert_eq!(tags.len(), 5);
}

#[tokio::test]
async fn a_stranger_learns_nothing() {
    let server = server().await;
    let anna = server.user("anna", &["view_document"]).await;
    let bert = server.user("bert", &["view_document"]).await;
    let carl = server.user("carl", &["view_tag"]).await;
    let (id, _) = scan(&server).await;
    server
        .test
        .sql(&format!(
            "UPDATE depaper_documents SET owner_id = {}",
            anna.id
        ))
        .await;
    let tag = anna.get(&path(id)).await;
    let tag = tag.header("etag");
    server.get(&path(id)).send().await.refused(401);
    carl.get(&path(id)).await.refused(403);
    carl.get(&path(99)).await.refused(403);
    // The answer of the thumbnail is the usual one for a hidden document.
    let usual = bert.get(&format!("/api/documents/{id}/thumb/")).await;
    usual.refused(403);
    for (name, value) in [
        ("accept", "*/*"),
        ("if-none-match", tag),
        ("if-none-match", "*"),
    ] {
        for query in ["", "?version=1", "?version=99"] {
            let request = bert.request("GET", &format!("{}{query}", path(id)));
            let answer = request.header(name, value).send().await;
            answer.refused(403);
            assert_eq!(
                (&answer.text, &answer.headers),
                (&usual.text, &usual.headers)
            );
        }
    }
    let share = json!({ "set_permissions": grants(&[bert.id], &[]) });
    let admin = server.superuser("admin").await;
    admin
        .send("PATCH", &format!("/api/documents/{id}/"), share)
        .await
        .ok();
    bert.get(&path(id)).await.ok();
    admin.delete(&format!("/api/documents/{id}/")).await;
    anna.get(&path(id)).await.refused(404);
    bert.get(&path(id)).await.refused(403);
}
