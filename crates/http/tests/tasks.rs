//! The records of background work as a client sees them, in version 10 and in
//! the form of version 9.

mod common;

use common::{Answer, NewDocument, NewFile, Server, TestDatabase, User, insert};
use depaper_core::{TaskKind, UserInput};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

const PATH: &str = "/api/tasks/";
const OLD: &str = "application/json; version=9";
/// 2026-01-01T00:00:00Z
const NEW_YEAR: i64 = 1_767_225_600_000_000;
const SECOND: i64 = 1_000_000;

/// An import that ended with success. Tests change what they need.
struct Row {
    owner: Option<i64>,
    kind: &'static str,
    trigger: &'static str,
    status: &'static str,
    created_at: i64,
    file: &'static str,
    result: Option<Value>,
    document: Option<i64>,
    duplicate_of: Option<i64>,
    duplicate_file: Option<i64>,
}

impl Default for Row {
    fn default() -> Self {
        Self {
            owner: None,
            kind: "consume_file",
            trigger: "api_upload",
            status: "success",
            created_at: NEW_YEAR,
            file: "Größe.pdf",
            result: None,
            document: None,
            duplicate_of: None,
            duplicate_file: None,
        }
    }
}

impl Row {
    fn new_document(owner: i64, document: i64) -> Self {
        Self {
            owner: Some(owner),
            result: Some(json!({ "document_id": document })),
            document: Some(document),
            ..Default::default()
        }
    }

    fn duplicate(owner: i64, document: i64, in_trash: bool) -> Self {
        let message = "Größe.pdf: The archive has this file already.";
        Self {
            owner: Some(owner),
            status: "failure",
            result: Some(json!({
                "duplicate_of": document,
                "duplicate_in_trash": in_trash,
                "error_message": message,
            })),
            duplicate_of: Some(document),
            duplicate_file: Some(document),
            ..Default::default()
        }
    }

    fn failure(owner: Option<i64>, message: &str) -> Self {
        Self {
            owner,
            status: "failure",
            result: Some(json!({ "error_type": "File", "error_message": message })),
            ..Default::default()
        }
    }

