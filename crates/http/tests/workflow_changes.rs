//! How a client creates and changes workflows (#127). Titles with placeholders need the
//! program, so their tests are in `apps/depaper/tests/workflow_titles.rs`.

mod common;

use std::collections::BTreeSet;

use common::{Answer, Server, TestDatabase, User, random_password};
use depaper_database::System;
use serde_json::{Value, json};

const WORKFLOWS: &str = "/api/workflows/";
const TRIGGERS: &str = "/api/workflow_triggers/";
const ACTIONS: &str = "/api/workflow_actions/";
const MASK: &str = "**********";

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

#[tokio::test]
async fn an_old_webhook_needs_all_requests_and_a_local_confirmation() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let editor = server
        .user(
            "editor",
            &[
                "view_workflow",
                "add_workflow",
                "change_workflow",
                "change_workflowaction",
                "change_workflowtrigger",
            ],
        )
        .await;
    let request = json!({"type":4, "webhook":{"url":"https://receiver.example.test/events",
        "use_params":true, "params":{"name":"{{ doc_title }}"}, "include_document":true, "as_json":true}});
    let input = json!({"name":"Bills","triggers":[{"type":2}],"actions":[request, request]});
    editor
        .send("POST", WORKFLOWS, input.clone())
        .await
        .refused(403);
    let saved = admin.create(WORKFLOWS, input).await;
    let rule = path(WORKFLOWS, &saved);
    let action = path(ACTIONS, &saved["actions"][0]);
    let trigger = path(TRIGGERS, &saved["triggers"][0]);
    assert!(saved.get("webhook_needs_review").is_none());
    server
        .test
        .sql("UPDATE depaper_workflows SET webhook_revision = NULL")
        .await;
    let old = admin.get(&rule).await.ok().clone();
    assert_eq!(old["webhook_needs_review"], true);
    editor
        .send("PATCH", &action, json!({"type":1}))
        .await
        .refused(403);
    editor
        .send("PATCH", &trigger, json!({"filter_filename":"*"}))
        .await
        .refused(403);
    admin
        .send("PATCH", &trigger, json!({"filter_filename":"*"}))
        .await
        .ok();
    let actions = &old["actions"];
    let partial = json!({"actions":[actions[0],{"id":actions[1]["id"]}],"approve_webhooks":true});
    for data in [json!({"actions":actions}), partial] {
        let kept = admin.send("PATCH", &rule, data).await;
        assert_eq!(kept.ok()["webhook_needs_review"], true);
    }
    let mut short = actions.clone();
    short[1]["webhook"] = json!({"url":actions[1]["webhook"]["url"]});
    admin
        .send(
            "PATCH",
            &rule,
            json!({"actions":short, "approve_webhooks":true}),
        )
        .await
        .wrong(&["actions"]);
    assert_eq!(admin.get(&rule).await.ok()["actions"], *actions);
    let full = json!({"actions":actions,"approve_webhooks":1});
    editor.send("PATCH", &rule, full.clone()).await.refused(403);
    let accepted = admin.send("PATCH", &rule, full).await;
    assert!(accepted.ok().get("webhook_needs_review").is_none());
    assert!(
        admin
            .get(&rule)
            .await
            .ok()
            .get("webhook_needs_review")
            .is_none()
    );
    admin.send("PATCH", &action, json!({"type":1})).await.ok();
    admin
        .send("PATCH", &action, json!({"type":4}))
        .await
        .wrong(&["non_field_errors"]);
}

