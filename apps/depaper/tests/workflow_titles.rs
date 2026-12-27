//! The titles that a workflow assigns are checked when somebody saves it (#127, #130). The
//! tests are here, because a template needs the program.

#[path = "../../../crates/http/tests/common/mod.rs"]
mod common;

use common::{Server, TestDatabase};
use depaper_database::System;
use serde_json::{Value, json};

fn workflow(name: &str, title: &Value) -> Value {
    json!({"name": name, "triggers": [{"type": 2}], "actions": [
        {"type": 6}, {"type": 1, "assign_title": title},
    ]})
}

#[tokio::test]
async fn a_wrong_title_is_refused_at_once() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let admin = server.superuser("admin").await;
    // The same titles as in the tests of the engine, with what v3.6.3 says to them.
    let titles = include_str!("../../../crates/file-names/tests/data/titles.jsonl");
    for (number, line) in titles.lines().enumerate() {
        let (title, is_good): (String, bool) = serde_json::from_str(line).unwrap();
        let body = workflow(&number.to_string(), &json!(title));
        let answer = admin.send("POST", "/api/workflows/", body).await;
        if is_good {
            assert_eq!(answer.status, 201, "{title}: {:?}", answer.json);
            assert_eq!(answer.json["actions"][1]["assign_title"], title);
            continue;
        }
        answer.wrong(&["actions"]);
        let problem = &answer.json["actions"]["1"]["assign_title"][0];
        assert!(problem.as_str().unwrap().contains("template"), "{problem}");
    }

    let old = admin
        .create("/api/workflows/", workflow("W", &json!("{{ doc_id }}")))
        .await;
    let place = format!("/api/workflows/{}/", old["id"]);
    let action = format!("/api/workflow_actions/{}/", old["actions"][1]["id"]);
    let title = json!({"assign_title": "{{ nobody }}"});
    admin
        .send("PATCH", &action, title)
        .await
        .wrong(&["assign_title"]);
    let mut whole = old.clone();
    whole["actions"][1]["assign_title"] = json!("{{ nobody }}");
    admin.send("PUT", &place, whole).await.wrong(&["actions"]);
    assert_eq!(admin.get(&place).await.ok(), &old);

    // An old title that never worked does not get in the way of another change.
    let sql = "UPDATE depaper_workflow_actions SET assign_title = '{% include ''a'' %}'";
    server.test.sql(sql).await;
    let mut whole = admin.get(&place).await.ok().clone();
    whole["name"] = json!("Renamed");
    let answer = admin.send("PUT", &place, whole.clone()).await;
    assert_eq!(answer.ok(), &whole);
    // An empty title is none.
    for title in [json!(""), json!("  "), Value::Null] {
        let answer = admin
            .send("PATCH", &action, json!({"assign_title": title}))
            .await;
        assert_eq!(answer.ok()["assign_title"], Value::Null);
    }
}