    async fn insert(self, server: &Server, id: i64) {
        let mut connection = server.test.database.connection().await.unwrap();
        let has_begun = self.status != "pending";
        let has_ended = has_begun && self.status != "started";
        let message = self
            .result
            .as_ref()
            .and_then(|result| result["error_message"].as_str());
        let time = |is_there: bool, seconds| is_there.then_some(self.created_at + seconds * SECOND);
        let input = json!({ "filename": self.file, "mime_type": "application/pdf" });
        let values: [(&'static str, Expr); 18] = [
            ("id", id.into()),
            ("task_id", format!("task-{id}").into()),
            ("kind", self.kind.into()),
            ("trigger_source", self.trigger.into()),
            ("status", self.status.into()),
            ("created_at", self.created_at.into()),
            ("started_at", time(has_begun, 2).into()),
            ("finished_at", time(has_ended, 5).into()),
            ("duration_seconds", has_ended.then_some(3.0).into()),
            ("wait_seconds", has_begun.then_some(2.0).into()),
            ("input", input.to_string().into()),
            ("file_name_fold", self.file.to_lowercase().into()),
            ("message_fold", message.map(str::to_lowercase).into()),
            (
                "result",
                self.result.map(|result| result.to_string()).into(),
            ),
            ("document_id", self.document.into()),
            ("duplicate_of_id", self.duplicate_of.into()),
            ("duplicate_file_id", self.duplicate_file.into()),
            ("owner_id", self.owner.into()),
        ];
        let rest = [("attempt", 1.into()), ("is_acknowledged", false.into())];
        insert(
            &mut connection,
            "depaper_tasks",
            values.into_iter().chain(rest),
        )
        .await;
    }
}

async fn document(server: &Server, title: &str, owner: Option<i64>) -> i64 {
    let document = NewDocument {
        owner,
        ..NewDocument::titled(title)
    };
    document.insert(&server.test.database).await
}

fn in_berlin(time: i64) -> String {
    let berlin = TimeZone::get("Europe/Berlin").unwrap();
    let time = Timestamp::from_microsecond(time).unwrap();
    let offset = berlin.to_offset(time);
    time.display_with_offset(offset).to_string()
}

async fn ids(user: &User<'_>, query: &str) -> Vec<i64> {
    user.get(&format!("{PATH}{query}")).await.ids()
}

async fn old(user: &User<'_>, path: &str) -> Answer {
    user.request("GET", path).header("accept", OLD).send().await
}

const READER: [&str; 3] = [
    "view_paperlesstask",
    "change_paperlesstask",
    "view_document",
];

on_every_system! {
    async fn file_check_results_follow_the_current_statistics_permission(database: TestDatabase) {
        let server = Server::new(database).await;
        let admin = server.superuser("admin").await;
        let watcher = server.user("watcher", &["view_paperlesstask", "view_global_statistics"]).await;
        let reader = server.user("reader", &READER).await;
        let staff = server.user("staff", &READER).await;
        let promote = UserInput { is_staff: Some(true), ..Default::default() };
        server.test.change::<depaper_core::User>(staff.id, promote).await;
        let counts = json!({
            "documents_checked": 157,
            "documents_with_errors": 2,
            "documents_with_warnings": 3,
            "documents_with_information": 4,
            "global_warnings": 5,
        });
        let mut failure = counts.clone();
        let message = "157 documents checked. The log names each problem.";
        failure["error_type"] = json!("SanityCheckFailed");
        failure["error_message"] = json!(message);
        for (id, status, result) in [(1, "success", &counts), (2, "failure", &failure)] {
            Row {
                trigger: "scheduled", kind: "sanity_check", status, file: "",
                result: Some(result.clone()), ..Default::default()
            }.insert(&server, id).await;
        }
        let path = "/api/tasks/2/";
        let search = "/api/tasks/?result=157";
        for user in [&admin, &watcher] {
            let list = user.get(PATH).await;
            assert_eq!(list.results()[1]["result_data"], counts);
            assert_eq!(user.get(path).await.ok()["result_data"], failure);
            assert_eq!(old(user, path).await.ok()["result"], message);
            assert_eq!(user.get(search).await.ids(), [2]);
            assert_eq!(old(user, search).await.ok()[0]["id"], 2);
        }

        let remove = UserInput { permissions: Some(READER.map(String::from).into()), ..Default::default() };
        server.test.change::<depaper_core::User>(watcher.id, remove).await;
        for user in [&reader, &staff, &watcher] {
            let list = user.get(PATH).await;
            assert_eq!(list.ids(), [2, 1]);
            assert_eq!(list.results()[0]["status"], "failure");
            assert_eq!(list.results()[1]["status"], "success");
            assert!(list.results().iter().all(|task| task["result_data"].is_null()));
            assert_eq!(user.get(path).await.ok()["result_data"], Value::Null);
            assert_eq!(old(user, path).await.ok()["result"], Value::Null);
            let previous = old(user, PATH).await;
            assert_eq!(previous.ok()[0]["status"], "FAILURE");
            assert!(!previous.text.contains("157"));
            assert!(user.get(search).await.ids().is_empty());
            assert_eq!(*old(user, search).await.ok(), json!([]));
            let found = user.get("/api/tasks/status_counts/?result=157").await;
            assert_eq!(found.ok()["all"], 0);
            let filter = json!({ "all": true, "filters": { "result": "157" } });
            let seen = user.send("POST", "/api/tasks/acknowledge/", filter).await;
            assert_eq!(seen.ok()["result"], 0);
        }
        // The check is still available in full to an administrator.
        assert_eq!(admin.get(path).await.ok()["result_data"], failure);
    }

    async fn only_the_scan_sender_and_admin_can_download_an_original(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let bert = server.user("bert", &READER).await;
        let admin = server.superuser("admin").await;
        let folder = server.folder.path().join("media/documents/depaper-scans");
        std::fs::create_dir_all(&folder).unwrap();
        let data = b"the exact bytes of the synthetic scan";
        let checksum = depaper_storage::StoredFile::copy_from(&mut data.as_slice(), &mut std::io::sink()).unwrap().sha256;
        for (id, owner) in [(1, Some(ada.id)), (2, None), (3, Some(ada.id))] {
            Row::failure(owner, "No pages to import.").insert(&server, id).await;
            let stored = format!("00000000-0000-4000-8000-{id:012}");
            std::fs::write(folder.join(&stored), data).unwrap();
            let mut connection = server.test.database.connection().await.unwrap();
            let row: [(&str, Expr); 5] = [
                ("sender_id", owner.filter(|_|id==1).into()),
                ("task_id", id.into()), ("storage_id", stored.into()),
                ("checksum", checksum.clone().into()), ("parts", 0.into())
            ];
            insert(&mut connection, "depaper_scan_sources", row).await;
        }
        let path = "/api/tasks/1/original/";
        server.get(path).send().await.refused(401);
        bert.get(path).await.refused(404);
        ada.get("/api/tasks/2/original/").await.refused(404);
        // A workflow chose Ada as the audience for this folder import.
        ada.get("/api/tasks/3/original/").await.refused(404);
        ada.get("/api/tasks/9/original/").await.refused(404);
        for answer in [ada.get(path).await, admin.get(path).await, admin.get("/api/tasks/2/original/").await] {
            assert_eq!(answer.status, 200);
            assert_eq!(answer.content, data);
            assert!(answer.header("content-disposition").starts_with("attachment"));
            assert!(answer.header("cache-control").contains("no-store"));
        }
        std::fs::write(folder.join("00000000-0000-4000-8000-000000000001"), b"another file").unwrap();
        let changed = ada.get(path).await;
        assert_ne!(changed.status, 200);
        assert_ne!(changed.content, b"another file");
    }

    async fn both_versions_have_their_form(database: TestDatabase) {
        let server = Server::with(database, &[("PAPERLESS_TIME_ZONE", "Europe/Berlin")]).await;
        let ada = server.user("ada", &READER).await;
        let new = document(&server, "Letter", Some(ada.id)).await;
        Row::new_document(ada.id, new).insert(&server, 1).await;
        Row::duplicate(ada.id, new, false).insert(&server, 2).await;
        Row { status: "pending", owner: Some(ada.id), kind: "sanity_check", trigger: "scheduled",
              ..Default::default() }.insert(&server, 3).await;

        let first = ada.get("/api/tasks/1/").await;
        let expected = json!({
            "id": 1,
            "task_id": "task-1",
            "task_type": "consume_file",
            "task_type_display": "Consume File",
            "trigger_source": "api_upload",
            "trigger_source_display": "API Upload",
            "status": "success",
            "status_display": "Success",
            "date_created": "2026-01-01T01:00:00+01:00",
            "date_started": "2026-01-01T01:00:02+01:00",
            "date_done": "2026-01-01T01:00:05+01:00",
            "duration_seconds": 3.0,
            "wait_time_seconds": 2.0,
            "input_data": { "filename": "Größe.pdf", "mime_type": "application/pdf" },
            "result_data": { "document_id": new },
            "related_document_ids": [new],
            "acknowledged": false,
            "owner": ada.id,
        });
        assert_eq!(*first.ok(), expected);
        let list = ada.get(PATH).await;
        assert_eq!(list.ok()["count"], 3);
        assert_eq!(list.ids(), [3, 2, 1]);
        assert_eq!(list.results()[2], expected);
        assert_eq!(list.results()[1]["related_document_ids"], json!([new]));
        assert_eq!(list.results()[0]["related_document_ids"], json!([]));
        assert_eq!(list.results()[0]["result_data"], Value::Null);

        let list = old(&ada, PATH).await;
        let list = list.ok().as_array().unwrap();
        let expected = json!({
            "id": 1,
            "task_id": "task-1",
            "task_name": "consume_file",
            "task_file_name": "Größe.pdf",
            "type": "manual_task",
            "status": "SUCCESS",
            "date_created": "2026-01-01T01:00:00+01:00",
            "date_done": "2026-01-01T01:00:05+01:00",
            "result": format!("Success. New document id {new} created"),
            "related_document": new,
            "duplicate_documents": [],
            "acknowledged": false,
            "owner": ada.id,
        });
        assert_eq!(list[2], expected);
        assert_eq!(*old(&ada, "/api/tasks/1/").await.ok(), expected);
        let duplicate = &list[1];
        assert_eq!(duplicate["status"], "FAILURE");
        assert_eq!(duplicate["related_document"], new);
        let expected = json!([{ "id": new, "title": "Letter", "deleted_at": null }]);
        assert_eq!(duplicate["duplicate_documents"], expected);
        assert_eq!(list[0]["task_name"], "check_sanity");
        assert_eq!(list[0]["type"], "scheduled_task");
        assert_eq!(list[0]["result"], Value::Null);
    }

    async fn filters_find_tasks(database: TestDatabase) {
        let server = Server::new(database).await;
        let admin = server.superuser("admin").await;
        let new = document(&server, "Letter", None).await;
        let rows = [
            Row::new_document(admin.id, new),
            Row { file: "photo.jpeg", trigger: "web_ui", ..Row::failure(None, "photo.jpeg: It is DAMAGED") },
            Row { status: "pending", trigger: "folder_consume", created_at: NEW_YEAR + SECOND, ..Default::default() },
            Row { status: "started", kind: "train_classifier", trigger: "scheduled", file: "", ..Default::default() },
            Row { status: "revoked", kind: "sanity_check", trigger: "system", file: "", ..Default::default() },
            Row { file: "100%.pdf", ..Row::duplicate(admin.id, new, false) },
        ];
        for (id, row) in (1..).zip(rows) {
            row.insert(&server, id).await;
        }
        for (query, expected) in [
            ("task_id=task-2", &[2][..]),
            ("task_id=unknown", &[]),
            ("task_id=%00", &[]),
            ("task_type=sanity_check", &[5]),
            ("task_type=sanity_check&task_type=train_classifier", &[4, 5]),
            ("trigger_source=web_ui", &[2]),
            ("status=success", &[1]),
            ("status=success&status=failure", &[1, 2, 6]),
            ("is_complete=true", &[1, 2, 5, 6]),
            ("is_complete=false", &[3, 4]),
            ("acknowledged=false", &[1, 2, 3, 4, 5, 6]),
            ("acknowledged=true", &[]),
            ("date_created_after=2026-01-01T00:00:01Z", &[3]),
            ("date_created_before=2026-01-01T00:00:00Z", &[1, 2, 4, 5, 6]),
            ("date_done_before=2026-01-01T00:00:05Z", &[1, 2, 5, 6]),
            ("date_done_before=2026-01-01T00:00:04Z", &[]),
            ("name=PHOTO", &[2]),
            ("name=GR%C3%96SSE", &[]),
            ("name=gr%C3%B6%C3%9Fe", &[1, 3]),
            ("name=%25", &[6]),
            ("name=classifier", &[4]),
            ("name=upload", &[1, 6]),
            ("result=damaged", &[2]),
        ] {
            let mut found = ids(&admin, &format!("?{query}&ordering=date_created")).await;
            found.sort_unstable();
            assert_eq!(found, expected, "{query}");
        }
        assert_eq!(ids(&admin, &format!("?owner={}&ordering=status", admin.id)).await, [6, 1]);
        assert_eq!(ids(&admin, &format!("?result={new}&ordering=status")).await, [6, 1]);
        assert_eq!(ids(&admin, "?ordering=-date_done&page_size=1&status=started").await, [4]);
        for (query, field) in [
            ("status=SUCCESS", "status"),
            ("status=", "status"),
            ("task_type=nothing", "task_type"),
            ("trigger_source=manual_task", "trigger_source"),
            ("owner=abc", "owner"),
            ("date_created_after=garbage", "date_created_after"),
            ("date_done_before=garbage", "date_done_before"),
        ] {
            let answer = admin.get(&format!("{PATH}?{query}")).await;
            if query == "status=" {
                assert_eq!(answer.ok()["count"], 6);
            } else {
                answer.wrong(&[field]);
            }
        }
        for (query, expected) in [
            ("", &[1, 2, 3, 4, 5, 6][..]),
            ("status=SUCCESS", &[1]),
            ("status=success", &[1]),
            ("status=FAILURE&status=REVOKED", &[2, 5, 6]),
            ("task_id=task-2", &[2]),
            ("task_name=check_sanity", &[5]),
            ("type=manual_task", &[1, 2, 6]),
            ("type=auto_task", &[3, 5]),
            ("type=scheduled_task", &[4]),
            ("type=nothing", &[1, 2, 3, 4, 5, 6]),
            ("task_name=nothing", &[]),
            ("task_type=sanity_check", &[5]),
            ("trigger_source=web_ui&is_complete=true&name=photo", &[2]),
        ] {
            let list = old(&admin, &format!("{PATH}?{query}")).await;
            let list = list.ok().as_array().unwrap();
            let mut found: Vec<_> = list.iter().map(|task| task["id"].as_i64().unwrap()).collect();
            found.sort_unstable();
            assert_eq!(found, expected, "version 9: {query}");
        }
    }

    async fn a_user_sees_and_acknowledges_own_tasks_and_those_of_nobody(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let bert = server.user("bert", &READER).await;
        let admin = server.superuser("admin").await;
        for (id, owner) in [(1, Some(ada.id)), (2, Some(bert.id)), (3, None), (4, Some(ada.id))] {
            Row { owner, ..Default::default() }.insert(&server, id).await;
        }
        assert_eq!(ids(&ada, "").await, [4, 3, 1]);
        assert_eq!(ids(&bert, "").await, [3, 2]);
        assert_eq!(ids(&admin, "").await, [4, 3, 2, 1]);
        ada.get("/api/tasks/2/").await.refused(404);

        let path = "/api/tasks/acknowledge/";
        for json in [json!({}), json!({ "tasks": [1], "all": true }), json!({ "all": false })] {
            ada.send("POST", path, json).await.wrong(&["non_field_errors"]);
        }
        for tasks in [json!([1, 2]), json!([1, 4711]), json!([1, 1]), json!("a"), json!([null])] {
            ada.send("POST", path, json!({ "tasks": tasks })).await.wrong(&["tasks"]);
        }
        assert_eq!(ids(&ada, "?acknowledged=true").await, [0; 0]);
        let answer = ada.send("POST", path, json!({ "tasks": [1, 3] })).await;
        assert_eq!(*answer.ok(), json!({ "result": 2 }));
        assert_eq!(ids(&ada, "?acknowledged=true").await, [3, 1]);
        let answer = ada.send("POST", path, json!({ "all": true })).await;
        assert_eq!(*answer.ok(), json!({ "result": 1 }));
        assert_eq!(ids(&admin, "?acknowledged=false").await, [2]);

        let carl = server.user("carl", &["view_paperlesstask"]).await;
        carl.send("POST", path, json!({ "all": true })).await.refused(403);
        let dora = server.user("dora", &["view_document"]).await;
        dora.get(PATH).await.refused(403);
        dora.get("/api/tasks/3/").await.refused(403);
    }

    async fn cancellation_is_limited_to_waiting_readings_and_their_owners(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let bert = server.user("bert", &READER).await;
        for (id, owner, kind, status) in [
                (1, ada.id, "reprocess_document", "pending"),
                (2, ada.id, "reprocess_document", "started"),
                (3, bert.id, "reprocess_document", "pending"),
                (4, ada.id, "consume_file", "pending"),
        ] {
            Row { owner: Some(owner), kind, status, ..Default::default() }.insert(&server, id).await;
        }
        let path = "/api/tasks/cancel/";
        {
            let answer = ada.send("POST", path, json!({"tasks": [3, 4]})).await;
            assert_eq!(*answer.ok(), json!({"canceled": 0}));
            ada.send("POST", path, json!({"all": true, "everyone": true})).await.refused(403);
            let answer = ada.send("POST", path, json!({"all": true})).await;
            assert_eq!(*answer.ok(), json!({"canceled": 1}));
        }
        let admin = server.superuser("admin").await;
        assert_eq!(ids(&admin, "?status=revoked").await, [1]);
        assert_eq!(ids(&admin, "?status=started").await, [2]);
        let answer = admin.send("POST", path, json!({"all": true, "everyone": true})).await;
        assert_eq!(*answer.ok(), json!({"canceled": 1}));
        assert_eq!(ids(&admin, "?status=pending").await, [4]);
    }

    /// A person agrees to dismiss what a list shows. Everything else stays, also what ends
    /// after that.
    async fn only_the_tasks_of_the_filters_are_acknowledged(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let bert = server.user("bert", &READER).await;
        let mail = |created_at| Row {
            kind: "mail_fetch", file: "", created_at, ..Default::default()
        };
        let rows = [
            Row { owner: Some(ada.id), ..Default::default() },
            Row::failure(Some(ada.id), "Größe.pdf: It is damaged"),
            Row { status: "started", ..Default::default() },
            mail(NEW_YEAR),
            mail(NEW_YEAR + SECOND),
            Row { owner: Some(bert.id), ..Default::default() },
        ];
        for (id, row) in (1..).zip(rows) {
            row.insert(&server, id).await;
        }
        // An old installation can have a task that ended at an unknown time.
        server.test.sql("UPDATE depaper_tasks SET finished_at = NULL WHERE id = 1").await;
        assert_eq!(ids(&ada, "?date_done_before=1970-01-01T00:00:00Z").await, [1]);
        // A client takes the end of the newest task for `date_done_before`.
        for (order, expected) in [("-date_done", [5, 2, 4, 1]), ("date_done", [2, 4, 5, 1])] {
            let query = format!("?is_complete=true&ordering={order}");
            assert_eq!(ids(&ada, &query).await, expected, "{order}");
        }
        let path = "/api/tasks/acknowledge/";
        let matching = |filters: Value| json!({ "all": true, "filters": filters });
        for (json, field) in [
            (json!({ "tasks": [1], "filters": {} }), "filters"),
            (json!({ "filters": {} }), "non_field_errors"),
            (matching(json!([])), "filters"),
            // An ignored filter would dismiss what the user does not mean.
            (matching(json!({ "task_kind": "mail_fetch" })), "task_kind"),
            (matching(json!({ "task_type": "" })), "task_type"),
            (matching(json!({ "status": "gone" })), "status"),
            (matching(json!({ "status": ["failure", "gone"] })), "status"),
            (matching(json!({ "status": ["failure", 1] })), "status"),
            (matching(json!({ "name": ["a", "b"] })), "name"),
            // Version 9 has these names and words.
            (matching(json!({ "type": "auto_task" })), "type"),
            (matching(json!({ "task_name": "consume_file" })), "task_name"),
            (matching(json!({ "status": "FAILURE" })), "status"),
        ] {
            ada.send("POST", path, json).await.wrong(&[field]);
        }
        assert_eq!(ids(&ada, "?acknowledged=true").await, [0; 0]);

        // A list ignores an unknown word there. Here, it would mean every task.
        for filters in [json!({ "type": "mail_fetch" }), json!({ "type": ["auto_task", "x"] })] {
            let request = ada.request("POST", path).header("accept", OLD).json(&matching(filters));
            request.send().await.wrong(&["type"]);
        }
        assert_eq!(ids(&ada, "?acknowledged=true").await, [0; 0]);

        let seen = async |filters: Value| {
            let answer = ada.send("POST", path, matching(filters)).await;
            answer.ok()["result"].clone()
        };
        let mails = json!({ "task_type": "mail_fetch", "date_done_before": "2026-01-01T00:00:05Z" });
        assert_eq!(seen(mails.clone()).await, 1);
        assert_eq!(seen(mails).await, 0);
        assert_eq!(ids(&ada, "?acknowledged=true").await, [4]);
        let failures = json!({ "status": ["failure", "revoked"], "name": "größe" });
        assert_eq!(seen(failures).await, 1);
        assert_eq!(seen(json!({ "is_complete": true, "name": "größe" })).await, 1);
        assert_eq!(ids(&ada, "?acknowledged=false").await, [5, 3]);
        assert_eq!(ids(&bert, "?acknowledged=false").await, [5, 6, 3]);
        assert_eq!(seen(json!({})).await, 2);
        assert_eq!(ids(&bert, "?acknowledged=false").await, [6]);
    }

    async fn a_task_tells_nothing_about_a_hidden_document(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let bert = server.user("bert", &READER).await;
        let hidden = document(&server, "Secret of Bert", Some(bert.id)).await;
        Row::duplicate(ada.id, hidden, false).insert(&server, 1).await;
        // Nobody has this task. The new document got an owner later.
        let of_nobody = Row { owner: None, file: "secret.pdf", ..Row::new_document(0, hidden) };
        of_nobody.insert(&server, 2).await;

        let one = ada.get("/api/tasks/1/").await;
        let expected = json!({ "error_message": "Größe.pdf: The archive has this file already." });
        assert_eq!(one.ok()["result_data"], expected);
        assert_eq!(one.ok()["related_document_ids"], json!([]));
        assert_eq!(one.ok()["input_data"]["filename"], "Größe.pdf");
        let two = ada.get("/api/tasks/2/").await;
        assert_eq!(two.ok()["input_data"], json!({}));
        assert_eq!(two.ok()["result_data"], Value::Null);
        assert_eq!(two.ok()["related_document_ids"], json!([]));
        for id in [1, 2] {
            let answer = old(&ada, &format!("/api/tasks/{id}/")).await;
            answer.ok();
            assert_eq!(answer.json["related_document"], Value::Null);
            assert_eq!(answer.json["duplicate_documents"], json!([]));
            for word in ["ecret", &format!("id {hidden}")] {
                assert!(!answer.text.contains(word), "{}", answer.text);
            }
        }
        for query in ["name=secret", &format!("result={hidden}")] {
            assert_eq!(ids(&ada, &format!("?{query}")).await, [0; 0], "{query}");
        }
        assert_eq!(ids(&bert, "?name=secret").await, [2]);
        assert_eq!(ids(&bert, &format!("?result={hidden}")).await, [2]);
        let sentence = format!("Success. New document id {hidden} created");
        assert_eq!(old(&bert, "/api/tasks/2/").await.ok()["result"], sentence);
    }

    async fn a_task_says_in_the_language_of_the_reader_what_is_missing(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let bert = server.user("bert", &READER).await;
        let own = document(&server, "Letter", Some(ada.id)).await;
        let result = json!({
            "document_id": own,
            "missing": [
                { "kind": "notes_only_in_text" },
                { "kind": "words", "count": 60, "names": ["Secretword", "Other"] },
                { "kind": "from_the_future" },
            ],
        });
        let task = Row { owner: None, result: Some(result), ..Row::new_document(0, own) };
        task.insert(&server, 1).await;
        let missing = async |user: &User<'_>, language: &str| {
            let call = user.request("GET", "/api/tasks/1/").header("accept-language", language);
            call.send().await.ok()["result_data"]["missing"].clone()
        };
        assert_eq!(
            missing(&ada, "en").await,
            json!([
                "The notes are only in the text, and not on the pages.",
                "60 words of the file are neither in the text nor on a page: Secretword, Other, ...",
            ])
        );
        let german = missing(&ada, "de").await;
        assert_eq!(german[0], "Die Notizen stehen nur im Text und nicht auf den Seiten.");
        // The words are those of the document.
        assert_eq!(missing(&bert, "en").await, Value::Null);
        assert_eq!(ids(&ada, "?result=secretword").await, [0; 0]);
        old(&ada, "/api/tasks/1/").await.ok();
    }

