//! `POST /api/storage_paths/test/` shows the name that a template gives, and
//! tells a user nothing that they cannot see.

#[path = "../../../crates/http/tests/common/mod.rs"]
mod common;

use std::time::Instant;

use common::{NewDocument, NewFile, Server, TestDatabase, grants};
use depaper_database::System;
use serde_json::{Value, json};

const TEST: &str = "/api/storage_paths/test/";

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

fn body(path: &str, document: i64) -> Value {
    json!({ "path": path, "document": document })
}

#[tokio::test]
async fn a_template_shows_the_name_of_a_document() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let bank = json!({ "name": "Bank: A/B", "matching_algorithm": 0 });
    let bank = admin.create("/api/correspondents/", bank).await["id"].as_i64();
    let database = &server.test.database;
    let new = NewDocument {
        title: "Rent \"May\"".into(),
        correspondent: bank,
        file: NewFile {
            text: "The text of the letter".into(),
            mime_type: "image/png".into(),
            original_name: Some("scan 1.jpeg".into()),
            page_count: Some(3),
            ..Default::default()
        },
        ..Default::default()
    };
    let id = new.insert(database).await;
    let second = NewFile {
        text: "newer".into(),
        page_count: Some(1),
        ..Default::default()
    };
    second.insert_version(database, id).await;
    for (template, name) in [
        (
            "{{ created_year }}/{{ correspondent }}/{{ title }}",
            json!("2024/Bank- A-B/Rent -May-.png"),
        ),
        // Everything is about the first file.
        (
            "{{ document.content }} {{ document.page_count }} {{ original_name }} \
             {{ document.filename }}",
            json!("The text of the letter 3 scan 1 0000001.png.png"),
        ),
        ("{{ document_type }}/x", json!("none/x.png")),
        ("/abs/./x/ ", json!("abs/x.png")),
        ("{{ document_type[1:0] }}", json!("")),
        ("/", json!("")),
        // The old form is a text like all others.
        ("{title}", json!("{title}.png")),
        ("{{ title", Value::Null),
        ("{{ nope }}", Value::Null),
        ("../{{ title }}", Value::Null),
        ("a/../b", Value::Null),
    ] {
        let answer = admin.send("POST", TEST, body(template, id)).await;
        assert_eq!(answer.ok(), &name, "{template}");
    }
    // The preview has no limit for the length, as in the reference.
    let long = format!("{}{{{{ title }}}}", "x".repeat(300));
    let answer = admin.send("POST", TEST, body(&long, id)).await;
    assert!(answer.ok().as_str().unwrap().len() > 300);
    // Nothing is stored.
    assert_eq!(admin.get("/api/storage_paths/").await.results().len(), 0);
}

#[tokio::test]
async fn wrong_values_have_their_field() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = NewDocument::default().insert(&server.test.database).await;
    let gone = NewDocument::default().insert(&server.test.database).await;
    admin.delete(&format!("/api/documents/{gone}/")).await;
    let long = "x".repeat(16_385);
    for (input, fields) in [
        (json!({}), &["document", "path"][..]),
        (json!({ "path": "a" }), &["document"]),
        (json!({ "document": id }), &["path"]),
        (body("", id), &["path"]),
        (body(" \n", id), &["path"]),
        (body("a\0", id), &["path"]),
        (body(&long, id), &["path"]),
        (json!({ "path": null, "document": id }), &["path"]),
        (json!({ "path": "a", "document": null }), &["document"]),
        (json!({ "path": "a", "document": "x" }), &["document"]),
        (body("a", 99), &["document"]),
        (body("a", gone), &["document"]),
    ] {
        admin.send("POST", TEST, input).await.wrong(fields);
    }
    admin.get(TEST).await.refused(405);
}

