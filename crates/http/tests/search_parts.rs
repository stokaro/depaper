//! The checks of #135: queries for notes, custom fields and barcodes, as users write them.

mod common;

use common::{Answer, NewDocument, Server, TestDatabase, User, insert};
use depaper_database::System;
use serde_json::{Value, json};

async fn ask(user: &User<'_>, query: &str) -> Answer {
    let address = url::form_urlencoded::Serializer::new(String::from("/api/documents/?"))
        .append_pair("query", query)
        .finish();
    user.get(&address).await
}

async fn count(user: &User<'_>, query: &str) -> i64 {
    ask(user, query).await.ok()["count"].as_i64().unwrap()
}

/// Two documents. The first one has a note, custom fields and two barcodes.
async fn server(admin: &str) -> (Server, i64) {
    let server = Server::new(TestDatabase::create(System::Sqlite).await).await;
    let database = &server.test.database;
    let document = NewDocument::titled("Policy").insert(database).await;
    NewDocument::titled("Another one").insert(database).await;
    let mut connection = database.connection().await.unwrap();
    let barcodes = [("PAY-4711-X", "Code128"), ("WIFI:S:Guest;P:x;;", "QRCode")];
    for (position, (value, format)) in (0..).zip(barcodes) {
        let row = [
            ("file_id", document.into()),
            ("position", position.into()),
            ("page", 1.into()),
            ("value", value.into()),
            ("format", format.into()),
        ];
        insert(&mut connection, "depaper_document_barcodes", row).await;
    }
    drop(connection);
    let user = server.superuser(admin).await;
    let note = json!({ "note": "Reminder: call zebra insurance" });
    let notes = format!("/api/documents/{document}/notes/");
    user.send("POST", &notes, note).await.ok();
    let field = async |name: &str, data_type: &str, extra: Value| {
        let field = json!({ "name": name, "data_type": data_type, "extra_data": extra });
        let field = user.create("/api/custom_fields/", field).await;
        field["id"].as_i64().unwrap()
    };
    let choices = json!({ "select_options": [
        { "id": "a", "label": "policy gold" },
        { "id": "b", "label": "policy silver" },
    ] });
    let fields = json!([
        { "field": field("Contract Number", "string", Value::Null).await, "value": "A-1312/99.50" },
        { "field": field("Insurance", "select", choices).await, "value": "a" },
        { "field": field("Amount", "monetary", Value::Null).await, "value": "EUR12.34" },
        { "field": field("Due", "date", Value::Null).await, "value": null },
        { "field": field("Paid", "boolean", Value::Null).await, "value": true },
        { "field": field("Signed", "date", Value::Null).await, "value": "2026-05-06" },
    ]);
    let change = json!({ "custom_fields": fields });
    let path = format!("/api/documents/{document}/");
    user.send("PATCH", &path, change).await.ok();
    (server, document)
}

#[tokio::test]
async fn notes_custom_fields_and_barcodes_are_found_only_by_their_names() {
    let (server, _) = server("admin").await;
    let user = server.superuser("reader").await;
    for (query, expected) in [
        ("policy", 1),
        // A word without a field never looks there.
        ("zebra", 0),
        ("1312", 0),
        ("4711", 0),
        ("notes:zebra", 1),
        ("notes:reminders", 1),
        ("notes.note:\"call zebra\"", 1),
        ("notes.note:\"zebra call\"", 0),
        ("notes.user:admin", 1),
        ("notes.user:reader", 0),
        ("num_notes:1", 1),
        ("custom_fields:1312", 1),
        ("custom_fields.value:A-1312/99.50", 1),
        ("custom_fields.value:gold", 1),
        ("custom_fields.value:silver", 0),
        ("custom_fields.value:12.34", 0),
        ("custom_fields.value:EUR12.34", 1),
        ("custom_fields:true", 1),
        ("custom_fields:2026-05-06", 1),
        ("custom_fields:2026", 1),
        ("custom_fields.name:\"Contract Number\"", 1),
        ("custom_fields.name:due", 0),
        // The two parts do not have to belong together.
        ("custom_fields.name:Insurance custom_fields.value:1312", 1),
        ("barcodes:4711", 1),
        ("barcodes:guest barcodes:wifi", 1),
        ("barcodes.format:code128", 1),
        ("barcodes.format:\"Code 128\"", 0),
        // The names of version 2 are only words.
        ("note:zebra", 0),
        ("custom_field:1312", 0),
    ] {
        assert_eq!(count(&user, query).await, expected, "{query}");
    }
}

