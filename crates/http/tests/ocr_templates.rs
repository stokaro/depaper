//! A form, the parts of its pages, and the decision about who can turn it on.
mod common;

use common::{Server, TestDatabase, grants};
use depaper_database::System;
use serde_json::{Value, json};

const LIST: &str = "/api/ocr_templates/";
const RIGHTS: [&str; 5] = [
    "view_ocrtemplate",
    "add_ocrtemplate",
    "change_ocrtemplate",
    "delete_ocrtemplate",
    "view_document",
];

const MANY: &str = "/api/documents/run_zone_ocr/";

#[tokio::test]
async fn read_zones_only_for_documents_the_caller_can_edit_and_templates_they_can_see() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let edit = ["view_document", "change_document", "view_ocrtemplate"];
    let anna = server.user("anna", &edit).await;
    let ben = server.user("ben", &RIGHTS).await;
    let admin = server.superuser("admin").await;
    let db = &server.test.database;
    let id = common::NewDocument {
        owner: Some(anna.id),
        ..Default::default()
    }
    .insert(db)
    .await;
    let other = common::NewDocument {
        owner: Some(ben.id),
        ..Default::default()
    }
    .insert(db)
    .await;
    let one = |id| format!("/api/documents/{id}/run-zone-ocr/");
    let skipped = json!({"result":"skipped","reason":"no_template"});
    assert_eq!(anna.send("POST", &one(id), json!({})).await.ok(), &skipped);
    assert_eq!(anna.send("POST", &one(other), json!({})).await.status, 404);
    assert_eq!(ben.send("POST", &one(other), json!({})).await.status, 403);
    anna.send("POST", MANY, json!({"documents":[4711]}))
        .await
        .wrong(&["documents"]);
    let wrong = format!("{}?version={other}", one(id));
    assert_eq!(anna.send("POST", &wrong, json!({})).await.status, 404);
    let shared = admin
        .send(
            "PATCH",
            &format!("/api/documents/{other}/"),
            json!({"set_permissions":grants(&[anna.id],&[])}),
        )
        .await;
    shared.ok();
    assert_eq!(anna.send("POST", &one(other), json!({})).await.status, 403);
    assert_eq!(
        anna.send("POST", MANY, json!({"documents":[id,other]}))
            .await
            .status,
        403
    );
    let mut definition = form();
    definition["enabled"] = false.into();
    let template = ben.create(LIST, definition).await;
    let chosen = json!({"template":template["id"]});
    let batch = json!({"documents":[id],"template":template["id"], "from_webui":true});
    for (url, body) in [(one(id), chosen.clone()), (MANY.to_owned(), batch.clone())] {
        anna.send("POST", &url, body).await.wrong(&["template"]);
    }
    let share = json!({"set_permissions":grants(&[anna.id],&[])});
    ben.send("PATCH", &path(&template), share).await.ok();
    assert_eq!(anna.send("POST", &one(id), json!({})).await.ok(), &skipped);
    for (url, body) in [(one(id), chosen), (MANY.to_owned(), batch)] {
        let task = anna.send("POST", &url, body).await;
        assert_eq!(task.ok()["result"], "OK");
        assert!(task.json["task_id"].is_string());
    }
}

const TRY: &str = "/api/ocr_templates/test-zone/";

