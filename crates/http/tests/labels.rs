//! Correspondents, document types and tags as a client sees them: the checks of
//! #37 and #38. The rules have their tests in `crates/core/tests`, on every
//! system.

mod common;

use axum::http::StatusCode;
use common::{NewDocument, Server, TestDatabase, User, insert};
use depaper_core::{Date, Month};
use depaper_database::System;
use serde_json::{Value, json};

const CORRESPONDENTS: &str = "/api/correspondents/";
const TAGS: &str = "/api/tags/";
const EDITOR: [&str; 9] = [
    "view_document",
    "view_correspondent",
    "add_correspondent",
    "change_correspondent",
    "delete_correspondent",
    "view_tag",
    "add_tag",
    "change_tag",
    "delete_tag",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

fn path(list: &str, object: &Value) -> String {
    format!("{list}{}/", object["id"])
}

/// A tag below another one.
async fn tag(user: &User<'_>, name: &str, parent: &Value) -> Value {
    let tag = json!({ "name": name, "parent": parent["id"] });
    user.create(TAGS, tag).await
}

#[tokio::test]
async fn a_correspondent_has_the_fields_of_the_contract() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let new = anna
        .create(CORRESPONDENTS, json!({ "name": " Ünï & Söhne/GmbH " }))
        .await;
    let mut expected = json!({
        "id": new["id"],
        "slug": "uni-sohnegmbh",
        "name": "Ünï & Söhne/GmbH",
        "match": "",
        "matching_algorithm": 1,
        "is_insensitive": true,
        "owner": anna.id,
        "user_can_change": true,
    });
    assert_eq!(new, expected);
    expected["document_count"] = 0.into();
    let list = anna.get(CORRESPONDENTS).await;
    assert_eq!(list.results(), &[expected.clone()]);
    let one = path(CORRESPONDENTS, &new);
    let changed = anna
        .send("PATCH", &one, json!({ "is_insensitive": true }))
        .await;
    assert_eq!(changed.ok(), &expected);
    expected["last_correspondence"] = Value::Null;
    assert_eq!(anna.get(&one).await.ok(), &expected);
    let list = anna
        .get("/api/correspondents/?last_correspondence=true")
        .await;
    assert_eq!(list.results(), &[expected]);

    let same = json!({ "name": "Ünï & Söhne/GmbH" });
    anna.send("POST", CORRESPONDENTS, same.clone())
        .await
        .wrong(&["error"]);
    let nobody = json!({ "name": "Ünï & Söhne/GmbH", "owner": null });
    anna.create(CORRESPONDENTS, nobody).await;
    // The second one refers to a group that is still open.
    for pattern in ["[", r"(((\2)|)\p{L}){2}"] {
        let expression = json!({ "name": "x", "match": pattern, "matching_algorithm": 4 });
        let refused = anna.send("POST", CORRESPONDENTS, expression).await;
        refused.wrong(&["match"]);
    }
    assert_eq!(
        anna.send("PUT", &one, json!({ "name": "y" })).await.ok()["owner"],
        Value::Null
    );
}

#[tokio::test]
async fn counts_have_only_documents_that_the_user_can_see() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let admin = server.superuser("admin").await;
    let bank = json!({ "name": "Bank", "owner": null });
    let bank = admin.create(CORRESPONDENTS, bank).await;
    let other = admin
        .create(CORRESPONDENTS, json!({ "name": "Zoo", "owner": null }))
        .await;
    let mut ids = Vec::new();
    for (owner, day) in [(Some(anna.id), 9), (None, 5)] {
        let document = NewDocument {
            owner,
            correspondent: bank["id"].as_i64(),
            created: Date::from_calendar_date(2024, Month::May, day).unwrap(),
            ..Default::default()
        };
        ids.push(document.insert(&server.test.database).await);
    }
    let one = path(CORRESPONDENTS, &bank);
    let state = async |user: &User<'_>| {
        let answer = user.get(&one).await.json;
        let list = "/api/correspondents/?last_correspondence=1&ordering=-last_correspondence";
        let list = user.get(list).await;
        let last = &answer["last_correspondence"];
        assert_eq!(&list.results()[0]["last_correspondence"], last);
        (answer["document_count"].as_i64().unwrap(), last.clone())
    };
    assert_eq!(state(&anna).await, (2, json!("2024-05-09")));
    assert_eq!(state(&bert).await, (1, json!("2024-05-05")));
    assert_eq!(state(&admin).await, (2, json!("2024-05-09")));
    let by_count = async |order: &str| {
        let list = bert
            .get(&format!("{CORRESPONDENTS}?ordering={order}"))
            .await;
        list.names().first().map(|name| (*name).to_owned()).unwrap()
    };
    assert_eq!(by_count("-document_count").await, "Bank");
    assert_eq!(by_count("document_count").await, "Zoo");
    // The order works without the field too.
    assert_eq!(by_count("-last_correspondence").await, "Bank");
    let filtered = async |query: &str| bert.get(&format!("{CORRESPONDENTS}?{query}")).await;
    filtered("id__in=a").await.wrong(&["id__in"]);
    assert_eq!(
        filtered(&format!("id__in={}", other["id"])).await.names(),
        ["Zoo"]
    );

    let trashed = format!("/api/documents/{}/", ids[1]);
    let answer = admin.delete(&trashed).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    assert_eq!(state(&anna).await, (1, json!("2024-05-09")));
    assert_eq!(state(&bert).await, (0, Value::Null));

    assert_eq!(admin.delete(&one).await.status, StatusCode::NO_CONTENT);
    let document = anna.get(&format!("/api/documents/{}/", ids[0])).await;
    assert_eq!(document.ok()["correspondent"], Value::Null);
}

