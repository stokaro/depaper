//! The changes of pages as a client sees them, see #92 and #93: what is refused,
//! and who may ask. The files need qpdf, so `apps/depaper/tests/page_edits` has
//! the tests of the results.

mod common;

use std::time::Duration;

use common::{NewDocument, Server, TestDatabase, User, grants};
use depaper_database::System;
use depaper_tasks::{Jobs, Limits, Patience};
use serde_json::{Value, json};

const BULK: &str = "/api/documents/bulk_edit/";

#[tokio::test]
async fn legacy_page_parameters_are_checked_before_a_task_is_created() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document(&server, "one", None).await;
    let other = document(&server, "two", None).await;
    for (method, parameters) in [
        ("rotate", json!({})),
        ("rotate", json!({"degrees": 56})),
        ("rotate", json!({"degrees": 90, "source_mode": "unknown"})),
        ("remove_password", json!({"password": "   "})),
        ("edit_pdf", json!({})),
        ("edit_pdf", json!({"operations": [{"page": 1, "doc": 1}]})),
        ("merge", json!({"metadata_document_id": other})),
        ("split", json!({"pages": "1,3-2"})),
        ("split", json!({"pages": "1,x"})),
        ("split", json!({"pages": "1,3-4"})),
        ("split", json!({})),
        ("delete_pages", json!({})),
        ("delete_pages", json!({"pages": ["1"]})),
        ("split", json!({"pages": "1,,2"})),
        ("split", json!({"pages": "0"})),
        ("split", json!({"pages": "1-4294967296"})),
        ("split", json!({"pages": [1]})),
        ("delete_pages", json!({"pages": ["a"]})),
        ("delete_pages", json!({"pages": [0]})),
        ("delete_pages", json!({"pages": "1"})),
    ] {
        let request = json!({"documents": [id], "method": method, "parameters": parameters});
        let answer = admin.send("POST", BULK, request.clone()).await;
        assert_eq!(answer.status, 400, "{request}");
        assert!(
            answer.json["non_field_errors"].is_array(),
            "{request}: {}",
            answer.text
        );
    }
    // v3.6.3 names the operations list itself when the list is present
    // but empty or a single operation is invalid.
    for operations in [json!([]), json!([{"page": 1, "rotate": 91}])] {
        let body =
            json!({"documents":[id],"method":"edit_pdf","parameters":{"operations":operations}});
        admin.send("POST", BULK, body).await.wrong(&["operations"]);
    }
    for (method, parameters) in [
        ("split", json!({"pages": "1"})),
        ("delete_pages", json!({"pages": [1]})),
        ("merge", json!({})),
        ("edit_pdf", json!({"operations": [{"page": 1}]})),
        (
            "remove_password",
            json!({"password": common::random_password()}),
        ),
    ] {
        let request =
            json!({"all": true, "filters": {}, "method": method, "parameters": parameters});
        admin
            .send("POST", BULK, request)
            .await
            .wrong(&["non_field_errors"]);
        if matches!(method, "split" | "delete_pages") {
            let request =
                json!({"documents": [id, other], "method": method, "parameters": parameters});
            admin
                .send("POST", BULK, request)
                .await
                .wrong(&["non_field_errors"]);
        }
    }
    assert_eq!(tasks(&server).await, 0);
}

#[tokio::test]
async fn legacy_actions_use_the_same_owner_and_delete_checks() {
    let server = server().await;
    let owner = server.superuser("owner").await;
    let ben = server.user("ben", &EDITOR).await;
    let id = document(&server, "one", Some(owner.id)).await;
    let share = json!({ "set_permissions": grants(&[ben.id], &[ben.id]) });
    owner
        .send("PATCH", &format!("/api/documents/{id}/"), share)
        .await
        .ok();
    for version in [9, 10] {
        for (method, parameters) in [
            ("delete", json!({})),
            ("rotate", json!({"degrees": 90})),
            ("split", json!({"pages": "1,2-3", "delete_originals": true})),
            ("delete_pages", json!({"pages": [1]})),
        ] {
            let body = json!({"documents": [id], "method": method, "parameters": parameters});
            ben.request("POST", BULK)
                .header("accept", format!("application/json; version={version}"))
                .json(&body)
                .send()
                .await
                .refused(403);
        }
    }
    assert_eq!(tasks(&server).await, 0);
    // An editor may make new documents without deleting the source.
    ben.send(
        "POST",
        BULK,
        json!({"documents":[id],"method":"split","parameters":{"pages":"1"}}),
    )
    .await
    .ok();
}