    /// The uploader still sees the task when the document is gone.
    async fn the_words_of_a_document_go_with_it(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let admin = server.superuser("admin").await;
        let own = document(&server, "Letter", Some(admin.id)).await;
        let other = document(&server, "Bill", Some(admin.id)).await;
        let version = NewFile::default().insert_version(&server.test.database, own).await;
        let words = json!([{ "kind": "words", "count": 1, "names": ["Secretword"] }]);
        for (id, file) in [(1, own), (2, version), (3, other)] {
            let result = json!({ "document_id": file, "missing": words });
            let task = Row { result: Some(result), ..Row::new_document(ada.id, file) };
            task.insert(&server, id).await;
        }
        let stored = async || {
            let mut connection = server.test.database.connection().await.unwrap();
            let results = Query::select()
                .columns(["id", "result"].map(Alias::new))
                .from(Alias::new("depaper_tasks"))
                .and_where(Expr::col(Alias::new("kind")).eq("consume_file"))
                .and_where(Expr::col(Alias::new("result")).like("%Secretword%"))
                .order_by(Alias::new("id"), Order::Asc)
                .take();
            let results: Vec<(i64, String)> = connection.fetch_all(&results).await.unwrap();
            results.into_iter().map(|(id, _)| id).collect::<Vec<_>>()
        };
        let empty = async |path: String, id: i64| {
            assert!(admin.delete(&path).await.status.is_success(), "{path}");
            let emptied = json!({ "action": "empty", "documents": [id] });
            admin.send("POST", "/api/trash/", emptied).await.ok();
        };

        let path = format!("/api/documents/{own}/");
        assert_eq!(stored().await, [1, 2, 3]);
        empty(format!("{path}versions/{version}/"), version).await;
        assert_eq!(stored().await, [1, 3]);
        empty(path, own).await;
        assert_eq!(stored().await, [3]);
        for id in [1, 2, 3] {
            let answer = ada.get(&format!("/api/tasks/{id}/")).await;
            assert!(!answer.ok().to_string().contains("Secretword"), "{}", answer.text);
        }
        let task = ada.get("/api/tasks/1/").await;
        assert_eq!(task.ok()["result_data"], json!({ "document_id": own }));
    }

