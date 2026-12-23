//! The records of background work as a client sees them, in version 10 and in
//! the form of version 9.

mod common;

use common::{Answer, NewDocument, Server, TestDatabase, User, insert};
use depaper_database::sea_query::Expr;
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
        let values: [(&'static str, Expr); 17] = [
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

    async fn a_task_tells_nothing_about_a_hidden_document(database: TestDatabase) {
        let server = Server::new(database).await;
        let ada = server.user("ada", &READER).await;
        let bert = server.user("bert", &READER).await;
        let hidden = document(&server, "Secret of Bert", Some(bert.id)).await;
        Row::duplicate(ada.id, hidden, true).insert(&server, 1).await;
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
}