const ROTATE: &str = "/api/documents/rotate/";
const EDIT: &str = "/api/documents/edit_pdf/";
const REMOVE_PASSWORD: &str = "/api/documents/remove_password/";
const MERGE: &str = "/api/documents/merge/";
const AS_VERSIONS: &str = "/api/documents/merge_as_versions/";

const EDITOR: [&str; 6] = [
    "add_document",
    "view_document",
    "change_document",
    "delete_document",
    "view_note",
    "view_paperlesstask",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

/// A document that has three pages, as the database says.
async fn document(server: &Server, title: &str, owner: Option<i64>) -> i64 {
    let new = NewDocument {
        title: title.into(),
        owner,
        ..Default::default()
    };
    let id = new.insert(&server.test.database).await;
    let pages = "UPDATE depaper_document_files SET page_count = 3";
    server.test.sql(pages).await;
    id
}

/// Requests that are right for these documents.
fn requests(ids: &[i64]) -> [(&'static str, Value); 5] {
    let password = common::random_password();
    [
        (ROTATE, json!({ "documents": ids, "degrees": 90 })),
        (
            EDIT,
            json!({ "documents": ids[..1], "operations": [{ "page": 1 }] }),
        ),
        (
            REMOVE_PASSWORD,
            json!({ "documents": ids, "password": password }),
        ),
        (MERGE, json!({ "documents": ids })),
        (
            AS_VERSIONS,
            json!({ "documents": ids, "root_document_id": ids[0] }),
        ),
    ]
}

fn with(request: &Value, changes: Value) -> Value {
    let mut request = request.clone();
    for (name, value) in changes.as_object().unwrap() {
        request[name] = value.clone();
    }
    request
}

fn without(request: &Value, name: &str) -> Value {
    let mut request = request.clone();
    request.as_object_mut().unwrap().remove(name).unwrap();
    request
}

async fn tasks(server: &Server) -> i64 {
    let admin = server.superuser("counter").await;
    admin.get("/api/tasks/").await.ok()["count"]
        .as_i64()
        .unwrap()
}

#[tokio::test]
async fn page_changes_can_require_the_document_and_latest_file_seen_at_confirmation() {
    let server = server().await;
    let admin = server.superuser("owner").await;
    let id = document(&server, "first", None).await;
    let other = document(&server, "second", None).await;
    let newer = common::NewFile::default()
        .insert_version(&server.test.database, id)
        .await;
    let request = json!({
        "documents": [id], "source_mode": "explicit_selection",
        "current_version_id": newer,
        "delete_original": true, "operations": [{"page": 2}]
    });
    let unlock = json!({"password": common::random_password()});
    for (record, current) in [(id, id), (other, newer)] {
        let stale = with(&request, json!({"current_version_id": current}));
        let edit = format!("/api/documents/{record}/edit_pdf/");
        admin.send("POST", &edit, stale.clone()).await.refused(404);
        let path = format!("/api/documents/{record}/remove_password/");
        let unlock = with(&without(&stale, "operations"), unlock.clone());
        admin.send("POST", &path, unlock).await.refused(404);
    }
    let edit = format!("/api/documents/{id}/edit_pdf/");
    let latest = with(&request, json!({"source_mode": "latest_version"}));
    admin
        .send("POST", &edit, latest)
        .await
        .wrong(&["source_mode"]);
    for field in ["current_version_id", "source_mode"] {
        admin
            .send("POST", &edit, without(&request, field))
            .await
            .wrong(&[field]);
    }
    assert_eq!(tasks(&server).await, 0);
    // An earlier file is still a valid choice when the user has seen the newest one.
    admin.send("POST", &edit, request).await.ok();
}

#[tokio::test]
async fn a_wrong_request_says_what_is_wrong() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let ids = [
        document(&server, "one", None).await,
        document(&server, "two", None).await,
        document(&server, "three", None).await,
    ];
    let general = "non_field_errors";
    let [
        (_, rotate),
        (_, edit),
        (_, remove),
        (_, merge),
        (_, versions),
    ] = requests(&ids[..2]);
    let pages = |pages: Value| with(&edit, json!({ "operations": pages }));
    let long = "x".repeat(65);
    let files = |count: i64| {
        (0..count)
            .map(|doc| json!({ "page": 1, "doc": doc }))
            .collect()
    };
    let too_many = pages(files(depaper_core::MOST_WAITING + 1));
    let wrong = [
        (ROTATE, without(&rotate, "degrees"), "degrees"),
        (ROTATE, with(&rotate, json!({ "degrees": 45 })), "degrees"),
        (ROTATE, with(&rotate, json!({ "degrees": 90.5 })), "degrees"),
        (ROTATE, with(&rotate, json!({ "degrees": null })), "degrees"),
        (
            ROTATE,
            with(&rotate, json!({ "degrees": 90_000_000_000_i64 })),
            "degrees",
        ),
        (
            ROTATE,
            with(&rotate, json!({ "source_mode": "newest" })),
            "source_mode",
        ),
        (
            ROTATE,
            with(&rotate, json!({ "documents": [ids[0], ids[0]] })),
            "documents",
        ),
        (
            ROTATE,
            with(&rotate, json!({ "documents": [4711] })),
            "documents",
        ),
        (ROTATE, json!({ "all": true, "degrees": 90 }), "filters"),
        (EDIT, without(&edit, "operations"), "operations"),
        (EDIT, pages(json!([])), "operations"),
        (EDIT, pages(json!([{ "rotate": 90 }])), "operations"),
        (EDIT, pages(json!([{ "page": 0 }])), "operations"),
        (EDIT, pages(json!([{ "page": 4 }])), general),
        (EDIT, too_many, general),
        (
            EDIT,
            pages(json!([{ "page": 1, "rotate": 45 }])),
            "operations",
        ),
        (EDIT, pages(json!([{ "page": 1, "doc": -1 }])), "operations"),
        (EDIT, pages(json!([{ "page": 1, "doc": 1 }])), general),
        (
            EDIT,
            pages(json!([{ "page": 1 }, { "page": 2, "doc": 2 }])),
            general,
        ),
        (EDIT, without(&edit, "documents"), "documents"),
        (
            EDIT,
            with(
                &without(&edit, "documents"),
                json!({ "all": true, "filters": {} }),
            ),
            "documents",
        ),
        (EDIT, with(&edit, json!({ "documents": [] })), general),
        (EDIT, with(&edit, json!({ "documents": ids })), general),
        (
            EDIT,
            with(
                &pages(json!([{ "page": 1 }, { "page": 2, "doc": 1 }])),
                json!({ "update_document": true }),
            ),
            general,
        ),
        (REMOVE_PASSWORD, without(&remove, "password"), "password"),
        (
            REMOVE_PASSWORD,
            with(&remove, json!({ "password": "" })),
            "password",
        ),
        (
            REMOVE_PASSWORD,
            with(&remove, json!({ "password": "  " })),
            "password",
        ),
        (REMOVE_PASSWORD, without(&remove, "documents"), "documents"),
        (MERGE, without(&merge, "documents"), "documents"),
        (MERGE, json!({ "all": true, "filters": {} }), "documents"),
        (
            MERGE,
            with(&merge, json!({ "metadata_document_id": ids[2] })),
            "metadata_document_id",
        ),
        (
            MERGE,
            with(&merge, json!({ "delete_originals": "perhaps" })),
            "delete_originals",
        ),
        (AS_VERSIONS, without(&versions, "documents"), "documents"),
        (
            AS_VERSIONS,
            json!({ "documents": [4711], "root_document_id": 4711 }),
            "documents",
        ),
        (
            AS_VERSIONS,
            without(&versions, "root_document_id"),
            "root_document_id",
        ),
        (
            AS_VERSIONS,
            with(&versions, json!({ "root_document_id": ids[2] })),
            general,
        ),
        (
            AS_VERSIONS,
            with(&versions, json!({ "documents": [ids[0]] })),
            general,
        ),
        (
            AS_VERSIONS,
            with(
                &versions,
                json!({ "documents": ids, "version_label": "better scan" }),
            ),
            general,
        ),
        (
            AS_VERSIONS,
            with(&versions, json!({ "version_label": long })),
            "version_label",
        ),
    ];
    for (path, request, field) in wrong {
        let answer = admin.send("POST", path, request.clone()).await;
        assert_eq!(answer.status, 400, "{path} {request}: {}", answer.text);
        let fields: Vec<_> = answer.json.as_object().unwrap().keys().collect();
        assert_eq!(fields, [field], "{path} {request}: {}", answer.text);
    }
    assert_eq!(tasks(&server).await, 0);
}

/// The new files wait in the same queue as the uploads.
#[tokio::test]
async fn one_request_cannot_fill_the_queue() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document(&server, "one", None).await;
    let waiting = format!(
        "WITH RECURSIVE n AS (SELECT 1 AS i UNION ALL SELECT i + 1 FROM n WHERE i < {}) \
         INSERT INTO depaper_tasks (task_id, kind, trigger_source, status, created_at, input, \
         attempt, is_acknowledged, owner_id) \
         SELECT 'waits-' || i, 'consume_file', 'api_upload', 'pending', 0, '{{}}', 1, FALSE, {} \
         FROM n",
        depaper_core::MOST_WAITING - 2,
        admin.id
    );
    server.test.sql(&waiting).await;
    let edit = |files: i64| {
        let pages: Vec<_> = (0..files)
            .map(|doc| json!({ "page": 1, "doc": doc }))
            .collect();
        json!({ "documents": [id], "operations": pages })
    };
    let refused = admin.send("POST", EDIT, edit(3)).await;
    assert_eq!(refused.status, 429, "{}", refused.text);
    admin.send("POST", EDIT, edit(2)).await.ok();
}

