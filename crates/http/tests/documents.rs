//! Documents as a client sees them: the checks of #32 and #34. The rules behind
//! them have their tests in `crates/core/tests/documents.rs`, on every system.

mod common;

use axum::http::StatusCode;
use common::{NewDocument, NewFile, Server, TestDatabase, grants, insert, owned_by};
use depaper_core::{Date, Month};
use depaper_database::System;
use serde_json::{Value, json};

const DOCUMENTS: &str = "/api/documents/";
const EDITOR: [&str; 6] = [
    "view_document",
    "change_document",
    "delete_document",
    "view_tag",
    "view_correspondent",
    "view_note",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

async fn insert_document(server: &Server, document: NewDocument) -> i64 {
    document.insert(&server.test.database).await
}

fn owned(owner: i64) -> NewDocument {
    NewDocument {
        owner: Some(owner),
        ..Default::default()
    }
}

fn path(id: i64) -> String {
    format!("{DOCUMENTS}{id}/")
}

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).unwrap()
}

/// The object without these fields.
fn without(json: &Value, fields: &[&str]) -> Value {
    let mut object = json.as_object().unwrap().clone();
    object.retain(|name, _| !fields.contains(&&**name));
    object.into()
}

#[tokio::test]
async fn the_newest_document_is_the_first() {
    let server = server().await;
    let user = server.superuser("admin").await;
    let day = |created| NewDocument {
        created,
        ..Default::default()
    };
    let january = date(2024, Month::January, 1);
    let one = insert_document(&server, day(january)).await;
    let two = insert_document(&server, day(january)).await;
    let old = insert_document(&server, day(date(2023, Month::May, 5))).await;
    let list = user.get(DOCUMENTS).await;
    assert_eq!(list.ids(), [two, one, old]);
    assert_eq!(list.json["count"], 3);
    assert!(list.json.get("display_count").is_none());
    let list = user.get("/api/documents/?page_size=1&page=2").await;
    assert_eq!(list.ids(), [one]);
}

#[tokio::test]
async fn a_document_has_the_fields_of_the_contract() {
    let zone = [("PAPERLESS_TIME_ZONE", "Europe/Berlin")];
    let server = Server::with(TestDatabase::create(System::Sqlite).await, &zone).await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &EDITOR).await;
    let bank = admin.create("/api/correspondents/", json!({ "name": "Bank" }));
    let bank = bank.await["id"].as_i64();
    let tag = server.test.tag("Tax", None).await;
    let file = NewFile {
        checksum: Some("ab".repeat(32)),
        has_archive_file: true,
        page_count: Some(2),
        ..Default::default()
    };
    let document = NewDocument {
        correspondent: bank,
        tags: vec![tag],
        archive_serial_number: Some(4_294_967_295),
        file: file.clone(),
        added_at: 1_720_000_000_000_001,
        ..NewDocument::titled("Kontoauszug: März")
    };
    let id = insert_document(&server, document).await;
    let copy = NewDocument {
        file,
        ..NewDocument::titled("Copy")
    };
    let copy = insert_document(&server, copy).await;
    assert_eq!(
        admin.delete(&path(copy)).await.status,
        StatusCode::NO_CONTENT
    );
    let version = NewFile {
        text: "newer text".into(),
        page_count: None,
        checksum: Some("cd".repeat(32)),
        mime_type: "text/plain".into(),
        label: Some("signed".into()),
        ..Default::default()
    };
    let version = version.insert_version(&server.test.database, id).await;
    let mut connection = server.test.database.connection().await.unwrap();
    let note = [
        ("document_id", id.into()),
        ("author_id", anna.id.into()),
        ("created_at", 1_720_000_000_000_000_i64.into()),
        ("format", "plain".into()),
        ("content", "Paid".into()),
    ];
    insert(&mut connection, "depaper_notes", note).await;
    drop(connection);

    let answer = admin.get(&path(id)).await;
    let duplicates = answer.ok()["duplicate_documents"].clone();
    assert_eq!(duplicates[0]["id"], copy);
    assert_eq!(duplicates[0]["title"], "Copy");
    let deleted_at = duplicates[0]["deleted_at"].as_str().unwrap();
    assert!(deleted_at.ends_with('Z'), "{deleted_at}");
    let list = admin
        .get(&format!(
            "/api/documents/?id__in={id}&fields=id,title,duplicate_documents"
        ))
        .await;
    assert_eq!(
        list.results(),
        &[json!({"id": id, "title": "Kontoauszug: März", "duplicate_documents": duplicates})]
    );
    let user = json!({ "id": anna.id, "username": "anna", "first_name": "", "last_name": "" });
    let expected = json!({
        "id": id,
        "title": "Kontoauszug: März",
        "content": "newer text",
        "correspondent": bank,
        "document_type": null,
        "storage_path": null,
        "tags": [tag],
        "created": "2024-03-31",
        "created_date": "2024-03-31",
        "added": "2024-07-03T11:46:40.000001+02:00",
        "modified": "2024-07-03T11:46:40.000001+02:00",
        "deleted_at": null,
        "archive_serial_number": 4_294_967_295_i64,
        "original_file_name": "scan.pdf",
        "archived_file_name": "2024-03-31 Bank Kontoauszug- März.pdf",
        "mime_type": "application/pdf",
        "page_count": null,
        "root_document": null,
        "owner": null,
        "user_can_change": true,
        "is_shared_by_requester": false,
        "notes": [{
            "id": 1,
            "note": "Paid",
            "format": "plain",
            "created": "2024-07-03T11:46:40+02:00",
            "user": user,
        }],
        "custom_fields": [],
        "duplicate_documents": duplicates,
        "versions": [
            {
                "id": version,
                "is_root": false,
                "version_index": 1,
                "version_label": "signed",
                "added": "2023-11-14T22:13:20.000001Z",
                "checksum": "cd".repeat(32),
                // The ones above belong to the first file.
                "mime_type": "text/plain",
                "has_archive_version": false,
            },
            {
                "id": id,
                "is_root": true,
                "version_index": null,
                "version_label": null,
                "added": "2024-07-03T09:46:40.000001Z",
                "checksum": "ab".repeat(32),
                "mime_type": "application/pdf",
                "has_archive_version": true,
            },
        ],
    });
    assert_eq!(answer.json, expected);
    let list = admin.get(DOCUMENTS).await;
    let mut expected = expected;
    expected["duplicate_documents"] = json!([]);
    assert_eq!(list.results(), &[expected]);

    // The answer to a change has no copies either.
    let change = json!({ "title": "New" });
    let changed = admin.send("PATCH", &path(id), change).await;
    assert_eq!(changed.ok()["duplicate_documents"], json!([]));

    // A user without the right to view users sees only the own name.
    let of_anna = anna.get(&path(id)).await;
    let user = json!({ "id": anna.id, "username": "anna" });
    assert_eq!(of_anna.ok()["notes"][0]["user"], user);
}