#[tokio::test]
async fn a_tag_has_the_fields_of_the_contract() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let new = anna.create(TAGS, json!({ "name": "Root" })).await;
    let mut expected = json!({
        "id": new["id"],
        "slug": "root",
        "name": "Root",
        "match": "",
        "matching_algorithm": 1,
        "is_insensitive": true,
        "color": "#a6cee3",
        "text_color": "#000000",
        "is_inbox_tag": false,
        "parent": null,
        "children": [],
        "owner": anna.id,
        "user_can_change": true,
    });
    assert_eq!(new, expected);
    expected["document_count"] = 0.into();
    let one = path(TAGS, &new);
    assert_eq!(anna.get(&one).await.ok(), &expected);
    let change = json!({ "color": "#1F78b4", "is_inbox_tag": true });
    let changed = anna.send("PATCH", &one, change).await;
    assert_eq!(changed.ok()["color"], "#1F78b4");
    assert_eq!(changed.json["text_color"], "#ffffff");
    assert_eq!(changed.json["is_inbox_tag"], true);
    for wrong in ["", "red", "#abc", "#1234567", "#12345g"] {
        let answer = anna.send("PATCH", &one, json!({ "color": wrong })).await;
        answer.wrong(&["color"]);
    }
    anna.send("PATCH", &one, json!({ "color": null }))
        .await
        .wrong(&["color"]);
    let missing = json!({ "name": "x", "parent": 999 });
    anna.send("POST", TAGS, missing).await.wrong(&["parent"]);
}

#[tokio::test]
async fn a_tree_shows_its_branches() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let mut chain = vec![tag(&anna, "level 1", &Value::Null).await];
    for level in 2..=5 {
        let next = tag(&anna, &format!("level {level}"), chain.last().unwrap()).await;
        chain.push(next);
    }
    let sixth = json!({ "name": "level 6", "parent": chain[4]["id"] });
    anna.send("POST", TAGS, sixth).await.wrong(&["parent"]);
    let root = path(TAGS, &chain[0]);
    let mut branch = anna.get(&root).await.json;
    for tag in &chain {
        assert_eq!(branch["id"], tag["id"]);
        assert_eq!(branch["document_count"], 0);
        assert_eq!(branch["user_can_change"], true);
        branch = branch["children"][0].clone();
    }
    assert_eq!(branch, Value::Null);
    for parent in [&chain[0], &chain[4]] {
        let answer = anna
            .send("PATCH", &root, json!({ "parent": parent["id"] }))
            .await;
        answer.wrong(&["parent"]);
    }

    let list = "/api/tags/?name__iexact=level 1".replace(' ', "%20");
    let request = |version| {
        let accept = format!("application/json; version={version}");
        anna.request("GET", &list).header("accept", accept).send()
    };
    let old = request(9).await;
    assert_eq!(
        (&old.ok()["count"], &old.json["display_count"]),
        (&json!(1), &json!(5))
    );
    let ids: Vec<_> = chain.iter().map(|tag| tag["id"].clone()).collect();
    assert_eq!(old.json["all"], Value::from(ids));
    let new = request(10).await;
    assert_eq!(new.ok()["display_count"], 5);
    assert!(new.json.get("all").is_none());

    // Every tag is an entry of its own, and the children follow the same order.
    tag(&anna, "a second one", &chain[0]).await;
    let backward = anna.get("/api/tags/?ordering=-name&full_perms=true").await;
    assert_eq!(backward.names().len(), 6);
    let root = backward
        .results()
        .iter()
        .find(|tag| tag["name"] == "level 1")
        .unwrap();
    assert_eq!(root["children"][0]["name"], "level 2");
    assert_eq!(root["children"][1]["name"], "a second one");
    assert!(root["children"][0]["permissions"]["view"].is_object());
    assert!(root["children"][0].get("user_can_change").is_none());
}

