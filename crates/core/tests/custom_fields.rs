//! Custom fields, and what a change of a field means for the documents.

mod common;
#[path = "common/many.rs"]
mod many;

use common::documents::insert;
use common::{NewDocument, Test, TestDatabase, everything};
use depaper_core::{
    Actor, BulkInput, CustomField, CustomFieldInput, CustomValue, DataType, Document,
    DocumentInput, Error, SharingInput,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use serde_json::{Value, json};

fn new(name: &str, data_type: DataType, extra_data: Value) -> CustomFieldInput {
    CustomFieldInput {
        name: Some(name.into()),
        data_type: Some(data_type),
        extra_data: Some(extra_data),
        ..Default::default()
    }
}

fn settings(extra_data: Value) -> CustomFieldInput {
    CustomFieldInput {
        extra_data: Some(extra_data),
        ..Default::default()
    }
}

async fn create(test: &Test, input: CustomFieldInput) -> Result<CustomField, Error> {
    let sharing = SharingInput::default();
    let written = test.archive.create(&test.system, input, sharing).await?;
    Ok(written.shown().unwrap().object)
}

async fn field(test: &Test, name: &str, data_type: DataType) -> i64 {
    create(test, new(name, data_type, Value::Null))
        .await
        .unwrap()
        .id
}

/// A field with choices whose IDs are the names in lower case.
async fn choice(test: &Test, name: &str, labels: &[&str]) -> i64 {
    let options = labels.iter();
    let options = options.map(|label| json!({ "id": label.to_lowercase(), "label": label }));
    let data = json!({ "select_options": options.collect::<Vec<_>>() });
    create(test, new(name, DataType::Select, data))
        .await
        .unwrap()
        .id
}

async fn save(test: &Test, id: i64, input: CustomFieldInput) -> Result<CustomField, Error> {
    let opened = test.archive.open::<CustomField>(&test.system, id).await?;
    let written = opened
        .save(input, SharingInput::default(), Default::default())
        .await?;
    Ok(written.shown().unwrap().object)
}

async fn document(test: &Test) -> i64 {
    NewDocument::default().insert(&test.database).await
}

/// Sends a new list of values.
async fn put(
    test: &Test,
    actor: &Actor,
    document: i64,
    values: &[(i64, Value)],
) -> Result<Value, Error> {
    let input = DocumentInput {
        custom_fields: Some(values.into()),
        ..Default::default()
    };
    let opened = test.archive.open::<Document>(actor, document).await?;
    let sharing = SharingInput::default();
    let written = opened.change(&input, &sharing, Default::default()).await?;
    Ok(json_of(written.shown().unwrap().object))
}

/// The values of a document as pairs of a field and a value.
fn json_of(document: Document) -> Value {
    let fields = document.custom_fields.into_iter();
    let fields = fields.map(|field| {
        let value = field.value.as_ref().map(CustomValue::json);
        json!([field.field_id, value])
    });
    fields.collect()
}

async fn values(test: &Test, document: i64) -> Value {
    let found = test.archive.get::<Document>(&test.system, document, false);
    json_of(found.await.unwrap().object)
}

/// The row of a value, also for a document in the trash.
async fn stored(test: &Test, document: i64, field: i64) -> Option<(bool, Option<String>)> {
    let row = Query::select()
        .columns(["is_empty", "text_value"].map(Alias::new))
        .from(Alias::new("depaper_custom_field_values"))
        .and_where(Expr::col(Alias::new("document_id")).eq(document))
        .and_where(Expr::col(Alias::new("field_id")).eq(field))
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.fetch_optional(&row).await.unwrap()
}

async fn modified_at(test: &Test, document: i64) -> i64 {
    let found = test.archive.get::<Document>(&test.system, document, false);
    found.await.unwrap().object.modified_at
}

/// The new entries of the history since the last ones: the action, the field
/// and the value.
async fn history(test: &Test, document: i64, known: usize) -> Vec<(String, String, String)> {
    let entries = test.history(document).await;
    let entries = entries.iter().skip(known).map(|entry| {
        let change = &entry.changes()["custom_fields"];
        assert_eq!(change["type"], "custom_field");
        let text = |key: &str| change[key].as_str().unwrap().to_owned();
        (entry.action.clone(), text("field"), text("value"))
    });
    entries.collect()
}

fn entry(action: &str, field: &str, value: &str) -> (String, String, String) {
    (action.into(), field.into(), value.into())
}

fn wrong<T: std::fmt::Debug>(result: Result<T, Error>) -> Vec<&'static str> {
    let Err(Error::Invalid(problems)) = result else {
        panic!("this is not a wrong input: {result:?}");
    };
    problems.into_iter().map(|problem| problem.field).collect()
}