#[tokio::test]
async fn a_preview_needs_both_rights_and_hides_other_peoples_documents() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let anna = server.user("anna", &RIGHTS).await;
    let ben = server.user("ben", &RIGHTS).await;
    let id = common::NewDocument {
        owner: Some(anna.id),
        ..common::NewDocument::titled("Letter")
    }
    .insert(&server.test.database)
    .await;
    let page = |id| format!("{LIST}document-page-image/{id}/1/");
    let input = |id: i64| json!({"document":id, "zone":{"width":2,"height":3}});
    for (name, right) in [("cam", "view_document"), ("dan", "view_ocrtemplate")] {
        let user = server.user(name, &[right]).await;
        assert_eq!(user.get(&page(id)).await.status, 403);
        assert_eq!(user.send("POST", TRY, input(id)).await.status, 403);
    }
    let hidden = ben.get(&page(id)).await;
    let unknown = ben.get(&page(4711)).await;
    assert_eq!(hidden.status, 404);
    assert_eq!(unknown.status, 404);
    assert_eq!(hidden.json, unknown.json);
    let hidden = ben.send("POST", TRY, input(id)).await;
    let unknown = ben.send("POST", TRY, input(4711)).await;
    hidden.wrong(&["document"]);
    unknown.wrong(&["document"]);
    assert_eq!(hidden.json, unknown.json);
    let test = async |url: String| anna.send("POST", &url, input(id)).await;
    for version in ["4711", "invalid"] {
        assert_eq!(test(format!("{TRY}?version={version}")).await.status, 404);
    }
    assert_eq!(
        anna.get(&format!("{LIST}document-page-image/{id}/0/"))
            .await
            .status,
        404
    );
}

#[tokio::test]
async fn a_test_needs_a_document_and_a_rectangle_without_a_name_or_a_target() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let anna = server.user("anna", &RIGHTS).await;
    for extra in [
        json!({"page": 0}),
        json!({"page": -2}),
        json!({"date_format":"invalid"}),
        json!({"validation_regex":"["}),
    ] {
        let mut zone = json!({"width":2, "height":2});
        zone.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        anna.send("POST", TRY, json!({"document":4711, "zone":zone}))
            .await
            .wrong(&["zone"]);
    }
    anna.send("POST", TRY, json!({}))
        .await
        .wrong(&["document", "zone"]);
    for zone in [
        json!({}),
        json!({"width":1,"height":2}),
        json!({"width":2,"height":1}),
    ] {
        anna.send("POST", TRY, json!({"document":4711, "zone":zone}))
            .await
            .wrong(&["zone"]);
    }
}

fn form() -> Value {
    json!({"name":"Bank","source_width":100,"source_height":80,"zones":[rectangle()]})
}

fn rectangle() -> Value {
    json!({"name":"Number","target":"title","x":10,"y":0,"width":90,"height":80})
}

fn path(form: &Value) -> String {
    format!("{LIST}{}/", form["id"])
}

on_every_system! {
    async fn replacing_zones_checks_the_previous_list_under_the_lock(database: TestDatabase) {
        let server = Server::new(database).await;
        let anna = server.user("anna", &RIGHTS).await;
        let old = anna.create(LIST, form()).await;
        let one = path(&old);
        let expected = json!({"zones": old["zones"], "source_width": 100, "source_height": 80});
        let mut zone = rectangle();
        zone["x"] = 5.into();
        let update = json!({"expected": expected, "zones": [zone]});
        let saved = anna.send("PATCH", &one, update).await;
        assert_ne!(saved.ok()["zones"], old["zones"]);
        let stale = json!({"expected": expected, "zones": [], "name": "Changed"});
        assert_eq!(anna.send("PATCH", &one, stale).await.status, 409);
        assert_eq!(anna.get(&one).await.ok(), saved.ok());
    }
}