#[tokio::test]
async fn a_client_selects_fields() {
    let server = server().await;
    let user = server.superuser("admin").await;
    let file = NewFile {
        text: "x".repeat(2000),
        ..Default::default()
    };
    let document = NewDocument {
        file,
        ..Default::default()
    };
    let id = insert_document(&server, document).await;
    let one = path(id);
    let keys = async |query: &str| {
        let list = user.get(&format!("{DOCUMENTS}?{query}")).await;
        let names = list.results()[0].as_object().unwrap().keys();
        names.cloned().collect::<Vec<_>>()
    };
    assert_eq!(keys("fields=id,title,nope").await, ["id", "title"]);
    assert_eq!(keys("fields=id&fields=title").await, ["title"]);
    assert_eq!(
        keys("fields=id,owner,permissions&full_perms=true").await,
        ["id", "owner", "permissions"]
    );
    assert_eq!(keys("fields=").await.len(), 25);
    let link = user.get("/api/documents/?fields=id&page_size=1").await;
    assert_eq!(link.json["next"], Value::Null);

    let length = async |path: &str, query: &str| {
        let answer = user.get(&format!("{path}?{query}")).await;
        let document = match answer.json.get("results") {
            Some(results) => &results[0],
            None => &answer.json,
        };
        document["content"].as_str().map(str::len)
    };
    for path in [DOCUMENTS, &one] {
        assert_eq!(length(path, "").await, Some(2000));
        assert_eq!(length(path, "truncate_content=false").await, Some(2000));
        assert_eq!(length(path, "truncate_content=true").await, Some(550));
        assert_eq!(
            length(path, "truncate_content=1&fields=content").await,
            Some(550)
        );
        assert_eq!(length(path, "fields=id").await, None);
    }

    // The parameter is for the answer, and does not lose changes.
    let only_id = format!("{one}?fields=id");
    let answer = user
        .send("PATCH", &only_id, json!({ "title": "New" }))
        .await;
    assert_eq!(answer.ok(), &json!({ "id": id }));
    assert_eq!(user.get(&one).await.json["title"], "New");
}

#[tokio::test]
async fn grants_replace_the_short_fields() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let id = insert_document(&server, owned(anna.id)).await;
    bert.get(&path(id)).await.refused(404);
    assert!(bert.get(DOCUMENTS).await.ids().is_empty());

    let share = json!({ "set_permissions": grants(&[bert.id], &[]) });
    let answer = anna.send("PATCH", &path(id), share).await;
    assert_eq!(answer.ok()["permissions"], grants(&[bert.id], &[]));
    for missing in ["user_can_change", "is_shared_by_requester"] {
        assert!(answer.json.get(missing).is_none(), "{missing}");
    }
    let full = anna.get("/api/documents/?full_perms=true").await;
    assert_eq!(full.results()[0]["permissions"], grants(&[bert.id], &[]));
    assert!(full.results()[0].get("user_can_change").is_none());
    let of_bert = bert.get(&path(id)).await;
    assert_eq!(of_bert.ok()["user_can_change"], false);
    assert_eq!(of_bert.json["is_shared_by_requester"], false);
    let of_anna = anna.get(&path(id)).await;
    assert_eq!(of_anna.json["user_can_change"], true);
    assert_eq!(of_anna.json["is_shared_by_requester"], true);
}