/// The place of each problem in the list of values.
fn places<T: std::fmt::Debug>(result: Result<T, Error>) -> Vec<(usize, &'static str)> {
    let Err(Error::Invalid(problems)) = result else {
        panic!("this is not a wrong input: {result:?}");
    };
    let problems = problems.into_iter();
    let places = problems.map(|problem| {
        assert_eq!(problem.field, "custom_fields");
        problem.place.unwrap()
    });
    places.collect()
}

on_every_system! {
    async fn a_field_has_a_name_of_its_own(test: TestDatabase) {
        let test = Test::new(test).await;
        for (name, data_type) in DataType::NAMES {
            let data = match data_type {
                DataType::Select => json!({ "select_options": [{ "id": "a", "label": "A" }] }),
                _ => Value::Null,
            };
            let field = create(&test, new(name, data_type, data.clone())).await.unwrap();
            assert_eq!((field.name.as_str(), field.data_type.as_str()), (name, name));
            assert_eq!(field.extra_data(), data);
        }
        let again = create(&test, new("date", DataType::Url, Value::Null)).await;
        assert_eq!(wrong(again), ["name"]);
        let other = field(&test, "Date", DataType::Date).await;
        let rename = CustomFieldInput { name: Some("url".into()), ..Default::default() };
        assert_eq!(wrong(save(&test, other, rename).await), ["name"]);
        assert_eq!(wrong(create(&test, CustomFieldInput::default()).await), ["name", "data_type"]);

        let mut selection = everything::<CustomField>();
        selection.order = vec![CustomField::BY_NAME];
        let list = test.archive.list(&test.system, selection).await.unwrap();
        let names: Vec<_> = list.objects.iter().map(|found| found.object.name.as_str()).collect();
        assert_eq!(names[..4], ["boolean", "date", "Date", "documentlink"]);
        assert!(list.objects.iter().all(|found| found.sharing.is_none()));
    }

    async fn a_new_choice_gets_an_id(test: TestDatabase) {
        let test = Test::new(test).await;
        let data = json!({
            "select_options": [
                { "label": "One" },
                { "label": "Two", "id": "abc" },
                { "label": "One", "id": null, "color": "red" },
                { "label": "Four", "id": "" },
            ],
            "default_currency": null,
        });
        let field = create(&test, new("State", DataType::Select, data)).await.unwrap();
        let data = field.extra_data();
        let ids: Vec<_> = (0..4).map(|index| {
            let id = data["select_options"][index]["id"].as_str().unwrap();
            id.to_owned()
        }).collect();
        assert_eq!(ids[1], "abc");
        for id in [&ids[0], &ids[2], &ids[3]] {
            assert!(id.len() == 16 && id.bytes().all(|sign| sign.is_ascii_alphanumeric()), "{id}");
        }
        assert_ne!(ids[0], ids[2]);
        // What the server does not know stays.
        assert_eq!(data["select_options"][2]["color"], "red");
        assert_eq!(data["default_currency"], Value::Null);

        // A new name needs no settings, and the choices stay.
        let rename = CustomFieldInput { name: Some("Status".into()), ..Default::default() };
        let renamed = save(&test, field.id, rename).await.unwrap();
        assert_eq!((renamed.name.as_str(), renamed.extra_data()), ("Status", data));
    }

    async fn settings_follow_the_type(test: TestDatabase) {
        let test = Test::new(test).await;
        let options = |options: Value| json!({ "select_options": options });
        for (data_type, data) in [
            (DataType::Select, Value::Null),
            (DataType::Select, json!({})),
            (DataType::Select, options(json!([]))),
            (DataType::Select, options(json!("One"))),
            (DataType::Select, options(json!(["One"]))),
            (DataType::Select, options(json!([null]))),
            (DataType::Select, options(json!([{ "id": "a" }]))),
            (DataType::Select, options(json!([{ "label": " " }]))),
            (DataType::Select, options(json!([{ "label": 5 }]))),
            (DataType::Select, options(json!([{ "label": "A", "id": 5 }]))),
            (DataType::Select, options(json!([{ "label": "A", "id": "a\0" }]))),
            (DataType::Select, options(json!([{ "label": "A", "id": "a" }, { "label": "B", "id": "a" }]))),
            (DataType::Monetary, json!({ "default_currency": "EURO" })),
            (DataType::Monetary, json!({ "default_currency": 5 })),
        ] {
            let field = create(&test, new("x", data_type, data.clone())).await;
            assert_eq!(wrong(field), ["extra_data"], "{data}");
        }
        for (index, currency) in [json!("EUR"), json!(""), Value::Null].into_iter().enumerate() {
            let data = json!({ "default_currency": currency });
            let name = format!("Amount {index}");
            let field = create(&test, new(&name, DataType::Monetary, data.clone())).await.unwrap();
            assert_eq!(field.extra_data(), data);
            // The check does not need the type in the same request.
            let wrong_currency = settings(json!({ "default_currency": "EURO" }));
            assert_eq!(wrong(save(&test, field.id, wrong_currency).await), ["extra_data"]);
        }
    }

    /// An old installation can have settings that break the rules. A client sends
    /// them back with a new name.
    async fn settings_that_did_not_change_are_right(test: TestDatabase) {
        let test = Test::new(test).await;
        let field = field(&test, "Old", DataType::String).await;
        for (data_type, extra_data) in [
            (DataType::Monetary, json!({ "default_currency": "EURO" })),
            (DataType::Select, json!({ "select_options": [{ "id": 1, "label": "One" }] })),
            (DataType::Select, json!({ "select_options": [
                { "id": "a", "label": "One" }, { "id": "a", "label": "Two" }, { "label": "Three" },
            ] })),
            (DataType::Select, Value::Null),
            (DataType::String, json!(["text"])),
        ] {
            let stored = match &extra_data {
                Value::Null => "NULL".into(),
                data => format!("'{data}'"),
            };
            let name = data_type.name();
            test.sql(&format!(
                "UPDATE depaper_custom_fields SET data_type = '{name}', extra_data = {stored} \
                 WHERE id = {field}"
            )).await;
            let same = save(&test, field, new("New", data_type, extra_data.clone())).await;
            assert_eq!(same.unwrap().extra_data(), extra_data);
            // The rules hold for everything else.
            let other = json!({ "default_currency": "DOLLAR", "select_options": [{ "id": 2 }] });
            let other = if data_type == DataType::String { json!("text") } else { other };
            assert_eq!(wrong(save(&test, field, settings(other)).await), ["extra_data"]);
        }
    }

    async fn the_type_stays_while_a_document_has_a_value(test: TestDatabase) {
        let test = Test::new(test).await;
        let text = field(&test, "Text", DataType::String).await;
        let to = |data_type| CustomFieldInput { data_type: Some(data_type), ..Default::default() };
        let other = document(&test).await;
        put(&test, &test.system, other, &[(text, Value::Null)]).await.unwrap();
        // Without choices, a field cannot become one with choices.
        assert_eq!(wrong(save(&test, text, to(DataType::Select)).await), ["extra_data"]);
        let changed = save(&test, text, to(DataType::Integer)).await.unwrap();
        assert_eq!(changed.data_type, "integer");
        assert_eq!(values(&test, other).await, json!([[text, null]]));
        put(&test, &test.system, other, &[(text, json!(5))]).await.unwrap();
        test.archive.move_to_trash(&test.system, other).await.unwrap();
        assert_eq!(wrong(save(&test, text, to(DataType::String)).await), ["data_type"]);
        let same = CustomFieldInput { name: Some("Number".into()), ..to(DataType::Integer) };
        assert_eq!(save(&test, text, same).await.unwrap().name, "Number");
    }

    async fn documents_lose_a_choice_that_goes_away(test: TestDatabase) {
        let test = Test::new(test).await;
        let state = choice(&test, "State", &["One", "Two", "Three"]).await;
        let other = choice(&test, "Other", &["Two"]).await;
        let mut documents = Vec::new();
        for value in ["one", "two", "three", "two"] {
            let document = document(&test).await;
            let list = [(state, value.into()), (other, "two".into())];
            put(&test, &test.system, document, &list).await.unwrap();
            documents.push(document);
        }
        let [one, two, three, trashed] = documents[..] else { unreachable!() };
        test.archive.move_to_trash(&test.system, trashed).await.unwrap();
        test.search_updates().await;
        let before = (modified_at(&test, one).await, modified_at(&test, two).await);

        let options = json!({ "select_options": [
            { "id": "three", "label": "Three" },
            { "id": "one", "label": "Uno" },
            { "label": "Four" },
        ] });
        save(&test, state, settings(options)).await.unwrap();
        assert_eq!(values(&test, one).await, json!([[state, "one"], [other, "two"]]));
        assert_eq!(values(&test, two).await, json!([[state, null], [other, "two"]]));
        assert_eq!(values(&test, three).await, json!([[state, "three"], [other, "two"]]));
        assert_eq!(stored(&test, trashed, state).await, Some((true, None)));
        // A new label is no change of the document, but the search has it.
        assert_eq!(test.search_updates().await, [one, two, trashed]);
        assert_eq!(modified_at(&test, one).await, before.0);
        assert!(modified_at(&test, two).await > before.1);
        assert_eq!(history(&test, one, 2).await, []);
        for document in [two, trashed] {
            assert_eq!(history(&test, document, 2).await, [entry("update", "State", "None")]);
        }

        // The search brings the name of the field itself.
        let rename = CustomFieldInput { name: Some("Status".into()), ..Default::default() };
        save(&test, state, rename).await.unwrap();
        assert!(test.search_updates().await.is_empty());
    }

    async fn everything_forgets_a_deleted_field(test: TestDatabase) {
        let test = Test::new(test).await;
        let related = field(&test, "Related", DataType::DocumentLink).await;
        let kept = field(&test, "Kept", DataType::String).await;
        let (one, two, other) = (document(&test).await, document(&test).await, document(&test).await);
        let list = [(related, json!([two])), (kept, "text".into())];
        put(&test, &test.system, one, &list).await.unwrap();
        put(&test, &test.system, other, &[(kept, "text".into())]).await.unwrap();
        test.search_updates().await;
        let before = modified_at(&test, other).await;
        let columns = json!(["title", format!("custom_field_{related}"), format!("custom_field_{related}0")]);
        let mut connection = test.database.connection().await.unwrap();
        for (id, sort_field) in [(1, format!("custom_field_{related}")), (2, "title".into())] {
            insert(&mut connection, "depaper_saved_views", [
                ("id", id.into()),
                ("name", format!("View {id}").into()),
                ("name_sort", format!("view {id}").into()),
                ("name_fold", format!("view {id}").into()),
                ("name_copy", 0.into()),
                ("icon", "".into()),
                ("sort_field", sort_field.into()),
                ("sort_reverse", true.into()),
                ("display_fields", (id == 1).then(|| columns.to_string()).into()),
            ]).await;
        }
        let rule = format!("[\"OR\",[[{related},\"exists\",\"true\"]]]");
        insert(&mut connection, "depaper_saved_view_rules", [
            ("saved_view_id", 1.into()),
            ("position", 0.into()),
            ("rule_type", 42.into()),
            ("value", rule.as_str().into()),
        ]).await;
        drop(connection);

        test.archive.delete::<CustomField>(&test.system, related).await.unwrap();
        let gone = test.archive.get::<CustomField>(&test.system, related, false).await;
        assert!(matches!(gone, Err(Error::NotFound)), "{gone:?}");
        assert_eq!(values(&test, one).await, json!([[kept, "text"]]));
        assert_eq!(values(&test, two).await, json!([]));
        assert_eq!(test.search_updates().await, [one, two]);
        assert!(modified_at(&test, one).await > before && modified_at(&test, two).await > before);
        assert_eq!(modified_at(&test, other).await, before);
        for (document, known) in [(one, 2), (two, 1)] {
            assert_eq!(history(&test, document, known).await, [entry("update", "Related", "None")]);
        }

        let views = Query::select()
            .columns(["sort_field", "sort_reverse", "display_fields"].map(Alias::new))
            .from(Alias::new("depaper_saved_views"))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = test.database.connection().await.unwrap();
        let views: Vec<(String, bool, Option<String>)> = connection.fetch_all(&views).await.unwrap();
        let left = json!(["title", format!("custom_field_{related}0")]).to_string();
        assert_eq!(views, [("created".into(), true, Some(left)), ("title".into(), true, None)]);
        let rules = Query::select()
            .column(Alias::new("value"))
            .from(Alias::new("depaper_saved_view_rules"))
            .take();
        let rules: Vec<(String,)> = connection.fetch_all(&rules).await.unwrap();
        assert_eq!(rules, [(rule,)]);
    }

    async fn a_count_has_only_visible_documents(test: TestDatabase) {
        let test = Test::new(test).await;
        let rights = ["view_document", "view_customfield"];
        let (anna, _) = test.user("anna", &rights).await;
        let (bert, _) = test.user("bert", &rights).await;
        let text = field(&test, "Text", DataType::String).await;
        for (owner, value) in [(Some(anna), json!("a")), (None, Value::Null), (None, "b".into())] {
            let document = NewDocument { owner, ..Default::default() };
            let document = document.insert(&test.database).await;
            put(&test, &test.system, document, &[(text, value.clone())]).await.unwrap();
            if value == "b" {
                test.archive.move_to_trash(&test.system, document).await.unwrap();
            }
        }
        for (user, expected) in [(anna, 2), (bert, 1)] {
            let actor = test.actor(user).await;
            let found = test.archive.get::<CustomField>(&actor, text, false).await.unwrap();
            assert_eq!(found.object.document_count, expected);
        }
    }

    async fn a_list_replaces_all_values(test: TestDatabase) {
        let test = Test::new(test).await;
        let text = field(&test, "Text", DataType::String).await;
        let number = field(&test, "Number", DataType::Float).await;
        let state = choice(&test, "State", &["One", "Two"]).await;
        let document = document(&test).await;
        test.search_updates().await;
        let system = &test.system;
        let list = [(number, json!(3)), (text, "a".into()), (state, "two".into())];
        let first = put(&test, system, document, &list).await.unwrap();
        assert_eq!(first, json!([[number, 3.0], [text, "a"], [state, "two"]]));
        let expected = [
            entry("create", "Number", "3"),
            entry("create", "Text", "a"),
            entry("create", "State", "Two"),
        ];
        assert_eq!(history(&test, document, 0).await, expected);
        assert_eq!(test.search_updates().await, [document]);

        // The fields keep their order, and equal values are no change.
        let list = [(state, "two".into()), (text, "b".into()), (number, json!(3.0))];
        let second = put(&test, system, document, &list).await.unwrap();
        assert_eq!(second, json!([[number, 3.0], [text, "b"], [state, "two"]]));
        assert_eq!(history(&test, document, 3).await, [entry("update", "Text", "b")]);
        // The last value of a field counts, and a missing field goes away.
        let list = [(text, "c".into()), (state, Value::Null), (text, "d".into())];
        let third = put(&test, system, document, &list).await.unwrap();
        assert_eq!(third, json!([[text, "d"], [state, null]]));
        let expected = [
            entry("update", "Number", "None"),
            entry("update", "State", "None"),
            entry("update", "Text", "d"),
        ];
        assert_eq!(history(&test, document, 4).await, expected);
        let before = modified_at(&test, document).await;
        test.search_updates().await;
        assert_eq!(put(&test, system, document, &[]).await.unwrap(), json!([]));
        assert!(modified_at(&test, document).await > before);
        assert_eq!(test.search_updates().await, [document]);
    }

    async fn a_wrong_value_names_its_place(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &["view_document", "change_document"]).await;
        let text = field(&test, "Text", DataType::String).await;
        let links = field(&test, "Links", DataType::DocumentLink).await;
        let hidden = NewDocument { owner: Some(anna), ..Default::default() };
        let hidden = hidden.insert(&test.database).await;
        let trashed = document(&test).await;
        test.archive.move_to_trash(&test.system, trashed).await.unwrap();
        let (one, other) = (document(&test).await, document(&test).await);
        let before = put(&test, &test.system, one, &[(text, "a".into())]).await.unwrap();

        let list = [
            (text, "b".into()),
            (text, json!("a\0")),
            (999, json!(1)),
            (links, json!([other, 999])),
            (links, json!([trashed])),
            (links, json!([one])),
        ];
        let whole = "non_field_errors";
        let expected = [(1, whole), (2, "field"), (3, whole), (4, whole), (5, whole)];
        assert_eq!(places(put(&test, &test.system, one, &list).await), expected);
        assert_eq!(values(&test, one).await, before);
        assert_eq!(values(&test, other).await, json!([]));

        // The fields of the document do not hide from somebody who cannot see
        // others.
        let anna = test.actor(anna).await;
        put(&test, &anna, one, &[(text, "c".into())]).await.unwrap();
        let unknown = put(&test, &anna, one, &[(text, "c".into()), (links, json!([]))]).await;
        assert_eq!(places(unknown), [(1, "field")]);

        let (bert, _) = test.user("bert", &["view_document", "change_document", "view_customfield"]).await;
        let bert = test.actor(bert).await;
        let message = async |id: i64| {
            let problem = put(&test, &bert, one, &[(links, json!([id]))]).await.unwrap_err();
            problem.to_string().replace(&id.to_string(), "?")
        };
        assert_eq!(message(hidden).await, message(999).await);
    }

    /// The time grows with the length of a list and not with its square. The
    /// limit is generous, because the square needs minutes.
    async fn a_long_list_is_read_in_a_short_time(test: TestDatabase) {
        let test = Test::new(test).await;
        let text = field(&test, "Text", DataType::String).await;
        let links = field(&test, "Links", DataType::DocumentLink).await;
        let document = document(&test).await;
        let start = std::time::Instant::now();
        let unknown: Vec<i64> = (1_000_000..1_300_000).collect();
        let refused = put(&test, &test.system, document, &[(links, json!(unknown))]).await;
        // An answer names only the first problems.
        assert_eq!(places(refused).len(), 20);
        let mut values: Vec<_> = (0..40_000).map(|number| (text, json!(number.to_string()))).collect();
        values.extend((0..20_000).map(|_| (links, json!([]))));
        let left = put(&test, &test.system, document, &values).await.unwrap();
        assert_eq!(left, json!([[text, "39999"], [links, []]]));
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    }

    async fn a_link_has_two_ends(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        let links = field(&test, "Links", DataType::DocumentLink).await;
        let mut documents = Vec::new();
        for _ in 0..4 {
            documents.push(document(&test).await);
        }
        let [one, two, three, four] = documents[..] else { unreachable!() };
        test.search_updates().await;
        let set = async |document, value: Value| {
            put(&test, system, document, &[(links, value)]).await.unwrap()
        };
        let of = async |document| values(&test, document).await;

        assert_eq!(set(one, json!([three, two])).await, json!([[links, [three, two]]]));
        assert_eq!((of(two).await, of(three).await), (json!([[links, [one]]]), json!([[links, [one]]])));
        assert_eq!(test.search_updates().await, [one, two, three]);
        assert_eq!(history(&test, two, 0).await, [entry("create", "Links", &format!("[{one}]"))]);
        // Another order concerns only one document.
        assert_eq!(set(one, json!([two, three])).await, json!([[links, [two, three]]]));
        assert_eq!(test.search_updates().await, [one]);

        set(four, json!([two])).await;
        assert_eq!(of(two).await, json!([[links, [one, four]]]));
        let before = (modified_at(&test, two).await, modified_at(&test, three).await);
        test.search_updates().await;
        set(one, json!([three])).await;
        assert_eq!(of(two).await, json!([[links, [four]]]));
        assert_eq!(of(three).await, json!([[links, [one]]]));
        assert!(modified_at(&test, two).await > before.0);
        assert_eq!(modified_at(&test, three).await, before.1);
        assert_eq!(test.search_updates().await, [one, two]);
        let update = |list: Value| entry("update", "Links", &list.to_string());
        assert_eq!(history(&test, two, 1).await, [update(json!([one, four])), update(json!([four]))]);

        // Without a value or without the field, the other end stays empty.
        assert_eq!(set(one, Value::Null).await, json!([[links, null]]));
        assert_eq!(of(three).await, json!([[links, []]]));
        set(three, json!([one])).await;
        assert_eq!(of(one).await, json!([[links, [three]]]));
        put(&test, system, one, &[]).await.unwrap();
        assert_eq!((of(one).await, of(three).await), (json!([]), json!([[links, []]])));

        // The database removes a document that is gone for good.
        test.sql(&format!("DELETE FROM depaper_documents WHERE id = {four}")).await;
        assert_eq!(of(two).await, json!([[links, []]]));
    }

    async fn old_links_can_break_the_rules(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        let links = field(&test, "Links", DataType::DocumentLink).await;
        let website = field(&test, "Website", DataType::Url).await;
        let (one, two) = (document(&test).await, document(&test).await);
        let mut connection = test.database.connection().await.unwrap();
        for (document, field, text) in [(one, links, None), (one, website, Some("no link"))] {
            insert(&mut connection, "depaper_custom_field_values", [
                ("document_id", document.into()),
                ("field_id", field.into()),
                ("added_at", field.into()),
                ("is_empty", false.into()),
                ("text_value", text.into()),
            ]).await;
        }
        // A link to itself, and one without the other end.
        for (position, linked) in [one, two].into_iter().enumerate() {
            insert(&mut connection, "depaper_document_links", [
                ("document_id", one.into()),
                ("field_id", links.into()),
                ("linked_document_id", linked.into()),
                ("position", i32::try_from(position).unwrap().into()),
            ]).await;
        }
        drop(connection);
        test.search_updates().await;
        let old = [(links, json!([one, two])), (website, "no link".into())];
        let same = put(&test, system, one, &old).await.unwrap();
        assert_eq!(same, json!([[links, [one, two]], [website, "no link"]]));
        assert_eq!(history(&test, one, 0).await, []);

        let new = [(links, json!([two, one])), (website, "no link".into())];
        let turned = put(&test, system, one, &new).await.unwrap();
        assert_eq!(turned, json!([[links, [two, one]], [website, "no link"]]));
        test.search_updates().await;
        put(&test, system, one, &[(links, json!([]))]).await.unwrap();
        assert_eq!(values(&test, one).await, json!([[links, []]]));
        assert_eq!((values(&test, two).await, test.search_updates().await), (json!([]), vec![one]));
        assert_eq!(places(put(&test, system, one, &[(links, json!([one]))]).await).len(), 1);
    }

    /// The API shows such a number as null, so a client cannot see it, and must
    /// not remove it when it sends the list back.
    async fn null_keeps_an_infinite_number(test: TestDatabase) {
        let test = Test::new(test).await;
        let infinite = match test.database.system() {
            System::Sqlite => "9e999",
            System::Postgres => "'Infinity'",
            // The database has no such number.
            System::MariaDb => return,
        };
        let number = field(&test, "Number", DataType::Float).await;
        let document = document(&test).await;
        put(&test, &test.system, document, &[(number, json!(1))]).await.unwrap();
        test.sql(&format!("UPDATE depaper_custom_field_values SET number_value = {infinite}")).await;
        assert_eq!(values(&test, document).await, json!([[number, null]]));
        assert_eq!(stored(&test, document, number).await, Some((false, None)));
        put(&test, &test.system, document, &[(number, Value::Null)]).await.unwrap();
        assert_eq!(stored(&test, document, number).await, Some((false, None)));
        put(&test, &test.system, document, &[(number, json!(2))]).await.unwrap();
        assert_eq!(values(&test, document).await, json!([[number, 2.0]]));
        put(&test, &test.system, document, &[(number, Value::Null)]).await.unwrap();
        assert_eq!(stored(&test, document, number).await, Some((true, None)));
    }

    async fn a_link_needs_the_right_for_its_other_end(test: TestDatabase) {
        let test = Test::new(test).await;
        let rights = ["view_document", "change_document", "view_customfield"];
        let (anna, _) = test.user("anna", &rights).await;
        let (bert, _) = test.user("bert", &rights).await;
        let links = field(&test, "Links", DataType::DocumentLink).await;
        let of = async |owner| {
            NewDocument { owner: Some(owner), ..Default::default() }.insert(&test.database).await
        };
        let (own, seen, hidden, free) = (of(bert).await, of(anna).await, of(anna).await, document(&test).await);
        test.sql(&format!(
            "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, \
             can_change, can_delete) VALUES ('document', {seen}, {bert}, true, false, false)"
        )).await;
        let bert = test.actor(bert).await;
        test.search_updates().await;
        let refused = put(&test, &bert, own, &[(links, json!([free, seen]))]).await;
        assert!(matches!(refused, Err(Error::Forbidden(_))), "{refused:?}");
        for document in [own, seen, free] {
            assert_eq!(values(&test, document).await, json!([]));
        }
        assert!(test.search_updates().await.is_empty());

        // The links of somebody else can stay and go away.
        let all = json!([free, seen, hidden]);
        put(&test, &test.system, own, &[(links, all.clone())]).await.unwrap();
        let same = put(&test, &bert, own, &[(links, all.clone())]).await.unwrap();
        assert_eq!(same, json!([[links, all]]));
        put(&test, &bert, own, &[(links, json!([seen]))]).await.unwrap();
        assert_eq!(values(&test, hidden).await, json!([[links, []]]));
        assert_eq!(values(&test, seen).await, json!([[links, [own]]]));
    }

    async fn many_documents_change_at_once(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        let administrator = &many::administrator(&test).await;
        let change = async |actor: &Actor, documents: &[i64], input: &BulkInput| {
            many::change_documents(&test, actor, documents, input).await
        };
        let links = field(&test, "Links", DataType::DocumentLink).await;
        let text = field(&test, "Text", DataType::String).await;
        let old = field(&test, "Old", DataType::String).await;
        let (one, two, three) = (document(&test).await, document(&test).await, document(&test).await);
        let other = document(&test).await;
        put(&test, system, one, &[(old, "x".into()), (text, "keep".into())]).await.unwrap();
        put(&test, system, two, &[(links, json!([other]))]).await.unwrap();
        test.search_updates().await;

        let input = BulkInput {
            remove_custom_fields: vec![old],
            add_custom_fields: vec![(links, Some(json!([one, three]))), (text, None)],
            ..Default::default()
        };
        change(administrator, &[two, one], &input).await.unwrap().unwrap();
        let of = async |document| values(&test, document).await;
        assert_eq!(of(one).await, json!([[text, "keep"], [links, [three, two]]]));
        assert_eq!(of(two).await, json!([[links, [one, three]], [text, null]]));
        assert_eq!(of(three).await, json!([[links, [one, two]]]));
        assert_eq!(of(other).await, json!([[links, []]]));
        assert_eq!(test.search_updates().await, [one, two, three, other]);
        // A document at the other end has one entry, with all its links.
        let entries = history(&test, three, 0).await;
        assert_eq!(entries, [entry("create", "Links", &format!("[{one},{two}]"))]);
        assert_eq!(history(&test, other, 1).await, [entry("update", "Links", "[]")]);
        let of_links = |entries: Vec<(String, String, String)>| {
            entries.into_iter().filter(|(_, field, _)| field == "Links").collect::<Vec<_>>()
        };
        let expected = [entry("create", "Links", &format!("[{three},{two}]"))];
        assert_eq!(of_links(history(&test, one, 2).await), expected);
        let expected = [entry("update", "Links", &format!("[{one},{three}]"))];
        assert_eq!(of_links(history(&test, two, 1).await), expected);

        let set = |value: Value| BulkInput {
            add_custom_fields: vec![(text, Some(value))],
            ..Default::default()
        };
        let before = (modified_at(&test, one).await, modified_at(&test, two).await);
        change(administrator, &[one, two], &set("new".into())).await.unwrap().unwrap();
        assert!(modified_at(&test, one).await > before.0);
        assert!(modified_at(&test, two).await > before.1);
        assert_eq!(of(one).await, json!([[text, "new"], [links, [three, two]]]));

        for input in [
            set(json!(5)),
            BulkInput { add_custom_fields: vec![(999, None)], ..Default::default() },
            BulkInput { add_custom_fields: vec![(links, Some(json!([999])))], ..Default::default() },
            BulkInput { remove_custom_fields: vec![999], ..Default::default() },
            BulkInput { add_tags: vec![999], ..Default::default() },
            BulkInput { remove_tags: vec![999], ..Default::default() },
        ] {
            let result = change(administrator, &[one, two], &input).await;
            assert_eq!(wrong(result), ["non_field_errors"]);
        }

        // One document without the right stops all of them.
        let (bert, _) = test.user("bert", &["view_document", "change_document", "view_customfield"]).await;
        let (anna, _) = test.user("anna", &[]).await;
        test.sql(&format!("UPDATE depaper_documents SET owner_id = {anna} WHERE id = {two}")).await;
        test.sql(&format!(
            "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, \
             can_change, can_delete) VALUES ('document', {two}, {bert}, true, false, false)"
        )).await;
        let bert = test.actor(bert).await;
        let refused = change(&bert, &[one, two], &set("no".into())).await;
        assert!(matches!(refused, Err(Error::Forbidden(_))), "{refused:?}");
        assert_eq!(of(one).await[0], json!([text, "new"]));
        // The same is true for a new link.
        let link = BulkInput {
            add_custom_fields: vec![(links, Some(json!([two])))],
            ..Default::default()
        };
        let refused = change(&bert, &[other], &link).await;
        assert!(matches!(refused, Err(Error::Forbidden(_))), "{refused:?}");
        assert_eq!(of(other).await, json!([[links, []]]));
    }

    async fn a_choice_goes_away_while_a_document_gets_it(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        let options = |labels: &[&str]| {
            let options = labels.iter().map(|label| json!({ "id": label, "label": label }));
            settings(json!({ "select_options": options.collect::<Vec<_>>() }))
        };
        let state = choice(&test, "State", &["a", "b"]).await;
        let document = document(&test).await;
        for _ in 0..10 {
            let list = [(state, "b".into())];
            let (removed, chosen) = tokio::join!(
                save(&test, state, options(&["a"])),
                put(&test, system, document, &list),
            );
            removed.unwrap();
            if let Err(error) = chosen {
                assert_eq!(places(Err::<(), _>(error)), [(0, "non_field_errors")]);
            }
            let left = values(&test, document).await;
            assert!([json!([]), json!([[state, null]])].contains(&left), "{left}");
            save(&test, state, options(&["a", "b"])).await.unwrap();
        }
    }

    async fn two_documents_get_links_at_the_same_moment(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        let links = field(&test, "Links", DataType::DocumentLink).await;
        let (one, two, three) = (document(&test).await, document(&test).await, document(&test).await);
        for _ in 0..10 {
            let lists = [[(links, json!([two, three]))], [(links, json!([one, three]))]];
            let (first, second) = tokio::join!(
                put(&test, system, one, &lists[0]),
                put(&test, system, two, &lists[1]),
            );
            first.unwrap();
            second.unwrap();
            let mut ends = Vec::new();
            for document in [one, two, three] {
                let list = values(&test, document).await[0][1].clone();
                for other in list.as_array().unwrap() {
                    ends.push((document, other.as_i64().unwrap()));
                }
            }
            assert!(ends.iter().all(|(from, to)| ends.contains(&(*to, *from))), "{ends:?}");
            for document in [one, two] {
                put(&test, system, document, &[]).await.unwrap();
            }
        }
    }
}