    async fn a_shared_document_does_not_open_a_trashed_version(database: TestDatabase) {
        let server = Server::new(database).await;
        let anna = server.superuser("anna").await;
        let ben = server.user("ben", &READER).await;
        let id = document(&server, "Invoice", Some(anna.id)).await;
        let path = format!("/api/documents/{id}/");
        let body = json!({"set_permissions": common::grants(&[ben.id], &[])});
        anna.send("PATCH", &path, body).await.ok();
        let version = NewFile::default().insert_version(&server.test.database, id).await;
        let remove = format!(
            "UPDATE depaper_document_files SET deleted_at = 1700000000000000 WHERE id = {version}; \
             UPDATE depaper_documents SET current_file_id = {id} WHERE id = {id}"
        );
        server.test.sql(&remove).await;
        let mut row = Row::duplicate(ben.id, id, true);
        // The task relates to the file that matched. The API names its document.
        row.duplicate_file = Some(version);
        row.insert(&server, 102).await;
        let task = "/api/tasks/102/";
        let current = ben.get(task).await;
        assert_eq!(current.ok()["related_document_ids"], json!([]));
        assert!(current.ok()["result_data"].get("duplicate_of").is_none());
        assert_eq!(old(&ben, task).await.ok()["related_document"], Value::Null);
        assert!(!ids(&ben, &format!("?result={version}")).await.contains(&102));
        assert!(!ids(&ben, &format!("?result={id}")).await.contains(&102));
        assert_eq!(old(&anna, task).await.ok()["related_document"], id);
        let mut legacy = Row::duplicate(ben.id, id, true);
        legacy.duplicate_file = None;
        legacy.insert(&server, 103).await;
        assert_eq!(old(&ben, "/api/tasks/103/").await.ok()["related_document"], Value::Null);
        let restore = format!("UPDATE depaper_document_files SET deleted_at = NULL WHERE id = {version}");
        server.test.sql(&restore).await;
        assert_eq!(old(&ben, task).await.ok()["related_document"], id);
        assert_eq!(ben.get(task).await.ok()["result_data"]["duplicate_in_trash"], false);
        assert!(!old(&ben, task).await.text.contains("Restore it"));
        assert!(ids(&ben, &format!("?result={id}")).await.contains(&102));
        assert!(!ids(&ben, &format!("?result={version}")).await.contains(&102));
        // A later merge can move the matched file into another shared document.
        let other = document(&server, "Other", Some(anna.id)).await;
        let body = json!({"set_permissions": common::grants(&[ben.id], &[])});
        anna.send("PATCH", &format!("/api/documents/{other}/"), body).await.ok();
        server.test.sql(&format!(
            "UPDATE depaper_document_files SET document_id = {other} WHERE id = {version}"
        )).await;
        assert_eq!(old(&ben, task).await.ok()["related_document"], Value::Null);
        assert!(!ids(&ben, &format!("?result={id}")).await.contains(&102));
        server.test.sql(&format!("DELETE FROM depaper_document_files WHERE id = {version}")).await;
        assert_eq!(old(&ben, task).await.ok()["related_document"], Value::Null);
        assert_eq!(old(&anna, task).await.ok()["related_document"], id);
        assert!(ids(&anna, &format!("?result={id}")).await.contains(&102));
    }