#[tokio::test]
async fn only_main_documents_have_an_address() {
    let server = server().await;
    let user = server.superuser("admin").await;
    let id = insert_document(&server, NewDocument::default()).await;
    let other = insert_document(&server, NewDocument::default()).await;
    let version = NewFile {
        text: "new".into(),
        ..Default::default()
    };
    let version = version.insert_version(&server.test.database, id).await;
    let trashed = insert_document(&server, NewDocument::default()).await;
    assert_eq!(
        user.delete(&path(trashed)).await.status,
        StatusCode::NO_CONTENT
    );
    for unknown in [
        "abc".into(),
        "-1".into(),
        "+1".into(),
        "%201".into(),
        "1".repeat(23),
        "0".into(),
        trashed.to_string(),
        version.to_string(),
        format!("{id}/?version={other}#"),
        format!("{id}/?version=999#"),
        format!("{id}/?version=x#"),
        format!("{id}/?version=#"),
    ] {
        let path = format!("{DOCUMENTS}{unknown}/");
        user.get(&path).await.refused(404);
        let change = json!({ "content": "lost" });
        user.send("PATCH", &path, change).await.refused(404);
    }
    let of = async |version| {
        let answer = user.get(&format!("{}?version={version}", path(id))).await;
        assert_eq!(answer.ok()["id"], id);
        answer.json["content"].clone()
    };
    assert_eq!(of(id).await, "Text of the letter");
    assert_eq!(of(version).await, "new");
    assert_eq!(user.get(DOCUMENTS).await.ids(), [other, id]);

    let root = async |id| user.get(&format!("{}root/", path(id))).await;
    assert_eq!(root(id).await.ok(), &json!({ "root_id": id }));
    assert_eq!(root(version).await.ok(), &json!({ "root_id": id }));
    assert_eq!(root(trashed).await.ok(), &json!({ "root_id": trashed }));
    root(999).await.refused(404);
    let anna = server.user("anna", &EDITOR).await;
    let hidden = insert_document(&server, owned(user.id)).await;
    anna.get(&format!("{}root/", path(hidden)))
        .await
        .refused(403);
}

#[tokio::test]
async fn documents_have_no_post() {
    let server = server().await;
    let user = server.superuser("admin").await;
    let id = insert_document(&server, NewDocument::default()).await;
    let answer = user.send("POST", DOCUMENTS, json!({ "title": "x" })).await;
    answer.refused(405);
    assert_eq!(answer.header("allow"), "GET, HEAD, OPTIONS");
    let options = user.request("OPTIONS", &path(id)).send().await;
    let allowed = "GET, PUT, PATCH, DELETE, HEAD, OPTIONS";
    assert_eq!(options.header("allow"), allowed);
    let fields = &options.ok()["actions"]["PUT"];
    assert_eq!(fields["tags"]["required"], true);
    assert_eq!(fields["created"]["type"], "date");
    assert_eq!(fields["versions"]["read_only"], true);
    let root = user.request("OPTIONS", &format!("{}root/", path(id)));
    assert_eq!(root.send().await.header("allow"), "GET, HEAD, OPTIONS");
}

#[tokio::test]
async fn the_list_and_each_document_agree_when_grants_overlap_or_change() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let reader = server.user("reader", &["view_document"]).await;
    let group = admin
        .create("/api/groups/", json!({"name":"Readers","permissions":[]}))
        .await;
    let account = format!("/api/users/{}/", reader.id);
    admin
        .send("PATCH", &account, json!({"groups":[group["id"]]}))
        .await
        .ok();
    let public = insert_document(&server, NewDocument::default()).await;
    let own = insert_document(&server, owned(reader.id)).await;
    let private = async || insert_document(&server, owned(admin.id)).await;
    let direct = private().await;
    let together = private().await;
    let both = private().await;
    let hidden = private().await;
    let change_only = private().await;
    let gone = private().await;
    for id in [direct, together, both, gone] {
        let mut rights = grants(&[], &[]);
        if id != together {
            rights["view"]["users"] = json!([reader.id]);
        }
        if id != direct {
            rights["view"]["groups"] = json!([group["id"]]);
        }
        admin
            .send("PATCH", &path(id), json!({"set_permissions":rights}))
            .await
            .ok();
    }
    server
        .test
        .sql(&format!(
            "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, \
         can_change, can_delete) VALUES ('document', {change_only}, {}, 0, 1, 0)",
            reader.id
        ))
        .await;
    server
        .test
        .sql(&format!(
            "UPDATE depaper_documents SET deleted_at = 1 WHERE id = {gone}"
        ))
        .await;

    let check = async |expected: &[i64]| {
        for (page, ids) in expected.chunks(2).enumerate() {
            let url = format!("{DOCUMENTS}?ordering=id&page_size=2&page={}", page + 1);
            let list = reader.get(&url).await;
            assert_eq!(list.ok()["count"], expected.len());
            assert_eq!(list.ids(), ids);
        }
        for id in [
            public,
            own,
            direct,
            together,
            both,
            hidden,
            change_only,
            gone,
        ] {
            let item = reader.get(&path(id)).await;
            if expected.contains(&id) {
                assert_eq!(item.ok()["id"], id);
            } else {
                item.refused(404);
            }
        }
    };
    check(&[public, own, direct, together, both]).await;
    admin
        .send("PATCH", &account, json!({"groups":[]}))
        .await
        .ok();
    check(&[public, own, direct, both]).await;
    admin
        .send(
            "PATCH",
            &path(both),
            json!({"set_permissions":grants(&[], &[])}),
        )
        .await
        .ok();
    check(&[public, own, direct]).await;
}

