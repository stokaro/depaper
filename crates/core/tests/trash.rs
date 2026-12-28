//! The trash: who sees and changes what, and what is left in the database.
//! `trash_files.rs` is about the files.

mod common;
#[path = "common/files.rs"]
mod files;
#[path = "common/many.rs"]
mod many;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use common::documents::insert;
use common::{NewDocument, NewFile, Test, TestDatabase, grants, holders, input};
use depaper_core::{
    Actor, BulkInput, CustomField, CustomFieldInput, CustomValue, DataType, Date, Document,
    DocumentDetails, DocumentInput, Error, Month, Page, SharingDetails, SharingInput, Tag, Text,
    Trash, TrashOrder, TrashSelection,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use files::Files;

const USER: [&str; 4] = [
    "view_document",
    "change_document",
    "delete_document",
    "view_tag",
];
const DAY: i64 = 24 * 60 * 60 * 1_000_000;

fn whole(order: TrashOrder) -> TrashSelection {
    TrashSelection {
        order,
        page: Page::Number(1),
        page_size: 25,
        with_all_ids: true,
        sharing: SharingDetails::default(),
        details: DocumentDetails {
            text: Text::All,
            ..Default::default()
        },
    }
}

/// An archive with its trash and two users.
struct Archive {
    test: Test,
    files: Files,
    trash: Trash,
    anna: Actor,
    bert: Actor,
}

impl Archive {
    async fn new(database: TestDatabase) -> Self {
        let test = Test::new(database).await;
        let files = Files::new();
        let trash = files.trash(&test.archive);
        let (anna, _) = test.user("anna", &USER).await;
        let (bert, _) = test.user("bert", &USER).await;
        let (anna, bert) = (test.actor(anna).await, test.actor(bert).await);
        Self {
            test,
            files,
            trash,
            anna,
            bert,
        }
    }

    async fn insert(&self, document: NewDocument) -> i64 {
        document.insert(&self.test.database).await
    }

    async fn document_of(&self, owner: &Actor) -> i64 {
        let owner = owner.user_id();
        self.insert(NewDocument {
            owner,
            ..Default::default()
        })
        .await
    }

    async fn delete(&self, document: i64) {
        let system = &self.test.system;
        self.test
            .archive
            .move_to_trash(system, document)
            .await
            .unwrap();
    }

    /// Moves a version to the trash without its document.
    async fn delete_version(&self, document: i64, version: i64) {
        let Test {
            archive, system, ..
        } = &self.test;
        let newest = archive.move_version_to_trash(system, document, version);
        newest.await.unwrap();
    }

    async fn listed(&self, actor: &Actor, order: TrashOrder) -> Vec<i64> {
        let list = self.trash.list(actor, whole(order)).await.unwrap();
        let ids: Vec<_> = list.objects.iter().map(|found| found.object.id).collect();
        assert_eq!(list.count, ids.len() as u64);
        assert_eq!(list.all_ids, Some(ids.clone()));
        ids
    }

    async fn in_trash(&self) -> Vec<i64> {
        self.listed(&self.test.system, TrashOrder::FirstDeleted)
            .await
    }

    async fn get(&self, document: i64) -> Result<Document, Error> {
        let details = DocumentDetails::all();
        let (archive, system) = (&self.test.archive, &self.test.system);
        let found = archive
            .get_details(system, document, SharingDetails::GRANTS, details)
            .await;
        found.map(|found| found.object)
    }

    async fn count(&self, rows: &str) -> i64 {
        let rows = Expr::cust(format!("(SELECT COUNT(*) FROM {rows})"));
        let rows = Query::select().expr(rows).take();
        let mut connection = self.test.database.connection().await.unwrap();
        connection.fetch_one::<(i64,)>(&rows).await.unwrap().0
    }

    /// A request that empties the trash waits ten seconds for the files. On a busy computer
    /// they need longer, and then the notes about them go a little later.
    async fn has_no_notes(&self) {
        let start = Instant::now();
        while self.count("depaper_unfinished_removals").await > 0 {
            assert!(start.elapsed() < Duration::from_secs(60), "a note stays");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn add(&self, table: &'static str, values: Vec<(&'static str, Expr)>) {
        let mut connection = self.test.database.connection().await.unwrap();
        insert(&mut connection, table, values).await;
    }

    async fn add_note(&self, document: i64, content: &str) {
        let values = vec![
            ("document_id", document.into()),
            ("created_at", 1.into()),
            ("format", "plain".into()),
            ("content", content.into()),
        ];
        self.add("depaper_notes", values).await;
    }

    async fn add_share_link(&self, document: i64, version: Option<i64>, slug: &str) {
        let values = vec![
            ("document_id", document.into()),
            ("file_id", version.into()),
            ("slug", slug.into()),
            ("file_version", "archive".into()),
            ("created_at", 1.into()),
        ];
        self.add("depaper_share_links", values).await;
    }

    async fn link_field(&self) -> i64 {
        let field = CustomFieldInput {
            name: Some("Links".into()),
            data_type: Some(DataType::DocumentLink),
            ..Default::default()
        };
        self.test.create::<CustomField>(field).await.object.id
    }

    async fn link(&self, document: i64, field: i64, linked: Vec<i64>) {
        let input = DocumentInput {
            custom_fields: Some(vec![(field, linked.into())]),
            ..Default::default()
        };
        let (archive, system) = (&self.test.archive, &self.test.system);
        let document = archive.open::<Document>(system, document).await.unwrap();
        let sharing = SharingInput::default();
        let changed = document.change(&input, &sharing, Default::default());
        changed.await.unwrap();
    }
}

fn now() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    i64::try_from(now.unwrap().as_micros()).unwrap()
}

/// The field with the problem.
fn wrong<T: std::fmt::Debug>(result: Result<T, Error>) -> Vec<&'static str> {
    let Err(Error::Invalid(problems)) = result else {
        panic!("this is not a wrong input: {result:?}");
    };
    problems.into_iter().map(|problem| problem.field).collect()
}

