//! `POST /api/documents/bulk_edit/`, `delete/` and `reprocess/` as a client sees
//! them, see #91 and #94. The rules of the change have their tests in
//! `crates/core/tests`, and those of the task in `apps/depaper/tests/bulk_edits.rs`
//! and `read_again.rs`, on every system.

mod common;

use std::time::Duration;

use common::{NewDocument, Server, TestDatabase, User, grants};
use depaper_database::System;
use depaper_tasks::{Jobs, Limits, Patience};
use serde_json::{Value, json};
use tokio::task::JoinHandle;

const PATH: &str = "/api/documents/bulk_edit/";
const DELETE: &str = "/api/documents/delete/";
const READ_AGAIN: &str = "/api/documents/reprocess/";
const EDITOR: [&str; 7] = [
    "view_document",
    "change_document",
    "view_tag",
    "add_tag",
    "view_correspondent",
    "view_customfield",
    "view_paperlesstask",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

/// Does the work of the tasks until the test ends.
struct Working(JoinHandle<()>);

impl Drop for Working {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn work(server: &Server) -> Working {
    let limits = Limits {
        at_once: 1,
        time: Duration::from_secs(60),
        patience: Patience::default(),
    };
    let queue = server.imports.queue(limits, Jobs::default()).await.unwrap();
    Working(tokio::spawn(queue.run(std::future::pending())))
}

fn request(documents: &[i64], method: &str, parameters: Value) -> Value {
    json!({ "documents": documents, "method": method, "parameters": parameters })
}

fn with(mut request: Value, name: &str, value: Value) -> Value {
    request[name] = value;
    request
}

/// Starts the operation, and returns the record of its task after the end.
async fn run(user: &User<'_>, request: Value) -> Value {
    run_at(user, PATH, request).await
}

async fn run_at(user: &User<'_>, path: &str, request: Value) -> Value {
    let answer = user.send("POST", path, request).await;
    let answer = answer.ok();
    assert_eq!(answer["result"], "OK");
    let task = answer["task_id"].as_str().unwrap();
    completed(user, task).await
}

async fn completed(user: &User<'_>, task: &str) -> Value {
    for _ in 0..300 {
        let found = user.get(&format!("/api/tasks/?task_id={task}")).await;
        let record = found.results()[0].clone();
        if !["pending", "started"].contains(&record["status"].as_str().unwrap()) {
            return record;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the task has no end");
}

async fn succeeds(user: &User<'_>, request: Value) {
    let record = run(user, request).await;
    assert_eq!(record["status"], "success", "{record}");
}

async fn document(user: &User<'_>, id: i64) -> Value {
    let answer = user.get(&format!("/api/documents/{id}/")).await;
    answer.ok().clone()
}

async fn titled(server: &Server, title: &str) -> i64 {
    NewDocument::titled(title)
        .insert(&server.test.database)
        .await
}

async fn create(user: &User<'_>, list: &str, json: Value) -> i64 {
    user.create(list, json).await["id"].as_i64().unwrap()
}

#[tokio::test]
async fn a_task_does_the_work() {
    let server = server().await;
    let _working = work(&server).await;
    let admin = server.superuser("admin").await;
    let ids = [titled(&server, "one").await, titled(&server, "two").await];
    let bank = create(&admin, "/api/correspondents/", json!({ "name": "Bank" })).await;

    let request = request(&ids, "set_correspondent", json!({ "correspondent": bank }));
    let record = run(&admin, request.clone()).await;
    let count = json!({ "document_count": 2, "operation": "set_correspondent" });
    assert_eq!(
        (&record["input_data"], &record["result_data"]),
        (&count, &count)
    );
    assert_eq!(record["task_type"], "bulk_update");
    assert_eq!(record["trigger_source"], "api_upload");
    assert_eq!(record["status"], "success");
    assert_eq!(record["related_document_ids"], json!([]));
    for id in ids {
        assert_eq!(document(&admin, id).await["correspondent"], bank);
    }
    let nobody = with(request, "parameters", json!({ "correspondent": null }));
    let record = run(&admin, with(nobody, "from_webui", json!(true))).await;
    assert_eq!(record["trigger_source"], "web_ui");
    for id in ids {
        assert_eq!(document(&admin, id).await["correspondent"], Value::Null);
        let history = admin.get(&format!("/api/documents/{id}/history/")).await;
        let changes: Vec<_> = history
            .json
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["changes"]["correspondent"].clone())
            .collect();
        assert_eq!(
            changes,
            [
                json!([bank.to_string(), "None"]),
                json!(["None", bank.to_string()])
            ]
        );
    }
}

/// At first both tags are roots. Moving one below the other must never
/// silently extend a removal that the user has already confirmed.
async fn two_tags(server: &Server) -> (i64, i64, i64) {
    let parent = server.test.tag("Parent", None).await;
    let child = server.test.tag("Child", None).await;
    let doc = NewDocument {
        tags: vec![parent, child],
        ..Default::default()
    };
    let id = doc.insert(&server.test.database).await;
    (parent, child, id)
}

async fn move_below(user: &User<'_>, child: i64, parent: i64) {
    user.send(
        "PATCH",
        &format!("/api/tags/{child}/"),
        json!({"parent":parent}),
    )
    .await
    .ok();
}

#[tokio::test]
async fn a_save_refuses_an_unconfirmed_tag_removal() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let (parent, child, id) = two_tags(&server).await;
    move_below(&admin, child, parent).await;
    let before = document(&admin, id).await;
    let path = format!("/api/documents/{id}/");
    let change = json!({"title":"After","tags":[child],"expected_removed_tags":[parent]});
    let refused = admin.send("PATCH", &path, change).await;
    refused.refused(409);
    assert_eq!(document(&admin, id).await, before);
    let none = json!({"remove_tags":[parent],"expected_removed_tags":[]});
    admin.send("PATCH", &path, none).await.refused(409);
    let confirmed = json!({"title":"After","tags":[],"expected_removed_tags":[parent,child]});
    let saved = admin.send("PATCH", &path, confirmed).await;
    assert_eq!(saved.ok()["tags"], json!([]));
    assert_eq!(saved.ok()["title"], "After");
}

#[tokio::test]
async fn a_bulk_edit_refuses_an_unconfirmed_tag_removal_before_queuing() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let (parent, child, id) = two_tags(&server).await;
    move_below(&admin, child, parent).await;
    let before = document(&admin, id).await;
    let tasks = || admin.get("/api/tasks/");
    let count = tasks().await.ok()["count"].clone();
    let edit = |expected: Value| {
        request(
            &[id],
            "modify_tags",
            json!({
                "remove_tags":[parent],"add_tags":[],"expected_removed_tags":expected
            }),
        )
    };
    admin
        .send("POST", PATH, edit(json!([parent])))
        .await
        .refused(409);
    assert_eq!(tasks().await.ok()["count"], count);
    assert_eq!(document(&admin, id).await, before);
    let _working = work(&server).await;
    succeeds(&admin, edit(json!([parent, child]))).await;
    assert_eq!(document(&admin, id).await["tags"], json!([]));
}

#[tokio::test]
async fn a_task_refuses_an_unconfirmed_tag_removal_after_queuing() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let (parent, child, id) = two_tags(&server).await;
    let other = NewDocument {
        tags: vec![parent],
        ..Default::default()
    }
    .insert(&server.test.database)
    .await;
    let edit = request(
        &[other, id],
        "remove_tag",
        json!({"tag":parent,"expected_removed_tags":[parent]}),
    );
    let accepted = admin.send("POST", PATH, edit).await;
    let task = accepted.ok()["task_id"].as_str().unwrap();
    move_below(&admin, child, parent).await;
    let before = document(&admin, id).await;
    let _working = work(&server).await;
    let record = completed(&admin, task).await;
    assert_eq!(record["status"], "failure", "{record}");
    let message = record["result_data"]["error_message"].as_str().unwrap();
    assert!(message.contains("tag"), "{message}");
    assert_eq!(document(&admin, id).await, before);
    assert_eq!(document(&admin, other).await["tags"], json!([parent]));
}

