//! `POST /api/bulk_edit_objects/` as a client sees it, see #191. The rules have
//! their tests in `crates/core/tests/many_labels.rs`, on every system.

mod common;

use common::{Server, TestDatabase, User, grants};
use depaper_database::System;
use serde_json::{Value, json};

const PATH: &str = "/api/bulk_edit_objects/";
const TYPES: &str = "/api/document_types/";
const TAGS: &str = "/api/tags/";
const EDITOR: [&str; 8] = [
    "view_documenttype",
    "add_documenttype",
    "change_documenttype",
    "delete_documenttype",
    "view_tag",
    "add_tag",
    "change_tag",
    "delete_tag",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

async fn create(user: &User<'_>, list: &str, name: &str) -> i64 {
    let new = user.create(list, json!({ "name": name })).await;
    new["id"].as_i64().unwrap()
}

fn delete(objects: &Value) -> Value {
    json!({ "objects": objects, "object_type": "document_types", "operation": "delete" })
}

fn with(mut request: Value, more: &Value) -> Value {
    let more = more.as_object().unwrap().clone();
    request.as_object_mut().unwrap().extend(more);
    request
}

#[tokio::test]
async fn many_objects_are_deleted_or_none() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let one = create(&anna, TYPES, "one").await;
    let two = create(&anna, TYPES, "two").await;
    let of_bert = create(&bert, TYPES, "secret").await;

    let hidden = anna
        .send("POST", PATH, delete(&json!([one, of_bert])))
        .await;
    hidden.wrong(&["non_field_errors"]);
    let missing = anna.send("POST", PATH, delete(&json!([one, 4711]))).await;
    assert_eq!(hidden.json, missing.json);
    for objects in [json!([]), json!([one, one])] {
        let wrong = anna.send("POST", PATH, delete(&objects)).await;
        wrong.wrong(&["non_field_errors"]);
    }
    assert_eq!(anna.get(TYPES).await.ids(), [one, two]);

    let gone = anna.send("POST", PATH, delete(&json!([two, one]))).await;
    assert_eq!(gone.ok(), &json!({ "result": "OK" }));
    assert!(anna.get(TYPES).await.ids().is_empty());
    assert_eq!(bert.get(TYPES).await.ids(), [of_bert]);
}

#[tokio::test]
async fn a_deletion_can_name_everything_that_may_go() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let above = create(&anna, TAGS, "above").await;
    let below = json!({ "name": "below", "parent": above });
    let below = anna.create(TAGS, below).await["id"].as_i64().unwrap();
    let request = |expected: Value| {
        json!({
            "objects": [above],
            "object_type": "tags",
            "operation": "delete",
            "expected_ids": expected,
        })
    };
    for expected in [json!([]), json!([above])] {
        let refused = anna.send("POST", PATH, request(expected)).await;
        assert_eq!(refused.status, 409, "{:?}", refused.json);
        assert!(refused.json["detail"].is_string());
    }
    let wrong = request(json!("all"));
    anna.send("POST", PATH, wrong)
        .await
        .wrong(&["expected_ids"]);
    // The other operation would not look at it.
    let sharing = json!({ "operation": "set_permissions", "owner": anna.id });
    let sharing = with(request(json!([above])), &sharing);
    anna.send("POST", PATH, sharing)
        .await
        .wrong(&["expected_ids"]);
    assert_eq!(anna.get(TAGS).await.ids(), [above, below]);

    let gone = anna
        .send("POST", PATH, request(json!([below, above])))
        .await;
    assert_eq!(gone.ok(), &json!({ "result": "OK" }));
    assert!(anna.get(TAGS).await.ids().is_empty());
}

#[tokio::test]
async fn a_request_that_is_not_clear_changes_nothing() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let one = create(&anna, TYPES, "one").await;
    let all = json!({ "object_type": "document_types", "operation": "delete", "all": true });
    let share = json!({
        "objects": [one], "object_type": "document_types", "operation": "set_permissions",
    });
    for (request, field) in [
        (all.clone(), "filters"),
        // This is not the name of the parameter.
        (
            with(all.clone(), &json!({ "filters": { "name": "one" } })),
            "name",
        ),
        (with(all.clone(), &json!({ "filters": 7 })), "filters"),
        (with(all.clone(), &json!({ "all": "maybe" })), "all"),
        (
            with(delete(&json!([one])), &json!({ "operation": "remove" })),
            "operation",
        ),
        (
            with(
                delete(&json!([one])),
                &json!({ "object_type": "documents" }),
            ),
            "object_type",
        ),
        (delete(&json!(7)), "objects"),
        (delete(&json!(["x"])), "objects"),
        (
            with(share.clone(), &json!({ "permissions": {} })),
            "non_field_errors",
        ),
        (
            with(share.clone(), &json!({ "permissions": { "read": {} } })),
            "permissions",
        ),
        (
            with(
                share.clone(),
                &json!({ "permissions": grants(&[4711], &[]) }),
            ),
            "non_field_errors",
        ),
        (with(share.clone(), &json!({ "owner": 4711 })), "owner"),
        (with(share.clone(), &json!({ "merge": "maybe" })), "merge"),
    ] {
        let answer = anna.send("POST", PATH, request.clone()).await;
        answer.wrong(&[field]);
        assert_eq!(anna.get(TYPES).await.ids(), [one], "{request}");
    }
    server.post(PATH, &all).send().await.refused(401);
    anna.send("POST", PATH, json!({}))
        .await
        .wrong(&["object_type", "operation"]);

    // A storage path has files, and #98 moves them.
    let admin = server.superuser("admin").await;
    let path = json!({ "objects": [1], "object_type": "storage_paths", "operation": "delete" });
    admin.send("POST", PATH, path).await.wrong(&["operation"]);

    let filtered = with(all, &json!({ "filters": { "name__iexact": "ONE" } }));
    anna.send("POST", PATH, filtered).await.ok();
    assert!(anna.get(TYPES).await.ids().is_empty());
}