/// A list of objects has no form.
#[tokio::test]
async fn only_json_is_taken() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let id = document(&server, "one", None).await.to_string();
    for (path, _) in requests(&[1, 2]) {
        let form = admin.request("POST", path).form(&[("documents", &id)]);
        form.send().await.refused(415);
        let parts = [common::text("documents", &id)];
        let form = admin.request("POST", path).parts(&parts);
        form.send().await.refused(415);
    }
    assert_eq!(tasks(&server).await, 0);
}

#[tokio::test]
async fn a_shared_right_to_change_is_enough_only_to_join() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let ben = server.user("ben", &EDITOR).await;
    let mut shared = Vec::new();
    for title in ["one", "two"] {
        let id = document(&server, title, Some(admin.id)).await;
        let grants = json!({ "set_permissions": grants(&[ben.id], &[ben.id]) });
        let path = format!("/api/documents/{id}/");
        admin.send("PATCH", &path, grants).await.ok();
        shared.push(id);
    }
    for (path, request) in requests(&shared) {
        let answer = ben.send("POST", path, request).await;
        let expected = if path == MERGE { 200 } else { 403 };
        assert_eq!(answer.status, expected, "{path}");
    }
    let deleting = json!({ "documents": shared, "delete_originals": true });
    ben.send("POST", MERGE, deleting).await.refused(403);

    // Of their own documents, the global rights decide.
    let hidden = document(&server, "hidden", Some(admin.id)).await;
    for id in [hidden, 4711] {
        let selection = json!({ "documents": [id], "root_document_id": id });
        ben.send("POST", AS_VERSIONS, selection)
            .await
            .wrong(&["documents"]);
    }
    for (missing, refused) in [
        ("add_document", [EDIT, REMOVE_PASSWORD, MERGE].as_slice()),
        ("delete_document", &[AS_VERSIONS]),
        (
            "change_document",
            &[ROTATE, EDIT, REMOVE_PASSWORD, MERGE, AS_VERSIONS],
        ),
    ] {
        let rights: Vec<_> = EDITOR
            .into_iter()
            .filter(|right| *right != missing)
            .collect();
        let user = server.user(&format!("no_{missing}"), &rights).await;
        let own = [
            document(&server, "own", Some(user.id)).await,
            document(&server, "own", Some(user.id)).await,
        ];
        for (path, request) in requests(&own) {
            let answer = user.send("POST", path, request).await;
            let expected = if refused.contains(&path) { 403 } else { 200 };
            assert_eq!(answer.status, expected, "{missing}: {path}");
        }
        // Nobody learns that a document exists which they cannot see.
        if missing != "change_document" {
            let answer = user
                .send(
                    "POST",
                    ROTATE,
                    json!({ "documents": [own[0], hidden], "degrees": 90 }),
                )
                .await;
            answer.wrong(&["documents"]);
        }
    }
}

