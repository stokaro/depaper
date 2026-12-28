//! Custom fields and their values as a client sees them: the checks of #99 and
//! #100. The rules have their tests in `crates/core/tests`, on every system.

mod common;

use common::{NewDocument, Server, TestDatabase, User};
use depaper_core::DataType;
use depaper_database::System;
use serde_json::{Value, json};

const FIELDS: &str = "/api/custom_fields/";
const EDITOR: [&str; 6] = [
    "view_document",
    "change_document",
    "view_customfield",
    "add_customfield",
    "change_customfield",
    "delete_customfield",
];

async fn server() -> Server {
    Server::new(TestDatabase::create(System::Sqlite).await).await
}

fn path(field: &Value) -> String {
    format!("{FIELDS}{}/", field["id"])
}

async fn field(user: &User<'_>, name: &str, extra_data: Value) -> Value {
    let field = json!({ "name": name, "data_type": name, "extra_data": extra_data });
    user.create(FIELDS, field).await
}

async fn document(server: &Server) -> String {
    let id = NewDocument::default().insert(&server.test.database).await;
    format!("/api/documents/{id}/")
}

fn value(field: &Value, value: Value) -> Value {
    json!({ "custom_fields": [{ "field": field["id"], "value": value }] })
}

#[tokio::test]
async fn a_field_has_the_form_of_the_contract() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let new = json!({ "name": " Due ", "data_type": "date" });
    let new = anna.create(FIELDS, new).await;
    let mut expected = json!({
        "id": new["id"], "name": "Due", "data_type": "date", "extra_data": null,
    });
    assert_eq!(new, expected);
    expected["document_count"] = 0.into();
    assert_eq!(anna.get(&path(&new)).await.ok(), &expected);
    assert_eq!(anna.get(FIELDS).await.results(), &[expected.clone()]);
    let rename = anna
        .send("PATCH", &path(&new), json!({ "name": "End" }))
        .await;
    expected["name"] = "End".into();
    assert_eq!(rename.ok(), &expected);
    let changed = json!({ "name": "End", "data_type": "url" });
    let changed = anna.send("PUT", &path(&new), changed).await;
    assert_eq!(changed.ok()["data_type"], "url");

    for (json, fields) in [
        (json!({}), &["data_type", "name"][..]),
        (json!({ "name": "End", "data_type": "date" }), &["name"]),
        (json!({ "name": "", "data_type": "date" }), &["name"]),
        (
            json!({ "name": "x".repeat(129), "data_type": "date" }),
            &["name"],
        ),
        (json!({ "name": "x", "data_type": "text" }), &["data_type"]),
        (json!({ "name": "x", "data_type": null }), &["data_type"]),
        (json!({ "name": "x", "data_type": 1 }), &["data_type"]),
        (
            json!({ "name": "x", "data_type": "date", "extra_data": "a" }),
            &["error"],
        ),
    ] {
        let answer = anna.send("POST", FIELDS, json.clone()).await;
        answer.wrong(fields);
    }
    anna.send("PUT", &path(&new), json!({ "name": "End" }))
        .await
        .wrong(&["data_type"]);

    let reader = server.user("reader", &["view_customfield"]).await;
    reader.get(&path(&new)).await.ok();
    let another = json!({ "name": "Another", "data_type": "date" });
    reader.send("POST", FIELDS, another).await.refused(403);
    reader.delete(&path(&new)).await.refused(403);
    let nobody = server.user("nobody", &["view_document"]).await;
    nobody.get(FIELDS).await.refused(403);
    assert_eq!(anna.delete(&path(&new)).await.status, 204);
    anna.get(&path(&new)).await.refused(404);
}

#[tokio::test]
async fn a_list_has_filters_and_an_order() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let mut ids = Vec::new();
    for (name, data_type) in [("Beta", "date"), ("alpha", "url"), ("Alphabet", "boolean")] {
        let field = json!({ "name": name, "data_type": data_type });
        ids.push(admin.create(FIELDS, field).await["id"].as_i64().unwrap());
    }
    let [beta, alpha, alphabet] = ids[..] else {
        unreachable!()
    };
    let one = format!("id={beta}");
    let two = format!("id__in={beta},{alpha}");
    for (query, expected) in [
        ("", &[alpha, alphabet, beta][..]),
        ("ordering=-name", &[beta, alphabet, alpha]),
        ("ordering=data_type", &[alphabet, beta, alpha]),
        ("ordering=id", &[beta, alpha, alphabet]),
        ("ordering=-id", &[alphabet, alpha, beta]),
        (&one, &[beta]),
        (&two, &[alpha, beta]),
        ("name__iexact=ALPHA", &[alpha]),
        ("name__istartswith=alpha", &[alpha, alphabet]),
        ("name__iendswith=bet", &[alphabet]),
        ("name__icontains=ph", &[alpha, alphabet]),
    ] {
        let list = admin.get(&format!("{FIELDS}?{query}")).await;
        assert_eq!(list.ids(), expected, "{query}");
    }
}