#[tokio::test]
async fn a_client_can_hear_what_has_changed() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let one = create(&anna, TYPES, "one").await;
    let two = create(&anna, TYPES, "two").await;
    let request = json!({
        "objects": [one, two],
        "object_type": "document_types",
        "operation": "set_permissions",
        "permissions": grants(&[bert.id], &[]),
        "merge": true,
    });
    let path = format!("{PATH}?changed_ids=true");
    let answer = anna.send("POST", &path, request.clone()).await;
    let expected = json!({ "result": "OK", "changed_ids": [one, two], "hidden_ids": [] });
    assert_eq!(answer.ok(), &expected);
    assert_eq!(bert.get(TYPES).await.ids(), [one, two]);

    // Anna gives both away and keeps no right.
    let given = json!({ "merge": false, "owner": bert.id });
    let answer = anna
        .send("POST", &path, with(request.clone(), &given))
        .await;
    let expected = json!({ "result": "OK", "changed_ids": [one, two], "hidden_ids": [one, two] });
    assert_eq!(answer.ok(), &expected);
    assert!(anna.get(TYPES).await.ids().is_empty());
    let again = anna.send("POST", &path, request).await;
    again.wrong(&["non_field_errors"]);
}

#[tokio::test]
async fn a_tag_that_is_not_in_the_list_can_be_between_two_others() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let mut tags = Vec::new();
    for name in ["old letters", "bank", "letters of 1990"] {
        let tag = json!({ "name": name, "parent": tags.last() });
        tags.push(anna.create(TAGS, tag).await["id"].as_i64().unwrap());
    }
    let [old, bank, of_1990] = tags[..] else {
        unreachable!()
    };
    let list = async |query: &str| anna.get(&format!("{TAGS}?{query}")).await.ids();
    // The lowest one is in the list already, two levels below the first one.
    let found = "is_top=true&name__icontains=letters";
    assert_eq!(list(found).await, [old]);

    // Anna cannot see the one between them anymore. So nothing would lead her
    // to the lowest one.
    let given = json!({ "owner": bert.id });
    let path = format!("{TAGS}{bank}/");
    admin.send("PATCH", &path, given).await.ok();
    assert_eq!(list("is_top=true").await, [of_1990, old]);
    assert_eq!(list(found).await, [of_1990, old]);
}

#[tokio::test]
async fn a_list_shows_only_the_highest_found_tags() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let tag = async |user: &User<'_>, name: &str, parent: Option<i64>| {
        let tag = json!({ "name": name, "parent": parent });
        user.create(TAGS, tag).await["id"].as_i64().unwrap()
    };
    let travel = tag(&anna, "travel", None).await;
    let trains = tag(&anna, "trains", Some(travel)).await;
    let night_trains = tag(&anna, "night trains", Some(trains)).await;
    let work = tag(&anna, "work", None).await;
    let list = async |user: &User<'_>, query: &str| {
        let list = user.get(&format!("{TAGS}?{query}")).await;
        (list.ids(), list.json["display_count"].clone())
    };
    assert_eq!(
        list(&anna, "is_top=true").await,
        (vec![travel, work], json!(4))
    );
    // The tag above these two does not have the word in its name.
    let found = list(&anna, "is_top=true&name__icontains=trains").await;
    assert_eq!(found.0, [trains]);
    assert_eq!(list(&anna, "is_top=false").await.0.len(), 4);
    let pages = anna
        .get(&format!("{TAGS}?is_top=true&page_size=1&page=2"))
        .await;
    assert_eq!((pages.ids(), &pages.json["count"]), (vec![work], &json!(2)));

    // Bert cannot see the tag above. Nothing tells that there is one.
    let sharing = json!({ "owner": bert.id });
    let path = format!("{TAGS}{night_trains}/");
    admin.send("PATCH", &path, sharing).await.ok();
    assert_eq!(
        list(&bert, "is_top=true").await,
        (vec![night_trains], json!(1))
    );
    // The other lists do not have the parameter.
    let one = create(&anna, TYPES, "one").await;
    assert_eq!(anna.get(&format!("{TYPES}?is_top=true")).await.ids(), [one]);
}
