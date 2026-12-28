//! The checks of #137: whole words and a few objects of each kind, while somebody types.

mod common;

use common::{Answer, NewDocument, NewFile, Server, TestDatabase, User};
use depaper_database::System;
use serde_json::{Value, json};

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

async fn document(server: &Server, title: &str, text: &str, owner: Option<i64>) -> i64 {
    let file = NewFile {
        text: text.into(),
        ..Default::default()
    };
    let document = NewDocument {
        owner,
        file,
        ..NewDocument::titled(title)
    };
    document.insert(&server.test.database).await
}

async fn words(user: &User<'_>, parameters: &str) -> Vec<String> {
    let path = format!("/api/search/autocomplete/?{parameters}");
    serde_json::from_value(user.get(&path).await.ok().clone()).unwrap()
}

async fn everything(user: &User<'_>, parameters: &str) -> Answer {
    user.get(&format!("/api/search/?{parameters}")).await
}

/// The kinds with their number of objects, if there are any.
fn kinds(answer: &Answer) -> Vec<(&str, usize)> {
    let fields = answer.ok().as_object().unwrap().iter();
    let lists = fields.filter_map(|(name, list)| Some((name.as_str(), list.as_array()?.len())));
    let mut lists: Vec<_> = lists.filter(|(_, count)| *count > 0).collect();
    lists.sort_unstable();
    lists
}

/// The answer is a short text and no JSON.
fn is_plain(answer: &Answer, status: u16) {
    assert_eq!(answer.status, status);
    assert!(answer.header("content-type").starts_with("text/"));
}

#[tokio::test]
async fn a_beginning_gives_the_most_frequent_words() {
    let server = server().await;
    let user = server.superuser("admin").await;
    document(&server, "a", "the tax and the invoice", None).await;
    document(&server, "b", "the Café", None).await;
    document(&server, "c", "the end", None).await;
    assert_eq!(words(&user, "term=inv").await, ["invoice"]);
    assert_eq!(words(&user, "term=CAF").await, ["cafe"]);
    assert_eq!(words(&user, "term=+caf+").await, ["cafe"]);
    assert_eq!(words(&user, "term=t").await, ["the", "tax"]);
    assert_eq!(words(&user, "term=t&limit=1").await, ["the"]);
    for large in ["1001", "99999999999999999999"] {
        let found = words(&user, &format!("term=t&limit={large}")).await;
        assert_eq!(found, ["the", "tax"]);
    }
    for nothing in ["term=", "term=the+t", "term=x"] {
        assert!(words(&user, nothing).await.is_empty(), "{nothing}");
    }
    for wrong in [
        "",
        "limit=5",
        "term=t&limit=0",
        "term=t&limit=-1",
        "term=t&limit=x",
        "term=t&limit=",
    ] {
        let path = format!("/api/search/autocomplete/?{wrong}");
        is_plain(&user.get(&path).await, 400);
    }
}

#[tokio::test]
async fn words_come_only_from_what_the_user_sees() {
    let server = server().await;
    let rights = [
        "view_document",
        "change_document",
        "view_tag",
        "add_tag",
        "change_tag",
    ];
    let ada = server.user("ada", &rights).await;
    let bob = server.user("bob", &["view_document", "view_tag"]).await;
    let stranger = server.user("stranger", &["view_tag"]).await;
    let hidden = document(&server, "Hers", "a pelican and a penguin", Some(ada.id)).await;
    let common = document(&server, "Ours", "a penguin", None).await;
    assert_eq!(words(&ada, "term=pe").await, ["penguin", "pelican"]);
    assert_eq!(words(&bob, "term=pe").await, ["penguin"]);
    let refused = stranger.get("/api/search/autocomplete/?term=pe").await;
    refused.refused(403);

    // The tag belongs to Ada, and Bob sees only the document.
    let tag = json!({ "name": "confidential", "owner": ada.id });
    let tag = ada.create("/api/tags/", tag).await;
    let change = json!({ "tags": [tag["id"]] });
    let path = format!("/api/documents/{common}/");
    ada.send("PATCH", &path, change).await.ok();
    assert_eq!(words(&ada, "term=confi").await, ["confidential"]);
    assert!(words(&bob, "term=confi").await.is_empty());

    let group = server.test.group("friends", &[]).await;
    let member = format!(
        "INSERT INTO depaper_user_groups (user_id, group_id) VALUES ({}, {group})",
        bob.id
    );
    server.test.sql(&member).await;
    let grants = json!({ "users": [], "groups": [group] });
    let nobody = json!({ "users": [], "groups": [] });
    let share = json!({ "set_permissions": { "view": grants, "change": nobody } });
    let path = format!("/api/documents/{hidden}/");
    ada.send("PATCH", &path, share).await.ok();
    assert_eq!(words(&bob, "term=pe").await, ["penguin", "pelican"]);
}

