//! Workflows, and the passwords and headers in their actions. The API is tested in
//! `crates/http/tests/workflows.rs`.

mod common;
#[path = "common/log.rs"]
mod log;

use common::{Test, TestDatabase, everything, random_password};
use depaper_core::{Actor, Archive, Secret, Selection, Workflow, WorkflowAction, WorkflowTrigger};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use log::Log;
use serde_json::{Value, json};

const ACTIONS: &str = "depaper_workflow_actions";
const WEBHOOKS: &str = "depaper_workflow_webhooks";

async fn with_key(database: TestDatabase) -> Test {
    let mut test = Test::new(database).await;
    test.archive = test.archive.with_secret_key(&random_password());
    test
}

async fn workflow(test: &Test, id: i64, name: &str, position: i32, is_enabled: bool) {
    test.sql(&format!(
        "INSERT INTO depaper_workflows (id, name, position, is_enabled)
         VALUES ({id}, '{name}', {position}, {is_enabled})"
    ))
    .await;
}

async fn trigger(test: &Test, id: i64, workflow: &str, position: i32, kind: i32) {
    test.sql(&format!(
        "INSERT INTO depaper_workflow_triggers (id, workflow_id, position, kind, sources,
             match_text, match_algorithm, match_ignores_case, schedule_offset_days,
             schedule_is_recurring, schedule_interval_days, schedule_date_field)
         VALUES ({id}, {workflow}, {position}, {kind}, '1, 3', '', 0, TRUE, 0, FALSE, 1, 'added')"
    ))
    .await;
}

async fn action(test: &Test, id: i64, workflow: &str, position: i32) {
    test.sql(&format!(
        "INSERT INTO {ACTIONS} (id, workflow_id, position, kind, remove_all_tags,
             remove_all_correspondents, remove_all_document_types, remove_all_storage_paths,
             remove_all_custom_fields, remove_all_owners, remove_all_permissions,
             ai_create_missing, ai_overwrite_existing)
         VALUES ({id}, {workflow}, {position}, 5, FALSE, FALSE, FALSE, FALSE, FALSE, FALSE, FALSE,
             FALSE, FALSE)"
    ))
    .await;
}

/// The headers as a takeover writes them, or as somebody does by hand.
async fn webhook(test: &Test, id: i64, action: i64, headers: &Value) {
    test.sql(&format!(
        "INSERT INTO {WEBHOOKS} (id, action_id, url, use_params, as_json, include_document)
         VALUES ({id}, {action}, 'https://a.example.org/', TRUE, FALSE, FALSE)"
    ))
    .await;
    set(test, WEBHOOKS, "headers", &headers.to_string(), id).await;
}

async fn set(test: &Test, table: &'static str, column: &'static str, value: &str, id: i64) {
    let update = Query::update()
        .table(Alias::new(table))
        .value(Alias::new(column), value)
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.execute(&update).await.unwrap();
}

/// A column as it is in the database.
async fn stored(test: &Test, table: &'static str, column: &'static str) -> Vec<Value> {
    let rows = Query::select()
        .column(Alias::new(column))
        .from(Alias::new(table))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = test.database.connection().await.unwrap();
    let rows: Vec<(String,)> = connection.fetch_all(&rows).await.unwrap();
    let rows = rows
        .iter()
        .map(|(text,)| serde_json::from_str(text).unwrap());
    rows.collect()
}

/// The passwords and the headers that a reader gets.
async fn shown(archive: &Archive, reader: &Actor, action: i64) -> (Value, Value) {
    let system = Actor::system();
    let found = archive
        .get::<WorkflowAction>(&system, action, false)
        .await
        .unwrap();
    let secrets = archive.action_secrets(reader, &found.object);
    (secrets.passwords, secrets.headers)
}

async fn names(test: &Test, filters: Vec<depaper_core::Filter<Workflow>>) -> Vec<String> {
    let selection = Selection {
        filters,
        order: vec![Workflow::BY_POSITION],
        ..everything()
    };
    let list = test.archive.list(&test.system, selection).await.unwrap();
    let found = list.objects.into_iter();
    found.map(|found| found.object.name).collect()
}

/// A mark for each value, as the takeover writes it.
fn in_clear(value: &Value) -> String {
    format!("clear:{value}")
}