    async fn a_grant_does_not_open_the_owners_trash(database: TestDatabase) {
        let server = Server::new(database).await;
        let admin = server.superuser("anna").await;
        let ben = server.user("ben", &READER).await;
        let id = document(&server, "Hidden title", Some(admin.id)).await;
        let path = format!("/api/documents/{id}/");
        let body = json!({"set_permissions": common::grants(&[ben.id], &[])});
        admin.send("PATCH", &path, body).await.ok();
        assert!(admin.delete(&path).await.status.is_success());
        Row::duplicate(ben.id, id, true).insert(&server, 101).await;
        let task = "/api/tasks/101/";
        let current = ben.get(task).await;
        assert_eq!(current.ok()["related_document_ids"], json!([]));
        assert!(current.ok()["result_data"].get("duplicate_of").is_none());
        let previous = old(&ben, task).await;
        assert_eq!(previous.ok()["related_document"], Value::Null);
        assert_eq!(previous.ok()["duplicate_documents"], json!([]));
        for answer in [previous, current] {
            assert!(answer.text.contains("deleted document you cannot see"));
            assert!(!answer.text.contains("Hidden title"));
        }
        assert!(!ids(&ben, &format!("?result={id}")).await.contains(&101));
        assert_eq!(admin.get(task).await.ok()["result_data"]["duplicate_of"], id);
        admin.send("POST", "/api/trash/", json!({"action":"restore","documents":[id]})).await.ok();
        assert_eq!(ben.get(task).await.ok()["result_data"]["duplicate_of"], id);
        assert_eq!(ben.get(task).await.ok()["result_data"]["duplicate_in_trash"], false);
        assert!(old(&ben, task).await.text.contains("Hidden title"));
        assert!(admin.delete(&path).await.status.is_success());
        admin.send("POST", "/api/trash/", json!({"action":"empty","documents":[id]})).await.ok();
        assert!(ben.get(task).await.ok()["result_data"].get("duplicate_of").is_none());
        assert_eq!(old(&ben, task).await.ok()["related_document"], Value::Null);
    }