#[tokio::test]
async fn only_an_administrator_can_configure_a_workflow_that_sends_mail() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let editor = server
        .user(
            "editor",
            &[
                "add_workflow",
                "change_workflow",
                "view_workflow",
                "add_workflowaction",
                "change_workflowaction",
                "delete_workflowaction",
                "change_workflowtrigger",
                "delete_workflowtrigger",
            ],
        )
        .await;
    let message = json!({"type":3, "email":{"to":"office@example.test","body":"File","subject":"For review","include_document":true}});
    let rule = json!({"name":"Review","triggers":[{"type":2}],"actions":[message]});
    editor
        .send("POST", WORKFLOWS, rule.clone())
        .await
        .refused(403);
    let authorized = admin.create(WORKFLOWS, rule).await;
    let workflow = path(WORKFLOWS, &authorized);
    let action = path(ACTIONS, &authorized["actions"][0]);
    let trigger = path(TRIGGERS, &authorized["triggers"][0]);
    let other = json!({"to":"other@example.test","subject":"Test","body":"Body"});
    for (url, change) in [
        (&workflow, json!({"enabled":true})),
        (&workflow, json!({"triggers":[]})),
        (&workflow, json!({"actions":[{"type":3,"email":other}]})),
        (&action, json!({"email":other})),
        (&trigger, json!({"filter_filename":"*"})),
    ] {
        editor.send("PATCH", url, change).await.refused(403);
    }
    for url in [&action, &trigger] {
        editor.delete(url).await.refused(403);
    }
    assert_eq!(admin.get(&workflow).await.ok(), &authorized);
    let plain = editor
        .create(
            WORKFLOWS,
            json!({"name":"Tag","triggers":[{"type":2}],"actions":[{"type":1}]}),
        )
        .await;
    editor
        .send("PATCH", &path(ACTIONS, &plain["actions"][0]), message)
        .await
        .refused(403);
    editor
        .send("PATCH", &path(WORKFLOWS, &plain), json!({"enabled":false}))
        .await
        .ok();
}

/// The path of a workflow, a trigger or an action.
fn path(list: &str, object: &Value) -> String {
    format!("{list}{}/", object["id"])
}

fn ids(list: &Value) -> Vec<i64> {
    let list = list.as_array().unwrap().iter();
    list.map(|object| object["id"].as_i64().unwrap()).collect()
}

/// The places of all texts in an error, for example `actions.0.email.subject`.
fn places(error: &Value, start: &str, found: &mut BTreeSet<String>) {
    match error {
        Value::Object(fields) if !start.ends_with("filter_custom_field_query") => {
            for (name, inner) in fields {
                let dot = if start.is_empty() { "" } else { "." };
                places(inner, &format!("{start}{dot}{name}"), found);
            }
        }
        _ => _ = found.insert(start.into()),
    }
}

fn wrong(answer: &Answer) -> Vec<String> {
    assert_eq!(answer.status, 400, "{:?}", answer.json);
    let mut found = BTreeSet::new();
    places(&answer.json, "", &mut found);
    found.into_iter().collect()
}

#[tokio::test]
async fn a_value_for_a_field_can_be_empty() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    with_objects(&admin).await;
    let fields: Vec<_> = (1..=9).collect();
    for value in [json!(""), Value::Null] {
        let values: serde_json::Map<_, _> = fields
            .iter()
            .map(|id| (id.to_string(), value.clone()))
            .collect();
        let action = json!({"assign_custom_fields": fields, "assign_custom_fields_values": values});
        let created = admin.create(ACTIONS, action.clone()).await;
        assert_eq!(
            created["assign_custom_fields_values"],
            action["assign_custom_fields_values"]
        );
    }
}

/// A value for a field that the action does not assign yet is only kept.
#[tokio::test]
async fn a_value_is_checked_when_its_field_is_assigned() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    with_objects(&admin).await;
    let values = json!({"2": "no number"});
    let action = json!({"assign_custom_fields": [], "assign_custom_fields_values": values});
    let action = path(ACTIONS, &admin.create(ACTIONS, action).await);
    let assigned = json!({"assign_custom_fields": [2]});
    let answer = admin.send("PATCH", &action, assigned).await;
    assert_eq!(wrong(&answer), ["assign_custom_fields_values"]);
    let assigned = json!({"assign_custom_fields": [2], "assign_custom_fields_values": {"2": 5}});
    admin.send("PATCH", &action, assigned).await.ok();
}