on_every_system! {
    async fn replacing_the_zones_is_explicit_and_atomic(database: TestDatabase) {
        let server = Server::new(database).await;
        let anna = server.user("anna", &RIGHTS).await;
        let old = anna.create(LIST, form()).await;
        let one = path(&old);
        let id = &old["zones"][0]["id"];
        assert!(id.is_i64());
        assert!(old["created"].is_string() && old["updated"].is_string());
        assert_eq!(
            old,
            json!({
                "name":"Bank","id":old["id"],"match":"","matching_algorithm":1,"is_insensitive":true,
                "source_width":100,"source_height":80,"enabled":true,"sample_document":null,
                "combine_formats":{},"created":old["created"],"updated":old["updated"],
                "owner":anna.id,"user_can_change":true,
                "zones":[{"id":id,"name":"Number","target":"title","custom_field":null,"page":null,
                "x":10,"y":0,"width":90,"height":80,"zone_source_width":null,"zone_source_height":null,
                "order":0,"ocr_language":"eng","transform":"strip","date_format":"","validation_regex":""}]
            })
        );
        assert_eq!(anna.send("POST", LIST, form()).await.status, 400);
        let disabled = anna.send("PATCH", &one, json!({"enabled":false})).await;
        assert_eq!(disabled.ok()["zones"], old["zones"]);
        let bad = anna
            .send(
                "PATCH",
                &one,
                json!({"name":"Other","zones":[rectangle(),{"name":"Day"}]}),
            )
            .await;
        bad.wrong(&["zones"]);
        for key in ["x", "y", "width", "height"] {
            assert!(bad.json["zones"]["1"][key].is_array(), "{}", bad.text);
        }
        assert_eq!(anna.get(&one).await.ok(), disabled.ok());
        let saved = anna
            .send("PATCH", &one, json!({"zones":[rectangle()]}))
            .await;
        assert_ne!(&saved.ok()["zones"][0]["id"], id);
        assert_eq!(saved.json["created"], old["created"]);
        assert_ne!(saved.json["updated"], old["updated"]);
        assert_eq!(
            anna.send("PATCH", &one, json!({"zones":[]})).await.ok()["zones"],
            json!([])
        );
        assert_eq!(anna.delete(&one).await.status, 204);
        anna.get(&one).await.refused(404);
    }
}

on_every_system! {
    async fn only_the_owner_or_an_administrator_can_turn_a_template_on(database: TestDatabase) {
        let server = Server::new(database).await;
        let anna = server.user("anna", &RIGHTS).await;
        let ben = server.user("ben", &RIGHTS).await;
        let admin = server.superuser("admin").await;
        let one = path(&anna.create(LIST, form()).await);
        ben.get(&one).await.refused(404);
        assert_eq!(ben.get(LIST).await.ok()["count"], 0);
        let share = |rights| json!({"set_permissions":rights,"enabled":false});
        anna.send("PATCH", &one, share(grants(&[ben.id], &[])))
            .await
            .ok();
        assert_eq!(ben.get(&one).await.ok()["user_can_change"], false);
        ben.send("PATCH", &one, json!({"name":"Other"}))
            .await
            .refused(403);
        anna.send("PATCH", &one, share(grants(&[ben.id], &[ben.id])))
            .await
            .ok();
        let result = ben
            .send("PATCH", &one, json!({"name":"Other","enabled":true}))
            .await;
        assert_eq!(result.ok()["name"], "Other");
        assert_eq!(result.json["enabled"], false);
        for change in [json!({"owner":ben.id}), share(grants(&[], &[]))] {
            ben.send("PATCH", &one, change).await.refused(403);
        }
        let change = json!({"enabled":true,"owner":ben.id});
        assert_eq!(
            anna.send("PATCH", &one, change.clone()).await.ok()["enabled"],
            false
        );
        assert_eq!(ben.send("PATCH", &one, change).await.ok()["enabled"], true);
        let mut gift = form();
        gift["owner"] = ben.id.into();
        assert_eq!(anna.create(LIST, gift.clone()).await["enabled"], false);
        gift["name"] = "Third".into();
        assert_eq!(admin.create(LIST, gift).await["enabled"], true);
        let request = json!({"owner":anna.id, "enabled":true});
        assert_eq!(
            admin.send("PATCH", &one, request).await.ok()["enabled"],
            true
        );
    }
}

#[tokio::test]
async fn a_shared_editor_may_keep_a_hidden_sample_but_cannot_choose_one() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let anna = server.user("anna", &RIGHTS).await;
    let ben = server.user("ben", &RIGHTS).await;
    let make = async |title| {
        common::NewDocument {
            owner: Some(anna.id),
            ..common::NewDocument::titled(title)
        }
        .insert(&server.test.database)
        .await
    };
    let first = make("First").await;
    let second = make("Second").await;
    let mut input = form();
    input["sample_document"] = first.into();
    input["set_permissions"] = grants(&[ben.id], &[ben.id]);
    let one = path(&anna.create(LIST, input).await);
    let send = async |id: i64| {
        ben.send("PATCH", &one, json!({"name":"Other","sample_document":id}))
            .await
    };
    let hidden = send(second).await;
    hidden.wrong(&["sample_document"]);
    send(4711).await.wrong(&["sample_document"]);
    assert_eq!(anna.get(&one).await.ok()["name"], "Bank");
    assert_eq!(send(first).await.ok()["name"], "Other");
}

