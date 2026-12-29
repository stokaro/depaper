//! The trash as a client sees it: the checks of #86. The rules behind it have
//! their tests in `crates/core/tests/trash.rs`, on every system.

mod common;

use axum::http::StatusCode;
use common::{Answer, NewDocument, NewFile, Part, Server, TestDatabase, User, grants, text};
use depaper_database::System;
use serde_json::{Value, json};

const TRASH: &str = "/api/trash/";
const USER: [&str; 3] = ["view_document", "change_document", "delete_document"];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

async fn insert(server: &Server, owner: Option<i64>, title: &str) -> i64 {
    let document = NewDocument {
        owner,
        ..NewDocument::titled(title)
    };
    document.insert(&server.test.database).await
}

async fn delete(user: &User<'_>, document: i64) {
    let answer = user.delete(&format!("/api/documents/{document}/")).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT, "{}", answer.text);
}

fn ids(answer: &Answer) -> Vec<i64> {
    let ids = answer.results().iter();
    let ids: Vec<_> = ids.map(|entry| entry["id"].as_i64().unwrap()).collect();
    assert_eq!(answer.json["count"], ids.len());
    ids
}

async fn in_trash(user: &User<'_>) -> Vec<i64> {
    ids(&user.get(TRASH).await)
}

async fn send(user: &User<'_>, json: Value) -> Answer {
    user.send("POST", TRASH, json).await
}

#[tokio::test]
async fn a_document_goes_to_the_trash_and_comes_back() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let document = insert(&server, None, "Rent").await;
    let path = format!("/api/documents/{document}/");
    let before = admin.get(&path).await.ok().clone();
    delete(&admin, document).await;
    admin.get(&path).await.refused(404);

    let answer = admin.get(TRASH).await;
    let entry = &answer.results()[0];
    assert!(entry["deleted_at"].is_string());
    for field in [
        "title", "content", "created", "added", "modified", "versions", "owner",
    ] {
        assert_eq!(entry[field], before[field], "{field}");
    }
    assert_eq!(answer.json["all"], Value::Null);
    let old = admin
        .request("GET", TRASH)
        .header("accept", "application/json; version=9");
    assert_eq!(old.send().await.ok()["all"], json!([document]));
    let titles = admin.get(&format!("{TRASH}?fields=id,title")).await;
    assert_eq!(
        titles.results(),
        &[json!({ "id": document, "title": "Rent" })]
    );

    let restored = send(
        &admin,
        json!({ "action": "restore", "documents": [document] }),
    )
    .await;
    assert_eq!(
        restored.ok(),
        &json!({ "result": "OK", "doc_ids": [document] })
    );
    assert_eq!(admin.get(&path).await.ok(), &before);
    assert!(in_trash(&admin).await.is_empty());
}

#[tokio::test]
async fn the_restore_task_belongs_to_the_requester() {
    let server = server().await;
    let ana = server.user("ana", &USER).await;
    let bob = server.user("bob", &USER).await;
    let one = insert(&server, Some(ana.id), "Rent").await;
    let other = insert(&server, Some(bob.id), "Letter").await;
    delete(&ana, one).await;
    delete(&bob, other).await;
    let queued = ana
        .send(
            "POST",
            "/api/trash/restore/",
            json!({"documents": [one, other, 9000]}),
        )
        .await;
    let id = queued.ok()["id"].as_i64().unwrap();
    let path = format!("/api/trash/restore/{id}/");
    assert_eq!(
        ana.get(&path).await.ok(),
        &json!({"status": "pending", "result": {}})
    );
    bob.get(&path).await.refused(404);
}

#[tokio::test]
async fn the_counts_of_labels_do_not_have_the_trash() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let label = |path: &str| {
        let (admin, path) = (&admin, format!("/api/{path}/"));
        async move {
            let answer = admin.send("POST", &path, json!({ "name": "Bank" })).await;
            format!("{path}{}/", answer.json["id"])
        }
    };
    let (tag, correspondent) = (label("tags").await, label("correspondents").await);
    let id = |path: &str| path.split('/').nth(3).unwrap().parse::<i64>().unwrap();
    let mut documents = Vec::new();
    for title in ["One", "Two"] {
        let document = insert(&server, None, title).await;
        let labels = json!({ "tags": [id(&tag)], "correspondent": id(&correspondent) });
        let path = format!("/api/documents/{document}/");
        admin.send("PATCH", &path, labels).await.ok();
        documents.push(document);
    }
    let counts = async || {
        let mut counts = Vec::new();
        for path in [&tag, &correspondent] {
            let answer = admin.get(path).await;
            counts.push(answer.ok()["document_count"].as_i64().unwrap());
        }
        counts
    };
    assert_eq!(counts().await, [2, 2]);
    delete(&admin, documents[0]).await;
    assert_eq!(counts().await, [1, 1]);
    let restore = json!({ "action": "restore", "documents": [documents[0]] });
    send(&admin, restore).await.ok();
    assert_eq!(counts().await, [2, 2]);
    for document in documents {
        delete(&admin, document).await;
    }
    send(&admin, json!({ "action": "empty" })).await.ok();
    assert_eq!(counts().await, [0, 0]);
}