/// Only the path of the parts shows one without a workflow.
#[tokio::test]
async fn nobody_gets_a_hidden_part_through_a_workflow() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let secret = random_password();
    let action = json!({"type": 5, "passwords": [secret]});
    let action = admin.create(ACTIONS, action).await["id"].clone();
    let trigger = json!({"type": 2, "filter_filename": "x*"});
    let trigger = admin.create(TRIGGERS, trigger).await["id"].clone();
    let body = json!({"name": "Of Bert", "triggers": [], "actions": []});
    let workflow = path(WORKFLOWS, &admin.create(WORKFLOWS, body).await);
    let rights = ["view_workflow", "change_workflow"];
    let bert = server.user("bert", &rights).await;
    for (list, id) in [("actions", &action), ("triggers", &trigger)] {
        let answer = bert
            .send("PATCH", &workflow, json!({list: [{"id": id}]}))
            .await;
        assert_eq!(wrong(&answer), [format!("{list}.0.id")]);
    }
    let all = [&rights[..], &["view_workflowaction"]].concat();
    let carl = server.user("carl", &all).await;
    let answer = carl
        .send("PATCH", &workflow, json!({"actions": [{"id": action}]}))
        .await;
    assert_eq!(answer.ok()["actions"][0]["passwords"], json!([secret]));
}

/// Everything that the recorded requests name, with the same IDs as there.
async fn with_objects(admin: &User<'_>) {
    admin.create("/api/tags/", json!({"name": "A"})).await;
    let correspondent = json!({"name": "C"});
    admin.create("/api/correspondents/", correspondent).await;
    for kind in [
        "string",
        "integer",
        "date",
        "boolean",
        "select",
        "monetary",
        "url",
        "documentlink",
        "float",
    ] {
        let mut field = json!({"name": kind, "data_type": kind});
        if kind == "select" {
            field["extra_data"] = json!({"select_options": [{"label": "x", "id": "optx"}]});
        }
        admin.create("/api/custom_fields/", field).await;
    }
}

/// Where Depaper finds other mistakes than a running v3.6.3.
const OTHERS: &[(&str, &[&str])] = &[
    // The column has 32 bits on each database.
    ("order 99999999999", &["order"]),
    (
        "trigger schedule_offset_days '3000000000'",
        &["triggers.0.schedule_offset_days"],
    ),
    // Nothing would ever fit.
    ("trigger bad pattern", &["triggers.0.match"]),
    // Each document would fail later.
    (
        "action values int text",
        &["actions.0.assign_custom_fields_values"],
    ),
    (
        "action values select bad",
        &["actions.0.assign_custom_fields_values"],
    ),
    (
        "action values bad key",
        &["actions.0.assign_custom_fields_values"],
    ),
    (
        "action values list",
        &["actions.0.assign_custom_fields_values"],
    ),
    (
        "action values text",
        &["actions.0.assign_custom_fields_values"],
    ),
    // No request can have these.
    ("action webhook params [1]", &["actions.0.webhook"]),
    ("action webhook params 'x'", &["actions.0.webhook"]),
    ("action webhook headers [1]", &["actions.0.webhook"]),
    ("action webhook headers 'x'", &["actions.0.webhook"]),
    (
        "action webhook headers {'a b': 'c'}",
        &["actions.0.webhook"],
    ),
    (
        "action webhook headers {'a': 'b\\nc'}",
        &["actions.0.webhook"],
    ),
    (
        "action webhook url 'https://example.test:99999/'",
        &["actions.0.webhook"],
    ),
    // A list is the only form of passwords.
    (
        "action passwords text on assignment",
        &["actions.0.passwords"],
    ),
    // v3.6.3 saves it, and it never sends a mail.
    ("action email null", &["actions.0.non_field_errors"]),
    // It says the same about the whole action.
    ("action passwords [1]", &["actions.0.passwords"]),
    ("action passwords 'a'", &["actions.0.passwords"]),
    ("action passwords {'a': 1}", &["actions.0.passwords"]),
    ("triggers [None]", &["triggers.0.non_field_errors"]),
    ("actions [None]", &["actions.0.non_field_errors"]),
    // The form of a request comes first, and then what its values mean.
    ("two wrong", &["actions.2.type", "triggers.1.type"]),
];

