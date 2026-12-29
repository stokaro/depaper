//! Saved views as a client sees them: the checks of #101 and #102. The rules
//! have their tests in `crates/core/tests`, on every system.

mod common;

use common::{Answer, Server, TestDatabase, User};
use depaper_core::SavedView;
use depaper_database::System;
use serde_json::{Value, json};

const VIEWS: &str = "/api/saved_views/";
const SETTINGS: &str = "/api/ui_settings/";
const EDITOR: [&str; 8] = [
    "view_savedview",
    "add_savedview",
    "change_savedview",
    "delete_savedview",
    "view_customfield",
    "view_uisettings",
    "add_uisettings",
    "change_uisettings",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

fn path(view: &Value) -> String {
    format!("{VIEWS}{}/", view["id"])
}

/// A request in version 9 of the API.
async fn old(user: &User<'_>, method: &str, path: &str, json: Value) -> Answer {
    let request = user.request(method, path);
    let request = request.header("accept", "application/json; version=9");
    match json {
        Value::Null => request.send().await,
        json => request.json(&json).send().await,
    }
}

/// The lists in the preferences of a user.
async fn lists(user: &User<'_>) -> Value {
    user.get(SETTINGS).await.ok()["settings"]["saved_views"].clone()
}

#[tokio::test]
async fn a_view_has_the_form_of_the_contract() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let input = json!({ "name": "a", "filter_rules": [] });
    let new = anna.create(VIEWS, input.clone()).await;
    let mut expected = json!({
        "id": new["id"],
        "name": "a",
        "icon": "funnel",
        "sort_field": null,
        "sort_reverse": false,
        "filter_rules": [],
        "page_size": null,
        "display_mode": null,
        "display_fields": null,
        "owner": anna.id,
        "user_can_change": true,
    });
    assert_eq!(new, expected);
    anna.send("POST", VIEWS, input).await.wrong(&["error"]);

    let all = json!({
        "name": "b",
        "icon": "upc-scan",
        "sort_field": "added",
        "sort_reverse": true,
        "filter_rules": [{ "rule_type": 3, "value": null }, { "rule_type": 48, "value": "" }],
        "page_size": 50,
        "display_mode": "smallCards",
        "display_fields": ["title", "tag", "title"],
    });
    for (name, value) in all.as_object().unwrap() {
        expected[name] = value.clone();
    }
    let changed = anna.send("PUT", &path(&new), all).await;
    assert_eq!(changed.ok(), &expected);
    assert_eq!(anna.get(&path(&new)).await.ok(), &expected);
    // Everything that is not in the request stays, also for `PUT`.
    let rest = json!({ "name": "c", "filter_rules": [] });
    let changed = anna.send("PUT", &path(&new), rest).await;
    expected["name"] = "c".into();
    expected["filter_rules"] = json!([]);
    assert_eq!(changed.ok(), &expected);

    let nothing = json!({
        "sort_field": null, "page_size": null, "display_mode": null, "display_fields": [],
    });
    let changed = anna.send("PATCH", &path(&new), nothing.clone()).await;
    for name in nothing.as_object().unwrap().keys() {
        expected[name] = Value::Null;
    }
    assert_eq!(changed.ok(), &expected);
    let reader = server.user("reader", &["view_savedview"]).await;
    reader.get(VIEWS).await.ok();
    reader.get(&path(&new)).await.refused(404);
    reader.send("POST", VIEWS, json!({})).await.refused(403);
    let nobody = server.user("nobody", &["view_document"]).await;
    nobody.get(VIEWS).await.refused(403);
    assert_eq!(anna.delete(&path(&new)).await.status, 204);
    anna.get(&path(&new)).await.refused(404);
}