#[tokio::test]
async fn a_confirmation_only_counts_real_removals() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let (parent, child, id) = two_tags(&server).await;
    move_below(&admin, child, parent).await;
    let _working = work(&server).await;
    // Adding the child back also restores its parent.
    let edit = request(
        &[id],
        "modify_tags",
        json!({
            "remove_tags":[parent],"add_tags":[child],"expected_removed_tags":[]
        }),
    );
    succeeds(&admin, edit).await;
    // The omitted child is still on another document.
    let other = NewDocument {
        tags: vec![parent],
        ..Default::default()
    }
    .insert(&server.test.database)
    .await;
    let edit = request(
        &[other],
        "remove_tag",
        json!({"tag":parent,"expected_removed_tags":[parent]}),
    );
    succeeds(&admin, edit).await;
    assert_eq!(document(&admin, other).await["tags"], json!([]));
    assert_eq!(document(&admin, id).await["tags"], json!([parent, child]));
}

#[tokio::test]
async fn tags_change_with_their_parents() {
    let server = server().await;
    let _working = work(&server).await;
    let admin = server.superuser("admin").await;
    let tag = async |name: &str, parent: Option<i64>| {
        create(
            &admin,
            "/api/tags/",
            json!({ "name": name, "parent": parent }),
        )
        .await
    };
    let p = tag("P", None).await;
    let q = tag("Q", Some(p)).await;
    let s = tag("S", Some(q)).await;
    let x = tag("X", None).await;
    let id = NewDocument {
        tags: vec![x],
        ..Default::default()
    };
    let id = id.insert(&server.test.database).await;
    for (method, parameters, expected) in [
        ("add_tag", json!({ "tag": s }), vec![p, q, s, x]),
        ("remove_tag", json!({ "tag": q }), vec![p, x]),
        (
            "modify_tags",
            json!({ "add_tags": [s], "remove_tags": [p] }),
            vec![p, q, s, x],
        ),
        (
            "modify_tags",
            json!({ "add_tags": [], "remove_tags": [] }),
            vec![p, q, s, x],
        ),
        ("remove_tag", json!({ "tag": p }), vec![x]),
    ] {
        succeeds(&admin, request(&[id], method, parameters)).await;
        let found = document(&admin, id).await["tags"].clone();
        let mut found: Vec<_> = found
            .as_array()
            .unwrap()
            .iter()
            .map(|tag| tag.as_i64().unwrap())
            .collect();
        found.sort_unstable();
        assert_eq!(found, expected, "{method}");
    }
}