/// `data/workflows.jsonl` has the requests to a running v3.6.3, and where its answers had
/// errors.
#[tokio::test]
async fn a_client_can_send_what_the_reference_takes() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    with_objects(&admin).await;
    let mut problems = Vec::new();
    let mut unused: BTreeSet<_> = OTHERS.iter().map(|(name, _)| *name).collect();
    for line in include_str!("data/workflows.jsonl").lines() {
        let (name, body, expected): (String, Value, Option<Vec<String>>) =
            serde_json::from_str(line).unwrap();
        let answer = admin.send("POST", WORKFLOWS, body.clone()).await;
        let known = OTHERS.iter().find(|(known, _)| *known == name);
        let expected = match known {
            Some((known, places)) => {
                unused.remove(known);
                places.iter().map(ToString::to_string).collect()
            }
            None => expected.unwrap(),
        };
        let given = match answer.status.as_u16() {
            201 => Vec::new(),
            _ => wrong(&answer),
        };
        // Depaper says what is wrong with the web request, and not in which of its fields.
        let short = |places: &[String]| -> BTreeSet<String> {
            let places = places
                .iter()
                .map(|place| match place.split_once(".webhook.") {
                    Some((start, _)) => format!("{start}.webhook"),
                    None => place.clone(),
                });
            places.collect()
        };
        if short(&given) != short(&expected) {
            problems.push(format!(
                "{name}: expected {expected:?}, got {given:?} {}",
                answer.json
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(unused.is_empty(), "{unused:?}");
}

#[tokio::test]
async fn a_new_workflow_has_the_defaults() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let body = json!({"name": "New", "triggers": [{"type": 2}], "actions": [{"type": 1}]});
    let created = admin.create(WORKFLOWS, body).await;
    assert_eq!(created["order"], 0);
    assert_eq!(created["enabled"], true);
    let trigger = &created["triggers"][0];
    for (field, value) in [
        ("sources", json!([1, 2, 3])),
        ("filter_path", Value::Null),
        ("matching_algorithm", json!(0)),
        ("match", json!("")),
        ("is_insensitive", json!(true)),
        ("filter_has_tags", json!([])),
        ("schedule_recurring_interval_days", json!(1)),
        ("schedule_date_field", json!("added")),
    ] {
        assert_eq!(trigger[field], value, "{field}");
    }
    let action = &created["actions"][0];
    assert_eq!(action["assign_custom_fields_values"], json!({}));
    assert_eq!(action["passwords"], Value::Null);
    assert_eq!(admin.get(&path(WORKFLOWS, &created)).await.ok(), &created);
    assert_eq!(admin.get(&path(TRIGGERS, trigger)).await.ok(), trigger);
    assert_eq!(admin.get(&path(ACTIONS, action)).await.ok(), action);
}

fn three_actions() -> Value {
    json!({
        "name": "Three",
        "triggers": [{"type": 2, "filter_filename": "a*", "sources": [1]}, {"type": 3}],
        "actions": [
            {"type": 1},
            {"type": 3, "email": {"subject": "s", "body": "b", "to": "a@example.org"}},
            {"type": 6},
        ],
    })
}

#[tokio::test]
async fn the_actions_keep_their_ids_in_another_order() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let old = admin.create(WORKFLOWS, three_actions()).await;
    let place = path(WORKFLOWS, &old);

    // A part of the request leaves everything else alone.
    let changed = admin.send("PATCH", &place, json!({"enabled": false})).await;
    let mut expected = old.clone();
    expected["enabled"] = json!(false);
    assert_eq!(changed.ok(), &expected);

    let mut turned = old.clone();
    turned["actions"].as_array_mut().unwrap().reverse();
    turned["triggers"].as_array_mut().unwrap().reverse();
    let answer = admin.send("PUT", &place, turned.clone()).await;
    assert_eq!(answer.ok()["actions"], turned["actions"]);
    // Triggers have no order of their own.
    assert_eq!(answer.json["triggers"], old["triggers"]);
    assert_eq!(admin.get(&place).await.ok(), &answer.json);

    // An error names the place in the request.
    let mut wrong_first = turned.clone();
    wrong_first["triggers"][0]["filter_has_tags"] = json!([4711]);
    let answer = admin.send("PUT", &place, wrong_first).await;
    assert_eq!(wrong(&answer), ["triggers.0.filter_has_tags"]);

    // The one that is missing goes away, and a new one can be anywhere.
    let [last, middle, _] = [0, 1, 2].map(|n| turned["actions"][n].clone());
    let actions = json!([{"type": 2, "remove_all_tags": true}, middle, last]);
    let answer = admin
        .send("PATCH", &place, json!({"actions": actions}))
        .await;
    assert_eq!(answer.ok()["actions"][0]["remove_all_tags"], true);
    let kept = ids(&answer.json["actions"]);
    assert_eq!(
        kept[1..],
        [ids(&old["actions"])[1], ids(&old["actions"])[2]]
    );
    admin
        .get(&path(ACTIONS, &old["actions"][0]))
        .await
        .refused(404);

    // Without a value, the stored one stays. A filter never gets lost in silence.
    let trigger = json!([{"id": old["triggers"][0]["id"], "type": 3}]);
    let answer = admin
        .send("PATCH", &place, json!({"triggers": trigger}))
        .await;
    let trigger = &answer.ok()["triggers"][0];
    assert_eq!(trigger["type"], 3);
    assert_eq!(
        (&trigger["filter_filename"], &trigger["sources"]),
        (&json!("a*"), &json!([1]))
    );

    admin.delete(&place).await;
    admin.get(&place).await.refused(404);
    admin.get(&path(TRIGGERS, trigger)).await.refused(404);
}

#[tokio::test]
async fn an_id_means_a_part_of_this_workflow() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let own = admin.create(WORKFLOWS, three_actions()).await;
    let mut other = three_actions();
    other["name"] = json!("Other");
    let other = admin.create(WORKFLOWS, other).await;
    let place = path(WORKFLOWS, &own);
    let trigger = &other["triggers"][0]["id"];
    for (list, id) in [
        ("triggers", trigger.clone()),
        ("triggers", json!(4711)),
        ("actions", other["actions"][0]["id"].clone()),
        ("actions", json!(4711)),
    ] {
        let body = json!({list: [{"id": id, "type": 2}]});
        let answer = admin.send("PATCH", &place, body).await;
        assert_eq!(wrong(&answer), [format!("{list}.0.id")]);
    }
    let twice = json!({"id": own["actions"][0]["id"], "type": 1});
    let answer = admin
        .send("PATCH", &place, json!({"actions": [twice, twice]}))
        .await;
    assert_eq!(wrong(&answer), ["actions.1.id"]);
    assert_eq!(admin.get(&place).await.ok(), &own);
    assert_eq!(admin.get(&path(WORKFLOWS, &other)).await.ok(), &other);

    // A script reads a workflow and creates it again. It is a copy.
    let mut copy = other.clone();
    copy["name"] = json!("Copy");
    let copy = admin.create(WORKFLOWS, copy).await;
    assert_ne!(ids(&copy["triggers"]), ids(&other["triggers"]));
    assert_ne!(ids(&copy["actions"]), ids(&other["actions"]));
    let mut same = copy["triggers"].clone();
    for (number, id) in ids(&other["triggers"]).into_iter().enumerate() {
        same[number]["id"] = json!(id);
    }
    assert_eq!(same, other["triggers"]);
    // Also with only the ID, the filter comes along.
    let short = json!({"name": "Short", "triggers": [{"id": trigger, "type": 2}], "actions": []});
    let short = admin.create(WORKFLOWS, short).await;
    assert_eq!(short["triggers"][0]["filter_filename"], "a*");
    assert_ne!(&short["triggers"][0]["id"], trigger);
    // Somebody who sees no trigger learns nothing about its filter.
    let anna = server.user("anna", &["add_workflow"]).await;
    let body = json!({"name": "Anna", "triggers": [{"id": trigger, "type": 2}], "actions": []});
    assert_eq!(
        wrong(&anna.send("POST", WORKFLOWS, body).await),
        ["triggers.0.id"]
    );
}

