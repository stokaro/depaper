//! The notes of a document through the API: the checks of #88.

mod common;

use common::{NewDocument, NewFile, Server, TestDatabase, grants, whole};
use depaper_database::System;
use serde_json::{Value, json};

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

async fn document(server: &Server) -> i64 {
    NewDocument::default().insert(&server.test.database).await
}

fn path(document: i64) -> String {
    format!("/api/documents/{document}/notes/")
}

fn texts(notes: &Value) -> Vec<&str> {
    let notes = notes.as_array().unwrap().iter();
    notes.map(|note| note["note"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn a_client_writes_reads_and_deletes_notes() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document(&server).await;
    let notes = path(id);
    assert_eq!(admin.get(&notes).await.ok(), &json!([]));
    let first = admin
        .send("POST", &notes, json!({ "note": " First " }))
        .await;
    let markdown = "# Title\n\n<b>one</b> [link](javascript:alert(1))\n- \u{202e}two";
    let second = json!({ "note": markdown, "format": "markdown", "unknown": 1 });
    let both = admin.send("POST", &notes, second).await;
    let both = both.ok().as_array().unwrap();
    assert_eq!(
        (&both[0], first.ok().as_array().unwrap().len()),
        (&first.json[0], 1)
    );
    let user = json!({ "id": admin.id, "username": "admin", "first_name": "", "last_name": "" });
    for (note, text, format) in [
        (&both[0], "First", "plain"),
        (&both[1], markdown, "markdown"),
    ] {
        assert_eq!(
            (&note["note"], &note["format"]),
            (&json!(text), &json!(format))
        );
        assert_eq!(note["user"], user);
        let created = note["created"].as_str().unwrap();
        assert!(created.contains('T'), "{created}");
        let fields: Vec<_> = note.as_object().unwrap().keys().collect();
        assert_eq!(fields, ["created", "format", "id", "note", "user"]);
    }
    let whole_document = admin.get(&format!("/api/documents/{id}/")).await;
    assert_eq!(whole_document.ok()["notes"], json!(both));
    // A form can have a note too.
    let form = [("note", "From a form"), ("format", "plain")];
    let form = admin.request("POST", &notes).form(&form).send().await;
    assert_eq!(texts(form.ok()), ["First", markdown, "From a form"]);

    let left = admin.delete(&format!("{notes}?id={}", both[0]["id"])).await;
    assert_eq!(texts(left.ok()), [markdown, "From a form"]);
    admin
        .delete(&format!("{notes}?id={}", both[0]["id"]))
        .await
        .refused(404);
}

#[tokio::test]
async fn a_wrong_note_is_refused() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let notes = path(document(&server).await);
    for wrong in [
        json!({}),
        json!({ "note": "" }),
        json!({ "note": " \n " }),
        json!({ "note": null }),
        json!({ "note": ["a"] }),
    ] {
        admin.send("POST", &notes, wrong).await.wrong(&["note"]);
    }
    for format in [json!("html"), json!(""), Value::Null, json!("Plain")] {
        let wrong = json!({ "note": "a", "format": format });
        admin.send("POST", &notes, wrong).await.wrong(&["format"]);
    }
    admin
        .send("POST", &notes, json!(["a"]))
        .await
        .wrong(&["non_field_errors"]);
    assert_eq!(admin.get(&notes).await.ok(), &json!([]));
    // Nobody can change a note.
    for method in ["PUT", "PATCH"] {
        let answer = admin.send(method, &notes, json!({ "note": "a" })).await;
        answer.refused(405);
        assert_eq!(answer.header("allow"), "GET, POST, DELETE, HEAD, OPTIONS");
    }
}

#[tokio::test]
async fn only_a_note_of_this_document_can_go_away() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document(&server).await;
    let (notes, others) = (path(id), path(document(&server).await));
    let version = NewFile::default()
        .insert_version(&server.test.database, id)
        .await;
    let of_version = path(version);
    let add = async |path: &str, text: &str| {
        let added = admin.send("POST", path, json!({ "note": text })).await;
        added.ok()[0]["id"].as_i64().unwrap()
    };
    let own = add(&notes, "own").await;
    let other = add(&others, "other").await;
    let on_version = add(&of_version, "on the version").await;
    for unknown in [other, on_version, -1, 0, 4711] {
        admin
            .delete(&format!("{notes}?id={unknown}"))
            .await
            .refused(404);
    }
    for unknown in ["99999999999999999999", "-99999999999999999999"] {
        admin
            .delete(&format!("{notes}?id={unknown}"))
            .await
            .refused(404);
    }
    admin
        .delete(&format!("{of_version}?id={own}"))
        .await
        .refused(404);
    for wrong in [
        "", "?id=", "?id=abc", "?id=1.5", "?id=-", "?id=%20", "?note=1",
    ] {
        let answer = admin.delete(&format!("{notes}{wrong}")).await;
        answer.wrong(&["id"]);
        // The parameter has one text here in place of a list.
        assert!(answer.json["id"].is_string(), "{wrong}: {}", answer.text);
    }
    // Each file has its own notes, and the document shows those of the first one.
    assert_eq!(texts(admin.get(&notes).await.ok()), ["own"]);
    assert_eq!(texts(admin.get(&of_version).await.ok()), ["on the version"]);
    let whole_document = admin.get(&format!("/api/documents/{id}/")).await;
    assert_eq!(texts(&whole_document.ok()["notes"]), ["own"]);
}