#[tokio::test]
async fn fields_change_with_and_without_a_value() {
    let server = server().await;
    let _working = work(&server).await;
    let admin = server.superuser("admin").await;
    let field = async |name: &str, kind: &str| {
        create(
            &admin,
            "/api/custom_fields/",
            json!({ "name": name, "data_type": kind }),
        )
        .await
    };
    let number = field("Number", "integer").await;
    let links = field("Links", "documentlink").await;
    let ids = [
        titled(&server, "one").await,
        titled(&server, "two").await,
        titled(&server, "three").await,
    ];
    let [one, two, three] = ids;
    let change = |ids: &[i64], add: Value, remove: Value| {
        let parameters = json!({ "add_custom_fields": add, "remove_custom_fields": remove });
        request(ids, "modify_custom_fields", parameters)
    };
    let values = async |id| {
        let mut found = document(&admin, id).await["custom_fields"].take();
        for value in found.as_array_mut().unwrap() {
            if let Some(list) = value["value"].as_array_mut() {
                list.sort_by_key(Value::as_i64);
            }
        }
        found
    };
    let of = |field: i64| field.to_string();

    let refused = admin
        .send(
            "POST",
            PATH,
            change(&ids, json!({ of(number): "abc" }), json!([])),
        )
        .await;
    refused.wrong(&["non_field_errors"]);
    assert_eq!(values(one).await, json!([]));
    succeeds(&admin, change(&[one], json!({ of(number): 5 }), json!([]))).await;
    // A list keeps the value of a document that has the field.
    succeeds(&admin, change(&[one, two], json!([number]), json!([]))).await;
    assert_eq!(values(one).await, json!([{ "field": number, "value": 5 }]));
    assert_eq!(
        values(two).await,
        json!([{ "field": number, "value": null }])
    );
    succeeds(
        &admin,
        change(&[one], json!({ of(number): null }), json!([])),
    )
    .await;
    assert_eq!(
        values(one).await,
        json!([{ "field": number, "value": null }])
    );
    succeeds(
        &admin,
        change(
            &[one, two],
            json!({ of(links): [one, three] }),
            json!([number]),
        ),
    )
    .await;
    assert_eq!(
        values(one).await,
        json!([{ "field": links, "value": [two, three] }])
    );
    assert_eq!(
        values(two).await,
        json!([{ "field": links, "value": [one, three] }])
    );
    assert_eq!(
        values(three).await,
        json!([{ "field": links, "value": [one, two] }])
    );
}

