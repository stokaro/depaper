//! Notes: who may read, write and delete them, and what a note changes.

mod common;

use common::documents::insert;
use common::live::browser;
use common::{NewDocument, NewFile, Test, TestDatabase, grants, holders, input};
use depaper_core::{
    Action, Actor, Document, Error, LiveMessage, Note, NoteFormat, NoteInput, SharingInput,
};
use serde_json::json;

const EVERYTHING: [&str; 5] = [
    "view_document",
    "change_document",
    "view_note",
    "add_note",
    "delete_note",
];

fn plain(content: &str) -> NoteInput {
    NoteInput {
        content: content.into(),
        format: NoteFormat::Plain,
    }
}

fn status(error: Error) -> u16 {
    match error {
        Error::Invalid(_) => 400,
        Error::Forbidden(_) => 403,
        Error::NotFound => 404,
        error => panic!("{error:?}"),
    }
}

fn texts(notes: &[Note]) -> Vec<&str> {
    notes.iter().map(|note| &*note.content).collect()
}

/// The answers for reading, writing and deleting. The last one is about a note
/// that does not exist, so 404 is the answer for somebody who may delete one.
async fn answers(test: &Test, actor: &Actor, file: i64) -> [u16; 3] {
    let archive = &test.archive;
    let result = |result: Result<Vec<Note>, Error>| result.map_or_else(status, |_| 200);
    let answers = [
        result(archive.notes(actor, file).await),
        result(archive.add_note(actor, file, &plain("A remark")).await),
        result(archive.delete_note(actor, file, 4711).await),
    ];
    // The question before the work refuses the same.
    for (action, answer) in [(Action::Add, answers[1]), (Action::Delete, answers[2])] {
        match archive.check_notes(actor, action, file).await {
            Ok(()) => assert_ne!(answer, 403),
            Err(error) => assert_eq!(status(error), answer),
        }
    }
    answers
}