    /// Only somebody who sees the document can do something about it.
    async fn a_task_says_that_the_duplicate_is_in_the_trash(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let own = document(&server, "Letter", Some(ada.id)).await;
        let other = document(&server, "Other letter", Some(ada.id)).await;
        let admin = server.superuser("anna").await;
        assert!(admin.delete(&format!("/api/documents/{own}/")).await.status.is_success());
        Row::duplicate(ada.id, own, true).insert(&server, 1).await;
        Row::duplicate(ada.id, other, false).insert(&server, 2).await;
        let result = async |id: i64| {
            let task = ada.get(&format!("/api/tasks/{id}/")).await;
            task.ok()["result_data"].clone()
        };
        let in_trash = result(1).await;
        assert_eq!(in_trash["duplicate_of"], own);
        assert_eq!(in_trash["duplicate_in_trash"], true);
        let message = "Größe.pdf: The archive has this file already. Its document was in the \
                       trash. Restore it there, or empty the trash and send the file again.";
        assert_eq!(in_trash["error_message"], message);
        let message = "Größe.pdf: The archive has this file already.";
        assert_eq!(result(2).await["error_message"], message);
    }

    async fn a_request_counts_only_visible_readings(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let bert = server.user("bert", &READER).await;
        let staff = server.user("staff", &["view_paperlesstask"]).await;
        let is_staff = UserInput { is_staff: Some(true), ..Default::default() };
        server.test.change::<depaper_core::User>(staff.id, is_staff).await;
        let owner = Some(ada.id);
        for (id, status) in [(1, "pending"), (2, "started"), (3, "success"), (4, "failure"), (5, "revoked")] {
            Row { status, owner, kind: "reprocess_document", ..Default::default() }.insert(&server, id).await;
        }
        server.test.sql("UPDATE depaper_tasks SET parent_task_id = 'request' WHERE id < 5").await;
        let group = "?parent_task_id=request";
        assert_eq!(ids(&ada, group).await, [4, 3, 2, 1]);
        assert_eq!(ids(&ada, &format!("{group}&is_complete=false")).await, [2, 1]);
        assert_eq!(ids(&ada, &format!("{group}&status=failure")).await, [4]);
        assert!(ids(&bert, group).await.is_empty());
        let counts = format!("/api/tasks/status_counts/{group}");
        assert_eq!(bert.get(&counts).await.ok()["all"], 0);
        let own = ada.get(&counts).await;
        assert_eq!(own.ok()["all"], 4);
        assert_eq!(own.ok()["in_progress"], 2);

        let failed = json!([{ "document_id": 41, "reason": "damaged" }]);
        let result = json!({ "error_message": "Could not read the file.", "failed": failed });
        Row { owner, kind: "bulk_update", status: "failure", result: Some(result), ..Default::default() }
            .insert(&server, 6).await;
        let path = "/api/tasks/6/";
        assert_eq!(ada.get(path).await.ok()["result_data"]["failed"], failed);
        assert!(staff.get(path).await.ok()["result_data"].get("failed").is_none());
    }