#[tokio::test]
async fn filters_select_the_documents_of_the_moment() {
    let server = server().await;
    let _working = work(&server).await;
    let admin = server.superuser("admin").await;
    let tag = create(&admin, "/api/tags/", json!({ "name": "Tag" })).await;
    let ids = [
        titled(&server, "Acme one").await,
        titled(&server, "ACME two").await,
        titled(&server, "Acme three").await,
        titled(&server, "Other").await,
    ];
    let tagged = async || {
        let answer = admin
            .get(&format!("/api/documents/?tags__id__all={tag}&ordering=id"))
            .await;
        answer.ids()
    };
    let all = |filters: Value, excluded: &[i64], method: &str| {
        json!({
            "all": true,
            "filters": filters,
            "excluded_documents": excluded,
            "method": method,
            "parameters": { "tag": tag },
        })
    };
    let acme = json!({ "title__istartswith": "Acme" });
    succeeds(&admin, all(acme.clone(), &ids[1..2], "add_tag")).await;
    assert_eq!(tagged().await, [ids[0], ids[2]]);

    let counted = with(
        all(acme.clone(), &[], "add_tag"),
        "expected_count",
        json!(3),
    );
    succeeds(&admin, counted.clone()).await;
    assert_eq!(tagged().await, ids[..3]);
    let new = titled(&server, "Acme four").await;
    let refused = admin.send("POST", PATH, counted).await;
    refused.refused(409);
    let detail = refused.json["detail"].as_str().unwrap();
    assert!(detail.contains('3') && detail.contains('4'), "{detail}");
    assert_eq!(tagged().await, ids[..3]);
    succeeds(&admin, all(acme.clone(), &[], "add_tag")).await;
    assert_eq!(tagged().await, [ids[0], ids[1], ids[2], new]);

    for (filters, name) in [
        (json!({ "nope": "x" }), "nope"),
        (json!({ "tags__id__all": "abc" }), "tags__id__all"),
    ] {
        admin
            .send("POST", PATH, all(filters, &[], "remove_tag"))
            .await
            .wrong(&[name]);
    }
    assert_eq!(tagged().await.len(), 4);
}