on_every_system! {
    async fn a_restored_document_is_the_same_as_before(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let test = &archive.test;
        let tag = test.tag("Tax", None).await;
        let document = archive.insert(NewDocument {
            tags: vec![tag],
            archive_serial_number: Some(5),
            ..NewDocument::titled("Rent")
        }).await;
        for text in ["second", "third"] {
            let file = NewFile { text: text.into(), ..Default::default() };
            file.insert_version(&test.database, document).await;
        }
        archive.add_note(document, "Paid").await;
        archive.add_share_link(document, None, "abc").await;
        let before = archive.get(document).await.unwrap();
        assert_eq!((before.versions.len(), before.notes.len()), (3, 1));
        let tagged = async || {
            let tag = test.archive.get::<Tag>(&test.system, tag, false).await.unwrap();
            tag.object.document_count
        };
        archive.delete(document).await;
        assert_eq!(tagged().await, 0);
        assert_eq!(archive.in_trash().await, [document]);
        test.search_updates().await;

        archive.trash.restore(&test.system, &[document]).await.unwrap();
        assert_eq!(archive.get(document).await.unwrap(), before);
        assert_eq!(archive.count("depaper_share_links").await, 1);
        assert_eq!(tagged().await, 1);
        assert_eq!(test.search_updates().await, [document]);
        assert!(archive.in_trash().await.is_empty());
    }

    async fn a_version_deleted_alone_stays_in_the_trash_until_somebody_restores_it(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let (test, system) = (&archive.test, &archive.test.system);
        let document = archive.insert(NewDocument {
            tags: vec![test.tag("Tax", None).await],
            ..NewDocument::titled("Rent")
        }).await;
        let version = async |text: &str| {
            let file = NewFile {
                text: text.into(),
                page_count: Some(7),
                original_name: Some(format!("{text}.pdf")),
                ..Default::default()
            };
            file.insert_version(&test.database, document).await
        };
        let (second, third) = (version("second").await, version("third").await);
        archive.delete_version(document, third).await;

        let list = archive.trash.list(system, whole(TrashOrder::Created)).await.unwrap();
        let entry = &list.objects[0].object;
        let deleted = entry.deleted_version.as_ref().unwrap();
        assert_eq!((list.count, entry.id, deleted.document_id), (1, third, document));
        assert_eq!((&*entry.title, &*entry.content), ("Rent", "third"));
        assert_eq!(entry.page_count, Some(7));
        assert_eq!(deleted.original_name.as_deref(), Some("third.pdf"));
        assert_eq!(entry.added_at, deleted.added_at);
        assert!(entry.tags.is_empty());
        let versions: Vec<_> = entry.versions.iter().map(|version| version.id).collect();
        assert_eq!(versions, [second, document]);

        // The version is no entry while its document is there too.
        archive.delete(document).await;
        assert_eq!(archive.in_trash().await, [document]);
        assert_eq!(wrong(archive.trash.restore(system, &[third]).await), ["documents"]);
        let both = [document, third];
        assert_eq!(wrong(archive.trash.empty(system, Some(&both)).await), ["documents"]);

        archive.trash.restore(system, &[document]).await.unwrap();
        assert_eq!(archive.get(document).await.unwrap().current_file_id, second);
        assert_eq!(archive.in_trash().await, [third]);
        test.search_updates().await;
        archive.trash.restore(system, &[third]).await.unwrap();
        let found = archive.get(document).await.unwrap();
        assert_eq!((found.current_file_id, &*found.content), (third, "third"));
        assert_eq!(found.versions.len(), 3);
        assert_eq!(test.search_updates().await, [document]);
    }

    async fn an_older_version_comes_back_behind_the_newest_one(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let database = &archive.test.database;
        let document = archive.insert(NewDocument::default()).await;
        let second = NewFile::default().insert_version(database, document).await;
        let third = NewFile::default().insert_version(database, document).await;
        archive.delete_version(document, second).await;
        archive.trash.restore(&archive.test.system, &[second]).await.unwrap();
        assert_eq!(archive.get(document).await.unwrap().current_file_id, third);
    }

    async fn everybody_has_an_own_trash(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let Archive { test, trash, anna, bert, .. } = &archive;
        let of_anna = archive.document_of(anna).await;
        let of_bert = archive.document_of(bert).await;
        let of_nobody = archive.insert(NewDocument::default()).await;
        // Bert may change and delete it, but it is not his.
        let share = grants(holders(&[], &[]), holders(&[bert.user_id().unwrap()], &[]));
        let share = SharingInput { owner: None, grants: Some(input(&share)) };
        let opened = test.archive.open::<Document>(&test.system, of_anna).await.unwrap();
        opened.change(&DocumentInput::default(), &share, Default::default()).await.unwrap();
        for document in [of_anna, of_bert, of_nobody] {
            archive.delete(document).await;
        }
        let first = TrashOrder::FirstDeleted;
        assert_eq!(archive.listed(anna, first).await, [of_anna, of_nobody]);
        assert_eq!(archive.listed(bert, first).await, [of_bert, of_nobody]);
        assert_eq!(archive.in_trash().await, [of_anna, of_bert, of_nobody]);

        for documents in [&[of_anna][..], &[of_bert, of_anna]] {
            let restored = trash.restore(bert, documents).await;
            assert!(matches!(restored, Err(Error::Forbidden(_))), "{restored:?}");
            let emptied = trash.empty(bert, Some(documents)).await;
            assert!(matches!(emptied, Err(Error::Forbidden(_))), "{emptied:?}");
        }
        assert_eq!(archive.in_trash().await.len(), 3);

        assert_eq!(trash.empty(anna, Some(&[])).await.unwrap(), Vec::<i64>::new());
        assert_eq!(trash.empty(anna, None).await.unwrap(), [of_anna, of_nobody]);
        assert_eq!(archive.in_trash().await, [of_bert]);
    }

    async fn the_trash_needs_the_global_rights(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let (viewer, _) = archive.test.user("viewer", &["view_document"]).await;
        let (nobody, _) = archive.test.user("nobody", &["view_tag"]).await;
        let viewer = archive.test.actor(viewer).await;
        let nobody = archive.test.actor(nobody).await;
        let document = archive.insert(NewDocument::default()).await;
        archive.delete(document).await;
        assert_eq!(archive.listed(&viewer, TrashOrder::Created).await, [document]);
        let list = archive.trash.list(&nobody, whole(TrashOrder::Created)).await;
        assert!(matches!(list.map(|list| list.count), Err(Error::Forbidden(_))));
        for actor in [&viewer, &nobody] {
            let restored = archive.trash.restore(actor, &[document]).await;
            assert!(matches!(restored, Err(Error::Forbidden(_))));
            let emptied = archive.trash.empty(actor, None).await;
            assert!(matches!(emptied, Err(Error::Forbidden(_))));
        }
        assert_eq!(archive.in_trash().await, [document]);
    }

    async fn one_wrong_number_stops_everything(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let system = &archive.test.system;
        let deleted = archive.insert(NewDocument::default()).await;
        let there = archive.insert(NewDocument::default()).await;
        archive.delete(deleted).await;
        for documents in [&[deleted, there][..], &[deleted, 999], &[there], &[deleted, deleted]] {
            assert_eq!(wrong(archive.trash.restore(system, documents).await), ["documents"]);
            let emptied = archive.trash.empty(system, Some(documents)).await;
            assert_eq!(wrong(emptied), ["documents"]);
        }
        assert_eq!(archive.in_trash().await, [deleted]);
        assert!(archive.get(there).await.is_ok());
    }

    async fn the_list_has_an_order_and_pages(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let system = &archive.test.system;
        let day = |day| Date::from_calendar_date(2024, Month::May, day).unwrap();
        let mut documents = Vec::new();
        for created in [2, 3, 2] {
            let document = NewDocument { created: day(created), ..Default::default() };
            documents.push(archive.insert(document).await);
        }
        let [a, b, c] = documents[..] else { unreachable!() };
        for document in [b, a, c] {
            archive.delete(document).await;
        }
        assert_eq!(archive.listed(system, TrashOrder::LastDeleted).await, [c, a, b]);
        assert_eq!(archive.listed(system, TrashOrder::FirstDeleted).await, [b, a, c]);
        assert_eq!(archive.listed(system, TrashOrder::Created).await, [b, c, a]);

        let page = |number| TrashSelection {
            page: Page::Number(number),
            page_size: 2,
            ..whole(TrashOrder::Created)
        };
        let second = archive.trash.list(system, page(2)).await.unwrap();
        let ids: Vec<_> = second.objects.iter().map(|found| found.object.id).collect();
        assert_eq!((second.count, second.last_page, ids), (3, 2, vec![a]));
        let third = archive.trash.list(system, page(3)).await;
        assert!(matches!(third.map(|list| list.count), Err(Error::NotFound)));
    }

    async fn nothing_of_a_removed_document_is_left(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let test = &archive.test;
        let word = "Zanzibar";
        let document = archive.insert(NewDocument {
            owner: archive.anna.user_id(),
            tags: vec![test.tag("Tax", None).await],
            archive_serial_number: Some(5),
            file: NewFile { text: word.into(), ..Default::default() },
            ..NewDocument::titled(word)
        }).await;
        let other = archive.insert(NewDocument::titled("Other")).await;
        let file = NewFile { text: word.into(), label: Some(word.into()), ..Default::default() };
        let second = file.insert_version(&test.database, document).await;
        let third = file.insert_version(&test.database, document).await;
        archive.delete_version(document, third).await;
        archive.add_note(document, word).await;
        archive.add_share_link(document, None, word).await;
        archive.add_share_link(document, Some(second), "of-the-version").await;
        let text = CustomFieldInput {
            name: Some("Text".into()),
            data_type: Some(DataType::String),
            ..Default::default()
        };
        let text = test.create::<CustomField>(text).await.object.id;
        let bert = archive.bert.user_id().unwrap();
        let share = grants(holders(&[bert], &[]), holders(&[], &[]));
        let share = SharingInput { owner: None, grants: Some(input(&share)) };
        let change = DocumentInput {
            title: Some(format!("{word} again")),
            custom_fields: Some(vec![(text, word.into())]),
            ..Default::default()
        };
        let opened = test.archive.open::<Document>(&test.system, document).await.unwrap();
        opened.change(&change, &share, Default::default()).await.unwrap();
        for id in [second, third] {
            archive.add("depaper_history_entries", vec![
                ("object_kind", "document".into()),
                ("object_id", id.into()),
                ("document_id", document.into()),
                ("action", "create".into()),
                ("recorded_at", 1.into()),
                ("changes", format!("{{\"title\": \"{word}\"}}").into()),
            ]).await;
        }
        assert_ne!(archive.count("depaper_object_user_grants").await, 0);
        for id in [document, other, second, third] {
            archive.files.give(&test.database, id, &format!("{word}/{id}.pdf")).await;
        }

        archive.delete(document).await;
        test.search_updates().await;
        let emptied = archive.trash.empty(&archive.anna, Some(&[document])).await;
        assert_eq!(emptied.unwrap(), [document]);
        archive.has_no_notes().await;
        assert!(archive.in_trash().await.is_empty());
        assert_eq!(test.search_updates().await, [document, second, third]);
        for table in [
            "depaper_custom_field_values",
            "depaper_document_tags",
            "depaper_history_entries",
            "depaper_notes",
            "depaper_object_user_grants",
            "depaper_share_links",
            "depaper_unfinished_moves",
        ] {
            assert_eq!(archive.count(table).await, 0, "{table}");
        }
        for table in ["depaper_documents", "depaper_document_files", "depaper_document_texts"] {
            assert_eq!(archive.count(table).await, 1, "{table}");
        }
        assert_eq!(archive.get(other).await.unwrap().title, "Other");

        // The number is free again.
        let input = DocumentInput {
            archive_serial_number: Some(Some(5)),
            ..Default::default()
        };
        let opened = test.archive.open::<Document>(&test.system, other).await.unwrap();
        opened.change(&input, &SharingInput::default(), Default::default()).await.unwrap();
    }

    async fn a_version_alone_goes_without_its_document(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let test = &archive.test;
        let document = archive.insert(NewDocument::titled("Rent")).await;
        let second = NewFile::default().insert_version(&test.database, document).await;
        archive.add_share_link(document, Some(second), "of-the-version").await;
        archive.add_share_link(document, None, "of-the-document").await;
        archive.delete_version(document, second).await;
        assert_eq!(archive.trash.empty(&archive.anna, None).await.unwrap(), [second]);
        let found = archive.get(document).await.unwrap();
        assert_eq!((found.current_file_id, found.versions.len()), (document, 1));
        assert_eq!(archive.count("depaper_document_files").await, 1);
        assert_eq!(archive.count("depaper_share_links").await, 1);
    }

    async fn other_documents_lose_their_links(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let test = &archive.test;
        let field = archive.link_field().await;
        let mut documents = Vec::new();
        for _ in 0..4 {
            documents.push(archive.insert(NewDocument::default()).await);
        }
        let [one, two, three, four] = documents[..] else { unreachable!() };
        archive.link(one, field, vec![two, three]).await;
        // An old installation can have a link with one end only.
        test.sql(&format!(
            "INSERT INTO depaper_document_links (document_id, field_id, linked_document_id, \
             position) VALUES ({four}, {field}, {two}, 0)"
        )).await;
        archive.delete(two).await;
        test.search_updates().await;
        let before = archive.get(one).await.unwrap();
        archive.trash.empty(&test.system, None).await.unwrap();
        let after = archive.get(one).await.unwrap();
        assert_eq!(after.custom_fields[0].value, Some(CustomValue::Documents(vec![three])));
        assert!(after.modified_at > before.modified_at);
        assert_eq!(archive.count("depaper_document_links").await, 2);
        assert_eq!(test.search_updates().await, [one, two, four]);
        let history = test.history(one).await;
        assert_eq!(history.last().unwrap().action, "update");
    }

    async fn permanent_removal_retires_each_affected_snapshot(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let gone = archive.insert(NewDocument::default()).await;
        let there = archive.insert(NewDocument::default()).await;
        let with_version = archive.insert(NewDocument::default()).await;
        let version = NewFile::default().insert_version(&archive.test.database, with_version).await;
        // The third one can have the version that goes. So can the last one, because joining
        // documents writes the newest version into its row, and leaves the ZIP file as it is.
        for (id, document, file) in [
            (1, gone, None),
            (2, there, None),
            (3, with_version, None),
            (4, with_version, Some(version)),
            (5, with_version, Some(with_version)),
        ] {
            archive.add("depaper_share_link_bundles", vec![
                ("id", id.into()),
                ("slug", format!("bundle {id}").into()),
                ("file_version", "archive".into()),
                ("created_at", 1.into()),
                ("status", "ready".into()),
                ("built_at", 1.into()),
                ("file_path", format!("{id}.zip").into()),
                ("file_checksum", "checked".into()),
                ("packing", 1_i64.into()),
            ]).await;
            archive.add("depaper_share_link_bundle_documents", vec![
                ("bundle_id", id.into()),
                ("position", 0.into()),
                ("document_id", document.into()),
                ("file_id", file.into()),
            ]).await;
        }
        archive.delete(gone).await;
        archive.delete_version(with_version, version).await;
        assert_eq!(archive.count("depaper_share_link_bundles WHERE status = 'ready'").await, 5);
        assert_eq!(archive.count("depaper_tasks WHERE kind = 'build_share_link'").await, 0);
        archive.trash.empty(&archive.test.system, None).await.unwrap();
        for (status, ids) in [("ready", "2"), ("pending", "1, 3, 4, 5")] {
            let rows = format!("depaper_share_link_bundles WHERE status = '{status}'");
            let these = format!("{rows} AND id IN ({ids})");
            assert_eq!(archive.count(&rows).await, archive.count(&these).await);
        }
        let without_file = "depaper_share_link_bundles WHERE file_path IS NULL AND packing = 2";
        assert_eq!(archive.count(without_file).await, 4);
        assert_eq!(archive.count("depaper_tasks WHERE kind = 'build_share_link'").await, 4);
        // The media folder of this test has no original, as if it were not mounted. So
        // nobody knows whether the ZIP files are gone.
        assert_eq!(archive.count("depaper_unfinished_bundle_files").await, 4);
    }

    async fn old_entries_go_by_themselves(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let test = &archive.test;
        let old = archive.document_of(&archive.anna).await;
        let new = archive.document_of(&archive.anna).await;
        let main = archive.document_of(&archive.bert).await;
        let version = NewFile::default().insert_version(&test.database, main).await;
        for document in [old, new] {
            archive.delete(document).await;
        }
        archive.delete_version(main, version).await;
        assert_eq!(archive.trash.empty_old(1).await.unwrap(), 0);
        let two_days_ago = now() - 2 * DAY;
        for (table, id) in [("depaper_documents", old), ("depaper_document_files", version)] {
            test.sql(&format!("UPDATE {table} SET deleted_at = {two_days_ago} WHERE id = {id}")).await;
        }
        assert_eq!(archive.trash.empty_old(3).await.unwrap(), 0);
        assert_eq!(archive.trash.count_old(3, now()).await.unwrap(), 0);
        assert_eq!(archive.trash.count_old(1, now()).await.unwrap(), 2);
        // Tomorrow, the third one is old too.
        assert_eq!(archive.trash.count_old(1, now() + DAY).await.unwrap(), 3);
        assert_eq!(archive.trash.empty_old(1).await.unwrap(), 2);
        assert_eq!(archive.in_trash().await, [new]);
        assert!(archive.get(main).await.is_ok());
    }

    /// A small computer has no battery for its clock, and somebody deletes a
    /// document before the time comes from the network.
    async fn a_wrong_clock_makes_no_entry_old(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let test = &archive.test;
        let document = archive.document_of(&archive.anna).await;
        let main = archive.document_of(&archive.bert).await;
        let version = NewFile::default().insert_version(&test.database, main).await;
        archive.delete(document).await;
        archive.delete_version(main, version).await;
        let deleted_at = async |table: &str, id: i64| {
            let find = Query::select()
                .column("deleted_at")
                .from(table.to_owned())
                .and_where(Expr::col("id").eq(id))
                .take();
            let mut connection = test.database.connection().await.unwrap();
            let (time,): (i64,) = connection.fetch_one(&find).await.unwrap();
            time
        };
        // This one came while the clock was wrong, too.
        let both = archive.document_of(&archive.anna).await;
        archive.delete(both).await;
        let in_1972 = 2 * 365 * DAY;
        test.sql(&format!("UPDATE depaper_documents SET added_at = {in_1972} WHERE id = {both}")).await;
        let entries = [
            ("depaper_documents", document),
            ("depaper_document_files", version),
            ("depaper_documents", both),
        ];
        // The clock was only behind by some years for the first one.
        for ((table, id), deleted_at) in entries.into_iter().zip([1_650_000_000_000_000, 5, in_1972 + 5]) {
            test.sql(&format!("UPDATE {table} SET deleted_at = {deleted_at} WHERE id = {id}")).await;
        }
        let start = now();
        assert_eq!(archive.trash.count_old(1, start).await.unwrap(), 0);
        assert_eq!(archive.trash.empty_old(1).await.unwrap(), 0);
        for (table, id) in entries {
            assert!(deleted_at(table, id).await >= start);
            // The days count from now on.
            let two_days_ago = now() - 2 * DAY;
            test.sql(&format!("UPDATE {table} SET deleted_at = {two_days_ago} WHERE id = {id}")).await;
        }
        // Here, the time of the import is the wrong one.
        let tomorrow = now() + DAY;
        test.sql(&format!("UPDATE depaper_documents SET added_at = {tomorrow} WHERE id = {document}")).await;
        assert_eq!(archive.trash.empty_old(1).await.unwrap(), 3);
    }

    /// Restoring wins or emptying wins, and nothing is between the two.
    async fn requests_at_the_same_moment_do_not_mix(test: TestDatabase) {
        let archive = Archive::new(test).await;
        let system = &archive.test.system;
        let field = archive.link_field().await;
        for round in 0..6 {
            let mut documents = Vec::new();
            for _ in 0..6 {
                let document = archive.insert(NewDocument::default()).await;
                archive.files.give(&archive.test.database, document, &format!("{document}/a.pdf")).await;
                documents.push(document);
            }
            archive.link(documents[0], field, documents[1..].to_vec()).await;
            for document in &documents {
                archive.delete(*document).await;
            }
            let (some, others) = documents.split_at(3);
            let mixed = [others, some].concat();
            // Another server has its own trash.
            let other_server = archive.files.trash(&archive.test.archive);
            let (restored, emptied, all, old) = tokio::join!(
                archive.trash.restore(system, some),
                archive.trash.empty(system, Some(&mixed)),
                other_server.empty(system, None),
                archive.trash.empty_old(if round % 2 == 0 { 0 } else { 1 }),
            );
            for result in [restored.map(drop), emptied.map(drop)] {
                assert!(matches!(result, Ok(()) | Err(Error::Invalid(_))), "{result:?}");
            }
            all.unwrap();
            old.unwrap();
            archive.trash.finish().await;
            assert!(archive.in_trash().await.is_empty(), "round {round}");
            let stored: BTreeSet<_> = archive.files.stored().into_iter().collect();
            for document in documents {
                let original = format!("originals/{document}/a.pdf");
                let is_there = archive.get(document).await.is_ok();
                assert_eq!(stored.contains(&original), is_there, "round {round}, {document}");
            }
        }
    }
}