    async fn the_numbers_follow_the_visible_tasks(database: TestDatabase) {
        let server = Server::with(database, &[("PAPERLESS_TIME_ZONE", "Europe/Berlin")]).await;
        let ada = server.user("ada", &READER).await;
        let bert = server.user("bert", &["view_paperlesstask"]).await;
        let staff = server.user("staff", &["view_paperlesstask"]).await;
        let is_staff = UserInput { is_staff: Some(true), ..Default::default() };
        server.test.change::<depaper_core::User>(staff.id, is_staff).await;
        let watcher = server.user("watcher", &["view_system_monitoring"]).await;
        let nobody = server.user("nobody", &["view_document"]).await;
        let owner = Some(ada.id);
        // The hour can change between inserting the tasks and checking the summary.
        let now = Timestamp::now().as_second();
        let ago = |days: i64| (now - now % 3600 - days * 24 * 3600) * SECOND;
        let learn = |status, days: i64| Row {
            owner, status, kind: "train_classifier", created_at: ago(days), file: "",
            ..Default::default()
        };
        let rows = [
            learn("pending", 4),
            learn("started", 3),
            learn("success", 6),
            learn("success", 5),
            learn("failure", 7),
            learn("revoked", 2),
            Row { created_at: ago(40), owner, ..Default::default() },
            Row { created_at: ago(400), owner, ..Default::default() },
            Row { created_at: ago(1), kind: "mail_fetch", ..Default::default() },
        ];
        for (id, row) in (1..).zip(rows) {
            row.insert(&server, id).await;
        }

        let counts = async |user: &User<'_>, query: &str| {
            let answer = user.get(&format!("/api/tasks/status_counts/{query}")).await;
            let counts = answer.ok().clone();
            assert_eq!(old(user, &format!("/api/tasks/status_counts/{query}")).await.json, counts);
            ["all", "needs_attention", "in_progress", "completed"].map(|name| counts[name].as_i64().unwrap())
        };
        assert_eq!(counts(&ada, "").await, [9, 2, 2, 5]);
        assert_eq!(counts(&bert, "").await, [1, 0, 0, 1]);
        assert_eq!(counts(&staff, "").await, [9, 2, 2, 5]);
        assert_eq!(counts(&ada, "?task_type=train_classifier").await, [6, 2, 2, 2]);
        assert_eq!(counts(&ada, "?status=pending&is_complete=true").await, [9, 2, 2, 5]);
        ada.get("/api/tasks/status_counts/?task_type=x").await.wrong(&["task_type"]);
        let choices = async |user: &User<'_>, query: &str| {
            let path = format!("/api/tasks/status_counts/?with_choices=true{query}");
            let answer = user.get(&path).await;
            [answer.ok()["task_types"].clone(), answer.json["trigger_sources"].clone()]
        };
        let kinds = json!({ "consume_file": 2, "mail_fetch": 1, "train_classifier": 6 });
        assert_eq!(choices(&ada, "").await, [kinds, json!({ "api_upload": 9 })]);
        let kinds = json!({ "mail_fetch": 1 });
        assert_eq!(choices(&bert, "").await, [kinds, json!({ "api_upload": 1 })]);
        let kinds = json!({ "train_classifier": 6 });
        assert_eq!(choices(&ada, "&name=classifier").await[0], kinds);

        let summary = async |user: &User<'_>, query: &str| {
            let answer = user.get(&format!("/api/tasks/summary/{query}")).await;
            let summary = answer.ok().clone();
            assert_eq!(old(user, &format!("/api/tasks/summary/{query}")).await.json, summary);
            summary
        };
        let learned = json!({
            "task_type": "train_classifier",
            "total_count": 6,
            "pending_count": 1,
            "success_count": 2,
            "failure_count": 1,
            "avg_duration_seconds": 3.0,
            "avg_wait_time_seconds": 2.0,
            "last_run": in_berlin(ago(2)),
            "last_success": in_berlin(ago(5) + 5 * SECOND),
            "last_failure": in_berlin(ago(7) + 5 * SECOND),
        });
        let all = summary(&ada, "").await;
        assert_eq!(all[1], learned);
        let kinds = |summary: &Value| -> Vec<(String, i64)> {
            let kinds = summary.as_array().unwrap().iter();
            kinds.map(|kind| (kind["task_type"].as_str().unwrap().into(), kind["total_count"].as_i64().unwrap())).collect()
        };
        let expected = |kinds: &[(&str, i64)]| -> Vec<(String, i64)> {
            kinds.iter().map(|(kind, count)| ((*kind).into(), *count)).collect()
        };
        let everything = expected(&[("mail_fetch", 1), ("train_classifier", 6)]);
        for user in [&ada, &staff, &watcher] {
            assert_eq!(kinds(&summary(user, "").await), everything);
        }
        assert_eq!(kinds(&summary(&bert, "").await), expected(&[("mail_fetch", 1)]));
        let year = expected(&[("consume_file", 1), ("mail_fetch", 1), ("train_classifier", 6)]);
        for (query, expected) in [
            ("?days=3", expected(&[("mail_fetch", 1), ("train_classifier", 1)])),
            ("?days=%2060", year.clone()),
            ("?days=365", year.clone()),
            ("?days=1000", year),
            ("?days=0", vec![]),
            ("?days=-5", vec![]),
        ] {
            assert_eq!(kinds(&summary(&ada, query).await), expected, "{query}");
        }
        for days in ["x", "1.5", ""] {
            let answer = ada.get(&format!("/api/tasks/summary/?days={days}")).await;
            answer.wrong(&["days"]);
            assert!(answer.json["days"].is_string());
        }

        // Only the summary is open to a user who watches the system.
        for path in ["", "1/", "active/", "status_counts/"] {
            watcher.get(&format!("{PATH}{path}")).await.refused(403);
        }
        for path in ["", "1/", "active/", "status_counts/", "summary/"] {
            nobody.get(&format!("{PATH}{path}")).await.refused(403);
            // The right comes before the parameters.
            nobody.get(&format!("{PATH}{path}?days=x")).await.refused(403);
        }
    }

    async fn the_newest_tasks_that_wait_or_run_are_in_one_list(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let bert = server.user("bert", &READER).await;
        let hidden = document(&server, "Secret of Bert", Some(bert.id)).await;
        for (id, status) in (1..).zip(["pending", "started", "success", "failure", "revoked"]) {
            Row { status, owner: Some(ada.id), created_at: NEW_YEAR + id, ..Default::default() }.insert(&server, id).await;
        }
        Row { status: "started", file: "secret.pdf", document: Some(hidden), ..Default::default() }.insert(&server, 6).await;
        let numbers = |list: &Value| -> Vec<i64> {
            list.as_array().unwrap().iter().map(|task| task["id"].as_i64().unwrap()).collect()
        };
        let path = "/api/tasks/active/";
        let answer = ada.get(path).await;
        assert_eq!(numbers(answer.ok()), [2, 1, 6]);
        assert_eq!(answer.json[0], *ada.get("/api/tasks/2/").await.ok());
        assert!(!answer.text.contains("secret"));
        let answer = old(&ada, path).await;
        assert_eq!(numbers(answer.ok()), [2, 1, 6]);
        assert_eq!(answer.json[0], *old(&ada, "/api/tasks/2/").await.ok());
        assert!(!answer.text.contains("secret"));
        assert_eq!(numbers(bert.get(path).await.ok()), [6]);

        for id in 10..70 {
            Row { status: "pending", created_at: NEW_YEAR + id, ..Default::default() }.insert(&server, id).await;
        }
        let newest: Vec<_> = (20..70).rev().collect();
        assert_eq!(numbers(bert.get(path).await.ok()), newest);
    }

    async fn a_superuser_starts_a_job(database: TestDatabase) {
        let server = Server::with_settings(database, &[], |settings| {
            settings.jobs = vec![TaskKind::SanityCheck, TaskKind::EmptyTrash];
        }).await;
        let admin = server.superuser("admin").await;
        let ada = server.user("ada", &["add_paperlesstask", "change_paperlesstask", "view_paperlesstask"]).await;
        let path = "/api/tasks/run/";
        let check = json!({ "task_type": "sanity_check" });
        let answer = admin.send("POST", path, check.clone()).await;
        let id = answer.ok()["task_id"].as_str().unwrap().to_owned();
        let task = admin.get(&format!("{PATH}?task_id={id}")).await;
        let task = &task.results()[0];
        assert_eq!((&task["task_type"], &task["trigger_source"]), (&json!("sanity_check"), &json!("manual")));
        assert_eq!((&task["status"], &task["owner"]), (&json!("pending"), &Value::Null));
        let request = admin.request("POST", path).header("accept", OLD).json(&check);
        request.send().await.ok();
        assert_eq!(old(&admin, &format!("{PATH}?task_name=check_sanity&type=manual_task")).await.ok().as_array().unwrap().len(), 2);

        for (json, field) in [
            (json!({}), "task_type"),
            (json!({ "task_type": "nonsense" }), "task_type"),
            (json!({ "task_type": "check_sanity" }), "task_type"),
            // Nobody starts these by hand.
            (json!({ "task_type": "mail_fetch" }), "error"),
            (json!({ "task_type": "empty_trash" }), "error"),
            // This server cannot do it.
            (json!({ "task_type": "train_classifier" }), "error"),
        ] {
            admin.send("POST", path, json).await.wrong(&[field]);
        }
        ada.send("POST", path, check).await.refused(403);
        ada.send("POST", path, json!({})).await.refused(403);
        assert_eq!(ids(&admin, "").await.len(), 2);
    }
}