#[tokio::test]
async fn the_group_gives_access_at_once() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let anna = server.user("anna", &[]).await;
    let group = json!({ "name": "Readers", "permissions": ["view_document"] });
    let group = admin.create("/api/groups/", group).await;
    let nobody = server.get(DOCUMENTS).send().await;
    nobody.refused(401);
    assert_eq!(nobody.header("www-authenticate"), "Token");
    anna.get(DOCUMENTS).await.refused(403);
    let member = |groups: Value| json!({ "groups": groups });
    let account = format!("/api/users/{}/", anna.id);
    admin
        .send("PATCH", &account, member(json!([group["id"]])))
        .await
        .ok();
    anna.get(DOCUMENTS).await.ok();
    let basic = server.get(DOCUMENTS).basic("anna", &anna.password);
    basic.send().await.ok();
    let age = std::time::Duration::from_secs(60);
    let actor = server.test.actor(anna.id).await;
    let session = server.test.archive.start_session(&actor, age).await;
    let session = format!("sessionid={}", session.unwrap().unwrap());
    let with_session = server.get(DOCUMENTS).header("cookie", session);
    with_session.send().await.ok();
    admin.send("PATCH", &account, member(json!([]))).await.ok();
    anna.get(DOCUMENTS).await.refused(403);
}

#[tokio::test]
async fn a_change_of_one_field_leaves_the_others() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let tag = server.test.tag("Tax", None).await;
    let document = NewDocument {
        tags: vec![tag],
        archive_serial_number: Some(7),
        owner: Some(admin.id),
        ..Default::default()
    };
    let id = insert_document(&server, document).await;
    let before = admin.get(&path(id)).await.json;
    let answer = admin
        .send("PATCH", &path(id), json!({ "title": " New " }))
        .await;
    let after = admin.get(&path(id)).await.json;
    let changed = ["title", "modified"];
    assert_eq!(without(&after, &changed), without(&before, &changed));
    assert_eq!(after["title"], "New");
    assert_ne!(after["modified"], before["modified"]);
    let rights = ["permissions", "user_can_change", "is_shared_by_requester"];
    assert_eq!(without(&answer.json, &rights), without(&after, &rights));

    // `PUT` needs four fields. The others stay, also the owner.
    let answer = admin.send("PUT", &path(id), json!({ "title": "x" })).await;
    answer.wrong(&["correspondent", "document_type", "storage_path", "tags"]);
    let number = json!({ "archive_serial_number": -1 });
    let answer = admin.send("PUT", &path(id), number).await;
    answer.wrong(&[
        "archive_serial_number",
        "correspondent",
        "document_type",
        "storage_path",
        "tags",
    ]);
    let complete = json!({
        "title": "x", "correspondent": null, "document_type": null, "storage_path": null,
        "tags": [],
    });
    let answer = admin.send("PUT", &path(id), complete).await;
    assert_eq!(answer.ok()["title"], "x");
    assert_eq!(answer.json["tags"], json!([]));
    assert_eq!(answer.json["owner"], admin.id);
    assert_eq!(answer.json["archive_serial_number"], 7);
    assert_eq!(answer.json["content"], "Text of the letter");
}

#[tokio::test]
async fn wrong_values_change_nothing() {
    let server = server().await;
    let user = server.superuser("admin").await;
    let id = insert_document(&server, NewDocument::default()).await;
    let taken = NewDocument {
        archive_serial_number: Some(101),
        ..Default::default()
    };
    insert_document(&server, taken).await;
    let before = user.get(&path(id)).await.json;
    for (field, values) in [
        (
            "title",
            vec![json!("x".repeat(129)), json!(null), json!([])],
        ),
        ("content", vec![json!(null), json!({})]),
        (
            "created",
            vec![json!("17.03.2019"), json!(null), json!(""), json!(5)],
        ),
        ("created_date", vec![json!("x"), json!(null)]),
        ("correspondent", vec![json!(4711), json!("x")]),
        ("document_type", vec![json!(4711), json!(true)]),
        ("storage_path", vec![json!(4711)]),
        (
            "tags",
            vec![json!([4711]), json!(null), json!("1"), json!(1)],
        ),
        (
            "archive_serial_number",
            vec![
                json!(101),
                json!(-1),
                json!(4_294_967_296_i64),
                json!(""),
                json!(1.5),
            ],
        ),
        ("owner", vec![json!(4711)]),
        (
            "set_permissions",
            vec![json!({ "view": null }), json!({ "read": {} }), json!(null)],
        ),
        ("remove_inbox_tags", vec![json!("x")]),
        ("remove_tags", vec![json!("x"), json!(["x"]), json!(1)]),
        (
            "custom_fields",
            vec![json!(null), json!([{ "field": 1, "value": 2 }])],
        ),
    ] {
        for value in values {
            // The correct title must not get through either.
            let mut change = json!({ "title": "Correct" });
            change[field] = value;
            let answer = user.send("PATCH", &path(id), change).await;
            answer.wrong(&[field]);
        }
    }
    assert_eq!(user.get(&path(id)).await.json, before);
}