/// The number of an event or an action that Depaper will not have.
const UNKNOWN: i32 = 99;

on_every_system! {
    async fn a_workflow_waits_for_what_depaper_does_not_have(database: TestDatabase) {
        let test = with_key(database).await;
        for (id, is_enabled) in [(1, true), (2, true), (3, true), (4, false)] {
            let number = id;
            let id = id.to_string();
            workflow(&test, number, &id, 0, is_enabled).await;
            // An old installation can have numbers that nobody knows.
            trigger(&test, number, &id, 0, if number == 2 { UNKNOWN } else { 2 }).await;
            trigger(&test, number + 10, &id, 1, 1).await;
            action(&test, number, &id, 0).await;
        }
        trigger(&test, 20, "NULL", 0, UNKNOWN).await;
        test.sql("UPDATE depaper_workflow_actions SET kind = 1").await;
        assert_eq!(test.archive.waiting_workflows().await.unwrap(), 1);
        test.sql(&format!("UPDATE depaper_workflow_actions SET kind = {UNKNOWN} WHERE id > 2")).await;
        assert_eq!(test.archive.waiting_workflows().await.unwrap(), 2);
    }

    async fn a_workflow_has_its_parts_in_their_order(database: TestDatabase) {
        let test = with_key(database).await;
        for (id, name, position, is_enabled) in [
            (1, "Last", 5, true),
            (2, "First", -1, false),
            (3, "Middle", 0, true),
            (4, "Also in the middle", 0, true),
        ] {
            workflow(&test, id, name, position, is_enabled).await;
        }
        for (id, workflow, position, kind) in
            [(1, "1", 1, 2), (2, "1", 0, 1), (3, "NULL", 0, 2), (4, "3", 0, 2), (5, "3", 1, 2)]
        {
            trigger(&test, id, workflow, position, kind).await;
        }
        for (id, workflow, position) in [(1, "1", 1), (2, "1", 0), (3, "NULL", 0)] {
            action(&test, id, workflow, position).await;
        }
        test.sql(
            "INSERT INTO depaper_workflow_trigger_objects (trigger_id, role, object_kind, object_id)
             VALUES (2, 'filter_has_tags', 'tag', 7), (2, 'filter_has_tags', 'tag', 5),
                 (2, 'filter_mailrule', 'mail_rule', 9), (1, 'filter_has_tags', 'tag', 1)",
        )
        .await;
        test.sql(
            "INSERT INTO depaper_workflow_action_objects (action_id, role, object_kind, object_id)
             VALUES (1, 'assign_owner', 'user', 3), (1, 'assign_tags', 'tag', 4)",
        )
        .await;

        // Two workflows with the same number follow their ID.
        assert_eq!(names(&test, vec![]).await, ["First", "Middle", "Also in the middle", "Last"]);
        assert_eq!(names(&test, vec![Workflow::enabled(false)]).await, ["First"]);
        // A workflow with two such triggers is there once.
        let with = |kind| vec![Workflow::with_trigger(kind)];
        assert_eq!(names(&test, with(2)).await, ["Middle", "Last"]);
        assert_eq!(names(&test, with(4)).await, [""; 0]);

        let last = test.archive.get::<Workflow>(&test.system, 1, false).await.unwrap().object;
        let ids: Vec<_> = last.triggers.iter().map(|trigger| trigger.id).collect();
        assert_eq!(ids, [2, 1]);
        let ids: Vec<_> = last.actions.iter().map(|action| action.id).collect();
        assert_eq!(ids, [2, 1]);
        let trigger = &last.triggers[0];
        assert_eq!(trigger.sources(), [1, 3]);
        assert_eq!(trigger.references.all("filter_has_tags"), [5, 7]);
        assert_eq!(trigger.references.one("filter_mailrule"), Some(9));
        assert_eq!(trigger.references.one("filter_has_correspondent"), None);
        assert_eq!(last.actions[1].references.one("assign_owner"), Some(3));

        // The same objects have paths of their own, also those without a workflow.
        let alone = test.archive.get::<WorkflowTrigger>(&test.system, 3, false).await.unwrap();
        assert_eq!(alone.object.workflow_id, None);
        let same = test.archive.get::<WorkflowTrigger>(&test.system, 2, false).await.unwrap();
        assert_eq!(&same.object, trigger);
    }

    async fn the_start_seals_each_value_of_a_workflow(database: TestDatabase) {
        let test = with_key(database).await;
        workflow(&test, 1, "Open", 0, true).await;
        action(&test, 1, "1", 0).await;
        action(&test, 2, "NULL", 0).await;
        let (first, second) = (random_password(), "sealed:1:AAAA \"ü\" \\");
        let passwords = json!([in_clear(&json!(first)), in_clear(&json!(second))]);
        set(&test, ACTIONS, "passwords", &passwords.to_string(), 1).await;
        set(&test, ACTIONS, "passwords", "[]", 2).await;
        let key = random_password();
        let headers = json!({
            "X-Key": in_clear(&json!(key)),
            "X-Number": in_clear(&json!(5)),
            "X-Nothing": null,
        });
        webhook(&test, 1, 1, &headers).await;
        let expected = (
            json!([first, second]),
            json!({ "X-Key": key, "X-Number": 5, "X-Nothing": null }),
        );
        // The server can use them already.
        assert_eq!(shown(&test.archive, &test.system, 1).await, expected);

        let log = Log::start();
        test.archive.seal_workflows().await;
        assert_eq!(log.lines("").len(), 1, "{:?}", log.lines(""));
        assert_eq!(log.lines("the passwords and headers of 1 workflow action are encrypted").len(), 1);
        assert_eq!(shown(&test.archive, &test.system, 1).await, expected);
        let before = (stored(&test, ACTIONS, "passwords").await, stored(&test, WEBHOOKS, "headers").await);
        // The number of the passwords and the names of the headers stay readable.
        let all = before.0[0].as_array().unwrap();
        let headers = &before.1[0];
        assert_eq!((all.len(), &headers["X-Nothing"]), (2, &Value::Null));
        for value in all.iter().chain([&headers["X-Key"], &headers["X-Number"]]) {
            assert!(value.as_str().unwrap().starts_with("sealed:1:"));
        }
        let text = format!("{before:?} {:?}", log.lines(""));
        for secret in [&*first, second, &key] {
            assert!(!text.contains(secret));
        }

        // The next start has nothing to do.
        test.archive.seal_workflows().await;
        let after = (stored(&test, ACTIONS, "passwords").await, stored(&test, WEBHOOKS, "headers").await);
        assert_eq!(after, before);
        assert_eq!(log.lines("").len(), 1);

        // Another key reads none of them, says it, and leaves them alone.
        let archive = test.archive.clone().with_secret_key(&random_password());
        archive.seal_workflows().await;
        let lines = log.lines("nobody can read the stored passwords or headers of 1 workflow");
        assert_eq!(lines.len(), 1, "{:?}", log.lines(""));
        assert!(lines[0].contains("\"Open\" (1)"), "{lines:?}");
        assert_eq!(stored(&test, WEBHOOKS, "headers").await, before.1);
        let mask = Secret::MASK;
        let hidden = (json!([mask, mask]), json!({ "X-Key": mask, "X-Number": mask, "X-Nothing": null }));
        assert_eq!(shown(&archive, &test.system, 1).await, hidden);
    }

    /// An earlier version of the takeover did not write the marks.
    async fn values_without_a_mark_are_sealed_too(database: TestDatabase) {
        let test = with_key(database).await;
        workflow(&test, 1, "Open", 0, true).await;
        action(&test, 1, "1", 0).await;
        let passwords = json!(["first", "second"]);
        set(&test, ACTIONS, "passwords", &passwords.to_string(), 1).await;
        let headers = json!({ "X-Key": "key", "X-Number": 5 });
        webhook(&test, 1, 1, &headers).await;
        let expected = (passwords, headers);
        assert_eq!(shown(&test.archive, &test.system, 1).await, expected);
        test.archive.seal_workflows().await;
        assert_eq!(shown(&test.archive, &test.system, 1).await, expected);
        let passwords = stored(&test, ACTIONS, "passwords").await.remove(0);
        let headers = stored(&test, WEBHOOKS, "headers").await.remove(0);
        for value in [&passwords[0], &passwords[1], &headers["X-Key"], &headers["X-Number"]] {
            assert!(value.as_str().unwrap().starts_with("sealed:1:"), "{value}");
        }
    }

    async fn the_log_names_each_unreadable_workflow_once(database: TestDatabase) {
        let test = with_key(database).await;
        workflow(&test, 1, "One", 0, true).await;
        workflow(&test, 2, "Two", 0, true).await;
        // Somebody has added actions later.
        for (id, workflow) in [(1, "2"), (2, "1"), (3, "2"), (4, "1")] {
            action(&test, id, workflow, 0).await;
            set(&test, ACTIONS, "passwords", r#"["x"]"#, id).await;
        }
        test.archive.seal_workflows().await;
        let archive = test.archive.clone().with_secret_key(&random_password());
        let log = Log::start();
        archive.seal_workflows().await;
        let lines = log.lines("nobody can read the stored passwords or headers of 2 workflows");
        assert_eq!(lines.len(), 1, "{:?}", log.lines(""));
        assert!(lines[0].ends_with("\"One\" (1), \"Two\" (2)"), "{lines:?}");
    }

    async fn only_who_may_change_workflows_reads_the_secrets(database: TestDatabase) {
        let test = with_key(database).await;
        workflow(&test, 1, "Open", 0, true).await;
        action(&test, 1, "1", 0).await;
        let password = random_password();
        set(&test, ACTIONS, "passwords", &json!([in_clear(&json!(password))]).to_string(), 1).await;
        webhook(&test, 1, 1, &json!({ "X-Key": in_clear(&json!(password)) })).await;
        let mask = Secret::MASK;
        let open = (json!([password]), json!({ "X-Key": password }));
        let hidden = (json!([mask]), json!({ "X-Key": mask }));
        for (n, (codes, expected)) in [
            (&["view_workflow", "view_workflowaction", "add_workflow", "delete_workflow"][..], &hidden),
            (&["view_workflow", "change_workflowtrigger"], &hidden),
            (&["change_workflow"], &open),
            (&["change_workflowaction"], &open),
        ]
        .into_iter()
        .enumerate()
        {
            let (user, _) = test.user(&format!("user{n}"), codes).await;
            let reader = test.actor(user).await;
            assert!(shown(&test.archive, &reader, 1).await == *expected, "{codes:?}");
        }
        // Nothing prints them by mistake.
        let found = test.archive.get::<Workflow>(&test.system, 1, false).await.unwrap();
        assert!(!format!("{found:?}").contains(&password));
    }

    /// Somebody who can write to the database, but does not have the key.
    async fn nobody_can_move_a_sealed_value(database: TestDatabase) {
        let test = with_key(database).await;
        workflow(&test, 1, "Open", 0, true).await;
        let headers = json!({ "X-Key": in_clear(&json!("a key")), "X-Other": in_clear(&json!("b")) });
        for id in [1, 2] {
            action(&test, id, "1", 0).await;
            set(&test, ACTIONS, "passwords", &json!([in_clear(&json!("first"))]).to_string(), id).await;
            webhook(&test, id, id, &headers).await;
        }
        test.archive.seal_workflows().await;
        let passwords = stored(&test, ACTIONS, "passwords").await;
        let headers = stored(&test, WEBHOOKS, "headers").await;
        let mask = Secret::MASK;

        set(&test, ACTIONS, "passwords", &passwords[1].to_string(), 1).await;
        assert_eq!(shown(&test.archive, &test.system, 1).await.0, json!([mask]));
        assert_eq!(shown(&test.archive, &test.system, 2).await.0, json!(["first"]));

        set(&test, WEBHOOKS, "headers", &headers[1].to_string(), 1).await;
        assert_eq!(shown(&test.archive, &test.system, 1).await.1["X-Key"], mask);
        let swapped = json!({ "X-Key": headers[0]["X-Other"], "X-Other": headers[0]["X-Other"] });
        set(&test, WEBHOOKS, "headers", &swapped.to_string(), 1).await;
        let expected = json!({ "X-Key": mask, "X-Other": "b" });
        assert_eq!(shown(&test.archive, &test.system, 1).await.1, expected);
        set(&test, WEBHOOKS, "headers", &headers[0].to_string(), 1).await;
        assert_eq!(shown(&test.archive, &test.system, 1).await.1["X-Key"], "a key");
        set(&test, WEBHOOKS, "url", "https://b.example.org/", 1).await;
        assert_eq!(shown(&test.archive, &test.system, 1).await.1["X-Key"], mask);
    }
}