#[tokio::test]
async fn a_wrong_value_has_its_place() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let own = anna.create(VIEWS, json!({ "name": "Own", "filter_rules": [] }));
    let own = own.await;
    let rules = |rules: Value| json!({ "filter_rules": rules });
    for (json, fields) in [
        (json!({ "name": "" }), &["name"][..]),
        (json!({ "name": null }), &["name"]),
        (json!({ "name": "x".repeat(129) }), &["name"]),
        (json!({ "icon": "dragon" }), &["icon"]),
        (json!({ "icon": null }), &["icon"]),
        (json!({ "display_mode": "list" }), &["display_mode"]),
        (json!({ "page_size": 0 }), &["page_size"]),
        (json!({ "page_size": "" }), &["page_size"]),
        (json!({ "page_size": 2_147_483_648_i64 }), &["page_size"]),
        (json!({ "sort_field": "x".repeat(129) }), &["sort_field"]),
        (json!({ "sort_reverse": null }), &["sort_reverse"]),
        (json!({ "display_fields": "title" }), &["display_fields"]),
        (json!({ "display_fields": "" }), &["display_fields"]),
        (json!({ "display_fields": [null] }), &["display_fields"]),
        (
            json!({ "display_fields": ["title", "nope"] }),
            &["non_field_errors"],
        ),
        (
            json!({ "display_fields": ["Title"] }),
            &["non_field_errors"],
        ),
        (
            json!({ "display_fields": ["custom_field_1"] }),
            &["non_field_errors"],
        ),
        (
            json!({ "display_fields": ["custom_field_01"] }),
            &["non_field_errors"],
        ),
        (
            json!({ "display_fields": ["custom_field_"] }),
            &["non_field_errors"],
        ),
        (rules(Value::Null), &["filter_rules"]),
        (rules(json!("x")), &["filter_rules"]),
    ] {
        let answer = anna.send("PATCH", &path(&own), json).await;
        answer.wrong(fields);
    }
    for json in [
        json!({ "name": "New" }),
        json!({ "name": "New", "filter_rules": null }),
    ] {
        anna.send("POST", VIEWS, json.clone())
            .await
            .wrong(&["filter_rules"]);
        anna.send("PUT", &path(&own), json)
            .await
            .wrong(&["filter_rules"]);
    }

    // The place of a wrong rule is a number, as in the list of the client.
    let right = json!({ "rule_type": 50, "value": "x".repeat(255) });
    for (wrong, field) in [
        (json!({ "rule_type": 51, "value": "1" }), "rule_type"),
        (json!({ "rule_type": -1, "value": "1" }), "rule_type"),
        (json!({ "rule_type": null, "value": "1" }), "rule_type"),
        (json!({ "value": "1" }), "rule_type"),
        (json!({ "rule_type": 1, "value": "x".repeat(256) }), "value"),
        (json!({ "rule_type": 1, "value": ["x"] }), "value"),
        (json!(1), "non_field_errors"),
    ] {
        let json = rules(json!([right, wrong]));
        let answer = anna.send("PATCH", &path(&own), json).await;
        answer.wrong(&["filter_rules"]);
        let problem = &answer.json["filter_rules"]["1"][field];
        assert!(problem.is_array(), "{wrong}: {}", answer.text);
        assert_eq!(answer.json["filter_rules"].as_object().unwrap().len(), 1);
    }
    let after = anna.get(&path(&own)).await;
    assert_eq!(after.ok(), &own);
    let changed = anna.send("PATCH", &path(&own), rules(json!([right]))).await;
    assert_eq!(changed.ok()["filter_rules"], json!([right]));
}

#[tokio::test]
async fn filter_rules_come_back_as_they_were() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let rules: Vec<_> = (0..51)
        .map(|number| json!({ "rule_type": 50 - number, "value": format!("{number}") }))
        .chain([
            json!({ "rule_type": 6, "value": null }),
            json!({ "rule_type": 6, "value": "" }),
        ])
        .collect();
    let new = json!({ "name": "All", "filter_rules": rules });
    let new = anna.create(VIEWS, new).await;
    assert_eq!(new["filter_rules"], json!(rules));
    let renamed = anna
        .send("PATCH", &path(&new), json!({ "name": "Name" }))
        .await;
    assert_eq!(renamed.ok()["filter_rules"], json!(rules));
    assert_eq!(
        anna.get(VIEWS).await.results()[0]["filter_rules"],
        json!(rules)
    );
    // A rule without a value has none, and a number is as good as a text.
    let rules = json!([{ "rule_type": "3" }, { "rule_type": 2, "value": 5, "more": 1 }]);
    let changed = anna
        .send("PATCH", &path(&new), json!({ "filter_rules": rules }))
        .await;
    let expected = json!([{ "rule_type": 3, "value": null }, { "rule_type": 2, "value": "5" }]);
    assert_eq!(changed.ok()["filter_rules"], expected);
}

/// The list ignores a parameter that it does not know. Then a view would show
/// all documents.
#[tokio::test]
async fn the_document_list_knows_the_parameter_of_each_rule() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let parameters = &server.schema()["paths"]["/api/documents/"]["get"]["parameters"];
    let known: Vec<_> = parameters.as_array().unwrap().iter().collect();
    let empty = ["correspondent", "document_type", "storage_path"];
    let empty = empty.map(|name| format!("{name}__isnull"));
    // Links of older clients have these two.
    let old = ["title__icontains", "title_content"].map(str::to_owned);
    let of_rules = SavedView::RULE_PARAMETERS.map(str::to_owned);
    for name in of_rules.into_iter().chain(empty).chain(old) {
        let parameter = known.iter().find(|parameter| parameter["name"] == *name);
        let parameter = parameter.unwrap_or_else(|| panic!("the list does not know {name}"));
        let value = match (&parameter["schema"]["type"], &parameter["schema"]["format"]) {
            (_, format) if format == "date" => "2024-01-02",
            (kind, _) if kind == "boolean" => "true",
            _ => "1",
        };
        let answer = admin.get(&format!("/api/documents/?{name}={value}")).await;
        match name.as_str() {
            // The archive is empty, and 1 is not a custom field query.
            "more_like_id" => assert_eq!(answer.status, 403),
            "custom_field_query" => answer.wrong(&[&name]),
            _ => drop(answer.ok()),
        }
    }
}

