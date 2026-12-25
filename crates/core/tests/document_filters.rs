//! What a list of documents can be filtered and sorted by, and the counts of a
//! selection.

mod common;

use common::documents::insert;
use common::{
    NewDocument, NewFile, Test, TestDatabase, everything, holders, input, named, owned_by,
};
use depaper_core::{
    Actor, Correspondent, Date, DatePart, Document, DocumentInput, DocumentSelection, DocumentType,
    Error, Filter, Month, Order, Related, SharingInput, Tag, TagInput, TextMatch, TimeOf,
};
use depaper_database::folded;
use depaper_database::sea_query::Expr;

const READER: [&str; 6] = [
    "view_document",
    "change_document",
    "view_tag",
    "view_correspondent",
    "view_documenttype",
    "view_storagepath",
];

/// One microsecond is the smallest step of a time.
const HOUR: i64 = 3_600_000_000;
const DAY: i64 = 24 * HOUR;

fn day(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).unwrap()
}

fn is(text: &str) -> TextMatch {
    TextMatch::Is(text.into())
}

fn contains(text: &str) -> TextMatch {
    TextMatch::Contains(text.into())
}

/// The IDs of a list in its order.
async fn list(
    test: &Test,
    reader: &Actor,
    filters: Vec<Filter<Document>>,
    order: Vec<Order<Document>>,
) -> Vec<i64> {
    let mut selection = everything::<Document>();
    (selection.filters, selection.order) = (filters, order);
    let list = test.archive.list(reader, selection).await.unwrap();
    let ids: Vec<_> = list.objects.iter().map(|found| found.object.id).collect();
    assert_eq!(list.count, ids.len() as u64);
    ids
}

async fn found(test: &Test, filter: Filter<Document>) -> Vec<i64> {
    list(test, &test.system, vec![filter], Vec::new()).await
}

async fn sorted(test: &Test, reader: &Actor, order: Order<Document>) -> Vec<i64> {
    list(test, reader, Vec::new(), vec![order]).await
}

async fn storage_path(test: &Test, id: i64, name: &str) -> i64 {
    let mut connection = test.database.connection().await.unwrap();
    let values = [
        ("id", id.into()),
        ("name", name.into()),
        ("name_sort", folded(name).into()),
        ("name_fold", folded(name).into()),
        ("path", "x".into()),
        ("match_text", "".into()),
        ("match_algorithm", 0.into()),
        ("match_ignores_case", true.into()),
    ];
    insert(&mut connection, "depaper_storage_paths", values).await;
    id
}

async fn custom_field(test: &Test, id: i64, name: &str, data_type: &str, extra: Option<&str>) {
    let mut connection = test.database.connection().await.unwrap();
    let values = [
        ("id", id.into()),
        ("name", name.into()),
        ("name_sort", folded(name).into()),
        ("name_fold", folded(name).into()),
        ("data_type", data_type.into()),
        ("extra_data", extra.into()),
        ("created_at", 0.into()),
    ];
    insert(&mut connection, "depaper_custom_fields", values).await;
}