#[tokio::test]
async fn a_part_can_come_first() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let trigger = json!({"type": 2, "filter_filename": "x*"});
    let trigger = admin.create(TRIGGERS, trigger).await;
    let secret = random_password();
    let action = admin
        .create(ACTIONS, json!({"type": 5, "passwords": [secret]}))
        .await;
    let body = json!({"name": "W", "triggers": [], "actions": []});
    let workflow = admin.create(WORKFLOWS, body).await;
    let place = path(WORKFLOWS, &workflow);
    let body = json!({
        "triggers": [{"id": trigger["id"]}],
        "actions": [{"id": action["id"]}],
    });
    let changed = admin.send("PATCH", &place, body).await;
    assert_eq!(changed.ok()["triggers"][0]["filter_filename"], "x*");
    assert_eq!(changed.json["actions"][0]["passwords"], json!([secret]));

    // The path of a part has the rules of the whole workflow.
    let body = json!({"triggers": [{"type": 1, "filter_filename": "*"}], "actions": [{"type": 7}]});
    let changed = admin.send("PATCH", &place, body).await;
    let trigger = path(TRIGGERS, &changed.ok()["triggers"][0]);
    let answer = admin.send("PATCH", &trigger, json!({"type": 2})).await;
    assert_eq!(wrong(&answer), ["non_field_errors"]);
    let answer = admin
        .send("PATCH", &trigger, json!({"filter_filename": null}))
        .await;
    assert_eq!(wrong(&answer), ["non_field_errors"]);
    let all = json!({"filter_filename": null, "filter_mailrule": null});
    admin.send("PATCH", &trigger, all).await.ok();
}