#[tokio::test]
async fn a_client_asks_that_nobody_saved_in_between() {
    let zone = [("PAPERLESS_TIME_ZONE", "Asia/Kolkata")];
    let server = Server::with(TestDatabase::create(System::Sqlite).await, &zone).await;
    let user = server.superuser("admin").await;
    let id = insert_document(&server, NewDocument::default()).await;
    let since = |time: &Value| {
        let time = time.as_str().unwrap().replace('+', "%2B");
        format!("{}?unchanged_since={time}", path(id))
    };
    let known = user.get(&path(id)).await.json["modified"].clone();
    let title = |title: &str| json!({ "title": title });
    let first = user.send("PATCH", &since(&known), title("first")).await;
    let newer = first.ok()["modified"].clone();
    // The answer has all digits of the time, so the next change can name it.
    assert!(newer.as_str().unwrap().contains('.'), "{newer}");
    let late = user.send("PATCH", &since(&known), title("late")).await;
    assert_eq!(late.status, StatusCode::CONFLICT);
    let message = late.json["detail"].as_str().unwrap();
    assert!(message.contains("Somebody else saved"), "{message}");
    assert_eq!(user.get(&path(id)).await.json["title"], "first");
    let next = user.send("PATCH", &since(&newer), title("next")).await;
    assert_eq!(next.ok()["title"], "next");
    let wrong = format!("{}?unchanged_since=yesterday", path(id));
    let answer = user.send("PATCH", &wrong, title("wrong")).await;
    answer.wrong(&["unchanged_since"]);
    assert_eq!(user.get(&path(id)).await.json["title"], "next");
}

#[tokio::test]
async fn a_client_learns_what_the_user_may_do() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let id = insert_document(&server, owned(anna.id)).await;
    let asked = format!("{}?user_access=true", path(id));
    let access = |change: bool, delete: bool, share: bool| json!({ "view": true, "change": change, "delete": delete, "share": share });
    let of_owner = anna.get(&asked).await;
    assert_eq!(of_owner.ok()["user_access"], access(true, true, true));
    assert_eq!(of_owner.json["user_can_change"], true);
    assert!(anna.get(&path(id)).await.ok().get("user_access").is_none());

    let shared = |change: &[i64]| {
        json!({ "set_permissions": {
            "view": { "users": [bert.id], "groups": [] },
            "change": { "users": change, "groups": [] },
        } })
    };
    let answer = anna.send("PATCH", &asked, shared(&[])).await;
    assert_eq!(answer.ok()["user_access"], access(true, true, true));
    assert_eq!(
        answer.json["permissions"]["view"]["users"],
        json!([bert.id])
    );
    let list = bert
        .get("/api/documents/?user_access=true&full_perms=true")
        .await;
    assert_eq!(
        list.ok()["results"][0]["user_access"],
        access(false, false, false)
    );
    anna.send("PATCH", &path(id), shared(&[bert.id])).await.ok();
    let answer = bert.get(&asked).await;
    assert_eq!(answer.ok()["user_access"], access(true, false, false));
    let answer = bert
        .send("PATCH", &asked, json!({ "title": "By Bert" }))
        .await;
    assert_eq!(answer.ok()["user_access"], access(true, false, false));

    // Whoever gives a document away sees it for the last time in the answer.
    let nothing = json!({ "view": false, "change": false, "delete": false, "share": false });
    let given = json!({ "owner": bert.id });
    let answer = anna.send("PATCH", &asked, given).await;
    assert_eq!(answer.ok()["user_access"], nothing);
    assert_eq!(answer.json["title"], "By Bert");
    anna.get(&asked).await.refused(404);
    let mut given = shared(&[bert.id]);
    given["owner"] = anna.id.into();
    given["set_permissions"]["view"]["users"] = json!([]);
    let answer = bert.send("PATCH", &asked, given).await;
    // Bert may still change it, so he may see it too.
    assert_eq!(answer.ok()["user_access"], access(true, false, false));
    let given = json!({ "owner": bert.id, "set_permissions": { "view": { "users": [anna.id], "groups": [] } } });
    let answer = anna.send("PATCH", &asked, given).await;
    assert_eq!(answer.ok()["user_access"], access(false, false, false));
    anna.get(&asked).await.ok();
}

#[tokio::test]
async fn a_client_can_send_a_whole_document_back() {
    let server = server().await;
    let user = server.superuser("admin").await;
    let id = insert_document(&server, NewDocument::default()).await;
    let mut connection = server.test.database.connection().await.unwrap();
    let field = [
        ("id", 1.into()),
        ("name", "Pages".into()),
        ("name_fold", "pages".into()),
        ("name_sort", "pages".into()),
        ("data_type", "float".into()),
        ("created_at", 0.into()),
    ];
    insert(&mut connection, "depaper_custom_fields", field).await;
    let value = [
        ("document_id", id.into()),
        ("field_id", 1.into()),
        ("is_empty", false.into()),
        ("number_value", 3.0.into()),
        ("added_at", 0.into()),
    ];
    insert(&mut connection, "depaper_custom_field_values", value).await;
    drop(connection);
    let mut document = user.get(&path(id)).await.json;
    assert_eq!(
        document["custom_fields"],
        json!([{ "field": 1, "value": 3.0 }])
    );
    document["title"] = "New".into();
    let answer = user.send("PUT", &path(id), document.clone()).await;
    assert_eq!(answer.ok()["title"], "New");
    // JavaScript has only one kind of numbers.
    document["custom_fields"][0]["value"] = 3.into();
    user.send("PATCH", &path(id), document.clone()).await.ok();
    assert!(
        server
            .test
            .history(id)
            .await
            .iter()
            .all(|entry| { entry.changes().get("custom_fields").is_none() })
    );
}

