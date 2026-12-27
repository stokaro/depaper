//! `GET /api/statistics/`: how much the archive has, as far as the user sees it
//! (#493).

mod common;

use common::{NewDocument, NewFile, Server, TestDatabase, User, grants};
use depaper_database::System;
use serde_json::{Value, json};

const PATH: &str = "/api/statistics/";

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

async fn statistics(user: &User<'_>) -> Value {
    user.get(PATH).await.ok().clone()
}

/// A document of this user with one text and one type of file.
async fn add(server: &Server, owner: i64, mime_type: &str, text: &str) -> i64 {
    let file = NewFile {
        mime_type: mime_type.into(),
        text: text.into(),
        ..Default::default()
    };
    let new = NewDocument {
        file,
        owner: Some(owner),
        ..NewDocument::titled("Bill")
    };
    new.insert(&server.test.database).await
}

async fn create(user: &User<'_>, path: &str, object: Value) -> i64 {
    let answer = user.send("POST", path, object).await;
    assert_eq!(answer.status.as_u16(), 201, "{}", answer.text);
    answer.json["id"].as_i64().unwrap()
}

#[tokio::test]
async fn a_new_archive_has_nothing() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let empty = json!({
        "documents_total": 0,
        "documents_inbox": null,
        "inbox_tag": null,
        "inbox_tags": null,
        "document_file_type_counts": [],
        "character_count": 0,
        "character_count_is_complete": true,
        "tag_count": 0,
        "correspondent_count": 0,
        "document_type_count": 0,
        "storage_path_count": 0,
        "current_asn": 0,
    });
    assert_eq!(statistics(&admin).await, empty);
    server.get(PATH).send().await.refused(401);
    // Each user may ask, also one without any permission.
    let nobody = server.user("nobody", &[]).await;
    assert_eq!(statistics(&nobody).await, empty);
    // Without the right to see documents, also the own ones do not count.
    add(&server, nobody.id, "application/pdf", "text").await;
    assert_eq!(statistics(&nobody).await, empty);
    assert_eq!(statistics(&admin).await["documents_total"], 1);
}

#[tokio::test]
async fn each_user_counts_the_own_objects_and_the_right_shows_all() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let rights = [
        "view_document",
        "add_tag",
        "view_tag",
        "add_correspondent",
        "view_correspondent",
        "change_document",
    ];
    let anna = server.user("anna", &rights).await;
    let bert = server.user("bert", &rights).await;
    let watcher = server
        .user("watcher", &["view_document", "view_global_statistics"])
        .await;
    for text in ["one", "two", "Grüße"] {
        add(&server, anna.id, "application/pdf", text).await;
    }
    let first = add(&server, bert.id, "text/plain", "four").await;
    let second = add(&server, bert.id, "application/pdf", "12345").await;
    let number = json!({ "archive_serial_number": 70 });
    let path = format!("/api/documents/{second}/");
    bert.send("PATCH", &path, number).await.ok();
    let inbox = json!({ "name": "Inbox of Bert", "is_inbox_tag": true });
    let tag = create(&bert, "/api/tags/", inbox).await;
    let tagged = json!({ "tags": [tag] });
    let path = format!("/api/documents/{first}/");
    bert.send("PATCH", &path, tagged).await.ok();
    create(&bert, "/api/correspondents/", json!({ "name": "Shop" })).await;

    let of_anna = statistics(&anna).await;
    assert_eq!(of_anna["documents_total"], 3);
    assert_eq!(of_anna["character_count"], 11, "letters, and not bytes");
    assert_eq!(of_anna["current_asn"], 0);
    // Nothing says that there are others.
    for name in ["documents_inbox", "inbox_tag", "inbox_tags"] {
        assert_eq!(of_anna[name], Value::Null, "{name}");
    }
    assert_eq!(of_anna["tag_count"], 0);
    assert_eq!(of_anna["correspondent_count"], 0);

    let of_bert = statistics(&bert).await;
    assert_eq!(of_bert["documents_total"], 2);
    assert_eq!(of_bert["character_count"], 9);
    assert_eq!(of_bert["documents_inbox"], 1);
    assert_eq!(of_bert["inbox_tag"], tag);
    assert_eq!(of_bert["inbox_tags"], json!([tag]));
    assert_eq!(of_bert["current_asn"], 70);
    assert_eq!(of_bert["tag_count"], 1);
    let types = json!([
        { "mime_type": "application/pdf", "mime_type_count": 1 },
        { "mime_type": "text/plain", "mime_type_count": 1 },
    ]);
    assert_eq!(of_bert["document_file_type_counts"], types);

    for user in [&admin, &watcher] {
        let all = statistics(user).await;
        assert_eq!(all["documents_total"], 5);
        assert_eq!(all["character_count"], 20);
        assert_eq!(all["documents_inbox"], 1);
        assert_eq!(all["current_asn"], 70);
        assert_eq!(all["tag_count"], 1);
        assert_eq!(all["correspondent_count"], 1);
        let first = &all["document_file_type_counts"][0];
        assert_eq!(first["mime_type"], "application/pdf");
        assert_eq!(first["mime_type_count"], 4);
    }
    // The watcher still sees no document of somebody else.
    let list = watcher.get("/api/documents/").await;
    assert_eq!(list.ok()["count"], 0);
}

