//! Documents that become versions of another one, see #93. The files are the
//! same as before, so these tests need none.

mod common;
#[path = "common/files.rs"]
mod files;
#[path = "common/many.rs"]
mod many;

use std::cell::Cell;

use common::documents::insert;
use common::{NewDocument, NewFile, Test, TestDatabase, everything};
use depaper_core::{
    CustomField, CustomFieldInput, CustomValue, DataType, Document, DocumentDetails, DocumentInput,
    Error, NoteInput, SharingDetails, SharingInput,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use files::Files;
use serde_json::json;

async fn get(test: &Test, id: i64) -> Document {
    let details = DocumentDetails::all();
    let found = test
        .archive
        .get_details(&test.system, id, SharingDetails::GRANTS, details);
    found.await.unwrap().object
}

/// Newest first.
fn versions(document: &Document) -> Vec<i64> {
    document.versions.iter().map(|version| version.id).collect()
}

async fn add(test: &Test, table: &'static str, values: Vec<(&'static str, Expr)>) {
    let mut connection = test.database.connection().await.unwrap();
    insert(&mut connection, table, values).await;
}

async fn change(test: &Test, id: i64, input: DocumentInput) {
    let document = test
        .archive
        .open::<Document>(&test.system, id)
        .await
        .unwrap();
    let sharing = SharingInput::default();
    let changed = document.change(&input, &sharing, Default::default());
    changed.await.unwrap();
}

/// The document and the file of each share link, with the oldest first.
async fn share_links(test: &Test) -> Vec<(i64, Option<i64>)> {
    let links = Query::select()
        .columns(["document_id", "file_id"].map(Alias::new))
        .from(Alias::new("depaper_share_links"))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.fetch_all(&links).await.unwrap()
}

fn numbered(title: &str, number: Option<i64>) -> NewDocument {
    NewDocument {
        archive_serial_number: number,
        ..NewDocument::titled(title)
    }
}