#[tokio::test]
async fn each_user_empties_the_own_trash() {
    let server = server().await;
    let anna = server.user("anna", &USER).await;
    let ben = server.user("ben", &USER).await;
    let of_anna = insert(&server, Some(anna.id), "Anna").await;
    let of_ben = insert(&server, Some(ben.id), "Ben").await;
    let shared = json!({ "set_permissions": grants(&[ben.id], &[ben.id]) });
    anna.send("PATCH", &format!("/api/documents/{of_anna}/"), shared)
        .await
        .ok();
    delete(&ben, of_ben).await;
    let answer = ben.delete(&format!("/api/documents/{of_anna}/")).await;
    answer.refused(403);
    delete(&anna, of_anna).await;
    assert_eq!(in_trash(&ben).await, [of_ben]);
    let answer = ben.get("/api/trash/?user_access=true").await;
    assert_eq!(
        answer.ok()["results"][0]["user_access"],
        json!({ "view": true, "change": true, "delete": true, "share": true })
    );

    for action in ["restore", "empty"] {
        let both = json!({ "action": action, "documents": [of_ben, of_anna] });
        send(&ben, both).await.refused(403);
        let unknown = json!({ "action": action, "documents": [of_ben, 999] });
        send(&ben, unknown).await.wrong(&["documents"]);
    }
    assert_eq!(in_trash(&ben).await, [of_ben]);
    let nothing = send(&anna, json!({ "action": "empty", "documents": [] })).await;
    assert_eq!(nothing.ok(), &json!({ "result": "OK", "doc_ids": [] }));
    let emptied = send(&anna, json!({ "action": "empty" })).await;
    assert_eq!(
        emptied.ok(),
        &json!({ "result": "OK", "doc_ids": [of_anna] })
    );
    assert!(in_trash(&anna).await.is_empty());
    assert_eq!(in_trash(&ben).await, [of_ben]);
}

#[tokio::test]
async fn a_wrong_request_changes_nothing() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let viewer = server.user("viewer", &["view_document"]).await;
    let document = insert(&server, None, "Rent").await;
    delete(&admin, document).await;
    for (json, field) in [
        (json!({ "action": "restore" }), "documents"),
        (
            json!({ "action": "restore", "documents": "x" }),
            "documents",
        ),
        (
            json!({ "action": "empty", "documents": [document, "x"] }),
            "documents",
        ),
        (
            json!({ "action": "delete", "documents": [document] }),
            "action",
        ),
        (json!({ "documents": [document] }), "action"),
        (json!({}), "action"),
    ] {
        send(&admin, json).await.wrong(&[field]);
    }
    // Without a list, everything goes. So a typing mistake must not look like a
    // missing list.
    for json in [
        json!({ "action": "empty", "document": [document] }),
        json!({ "action": "empty", "documents[]": [document] }),
        json!({ "action": "empty", "documents": [document], "all": false }),
    ] {
        let answer = send(&admin, json.clone()).await;
        let unknown = json.as_object().unwrap().keys();
        let unknown = unknown.filter(|name| !["action", "documents"].contains(&name.as_str()));
        answer.wrong(&unknown.map(String::as_str).collect::<Vec<_>>());
    }
    let id = document.to_string();
    for (name, value) in [("documents[]", &*id), ("document", &id), ("documents", "")] {
        let form = [("action", "empty"), (name, value)];
        let answer = admin.request("POST", TRASH).form(&form).send().await;
        answer.wrong(&[name]);
    }
    // Some programs send each part of a form as a file.
    for (name, file, content) in [
        ("documents", "ids.txt", &*id),
        ("documents", "", ""),
        ("document", "ids.txt", &id),
        ("document", "", ""),
    ] {
        let part = Part {
            name,
            file: Some(file),
            content: content.as_bytes(),
        };
        let parts = [text("action", "empty"), part];
        let answer = admin.request("POST", TRASH).parts(&parts).send().await;
        answer.wrong(&[name]);
    }
    let form = format!(
        "--x\r\nContent-Disposition: form-data; name=\"action\"\r\n\r\nempty\r\n--x\r\n\
         Content-Disposition: form-data\r\n\r\n{id}\r\n--x--\r\n"
    );
    let answer = admin.request("POST", TRASH);
    let answer = answer.content("multipart/form-data; boundary=x", &form);
    answer.send().await.wrong(&[""]);
    assert_eq!(in_trash(&viewer).await, [document]);
    // A form in several parts works like the others.
    let parts = [text("action", "restore"), text("documents", &id)];
    let answer = admin.request("POST", TRASH).parts(&parts).send().await;
    assert_eq!(answer.ok()["doc_ids"], json!([document]));
    delete(&admin, document).await;
    send(&viewer, json!({ "action": "empty" }))
        .await
        .refused(403);
    let nobody = server.user("nobody", &["delete_document"]).await;
    nobody.get(TRASH).await.refused(403);
    server.get(TRASH).send().await.refused(401);
    assert_eq!(in_trash(&admin).await, [document]);
}