#[tokio::test]
async fn a_user_needs_the_right_for_each_document() {
    let server = server().await;
    let _working = work(&server).await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &EDITOR).await;
    let viewer = server.user("viewer", &["view_document"]).await;
    let tag = create(
        &admin,
        "/api/tags/",
        json!({ "name": "Tag", "owner": null }),
    )
    .await;
    let of_admin = NewDocument {
        owner: Some(admin.id),
        ..Default::default()
    };
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(of_admin.insert(&server.test.database).await);
    }
    let [editable, shown, hidden] = ids[..] else {
        unreachable!()
    };
    let free = titled(&server, "free").await;
    for (id, change) in [(editable, vec![anna.id]), (shown, vec![])] {
        let shared = json!({ "set_permissions": grants(&[anna.id], &change) });
        admin
            .send("PATCH", &format!("/api/documents/{id}/"), shared)
            .await
            .ok();
    }
    let add = |ids: &[i64]| request(ids, "add_tag", json!({ "tag": tag }));
    let tags = async |id| document(&admin, id).await["tags"].clone();

    // One that is hidden is like one that does not exist. With such a one, the
    // answer does not depend on the others.
    let unknown = anna.send("POST", PATH, add(&[free, 4711])).await;
    unknown.wrong(&["documents"]);
    for ids in [
        vec![free, hidden],
        vec![free, free],
        vec![free, shown, hidden, 4711],
    ] {
        assert_eq!(
            anna.send("POST", PATH, add(&ids)).await.json,
            unknown.json,
            "{ids:?}"
        );
    }
    anna.send("POST", PATH, add(&[free, shown]))
        .await
        .refused(403);
    viewer.send("POST", PATH, add(&[free])).await.refused(403);
    for id in [free, editable, shown, hidden] {
        assert_eq!(tags(id).await, json!([]));
    }
    succeeds(&anna, add(&[free, editable])).await;
    assert_eq!(tags(editable).await, json!([tag]));

    let share = |ids: &[i64], more: Value| request(ids, "set_permissions", more);
    let everybody = json!({ "set_permissions": grants(&[viewer.id], &[]) });
    anna.send("POST", PATH, share(&[editable], everybody.clone()))
        .await
        .refused(403);
    succeeds(&anna, share(&[free], everybody.clone())).await;
    succeeds(&admin, share(&[editable, free], everybody)).await;
    assert_eq!(document(&admin, editable).await["owner"], admin.id);
    assert_eq!(document(&admin, free).await["owner"], Value::Null);
    let merged = json!({ "owner": anna.id, "merge": true });
    succeeds(&admin, share(&[editable, free], merged)).await;
    assert_eq!(document(&admin, editable).await["owner"], admin.id);
    assert_eq!(document(&admin, free).await["owner"], anna.id);
}

#[tokio::test]
async fn a_wrong_request_says_what_is_wrong() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = titled(&server, "one").await;
    let tag = create(&admin, "/api/tags/", json!({ "name": "Tag" })).await;
    let general = ["non_field_errors"].as_slice();
    for (wrong, fields) in [
        (json!({}), ["method"].as_slice()),
        (request(&[id], "unknown", json!({})), &["method"]),
        (request(&[id], "rotate", json!({})), general),
        (json!({ "documents": [id], "method": "add_tag" }), general),
        (request(&[id], "add_tag", json!({})), general),
        (
            request(&[id], "add_tag", json!({ "tag": null })),
            &["parameters"],
        ),
        (
            request(&[id], "add_tag", json!({ "tag": "red" })),
            &["parameters"],
        ),
        (request(&[id], "add_tag", json!({ "tag": 4711 })), general),
        (request(&[id], "set_correspondent", json!({})), general),
        (
            request(&[id], "set_document_type", json!({ "correspondent": null })),
            general,
        ),
        (
            request(&[id], "set_storage_path", json!({ "storage_path": 4711 })),
            general,
        ),
        (
            request(&[id], "modify_tags", json!({ "add_tags": [tag] })),
            general,
        ),
        (
            request(&[id], "modify_tags", json!({ "remove_tags": [tag] })),
            general,
        ),
        (
            request(
                &[id],
                "modify_custom_fields",
                json!({ "add_custom_fields": [] }),
            ),
            general,
        ),
        (
            request(
                &[id],
                "modify_custom_fields",
                json!({ "add_custom_fields": "5", "remove_custom_fields": [] }),
            ),
            &["parameters"],
        ),
        (
            request(
                &[id],
                "modify_custom_fields",
                json!({ "add_custom_fields": { "five": 5 }, "remove_custom_fields": [] }),
            ),
            &["parameters"],
        ),
        (request(&[id], "set_permissions", json!({})), general),
        (
            request(&[id], "set_permissions", json!({ "merge": true })),
            general,
        ),
        (
            request(&[id], "set_permissions", json!({ "set_permissions": {} })),
            general,
        ),
        (
            request(&[id], "set_permissions", json!({ "owner": 4711 })),
            general,
        ),
        (
            request(&[id], "run_workflow", json!({ "workflow": 1 })),
            general,
        ),
        (
            request(
                &[id],
                "run_workflow",
                json!({ "workflow": 1, "filter_documents": "maybe" }),
            ),
            general,
        ),
        (
            json!({ "method": "add_tag", "parameters": { "tag": tag } }),
            general,
        ),
        // A mistake in the name must not change the whole archive.
        (
            json!({
                "all": true,
                "filter": { "title__icontains": "two" },
                "method": "add_tag",
                "parameters": { "tag": tag },
            }),
            &["filters"],
        ),
        (
            with(
                request(&[id], "add_tag", json!({ "tag": tag })),
                "expected_count",
                json!(1),
            ),
            general,
        ),
        (
            with(
                request(&[id], "add_tag", json!({ "tag": tag })),
                "excluded_documents",
                json!([id]),
            ),
            general,
        ),
    ] {
        let answer = admin.send("POST", PATH, wrong.clone()).await;
        assert_eq!(answer.status.as_u16(), 400, "{wrong}");
        answer.wrong(fields);
    }
    // The text names what is missing.
    for (method, word) in [("modify_tags", "add_tags"), ("run_workflow", "`workflow`")] {
        let answer = admin
            .send("POST", PATH, request(&[id], method, json!({})))
            .await;
        assert!(answer.text.contains(word), "{}", answer.text);
    }
    assert_eq!(admin.get("/api/tasks/").await.results().len(), 0);
    assert_eq!(server.get(PATH).send().await.status.as_u16(), 401);
}