#[tokio::test]
async fn a_time_becomes_the_day_of_the_server() {
    let zone = [("PAPERLESS_TIME_ZONE", "Europe/Berlin")];
    let server = Server::with(TestDatabase::create(System::Sqlite).await, &zone).await;
    let user = server.superuser("admin").await;
    let id = insert_document(&server, NewDocument::default()).await;
    for (change, expected) in [
        (json!({ "created": "2021-03-04T23:30:00Z" }), "2021-03-05"),
        (json!({ "created_date": "2020-01-02" }), "2020-01-02"),
        (
            json!({ "created_date": "2020-01-02", "created": "2020-05-06" }),
            "2020-05-06",
        ),
    ] {
        let answer = user.send("PATCH", &path(id), change).await;
        assert_eq!(answer.ok()["created"], expected);
        assert_eq!(answer.json["created_date"], expected);
    }
}

#[tokio::test]
async fn long_texts_arrive_one_at_a_time_in_the_same_page() {
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;

    let server = server().await;
    let user = server.superuser("admin").await;
    let text = "Marlowe Street \"Boiler\" Service\n🧾\t\\".repeat(6_000);
    let insert = |text: String| {
        insert_document(
            &server,
            NewDocument {
                file: NewFile {
                    text,
                    ..Default::default()
                },
                ..Default::default()
            },
        )
    };
    let one = insert(text.clone()).await;
    let two = insert("inspection".into()).await;
    let three = insert(format!("{text}last")).await;
    let url = "/api/documents/?ordering=id&page_size=3&fields=id,content&include_selection_data=1";
    let request = Request::get(url)
        .header("host", "depaper.test")
        .header("authorization", format!("Token {}", user.token))
        .body(Body::empty())
        .unwrap();
    let response = server.raw(request).await;
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    let mut bytes = Vec::new();
    let mut longest = 0;
    while let Some(frame) = body.frame().await {
        let data = frame.unwrap().into_data().unwrap();
        longest = longest.max(data.len());
        bytes.extend_from_slice(&data);
    }
    let page: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(page["count"], 3);
    assert!(page["selection_data"].is_object());
    assert_eq!(
        page["results"],
        json!([
            {"id": one, "content": text},
            {"id": two, "content": "inspection"},
            {"id": three, "content": format!("{text}last")},
        ])
    );
    // Escaping a large content field must not require another full copy.
    assert!(longest < text.len(), "one frame held {longest} bytes");
}

#[tokio::test]
async fn a_paused_page_cannot_read_a_long_text_after_sharing_ends() {
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;

    let server = server().await;
    let owner = server.user("anna", &EDITOR).await;
    let reader = server.user("bert", &EDITOR).await;
    let text = "Marlowe Street ".repeat(10_000);
    let file = NewFile {
        text: text.clone(),
        ..Default::default()
    };
    let document = NewDocument {
        file,
        ..owned(owner.id)
    };
    let id = insert_document(&server, document).await;
    let share = |users: &[i64]| json!({"set_permissions": grants(users, &[])});
    owner
        .send("PATCH", &path(id), share(&[reader.id]))
        .await
        .ok();
    assert_eq!(reader.get(DOCUMENTS).await.results()[0]["content"], text);
    let request = Request::get(DOCUMENTS)
        .header("host", "depaper.test")
        .header("authorization", format!("Token {}", reader.token))
        .body(Body::empty())
        .unwrap();
    let response = server.raw(request).await;
    assert_eq!(response.status(), StatusCode::OK);
    owner.send("PATCH", &path(id), share(&[])).await.ok();
    assert!(response.into_body().collect().await.is_err());
}

#[tokio::test]
async fn a_page_keeps_the_complete_stored_text_on_sqlite() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let text = "Marlowe\0Street";
    let file = NewFile {
        text: text.into(),
        ..Default::default()
    };
    let id = insert_document(
        &server,
        NewDocument {
            file,
            ..Default::default()
        },
    )
    .await;
    assert_eq!(admin.get(&path(id)).await.ok()["content"], text);
    assert_eq!(admin.get(DOCUMENTS).await.results()[0]["content"], text);
}

#[tokio::test]
async fn a_paused_page_cannot_read_after_the_administrator_is_disabled() {
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;

    let server = server().await;
    let admin = server.superuser("admin").await;
    let _other = server.superuser("other").await;
    let file = NewFile {
        text: "Marlowe Street ".repeat(10_000),
        ..Default::default()
    };
    insert_document(
        &server,
        NewDocument {
            file,
            ..Default::default()
        },
    )
    .await;
    let request = Request::get(DOCUMENTS)
        .header("host", "depaper.test")
        .header("authorization", format!("Token {}", admin.token))
        .body(Body::empty())
        .unwrap();
    let response = server.raw(request).await;
    assert_eq!(response.status(), StatusCode::OK);
    let disabled = depaper_core::UserInput {
        is_active: Some(false),
        ..Default::default()
    };
    server
        .test
        .change::<depaper_core::User>(admin.id, disabled)
        .await;
    assert!(response.into_body().collect().await.is_err());
}