#[tokio::test]
async fn a_user_learns_nothing_that_is_hidden() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let rights = [
        "view_document",
        "view_correspondent",
        "view_documenttype",
        "view_storagepath",
        "view_tag",
    ];
    let reader = server.user("reader", &rights).await;
    let other = server
        .user("other", &["view_storagepath", "add_storagepath"])
        .await;
    let owner = admin.id;
    let hidden = async |kind: &str| {
        let label = json!({ "name": format!("Secret {kind}"), "owner": owner });
        let created = admin.create(&format!("/api/{kind}/"), label).await;
        created["id"].as_i64()
    };
    let new = NewDocument {
        title: "Shown".into(),
        owner: Some(owner),
        correspondent: hidden("correspondents").await,
        document_type: hidden("document_types").await,
        tags: hidden("tags").await.into_iter().collect(),
        ..Default::default()
    };
    let database = &server.test.database;
    let (shown, not_shown) = (new.insert(database).await, new.insert(database).await);
    let paths = format!(
        "UPDATE depaper_document_files SET original_path = 'Secret correspondents/' || id; \
         UPDATE depaper_documents SET title = 'Shown' WHERE id = {shown}"
    );
    server.test.sql(&paths).await;
    let field = json!({ "name": "Secret field", "data_type": "string" });
    let field = admin.create("/api/custom_fields/", field).await["id"].clone();
    let share = json!({
        "set_permissions": grants(&[reader.id], &[]),
        "custom_fields": [{ "field": field, "value": "x" }],
    });
    let shared = format!("/api/documents/{shown}/");
    admin.send("PATCH", &shared, share).await.ok();

    let everything = "{{ title }} {{ correspondent }} {{ document_type }} {{ tag_list }} \
                      {{ owner_username }} {{ document.correspondent }} {{ document.owner }} \
                      {{ document.tags }} {{ custom_fields.keys() | list }} \
                      {{ document.filename }}";
    let seen = admin.send("POST", TEST, body(everything, shown)).await;
    let seen = seen.ok().as_str().unwrap().to_owned();
    assert_eq!(seen.matches("Secret").count(), 7, "{seen}");
    let seen = reader.send("POST", TEST, body(everything, shown)).await;
    let expected = "Shown none none  none None None [] [] None.pdf";
    assert_eq!(seen.ok(), &json!(expected));

    // A hidden document is like one that does not exist.
    let hidden = reader
        .send("POST", TEST, body("{{ title }}", not_shown))
        .await;
    hidden.wrong(&["document"]);
    let missing = reader.send("POST", TEST, body("{{ title }}", 99)).await;
    let text = |answer: &Value| answer.to_string().replace(&not_shown.to_string(), "99");
    assert_eq!(text(&hidden.json), text(&missing.json));
    other
        .send("POST", TEST, body("a", shown))
        .await
        .refused(403);
}

/// Two bad templates of one user use one place, so another user still gets an
/// answer in time.
#[tokio::test(flavor = "multi_thread")]
async fn bad_templates_of_one_user_do_not_stop_the_others() {
    let server = server().await;
    let [bad, good] = [
        server.superuser("bad").await,
        server.superuser("good").await,
    ];
    let id = NewDocument::default().insert(&server.test.database).await;
    let heavy = "{% for a in range(9999) %}{% for b in range(9999) %}{% endfor %}{% endfor %}";
    let start = Instant::now();
    bad.send("POST", TEST, body(heavy, id)).await.ok();
    let time_of_one = start.elapsed();
    let bad =
        futures_util::future::join_all((0..20).map(|_| bad.send("POST", TEST, body(heavy, id))));
    let good = async {
        let start = Instant::now();
        let answer = good.send("POST", TEST, body("{{ title }}", id)).await;
        assert_eq!(answer.ok(), &json!("Letter.pdf"));
        start.elapsed()
    };
    let (bad, time) = tokio::join!(bad, good);
    assert!(bad.iter().all(|answer| answer.ok().is_null()));
    assert!(time < time_of_one * 5, "{time:?} beside {time_of_one:?}");
}
