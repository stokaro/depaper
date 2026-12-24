//! Which file of a document a reader gets. The answers with the files have
//! their tests in `crates/http/tests/document_files.rs`.

mod common;

use common::{NewDocument, NewFile, Test, TestDatabase, named, owned_by};
use depaper_core::{Actor, Correspondent, DocumentType, Error, Location, Tag, TagInput};
use depaper_storage::Folder;

const EDITOR: [&str; 3] = ["view_document", "change_document", "delete_document"];

async fn found(test: &Test, actor: &Actor, id: i64, version: Option<i64>) -> Result<i64, u16> {
    match test.archive.stored_version(actor, id, version).await {
        Ok(version) => Ok(version.id),
        Err(Error::NotFound) => Err(404),
        Err(Error::Forbidden(_)) => Err(403),
        Err(error) => panic!("{error}"),
    }
}

on_every_system! {
    async fn a_reader_gets_the_newest_file_or_the_named_one(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EDITOR).await;
        let (bert, _) = test.user("bert", &EDITOR).await;
        let (carl, _) = test.user("carl", &["view_tag"]).await;
        let database = &test.database;
        let document = NewDocument { owner: Some(anna), ..NewDocument::titled("Rent") };
        let first = document.insert(database).await;
        let other = document.insert(database).await;
        let archived = NewFile { has_archive_file: true, ..Default::default() };
        let second = archived.insert_version(database, first).await;
        let trashed = NewFile::default().insert_version(database, first).await;
        test.sql(&format!(
            "UPDATE depaper_document_files SET deleted_at = 1 WHERE id = {trashed}"
        )).await;
        test.sql(&format!(
            "UPDATE depaper_documents SET current_file_id = {second} WHERE id = {first}"
        )).await;
        let grant = "INSERT INTO depaper_object_user_grants \
                     (object_kind, object_id, user_id, can_view, can_change, can_delete)";
        test.sql(&format!(
            "{grant} VALUES ('document', {first}, {bert}, TRUE, TRUE, FALSE)"
        )).await;
        let anna = test.actor(anna).await;
        let bert = test.actor(bert).await;
        let carl = test.actor(carl).await;

        for is_trashed in [false, true] {
            if is_trashed {
                test.archive.move_to_trash(&anna, first).await.unwrap();
            }
            for (id, version, expected) in [
                (first, None, Ok(second)),
                (first, Some(first), Ok(first)),
                (second, None, Ok(second)),
                (second, Some(first), Ok(first)),
                (trashed, None, Ok(trashed)),
                (first, Some(trashed), Err(404)),
                (first, Some(other), Err(404)),
                (other, None, Ok(other)),
                (999, None, Err(404)),
            ] {
                let place = format!("{id} {version:?}, in the trash: {is_trashed}");
                assert_eq!(found(&test, &anna, id, version).await, expected, "{place}");
                assert_eq!(found(&test, &test.system, id, version).await, expected, "{place}");
                assert_eq!(found(&test, &carl, id, version).await, Err(403), "{place}");
            }
            // Only the owner sees the entry in the trash.
            let seen = if is_trashed { Err(403) } else { Ok(second) };
            assert_eq!(found(&test, &bert, first, None).await, seen);
            assert_eq!(found(&test, &bert, trashed, None).await, Err(403));
            assert_eq!(found(&test, &bert, other, Some(first)).await, Err(403));
        }
        let version = test.archive.stored_version(&anna, first, None).await.unwrap();
        assert_eq!(version.document_id, first);
        let archive = Location::At(Folder::ArchiveFiles, format!("{second:07}.pdf"));
        assert_eq!(version.archive(), Some(archive));
        assert_eq!(version.file_name("pdf"), "2024-03-31 Rent.pdf");
        assert_eq!(version.file_name(""), "2024-03-31 Rent");
    }

    async fn only_the_owner_and_superusers_see_a_path(test: TestDatabase) {
        let test = Test::new(test).await;
        let rights = ["view_document", "view_tag", "view_correspondent", "view_documenttype", "view_storagepath", "view_user"];
        let (anna, _) = test.user("anna", &rights).await;
        let (bert, _) = test.user("bert", &rights).await;
        let anna = test.actor(anna).await;
        let tag = async |name: &str, owner| {
            let input = TagInput { label: named(name), ..Default::default() };
            test.archive.create::<Tag>(&test.system, input, owned_by(owner)).await.unwrap().shown().unwrap().object.label.id
        };
        let (open, hidden) = (tag("open", None).await, tag("hidden", Some(bert)).await);
        let bank = test.archive.create::<Correspondent>(&test.system, named("Bank"), owned_by(Some(bert)));
        let bank = Some(bank.await.unwrap().shown().unwrap().object.label.id);
        let letter = test.archive.create::<DocumentType>(&test.system, named("Letter"), owned_by(Some(bert)));
        let letter = Some(letter.await.unwrap().shown().unwrap().object.label.id);
        let owner = anna.user_id();
        for (document, is_shown) in [
            (NewDocument { owner, tags: vec![open], ..Default::default() }, true),
            // The labels of the owner can have hidden names too.
            (NewDocument { owner, tags: vec![open, hidden], ..Default::default() }, false),
            (NewDocument { owner, correspondent: bank, ..Default::default() }, false),
            (NewDocument { owner, document_type: letter, ..Default::default() }, false),
            // The path can have a label in it that the document had before.
            (NewDocument::default(), false),
            (NewDocument { owner: Some(bert), ..Default::default() }, false),
        ] {
            let id = document.insert(&test.database).await;
            let grant = "INSERT INTO depaper_object_user_grants \
                         (object_kind, object_id, user_id, can_view, can_change, can_delete)";
            let user = owner.unwrap();
            test.sql(&format!("{grant} VALUES ('document', {id}, {user}, TRUE, TRUE, TRUE)")).await;
            let path = format!("Secret Clinic/Diagnosis {id}.pdf");
            test.sql(&format!(
                "UPDATE depaper_document_files SET original_path = '{path}', \
                 archive_path = '{path}' WHERE id = {id}"
            )).await;
            for (reader, is_shown) in [(&anna, is_shown), (&test.system, true)] {
                let version = test.archive.stored_version(reader, id, None).await.unwrap();
                let expected = if is_shown { &*path } else { "" };
                assert_eq!(version.has_hidden_name(), !is_shown, "{id}");
                assert_eq!(version.shown_original(), expected, "{id}");
                assert_eq!(version.shown_archive().as_deref(), Some(expected), "{id}");
            }
        }
    }
}