#[tokio::test]
async fn a_text_belongs_to_a_version() {
    let server = server().await;
    let user = server.superuser("admin").await;
    let id = insert_document(&server, NewDocument::default()).await;
    let version = NewFile::default();
    version.insert_version(&server.test.database, id).await;
    let newest = json!({ "content": " newest\n" });
    let answer = user.send("PATCH", &path(id), newest).await;
    assert_eq!(answer.ok()["content"], "newest");
    let old = format!("{}?version={id}", path(id));
    let answer = user.send("PATCH", &old, json!({ "content": "" })).await;
    assert_eq!(answer.ok()["content"], "");
    let list = user.get(DOCUMENTS).await;
    assert_eq!(list.results()[0]["content"], "newest");
    assert_eq!(user.get(&old).await.json["content"], "");
}

/// The statement has the text twice, so it is larger than the request, which is
/// below the limit for JSON.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_text_that_is_too_long_for_mariadb_changes_nothing() {
    let server = Server::new(TestDatabase::create(System::MariaDb).await).await;
    let admin = server.superuser("admin").await;
    let id = insert_document(&server, NewDocument::default()).await;
    let before = admin.get(&path(id)).await;
    let text = "a line of a very long text\n".repeat(13_000_000 / 27);
    let change = json!({ "title": "changed", "content": text });
    let answer = admin.send("PATCH", &path(id), change).await;
    answer.refused(413);
    let detail = answer.json["detail"].as_str().unwrap();
    assert!(detail.contains("16777216"), "{detail}");
    assert_eq!(admin.get(&path(id)).await.ok(), before.ok());
}

/// The entry in the history has the old and the new text, and a line break needs
/// two bytes there.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn the_history_can_make_a_text_too_long_for_mariadb() {
    let server = Server::new(TestDatabase::create(System::MariaDb).await).await;
    let admin = server.superuser("admin").await;
    let id = insert_document(&server, NewDocument::default()).await;
    let change = |line: &str| json!({ "content": line.repeat(6_000_000 / line.len()) });
    for line in ["a long line of a text\n", "a\n"] {
        admin.send("PATCH", &path(id), change(line)).await.ok();
    }
    let before = admin.get(&path(id)).await;
    let answer = admin.send("PATCH", &path(id), change("b\n")).await;
    answer.refused(413);
    let detail = answer.json["detail"].as_str().unwrap();
    assert!(detail.contains("the old and the new text"), "{detail}");
    // The texts are too long to print them.
    assert!(admin.get(&path(id)).await.ok() == before.ok());
}

#[tokio::test]
async fn a_change_needs_the_right_for_the_document() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let id = insert_document(&server, owned(anna.id)).await;
    let title = || json!({ "title": "of Bert" });
    let share = async |view: &[i64], change: &[i64]| {
        let grants = json!({ "set_permissions": grants(view, change) });
        anna.send("PATCH", &path(id), grants).await.ok();
    };
    bert.send("PATCH", &path(id), title()).await.refused(404);
    bert.delete(&path(id)).await.refused(404);
    share(&[bert.id], &[]).await;
    bert.send("PATCH", &path(id), title()).await.refused(403);
    // The right comes before the content.
    let wrong = json!({ "title": null });
    bert.send("PATCH", &path(id), wrong).await.refused(403);
    share(&[], &[bert.id]).await;
    assert_eq!(
        bert.send("PATCH", &path(id), title()).await.ok()["title"],
        "of Bert"
    );
    let owner = |owner| json!({ "title": "again", "owner": owner });
    bert.send("PATCH", &path(id), owner(bert.id))
        .await
        .refused(403);
    assert_eq!(anna.get(&path(id)).await.json["title"], "of Bert");
    bert.send("PATCH", &path(id), owner(anna.id)).await.ok();
    bert.delete(&path(id)).await.refused(403);
    assert_eq!(anna.delete(&path(id)).await.status, StatusCode::NO_CONTENT);
    anna.send("PATCH", &path(id), title()).await.refused(404);
}