on_every_system! {
    async fn the_rights_of_the_document_decide(test: TestDatabase) {
        let test = Test::new(test).await;
        let without = |missing: &str| -> Vec<&str> {
            EVERYTHING.into_iter().filter(|right| *right != missing).collect()
        };
        let mut users = Vec::new();
        for (name, permissions) in [
            ("owner", EVERYTHING.to_vec()),
            ("writer", EVERYTHING.to_vec()),
            ("reader", EVERYTHING.to_vec()),
            ("stranger", EVERYTHING.to_vec()),
            ("without view_document", without("view_document")),
            ("without change_document", without("change_document")),
            ("without view_note", without("view_note")),
            ("without add_note", without("add_note")),
            ("without delete_note", without("delete_note")),
        ] {
            let name = name.replace(' ', "_");
            users.push((name.clone(), test.user(&name, &permissions).await.0));
        }
        let id = |name: &str| users.iter().find(|(user, _)| user == name).unwrap().1;
        let mut writers: Vec<_> = users.iter().map(|(_, id)| *id).collect();
        writers.retain(|user| ![id("owner"), id("reader"), id("stranger")].contains(user));
        let mut readers = writers.clone();
        readers.push(id("reader"));

        let document = NewDocument { owner: Some(id("owner")), ..Default::default() };
        let main = document.insert(&test.database).await;
        let version = NewFile::default().insert_version(&test.database, main).await;
        let deleted = NewFile::default().insert_version(&test.database, main).await;
        let trashed = document.insert(&test.database).await;
        let share = grants(holders(&readers, &[]), holders(&writers, &[]));
        for document in [main, trashed] {
            let share = SharingInput { owner: None, grants: Some(input(&share)) };
            let opened = test.archive.open::<Document>(&test.system, document).await.unwrap();
            opened.change(&Default::default(), &share, Default::default()).await.unwrap();
        }
        let system = &test.system;
        test.archive.move_version_to_trash(system, main, deleted).await.unwrap();
        test.archive.move_to_trash(system, trashed).await.unwrap();

        let expected = [
            ("owner", [200, 200, 404]),
            ("writer", [200, 200, 404]),
            ("reader", [200, 403, 403]),
            ("stranger", [403, 403, 403]),
            ("without_view_document", [403, 403, 403]),
            ("without_change_document", [200, 403, 403]),
            ("without_view_note", [403, 200, 404]),
            ("without_add_note", [200, 403, 404]),
            ("without_delete_note", [200, 200, 403]),
        ];
        for (name, expected) in expected {
            let actor = test.actor(id(name)).await;
            for file in [main, version] {
                assert_eq!(answers(&test, &actor, file).await, expected, "{name} {file}");
            }
            // What is gone is gone for everybody. Whoever may never do this hears
            // that first.
            let answer = |rights: &[&str]| {
                let missing = name.strip_prefix("without_");
                if missing.is_some_and(|right| rights.contains(&right)) { 403 } else { 404 }
            };
            let gone = [
                answer(&["view_document", "view_note"]),
                answer(&["view_document", "change_document", "add_note"]),
                answer(&["view_document", "change_document", "delete_note"]),
            ];
            for file in [deleted, trashed, 4711] {
                assert_eq!(answers(&test, &actor, file).await, gone, "{name} {file}");
            }
        }
        for file in [main, version] {
            assert_eq!(answers(&test, system, file).await, [200, 200, 404]);
        }
        // Whoever may not see notes gets none in the answer to a new one.
        let blind = test.actor(id("without_view_note")).await;
        let notes = test.archive.add_note(&blind, main, &plain("Unseen")).await.unwrap();
        assert_eq!(notes, []);
        let owner = test.actor(id("owner")).await;
        let notes = test.archive.notes(&owner, main).await.unwrap();
        assert_eq!(texts(&notes).last(), Some(&"Unseen"));
    }

    async fn a_note_is_a_change_of_the_document(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &EVERYTHING).await;
        let actor = test.actor(anna).await;
        let document = NewDocument::default().insert(&test.database).await;
        let other = NewDocument::default().insert(&test.database).await;
        let modified = async || {
            let found = test.archive.get::<Document>(&test.system, document, false);
            found.await.unwrap().object.modified_at
        };
        test.search_updates().await;
        let mut browser = browser(&test, anna).await;
        let before = modified().await;
        let is_told = |heard: Vec<LiveMessage>| {
            matches!(&heard[..], [LiveMessage::DocumentChanged { id, .. }] if *id == document)
        };

        let first = test.archive.add_note(&actor, document, &plain("  One\n\n two ")).await;
        let first = first.unwrap();
        assert!(is_told(browser.heard(&test).await));
        assert_eq!(texts(&first), ["One\n\n two"]);
        assert_eq!(first[0].format, "plain");
        // The own name, but not the parts of it without `view_user`.
        let author = first[0].author.clone().unwrap();
        assert_eq!((author.id, &*author.username, author.names), (anna, "anna", None));
        let script = "**bold** <script>alert(1)</script>";
        let markdown = NoteInput { content: script.into(), format: NoteFormat::Markdown };
        let both = test.archive.add_note(&test.system, document, &markdown).await.unwrap();
        assert_eq!(texts(&both), ["One\n\n two", script]);
        assert_eq!((&*both[1].format, &both[1].author), ("markdown", &None));
        let between = modified().await;
        assert!(between > before);
        assert_eq!(test.search_updates().await, [document]);

        // The number of a note of another document is unknown here.
        for id in [both[0].id, 0, -1, i64::MAX] {
            let wrong = test.archive.delete_note(&actor, other, id).await;
            assert_eq!(status(wrong.unwrap_err()), 404);
        }
        assert_eq!(modified().await, between);
        assert_eq!(test.search_updates().await, [0; 0]);
        assert!(is_told(browser.heard(&test).await));
        let left = test.archive.delete_note(&actor, document, both[1].id).await.unwrap();
        assert_eq!(left, first);
        assert!(modified().await > between);
        assert_eq!(test.search_updates().await, [document]);
        assert!(is_told(browser.heard(&test).await));

        for empty in ["", " \n\t "] {
            let refused = test.archive.add_note(&actor, document, &plain(empty)).await;
            assert_eq!(status(refused.unwrap_err()), 400);
        }
        let entries = test.history(document).await;
        let changes: Vec<_> = entries.iter().map(|entry| (entry.actor_id, entry.changes())).collect();
        // Only the numbers: a deleted note must not stay readable.
        assert_eq!(changes, [
            (Some(anna), json!({ "Note Added": ["None", both[0].id] })),
            (None, json!({ "Note Added": ["None", both[1].id] })),
            (Some(anna), json!({ "Note Deleted": [both[1].id, "None"] })),
        ]);
        let silent = test.archive.clone().with_history(false);
        silent.add_note(&actor, document, &plain("Unrecorded")).await.unwrap();
        assert_eq!(test.history(document).await.len(), 3);
    }

    /// v3.6.3 takes the number of a version here, so an old installation can have
    /// such notes.
    async fn a_version_has_notes_of_its_own(test: TestDatabase) {
        let test = Test::new(test).await;
        let (archive, system) = (&test.archive, &test.system);
        let document = NewDocument::default().insert(&test.database).await;
        let version = NewFile::default().insert_version(&test.database, document).await;
        let other = NewFile::default().insert_version(&test.database, document).await;
        let common = archive.add_note(system, document, &plain("common")).await.unwrap();
        let own = archive.add_note(system, version, &plain("own")).await.unwrap();
        assert_eq!((texts(&common), texts(&own)), (vec!["common"], vec!["own"]));
        assert_eq!(archive.notes(system, other).await.unwrap(), []);
        let found = archive.get::<Document>(system, document, false).await.unwrap();
        assert_eq!(found.object.notes, common);
        for (file, note) in [(document, own[0].id), (version, common[0].id), (other, own[0].id)] {
            let wrong = archive.delete_note(system, file, note).await;
            assert_eq!(status(wrong.unwrap_err()), 404);
        }
        let entries = test.history(document).await;
        let files: Vec<_> = entries.iter().map(|entry| entry.object_id).collect();
        assert_eq!(files, [document, version]);

        archive.move_version_to_trash(system, document, version).await.unwrap();
        assert_eq!(status(archive.notes(system, version).await.unwrap_err()), 404);
        assert_eq!(archive.notes(system, document).await.unwrap(), common);
    }

    async fn two_people_write_and_delete_at_the_same_time(test: TestDatabase) {
        let test = Test::new(test).await;
        let document = NewDocument::default().insert(&test.database).await;
        let work = async |name: &'static str| {
            let (user, _) = test.user(name, &EVERYTHING).await;
            let actor = test.actor(user).await;
            for number in 0..10 {
                let text = format!("{name} {number}");
                let notes = test.archive.add_note(&actor, document, &plain(&text)).await.unwrap();
                let own = notes.iter().find(|note| note.content == text).expect("the own note");
                if number % 2 == 0 {
                    let left = test.archive.delete_note(&actor, document, own.id).await.unwrap();
                    assert!(left.iter().all(|note| note.id != own.id));
                }
            }
        };
        tokio::join!(work("anna"), work("bert"));
        let notes = test.archive.notes(&test.system, document).await.unwrap();
        let mut left = texts(&notes);
        left.sort_unstable();
        let expected = ["anna", "bert"]
            .map(|name| [1, 3, 5, 7, 9].map(|number| format!("{name} {number}")));
        assert_eq!(left, expected.concat());
        assert_eq!(test.history(document).await.len(), 30);

        // Two people delete the same note: one of them hears that it is gone.
        let note = notes[0].id;
        let delete = || test.archive.delete_note(&test.system, document, note);
        let (one, two) = tokio::join!(delete(), delete());
        let mut ends = [one, two].map(|end| end.map_or_else(status, |_| 200));
        ends.sort_unstable();
        assert_eq!(ends, [200, 404]);
    }

    async fn a_note_stays_without_its_author(test: TestDatabase) {
        let test = Test::new(test).await;
        let document = NewDocument::default().insert(&test.database).await;
        let mut connection = test.database.connection().await.unwrap();
        let values = [
            ("document_id", document.into()),
            ("created_at", 1.into()),
            ("format", "plain".into()),
            ("content", "From somebody".into()),
        ];
        insert(&mut connection, "depaper_notes", values).await;
        drop(connection);
        let notes = test.archive.notes(&test.system, document).await.unwrap();
        assert_eq!((texts(&notes), &notes[0].author), (vec!["From somebody"], &None));
    }
}