#[tokio::test]
async fn the_quick_search_has_three_objects_of_each_kind() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    for number in 1..=5 {
        let name = json!({ "name": format!("Bill {number}") });
        for path in ["tags", "correspondents", "document_types"] {
            admin.create(&format!("/api/{path}/"), name.clone()).await;
        }
    }
    document(&server, "Letter", "it has the bill", None).await;
    document(&server, "Bill of may", "text", None).await;
    let account = json!({
        "name": "ÉBILLING", "imap_server": "mail.example.org", "imap_port": 993,
        "username": "a", "password": "x",
    });
    admin.create("/api/mail_accounts/", account).await;
    let field = json!({ "name": "Unbilled", "data_type": "string" });
    admin.create("/api/custom_fields/", field).await;

    let found = everything(&admin, "query=bill").await;
    let expected = [
        ("correspondents", 3),
        ("custom_fields", 1),
        ("document_types", 3),
        ("documents", 2),
        ("mail_accounts", 1),
        ("tags", 3),
    ];
    assert_eq!(kinds(&found), expected);
    assert_eq!(found.ok()["total"], 13);
    assert_eq!(found.ok().as_object().unwrap().len(), 13);
    // The title counts more than the text.
    let first = &found.ok()["documents"][0];
    let fields: Vec<_> = first.as_object().unwrap().keys().collect();
    assert_eq!(first["title"], "Bill of may");
    assert_eq!(fields, ["created", "id", "title"]);
    assert_ne!(found.ok()["mail_accounts"][0]["password"], "x");
    // Capitals do not count in a name, but accents do.
    let small = everything(&admin, "query=%C3%A9bill").await;
    assert_eq!(kinds(&small), [("mail_accounts", 1)]);
    let without_accent = everything(&admin, "query=ebill").await;
    assert!(kinds(&without_accent).is_empty());

    for (parameters, documents) in [
        ("query=bill&db_only=true", 1),
        ("query=bill&db_only=1", 1),
        ("query=bill&db_only=false", 2),
        ("query=has+the&db_only=true", 0),
    ] {
        let found = everything(&admin, parameters).await;
        let found = found.ok()["documents"].as_array().unwrap();
        assert_eq!(found.len(), documents, "{parameters}");
    }
    let long = format!("query={}", "x".repeat(4097));
    for wrong in ["", "query=", "query=in", "query=+++", &long] {
        is_plain(&everything(&admin, wrong).await, 400);
    }
}

#[tokio::test]
async fn each_kind_of_the_quick_search_needs_its_own_permission() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    document(&server, "Bill", "text", None).await;
    document(&server, "Secret bill", "text", Some(admin.id)).await;
    let own = json!({ "name": "Bill", "owner": admin.id });
    for path in ["tags", "correspondents"] {
        admin.create(&format!("/api/{path}/"), own.clone()).await;
    }
    let common = json!({ "name": "Common bill", "owner": Value::Null });
    admin.create("/api/tags/", common).await;

    let nobody = server.user("nobody", &[]).await;
    let found = everything(&nobody, "query=bill").await;
    assert!(kinds(&found).is_empty());
    assert_eq!(found.ok()["total"], 0);
    let reader = server.user("reader", &["view_document"]).await;
    let found = everything(&reader, "query=bill").await;
    assert_eq!(kinds(&found), [("documents", 1)]);
    let of_tags = server.user("tags", &["view_tag"]).await;
    let found = everything(&of_tags, "query=bill").await;
    assert_eq!(kinds(&found), [("tags", 1)]);
    assert_eq!(found.ok()["tags"][0]["name"], "Common bill");
    let without = server.get("/api/search/?query=bill").send().await;
    assert_eq!(without.status, 401);
}