#[tokio::test]
async fn a_hidden_object_looks_like_a_missing_one() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let hidden = server
        .test
        .document_type("Secret", owned_by(Some(anna.id)))
        .await;
    let tag = depaper_core::TagInput {
        label: depaper_core::LabelInput {
            name: Some("Secret".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    let owner = owned_by(Some(anna.id));
    let tag = server
        .test
        .archive
        .create::<depaper_core::Tag>(&server.test.system, tag, owner);
    let tag = tag.await.unwrap().shown().unwrap().object.label.id;
    let document = NewDocument {
        document_type: Some(hidden),
        tags: vec![tag],
        ..Default::default()
    };
    let id = insert_document(&server, NewDocument::default()).await;
    let with_them = insert_document(&server, document).await;
    for (field, hidden, missing) in [
        ("document_type", json!(hidden), json!(999)),
        ("tags", json!([tag]), json!([999])),
    ] {
        let mut texts = Vec::new();
        for value in [&hidden, &missing] {
            let answer = bert.send("PATCH", &path(id), json!({ field: value })).await;
            answer.wrong(&[field]);
            let number = value.as_i64().or(value[0].as_i64()).unwrap().to_string();
            texts.push(answer.text.replace(&number, "?"));
        }
        assert_eq!(texts[0], texts[1]);
        // What is there already stays.
        let answer = bert
            .send("PATCH", &path(with_them), json!({ field: hidden }))
            .await;
        assert_eq!(answer.ok()[field], hidden);
    }
    // Bert does not know about the tag, so he does not remove it.
    let answer = bert
        .send("PATCH", &path(with_them), json!({ "tags": [] }))
        .await;
    assert_eq!(answer.ok()["tags"], json!([tag]));
}

#[tokio::test]
async fn a_user_without_the_right_to_view_gets_only_the_id() {
    let server = server().await;
    let anna = server.user("anna", &["change_document"]).await;
    let id = insert_document(&server, NewDocument::default()).await;
    let answer = anna.send("PATCH", &path(id), json!({ "title": "x" })).await;
    assert_eq!(answer.ok(), &json!({ "id": id }));
    anna.get(&path(id)).await.refused(403);
    let root = format!("{}root/", path(id));
    anna.get(&root).await.refused(403);
}

#[tokio::test]
async fn a_form_repeats_the_field_of_a_list() {
    let server = server().await;
    let user = server.superuser("admin").await;
    let (one, two) = (
        server.test.tag("one", None).await,
        server.test.tag("two", None).await,
    );
    let document = NewDocument {
        archive_serial_number: Some(5),
        ..Default::default()
    };
    let id = insert_document(&server, document).await;
    let form = format!("title=New&tags={one}&tags={two}&archive_serial_number=");
    let request = user.request("PATCH", &path(id));
    let answer = request.content("application/x-www-form-urlencoded", &form);
    let answer = answer.send().await;
    assert_eq!(answer.ok()["tags"], json!([one, two]));
    assert_eq!(answer.json["title"], "New");
    assert_eq!(answer.json["archive_serial_number"], Value::Null);
}

#[tokio::test]
async fn the_history_has_the_address_of_the_client() {
    let server = server().await;
    let user = server.superuser("admin").await;
    let id = insert_document(&server, NewDocument::default()).await;
    let request = user
        .request("PATCH", &path(id))
        .json(&json!({ "title": "New" }));
    request.from("192.0.2.7").send().await.ok();
    let history = server.test.history(id).await;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].actor_id, Some(user.id));
    assert_eq!(history[0].remote_address.as_deref(), Some("192.0.2.7"));
    assert_eq!(history[0].changes(), json!({ "title": ["Letter", "New"] }));
}

/// The number is on the paper original, so it counts for all users.
#[tokio::test]
async fn the_next_serial_number_is_above_all_others() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let ben = server.user("ben", &["view_document"]).await;
    let next = async |user: &common::User<'_>| {
        let answer = user.get("/api/documents/next_asn/").await;
        answer.ok().as_i64().unwrap()
    };
    let change = async |id: i64, number: Value| {
        let change = json!({ "archive_serial_number": number });
        admin.send("PATCH", &path(id), change).await
    };
    assert_eq!(next(&admin).await, 1);
    let of_admin = || NewDocument {
        owner: Some(admin.id),
        ..Default::default()
    };
    let first = insert_document(&server, of_admin()).await;
    let second = insert_document(&server, of_admin()).await;
    change(first, json!(0)).await.ok();
    assert_eq!(next(&admin).await, 1);
    change(first, json!(41)).await.ok();
    assert_eq!([next(&admin).await, next(&ben).await], [42, 42]);
    change(first, json!(5)).await.ok();
    change(second, json!(100)).await.ok();
    assert_eq!([next(&admin).await, next(&ben).await], [101, 101]);

    let field = "archive_serial_number";
    change(second, json!(5)).await.wrong(&[field]);
    for wrong in [json!(-1), json!(4_294_967_296_i64), json!("abc"), json!("")] {
        change(second, wrong).await.wrong(&[field]);
    }
    assert_eq!(admin.get(&path(second)).await.ok()[field], 100);

    // The highest number stays taken in the trash, and is free after it.
    admin.delete(&path(second)).await;
    assert_eq!(next(&admin).await, 101);
    let refused = change(first, json!(100)).await;
    refused.wrong(&[field]);
    assert!(refused.text.contains("in the trash"), "{}", refused.text);
    let empty = json!({ "action": "empty" });
    admin.send("POST", "/api/trash/", empty).await.ok();
    assert_eq!(next(&admin).await, 6);
    change(first, json!(100)).await.ok();
    // Nobody can store the number after the last possible one.
    change(first, json!(4_294_967_295_i64)).await.ok();
    let number = next(&admin).await;
    assert_eq!(number, 4_294_967_296);
    change(first, json!(number)).await.wrong(&[field]);

    let path = "/api/documents/next_asn/";
    server.get(path).send().await.refused(401);
    let nobody = server.user("nobody", &["change_document"]).await;
    nobody.get(path).await.refused(403);
}