#[tokio::test]
async fn one_request_cannot_write_any_amount() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let mut ids = Vec::new();
    for title in ["one", "two", "three"] {
        ids.push(titled(&server, title).await);
    }
    let field = json!({ "name": "Text", "data_type": "longtext" });
    let field = create(&admin, "/api/custom_fields/", field).await;
    // The three documents would need 36 MiB together.
    let values = json!({ field.to_string(): "x".repeat(12 << 20) });
    let parameters = json!({ "add_custom_fields": values, "remove_custom_fields": [] });
    let request = |ids: &[i64]| request(ids, "modify_custom_fields", parameters.clone());
    let answer = admin.send("POST", PATH, request(&ids)).await;
    answer.wrong(&["non_field_errors"]);
    // The text names the size and the limit.
    for word in ["36 MiB", "32 MiB"] {
        assert!(answer.text.contains(word), "{}", answer.text);
    }
    assert_eq!(admin.get("/api/tasks/").await.results().len(), 0);
    // Two of them are not too much.
    admin.send("POST", PATH, request(&ids[..2])).await.ok();
}

/// The IDs of the documents that are not in the trash.
async fn shown(user: &User<'_>) -> Vec<i64> {
    user.get("/api/documents/?ordering=id").await.ids()
}

#[tokio::test]
async fn many_documents_go_to_the_trash_at_once() {
    let server = server().await;
    let _working = work(&server).await;
    let admin = server.superuser("admin").await;
    let mut ids = Vec::new();
    for title in ["Acme one", "Acme two", "Acme three", "Other"] {
        ids.push(titled(&server, title).await);
    }
    // A client can send the IDs as texts.
    let documents = json!({ "documents": [ids[0].to_string()], "from_webui": true });
    let record = run_at(&admin, DELETE, documents).await;
    let count = json!({ "document_count": 1, "operation": "delete" });
    assert_eq!(record["status"], "success", "{record}");
    assert_eq!(record["task_type"], "bulk_delete");
    assert_eq!(record["trigger_source"], "web_ui");
    assert_eq!(
        (&record["input_data"], &record["result_data"]),
        (&count, &count)
    );
    assert_eq!(record["owner"], admin.id);
    assert_eq!(shown(&admin).await, ids[1..]);
    assert_eq!(admin.get("/api/trash/").await.ids(), ids[..1]);
    let again = json!({ "documents": ids[..1] });
    admin
        .send("POST", DELETE, again)
        .await
        .wrong(&["documents"]);

    // The number protects from a list that has changed.
    let acme = json!({ "all": true, "filters": { "title__istartswith": "Acme" } });
    let counted = with(acme, "expected_count", json!(3));
    admin
        .send("POST", DELETE, counted.clone())
        .await
        .refused(409);
    assert_eq!(shown(&admin).await, ids[1..]);
    let counted = with(counted, "expected_count", json!(2));
    let record = run_at(&admin, DELETE, counted).await;
    assert_eq!(record["result_data"]["document_count"], 2);
    assert_eq!(shown(&admin).await, ids[3..]);

    // An empty list is no error.
    let record = run_at(&admin, DELETE, json!({ "documents": [] })).await;
    assert_eq!(record["result_data"]["document_count"], 0);
    assert_eq!(shown(&admin).await, ids[3..]);
}

