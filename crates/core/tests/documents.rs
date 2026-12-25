//! Documents: what a reader gets, and what a change does.

mod common;

use std::collections::BTreeSet;

use common::documents::insert;
use common::{
    NewDocument, NewFile, Test, TestDatabase, all_of, everything, holders, named, owned_by,
};
use depaper_core::{
    Actor, Correspondent, CustomField, CustomFieldInput, CustomValue, DataType, Date, Document,
    DocumentDetails, DocumentInput, DocumentType, Error, FieldValue, Found, GrantsInput, Month,
    SharingDetails, SharingInput, Tag, TagInput, Text,
};
use serde_json::json;

const EDITOR: [&str; 6] = [
    "view_document",
    "change_document",
    "delete_document",
    "view_tag",
    "view_correspondent",
    "view_documenttype",
];

fn titled(title: &str) -> DocumentInput {
    DocumentInput {
        title: Some(title.into()),
        ..Default::default()
    }
}

fn tagged(tags: &[i64]) -> DocumentInput {
    DocumentInput {
        tags: Some(tags.into()),
        ..Default::default()
    }
}

/// Grants for users, as the input of a change.
fn for_users(view: &[i64], change: &[i64]) -> SharingInput {
    SharingInput {
        owner: None,
        grants: Some(GrantsInput {
            view: all_of(&holders(view, &[])),
            change: all_of(&holders(change, &[])),
        }),
    }
}

async fn change(
    test: &Test,
    actor: &Actor,
    document: i64,
    input: DocumentInput,
) -> Result<Found<Document>, Error> {
    change_with(test, actor, document, input, SharingInput::default(), None).await
}

async fn change_with(
    test: &Test,
    actor: &Actor,
    document: i64,
    input: DocumentInput,
    sharing: SharingInput,
    version: Option<i64>,
) -> Result<Found<Document>, Error> {
    let opened = test.archive.open::<Document>(actor, document).await?;
    let details = DocumentDetails {
        version,
        ..DocumentDetails::all()
    };
    let found = opened.change(&input, &sharing, (details, false)).await?;
    Ok(found.shown().expect("the actor may see documents"))
}

async fn all_of_it(test: &Test, document: i64) -> Document {
    let details = DocumentDetails::all();
    let found = test
        .archive
        .get_details(&test.system, document, SharingDetails::GRANTS, details);
    found.await.unwrap().object
}

/// The fields with a problem.
fn wrong<T: std::fmt::Debug>(result: Result<T, Error>) -> Vec<&'static str> {
    let Err(Error::Invalid(problems)) = result else {
        panic!("this is not a wrong input: {result:?}");
    };
    problems.into_iter().map(|problem| problem.field).collect()
}