#[tokio::test]
async fn the_settings_have_errors_of_their_own() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let options = |options: Value| json!({ "select_options": options });
    let state = json!([{ "label": "One" }, { "label": "Two", "id": "abc" }]);
    let state = field(&admin, "select", options(state)).await;
    let list = &state["extra_data"]["select_options"];
    assert_eq!(list[0]["id"].as_str().unwrap().len(), 16);
    assert_eq!(list[1], json!({ "label": "Two", "id": "abc" }));
    for (data_type, extra_data) in [
        ("select", Value::Null),
        ("select", options(json!([]))),
        ("select", options(json!([{ "id": "a" }]))),
        ("select", options(json!(["One"]))),
        ("select", options(json!([null]))),
        ("monetary", json!({ "default_currency": "EURO" })),
    ] {
        let new = json!({ "name": "x", "data_type": data_type, "extra_data": extra_data });
        let answer = admin.send("POST", FIELDS, new).await;
        answer.wrong(&["error"]);
        assert_eq!(answer.json["error"].as_array().unwrap().len(), 1);
    }
    admin
        .send(
            "POST",
            FIELDS,
            json!({ "name": "x", "data_type": "select" }),
        )
        .await
        .wrong(&["error"]);
    for (index, currency) in [json!("EUR"), json!(""), Value::Null]
        .into_iter()
        .enumerate()
    {
        let data = json!({ "default_currency": currency });
        let name = format!("Amount {index}");
        let new = json!({ "name": name, "data_type": "monetary", "extra_data": data });
        assert_eq!(admin.create(FIELDS, new).await["extra_data"], data);
    }

    // The whole field needs the whole list. A part of it does not.
    let whole = json!({ "name": "State", "data_type": "select" });
    admin
        .send("PUT", &path(&state), whole)
        .await
        .wrong(&["error"]);
    let rename = admin
        .send("PATCH", &path(&state), json!({ "name": "State" }))
        .await;
    assert_eq!(rename.ok()["extra_data"], state["extra_data"]);
}

/// A client replaces the whole list. Somebody else can have added a choice
/// after the client has read it, and a document can have it already.
#[tokio::test]
async fn a_choice_goes_away_only_if_the_client_names_it() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let choice = |id: &str| json!({ "id": id, "label": id });
    let options = |ids: &[&str]| {
        let list: Vec<_> = ids.iter().map(|id| choice(id)).collect();
        json!({ "select_options": list })
    };
    let state = field(&admin, "select", options(&["open", "paid", "late"])).await;
    let document = document(&server).await;
    admin
        .send("PATCH", &document, value(&state, json!("late")))
        .await
        .ok();
    let stored = async || admin.get(&path(&state)).await.json["extra_data"].clone();
    let change = |ids: &[&str], removed: Value| json!({ "extra_data": options(ids), "removed_options": removed });
    for (method, removed) in [
        ("PATCH", json!([])),
        ("PATCH", json!(["paid"])),
        ("PUT", json!([])),
    ] {
        let mut body = change(&["open", "paid"], removed);
        if method == "PUT" {
            body["name"] = json!("select");
            body["data_type"] = json!("select");
        }
        let answer = admin.send(method, &path(&state), body).await;
        assert_eq!(answer.status, 409, "{answer:?}");
        assert_eq!(stored().await, options(&["open", "paid", "late"]));
    }
    let lost = async || {
        let document = admin.get(&document).await.json["custom_fields"][0].clone();
        document["value"].is_null()
    };
    assert!(!lost().await);

    // A new choice, a new name and another order take nothing away.
    let more = change(&["late", "new", "open", "paid"], json!([]));
    admin.send("PATCH", &path(&state), more).await.ok();
    // One that is gone already can be named too.
    let fewer = change(&["new", "open"], json!(["late", "paid", "unknown"]));
    admin.send("PATCH", &path(&state), fewer).await.ok();
    assert_eq!(stored().await, options(&["new", "open"]));
    assert!(lost().await);

    // Without the list, a client can take away everything, as in v3.6.3.
    let old = json!({ "extra_data": options(&["open"]) });
    admin.send("PATCH", &path(&state), old).await.ok();
    assert_eq!(stored().await, options(&["open"]));
    let wrong = change(&["open"], json!("open"));
    admin
        .send("PATCH", &path(&state), wrong)
        .await
        .wrong(&["removed_options"]);
}

