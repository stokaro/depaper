//! What a reader gets of the history of a document, and which entries the
//! command removes. The tests of each change look at its entries themselves.

mod common;

use common::documents::insert;
use common::{NewDocument, NewFile, Test, TestDatabase, holders, input, named, owned_by};
use depaper_core::{
    Actor, Correspondent, CustomField, CustomFieldInput, DataType, Document, DocumentInput, Error,
    Grants, HistoryEntry, NoteInput, SharingInput, Tag, TagInput,
};
use serde_json::{Value, json};

const READER: [&str; 3] = ["view_document", "view_logentry", "view_tag"];

/// A tag of this owner. Without an owner, everybody can see it.
async fn tag(test: &Test, name: &str, owner: Option<i64>, parent: Option<i64>) -> i64 {
    let input = TagInput {
        label: named(name),
        parent_id: Some(parent),
        ..Default::default()
    };
    let written = test
        .archive
        .create::<Tag>(&test.system, input, owned_by(owner));
    written.await.unwrap().shown().unwrap().object.label.id
}

async fn rename(test: &Test, tag: i64, name: &str) {
    let input = TagInput {
        label: named(name),
        ..Default::default()
    };
    test.change::<Tag>(tag, input).await;
}

async fn document_of(test: &Test, owner: Option<i64>) -> i64 {
    let document = NewDocument {
        owner,
        ..Default::default()
    };
    document.insert(&test.database).await
}

async fn set(test: &Test, actor: &Actor, document: i64, input: DocumentInput) {
    let opened = test
        .archive
        .open::<Document>(actor, document)
        .await
        .unwrap();
    let sharing = SharingInput::default();
    let written = opened.change(&input, &sharing, Default::default());
    written.await.unwrap();
}

fn tagged(tags: &[i64]) -> DocumentInput {
    DocumentInput {
        tags: Some(tags.into()),
        ..Default::default()
    }
}

fn changes(entries: &[HistoryEntry]) -> Vec<Value> {
    let changes = entries.iter().map(|entry| entry.changes.clone().into());
    changes.collect()
}

fn of_tags(operation: &str, names: &[&str], hidden: usize) -> Value {
    let mut change = json!({ "type": "m2m", "operation": operation, "objects": names });
    if hidden > 0 {
        change["hidden"] = hidden.into();
    }
    json!({ "tags": change })
}

fn status(error: Error) -> u16 {
    match error {
        Error::NoHistory => 400,
        Error::Forbidden(_) => 403,
        Error::NotFound => 404,
        error => panic!("{error:?}"),
    }
}

/// An entry as an old installation or an older Depaper has it.
async fn entry(test: &Test, kind: &str, object: i64, document: Option<i64>, changes: Value) {
    let values = [
        ("object_kind", kind.into()),
        ("object_id", object.into()),
        ("document_id", document.into()),
        ("action", "update".into()),
        ("recorded_at", 1.into()),
        ("changes", changes.to_string().into()),
    ];
    let mut connection = test.database.connection().await.unwrap();
    insert(&mut connection, "depaper_history_entries", values).await;
}

