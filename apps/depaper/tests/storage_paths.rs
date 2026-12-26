//! Storage paths as a client changes them, and `POST /api/storage_paths/test/`:
//! it shows the name that a template gives, and tells a user nothing that they
//! cannot see. The tests are here, because a template needs the program.

#[path = "../../../crates/http/tests/common/mod.rs"]
mod common;

use std::time::Instant;

use common::{NewDocument, NewFile, Server, TestDatabase, grants};
use depaper_database::System;
use serde_json::{Value, json};

const PATHS: &str = "/api/storage_paths/";
const TEST: &str = "/api/storage_paths/test/";
const EDITOR: [&str; 4] = [
    "view_storagepath",
    "add_storagepath",
    "change_storagepath",
    "delete_storagepath",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

fn body(path: &str, document: i64) -> Value {
    json!({ "path": path, "document": document })
}

#[tokio::test]
async fn a_storage_path_has_the_fields_of_the_contract() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let template = "{{ correspondent }}/{{ title }}";
    let input = json!({ "name": " By sender ", "path": template });
    let new = anna.create(PATHS, input).await;
    let mut expected = json!({
        "id": new["id"], "slug": "by-sender", "name": "By sender", "path": template,
        "match": "", "matching_algorithm": 1, "is_insensitive": true,
        "owner": anna.id, "user_can_change": true,
    });
    assert_eq!(new, expected);
    expected["document_count"] = 0.into();
    let one = format!("{PATHS}{}/", new["id"]);
    assert_eq!(*anna.get(&one).await.ok(), expected);

    // The older style becomes the current one, and a slash at the start stays.
    for (path, stored) in [
        ("{correspondent}/{title}", template),
        (
            "/{{ created_year }}/{title}",
            "/{{ created_year }}/{{ title }}",
        ),
        // Nobody knows the fields of an installation here.
        (
            "{{ custom_fields['No such'].value }}/x",
            "{{ custom_fields['No such'].value }}/x",
        ),
    ] {
        let changed = anna.send("PATCH", &one, json!({ "path": path })).await;
        assert_eq!(changed.ok()["path"], stored);
        assert_eq!(anna.get(&one).await.ok()["path"], stored);
    }
    // Some documents get no name from these, and keep their default names.
    for path in ["{% if title == 'x' %}x{% endif %}", "/", &"x/".repeat(600)] {
        let changed = anna.send("PATCH", &one, json!({ "path": path })).await;
        assert_eq!(changed.ok()["path"], path);
    }
    let last = anna.get(&one).await.ok()["path"].clone();
    let long = "x".repeat(16_385);
    for path in [
        "",
        " \n",
        "{{ nope }}/x",
        "../../x/{{ title }}",
        "{{ title ",
        "a/../b",
        "..",
        "{% if a %}",
        "{{ title }}\0",
        &long,
    ] {
        let input = json!({ "name": "Another", "path": path });
        anna.send("POST", PATHS, input.clone())
            .await
            .wrong(&["path"]);
        anna.send("PUT", &one, input).await.wrong(&["path"]);
    }
    anna.send("POST", PATHS, json!({}))
        .await
        .wrong(&["name", "path"]);
    anna.send("PUT", &one, json!({ "name": "x" }))
        .await
        .wrong(&["path"]);
    let same_name = json!({ "name": "By sender", "path": "x" });
    anna.send("POST", PATHS, same_name).await.wrong(&["error"]);
    let found = anna.get(PATHS).await;
    assert_eq!(found.names(), ["By sender"]);
    assert_eq!(found.results()[0]["path"], last);

    assert_eq!(anna.delete(&one).await.status, 204);
    anna.get(&one).await.refused(404);
}

/// v3.6.3 accepts some templates that Depaper refuses. A client sends all fields
/// back.
#[tokio::test]
async fn an_old_template_does_not_stop_other_changes() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let new = anna
        .create(PATHS, json!({ "name": "Old", "path": "x" }))
        .await;
    let one = format!("{PATHS}{}/", new["id"]);
    let old = "UPDATE depaper_storage_paths SET path = '{{ nope }}/{title}'";
    server.test.sql(old).await;
    let input = json!({ "name": "New", "path": "{{ nope }}/{title}" });
    let changed = anna.send("PUT", &one, input).await;
    assert_eq!(changed.ok()["name"], "New");
    assert_eq!(changed.ok()["path"], "{{ nope }}/{title}");
    let input = json!({ "path": "{{ nope }}/{{ title }}" });
    anna.send("PATCH", &one, input).await.wrong(&["path"]);
}