/// Runs the operation, and returns the record of its task after the end.
async fn run(user: &User<'_>, path: &str, request: Value) -> Value {
    let answer = user.send("POST", path, request).await;
    let answer = answer.ok();
    assert_eq!(answer["result"], "OK");
    let task = answer["task_id"].as_str().unwrap();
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

#[tokio::test]
async fn a_document_becomes_a_version_of_another_one() {
    let server = server().await;
    let limits = Limits {
        at_once: 1,
        time: Duration::from_secs(60),
        patience: Patience::default(),
    };
    let queue = server.imports.queue(limits, Jobs::default()).await.unwrap();
    let queue = tokio::spawn(queue.run(std::future::pending()));
    let admin = server.superuser("admin").await;
    let get = async |id: i64| {
        admin
            .get(&format!("/api/documents/{id}/"))
            .await
            .ok()
            .clone()
    };
    let root = document(&server, "The contract", None).await;
    let scan = document(&server, "A better scan", None).await;
    let tag = admin.create("/api/tags/", json!({ "name": "Rent" })).await["id"].clone();
    let path = |id: i64, more: &str| format!("/api/documents/{id}/{more}");
    admin
        .send("PATCH", &path(root, ""), json!({ "tags": [tag] }))
        .await
        .ok();
    admin
        .send(
            "PATCH",
            &path(scan, ""),
            json!({ "archive_serial_number": 5 }),
        )
        .await
        .ok();
    let note = json!({ "note": "Page 2 is easier to read" });
    admin.send("POST", &path(scan, "notes/"), note).await.ok();
    let before = get(root).await;

    let request = json!({
        "documents": [root, scan],
        "root_document_id": root,
        "version_label": " better scan ",
        "from_webui": true,
    });
    let record = run(&admin, AS_VERSIONS, request).await;
    assert_eq!(record["status"], "success", "{record}");
    assert_eq!(record["trigger_source"], "web_ui");
    let count = json!({ "document_count": 2, "operation": "merge_as_versions" });
    assert_eq!(
        (&record["input_data"], &record["result_data"]),
        (&count, &count)
    );

    let after = get(root).await;
    for name in ["title", "tags", "created", "owner"] {
        assert_eq!(after[name], before[name], "{name}");
    }
    assert_eq!(after["archive_serial_number"], 5);
    let versions = after["versions"].as_array().unwrap();
    let versions: Vec<_> = versions
        .iter()
        .map(|version| (&version["id"], &version["version_label"]))
        .collect();
    assert_eq!(
        versions,
        [
            (&json!(scan), &json!("better scan")),
            (&json!(root), &Value::Null)
        ]
    );
    assert_eq!(after["notes"][0]["note"], "Page 2 is easier to read");
    let history = admin.get(&path(root, "history/")).await;
    let joined = &history.json[0]["changes"]["Merged As Versions"];
    assert_eq!(*joined, json!(["None", [scan]]));
    // Its number is the one of a version now.
    admin.get(&path(scan, "")).await.refused(404);
    assert_eq!(admin.get(&path(scan, "root/")).await.ok()["root_id"], root);

    // A document with versions cannot become one. The other direction works.
    let third = document(&server, "The third", None).await;
    let join =
        |root: i64, other: i64| json!({ "documents": [other, root], "root_document_id": root });
    let refused = admin.send("POST", AS_VERSIONS, join(third, root)).await;
    refused.wrong(&["non_field_errors"]);
    let refused = admin.send("POST", AS_VERSIONS, join(root, scan)).await;
    refused.wrong(&["non_field_errors"]);
    assert_eq!(
        run(&admin, AS_VERSIONS, join(root, third)).await["status"],
        "success"
    );
    assert_eq!(get(root).await["versions"].as_array().unwrap().len(), 3);
    queue.abort();
}