#[tokio::test]
async fn the_last_deleted_document_can_be_the_first() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let mut documents = Vec::new();
    for title in ["A", "B", "C"] {
        documents.push(insert(&server, None, title).await);
    }
    let [a, b, c] = documents[..] else {
        unreachable!()
    };
    for document in [b, a, c] {
        delete(&admin, document).await;
    }
    let order = async |order: &str| ids(&admin.get(&format!("{TRASH}?ordering={order}")).await);
    assert_eq!(order("-deleted_at").await, [c, a, b]);
    assert_eq!(order("deleted_at").await, [b, a, c]);
    assert_eq!(order("title").await, [c, b, a]);
    let page = admin.get(&format!("{TRASH}?page_size=2&page=2")).await;
    let page = page.ok();
    assert_eq!((&page["count"], &page["next"]), (&json!(3), &Value::Null));
    assert_eq!(page["results"][0]["id"], a);
    admin.get(&format!("{TRASH}?page=9")).await.refused(404);
}

#[tokio::test]
async fn a_version_in_the_trash_names_its_document() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let document = insert(&server, None, "Rent").await;
    let second = "Marlowe Street ".repeat(10_000);
    let file = NewFile {
        text: second.clone(),
        original_name: Some("v2.pdf".into()),
        has_archive_file: true,
        page_count: Some(2),
        ..Default::default()
    };
    let version = file.insert_version(&server.test.database, document).await;
    let update = format!(
        "UPDATE depaper_document_files SET deleted_at = 1700000000000000 WHERE id = {version}; \
         UPDATE depaper_documents SET current_file_id = {document}"
    );
    server.test.sql(&update).await;
    let answer = admin.get(TRASH).await;
    let entry = &answer.results()[0];
    for (field, expected) in [
        ("id", json!(version)),
        ("root_document", json!(document)),
        ("title", json!("Rent")),
        ("content", json!(second)),
        ("original_file_name", json!("v2.pdf")),
        ("archived_file_name", json!("2024-03-31 Rent.pdf")),
        ("page_count", json!(2)),
        ("correspondent", Value::Null),
    ] {
        assert_eq!(entry[field], expected, "{field}");
    }
    let versions = entry["versions"].as_array().unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(
        (&versions[0]["id"], &versions[0]["is_root"]),
        (&json!(document), &json!(true))
    );
}

/// Another trash changes no answer for somebody who does not see it.
#[tokio::test]
async fn nobody_learns_about_the_trash_of_somebody_else() {
    let server = server().await;
    let anna = server.user("anna", &USER).await;
    let ben = server.user("ben", &USER).await;
    let of_ben = insert(&server, Some(ben.id), "Ben").await;
    let secret = NewDocument {
        owner: Some(anna.id),
        archive_serial_number: Some(5),
        ..NewDocument::titled("Secret")
    };
    let secret = secret.insert(&server.test.database).await;
    delete(&ben, of_ben).await;
    let ask = async || {
        let mut answers = Vec::new();
        for path in [
            "",
            "?ordering=deleted_at",
            "?page_size=1",
            "?page=2",
            "?full_perms=true",
        ] {
            answers.push(ben.get(&format!("{TRASH}{path}")).await.text);
        }
        answers
    };
    let before = ask().await;
    delete(&anna, secret).await;
    assert_eq!(ask().await, before);
    // The refusal has no title and no other number.
    let refused = send(&ben, json!({ "action": "empty", "documents": [secret] })).await;
    assert!(!refused.text.contains("Secret"));
    refused.refused(403);
}

#[tokio::test]
async fn the_search_follows_the_trash() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let document = insert(&server, None, "Zanzibar").await;
    let count = async || {
        let mut counts = Vec::new();
        for query in ["query=zanzibar", "title_search=zanzibar", "text=zanzibar"] {
            let answer = admin.get(&format!("/api/documents/?{query}")).await;
            counts.push(answer.ok()["count"].as_i64().unwrap());
        }
        counts
    };
    assert_eq!(count().await, [1, 1, 1]);
    delete(&admin, document).await;
    assert_eq!(count().await, [0, 0, 0]);
    let restore = json!({ "action": "restore", "documents": [document] });
    send(&admin, restore).await.ok();
    assert_eq!(count().await, [1, 1, 1]);
    delete(&admin, document).await;
    send(&admin, json!({ "action": "empty" })).await.ok();
    assert_eq!(count().await, [0, 0, 0]);
}