on_every_system! {
    async fn a_removed_field_leaves_its_zone_and_the_other_formats(database: TestDatabase) {
        let server = Server::new(database).await;
        let admin = server.superuser("admin").await;
        let field = async |kind: &str| {
            let extra = if kind == "select" {
                json!({"select_options":[{"label":"One"}]})
            } else {
                Value::Null
            };
            let data = json!({"name":kind,"data_type":kind,"extra_data":extra});
            admin.create("/api/custom_fields/", data).await["id"]
                .as_i64()
                .unwrap()
        };
        let mut input = form();
        let mut number = rectangle();
        number["target"] = "custom_field".into();
        number["name"] = "Account".into();
        number["order"] = (-2).into();
        for kind in ["documentlink", "select"] {
            number["custom_field"] = field(kind).await.into();
            input["zones"] = json!([number]);
            admin
                .send("POST", LIST, input.clone())
                .await
                .wrong(&["zones"]);
        }
        let id = field("string").await;
        number["custom_field"] = id.into();
        input["zones"] = json!([number]);
        input["zones"][0]["target"] = "title".into();
        admin
            .send("POST", LIST, input.clone())
            .await
            .wrong(&["zones"]);
        input["zones"] = json!([rectangle(), number]);
        input["combine_formats"] = json!({(id.to_string()):"No. {Account}","title":"Invoice {Number}"});
        let created = admin.create(LIST, input).await;
        let zones = &created["zones"];
        assert_eq!(zones[0]["custom_field"], id);
        assert_eq!(zones[1]["name"], "Number");
        assert_eq!(
            admin
                .delete(&format!("/api/custom_fields/{id}/"))
                .await
                .status,
            204
        );
        let after = admin.get(&path(&created)).await;
        assert_eq!(after.ok()["zones"][0]["id"], zones[0]["id"]);
        assert!(after.json["zones"][0]["custom_field"].is_null());
        assert_eq!(
            after.json["combine_formats"],
            json!({"title":"Invoice {Number}"})
        );
    }
}

#[tokio::test]
async fn a_template_name_is_unique_for_each_owner_including_no_owner() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let anna = server.user("anna", &RIGHTS).await;
    let ben = server.user("ben", &RIGHTS).await;
    anna.create(LIST, form()).await;
    ben.create(LIST, form()).await;
    let mut free = form();
    free["owner"] = Value::Null;
    anna.create(LIST, free.clone()).await;
    assert_eq!(ben.send("POST", LIST, free).await.status, 400);
    assert_eq!(anna.get(LIST).await.ok()["count"], 2);
    let none = server.user("none", &[]).await;
    none.get(LIST).await.refused(403);
    none.send("POST", LIST, form()).await.refused(403);
}

#[tokio::test]
async fn the_source_size_still_applies_after_a_change() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.superuser("admin").await;
    let old = user.create(LIST, form()).await;
    let one = path(&old);
    for change in [
        json!({"source_width":99}),
        json!({"source_height":79}),
        json!({"matching_algorithm":6}),
        json!({"zones":[rectangle(),rectangle()]}),
        json!({"combine_formats":{"asn":"{Number}"}}),
    ] {
        let answer = user.send("PATCH", &one, change).await;
        assert_eq!(answer.status, 400, "{}", answer.text);
    }
    for (field, value) in [
        ("width", json!(91)),
        ("page", json!(0)),
        ("page", json!(-2)),
        ("ocr_language", json!("eng+")),
        ("ocr_language", json!("/Latin")),
        ("validation_regex", json!("(a")),
        ("date_format", json!("%Y-%m")),
        ("x", json!(i32::MAX)),
    ] {
        let mut zone = rectangle();
        zone[field] = value;
        let answer = user.send("PATCH", &one, json!({"zones":[zone]})).await;
        assert_eq!(answer.status, 400, "{field}: {}", answer.text);
    }
    assert_eq!(user.get(&one).await.ok(), &old);
    let mut zone = rectangle();
    zone["zone_source_width"] = 100.into();
    zone["ocr_language"] = "eng+script/Latin".into();
    zone["page"] = (-1).into();
    zone["date_format"] = "%d.%m.%Y".into();
    user.send("PATCH", &one, json!({"zones":[zone],"source_width":1}))
        .await
        .ok();
}