on_every_system! {
    async fn documents_become_versions(test: TestDatabase) {
        let test = &Test::new(test).await;
        let actor = &many::administrator(test).await;
        let database = &test.database;
        let tag = test.tag("Rent", None).await;
        let root = NewDocument { tags: vec![tag], ..NewDocument::titled("The contract") };
        let root = root.insert(database).await;
        let one = numbered("The first scan", Some(7)).insert(database).await;
        let two = numbered("The second scan", Some(8)).insert(database).await;
        let friend = NewDocument::titled("The letter").insert(database).await;
        let field = CustomFieldInput {
            name: Some("Links".into()),
            data_type: Some(DataType::DocumentLink),
            ..Default::default()
        };
        let field = test.create::<CustomField>(field).await.object.id;
        let links = DocumentInput {
            custom_fields: Some(vec![(field, vec![one, root].into())]),
            ..Default::default()
        };
        change(test, friend, links).await;
        for (document, words) in [(one, "Better to read"), (root, "Signed")] {
            add(test, "depaper_notes", vec![
                ("document_id", document.into()),
                ("created_at", 1.into()),
                ("format", "plain".into()),
                ("content", words.into()),
            ]).await;
        }
        for (document, slug) in [(root, "a"), (one, "b")] {
            add(test, "depaper_share_links", vec![
                ("document_id", document.into()),
                ("slug", slug.into()),
                ("file_version", "original".into()),
                ("created_at", 1.into()),
            ]).await;
        }
        let entries = test.history(friend).await.len();
        test.search_updates().await;

        let joined = many::join_documents(test, actor, root, &[one, two], None).await;
        joined.unwrap().unwrap();

        let document = get(test, root).await;
        assert_eq!(document.title, "The contract");
        assert_eq!(document.tags, [tag]);
        assert_eq!(versions(&document), [two, one, root]);
        assert!(document.versions.iter().all(|version| version.version_label.is_none()));
        // The first number of the others. Nobody has the second one now.
        assert_eq!(document.archive_serial_number, Some(7));
        let mut notes: Vec<_> = document.notes.iter().map(|note| &*note.content).collect();
        notes.sort_unstable();
        assert_eq!(notes, ["Better to read", "Signed"]);
        // Whoever has a link gets the same file as before.
        assert_eq!(share_links(test).await, [(root, Some(root)), (root, Some(one))]);
        for id in [one, two] {
            let found = test.archive.get::<Document>(&test.system, id, false).await;
            assert!(matches!(found, Err(Error::NotFound)), "{id}");
        }
        let list = test.archive.list(&test.system, everything::<Document>()).await.unwrap();
        assert_eq!(list.count, 2);

        // The letter has no link to something that is not there.
        let letter = get(test, friend).await;
        assert_eq!(letter.custom_fields[0].value, Some(CustomValue::Documents(vec![root])));
        assert_eq!(test.history(friend).await.len(), entries + 1);
        assert_eq!(test.search_updates().await, [root, one, two, friend]);
        let history = test.history(root).await;
        let entry = history.last().unwrap();
        assert_eq!(entry.changes()["Merged As Versions"], json!(["None", [one, two]]));

        // The files go to the trash and come back with their document.
        change(test, friend, DocumentInput {
            archive_serial_number: Some(Some(8)),
            ..Default::default()
        }).await;
        test.archive.move_to_trash(&test.system, root).await.unwrap();
        let files = Files::new();
        files.trash(&test.archive).restore(&test.system, &[root]).await.unwrap();
        assert_eq!(versions(&get(test, root).await), [two, one, root]);
    }

    async fn a_link_shows_the_file_that_somebody_shared(test: TestDatabase) {
        let test = &Test::new(test).await;
        let actor = &many::administrator(test).await;
        let root = NewDocument::titled("The contract").insert(&test.database).await;
        let version = NewFile::default().insert_version(&test.database, root).await;
        let other = NewDocument::titled("The letter").insert(&test.database).await;
        for (document, file, slug) in [
            (root, None, "a"),
            (root, Some(root), "b"),
            (other, None, "c"),
        ] {
            add(test, "depaper_share_links", vec![
                ("document_id", document.into()),
                ("file_id", file.into()),
                ("slug", slug.into()),
                ("file_version", "original".into()),
                ("created_at", 1.into()),
            ]).await;
        }
        for bundle in [1, 2] {
            add(test, "depaper_share_link_bundles", vec![
                ("id", bundle.into()),
                ("slug", format!("bundle {bundle}").into()),
                ("file_version", "original".into()),
                ("status", if bundle == 1 { "processing" } else { "ready" }.into()),
                ("packing", if bundle == 1 { 1 } else { 0 }.into()),
                ("created_at", 1.into()),
            ]).await;
        }
        // The second one has the newest file of the contract twice.
        for (position, (bundle, document, file)) in [
            (1, root, None),
            (1, other, None),
            (2, root, None),
            (2, root, Some(version)),
        ].into_iter().enumerate() {
            add(test, "depaper_share_link_bundle_documents", vec![
                ("bundle_id", bundle.into()),
                ("position", (position as i64).into()),
                ("document_id", document.into()),
                ("file_id", file.into()),
            ]).await;
        }

        let joined = many::join_documents(test, actor, root, &[other], None).await;
        joined.unwrap().unwrap();
        assert_eq!(get(test, root).await.current_file_id, other);
        let links = [(root, Some(version)), (root, Some(root)), (root, Some(other))];
        assert_eq!(share_links(test).await, links);
        let bundled = Query::select()
            .columns(["bundle_id", "document_id", "file_id"].map(Alias::new))
            .from(Alias::new("depaper_share_link_bundle_documents"))
            .order_by(Alias::new("position"), Order::Asc)
            .take();
        let mut connection = test.database.connection().await.unwrap();
        let bundled: Vec<(i64, i64, Option<i64>)> = connection.fetch_all(&bundled).await.unwrap();
        assert_eq!(bundled, [(1, root, Some(version)), (1, root, Some(other)), (2, root, Some(version))]);
        // A running task could have read the former document IDs but not
        // their files yet. Its ZIP must never become public. A ready ZIP stays.
        let states = Query::select()
            .columns(["status", "packing"].map(Alias::new))
            .from(Alias::new("depaper_share_link_bundles"))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let states: Vec<(String, i64)> = connection.fetch_all(&states).await.unwrap();
        // The queue can already have refused the replacement because this
        // synthetic bundle has no owner. Either way, its old worker has lost.
        assert_eq!(states[0].1, 2);
        assert!(matches!(states[0].0.as_str(), "pending" | "processing" | "failed"));
        assert_eq!(states[1], ("ready".into(), 0));
    }

    async fn the_history_stays_at_its_address(test: TestDatabase) {
        let test = &Test::new(test).await;
        let actor = &many::administrator(test).await;
        let archive = &test.archive;
        let root = NewDocument::titled("The contract").insert(&test.database).await;
        let mut others = Vec::new();
        for title in ["The first scan", "The second scan"] {
            let other = NewDocument::titled(title).insert(&test.database).await;
            let title = Some(format!("{title}, turned"));
            change(test, other, DocumentInput { title, ..Default::default() }).await;
            others.push(other);
        }
        // An old installation has such entries for its custom fields.
        for document in [root, others[0]] {
            add(test, "depaper_history_entries", vec![
                ("object_kind", "custom_field_value".into()),
                ("object_id", (4711 + document).into()),
                ("document_id", document.into()),
                ("action", "create".into()),
                ("recorded_at", 1.into()),
                ("changes", format!("{{\"Page\": [\"None\", \"{document}\"]}}").into()),
            ]).await;
        }
        let history = async |file: i64| archive.history(actor, file).await.unwrap();
        let before = [history(root).await, history(others[0]).await, history(others[1]).await];
        assert_eq!(before.each_ref().map(Vec::len), [1, 2, 1]);

        let joined = many::join_documents(test, actor, root, &others, None).await;
        joined.unwrap().unwrap();
        let of_root = history(root).await;
        assert!(of_root[0].changes.contains_key("Merged As Versions"));
        assert_eq!(of_root[1..], before[0]);
        assert_eq!(history(others[0]).await, before[1]);
        assert_eq!(history(others[1]).await, before[2]);
        // Whoever may not read the history of the document may not read this one.
        let (stranger, _) = test.user("eve", &["view_document", "view_logentry"]).await;
        let stranger = &test.actor(stranger).await;
        let sharing = SharingInput { owner: Some(actor.user_id()), ..Default::default() };
        let document = archive.open::<Document>(&test.system, root).await.unwrap();
        document.change(&Default::default(), &sharing, Default::default()).await.unwrap();
        for file in [root, others[0]] {
            assert!(archive.history(stranger, file).await.is_err(), "{file}");
        }
        assert_eq!(archive.prune_history().await.unwrap().len(), 1);
        assert_eq!(history(others[0]).await, before[1]);

        archive.move_to_trash(&test.system, root).await.unwrap();
        let files = Files::new();
        files.trash(archive).empty(&test.system, Some(&[root])).await.unwrap();
        assert_eq!(test.history(root).await.len(), 0);
        assert_eq!(archive.prune_history().await.unwrap(), []);
    }

    async fn a_document_with_versions_does_not_become_one(test: TestDatabase) {
        let test = &Test::new(test).await;
        let actor = &many::administrator(test).await;
        let database = &test.database;
        let main = numbered("The contract", Some(5)).insert(database).await;
        let other = numbered("The letter", Some(6)).insert(database).await;
        let version = NewFile::default().insert_version(database, main).await;
        let refused = async || {
            match many::join_documents(test, actor, other, &[main], None).await {
                Err(Error::Invalid(_)) => {}
                result => panic!("this is not refused: {result:?}"),
            }
        };
        refused().await;
        // Nobody could restore this version later.
        let archive = &test.archive;
        archive.move_version_to_trash(&test.system, main, version).await.unwrap();
        refused().await;

        let joined = many::join_documents(test, actor, main, &[other], Some("better scan")).await;
        joined.unwrap().unwrap();
        let document = get(test, main).await;
        assert_eq!(versions(&document), [other, main]);
        assert_eq!(document.versions[0].version_label.as_deref(), Some("better scan"));
        assert_eq!(document.archive_serial_number, Some(5));
        // The version in the trash still comes back to its place.
        let files = Files::new();
        files.trash(archive).restore(&test.system, &[version]).await.unwrap();
        assert_eq!(versions(&get(test, main).await), [other, version, main]);
    }

    async fn a_note_at_the_same_moment_is_not_lost(test: TestDatabase) {
        let test = &Test::new(test).await;
        let actor = &many::administrator(test).await;
        let root = NewDocument::titled("one").insert(&test.database).await;
        let other = NewDocument::titled("two").insert(&test.database).await;
        let is_over = Cell::new(false);
        let write_notes = async {
            let mut count = 0;
            while !is_over.get() {
                let note = NoteInput {
                    content: format!("{count}"),
                    ..Default::default()
                };
                test.archive.add_note(&test.system, other, &note).await.unwrap();
                count += 1;
            }
            count
        };
        let others = [other];
        let merge = async {
            let joined = many::join_documents(test, actor, root, &others, None).await;
            is_over.set(true);
            joined.unwrap().unwrap();
        };
        let (written, ()) = tokio::join!(write_notes, merge);
        // A note after the merge is one of the version.
        let of_version = test.archive.notes(&test.system, other).await.unwrap().len();
        let moved = get(test, root).await.notes.len();
        assert!(moved > 0);
        assert_eq!(moved + of_version, written);
    }
}