#[tokio::test]
async fn the_queue_remembers_an_explicit_request_for_remote_ocr() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = titled(&server, "one").await;
    // Leave the worker stopped. The parent job must remember the choice
    // even if another server handles the request after a restart.
    for (path, body, expected) in [
        (
            READ_AGAIN,
            json!({"documents":[id],"remote_ocr":true}),
            "read_remotely",
        ),
        (
            PATH,
            request(&[id], "reprocess", json!({"remote_ocr":true})),
            "read_remotely",
        ),
        (
            READ_AGAIN,
            json!({"documents":[id],"remote_ocr":false}),
            "read_again",
        ),
        (READ_AGAIN, json!({"documents":[id]}), "read_again"),
    ] {
        let response = admin.send("POST", path, body).await;
        let job = response.ok()["task_id"].as_str().unwrap();
        let found = admin.get(&format!("/api/tasks/?task_id={job}")).await;
        let record = &found.results()[0];
        assert_eq!(record["status"], "pending");
        assert!(record["input_data"].get("remote_ocr").is_none());
        let mut connection = server.test.database.connection().await.unwrap();
        let task = record["id"].as_i64().unwrap();
        let input = depaper_tasks::private_input(&mut connection, task)
            .await
            .unwrap()
            .unwrap();
        let data: Value = serde_json::from_str(&input).unwrap();
        assert_eq!(data["action"], expected);
    }
}