#[tokio::test]
async fn the_inbox_is_the_one_of_the_list() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &["view_document", "view_tag"]).await;
    let mut tags = Vec::new();
    for (name, is_inbox_tag) in [("New", true), ("Mail", true), ("House", false)] {
        let new = json!({ "name": name, "is_inbox_tag": is_inbox_tag });
        tags.push(create(&admin, "/api/tags/", new).await);
    }
    // Anna sees only one of the two inbox tags.
    let shared = json!({ "set_permissions": grants(&[anna.id], &[]) });
    let path = format!("/api/tags/{}/", tags[0]);
    admin.send("PATCH", &path, shared).await.ok();
    for used in [&tags[..1], &tags[..2], &tags[1..2], &tags[2..], &[]] {
        let id = add(&server, anna.id, "application/pdf", "x").await;
        let path = format!("/api/documents/{id}/");
        admin
            .send("PATCH", &path, json!({ "tags": used }))
            .await
            .ok();
    }
    for (user, expected) in [(&admin, 3), (&anna, 2)] {
        let answer = statistics(user).await;
        assert_eq!(answer["documents_inbox"], expected);
        let list = user.get("/api/documents/?is_in_inbox=true").await;
        assert_eq!(list.ok()["count"], expected);
    }
    assert_eq!(statistics(&anna).await["inbox_tags"], json!([tags[0]]));
    assert_eq!(statistics(&admin).await["inbox_tags"], json!(tags[..2]));

    for tag in &tags[..2] {
        let path = format!("/api/tags/{tag}/");
        let change = json!({ "is_inbox_tag": false });
        admin.send("PATCH", &path, change).await.ok();
    }
    let without = statistics(&admin).await;
    for name in ["documents_inbox", "inbox_tag", "inbox_tags"] {
        assert_eq!(without[name], Value::Null, "{name}");
    }
}

#[tokio::test]
async fn a_version_and_the_trash_do_not_count() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let main = add(&server, admin.id, "application/pdf", "12345").await;
    let other = add(&server, admin.id, "image/png", "123").await;
    let newer = NewFile {
        mime_type: "text/plain".into(),
        text: "1234567".into(),
        ..Default::default()
    };
    newer.insert_version(&server.test.database, main).await;
    let with_version = statistics(&admin).await;
    assert_eq!(with_version["documents_total"], 2);
    // The newest text counts, and the type of the first file.
    assert_eq!(with_version["character_count"], 10);
    let types = json!([
        { "mime_type": "application/pdf", "mime_type_count": 1 },
        { "mime_type": "image/png", "mime_type_count": 1 },
    ]);
    assert_eq!(with_version["document_file_type_counts"], types);

    let path = format!("/api/documents/{other}/");
    admin.send("DELETE", &path, Value::Null).await;
    let after = statistics(&admin).await;
    assert_eq!(after["documents_total"], 1);
    assert_eq!(after["character_count"], 7);
}