/// A merge moves the file just as the note starts. Before the writer gets
/// the new parent, somebody has moved it to the trash.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_note_waits_for_the_document_that_received_the_file_on_postgres() {
    let test = Test::new(TestDatabase::create(System::Postgres).await).await;
    let root = NewDocument::titled("one").insert(&test.database).await;
    let other = NewDocument::titled("two").insert(&test.database).await;
    let id = |id: i64| Expr::col(Alias::new("id")).eq(id);

    // Keep the reassignment invisible until the writer waits on the old parent.
    let mut merge = test.database.begin().await.unwrap();
    let transfer = Query::update()
        .table(Alias::new("depaper_document_files"))
        .value(Alias::new("document_id"), root)
        .value(Alias::new("version_number"), 2)
        .and_where(id(other))
        .take();
    merge.execute(&transfer).await.unwrap();
    let remove = Query::delete()
        .from_table(Alias::new("depaper_documents"))
        .and_where(id(other))
        .take();
    merge.execute(&remove).await.unwrap();

    let note = NoteInput {
        content: "paid".into(),
        ..Default::default()
    };
    let write = test.archive.add_note(&test.system, other, &note);
    let move_to_trash = async {
        test.wait_for_locks(1).await;
        let mut trash = test.database.begin().await.unwrap();
        let remove = Query::update()
            .table(Alias::new("depaper_documents"))
            .value(Alias::new("deleted_at"), 1_i64)
            .and_where(id(root))
            .take();
        trash.execute(&remove).await.unwrap();
        let process = Query::select()
            .expr(Expr::cust("pg_backend_pid()::bigint"))
            .take();
        let (pid,): (i64,) = trash.fetch_one(&process).await.unwrap();
        merge.commit().await.unwrap();
        test.wait_for(
            1,
            &format!(
                "pg_stat_activity WHERE datname = current_database() \
             AND {pid} = ANY(pg_blocking_pids(pid))"
            ),
        )
        .await;
        trash.commit().await.unwrap();
    };
    let (result, ()) = tokio::join!(write, move_to_trash);
    assert!(matches!(result, Err(Error::NotFound)), "{result:?}");
    test.wait_for(0, "depaper_notes").await;
}