#[tokio::test]
async fn each_document_gets_a_task_that_reads_it() {
    let server = server().await;
    let _working = work(&server).await;
    let admin = server.superuser("admin").await;
    // Without a file, nobody can read them.
    let ids = [titled(&server, "one").await, titled(&server, "two").await];
    // The queue clears private input when a child finishes. Check it as
    // the parent creates each child, before a worker can take it.
    server
        .test
        .sql(
            "CREATE TRIGGER check_choice BEFORE INSERT ON depaper_tasks
             WHEN NEW.kind = 'reprocess_document'
             AND json_type(NEW.private_input, '$.remote_ocr') IS NOT 'true'
             BEGIN SELECT RAISE(ABORT, 'missing OCR choice'); END",
        )
        .await;
    let request = json!({ "documents": ids, "remote_ocr": true });
    let record = run_at(&admin, READ_AGAIN, request).await;
    server.test.sql("DROP TRIGGER check_choice").await;
    let count = json!({ "document_count": 2, "operation": "reprocess" });
    assert_eq!(record["status"], "success", "{record}");
    assert_eq!(record["task_type"], "bulk_update");
    assert_eq!(
        (&record["input_data"], &record["result_data"]),
        (&count, &count)
    );

    let kind = "/api/tasks/?task_type=reprocess_document";
    let parent = &record["task_id"];
    let group = format!("{kind}&parent_task_id={}", parent.as_str().unwrap());
    assert!(
        admin
            .get(&format!("{kind}&parent_task_id=unknown"))
            .await
            .results()
            .is_empty()
    );
    let mut records = Vec::new();
    for _ in 0..300 {
        records = admin.get(&group).await.results().to_vec();
        if records.iter().all(|record| record["status"] == "failure") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(records.len(), 2);
    // The newest task is the first one, and the documents have their order.
    for (record, id) in records.iter().rev().zip(ids) {
        assert_eq!(record["status"], "failure", "{record}");
        assert_eq!(record["trigger_source"], "manual");
        assert_eq!(
            (&record["owner"], &record["input_data"]),
            (&json!(admin.id), &json!({ "parent_task_id": parent }))
        );
        assert_eq!(record["related_document_ids"], json!([id]));
        let message = record["result_data"]["error_message"].as_str().unwrap();
        assert!(
            message.starts_with("The document stays as it was. The media folder has no file"),
            "{message}"
        );
        assert_eq!(document(&admin, id).await["content"], "Text of the letter");
    }
    let other = run_at(&admin, READ_AGAIN, json!({ "documents": [ids[0]] })).await;
    assert_ne!(&other["task_id"], parent);
    assert_eq!(admin.get(kind).await.results().len(), 3);
    assert_eq!(
        admin
            .get(&format!("{group}&status=failure"))
            .await
            .results()
            .len(),
        2
    );
}

#[tokio::test]
async fn deleting_and_reading_need_the_rights_for_all_documents() {
    let server = server().await;
    let _working = work(&server).await;
    let admin = server.superuser("admin").await;
    let all = [&EDITOR[..], &["delete_document"]].concat();
    let anna = server.user("anna", &all).await;
    let editor = server.user("editor", &EDITOR).await;
    let without_change = ["view_document", "delete_document", "view_paperlesstask"];
    let deleter = server.user("deleter", &without_change).await;
    let owned = async |owner: i64| {
        let owned = NewDocument {
            owner: Some(owner),
            ..Default::default()
        };
        owned.insert(&server.test.database).await
    };
    let [free, own, shared, hidden] = [
        titled(&server, "free").await,
        owned(anna.id).await,
        owned(admin.id).await,
        owned(admin.id).await,
    ];
    let change = json!({ "set_permissions": grants(&[anna.id], &[anna.id]) });
    let path = format!("/api/documents/{shared}/");
    admin.send("PATCH", &path, change).await.ok();
    let these = |ids: &[i64]| json!({ "documents": ids });

    for path in [DELETE, READ_AGAIN] {
        let unknown = anna.send("POST", path, these(&[free, 4711])).await;
        unknown.wrong(&["documents"]);
        let answer = anna.send("POST", path, these(&[free, hidden])).await;
        assert_eq!(answer.json, unknown.json, "{path}");
        deleter
            .send("POST", path, these(&[free]))
            .await
            .refused(403);
    }
    editor
        .send("POST", DELETE, these(&[free]))
        .await
        .refused(403);
    // Whoever may change a document of somebody else cannot delete it.
    anna.send("POST", DELETE, these(&[free, shared]))
        .await
        .refused(403);
    assert_eq!(shown(&admin).await, [free, own, shared, hidden]);
    let record = run_at(&anna, READ_AGAIN, these(&[free, own, shared])).await;
    assert_eq!(record["status"], "success", "{record}");
    let record = run_at(&anna, DELETE, these(&[free, own])).await;
    assert_eq!(record["status"], "success", "{record}");
    assert_eq!(shown(&admin).await, [shared, hidden]);
}

#[tokio::test]
async fn a_wrong_request_deletes_and_reads_nothing() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = titled(&server, "one").await;
    let general = "non_field_errors";
    for path in [DELETE, READ_AGAIN] {
        for (wrong, field) in [
            (json!({}), general),
            (json!({ "documents": [id, id] }), "documents"),
            (json!({ "documents": [4711] }), "documents"),
            (json!({ "documents": id }), "documents"),
            (json!({ "documents": ["one"] }), "documents"),
            (json!({ "documents": null }), "documents"),
            (
                json!({ "documents": [id], "from_webui": "x" }),
                "from_webui",
            ),
            (json!({ "documents": [id], "expected_count": 1 }), general),
            // A mistake in the name must not mean the whole archive.
            (json!({ "all": true, "filter": {} }), "filters"),
        ] {
            let answer = admin.send("POST", path, wrong.clone()).await;
            assert_eq!(answer.status.as_u16(), 400, "{path} {wrong}");
            answer.wrong(&[field]);
        }
        assert_eq!(admin.get(path).await.status.as_u16(), 405);
        assert_eq!(server.get(path).send().await.status.as_u16(), 401);
    }
    for wrong in [json!("maybe"), Value::Null] {
        let request = json!({ "documents": [id], "remote_ocr": wrong });
        admin
            .send("POST", READ_AGAIN, request)
            .await
            .wrong(&["remote_ocr"]);
    }
    assert_eq!(admin.get("/api/tasks/").await.results().len(), 0);
    assert_eq!(shown(&admin).await, [id]);
}