#[tokio::test]
async fn asterisks_stand_for_the_stored_secrets() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let [first, second, key] = [(); 3].map(|()| random_password());
    let headers = json!({"X-Key": key, "X-Number": 7});
    let url = "https://example.org/a";
    let body = json!({"name": "Secrets", "triggers": [], "actions": [
        {"type": 5, "passwords": [first, second]},
        {"type": 4, "webhook": {"url": url, "headers": headers}},
    ]});
    let old = admin.create(WORKFLOWS, body).await;
    assert_eq!(old["actions"][0]["passwords"], json!([first, second]));
    assert_eq!(old["actions"][1]["webhook"]["headers"], headers);
    let [passwords, webhook] = [0, 1].map(|n| path(ACTIONS, &old["actions"][n]));

    // Nothing of it is readable in the database.
    for (count, rows) in [
        (
            0,
            "depaper_workflow_actions WHERE passwords LIKE '%clear:%'",
        ),
        (
            1,
            "depaper_workflow_actions WHERE passwords LIKE '%sealed:1:%'",
        ),
        (0, "depaper_workflow_webhooks WHERE headers LIKE '%clear:%'"),
        (
            1,
            "depaper_workflow_webhooks WHERE headers LIKE '%sealed:1:%'",
        ),
    ] {
        server.wait_for(count, rows).await;
    }

    let masked = json!({"passwords": [MASK, MASK]});
    let answer = admin.send("PATCH", &passwords, masked).await;
    assert_eq!(answer.ok()["passwords"], json!([first, second]));
    for list in [
        json!([MASK]),
        json!([MASK, "new"]),
        json!([MASK, MASK, MASK]),
    ] {
        let answer = admin
            .send("PATCH", &passwords, json!({"passwords": list}))
            .await;
        assert_eq!(wrong(&answer), ["passwords"], "{list}");
    }

    let hook = |url: &str, headers: Value| json!({"webhook": {"url": url, "headers": headers}});
    let masks = json!({"X-Key": MASK, "X-Number": MASK});
    let answer = admin
        .send("PATCH", &webhook, hook(url, masks.clone()))
        .await;
    assert_eq!(answer.ok()["webhook"]["headers"], headers);
    let one = json!({"X-Number": MASK});
    let answer = admin.send("PATCH", &webhook, hook(url, one)).await;
    assert_eq!(answer.ok()["webhook"]["headers"], json!({"X-Number": 7}));
    // A header counts only for its address and its name.
    let elsewhere = "https://example.net/a";
    let number = json!({"X-Number": MASK});
    for (url, headers) in [
        (elsewhere, number.clone()),
        (url, json!({"X-Other": MASK})),
        (url, json!({"X-Number": MASK, "X-New": "new"})),
    ] {
        let answer = admin.send("PATCH", &webhook, hook(url, headers)).await;
        assert_eq!(wrong(&answer), ["webhook"]);
    }
    let answer = admin
        .send("PATCH", &webhook, hook(elsewhere, json!({"X-Number": 8})))
        .await;
    assert_eq!(answer.ok()["webhook"]["headers"], json!({"X-Number": 8}));

    // Somebody who can only create workflows sees asterisks, also of an own one.
    let anna = server
        .user("anna", &["add_workflow", "view_workflow"])
        .await;
    let body = json!({"name": "Anna", "triggers": [], "actions": [
        {"type": 5, "passwords": [first]},
    ]});
    let created = anna.create(WORKFLOWS, body).await;
    assert_eq!(created["actions"][0]["passwords"], json!([MASK]));
    let mut copy = created.clone();
    copy["name"] = json!("Copy");
    let answer = anna.send("POST", WORKFLOWS, copy).await;
    assert_eq!(wrong(&answer), ["actions.0.passwords"]);
}