#[tokio::test]
async fn patterns_and_ranges_are_refused_with_the_name_of_the_field() {
    let (server, _) = server("admin").await;
    let user = server.superuser("reader").await;
    for (query, field) in [
        ("notes.note:zeb*", "notes.note"),
        ("notes:*", "notes"),
        ("custom_fields.value:[1 to 5]", "custom_fields.value"),
        ("custom_fields:*", "custom_fields"),
        ("custom_fields.name:con*", "custom_fields.name"),
        ("barcodes:*", "barcodes"),
        ("barcodes.format:qr*", "barcodes.format"),
    ] {
        let answer = ask(&user, query).await;
        answer.wrong(&["query"]);
        let problems = answer.json["query"].as_array().unwrap();
        let text = problems[0].as_str().unwrap();
        assert!(
            problems.len() == 1 && text.starts_with(field),
            "{query}: {text}"
        );
    }
}

#[tokio::test]
async fn only_users_who_see_notes_can_search_in_them() {
    let (server, document) = server("admin").await;
    let sees = server.user("sees", &["view_document", "view_note"]).await;
    let does_not = server.user("not", &["view_document"]).await;
    let passage =
        |answer: &Answer| answer.ok()["results"][0]["__search_hit__"]["note_highlights"].clone();
    let found = ask(&sees, "notes:zebra").await;
    assert_eq!(passage(&found), "Reminder: call <b>zebra</b> insurance");
    for query in [
        "notes:zebra",
        "notes.note:zebra",
        "notes.user:admin",
        "num_notes:1",
        "num_notes:0",
    ] {
        assert_eq!(count(&does_not, query).await, 0, "{query}");
        // The other documents are no answer to the question either.
        let without = format!("policy AND NOT {query}");
        assert_eq!(count(&does_not, &without).await, 1, "{without}");
    }
    let by_title = ask(&does_not, "policy OR notes:zebra").await;
    assert_eq!(by_title.ok()["count"], 1);
    assert_eq!(passage(&by_title), Value::Null);

    let admin = server.superuser("writer").await;
    let note = json!({ "note": "<img src=x> otter" });
    let notes = format!("/api/documents/{document}/notes/");
    admin.send("POST", &notes, note).await.ok();
    let found = passage(&ask(&sees, "notes:otter").await);
    let found = found.as_str().unwrap();
    assert!(found.contains("&lt;img src=x&gt; <b>otter</b>"), "{found}");
}

/// The document shows only the ID of the choice to somebody without the permission.
#[tokio::test]
async fn names_of_fields_and_choices_are_for_users_who_see_custom_fields() {
    let (server, _) = server("admin").await;
    let sees = server
        .user("sees", &["view_document", "view_customfield"])
        .await;
    let does_not = server.user("not", &["view_document"]).await;
    for (query, is_name) in [
        ("custom_fields:gold", true),
        ("custom_fields.value:\"policy gold\"", true),
        ("custom_fields.name:contract", true),
        ("custom_fields:1312", false),
        ("custom_fields:EUR12.34", false),
        ("custom_fields:2026-05-06", false),
    ] {
        assert_eq!(count(&sees, query).await, 1, "{query}");
        assert_eq!(
            count(&does_not, query).await,
            i64::from(!is_name),
            "{query}"
        );
    }
}
