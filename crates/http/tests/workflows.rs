//! Workflows, triggers and actions as a client sees them (#443). The encrypted values have
//! their tests in `crates/core/tests`, and the answers after a takeover in
//! `apps/depaper/tests/takeover.rs`.

mod common;

use common::{Server, TestDatabase};
use depaper_database::System;
use serde_json::json;

const PATHS: [&str; 3] = [
    "/api/workflows/",
    "/api/workflow_triggers/",
    "/api/workflow_actions/",
];
const MASK: &str = "**********";

/// Two workflows as an old installation can have them, before the server has encrypted
/// anything.
async fn server() -> Server {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    server
        .test
        .sql(
            r#"INSERT INTO depaper_workflows (id, name, position, is_enabled)
                   VALUES (1, 'Second', 2, TRUE), (2, 'First', 1, FALSE);
               INSERT INTO depaper_workflow_triggers (id, workflow_id, position, kind, sources,
                       match_text, match_algorithm, match_ignores_case, schedule_offset_days,
                       schedule_is_recurring, schedule_interval_days, schedule_date_field)
                   VALUES (1, 1, 0, 1, '', '', 0, TRUE, 0, FALSE, 1, 'added'),
                       (2, 2, 0, 4, '1,2,3', '', 0, TRUE, -7, TRUE, 30, 'created');
               INSERT INTO depaper_workflow_actions (id, workflow_id, position, kind,
                       remove_all_tags, remove_all_correspondents, remove_all_document_types,
                       remove_all_storage_paths, remove_all_custom_fields, remove_all_owners,
                       remove_all_permissions, passwords, ai_create_missing,
                       ai_overwrite_existing)
                   VALUES (1, 1, 1, 5, FALSE, FALSE, FALSE, FALSE, FALSE, FALSE, FALSE,
                           '["clear:\"first\"", "clear:\"second\""]', FALSE, FALSE),
                       (2, 1, 0, 4, FALSE, FALSE, FALSE, FALSE, FALSE, FALSE, FALSE, NULL,
                           FALSE, FALSE);
               INSERT INTO depaper_workflow_webhooks (id, action_id, url, use_params, as_json,
                       headers, include_document)
                   VALUES (3, 2, 'https://example.org/', TRUE, FALSE,
                           '{"X-Key": "clear:\"key\""}', FALSE);"#,
        )
        .await;
    server
}

#[tokio::test]
async fn everybody_with_the_right_sees_all_workflows() {
    let server = server().await;
    let anna = server.user("anna", &["view_workflow"]).await;
    let list = anna.get(PATHS[0]).await;
    assert_eq!(list.names(), ["First", "Second"]);
    let first = &list.results()[0];
    assert_eq!(first["triggers"][0]["type"], 4);
    assert_eq!(first["triggers"][0]["schedule_offset_days"], -7);
    assert_eq!(first["actions"], json!([]));
    let second = &list.results()[1];
    assert_eq!(second["triggers"][0]["sources"], json!([]));
    let kinds = [0, 1].map(|n| second["actions"][n]["type"].as_i64());
    assert_eq!(kinds, [Some(4), Some(5)]);
    for (query, names) in [
        ("enabled=true", &["Second"][..]),
        ("enabled=false", &["First"]),
        ("trigger_type=4", &["First"]),
        ("trigger_type=4&enabled=true", &[]),
        ("id__in=1,4711", &["Second"]),
    ] {
        let list = anna.get(&format!("{}?{query}", PATHS[0])).await;
        assert_eq!(list.names(), names, "{query}");
    }
    // Triggers and actions have rights of their own.
    for path in &PATHS[1..] {
        anna.get(path).await.refused(403);
    }
    let bert = server.user("bert", &["view_workflowtrigger"]).await;
    bert.get(PATHS[0]).await.refused(403);
    assert_eq!(bert.get(PATHS[1]).await.ids(), [1, 2]);
    assert_eq!(
        bert.get("/api/workflow_triggers/2/").await.ok(),
        &first["triggers"][0]
    );
    bert.get("/api/workflow_triggers/4711/").await.refused(404);
}

#[tokio::test]
async fn passwords_and_headers_are_only_for_those_who_may_change_workflows() {
    let server = server().await;
    let codes = ["view_workflow", "view_workflowaction"];
    let viewer = server.user("anna", &codes).await;
    let changer = server
        .user("bert", &[&codes[..], &["change_workflow"]].concat())
        .await;
    for (user, passwords, key) in [
        (viewer, json!([MASK, MASK]), MASK),
        (changer, json!(["first", "second"]), "key"),
    ] {
        let workflow = user.get("/api/workflows/1/").await;
        let actions = &workflow.ok()["actions"];
        assert_eq!(actions[1]["passwords"], passwords);
        assert_eq!(actions[0]["webhook"]["headers"], json!({ "X-Key": key }));
        for (id, action) in [(2, &actions[0]), (1, &actions[1])] {
            let alone = user.get(&format!("/api/workflow_actions/{id}/")).await;
            assert_eq!(alone.ok(), action);
        }
        assert_eq!(user.get(PATHS[2]).await.results()[0], actions[1]);
    }
}

/// Creating and changing them needs checks that Depaper does not have yet (#127).
#[tokio::test]
async fn nobody_can_write_a_workflow_yet() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    for path in PATHS {
        let new = json!({ "name": "New", "triggers": [], "actions": [], "type": 1 });
        admin.send("POST", path, new.clone()).await.refused(405);
        let one = format!("{path}1/");
        for method in ["PUT", "PATCH", "DELETE"] {
            admin.send(method, &one, new.clone()).await.refused(405);
        }
        admin.get(&one).await.ok();
    }
}
