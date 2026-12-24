//! The versions of a document through the API: the checks of #87. The upload of
//! a new one is in `apps/depaper/tests/uploads.rs`.

mod common;

use common::{NewDocument, NewFile, Server, TestDatabase, grants};
use depaper_database::System;
use serde_json::{Value, json};

struct Versions {
    server: Server,
    /// The number of the document, and of its first file.
    main: i64,
    second: i64,
    third: i64,
}

async fn versions() -> Versions {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let database = &server.test.database;
    let main = NewDocument::default().insert(database).await;
    let mut ids = Vec::new();
    for word in ["heron", "walrus"] {
        let file = NewFile {
            text: format!("A {word}"),
            page_count: Some(2),
            ..Default::default()
        };
        ids.push(file.insert_version(database, main).await);
    }
    Versions {
        main,
        second: ids[0],
        third: ids[1],
        server,
    }
}

impl Versions {
    fn path(&self, version: i64) -> String {
        format!("/api/documents/{}/versions/{version}/", self.main)
    }
}

#[tokio::test]
async fn a_client_changes_a_label() {
    let versions = versions().await;
    let admin = versions.server.superuser("admin").await;
    let label = async |version: i64, label: Value| {
        let change = json!({ "version_label": label });
        admin.send("PATCH", &versions.path(version), change).await
    };
    let longest = "ü".repeat(64);
    for (sent, stored) in [
        (json!(" second "), json!("second")),
        (json!(longest), json!(longest)),
        (json!("  "), Value::Null),
        (json!("again"), json!("again")),
        (Value::Null, Value::Null),
    ] {
        let answer = label(versions.second, sent).await;
        let version = answer.ok();
        let fields: Vec<_> = version.as_object().unwrap().keys().collect();
        let expected = [
            "added",
            "checksum",
            "has_archive_version",
            "id",
            "is_root",
            "mime_type",
            "version_index",
            "version_label",
        ];
        assert_eq!(fields, expected);
        assert_eq!(version["version_label"], stored);
        assert_eq!(version["id"], versions.second);
        assert_eq!(
            (&version["is_root"], &version["version_index"]),
            (&json!(false), &json!(1))
        );
    }
    // The first file can have one too, and the document lists it.
    let answer = label(versions.main, json!("the first")).await;
    assert_eq!(answer.ok()["is_root"], true);
    let document = admin
        .get(&format!("/api/documents/{}/", versions.main))
        .await;
    let labels = document.ok()["versions"].as_array().unwrap().iter();
    let labels: Vec<_> = labels
        .map(|version| version["version_label"].clone())
        .collect();
    assert_eq!(labels, [Value::Null, Value::Null, json!("the first")]);

    for wrong in [json!("x".repeat(65)), json!(["x"]), json!(false)] {
        label(versions.second, wrong)
            .await
            .wrong(&["version_label"]);
    }
    let nothing = admin
        .send("PATCH", &versions.path(versions.second), json!({}))
        .await;
    nothing.wrong(&["version_label"]);
}

#[tokio::test]
async fn a_deleted_version_is_not_in_the_document() {
    let versions = versions().await;
    let admin = versions.server.superuser("admin").await;
    let document = format!("/api/documents/{}/", versions.main);
    assert_eq!(admin.get(&document).await.ok()["content"], "A walrus");
    let answer = admin
        .request("DELETE", &versions.path(versions.third))
        .send()
        .await;
    let expected = json!({ "result": "OK", "current_version_id": versions.second });
    assert_eq!(answer.ok(), &expected);
    let answer = admin.get(&document).await;
    assert_eq!(answer.ok()["content"], "A heron");
    assert_eq!(answer.json["versions"].as_array().unwrap().len(), 2);
    let trash = admin.get("/api/trash/").await;
    assert_eq!(trash.ids(), [versions.third]);

    // A second click finds nothing, and the first file always stays.
    let delete = async |version| {
        admin
            .request("DELETE", &versions.path(version))
            .send()
            .await
    };
    delete(versions.third).await.refused(404);
    let first = delete(versions.main).await;
    first.wrong(&["non_field_errors"]);
    let back = json!({ "documents": [versions.third], "action": "restore" });
    admin.send("POST", "/api/trash/", back).await.ok();
    assert_eq!(admin.get(&document).await.ok()["content"], "A walrus");
}

#[tokio::test]
async fn a_version_has_the_rights_of_its_document() {
    let versions = versions().await;
    let server = &versions.server;
    let all = ["view_document", "change_document", "delete_document"];
    let anna = server.user("anna", &all).await;
    let bert = server.user("bert", &all).await;
    let carl = server.user("carl", &["view_document"]).await;
    let path = versions.path(versions.second);
    let label = json!({ "version_label": "x" });
    server
        .request("PATCH", &path)
        .json(&label)
        .send()
        .await
        .refused(401);
    server.request("DELETE", &path).send().await.refused(401);
    let owned = format!("UPDATE depaper_documents SET owner_id = {}", anna.id);
    server.test.sql(&owned).await;
    for user in [&bert, &carl] {
        // An unknown version looks the same.
        for version in [versions.second, 99] {
            let path = versions.path(version);
            user.send("PATCH", &path, label.clone()).await.refused(403);
            // Also with a wrong value, so that nobody learns that it is there.
            user.send("PATCH", &path, json!({})).await.refused(403);
            user.request("DELETE", &path).send().await.refused(403);
        }
    }
    let share = json!({ "set_permissions": grants(&[bert.id, carl.id], &[bert.id, carl.id]) });
    let document = format!("/api/documents/{}/", versions.main);
    anna.send("PATCH", &document, share).await.ok();
    bert.send("PATCH", &path, label.clone()).await.ok();
    carl.send("PATCH", &path, label.clone()).await.refused(403);
    // Only the owner deletes.
    bert.request("DELETE", &path).send().await.refused(403);
    for wrong in ["99", "abc", "-1", "99999999999999999999"] {
        let path = format!("{document}versions/{wrong}/");
        anna.send("PATCH", &path, label.clone()).await.refused(404);
        anna.request("DELETE", &path).send().await.refused(404);
    }
    anna.get(&path).await.refused(405);
    anna.request("DELETE", &path).send().await.ok();
}