#[tokio::test]
async fn no_text_of_a_removed_document_is_in_the_database_file() {
    let raw = TestDatabase::create(depaper_database::System::Sqlite).await;
    let depaper_database::DatabaseSettings::Sqlite { file, .. } = raw.settings.clone() else {
        unreachable!();
    };
    let archive = Archive::new(raw).await;
    let word = "Zanzibarwort";
    let document = NewDocument {
        file: NewFile {
            text: format!("{word} ").repeat(5000),
            ..Default::default()
        },
        ..NewDocument::titled(word)
    };
    let document = archive.insert(document).await;
    archive.add_note(document, word).await;
    archive.delete(document).await;
    let has_word = async || {
        archive.test.sql("PRAGMA wal_checkpoint(TRUNCATE)").await;
        let content = std::fs::read(&file).unwrap();
        let mut windows = content.windows(word.len());
        windows.any(|part| part == word.as_bytes())
    };
    assert!(has_word().await);
    archive
        .trash
        .empty(&archive.test.system, None)
        .await
        .unwrap();
    assert!(!has_word().await);
}

/// Changes an own document in every way.
async fn change_in_all_ways(archive: &Archive, [first, second]: [i64; 2], tag: i64, field: i64) {
    let test = &archive.test;
    let version = NewFile::default();
    let version = version.insert_version(&test.database, first).await;
    let administrator = many::administrator(test).await;
    let steps = async {
        println!("change");
        let change = DocumentInput {
            title: Some("new".into()),
            tags: Some(vec![tag]),
            custom_fields: Some(vec![(field, "new".into())]),
            ..Default::default()
        };
        let opened = test.archive.open::<Document>(&test.system, first).await;
        let sharing = SharingInput::default();
        let changed = opened
            .unwrap()
            .change(&change, &sharing, Default::default());
        changed.await.unwrap();
        println!("bulk");
        let bulk = BulkInput {
            add_custom_fields: vec![(field, Some("bulk".into()))],
            ..Default::default()
        };
        let both = [second, first];
        let changed = many::change_documents(test, &administrator, &both, &bulk).await;
        changed.unwrap().unwrap();
        println!("version");
        archive.delete_version(first, version).await;
        println!("trash");
        archive.delete(second).await;
        println!("restore");
        let both = [second, version];
        archive.trash.restore(&test.system, &both).await.unwrap();
        println!("empty");
        archive.delete(second).await;
        let removed = archive.trash.empty(&test.system, Some(&[second])).await;
        assert_eq!(removed.unwrap(), [second]);
        println!("tag");
        test.archive.delete::<Tag>(&test.system, tag).await.unwrap();
        println!("field");
        let deleted = test.archive.delete::<CustomField>(&test.system, field);
        deleted.await.unwrap();
    };
    let steps = tokio::time::timeout(Duration::from_secs(20), steps).await;
    steps.expect("a change waits for a row that is not its own");
}