#[tokio::test]
async fn a_list_is_in_the_order_of_the_names() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    for name in ["b", "Ä", "C", "a 2"] {
        anna.create(
            VIEWS,
            json!({ "name": name, "filter_rules": [], "page_size": 1 }),
        )
        .await;
    }
    let sorted = ["Ä", "a 2", "b", "C"];
    let mut reversed = sorted;
    reversed.reverse();
    for (query, expected) in [
        ("", sorted),
        ("ordering=name", sorted),
        ("ordering=-name", reversed),
        ("ordering=-id", sorted),
        ("name__icontains=b&id=1", sorted),
    ] {
        let list = anna.get(&format!("{VIEWS}?{query}")).await;
        list.ok();
        assert_eq!(list.names(), expected, "{query}");
    }
}

#[tokio::test]
async fn version_9_shows_the_places_of_the_own_views() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let admin = server.superuser("admin").await;
    let settings = json!({ "settings": { "own": 1, "saved_views": { "more": true } } });
    anna.send("POST", SETTINGS, settings).await.ok();
    let new = json!({
        "name": "a", "filter_rules": [], "show_on_dashboard": true, "show_in_sidebar": true,
    });
    let new = old(&anna, "POST", VIEWS, new).await;
    assert_eq!(new.status, 201, "{}", new.text);
    let new = new.json;
    assert_eq!(
        (&new["show_on_dashboard"], &new["show_in_sidebar"]),
        (&json!(true), &json!(true))
    );
    let mut expected = json!({
        "more": true,
        "dashboard_views_visible_ids": [new["id"]],
        "sidebar_views_visible_ids": [new["id"]],
    });
    assert_eq!(lists(&anna).await, expected);

    // Version 10 does not have the fields, and does not read them.
    let flags = json!({ "show_on_dashboard": false, "show_in_sidebar": "x" });
    let answer = anna.send("PATCH", &path(&new), flags).await;
    for name in ["show_on_dashboard", "show_in_sidebar"] {
        assert_eq!(answer.ok().get(name), None);
        assert_eq!(anna.get(VIEWS).await.results()[0].get(name), None);
    }
    assert_eq!(lists(&anna).await, expected);

    let hide = json!({ "show_on_dashboard": false });
    let answer = old(&anna, "PATCH", &path(&new), hide).await;
    let flags = |answer: &Answer| {
        let view = answer.ok();
        (
            view["show_on_dashboard"].clone(),
            view["show_in_sidebar"].clone(),
        )
    };
    assert_eq!(flags(&answer), (json!(false), json!(true)));
    expected["dashboard_views_visible_ids"] = json!([]);
    assert_eq!(lists(&anna).await, expected);
    let replace = json!({ "name": "b", "filter_rules": [] });
    let answer = old(&anna, "PUT", &path(&new), replace).await;
    assert_eq!(flags(&answer), (json!(false), json!(true)));
    let null = json!({ "show_on_dashboard": null });
    old(&anna, "PATCH", &path(&new), null)
        .await
        .wrong(&["show_on_dashboard"]);

    // Nobody sees the choice of another user.
    let answer = old(&admin, "GET", &path(&new), Value::Null).await;
    assert_eq!(flags(&answer), (json!(false), json!(false)));
    let show = json!({ "show_on_dashboard": true });
    let answer = old(&admin, "PATCH", &path(&new), show.clone()).await;
    assert_eq!(flags(&answer), (json!(true), json!(false)));
    assert_eq!(lists(&anna).await, expected);

    // Somebody who can only see the view cannot change it, not even the own
    // dashboard.
    let bert = server.user("bert", &EDITOR).await;
    let share = json!({ "set_permissions": { "view": { "users": [bert.id], "groups": [] } } });
    anna.send("PATCH", &path(&new), share).await.ok();
    old(&bert, "GET", &path(&new), Value::Null).await.ok();
    old(&bert, "PATCH", &path(&new), show).await.refused(403);

    assert_eq!(anna.delete(&path(&new)).await.status, 204);
    expected["sidebar_views_visible_ids"] = json!([]);
    assert_eq!(lists(&anna).await, expected);
    assert_eq!(anna.get(SETTINGS).await.ok()["settings"]["own"], 1);
    assert_eq!(
        lists(&admin).await,
        json!({ "dashboard_views_visible_ids": [] })
    );
}

#[tokio::test]
async fn a_view_forgets_a_deleted_custom_field() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let field = json!({ "name": "Field", "data_type": "string" });
    let field = admin.create("/api/custom_fields/", field).await;
    let column = format!("custom_field_{}", field["id"]);
    let new = json!({
        "name": "View",
        "sort_field": column,
        "display_fields": ["title", column],
        "filter_rules": [{ "rule_type": 38, "value": field["id"].to_string() }],
    });
    let mut expected = admin.create(VIEWS, new.clone()).await;
    assert_eq!(expected["display_fields"], new["display_fields"]);
    let deleted = admin
        .delete(&format!("/api/custom_fields/{}/", field["id"]))
        .await;
    assert_eq!(deleted.status, 204);
    expected["sort_field"] = "created".into();
    expected["display_fields"] = json!(["title"]);
    assert_eq!(admin.get(&path(&expected)).await.ok(), &expected);
}