#[tokio::test]
async fn each_type_accepts_its_values() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let document = document(&server).await;
    let other = NewDocument::default().insert(&server.test.database).await;
    let own: i64 = document.split('/').nth(3).unwrap().parse().unwrap();
    let long = "x".repeat(129);
    for (data_type, _) in DataType::NAMES {
        let (accepted, refused) = match data_type {
            "string" => (
                vec![json!("a"), json!(""), json!("ü".repeat(128))],
                vec![json!(long), json!(5), json!(["a"])],
            ),
            "longtext" => (vec![json!(long), json!("a\nb"), json!("")], vec![json!(5)]),
            "url" => (
                vec![
                    json!("https://example.test/a"),
                    json!("tel:+1234"),
                    json!("mailto:a@b.test"),
                    json!(""),
                ],
                vec![json!("example.test"), json!("//host"), json!(1)],
            ),
            "date" => (
                vec![json!("2024-02-29")],
                vec![
                    json!("2024-02-30"),
                    json!("29.02.2024"),
                    json!("2024-02-29T10:00:00Z"),
                    json!(""),
                ],
            ),
            "boolean" => (
                vec![json!(true), json!(false)],
                vec![json!("maybe"), json!([])],
            ),
            "integer" => (
                vec![json!(0), json!(-2_147_483_648_i64), json!(2_147_483_647)],
                vec![json!(2_147_483_648_i64), json!(1.5), json!("")],
            ),
            "float" => (vec![json!(1.5), json!(-3.0)], vec![json!("a"), json!("")]),
            "monetary" => (
                vec![
                    json!("EUR11.10"),
                    json!("USD-12.50"),
                    json!("EUR11.1"),
                    json!("9999999999.99"),
                    json!(""),
                ],
                vec![
                    json!("EUR11"),
                    json!("eur11.10"),
                    json!("EUR 11.10"),
                    json!("€11.10"),
                    json!("EUR1,000.00"),
                    json!("1.123"),
                    json!("99999999999.99"),
                ],
            ),
            "select" => (
                vec![json!("abc")],
                vec![json!("Two"), json!("x"), json!("")],
            ),
            "documentlink" => (
                vec![json!([other]), json!([])],
                vec![
                    json!("a"),
                    json!([4711]),
                    json!([other, other]),
                    json!(["a"]),
                    json!([own]),
                ],
            ),
            other => unreachable!("{other} has no values here"),
        };
        let options = json!({ "select_options": [{ "label": "Two", "id": "abc" }] });
        let field = field(&admin, data_type, options).await;
        for json in accepted.into_iter().chain([Value::Null]) {
            let answer = admin
                .send("PATCH", &document, value(&field, json.clone()))
                .await;
            assert_eq!(
                answer.ok()["custom_fields"],
                value(&field, json.clone())["custom_fields"]
            );
            let stored = admin.get(&document).await;
            assert_eq!(
                stored.ok()["custom_fields"][0]["value"],
                json,
                "{data_type}"
            );
        }
        for json in refused {
            let answer = admin
                .send("PATCH", &document, value(&field, json.clone()))
                .await;
            assert_eq!(answer.status, 400, "{data_type} {json}: {}", answer.text);
            let problems = &answer.json["custom_fields"]["0"]["non_field_errors"];
            assert!(
                problems[0].is_string(),
                "{data_type} {json}: {}",
                answer.text
            );
        }
        assert_eq!(
            admin.get(&document).await.json["custom_fields"][0]["value"],
            Value::Null
        );
    }
    // Other ways to write a value.
    for (data_type, sent, expected) in [
        ("date", json!("2024-2-9"), json!("2024-02-09")),
        ("integer", json!("12"), json!(12)),
        ("float", json!("1.5"), json!(1.5)),
        ("boolean", json!("true"), json!(true)),
        ("monetary", json!(11.10), json!("11.1")),
    ] {
        let list = admin
            .get(&format!("{FIELDS}?name__iexact={data_type}"))
            .await;
        let field = &list.results()[0];
        let answer = admin.send("PATCH", &document, value(field, sent)).await;
        assert_eq!(
            answer.ok()["custom_fields"][0]["value"],
            expected,
            "{data_type}"
        );
    }
}