/// In a small archive, MariaDB prefers to read a whole table, also to find one
/// row.
async fn a_change_waits_only_for_its_own_rows(system: System) {
    let archive = Archive::new(TestDatabase::create(system).await).await;
    let test = &archive.test;
    let mut documents = Vec::new();
    for _ in 0..4 {
        let document = archive.insert(NewDocument::default()).await;
        let name = format!("{document}.pdf");
        archive.files.give(&test.database, document, &name).await;
        documents.push(document);
    }
    let [own, also_own, other, _] = documents[..] else {
        unreachable!()
    };
    let (tag, other_tag) = (test.tag("own", None).await, test.tag("other", None).await);
    let mut fields = Vec::new();
    for name in ["own", "other"] {
        let field = CustomFieldInput {
            name: Some(name.into()),
            data_type: Some(DataType::String),
            ..Default::default()
        };
        fields.push(test.create::<CustomField>(field).await.object.id);
    }
    let change = DocumentInput {
        tags: Some(vec![other_tag]),
        custom_fields: Some(vec![(fields[1], "other".into())]),
        ..Default::default()
    };
    let opened = test.archive.open::<Document>(&test.system, other).await;
    let sharing = SharingInput::default();
    let changed = opened
        .unwrap()
        .change(&change, &sharing, Default::default());
    changed.await.unwrap();

    // Another server hangs in a change of the other document.
    let mut silent = test.database.begin().await.unwrap();
    for (table, column, value, id) in [
        ("depaper_documents", "title", "x", "id"),
        (
            "depaper_document_files",
            "version_label",
            "x",
            "document_id",
        ),
        ("depaper_document_texts", "content", "x", "file_id"),
        (
            "depaper_custom_field_values",
            "text_value",
            "x",
            "document_id",
        ),
    ] {
        let update = Query::update()
            .table(Alias::new(table))
            .value(Alias::new(column), value)
            .and_where(Expr::col(Alias::new(id)).eq(other))
            .take();
        assert_eq!(silent.execute(&update).await.unwrap(), 1, "{table}");
    }
    let update = Query::update()
        .table(Alias::new("depaper_custom_fields"))
        .value(Alias::new("name"), "x")
        .and_where(Expr::col(Alias::new("id")).eq(fields[1]))
        .take();
    assert_eq!(silent.execute(&update).await.unwrap(), 1);
    change_in_all_ways(&archive, [own, also_own], tag, fields[0]).await;
    drop(silent);
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_change_waits_only_for_its_own_rows_with_postgres() {
    a_change_waits_only_for_its_own_rows(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_change_waits_only_for_its_own_rows_with_mariadb() {
    a_change_waits_only_for_its_own_rows(System::MariaDb).await;
}