/// Gives a custom field to a document, perhaps with a value.
async fn field_value(test: &Test, document: i64, field: i64, value: Option<(&'static str, Expr)>) {
    let mut connection = test.database.connection().await.unwrap();
    let mut values = vec![
        ("document_id", document.into()),
        ("field_id", field.into()),
        ("added_at", field.into()),
        ("is_empty", value.is_none().into()),
    ];
    values.extend(value);
    insert(&mut connection, "depaper_custom_field_values", values).await;
}

on_every_system! {
    async fn texts_ignore_the_case_in_every_script(test: TestDatabase) {
        let test = Test::new(test).await;
        let file = NewFile {
            text: "Die STRAßENBAHN hat Ärger".into(),
            original_name: Some("Scan 100%_Ü.PDF".into()),
            checksum: Some("abcdef01".into()),
            mime_type: "image/png".into(),
            ..Default::default()
        };
        let one = NewDocument { file, ..NewDocument::titled("ΟΔΟΣ 100%") }.insert(&test.database).await;
        let file = NewFile { mime_type: "IMAGE/Tiff".into(), ..Default::default() };
        let two = NewDocument { file, ..NewDocument::titled("Odos 1000") }.insert(&test.database).await;

        for (filter, expected) in [
            (Document::with_content(contains("aßenb")), vec![one]),
            (Document::with_content(TextMatch::EndsWith("ÄRGER".into())), vec![one]),
            (Document::with_content(contains("strasse")), vec![]),
            (Document::with_title_or_content("ärg".into()), vec![one]),
            (Document::with_title_or_content("ODOS".into()), vec![two]),
            (Document::with_title(is("οδος 100%")), vec![one]),
            (Document::with_title(contains("%")), vec![one]),
            (Document::with_title(contains("_")), vec![]),
            (Document::with_title(TextMatch::StartsWith("odo".into())), vec![two]),
            (Document::with_original_name(TextMatch::EndsWith("%_ü.pdf".into())), vec![one]),
            (Document::with_checksum(is("ABCDEF01")), vec![one]),
            (Document::with_mime_type("PNG".into()), vec![one]),
            (Document::with_mime_type("tiff".into()), vec![two]),
            (Document::with_mime_type("application/".into()), vec![]),
            (Document::with_title(contains("a\0")), vec![]),
            (Document::with_content(contains(&"a".repeat(1001))), vec![]),
        ] {
            assert_eq!(found(&test, filter).await, expected);
        }

        // The text belongs to the newest version, the other values to the
        // first file.
        let file = NewFile {
            text: "Volcano".into(),
            original_name: Some("newer.csv".into()),
            mime_type: "text/csv".into(),
            checksum: Some("99".into()),
            ..Default::default()
        };
        file.insert_version(&test.database, one).await;
        for (filter, expected) in [
            (Document::with_content(contains("volcano")), vec![one]),
            (Document::with_content(contains("ärger")), vec![]),
            (Document::with_original_name(contains("scan 100")), vec![one]),
            (Document::with_original_name(contains("newer")), vec![]),
            (Document::with_mime_type("csv".into()), vec![]),
            (Document::with_checksum(is("99")), vec![]),
        ] {
            assert_eq!(found(&test, filter).await, expected);
        }
    }

    async fn a_search_needs_each_word_somewhere(test: TestDatabase) {
        let test = Test::new(test).await;
        let bank = test.create::<Correspondent>(named("Äcme Bank")).await.object.label.id;
        let file = NewFile { text: "First lines, second".into(), ..Default::default() };
        let one = NewDocument { file, correspondent: Some(bank), ..NewDocument::titled("Contract") };
        let one = one.insert(&test.database).await;
        NewDocument::titled("Contract").insert(&test.database).await;
        for (text, is_found) in [
            ("contract ÄCME", true),
            ("second,first", true),
            ("lines first", true),
            ("\"first lines\" bank", true),
            ("\"lines first\"", false),
            ("contract nothing", false),
        ] {
            let expected = if is_found { vec![one] } else { vec![] };
            let filter = Document::with_words(text).unwrap();
            assert_eq!(found(&test, filter).await, expected, "{text}");
        }
        // Without a word there is nothing to look for.
        assert_eq!(found(&test, Document::with_words(" , ").unwrap()).await.len(), 2);
        let long = Document::with_words(&"a ".repeat(501)).unwrap();
        assert!(found(&test, long).await.is_empty());
        let words = |count| (0..count).map(|word| format!("w{word}")).collect::<Vec<_>>().join(" ");
        assert!(found(&test, Document::with_words(&words(Document::MOST_WORDS)).unwrap()).await.is_empty());
        assert!(Document::with_words(&words(Document::MOST_WORDS + 1)).is_none());

        // A document without a text still has a title.
        test.sql("DELETE FROM depaper_document_texts").await;
        assert_eq!(found(&test, Document::with_words("contract").unwrap()).await.len(), 2);
    }

    async fn related_objects_are_found_by_their_ids(test: TestDatabase) {
        let test = Test::new(test).await;
        let (a, b) = (test.tag("a", None).await, test.tag("b", None).await);
        let bank = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let shop = test.create::<Correspondent>(named("Shop")).await.object.label.id;
        let new = |tags: &[i64], correspondent| NewDocument { tags: tags.into(), correspondent, ..Default::default() };
        let one = new(&[a], Some(bank)).insert(&test.database).await;
        let two = new(&[a, b], Some(shop)).insert(&test.database).await;
        let three = new(&[], None).insert(&test.database).await;

        for (filter, expected) in [
            (Document::with_any(Related::Tag, vec![a, b]), vec![one, two]),
            (Document::with_any(Related::Tag, vec![b, 999]), vec![two]),
            (Document::with_any(Related::Tag, vec![]), vec![]),
            (Document::with_all(Related::Tag, vec![a, b]), vec![two]),
            (Document::with_all(Related::Tag, vec![a, a]), vec![one, two]),
            (Document::with_all(Related::Tag, vec![a, 999]), vec![]),
            (Document::with_none(Related::Tag, vec![b]), vec![one, three]),
            (Document::with_none(Related::Tag, vec![]), vec![one, two, three]),
            (Document::has(Related::Tag, true), vec![one, two]),
            (Document::has(Related::Tag, false), vec![three]),
            (Document::with_any(Related::Correspondent, vec![bank]), vec![one]),
            (Document::with_all(Related::Correspondent, vec![bank]), vec![one]),
            (Document::with_all(Related::Correspondent, vec![bank, shop]), vec![]),
            (Document::with_none(Related::Correspondent, vec![bank]), vec![two, three]),
            (Document::has(Related::Correspondent, true), vec![one, two]),
            (Document::has(Related::Correspondent, false), vec![three]),
            (Document::has(Related::Owner, false), vec![one, two, three]),
            (Document::has(Related::CustomField, true), vec![]),
            (Document::with_name_of(Related::Tag, is("B")), vec![two]),
            (Document::with_name_of(Related::Correspondent, contains("SHO")), vec![two]),
        ] {
            assert_eq!(found(&test, filter).await, expected);
        }
        // All filters apply together, and in the trash there is nothing.
        let both = || vec![Document::with_any(Related::Tag, vec![a]), Document::has(Related::Correspondent, true)];
        assert_eq!(list(&test, &test.system, both(), Vec::new()).await, [one, two]);
        test.archive.move_to_trash(&test.system, two).await.unwrap();
        assert_eq!(list(&test, &test.system, both(), Vec::new()).await, [one]);
        assert_eq!(found(&test, Document::with_name_of(Related::Tag, is("b"))).await, [0; 0]);
    }

    async fn the_last_moment_of_a_day_belongs_to_it(test: TestDatabase) {
        let test = Test::new(test).await;
        // The end of June 30, 2020 and of December 30, 1969, and the beginning
        // of the days after them.
        for (next_day, last, next) in [(1_593_561_600_000_000, 30, 1), (-DAY, 30, 31)] {
            for (added_at, day) in [(next_day - 1, last), (next_day, next)] {
                let new = NewDocument { added_at, ..Default::default() };
                let id = new.insert(&test.database).await;
                for other in [last, next] {
                    let filters = vec![
                        Document::at_part(TimeOf::Import, DatePart::Day, other, vec![(0, 0)]),
                        Filter::ids(vec![id]),
                    ];
                    let expected = if other == day { vec![id] } else { vec![] };
                    let found = list(&test, &test.system, filters, Vec::new()).await;
                    assert_eq!(found, expected, "{added_at} {other}");
                }
            }
        }
    }

    async fn dates_and_numbers_have_limits(test: TestDatabase) {
        let test = Test::new(test).await;
        let date = day(2020, Month::February, 3);
        // One hour before midnight in UTC, and so already February in Berlin.
        let added_at = 1_580_511_600_000_000 + HOUR / 2;
        let new = NewDocument { created: date, added_at, archive_serial_number: Some(7), ..Default::default() };
        let one = new.insert(&test.database).await;
        // On July 31 in both.
        let new = NewDocument { created: day(2019, Month::December, 31), added_at: 1_596_153_600_000_000, ..Default::default() };
        let two = new.insert(&test.database).await;

        let next = date.next_day().unwrap();
        // Berlin: +2 hours from the last Sunday in March 2020 on, +1 before it.
        let berlin = || vec![(1_585_443_600_000_000, 7200), (1_572_138_000_000_000, 3600), (0, 7200)];
        let import = |part, value, offsets| Document::at_part(TimeOf::Import, part, value, offsets);
        for (filter, expected) in [
            (Document::created(date..=date), vec![one]),
            (Document::created(next..), vec![]),
            (Document::created(..date), vec![two]),
            (Document::created_in(DatePart::Month, 2), vec![one]),
            (Document::created_in(DatePart::Day, 31), vec![two]),
            (Document::created_in(DatePart::Day, 0), vec![]),
            (Document::with_serial_number(7..=7), vec![one]),
            (Document::with_serial_number(8..), vec![]),
            (Document::has_serial_number(true), vec![one]),
            (Document::has_serial_number(false), vec![two]),
            (Document::at(TimeOf::Import, added_at..=added_at), vec![one]),
            (Document::at(TimeOf::Import, added_at + 1..), vec![two]),
            (Document::at(TimeOf::LastChange, ..added_at), vec![]),
            (import(DatePart::Month, 2, berlin()), vec![one]),
            (import(DatePart::Day, 1, berlin()), vec![one]),
            (import(DatePart::Month, 1, vec![(0, 0)]), vec![one]),
            (import(DatePart::Day, 31, vec![]), vec![one, two]),
            (import(DatePart::Day, 31, berlin()), vec![two]),
            (import(DatePart::Day, 30, vec![(0, -3600)]), vec![two]),
        ] {
            assert_eq!(found(&test, filter).await, expected);
        }
    }

    async fn custom_fields_are_found_by_name_value_and_choice(test: TestDatabase) {
        let test = Test::new(test).await;
        let one = NewDocument::default().insert(&test.database).await;
        let two = NewDocument::default().insert(&test.database).await;
        let choices = r#"{"select_options": [{"id": "x1", "label": "Zulu"}, {"id": "x2", "label": "Älpha"}]}"#;
        for (id, name, data_type, extra, column, value) in [
            (1, "Text", "string", None, "text_value", "Hello Wörld".into()),
            (2, "Choice", "select", Some(choices), "text_value", "x2".into()),
            (3, "Whole", "integer", None, "number_value", 4577.0.into()),
            (4, "Decimal", "float", None, "number_value", 1.25.into()),
            (5, "When", "date", None, "date_value", day(2024, Month::March, 5).into()),
            (6, "Money", "monetary", None, "text_value", "EUR11.10".into()),
        ] {
            custom_field(&test, id, name, data_type, extra).await;
            field_value(&test, one, id, Some((column, value))).await;
        }
        // As after a takeover: the columns for the search have no amount.
        test.sql("UPDATE depaper_custom_field_values SET text_fold = LOWER(text_value) WHERE field_id <> 6").await;
        field_value(&test, two, 1, None).await;

        for (text, expected) in [
            ("WÖRLD", vec![one]),
            ("text", vec![one, two]),
            ("älp", vec![one]),
            ("zulu", vec![]),
            ("x2", vec![]),
            ("4577", vec![one]),
            ("4577.0", vec![]),
            ("1.25", vec![one]),
            ("-03-", vec![one]),
            ("eur11", vec![one]),
            ("", vec![one, two]),
            ("nothing", vec![]),
        ] {
            assert_eq!(found(&test, Document::with_field_text(text.into())).await, expected, "{text}");
        }
        let (user, _) = test.user("anna", &["view_document"]).await;
        let reader = test.actor(user).await;
        // Without the permission for custom fields, their names and labels
        // stay hidden.
        for (text, expected) in [("text", vec![]), ("älp", vec![]), ("4577", vec![one])] {
            let filter = Document::with_field_text(text.into());
            assert_eq!(list(&test, &reader, vec![filter], Vec::new()).await, expected, "{text}");
        }
        assert_eq!(found(&test, Document::with_all(Related::CustomField, vec![1, 2])).await, [one]);
        assert_eq!(found(&test, Document::with_none(Related::CustomField, vec![2])).await, [two]);
    }

    async fn a_duplicate_is_another_document_that_the_reader_can_see(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &READER).await;
        let (bert, _) = test.user("bert", &READER).await;
        let same = |owner| {
            let file = NewFile { checksum: Some("aa".into()), ..Default::default() };
            NewDocument { owner, file, ..Default::default() }
        };
        let one = same(None).insert(&test.database).await;
        let hidden = same(Some(anna)).insert(&test.database).await;
        let single = NewDocument::default().insert(&test.database).await;
        // The checksum of a version does not count.
        let version = NewFile { checksum: Some(format!("{single:064x}")), ..Default::default() };
        let versioned = NewDocument::default().insert(&test.database).await;
        version.insert_version(&test.database, versioned).await;

        let both = async |user| {
            let reader = test.actor(user).await;
            let mut both = Vec::new();
            for has in [true, false] {
                both.push(list(&test, &reader, vec![Document::has_duplicates(has)], Vec::new()).await);
            }
            both
        };
        assert_eq!(both(anna).await, [vec![one, hidden], vec![single, versioned]]);
        assert_eq!(both(bert).await, [vec![], vec![one, single, versioned]]);
        let sharing = format!(
            "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, \
             can_change, can_delete) VALUES ('document', {hidden}, {bert}, true, false, false)"
        );
        test.sql(&sharing).await;
        assert_eq!(both(bert).await, [vec![one, hidden], vec![single, versioned]]);
        // A deleted document is only in the trash of its owner.
        test.archive.move_to_trash(&test.system, hidden).await.unwrap();
        assert_eq!(both(anna).await, [vec![one], vec![single, versioned]]);
        assert_eq!(both(bert).await, [vec![], vec![one, single, versioned]]);
    }

    async fn a_shared_document_has_an_owner_and_a_grant(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &READER).await;
        let (bert, _) = test.user("bert", &READER).await;
        let mine = |owner| NewDocument { owner: Some(owner), ..Default::default() };
        let shared = mine(anna).insert(&test.database).await;
        mine(anna).insert(&test.database).await;
        mine(bert).insert(&test.database).await;
        let as_anna = test.actor(anna).await;
        let sharing = SharingInput {
            owner: None,
            grants: Some(input(&common::grants(holders(&[bert], &[]), holders(&[], &[])))),
        };
        let opened = test.archive.open::<Document>(&as_anna, shared).await.unwrap();
        opened.change(&DocumentInput::default(), &sharing, Default::default()).await.unwrap();
        assert_eq!(found(&test, Document::shared_by(anna)).await, [shared]);
        assert_eq!(found(&test, Document::shared_by(bert)).await, [0; 0]);
    }

    async fn missing_values_are_always_last(test: TestDatabase) {
        let test = Test::new(test).await;
        let zeta = test.create::<Correspondent>(named("zeta")).await.object.label.id;
        let bank = test.create::<Correspondent>(named("Äbank")).await.object.label.id;
        let paper = test.create::<DocumentType>(named("Paper")).await.object.label.id;
        let place = storage_path(&test, 1, "Place").await;
        let new = NewDocument { archive_serial_number: Some(5), correspondent: Some(zeta), ..NewDocument::titled("b") };
        let one = new.insert(&test.database).await;
        let file = NewFile { page_count: None, ..Default::default() };
        let two = NewDocument { file, ..NewDocument::titled("Ä") }.insert(&test.database).await;
        let file = NewFile { page_count: Some(9), ..Default::default() };
        let new = NewDocument {
            archive_serial_number: Some(3),
            correspondent: Some(bank),
            document_type: Some(paper),
            storage_path: Some(place),
            file,
            ..NewDocument::titled("c")
        };
        let three = new.insert(&test.database).await;
        let mut connection = test.database.connection().await.unwrap();
        for (id, document, file) in [(1, two, None), (2, two, None), (3, one, None), (4, three, Some(three))] {
            let values = [
                ("id", id.into()),
                ("document_id", document.into()),
                ("file_id", file.into()),
                ("created_at", 0.into()),
                ("format", "plain".into()),
                ("content", "note".into()),
            ];
            insert(&mut connection, "depaper_notes", values).await;
        }
        drop(connection);

        for (order, up, down) in [
            (Document::BY_ID, [one, two, three], [three, two, one]),
            (Document::BY_TITLE, [two, one, three], [three, one, two]),
            (Document::BY_SERIAL_NUMBER, [three, one, two], [one, three, two]),
            (Document::BY_CORRESPONDENT, [three, one, two], [one, three, two]),
            (Document::BY_DOCUMENT_TYPE, [three, one, two], [three, one, two]),
            (Document::BY_STORAGE_PATH, [three, one, two], [three, one, two]),
            (Document::BY_PAGE_COUNT, [one, three, two], [three, one, two]),
            (Document::BY_NOTE_COUNT, [three, one, two], [two, one, three]),
            (Document::BY_OWNER, [one, two, three], [one, two, three]),
        ] {
            assert_eq!(sorted(&test, &test.system, order).await, up);
            assert_eq!(sorted(&test, &test.system, order.descending()).await, down);
        }
        let order = vec![Document::BY_DOCUMENT_TYPE, Document::BY_ID.descending()];
        assert_eq!(list(&test, &test.system, Vec::new(), order).await, [three, two, one]);

        // The order must not tell how many notes there are.
        let (user, _) = test.user("anna", &["view_document"]).await;
        let reader = test.actor(user).await;
        for order in [Document::BY_NOTE_COUNT.descending(), Document::BY_CORRESPONDENT] {
            assert_eq!(sorted(&test, &reader, order).await, [one, two, three]);
        }
    }

    async fn a_hidden_name_has_no_effect(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &READER).await;
        let (bert, _) = test.user("bert", &READER).await;
        let hidden = |name: &str| (named(name), owned_by(Some(anna)));
        let (label, owner) = hidden("Secret bank");
        let bank = test.archive.create::<Correspondent>(&test.system, label, owner).await;
        let bank = bank.unwrap().shown().unwrap().object.label.id;
        let (label, owner) = hidden("Secret inbox");
        let label = TagInput { label, is_inbox_tag: Some(true), ..Default::default() };
        let tag = test.archive.create::<Tag>(&test.system, label, owner).await;
        let tag = tag.unwrap().shown().unwrap().object.label.id;
        let one = NewDocument { correspondent: Some(bank), tags: vec![tag], ..NewDocument::titled("one") };
        let one = one.insert(&test.database).await;
        let two = NewDocument::titled("two").insert(&test.database).await;

        let secret = || contains("secret");
        for (filter, for_anna, for_bert) in [
            (Document::with_name_of(Related::Correspondent, secret()), vec![one], vec![]),
            (Document::with_name_of(Related::Tag, secret()), vec![one], vec![]),
            (Document::with_words("secret").unwrap(), vec![one], vec![]),
            (Document::is_in_inbox(true), vec![one], vec![]),
            (Document::is_in_inbox(false), vec![two], vec![one, two]),
            // The documents show the IDs.
            (Document::with_any(Related::Tag, vec![tag]), vec![one], vec![one]),
            (Document::has(Related::Correspondent, false), vec![two], vec![two]),
        ] {
            for (user, expected) in [(anna, for_anna), (bert, for_bert)] {
                let reader = test.actor(user).await;
                assert_eq!(list(&test, &reader, vec![filter.clone()], Vec::new()).await, expected);
            }
        }
        let order = Document::BY_CORRESPONDENT;
        assert_eq!(sorted(&test, &test.actor(anna).await, order.descending()).await, [one, two]);
        assert_eq!(sorted(&test, &test.actor(bert).await, order).await, [one, two]);
    }

    async fn a_selection_counts_what_its_documents_have(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &READER).await;
        let (bert, _) = test.user("bert", &READER).await;
        let bank = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let shop = test.create::<Correspondent>(named("Shop")).await.object.label.id;
        let tag = test.tag("tag", None).await;
        let secret = TagInput { label: named("secret"), ..Default::default() };
        let secret = test.archive.create::<Tag>(&test.system, secret, owned_by(Some(anna))).await;
        let secret = secret.unwrap().shown().unwrap().object.label.id;
        custom_field(&test, 1, "Field", "string", None).await;
        let new = |owner| NewDocument { correspondent: Some(bank), tags: vec![tag, secret], owner, ..Default::default() };
        let one = new(None).insert(&test.database).await;
        let two = new(None).insert(&test.database).await;
        let hidden = new(Some(anna)).insert(&test.database).await;
        let trashed = new(None).insert(&test.database).await;
        test.archive.move_to_trash(&test.system, trashed).await.unwrap();
        field_value(&test, one, 1, None).await;
        let count = async |reader: &Actor, selection| {
            test.archive.count_selection(reader, &selection).await
        };

        let (as_anna, as_bert) = (test.actor(anna).await, test.actor(bert).await);
        let counts = count(&as_bert, DocumentSelection::Ids(vec![one, two])).await.unwrap();
        assert_eq!(counts.correspondents, [(bank, 2), (shop, 0)].into());
        assert_eq!(counts.tags, [(tag, 2)].into(), "bert cannot see the other tag");
        assert!(counts.document_types.is_empty());
        assert!(counts.custom_fields.is_empty(), "bert has no permission for them");
        let counts = count(&test.system, DocumentSelection::Ids(vec![one, hidden])).await.unwrap();
        assert_eq!(counts.tags, [(tag, 2), (secret, 2)].into());
        assert_eq!(counts.custom_fields, [(1, 1)].into());

        let all = |excluded: &[i64]| DocumentSelection::Matching {
            filters: vec![Document::with_any(Related::Tag, vec![tag])],
            excluded: excluded.into(),
        };
        let tags = async |reader, selection| count(reader, selection).await.unwrap().tags;
        assert_eq!(tags(&as_anna, all(&[])).await, [(tag, 3), (secret, 3)].into());
        assert_eq!(tags(&as_bert, all(&[])).await, [(tag, 2)].into());
        assert_eq!(tags(&as_bert, all(&[one, 999, hidden])).await, [(tag, 1)].into());
        assert_eq!(tags(&as_bert, DocumentSelection::Ids(vec![])).await, [(tag, 0)].into());

        for wrong in [vec![one, one], vec![999], vec![trashed], vec![hidden, 999]] {
            let result = count(&as_bert, DocumentSelection::Ids(wrong)).await;
            assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
        }
        let result = count(&as_bert, DocumentSelection::Ids(vec![one, hidden])).await;
        assert!(matches!(result, Err(Error::Forbidden(_))), "{result:?}");
        let (nobody, _) = test.user("carl", &[]).await;
        let result = count(&test.actor(nobody).await, all(&[])).await;
        assert!(matches!(result, Err(Error::Forbidden(_))), "{result:?}");
    }
}