#[tokio::test]
async fn a_user_changes_only_storage_paths_with_the_right_for_it() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let reader = server.user("reader", &["view_storagepath"]).await;
    let mut paths = Vec::new();
    for name in ["Private", "Shown", "Shared"] {
        let new = anna
            .create(PATHS, json!({ "name": name, "path": name }))
            .await;
        paths.push((new["id"].clone(), format!("{PATHS}{}/", new["id"])));
    }
    for ((_, path), grants) in paths[1..]
        .iter()
        .zip([grants(&[bert.id], &[]), grants(&[bert.id], &[bert.id])])
    {
        let share = json!({ "set_permissions": grants });
        anna.send("PATCH", path, share).await.ok();
    }
    assert_eq!(bert.get(PATHS).await.names(), ["Shared", "Shown"]);
    // The answer does not depend on the template.
    for template in ["{{ nope }}", "x"] {
        let input = json!({ "path": template });
        bert.send("PATCH", &paths[0].1, input.clone())
            .await
            .refused(404);
        bert.send("PATCH", &paths[1].1, input.clone())
            .await
            .refused(403);
        reader
            .send("PATCH", &paths[1].1, input.clone())
            .await
            .refused(403);
        let new = json!({ "name": "New", "path": template });
        reader.send("POST", PATHS, new).await.refused(403);
    }
    bert.send("PATCH", &paths[2].1, json!({ "path": "y" }))
        .await
        .ok();

    let ids: Vec<_> = paths.iter().map(|(id, _)| id.clone()).collect();
    let delete = |ids: &[Value]| json!({ "objects": ids, "object_type": "storage_paths", "operation": "delete" });
    const BULK: &str = "/api/bulk_edit_objects/";
    bert.send("POST", BULK, delete(&ids))
        .await
        .wrong(&["non_field_errors"]);
    bert.send("POST", BULK, delete(&ids[1..]))
        .await
        .refused(403);
    assert_eq!(
        anna.get(PATHS).await.names(),
        ["Private", "Shared", "Shown"]
    );
    anna.send("POST", BULK, delete(&ids[..2])).await.ok();
    assert_eq!(anna.get(PATHS).await.names(), ["Shared"]);
}

#[tokio::test]
async fn templates_can_be_searched() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    for (name, path) in [
        ("One", "Archive/{{ title }}"),
        ("Two", "100%/{{ created_year }}"),
        ("Three", "Büro_1/{{ title }}"),
    ] {
        anna.create(PATHS, json!({ "name": name, "path": path }))
            .await;
    }
    for (query, names) in [
        ("path__icontains=TITLE", &["One", "Three"][..]),
        ("path__istartswith=archive", &["One"]),
        ("path__istartswith=title", &[]),
        ("path__iendswith=YEAR%20%7D%7D", &["Two"]),
        ("path__iexact=archive/%7B%7B%20TITLE%20%7D%7D", &["One"]),
        ("path__iexact=archive", &[]),
        ("path__icontains=0%25/", &["Two"]),
        ("path__icontains=e%25", &[]),
        ("path__icontains=o_1", &["Three"]),
        ("path__icontains=B%C3%BCRO", &["Three"]),
    ] {
        let found = anna.get(&format!("{PATHS}?{query}")).await;
        assert_eq!(found.names(), names, "{query}");
    }
    let found = anna.get(&format!("{PATHS}?ordering=-path")).await;
    assert_eq!(found.names(), ["Three", "One", "Two"]);
}

/// The search index has no names, so nothing has to follow the change.
#[tokio::test]
async fn documents_are_found_by_the_new_name_at_once() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let shelf = json!({ "name": "Shelf", "path": "x" });
    let shelf = admin.create(PATHS, shelf).await["id"].as_i64();
    let document = NewDocument {
        storage_path: shelf,
        ..NewDocument::titled("Rent")
    };
    let id = document.insert(&server.test.database).await;
    let found = async |name: &str| {
        let query = format!("/api/documents/?query=path:{name}");
        admin.get(&query).await.ids()
    };
    assert_eq!(found("shelf").await, [id]);
    let one = format!("{PATHS}{}/", shelf.unwrap());
    let attic = json!({ "name": "Attic" });
    admin.send("PATCH", &one, attic).await.ok();
    assert_eq!(found("attic").await, [id]);
    assert_eq!(found("shelf").await, [0; 0]);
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