#[tokio::test]
async fn a_client_loads_a_tree_in_pages() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    for number in 0..30 {
        let root = tag(&anna, &format!("root {number:02}"), &Value::Null).await;
        if number % 10 == 0 {
            tag(&anna, &format!("child {number:02}"), &root).await;
        }
    }
    let mut names = Vec::new();
    for page in 1..=2 {
        let list = anna.get(&format!("{TAGS}?is_root=true&page={page}")).await;
        assert_eq!(
            (&list.ok()["count"], &list.json["display_count"]),
            (&json!(30), &json!(33))
        );
        names.extend(list.names().into_iter().map(str::to_owned));
    }
    assert_eq!(names.len(), 30);
    assert!(names.iter().all(|name| name.starts_with("root")));
    for (query, count) in [
        ("is_root=false", 3),
        ("is_root=0", 3),
        ("is_root=True", 30),
        ("is_root=maybe", 33),
        ("is_root=", 33),
    ] {
        let list = anna.get(&format!("{TAGS}?{query}")).await;
        assert_eq!(list.ok()["count"], count, "{query}");
    }
}

#[tokio::test]
async fn hidden_tags_stop_a_deletion() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let parent = tag(&bert, "of Bert", &Value::Null).await;
    let grants = common::grants(&[anna.id], &[]);
    let one = path(TAGS, &parent);
    bert.send("PATCH", &one, json!({ "set_permissions": grants }))
        .await
        .ok();
    let child = tag(&anna, "secret", &parent).await;
    assert_eq!(bert.get(&one).await.ok()["children"], json!([]));
    assert_eq!(bert.get(TAGS).await.json["display_count"], 1);
    let refused = bert.delete(&one).await;
    refused.refused(403);
    assert!(!refused.text.contains("secret"), "{}", refused.text);
    anna.get(&path(TAGS, &child)).await.ok();
    assert_eq!(admin.delete(&one).await.status, StatusCode::NO_CONTENT);
    assert_eq!(admin.get(TAGS).await.json["count"], 0);
}

/// The changes have their tests in `apps/depaper/tests/storage_paths.rs`.
#[tokio::test]
async fn storage_paths_can_be_read() {
    const PATHS: &str = "/api/storage_paths/";
    let server = server().await;
    let anna = server
        .user(
            "anna",
            &["view_document", "view_storagepath", "change_storagepath"],
        )
        .await;
    let bert = server.user("bert", &["view_document"]).await;
    let database = &server.test.database;
    let mut connection = database.connection().await.unwrap();
    for (id, name, path, owner) in [
        (1, "Shelf", "b/{{ title }}", Some(anna.id)),
        (2, "Attic", "c/{{ title }}", None),
        (3, "Secret", "a/{{ title }}", Some(bert.id)),
    ] {
        let row = [
            ("id", id.into()),
            ("name", name.into()),
            ("name_sort", name.to_lowercase().into()),
            ("name_fold", name.to_lowercase().into()),
            ("path", path.into()),
            ("match_text", "".into()),
            ("match_algorithm", 0.into()),
            ("match_ignores_case", true.into()),
            ("owner_id", owner.into()),
        ];
        insert(&mut connection, "depaper_storage_paths", row).await;
    }
    drop(connection);
    for owner in [anna.id, bert.id] {
        let document = NewDocument {
            owner: Some(owner),
            storage_path: Some(1),
            ..NewDocument::titled("x")
        };
        document.insert(database).await;
    }

    assert_eq!(
        *anna.get(&format!("{PATHS}1/")).await.ok(),
        json!({
            "id": 1, "slug": "shelf", "name": "Shelf", "path": "b/{{ title }}",
            "match": "", "matching_algorithm": 0, "is_insensitive": true,
            "owner": anna.id, "user_can_change": true, "document_count": 1,
        })
    );
    for (query, names) in [
        ("", ["Attic", "Shelf"].as_slice()),
        ("?ordering=path", &["Shelf", "Attic"]),
        ("?ordering=-document_count", &["Shelf", "Attic"]),
        ("?name__icontains=SHE", &["Shelf"]),
        ("?id__in=2,3", &["Attic"]),
    ] {
        let list = anna.get(&format!("{PATHS}{query}")).await;
        assert_eq!(list.names(), names, "{query}");
    }
    anna.get(&format!("{PATHS}3/")).await.refused(404);
    bert.get(PATHS).await.refused(403);
    let one = format!("{PATHS}1/");
    let body = json!({ "name": "x", "path": "x" });
    for (user, method, path, status) in [
        (&bert, "PATCH", one.as_str(), 403),
        (&anna, "POST", PATHS, 403),
    ] {
        let answer = user.send(method, path, body.clone()).await;
        answer.refused(status);
    }
}