/// An installation from before the takeover can have what Depaper would refuse.
#[tokio::test]
async fn an_old_workflow_can_get_another_name() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let body = json!({"name": "Old", "triggers": [{"type": 2}], "actions": [
        {"type": 6}, {"type": 4, "webhook": {"url": "https://example.org/"}}, {"type": 1},
    ]});
    let old = admin.create(WORKFLOWS, body).await;
    let id = &old["id"];
    // Remote OCR without its trigger, a title that never works, a pattern and a web request
    // that nobody can use, and a tag that is not there.
    let sql = format!(
        "UPDATE depaper_workflow_actions SET kind = 7 WHERE workflow_id = {id} AND position = 0;
         UPDATE depaper_workflow_actions SET assign_title = '{{{{ nobody }}}}',
             assign_custom_field_values = '{{\"x\": 1}}' WHERE workflow_id = {id} AND position = 2;
         UPDATE depaper_workflow_webhooks SET url = 'file:///x', params = '{{\"a\": [1]}}',
             headers = '{{\"a b\": \"clear:\\\"c\\\"\"}}';
         UPDATE depaper_workflow_triggers SET match_algorithm = 4, match_text = '(';
         INSERT INTO depaper_workflow_trigger_objects (trigger_id, role, object_kind, object_id)
             SELECT id, 'filter_has_tags', 'tag', 4711 FROM depaper_workflow_triggers;"
    );
    server.test.sql(&sql).await;
    let place = path(WORKFLOWS, &old);
    let read = admin.get(&place).await.ok().clone();
    assert_eq!(
        read["actions"][1]["webhook"]["headers"],
        json!({"a b": "c"})
    );
    assert_eq!(read["triggers"][0]["filter_has_tags"], json!([4711]));
    for body in [json!({"name": "New name"}), json!({"enabled": false})] {
        admin.send("PATCH", &place, body).await.ok();
    }
    // The interface sends the whole object back.
    let mut whole = read.clone();
    whole["enabled"] = json!(true);
    let answer = admin.send("PUT", &place, whole.clone()).await;
    assert_eq!(answer.ok(), &whole);
    // A new mistake of the same kind is refused.
    for (list, field, value) in [
        ("triggers", "match", json!("((")),
        ("triggers", "filter_has_tags", json!([4711, 4712])),
        ("actions", "assign_custom_fields_values", json!({"y": 1})),
    ] {
        let mut whole = read.clone();
        let last = whole[list].as_array().unwrap().len() - 1;
        whole[list][last][field] = value;
        let answer = admin.send("PUT", &place, whole).await;
        assert_eq!(wrong(&answer), [format!("{list}.{last}.{field}")]);
    }
    assert_eq!(admin.get(&place).await.ok(), &whole);
}