on_every_system! {
    async fn only_the_owner_and_superusers_read_it(test: TestDatabase) {
        let test = Test::new(test).await;
        let (owner, _) = test.user("owner", &READER).await;
        let (granted, _) = test.user("granted", &[&READER[..], &["change_document"]].concat()).await;
        let (stranger, _) = test.user("stranger", &READER).await;
        let (blind, _) = test.user("blind", &["view_logentry", "change_document"]).await;
        let (plain, _) = test.user("plain", &["view_document", "change_document"]).await;
        let theirs = document_of(&test, Some(owner)).await;
        let free = document_of(&test, None).await;
        let of_blind = document_of(&test, Some(blind)).await;
        let of_plain = document_of(&test, Some(plain)).await;
        let trashed = document_of(&test, None).await;
        let share = Grants { view: holders(&[granted], &[]), change: holders(&[granted], &[]) };
        let share = SharingInput { owner: None, grants: Some(input(&share)) };
        let opened = test.archive.open::<Document>(&test.system, theirs).await.unwrap();
        opened.change(&Default::default(), &share, Default::default()).await.unwrap();
        test.archive.move_to_trash(&test.system, trashed).await.unwrap();

        let off = test.archive.clone().with_history(false);
        let documents = [theirs, free, of_blind, of_plain, trashed, 4711];
        for (user, expected) in [
            (owner, [200, 200, 403, 403, 404, 404]),
            (granted, [403, 200, 403, 403, 404, 404]),
            (stranger, [403, 200, 403, 403, 404, 404]),
            (blind, [403; 6]),
            (plain, [403; 6]),
        ] {
            let actor = test.actor(user).await;
            for (document, expected) in documents.into_iter().zip(expected) {
                let answer = test.archive.history(&actor, document).await;
                let answer = answer.map_or_else(status, |_| 200);
                assert_eq!(answer, expected, "{user} {document}");
                // The answer to a switch that is off tells nothing about documents.
                let answer = off.history(&actor, document).await;
                assert_eq!(status(answer.unwrap_err()), if user == blind { 403 } else { 400 });
            }
        }
        assert!(test.archive.history(&test.system, theirs).await.is_ok());
    }

    /// Two documents, and the only difference is that somebody has deleted the
    /// private tag of the second one.
    async fn a_private_tag_is_the_same_as_a_deleted_one(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &READER).await;
        let (other, _) = test.user("other", &[]).await;
        let reader = test.actor(anna).await;
        let first = tag(&test, "A shared one", None, None).await;
        let last = tag(&test, "Z shared one", None, None).await;
        let mut seen = Vec::new();
        for (name, is_deleted) in [("Layoffs", false), ("Merger", true)] {
            let document = document_of(&test, Some(anna)).await;
            let secret = tag(&test, name, Some(other), None).await;
            set(&test, &test.system, document, tagged(&[first, secret, last])).await;
            set(&test, &test.system, document, tagged(&[first])).await;
            if is_deleted {
                test.archive.delete::<Tag>(&test.system, secret).await.unwrap();
            }
            let entries = test.archive.history(&reader, document).await.unwrap();
            assert_eq!(changes(&entries), [
                of_tags("delete", &["Z shared one"], 1),
                of_tags("add", &["A shared one", "Z shared one"], 1),
            ]);
            let whole = test.archive.history(&test.system, document).await.unwrap();
            assert_eq!(changes(&whole), [
                of_tags("delete", &[name, "Z shared one"], 0),
                of_tags("add", &["A shared one", name, "Z shared one"], 0),
            ]);
            // Only the number and the time of an entry are different.
            let rest = |entry: HistoryEntry| (entry.action, entry.actor, entry.changes);
            seen.push(entries.into_iter().map(rest).collect::<Vec<_>>());
        }
        assert_eq!(seen[0], seen[1]);
    }

    /// The entry of the deletion itself looks like the removal of a hidden tag.
    async fn the_end_of_a_label_tells_no_name(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &READER).await;
        let (other, _) = test.user("other", &[]).await;
        let reader = test.actor(anna).await;
        let secret = tag(&test, "Layoffs", Some(other), None).await;
        let bank = test.archive.create::<Correspondent>(
            &test.system, named("Secret bank"), owned_by(Some(other)));
        let bank = bank.await.unwrap().shown().unwrap().object.label.id;
        let document = NewDocument {
            owner: Some(anna),
            tags: vec![secret],
            correspondent: Some(bank),
            ..Default::default()
        };
        let document = document.insert(&test.database).await;
        test.archive.delete::<Tag>(&test.system, secret).await.unwrap();
        test.archive.delete::<Correspondent>(&test.system, bank).await.unwrap();
        let entries = test.archive.history(&reader, document).await.unwrap();
        assert_eq!(changes(&entries), [
            json!({ "correspondent": [bank.to_string(), "None"] }),
            of_tags("delete", &[], 1),
        ]);
        let whole = test.archive.history(&test.system, document).await.unwrap();
        assert_eq!(changes(&whole)[1], of_tags("delete", &["Layoffs"], 0));
    }

    /// A tag brings its parents along, also ones that the user cannot see.
    async fn an_own_entry_tells_nothing_about_a_hidden_parent(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &[&READER[..], &["change_document"]].concat()).await;
        let (other, _) = test.user("other", &[]).await;
        let reader = test.actor(anna).await;
        let parent = tag(&test, "Layoffs", Some(other), None).await;
        let child = tag(&test, "Berlin", None, Some(parent)).await;
        let document = document_of(&test, Some(anna)).await;
        set(&test, &reader, document, tagged(&[child])).await;
        let entries = test.archive.history(&reader, document).await.unwrap();
        assert_eq!(changes(&entries), [of_tags("add", &["Berlin"], 1)]);
        let actor = entries[0].actor.clone().unwrap();
        assert_eq!((actor.id, &*actor.username), (anna, "anna"));
    }

    async fn a_tag_has_the_name_of_today(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &READER).await;
        let reader = test.actor(anna).await;
        let renamed = tag(&test, "Layoffs", Some(anna), None).await;
        let document = document_of(&test, Some(anna)).await;
        set(&test, &test.system, document, tagged(&[renamed])).await;
        rename(&test, renamed, "People").await;
        let shown = test.archive.history(&reader, document).await.unwrap();
        assert_eq!(changes(&shown), [of_tags("add", &["People"], 0)]);
        let whole = test.archive.history(&test.system, document).await.unwrap();
        assert_eq!(changes(&whole), [of_tags("add", &["Layoffs"], 0)]);
    }

    /// Somebody who gives an own tag the name of a private or deleted one must not
    /// see whether the guess is right.
    async fn nobody_can_guess_a_name(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &READER).await;
        let (other, _) = test.user("other", &[]).await;
        let reader = test.actor(anna).await;
        let private = tag(&test, "Layoffs", Some(other), None).await;
        let deleted = tag(&test, "Merger", Some(other), None).await;
        let document = document_of(&test, Some(anna)).await;
        set(&test, &test.system, document, tagged(&[private, deleted])).await;
        test.archive.delete::<Tag>(&test.system, deleted).await.unwrap();
        // The takeover found no tag with the name "Merger". The last entry is from
        // a version of Depaper that did not look for one.
        for change in [
            json!({ "type": "m2m", "operation": "add", "objects": ["Merger"], "ids": [null] }),
            json!({ "type": "m2m", "operation": "add", "objects": ["Layoffs", "Merger"],
                    "ids": [private, null] }),
            json!({ "type": "m2m", "operation": "add", "objects": ["Merger", "Layoffs"] }),
        ] {
            entry(&test, "document", document, Some(document), json!({ "tags": change })).await;
        }
        let before = test.archive.history(&reader, document).await.unwrap();
        assert_eq!(changes(&before), [
            of_tags("delete", &[], 1),
            of_tags("add", &[], 2),
            of_tags("add", &[], 2),
            of_tags("add", &[], 2),
            of_tags("add", &[], 1),
        ]);
        let guess = tag(&test, "Merger", Some(anna), None).await;
        tag(&test, "Layoffs", Some(anna), None).await;
        assert_eq!(test.archive.history(&reader, document).await.unwrap(), before);
        rename(&test, guess, "Merger 2").await;
        assert_eq!(test.archive.history(&reader, document).await.unwrap(), before);
        // Superusers see every name, and nobody sees the IDs.
        let whole = test.archive.history(&test.system, document).await.unwrap();
        assert_eq!(changes(&whole)[2..], [
            of_tags("add", &["Merger", "Layoffs"], 0),
            of_tags("add", &["Layoffs", "Merger"], 0),
            of_tags("add", &["Merger"], 0),
        ]);
    }

    async fn the_permissions_for_a_kind_count_too(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &["view_document", "view_logentry"]).await;
        let more = ["view_document", "view_logentry", "view_customfield", "view_user"];
        let (bert, _) = test.user("bert", &more).await;
        let field = CustomFieldInput {
            name: Some("Salary".into()),
            data_type: Some(DataType::String),
            ..Default::default()
        };
        let field = test.create::<CustomField>(field).await.object.id;
        let everybody = tag(&test, "For everybody", None, None).await;
        let (writer, _) = test.user("writer", &["view_document", "change_document",
            "view_customfield", "view_tag"]).await;
        let document = document_of(&test, None).await;
        let writer = test.actor(writer).await;
        set(&test, &writer, document, DocumentInput {
            custom_fields: Some(vec![(field, "5000".into())]),
            ..tagged(&[everybody])
        }).await;
        let old = json!({ "filename": ["None", "Layoffs/1.pdf"], "title": ["a", "b"] });
        entry(&test, "document", document, Some(document), old.clone()).await;
        let only_places = json!({ "archive_filename": ["None", "Layoffs/1.pdf"] });
        entry(&test, "document", document, Some(document), only_places.clone()).await;

        let value = |field: &str, value: &str| {
            json!({ "custom_fields": { "type": "custom_field", "field": field, "value": value } })
        };
        let read = async |actor: &Actor| {
            let entries = test.archive.history(actor, document).await.unwrap();
            let actor = entries[0].actor.clone().unwrap();
            assert_eq!(Some(actor.id), writer.user_id());
            (changes(&entries), actor.username)
        };
        let title = json!({ "title": ["a", "b"] });
        let hidden = vec![value("", ""), of_tags("add", &[], 1), title.clone()];
        assert_eq!(read(&test.actor(anna).await).await, (hidden, String::new()));
        let seen = vec![value("Salary", "5000"), of_tags("add", &[], 1), title];
        assert_eq!(read(&test.actor(bert).await).await, (seen, "writer".into()));
        let whole = vec![
            value("Salary", "5000"),
            of_tags("add", &["For everybody"], 0),
            only_places,
            old,
        ];
        assert_eq!(read(&test.system).await, (whole, "writer".into()));
    }

    async fn a_version_has_entries_of_its_own(test: TestDatabase) {
        let test = Test::new(test).await;
        let (archive, system) = (&test.archive, &test.system);
        let document = document_of(&test, None).await;
        let version = NewFile::default().insert_version(&test.database, document).await;
        let note = |content: &str| NoteInput { content: content.into(), ..Default::default() };
        archive.add_note(system, document, &note("a")).await.unwrap();
        archive.add_note(system, version, &note("b")).await.unwrap();
        archive.label_version(system, document, version, Some("signed")).await.unwrap();
        // The value of a custom field in an old installation.
        let value = json!({ "custom_fields": { "type": "custom_field", "field": "a", "value": "b" } });
        entry(&test, "custom_field_value", 7, Some(document), value.clone()).await;
        let entries = archive.history(system, document).await.unwrap();
        let kinds: Vec<_> = entries.iter().flat_map(|entry| entry.changes.keys()).collect();
        assert_eq!(kinds, ["Version Label", "Note Added", "custom_fields"]);
        assert!(entries.is_sorted_by(|a, b| (a.recorded_at, a.id) > (b.recorded_at, b.id)));
        assert_eq!(archive.history(system, version).await.unwrap().len(), 1);
        archive.move_version_to_trash(system, document, version).await.unwrap();
        assert_eq!(status(archive.history(system, version).await.unwrap_err()), 404);
    }

    async fn the_command_removes_entries_without_their_object(test: TestDatabase) {
        let test = Test::new(test).await;
        let kept = tag(&test, "Kept", None, None).await;
        let field = CustomFieldInput {
            name: Some("Text".into()),
            data_type: Some(DataType::String),
            ..Default::default()
        };
        let field = test.create::<CustomField>(field).await.object.id;
        let document = document_of(&test, None).await;
        let version = NewFile::default().insert_version(&test.database, document).await;
        let trashed = document_of(&test, None).await;
        set(&test, &test.system, document, DocumentInput {
            custom_fields: Some(vec![(field, "a".into())]),
            ..Default::default()
        }).await;
        test.archive.move_version_to_trash(&test.system, document, version).await.unwrap();
        test.archive.move_to_trash(&test.system, trashed).await.unwrap();
        for (kind, object, of) in [
            ("document", document, Some(document)),
            ("document", version, Some(document)),
            ("document", trashed, Some(trashed)),
            ("tag", kept, None),
            ("custom_field", field, None),
            // Nobody knows such a kind, so nobody knows whether it is gone.
            ("something", 4711, None),
        ] {
            entry(&test, kind, object, of, json!({})).await;
        }
        for (kind, object, of) in [
            ("tag", 4711, None),
            ("document", 4712, Some(4712)),
            ("custom_field_value", 4713, None),
            ("note", 4714, None),
            ("document", 4712, Some(4712)),
        ] {
            entry(&test, kind, object, of, json!({})).await;
        }
        // The value is in the first document, and not in the second one.
        test.sql(&format!(
            "INSERT INTO depaper_history_entries (object_kind, object_id, document_id, field_id, \
             action, recorded_at, changes) VALUES \
             ('custom_field_value', 1, {document}, {field}, 'create', 1, '{{}}'), \
             ('custom_field_value', 2, {trashed}, {field}, 'create', 1, '{{}}')"
        )).await;
        let before = test.history(document).await.len();
        let pruned = test.archive.prune_history().await.unwrap();
        let pruned: Vec<_> = pruned.iter().map(|entry| (entry.kind, entry.object_id)).collect();
        assert_eq!(pruned, [
            ("tag", 4711),
            ("document", 4712),
            ("custom_field_value", 4713),
            ("note", 4714),
            ("document", 4712),
            ("custom_field_value", 2),
        ]);
        assert_eq!(test.history(document).await.len(), before);
        assert_eq!(test.history(trashed).await.len(), 1);
        assert_eq!(test.archive.prune_history().await.unwrap(), []);
    }
}