#[tokio::test]
async fn the_right_to_change_the_document_counts() {
    let server = server().await;
    let of_notes = ["view_note", "add_note", "change_note", "delete_note"];
    let all = [&of_notes[..], &["view_document", "change_document"]].concat();
    let anna = server.user("anna", &all).await;
    let bert = server.user("bert", &all).await;
    let carl = server
        .user("carl", &["view_document", "change_document", "view_note"])
        .await;
    let id = document(&server).await;
    let notes = path(id);
    let owned = format!("UPDATE depaper_documents SET owner_id = {}", anna.id);
    server.test.sql(&owned).await;
    let note = json!({ "note": "Of Anna" });
    let own = anna.send("POST", &notes, note.clone()).await;
    let delete = format!("{notes}?id={}", own.ok()[0]["id"]);
    server.get(&notes).send().await.refused(401);
    let nothing = async |user: &common::User<'_>| {
        // Also with a wrong request, so that nobody learns that the note is there.
        user.send("POST", &notes, note.clone()).await.refused(403);
        user.send("POST", &notes, json!({})).await.refused(403);
        user.delete(&delete).await.refused(403);
        user.delete(&notes).await.refused(403);
    };
    bert.get(&notes).await.refused(403);
    nothing(&bert).await;
    let share = async |view: &[i64], change: &[i64]| {
        let share = json!({ "set_permissions": grants(view, change) });
        anna.send("PATCH", &format!("/api/documents/{id}/"), share)
            .await
            .ok();
    };
    share(&[bert.id, carl.id], &[]).await;
    let seen = bert.get(&notes).await;
    assert_eq!(texts(seen.ok()), ["Of Anna"]);
    // Without the permission to view users, the author is not known.
    assert_eq!(seen.json[0]["user"], Value::Null);
    nothing(&bert).await;
    share(&[], &[bert.id, carl.id]).await;
    // The permissions for the notes count too.
    nothing(&carl).await;
    let with_bert = bert
        .send("POST", &notes, json!({ "note": "Of Bert" }))
        .await;
    assert_eq!(with_bert.ok()[0]["user"], Value::Null);
    assert_eq!(with_bert.ok()[1]["user"]["username"], "bert");
    // Whoever may change the document may delete the notes of others.
    assert_eq!(texts(bert.delete(&delete).await.ok()), ["Of Bert"]);
    anna.get(&path(4711)).await.refused(404);
    anna.send("POST", &path(4711), note).await.refused(404);
}

#[tokio::test]
async fn the_search_finds_a_note() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document(&server).await;
    let notes = path(id);
    let added = admin
        .send("POST", &notes, json!({ "note": "A zebra" }))
        .await;
    let found = async |query: &str| {
        let path = format!("/api/documents/?query={query}");
        whole(|| admin.request("GET", &path)).await.ids()
    };
    assert_eq!(found("notes:zebra").await, [id]);
    assert_eq!(found("zebra").await, [0; 0]);
    admin
        .delete(&format!("{notes}?id={}", added.ok()[0]["id"]))
        .await
        .ok();
    assert_eq!(found("notes:zebra").await, [0; 0]);
}