#[tokio::test]
async fn a_list_of_values_has_problems_with_positions() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let document = document(&server).await;
    let text = field(&admin, "string", Value::Null).await;
    let number = field(&admin, "integer", Value::Null).await;
    let both = json!({ "custom_fields": [
        { "field": text["id"], "value": "a" },
        { "field": number["id"], "value": 1 },
    ] });
    let answer = admin.send("PATCH", &document, both.clone()).await;
    assert_eq!(answer.ok()["custom_fields"], both["custom_fields"]);
    let one = value(&text, "a".into());
    let answer = admin.send("PATCH", &document, one.clone()).await;
    assert_eq!(answer.ok()["custom_fields"], one["custom_fields"]);

    let wrong = json!({ "title": "Not stored", "custom_fields": [
        { "field": text["id"], "value": "b" },
        { "field": number["id"], "value": "x" },
        { "field": 4711, "value": 1 },
    ] });
    let answer = admin.send("PATCH", &document, wrong).await;
    answer.wrong(&["custom_fields"]);
    let places = answer.json["custom_fields"].as_object().unwrap();
    assert_eq!(places.keys().collect::<Vec<_>>(), ["1", "2"]);
    assert!(places["1"]["non_field_errors"][0].is_string());
    assert!(places["2"]["field"][0].is_string());

    // Missing keys belong to the list of inputs. Keep the empty places,
    // including the one after the last error. No earlier field may be saved.
    let incomplete = json!({ "title": "Not stored", "custom_fields": [
        { "field": text["id"], "value": "b" },
        { "field": number["id"] },
        { "value": 2 },
        { "field": number["id"], "value": 3 },
    ] });
    let answer = admin.send("PATCH", &document, incomplete).await;
    answer.wrong(&["custom_fields"]);
    let places = answer.json["custom_fields"]
        .as_array()
        .expect("one entry per input");
    assert_eq!(places.len(), 4);
    assert_eq!(places[0], json!({}));
    assert!(places[1]["value"][0].is_string());
    assert!(places[2]["field"][0].is_string());
    assert_eq!(places[3], json!({}));
    for wrong in [
        json!({ "custom_fields": null }),
        json!({ "custom_fields": [{ "field": text["id"] }] }),
        json!({ "custom_fields": [{ "value": "a" }] }),
        json!({ "custom_fields": ["a"] }),
    ] {
        admin
            .send("PATCH", &document, wrong)
            .await
            .wrong(&["custom_fields"]);
    }
    let stored = admin.get(&document).await.json;
    assert_eq!(stored["custom_fields"], one["custom_fields"]);
    assert_ne!(stored["title"], "Not stored");

    let answer = admin
        .send("PATCH", &document, json!({ "custom_fields": [] }))
        .await;
    assert_eq!(answer.ok()["custom_fields"], json!([]));
}

#[tokio::test]
async fn a_link_needs_the_right_to_change_its_other_end() {
    let server = server().await;
    let anna = server.user("anna", &EDITOR).await;
    let bert = server.user("bert", &EDITOR).await;
    let links = field(&anna, "documentlink", Value::Null).await;
    let of = async |user: &User<'_>| {
        let document = NewDocument {
            owner: Some(user.id),
            ..Default::default()
        };
        document.insert(&server.test.database).await
    };
    let (one, own) = (of(&anna).await, of(&bert).await);
    let path = |id| format!("/api/documents/{id}/");
    let shared = json!({ "set_permissions": common::grants(&[bert.id], &[]) });
    anna.send("PATCH", &path(one), shared).await.ok();
    let before = (
        anna.get(&path(one)).await.json,
        bert.get(&path(own)).await.json,
    );
    let link = value(&links, json!([one]));
    bert.send("PATCH", &path(own), link.clone())
        .await
        .refused(403);
    let after = (
        anna.get(&path(one)).await.json,
        bert.get(&path(own)).await.json,
    );
    assert_eq!(after, before);

    let shared = json!({ "set_permissions": common::grants(&[bert.id], &[bert.id]) });
    anna.send("PATCH", &path(one), shared).await.ok();
    bert.send("PATCH", &path(own), link).await.ok();
    let other = anna.get(&path(one)).await.json;
    assert_eq!(
        other["custom_fields"],
        value(&links, json!([own]))["custom_fields"]
    );
    assert_ne!(other["modified"], before.0["modified"]);
    // `document_count` has only documents that the user can see.
    for (user, count) in [(&anna, 1), (&bert, 2)] {
        assert_eq!(
            user.get(&format!("{FIELDS}{}/", links["id"])).await.json["document_count"],
            count
        );
    }
}

#[tokio::test]
async fn options_and_schema_have_the_types() {
    let server = server().await;
    let admin = server.superuser("admin").await;
    let answer = admin.send("OPTIONS", FIELDS, Value::Null).await;
    let data_type = &answer.ok()["actions"]["POST"]["data_type"];
    assert_eq!(data_type["type"], "choice");
    assert_eq!(data_type["choices"].as_array().unwrap().len(), 10);
    let schemas = &server.schema()["components"]["schemas"];
    let names = json!(DataType::NAMES.map(|(name, _)| name));
    for name in ["CustomField", "CustomFieldRequest"] {
        assert_eq!(
            schemas[name]["properties"]["data_type"]["enum"], names,
            "{name}"
        );
    }
}