/// Nobody could enter these values today, and spaces around a text would go away.
#[tokio::test]
async fn an_unchanged_value_stays_as_it_is() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let body = json!({"name": "Old", "triggers": [{"type": 2}], "actions": [
        {"type": 3, "email": {"subject": "s", "body": "b", "to": "a@example.org"}},
    ]});
    let old = admin.create(WORKFLOWS, body).await;
    server
        .test
        .sql(
            "UPDATE depaper_workflow_triggers SET match_text = ' a ', match_algorithm = 3,
                 sources = '5', schedule_interval_days = 0, filter_filename = ' *.pdf',
                 schedule_date_field = 'never';
             UPDATE depaper_workflow_emails SET subject = '', recipients = ' x ';
             UPDATE depaper_workflow_actions SET assign_title = ' {{ doc_id }} ';",
        )
        .await;
    let place = path(WORKFLOWS, &old);
    let read = admin.get(&place).await.ok().clone();
    assert_eq!(read["triggers"][0]["match"], " a ");
    let mut whole = read.clone();
    whole["order"] = json!(7);
    assert_eq!(admin.send("PUT", &place, whole.clone()).await.ok(), &whole);
    for (path, part) in [
        (path(TRIGGERS, &read["triggers"][0]), &read["triggers"][0]),
        (path(ACTIONS, &read["actions"][0]), &read["actions"][0]),
    ] {
        assert_eq!(admin.send("PUT", &path, part.clone()).await.ok(), part);
    }
    // Another field of the same trigger does not touch them either.
    whole["triggers"][0]["filter_path"] = json!("/a/*");
    assert_eq!(admin.send("PUT", &place, whole.clone()).await.ok(), &whole);
    // What somebody enters has the usual form.
    whole["triggers"][0]["match"] = json!(" b ");
    let answer = admin.send("PUT", &place, whole.clone()).await;
    assert_eq!(answer.ok()["triggers"][0]["match"], "b");
    whole["actions"][0]["email"]["include_document"] = json!(true);
    let answer = admin.send("PUT", &place, whole).await;
    assert_eq!(wrong(&answer), ["actions.0.email.subject"]);
}

#[tokio::test]
async fn a_header_has_a_limit() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    for (length, is_good) in [(7_990, true), (8_000, false)] {
        let headers = json!({"X-Long-Key": "x".repeat(length)});
        let webhook = json!({"url": "https://example.org/", "headers": headers});
        let answer = admin
            .send("POST", ACTIONS, json!({"type": 4, "webhook": webhook}))
            .await;
        assert_eq!(answer.status == 201, is_good, "{length}");
    }
}

#[tokio::test]
async fn each_path_needs_its_own_right() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    // Rules with mail have a separate administrator check.
    let rule = json!({"name":"Local", "triggers":[{"type":2}], "actions":[{"type":1},{"type":6}]});
    let old = admin.create(WORKFLOWS, rule).await;
    let hidden = json!({"name": "Hidden", "owner": admin.id});
    let hidden = admin.create("/api/tags/", hidden).await["id"].clone();
    let workflow = path(WORKFLOWS, &old);
    let action = path(ACTIONS, &old["actions"][0]);
    let new = json!({"name": "New", "triggers": [], "actions": []});

    let anna = server.user("anna", &["view_workflow"]).await;
    anna.send("PATCH", &workflow, json!({"enabled": false}))
        .await
        .refused(403);
    anna.send("POST", WORKFLOWS, new.clone()).await.refused(403);
    anna.send("PATCH", &action, json!({"type": 6}))
        .await
        .refused(403);
    let bert = server
        .user("bert", &["change_workflow", "view_workflow", "view_tag"])
        .await;
    bert.send("PATCH", &workflow, json!({"order": 3}))
        .await
        .ok();
    bert.send("PATCH", &action, json!({"type": 6}))
        .await
        .refused(403);
    bert.delete(&workflow).await.refused(403);
    let carl = server
        .user("carl", &["change_workflowaction", "view_workflowaction"])
        .await;
    carl.send("PATCH", &action, json!({"type": 6})).await.ok();
    carl.send("PATCH", &workflow, json!({"order": 4}))
        .await
        .refused(403);

    // A hidden tag is like a missing one, and stays when it is there already.
    let tag = json!({"actions": [{"type": 1, "assign_tags": [hidden]}]});
    let answer = bert.send("PATCH", &workflow, tag.clone()).await;
    assert_eq!(wrong(&answer), ["actions.0.assign_tags"]);
    let changed = admin.send("PATCH", &workflow, tag).await.ok().clone();
    let mut whole = changed.clone();
    whole["name"] = json!("Of Bert");
    let answer = bert.send("PUT", &workflow, whole).await;
    assert_eq!(answer.ok()["actions"][0]["assign_tags"], json!([hidden]));
}