on_every_system! {
    async fn a_list_has_the_documents_that_the_reader_can_see(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (bert, _) = test.user("bert", &EDITOR).await;
        let january = Date::from_calendar_date(2024, Month::January, 1).unwrap();
        let day = |created| NewDocument { created, ..Default::default() };
        let one = day(january).insert(&test.database).await;
        let two = day(january).insert(&test.database).await;
        let old = day(january.previous_day().unwrap()).insert(&test.database).await;
        let hidden = NewDocument { owner: Some(anna), ..Default::default() };
        let hidden = hidden.insert(&test.database).await;
        let trashed = NewDocument::default().insert(&test.database).await;
        test.archive.move_to_trash(&test.system, trashed).await.unwrap();
        NewFile::default().insert_version(&test.database, one).await;

        let ids = async |user| {
            let actor = test.actor(user).await;
            let mut selection = everything::<Document>();
            selection.order = vec![Document::BY_CREATED.descending(), Document::BY_ID.descending()];
            let list = test.archive.list(&actor, selection).await.unwrap();
            assert_eq!(list.count_with_descendants, None);
            list.objects.iter().map(|found| found.object.id).collect::<Vec<_>>()
        };
        assert_eq!(ids(anna).await, [hidden, two, one, old]);
        assert_eq!(ids(bert).await, [two, one, old]);
        let anna = test.actor(anna).await;
        change_with(&test, &anna, hidden, Default::default(), for_users(&[bert], &[]), None).await.unwrap();
        assert_eq!(ids(bert).await, [hidden, two, one, old]);
        let of_owner = test.archive.get::<Document>(&anna, hidden, false).await.unwrap();
        assert!(of_owner.object.is_shared_by_reader);
        let bert = test.actor(bert).await;
        let of_other = test.archive.get::<Document>(&bert, hidden, false).await.unwrap();
        assert!(!of_other.object.is_shared_by_reader);
        assert!(!of_other.sharing.unwrap().may_change);
    }

    async fn a_reader_gets_the_parts_of_the_wanted_version(test: TestDatabase) {
        let test = Test::new(test).await;
        let text = "ü".repeat(2000);
        let file = NewFile { text: text.clone(), page_count: Some(3), ..Default::default() };
        let document = NewDocument { file, ..Default::default() }.insert(&test.database).await;
        let get = async |details| {
            let found = test.archive.get_details::<Document>(&test.system, document, SharingDetails::default(), details);
            found.await.map(|found| found.object)
        };
        let beginning = DocumentDetails { text: Text::Beginning(550), ..Default::default() };
        assert_eq!(get(beginning).await.unwrap().content, "ü".repeat(550));
        assert_eq!(get(DocumentDetails::default()).await.unwrap().content, "");

        let newer = NewFile { text: "new".into(), page_count: None, label: Some("second".into()), ..Default::default() };
        let newer = newer.insert_version(&test.database, document).await;
        let newest = get(DocumentDetails::all()).await.unwrap();
        assert_eq!((newest.content.as_str(), newest.page_count), ("new", None));
        let versions: Vec<_> = newest.versions.iter().map(|file| (file.id, file.version_number)).collect();
        assert_eq!(versions, [(newer, 1), (document, 0)]);
        assert_eq!(newest.versions[0].version_label.as_deref(), Some("second"));
        assert_eq!(newest.first_file().unwrap().id, document);

        let of_version = |version| DocumentDetails { version: Some(version), ..DocumentDetails::all() };
        let first = get(of_version(document)).await.unwrap();
        assert_eq!((first.content, first.page_count), (text, Some(3)));
        let other = NewDocument::default().insert(&test.database).await;
        for unknown in [other, 999] {
            assert!(matches!(get(of_version(unknown)).await, Err(Error::NotFound)));
        }
        let added = test.archive.get::<Document>(&test.system, newer, false).await;
        assert!(matches!(added, Err(Error::NotFound)));
    }

    async fn a_file_name_has_the_date_the_correspondent_and_the_title(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let input = named("Se/cret: \"Bank\"");
        let owner = owned_by(Some(anna));
        let bank = test.archive.create::<Correspondent>(&test.system, input, owner).await;
        let bank = bank.unwrap().shown().unwrap().object.label.id;
        let created = Date::from_calendar_date(2024, Month::February, 3).unwrap();
        let name = async |title: &str, correspondent, reader: &Actor| {
            let document = NewDocument { created, correspondent, ..NewDocument::titled(title) };
            let document = document.insert(&test.database).await;
            let found = test.archive.get::<Document>(reader, document, false).await.unwrap();
            assert_eq!(found.object.correspondent_id, correspondent);
            found.object.file_name("pdf")
        };
        for (title, correspondent, expected) in [
            ("T", Some(bank), "2024-02-03 Se-cret- -Bank- T.pdf"),
            ("", Some(bank), "2024-02-03 Se-cret- -Bank-.pdf"),
            ("a/b\\c:d*e?f\"g<h>i|j\u{1}\n", None, "2024-02-03 a-b-c-d-e-f-g-h-i-j--.pdf"),
            ("Übersicht 'ß'", None, "2024-02-03 Übersicht 'ß'.pdf"),
            ("", None, "2024-02-03.pdf"),
        ] {
            assert_eq!(name(title, correspondent, &test.system).await, expected);
        }
        let long = name(&"😀".repeat(128), None, &test.system).await;
        assert!((252..=255).contains(&long.len()) && long.ends_with("😀.pdf"), "{long}");
        // The ID stays visible, the name does not.
        let (bert, _) = test.user("bert", &EDITOR).await;
        let bert = test.actor(bert).await;
        assert_eq!(name("T", Some(bank), &bert).await, "2024-02-03 T.pdf");
    }

    async fn a_file_leads_to_its_document(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (bert, _) = test.user("bert", &EDITOR).await;
        let document = NewDocument { owner: Some(anna), ..Default::default() };
        let document = document.insert(&test.database).await;
        let version = NewFile::default().insert_version(&test.database, document).await;
        let anna = test.actor(anna).await;
        for is_trashed in [false, true] {
            if is_trashed {
                test.archive.move_to_trash(&anna, document).await.unwrap();
            }
            for file in [document, version] {
                assert_eq!(test.archive.document_of_file(&anna, file).await.unwrap(), document);
            }
        }
        let of_other = test.archive.document_of_file(&test.actor(bert).await, version).await;
        assert!(matches!(of_other, Err(Error::Forbidden(_))));
        let unknown = test.archive.document_of_file(&anna, 999).await;
        assert!(matches!(unknown, Err(Error::NotFound)));
        let (carl, _) = test.user("carl", &[]).await;
        let without_right = test.archive.document_of_file(&test.actor(carl).await, 999).await;
        assert!(matches!(without_right, Err(Error::Forbidden(_))));
    }

    async fn duplicates_are_other_documents_with_the_same_file(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (bert, _) = test.user("bert", &EDITOR).await;
        let copy = async |owner, year| {
            let file = NewFile { checksum: Some("a".repeat(64)), ..Default::default() };
            let created = Date::from_calendar_date(year, Month::May, 5).unwrap();
            let copy = NewDocument { owner, created, file, ..NewDocument::titled("Copy") };
            copy.insert(&test.database).await
        };
        let one = copy(None, 2021).await;
        let of_anna = copy(Some(anna), 2020).await;
        let newest = copy(None, 2024).await;
        let trashed = copy(None, 2022).await;
        let same_day = copy(None, 2022).await;
        NewDocument::default().insert(&test.database).await;
        test.archive.move_to_trash(&test.system, trashed).await.unwrap();
        // Bert shares two copies with Anna, and deletes one of them.
        let shared = copy(Some(bert), 2019).await;
        let shared_and_deleted = copy(Some(bert), 2018).await;
        for id in [shared, shared_and_deleted] {
            test.sql(&format!(
                "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, \
                 can_change, can_delete) VALUES ('document', {id}, {anna}, true, true, true)"
            )).await;
        }
        test.archive.move_to_trash(&test.system, shared_and_deleted).await.unwrap();
        for (user, expected) in [
            (anna, vec![newest, trashed, same_day, of_anna, shared]),
            (bert, vec![newest, trashed, same_day, shared, shared_and_deleted]),
        ] {
            let actor = test.actor(user).await;
            let details = DocumentDetails::all();
            let found = test.archive.get_details::<Document>(&actor, one, SharingDetails::default(), details);
            let duplicates = found.await.unwrap().object.duplicates;
            let ids: Vec<_> = duplicates.iter().map(|copy| copy.id).collect();
            assert_eq!(ids, expected);
            assert!(duplicates[0].deleted_at.is_none() && duplicates[1].deleted_at.is_some());
        }
    }

    async fn notes_depend_on_the_rights_of_the_reader(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &["view_document", "view_note"]).await;
        let (bert, _) = test.user("bert", &["view_document", "view_note", "view_user"]).await;
        let (carl, _) = test.user("carl", &["view_document"]).await;
        let document = NewDocument::default().insert(&test.database).await;
        let version = NewFile::default().insert_version(&test.database, document).await;
        let mut connection = test.database.connection().await.unwrap();
        for (text, author, file, created_at) in [
            ("second", Some(bert), None, 2),
            ("first", Some(anna), None, 1),
            ("third", None, None, 3),
            ("of the version", Some(anna), Some(version), 4),
        ] {
            let values = [
                ("document_id", document.into()),
                ("file_id", Option::<i64>::into(file)),
                ("author_id", author.into()),
                ("created_at", created_at.into()),
                ("format", "plain".into()),
                ("content", text.into()),
            ];
            insert(&mut connection, "depaper_notes", values).await;
        }
        drop(connection);
        let notes = async |user| {
            let actor = test.actor(user).await;
            let found = test.archive.get::<Document>(&actor, document, false).await;
            let notes = found.unwrap().object.notes.into_iter();
            let notes = notes.map(|note| {
                let author = note.author.map(|author| (author.id, author.names.is_some()));
                (note.content, author)
            });
            notes.collect::<Vec<_>>()
        };
        let expected = |first, second| {
            vec![("first".to_owned(), first), ("second".to_owned(), second), ("third".to_owned(), None)]
        };
        assert_eq!(notes(anna).await, expected(Some((anna, false)), None));
        assert_eq!(notes(bert).await, expected(Some((anna, true)), Some((bert, true))));
        assert!(notes(carl).await.is_empty());
    }

    async fn custom_fields_have_the_types_of_their_values(test: TestDatabase) {
        let test = Test::new(test).await;
        let other = NewDocument::default().insert(&test.database).await;
        let document = NewDocument::default().insert(&test.database).await;
        let mut connection = test.database.connection().await.unwrap();
        let date = Date::from_calendar_date(2024, Month::February, 29).unwrap();
        let mut expected = Vec::new();
        for (field_id, data_type, column, value, result) in [
            (9, "string", "text_value", "Text ü".into(), CustomValue::Text("Text ü".into())),
            (8, "date", "date_value", date.into(), CustomValue::Date(date)),
            (7, "boolean", "boolean_value", false.into(), CustomValue::Boolean(false)),
            (6, "integer", "number_value", (-5.0).into(), CustomValue::Integer(-5)),
            (5, "float", "number_value", 1.5.into(), CustomValue::Number(1.5)),
            (4, "documentlink", "text_value", Option::<String>::None.into(), CustomValue::Documents(vec![other])),
            (3, "monetary", "text_value", "USD-12.50".into(), CustomValue::Text("USD-12.50".into())),
        ] {
            let name = format!("field {field_id}");
            let values = [
                ("id", field_id.into()),
                ("name", name.as_str().into()),
                ("name_sort", name.as_str().into()),
                ("name_fold", name.as_str().into()),
                ("data_type", data_type.into()),
                ("created_at", 0.into()),
            ];
            insert(&mut connection, "depaper_custom_fields", values).await;
            for (document_id, is_empty) in [(document, false), (other, true)] {
                let mut values = vec![
                    ("document_id", document_id.into()),
                    ("field_id", field_id.into()),
                    ("added_at", (10 - field_id).into()),
                    ("is_empty", is_empty.into()),
                ];
                if !is_empty {
                    values.push((column, depaper_database::sea_query::Expr::clone(&value)));
                }
                insert(&mut connection, "depaper_custom_field_values", values).await;
            }
            expected.push(FieldValue { field_id, value: Some(result) });
        }
        let link = [
            ("document_id", document.into()),
            ("field_id", 4.into()),
            ("linked_document_id", other.into()),
            ("position", 0.into()),
        ];
        insert(&mut connection, "depaper_document_links", link).await;
        drop(connection);
        assert_eq!(all_of_it(&test, document).await.custom_fields, expected);
        let empty = all_of_it(&test, other).await.custom_fields;
        assert_eq!(empty.len(), 7);
        assert!(empty.iter().all(|field| field.value.is_none()), "{empty:?}");
    }

    async fn a_change_touches_only_what_it_names(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let as_anna = test.actor(anna).await.at(Some("2001:db8::7".parse().unwrap()));
        let correspondent = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let tag = test.tag("Tax", None).await;
        let document = NewDocument { owner: Some(anna), tags: vec![tag], ..NewDocument::titled("Old") };
        let document = document.insert(&test.database).await;
        test.search_updates().await;
        let before = all_of_it(&test, document).await;

        let input = DocumentInput {
            correspondent_id: Some(Some(correspondent)),
            archive_serial_number: Some(Some(0)),
            created: Some(Date::from_calendar_date(2021, Month::March, 5).unwrap()),
            ..titled("Ärger")
        };
        let after = change(&test, &as_anna, document, input.clone()).await.unwrap();
        assert!(after.sharing.unwrap().grants.is_some());
        let after = after.object;
        assert!(after.modified_at > before.modified_at);
        let expected = Document {
            title: "Ärger".into(),
            correspondent_id: Some(correspondent),
            correspondent_name: Some("Bank".into()),
            archive_serial_number: Some(0),
            created: input.created.unwrap(),
            modified_at: after.modified_at,
            ..before
        };
        assert_eq!(after, expected);
        assert_eq!(all_of_it(&test, document).await, after);
        assert_eq!(test.search_updates().await, [document]);
        let entries = test.history(document).await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].changes(), json!({
            "title": ["Old", "Ärger"],
            "created": ["2024-03-31", "2021-03-05"],
            "correspondent": ["None", correspondent.to_string()],
            "archive_serial_number": ["None", "0"],
        }));
        let who = (entries[0].actor_id, entries[0].remote_address.as_deref());
        assert_eq!(who, (Some(anna), Some("2001:db8::7")));
        assert_eq!((entries[0].object_id, entries[0].action.as_str()), (document, "update"));

        // Nothing is different, except the time.
        let again = change(&test, &as_anna, document, input).await.unwrap().object;
        assert!(again.modified_at > after.modified_at);
        assert_eq!(again, Document { modified_at: again.modified_at, ..after });
        assert_eq!(test.history(document).await.len(), 1);
        assert_eq!(test.search_updates().await, [document]);

        let empty = DocumentInput {
            title: Some(String::new()),
            correspondent_id: Some(None),
            archive_serial_number: Some(None),
            ..tagged(&[])
        };
        let empty = change(&test, &as_anna, document, empty).await.unwrap().object;
        assert_eq!((empty.title.as_str(), empty.correspondent_id), ("", None));
        assert!(empty.archive_serial_number.is_none() && empty.tags.is_empty());
        let entries = test.history(document).await;
        let lost = json!({ "tags": { "type": "m2m", "operation": "delete", "objects": ["Tax"] } });
        assert_eq!(entries[2].changes(), lost);
        assert_eq!(entries[1].changes()["title"], json!(["Ärger", ""]));
    }

    async fn a_wrong_change_changes_nothing(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (bert, _) = test.user("bert", &EDITOR).await;
        let as_bert = test.actor(bert).await;
        let input = TagInput { label: named("of Anna"), ..Default::default() };
        let hidden = test.archive.create::<Tag>(&test.system, input, owned_by(Some(anna))).await;
        let hidden = hidden.unwrap().shown().unwrap().object.label.id;
        let document = NewDocument { owner: Some(bert), ..Default::default() };
        let document = document.insert(&test.database).await;
        test.search_updates().await;
        let before = all_of_it(&test, document).await;

        let input = |tag| DocumentInput {
            title: Some("x".repeat(129)),
            content: Some("lost".into()),
            correspondent_id: Some(Some(998)),
            document_type_id: Some(Some(998)),
            storage_path_id: Some(Some(998)),
            archive_serial_number: Some(Some(4_294_967_296)),
            tags: Some(vec![tag]),
            ..Default::default()
        };
        let sharing = SharingInput { owner: Some(Some(998)), ..for_users(&[998], &[]) };
        let result = change_with(&test, &as_bert, document, input(998), sharing, None).await;
        let expected = [
            "archive_serial_number", "correspondent", "document_type", "owner", "set_permissions",
            "storage_path", "tags", "title",
        ];
        assert_eq!(wrong(result).into_iter().collect::<BTreeSet<_>>(), expected.into());

        let message = async |tag: i64| {
            let result = change(&test, &as_bert, document, tagged(&[tag])).await;
            result.unwrap_err().to_string().replace(&tag.to_string(), "?")
        };
        assert_eq!(message(hidden).await, message(998).await);
        assert_eq!(all_of_it(&test, document).await, before);
        assert!(test.history(document).await.is_empty());
        assert!(test.search_updates().await.is_empty());
    }

    async fn what_the_actor_cannot_see_stays(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (bert, _) = test.user("bert", &EDITOR).await;
        let of_anna = owned_by(Some(anna));
        let input = |name: &str, parent_id| TagInput { label: named(name), parent_id, ..Default::default() };
        let open = test.tag("open", None).await;
        let root = test.tag("root", None).await;
        let hidden = test.archive.create::<Tag>(&test.system, input("hidden", Some(Some(root))), of_anna.clone());
        let hidden = hidden.await.unwrap().shown().unwrap().object.label.id;
        let correspondent = test.archive.create::<Correspondent>(&test.system, named("secret"), of_anna);
        let correspondent = correspondent.await.unwrap().shown().unwrap().object.label.id;
        let document = NewDocument {
            tags: vec![open, root, hidden],
            correspondent: Some(correspondent),
            ..Default::default()
        };
        let document = document.insert(&test.database).await;
        let as_bert = test.actor(bert).await;

        // A client that sends back what it got.
        let same = DocumentInput {
            correspondent_id: Some(Some(correspondent)),
            ..tagged(&[open, root, hidden])
        };
        let same = change(&test, &as_bert, document, same).await.unwrap().object;
        assert_eq!((same.tags, same.correspondent_id), (vec![open, root, hidden], Some(correspondent)));
        // A client that sends only what it knows.
        let known = change(&test, &as_bert, document, tagged(&[])).await.unwrap().object;
        assert_eq!(known.tags, [root, hidden]);
        let by_owner = test.actor(anna).await;
        let gone = change(&test, &by_owner, document, tagged(&[])).await.unwrap().object;
        assert!(gone.tags.is_empty());
        let none = DocumentInput { correspondent_id: Some(None), ..Default::default() };
        let none = change(&test, &as_bert, document, none).await.unwrap().object;
        assert_eq!(none.correspondent_id, None);
    }

    async fn a_document_that_is_done_leaves_the_inbox(test: TestDatabase) {
        let test = Test::new(test).await;
        let inbox = TagInput { label: named("Inbox"), is_inbox_tag: Some(true), ..Default::default() };
        let inbox = test.create::<Tag>(inbox).await.object.label.id;
        let child = test.tag("child", Some(inbox)).await;
        let other = test.tag("other", None).await;
        let document = NewDocument { tags: vec![inbox, child, other], ..Default::default() };
        let document = document.insert(&test.database).await;
        let done = |tags: Option<&[i64]>| DocumentInput {
            tags: tags.map(Into::into),
            remove_inbox_tags: true,
            ..Default::default()
        };
        let left = change(&test, &test.system, document, done(None)).await.unwrap();
        assert_eq!(left.object.tags, [other]);
        let left = change(&test, &test.system, document, done(Some(&[child, other]))).await.unwrap();
        assert_eq!(left.object.tags, [inbox, child, other]);
    }

    async fn a_hidden_tag_goes_away_only_by_its_id(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (bert, _) = test.user("bert", &EDITOR).await;
        let root = test.tag("root", None).await;
        let hidden = TagInput { label: named("hidden"), parent_id: Some(Some(root)), ..Default::default() };
        let hidden = test.archive.create::<Tag>(&test.system, hidden, owned_by(Some(anna))).await;
        let hidden = hidden.unwrap().shown().unwrap().object.label.id;
        let below = test.tag("below", Some(hidden)).await;
        let open = test.tag("open", None).await;
        let elsewhere = TagInput { label: named("elsewhere"), ..Default::default() };
        let elsewhere = test.archive.create::<Tag>(&test.system, elsewhere, owned_by(Some(anna))).await;
        let elsewhere = elsewhere.unwrap().shown().unwrap().object.label.id;
        let document = NewDocument { tags: vec![root, hidden, below, open], ..Default::default() };
        let document = document.insert(&test.database).await;
        let as_bert = test.actor(bert).await;
        let without = |tags: Option<&[i64]>, removed: &[i64]| DocumentInput {
            tags: tags.map(Into::into),
            remove_tags: removed.into(),
            ..Default::default()
        };
        // A tag that is not on the document means nothing, hidden or missing.
        let same = change(&test, &as_bert, document, without(None, &[elsewhere, 999])).await.unwrap();
        assert_eq!(same.object.tags, [root, hidden, below, open]);
        let left = change(&test, &as_bert, document, without(Some(&[open]), &[hidden])).await.unwrap();
        assert_eq!(left.object.tags, [open]);
    }

    async fn a_change_can_ask_for_the_state_that_the_client_knows(test: TestDatabase) {
        let test = Test::new(test).await;
        let document = NewDocument::default().insert(&test.database).await;
        let field = test.create::<CustomField>(CustomFieldInput {
            name: Some("Note".into()),
            data_type: Some(DataType::String),
            ..Default::default()
        });
        let field = field.await.object.id;
        for round in 0..10 {
            let known = all_of_it(&test, document).await.modified_at;
            let input = |text: String| DocumentInput {
                title: Some(text.clone()),
                custom_fields: Some(vec![(field, json!(text))]),
                unchanged_since: Some(known),
                ..Default::default()
            };
            // Both read the same state, and both send the complete list.
            let (one, other) = tokio::join!(
                change(&test, &test.system, document, input(format!("one {round}"))),
                change(&test, &test.system, document, input(format!("other {round}"))),
            );
            let (won, lost) = match one {
                Ok(one) => (one, other),
                Err(_) => (other.unwrap(), one),
            };
            assert!(matches!(lost, Err(Error::ChangedMeanwhile)), "{lost:?}");
            let after = all_of_it(&test, document).await;
            assert_eq!((&after.title, after.modified_at), (&won.object.title, won.object.modified_at));
            assert_eq!(after.custom_fields, won.object.custom_fields);
            assert!(after.modified_at > known);
        }
    }

    async fn a_text_belongs_to_one_version(test: TestDatabase) {
        let test = Test::new(test).await;
        let document = NewDocument::default().insert(&test.database).await;
        let newer = NewFile { text: "new".into(), ..Default::default() };
        let newer = newer.insert_version(&test.database, document).await;
        let text = |text: &str| DocumentInput { content: Some(text.into()), ..Default::default() };
        let after = change(&test, &test.system, document, text("NEWER Ä")).await.unwrap();
        assert_eq!(after.object.content, "NEWER Ä");
        let sharing = SharingInput::default;
        let old = change_with(&test, &test.system, document, text("old"), sharing(), Some(document));
        assert_eq!(old.await.unwrap().object.content, "old");
        assert_eq!(all_of_it(&test, document).await.content, "NEWER Ä");
        let entries = test.history(document).await;
        let files: Vec<_> = entries.iter().map(|entry| entry.object_id).collect();
        assert_eq!(files, [newer, document]);
        assert_eq!(entries[0].changes(), json!({ "content": ["new", "NEWER Ä"] }));

        let other = NewDocument::default().insert(&test.database).await;
        let input = DocumentInput { title: Some("lost".into()), ..text("lost") };
        let wrong = change_with(&test, &test.system, document, input, sharing(), Some(other)).await;
        assert!(matches!(wrong, Err(Error::NotFound)));
        assert_eq!(all_of_it(&test, document).await.title, "Letter");
        let of_version = change(&test, &test.system, newer, text("lost")).await;
        assert!(matches!(of_version, Err(Error::NotFound)));
    }

    async fn a_change_needs_the_rights_for_the_document(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (bert, _) = test.user("bert", &EDITOR).await;
        let (carl, _) = test.user("carl", &["change_document"]).await;
        let document = NewDocument { owner: Some(anna), ..Default::default() };
        let document = document.insert(&test.database).await;
        let as_anna = test.actor(anna).await;
        let as_bert = test.actor(bert).await;
        let share = async |sharing| {
            change_with(&test, &as_anna, document, Default::default(), sharing, None).await.unwrap();
        };
        let by_bert = async |input, owner| {
            let sharing = SharingInput { owner, grants: None };
            change_with(&test, &as_bert, document, input, sharing, None).await
        };
        assert!(matches!(by_bert(titled("x"), None).await, Err(Error::NotFound)));
        assert!(matches!(test.archive.move_to_trash(&as_bert, document).await, Err(Error::NotFound)));
        share(for_users(&[bert], &[])).await;
        assert!(matches!(by_bert(titled("x"), None).await, Err(Error::Forbidden(_))));
        share(for_users(&[bert], &[bert])).await;
        assert_eq!(by_bert(titled("one"), None).await.unwrap().object.title, "one");
        assert!(matches!(by_bert(titled("x"), Some(Some(bert))).await, Err(Error::Forbidden(_))));
        assert_eq!(by_bert(titled("two"), Some(Some(anna))).await.unwrap().object.title, "two");
        assert!(matches!(test.archive.move_to_trash(&as_bert, document).await, Err(Error::Forbidden(_))));

        // The right to change without the right to see.
        share(SharingInput { owner: Some(None), grants: None }).await;
        let as_carl = test.actor(carl).await;
        let opened = test.archive.open::<Document>(&as_carl, document).await.unwrap();
        let details = DocumentDetails::all();
        let changed = opened.change(&titled("three"), &SharingInput::default(), (details, false)).await;
        assert!(changed.unwrap().shown().is_none());
        assert_eq!(all_of_it(&test, document).await.title, "three");
    }

    async fn a_serial_number_belongs_to_one_document(test: TestDatabase) {
        let test = Test::new(test).await;
        let one = NewDocument::default().insert(&test.database).await;
        let other = NewDocument::default().insert(&test.database).await;
        let numbered = |number| DocumentInput { archive_serial_number: Some(Some(number)), ..Default::default() };
        for round in 0..10 {
            let (first, second) = tokio::join!(
                change(&test, &test.system, one, numbered(round)),
                change(&test, &test.system, other, numbered(round)),
            );
            assert_ne!(first.is_ok(), second.is_ok(), "{first:?} {second:?}");
            let refused = if first.is_ok() { second } else { first };
            assert_eq!(wrong(refused), ["archive_serial_number"]);
        }
        let largest = Document::LARGEST_SERIAL_NUMBER;
        change(&test, &test.system, one, numbered(largest)).await.unwrap();
        test.archive.move_to_trash(&test.system, one).await.unwrap();
        let refused = change(&test, &test.system, other, numbered(largest)).await.unwrap_err();
        assert!(refused.to_string().contains("in the trash"), "{refused}");
    }

    async fn the_number_of_a_hidden_document_does_not_tell_that_it_is_in_the_trash(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (bert, _) = test.user("bert", &EDITOR).await;
        let of = |owner, number| NewDocument { owner: Some(owner), archive_serial_number: number, ..Default::default() };
        let hidden = of(bert, Some(7)).insert(&test.database).await;
        let own = of(anna, Some(8)).insert(&test.database).await;
        let document = of(anna, None).insert(&test.database).await;
        let anna = test.actor(anna).await;
        let numbered = |number| DocumentInput { archive_serial_number: Some(Some(number)), ..Default::default() };
        let refused = async |number| change(&test, &anna, document, numbered(number)).await.unwrap_err().to_string();
        let before = refused(7).await;
        test.archive.move_to_trash(&test.system, hidden).await.unwrap();
        assert_eq!(refused(7).await, before);
        test.archive.move_to_trash(&test.system, own).await.unwrap();
        assert!(refused(8).await.contains("in the trash"));
    }

    async fn changes_at_the_same_moment_all_count(test: TestDatabase) {
        let test = Test::new(test).await;
        let document = NewDocument::default().insert(&test.database).await;
        let (a, b) = (test.tag("a", None).await, test.tag("b", None).await);
        for round in 0..10 {
            let title = format!("title {round}");
            let content = format!("content {round}");
            let text = DocumentInput { content: Some(content.clone()), ..Default::default() };
            let correspondent = test.create::<Correspondent>(named(&title)).await.object.label.id;
            let from = DocumentInput { correspondent_id: Some(Some(correspondent)), ..Default::default() };
            let tags = if round % 2 == 0 { vec![a, b] } else { vec![b] };
            let results = tokio::join!(
                change(&test, &test.system, document, titled(&title)),
                change(&test, &test.system, document, text),
                change(&test, &test.system, document, from),
                change(&test, &test.system, document, tagged(&tags)),
            );
            for result in <[_; 4]>::from(results) {
                result.unwrap();
            }
            let after = all_of_it(&test, document).await;
            assert_eq!((after.title, after.content), (title, content));
            assert_eq!((after.correspondent_id, after.tags), (Some(correspondent), tags));

            // Afterward it is either refused or empty.
            let kind = test.create::<DocumentType>(named(&round.to_string())).await.object.label.id;
            let typed = DocumentInput { document_type_id: Some(Some(kind)), ..Default::default() };
            let (deleted, changed) = tokio::join!(
                test.archive.delete::<DocumentType>(&test.system, kind),
                change(&test, &test.system, document, typed),
            );
            deleted.unwrap();
            if changed.is_err() {
                assert_eq!(wrong(changed), ["document_type"]);
            }
            assert_eq!(all_of_it(&test, document).await.document_type_id, None);
        }
    }

    async fn two_users_add_the_same_tag_at_the_same_moment(test: TestDatabase) {
        let test = Test::new(test).await;
        let document = NewDocument::default().insert(&test.database).await;
        for round in 0..10 {
            let tag = test.tag(&round.to_string(), None).await;
            let only = [tag];
            let (one, other) = tokio::join!(
                change(&test, &test.system, document, tagged(&only)),
                change(&test, &test.system, document, tagged(&only)),
            );
            assert_eq!(one.unwrap().object.tags, only);
            assert_eq!(other.unwrap().object.tags, only);
        }
    }

    async fn a_document_can_have_very_many_tags(test: TestDatabase) {
        let test = Test::new(test).await;
        let count = 3000;
        let mut transaction = test.database.begin().await.unwrap();
        for id in 1..=count {
            let name = format!("tag {id:05}");
            let values = [
                ("id", id.into()),
                ("name", name.as_str().into()),
                ("name_sort", name.as_str().into()),
                ("name_fold", name.as_str().into()),
                ("color", "#a6cee3".into()),
                ("is_inbox_tag", false.into()),
                ("match_text", "".into()),
                ("match_algorithm", 1.into()),
                ("match_ignores_case", true.into()),
            ];
            insert(&mut transaction, "depaper_tags", values).await;
        }
        transaction.commit().await.unwrap();
        let document = NewDocument::default().insert(&test.database).await;
        let all: Vec<_> = (1..=count).collect();
        let after = change(&test, &test.system, document, tagged(&all)).await.unwrap();
        assert_eq!(after.object.tags, all);
        let half = &all[1500..];
        let after = change(&test, &test.system, document, tagged(half)).await.unwrap();
        assert_eq!(after.object.tags, half);
    }

    async fn the_trash_keeps_everything(test: TestDatabase) {
        let test = Test::new(test).await;
        let tag = test.tag("Tax", None).await;
        let correspondent = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let document = NewDocument {
            tags: vec![tag],
            correspondent: Some(correspondent),
            ..Default::default()
        };
        let document = document.insert(&test.database).await;
        test.search_updates().await;
        let count = async || {
            let tag = test.archive.get::<Tag>(&test.system, tag, false).await.unwrap();
            let bank = test.archive.get::<Correspondent>(&test.system, correspondent, false);
            let bank = bank.await.unwrap().object;
            assert_eq!(bank.last_correspondence.is_some(), bank.document_count > 0);
            (tag.object.document_count, bank.document_count)
        };
        assert_eq!(count().await, (1, 1));
        test.archive.move_to_trash(&test.system, document).await.unwrap();
        assert_eq!(count().await, (0, 0));
        assert_eq!(test.search_updates().await, [document]);
        for result in [
            test.archive.move_to_trash(&test.system, document).await,
            test.archive.get::<Document>(&test.system, document, false).await.map(drop),
            change(&test, &test.system, document, titled("x")).await.map(drop),
        ] {
            assert!(matches!(result, Err(Error::NotFound)), "{result:?}");
        }
        test.sql("UPDATE depaper_documents SET deleted_at = NULL").await;
        assert_eq!(count().await, (1, 1));
        assert_eq!(all_of_it(&test, document).await.tags, [tag]);
    }

    async fn the_history_can_be_off(test: TestDatabase) {
        let test = Test::new(test).await;
        let tag = test.tag("Tax", None).await;
        let document = NewDocument::default().insert(&test.database).await;
        let archive = test.archive.clone().with_history(false);
        let opened = archive.open::<Document>(&test.system, document).await.unwrap();
        let input = DocumentInput { title: Some("new".into()), ..tagged(&[tag]) };
        let sharing = SharingInput::default();
        opened.change(&input, &sharing, Default::default()).await.unwrap();
        archive.delete::<Tag>(&test.system, tag).await.unwrap();
        assert!(test.history(document).await.is_empty());
        assert_eq!(all_of_it(&test, document).await.title, "new");
    }
}
