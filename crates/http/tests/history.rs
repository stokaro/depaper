//! The history of a document through the API: the checks of #89. The rules about
//! names are in `crates/core/tests/history.rs`.

mod common;

use common::{NewDocument, Server, TestDatabase, grants};
use depaper_database::System;
use serde_json::{Value, json};

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

#[tokio::test]
async fn a_client_reads_who_changed_what() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = NewDocument::default().insert(&server.test.database).await;
    let document = format!("/api/documents/{id}/");
    let history = format!("{document}history/");
    assert_eq!(admin.get(&history).await.ok(), &json!([]));
    let bank = admin
        .create("/api/correspondents/", json!({ "name": "Bank" }))
        .await;
    let number = json!({ "name": "Number", "data_type": "integer" });
    let number = admin.create("/api/custom_fields/", number).await;
    let old = admin.get(&document).await;
    let change = json!({ "title": "New", "correspondent": bank["id"] });
    admin.send("PATCH", &document, change).await.ok();
    let value = json!({ "custom_fields": [{ "field": number["id"], "value": 7 }] });
    admin.send("PATCH", &document, value).await.ok();
    let note = json!({ "note": "Remember this" });
    let note = admin.send("POST", &format!("{document}notes/"), note).await;
    let tag = server.test.tag("Red", None).await;
    admin
        .send("PATCH", &document, json!({ "tags": [tag] }))
        .await
        .ok();

    let answer = admin.get(&history).await;
    let entries = answer.ok().as_array().unwrap();
    let changes: Vec<_> = entries
        .iter()
        .map(|entry| entry["changes"].clone())
        .collect();
    assert_eq!(
        changes,
        [
            json!({ "tags": { "type": "m2m", "operation": "add", "objects": ["Red"] } }),
            json!({ "Note Added": ["None", note.ok()[0]["id"]] }),
            json!({ "custom_fields": { "type": "custom_field", "field": "Number", "value": "7" } }),
            json!({
                "title": [old.ok()["title"], "New"],
                "correspondent": ["None", bank["id"].to_string()],
            }),
        ]
    );
    // A new value in a custom field is an object of its own.
    let actions: Vec<_> = entries.iter().map(|entry| &entry["action"]).collect();
    assert_eq!(actions, ["update", "update", "create", "update"]);
    assert!(!answer.text.contains("Remember this"));
    for entry in entries {
        assert_eq!(
            entry["actor"],
            json!({ "id": admin.id, "username": "admin" })
        );
        let time = entry["timestamp"].as_str().unwrap();
        assert!(time.ends_with('Z'), "{time}");
        let fields: Vec<_> = entry.as_object().unwrap().keys().collect();
        assert_eq!(fields, ["action", "actor", "changes", "id", "timestamp"]);
    }
    for method in ["POST", "PUT", "PATCH", "DELETE"] {
        admin.send(method, &history, json!({})).await.refused(405);
    }
}

#[tokio::test]
async fn a_grant_is_not_enough() {
    let server = server().await;
    let anna = server
        .user("anna", &["view_document", "change_document"])
        .await;
    let bert = server
        .user(
            "bert",
            &["view_document", "view_logentry", "change_document"],
        )
        .await;
    let id = NewDocument {
        owner: Some(anna.id),
        ..Default::default()
    };
    let id = id.insert(&server.test.database).await;
    let document = format!("/api/documents/{id}/");
    let history = format!("{document}history/");
    server.get(&history).send().await.refused(401);
    bert.get(&history).await.refused(403);
    let share = json!({ "set_permissions": grants(&[bert.id], &[bert.id]) });
    anna.send("PATCH", &document, share).await.ok();
    bert.get(&document).await.ok();
    bert.get(&history).await.refused(403);
    // The owner needs the permission too.
    anna.get(&history).await.refused(403);
    let give = json!({ "owner": bert.id });
    anna.send("PATCH", &document, give).await.ok();
    let seen = bert.get(&history).await;
    // Without the permission to view users, the name is missing.
    assert_eq!(
        seen.ok()[0]["actor"],
        json!({ "id": anna.id, "username": "" })
    );
    bert.get("/api/documents/4711/history/").await.refused(404);
}

#[tokio::test]
async fn without_the_history_there_are_no_entries() {
    let variables = [("PAPERLESS_AUDIT_LOG_ENABLED", "false")];
    let database = TestDatabase::create(System::Sqlite).await;
    let server = Server::with(database, &variables).await;
    let id = NewDocument::default().insert(&server.test.database).await;
    let document = format!("/api/documents/{id}/");
    let history = format!("{document}history/");
    {
        let admin = server.superuser("admin").await;
        admin
            .send("PATCH", &document, json!({ "title": "New" }))
            .await
            .ok();
        let note = json!({ "note": "a" });
        admin
            .send("POST", &format!("{document}notes/"), note)
            .await
            .ok();
        for path in [&*history, "/api/documents/4711/history/"] {
            let answer = admin.get(path).await;
            answer.refused(400);
            assert_ne!(answer.text, "");
        }
        let clerk = server.user("clerk", &["view_logentry"]).await;
        clerk.get(&history).await.refused(403);
        let reader = server.user("reader", &["view_document"]).await;
        reader.get(&history).await.refused(400);
        let settings = admin.get("/api/ui_settings/").await;
        assert_eq!(
            settings.ok()["settings"]["auditlog_enabled"],
            Value::Bool(false)
        );
    }
    assert_eq!(server.test.history(id).await.len(), 0);
}

#[tokio::test]
async fn the_history_goes_away_with_the_document() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = NewDocument::default().insert(&server.test.database).await;
    let document = format!("/api/documents/{id}/");
    let history = format!("{document}history/");
    admin
        .send("PATCH", &document, json!({ "title": "New" }))
        .await
        .ok();
    admin
        .send("POST", &format!("{document}notes/"), json!({ "note": "a" }))
        .await
        .ok();
    admin.delete(&document).await;
    admin.get(&history).await.refused(404);
    admin.get(&format!("{document}notes/")).await.refused(404);
    assert_eq!(server.test.history(id).await.len(), 2);
    let empty = json!({ "documents": [id], "action": "empty" });
    admin.send("POST", "/api/trash/", empty).await.ok();
    assert_eq!(server.test.history(id).await.len(), 0);
}