#[tokio::test]
async fn validation_checks_real_dates_and_shows_which_zone_is_wrong() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let user = server.superuser("admin").await;
    let one = path(&user.create(LIST, form()).await);
    let send = async |field: &str, text: &str| {
        let mut zone = rectangle();
        zone[field] = text.into();
        user.send("PATCH", &one, json!({"zones":[zone]})).await
    };
    for date in [
        "%Y-%m-%d %H:%M",
        "%d.%m.%Y %H:%M:%S.%f",
        "%Y-%j",
        "%b %d %Y",
        "%Y-%m-%e",
        "%m/%d/%y",
        "%Y%m%d",
        "%Y %W %w",
    ] {
        let answer = send("date_format", date).await;
        assert_eq!(answer.status, 200, "{date}: {}", answer.text);
    }
    for date in [
        "%F",
        "%D",
        "%Y-%m",
        "%Y-%m-23",
        "%Y%%m%d",
        "%Y-%m-%d %Q",
        "%G-W%V-%u",
    ] {
        let answer = send("date_format", date).await;
        assert_eq!(answer.status, 400, "{date}");
        assert!(answer.json["zones"]["0"]["date_format"].is_array());
    }
    send("ocr_language", "").await.wrong(&["zones"]);
    let bad = user.send("PATCH", &one, json!({"source_width":99})).await;
    assert!(bad.json["zones"].is_array());
    let change = json!({"combine_formats":{"title":123}});
    assert_eq!(
        user.send("PATCH", &one, change).await.ok()["combine_formats"]["title"],
        "123"
    );
}

#[tokio::test]
async fn changing_a_field_type_does_not_discard_its_old_zone() {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let admin = server.superuser("admin").await;
    let field = admin
        .create(
            "/api/custom_fields/",
            json!({"name":"Customer","data_type":"string"}),
        )
        .await;
    let mut input = form();
    input["zones"][0]["target"] = "custom_field".into();
    input["zones"][0]["custom_field"] = field["id"].clone();
    let created = admin.create(LIST, input).await;
    let one = path(&created);
    let change = json!({"data_type":"documentlink"});
    admin
        .send(
            "PATCH",
            &format!("/api/custom_fields/{}/", field["id"]),
            change,
        )
        .await
        .ok();
    let renamed = admin.send("PATCH", &one, json!({"name":"New"})).await;
    assert_eq!(renamed.ok()["zones"], created["zones"]);
    admin
        .send("PATCH", &one, json!({"zones":created["zones"]}))
        .await
        .wrong(&["zones"]);
}

on_every_system! {
    async fn formats_must_fit_the_column_before_a_template_changes(database: TestDatabase) {
        let maria = database.settings.system() == System::MariaDb;
        let server = Server::new(database).await;
        let user = server.superuser("admin").await;
        let old = user.create(LIST, form()).await;
        let one = path(&old);
        // Fewer than 65,535 characters. The JSON syntax also counts toward the byte limit.
        let formats = json!({"title":"ä".repeat(32_765)});
        let input = json!({"name":"Larger", "zones":[rectangle()], "combine_formats":formats});
        let answer = user.send("PATCH",&one,input).await;
        if maria {
            answer.wrong(&["combine_formats"]);
            assert_eq!(user.get(&one).await.ok(),&old);
        } else {
            assert_eq!(answer.ok()["combine_formats"], formats);
        }
    }
}
