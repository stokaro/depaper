//! Stored documents that are read again: by a task after a request, and by the
//! commands. These documents are texts, so no engine is needed. The tests with
//! archive files are in `engines.rs`.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use common::live::reader;
use common::{NewDocument, NewFile, TestDatabase};
use depaper_core::{
    Actor, BulkAction, BulkEdit, Document, DocumentDetails, DocumentInput, DocumentSelection,
    Error, FileNames, FilePlace, ImportTarget, ImportValues, LiveMessage, Moves, OldFiles,
    ReadCounts, Renewals, SharingInput, Trash, Trigger, Unread, WhatAgain,
};
use depaper_database::sea_query::{Alias, Query};
use depaper_processing::Stop;
use depaper_storage::{Folder, Identity, MediaStore};
use depaper_tasks::{Kind as TaskKind, NewTask};
use importer::{Importer, Record, Working};
use serde_json::{Map, json};

const EDITOR: [&str; 2] = ["view_document", "change_document"];

fn again() -> BulkEdit {
    BulkEdit {
        method: "reprocess",
        action: BulkAction::ReadAgain,
        trigger: Trigger::ApiUpload,
    }
}

fn media(importer: &Importer) -> MediaStore {
    MediaStore::open(&importer.path("media")).unwrap()
}

fn trash(importer: &Importer) -> Trash {
    let old_files = importer.settings.old_files.clone();
    Trash::new(
        importer.test.archive.clone(),
        media(importer),
        None,
        old_files,
    )
}

async fn add(
    importer: &Importer,
    working: &Working,
    content: &str,
    target: impl Into<ImportTarget>,
) -> i64 {
    let system = Actor::system();
    let task = working.upload(&system, "a.txt", content.as_bytes(), target);
    let record = importer.end_of(&task.await.unwrap()).await;
    assert_eq!(record.status, "success", "{record:?}");
    record.result["document_id"].as_i64().unwrap()
}

async fn change(importer: &Importer, id: i64, input: DocumentInput) {
    let system = Actor::system();
    let document = importer.test.archive.open::<Document>(&system, id).await;
    let details = (DocumentDetails::default(), false);
    let sharing = SharingInput::default();
    let changed = document.unwrap().change(&input, &sharing, details).await;
    changed.unwrap();
}

async fn text(importer: &Importer, id: i64) -> String {
    importer.document(&Actor::system(), id).await.content
}

/// The task of a request, and the ones of its documents.
async fn read(importer: &Importer, user: i64, ids: &[i64]) -> (String, Vec<String>) {
    let actor = importer.test.actor(user).await;
    let before: BTreeSet<_> = importer
        .records()
        .await
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let selection = DocumentSelection::Ids(ids.into());
    let archive = &importer.test.archive;
    let task = archive
        .start_bulk_edit(&actor, &selection, &again())
        .await
        .unwrap();
    let record = importer.end_of(&task).await;
    assert_eq!(record.status, "success", "{record:?}");
    let records = importer.records().await.into_iter().map(|(id, _)| id);
    let new = records.filter(|id| !before.contains(id) && *id != task);
    let new: Vec<_> = new.collect();
    assert_eq!(new.len(), ids.len());
    (task, new)
}

async fn ends(importer: &Importer, tasks: &[String]) -> Vec<Record> {
    let mut records = Vec::new();
    for task in tasks {
        records.push(importer.end_of(task).await);
    }
    records
}

/// What is at the place of a thumbnail.
fn thumbnail(importer: &Importer, id: i64) -> Option<Identity> {
    media(importer).identity(Folder::Thumbnails, &format!("{id:07}.webp"))
}

fn original(importer: &Importer, id: i64) -> PathBuf {
    importer.path(&format!("media/documents/originals/{id:07}.txt"))
}

/// Nobody has to do anything with files anymore.
async fn has_no_notes(importer: &Importer) {
    let query = Query::select()
        .columns(["file_id", "note"].map(Alias::new))
        .from(Alias::new("depaper_unfinished_removals"))
        .take();
    let mut notes: Vec<(i64, String)> = Vec::new();
    // The task ends a moment before the thumbnail is at its place.
    for _ in 0..200 {
        let mut connection = importer.test.database.connection().await.unwrap();
        notes = connection.fetch_all(&query).await.unwrap();
        if notes.is_empty() {
            return;
        }
        drop(connection);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{notes:?}");
}

/// A program that waits before it draws a picture while a file is there. The names of
/// files come from another process, and that one does not wait.
struct Pause {
    waits: PathBuf,
    is_there: PathBuf,
}

impl Pause {
    fn new(importer: &mut Importer) -> Self {
        let (waits, is_there) = (importer.path("wait"), importer.path("waits"));
        let script = format!(
            "case \"$*\" in *file-names*) ;; *)\n\
             if [ -e '{0}' ]; then echo > '{1}'; while [ -e '{0}' ]; do sleep 0.05; done; fi;; esac",
            waits.display(),
            is_there.display(),
        );
        importer.before_programs(&script);
        Self { waits, is_there }
    }

    fn begin(&self) {
        let _ = fs::remove_file(&self.is_there);
        fs::write(&self.waits, "").unwrap();
    }

    async fn is_reached(&self) {
        for _ in 0..600 {
            if self.is_there.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("nobody draws a picture");
    }

    fn end(&self) {
        fs::remove_file(&self.waits).unwrap();
    }
}

on_every_system! {
    async fn revoked_readings_stay_out_of_the_queue_after_a_restart(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (user, _) = test.user("reader", &["view_paperlesstask", "change_paperlesstask"]).await;
        let archive = &test.archive;
        let mut connection = test.database.connection().await.unwrap();
        let readings = vec![NewTask {
            kind: TaskKind::ReprocessDocument,
            trigger: Trigger::Manual,
            owner: Some(user),
            input: Map::new(),
            private_input: Some(json!({"document": 1}).to_string()),
        }; 1000];
        depaper_tasks::add_all(&mut connection, &readings).await.unwrap();
        drop(connection);
        let actor = test.actor(user).await;
        assert_eq!(archive.cancel_tasks(&actor, None, false).await.unwrap(), 1000);
        let working = importer.start().await;
        let document = add(&importer, &working, "A new file", ImportValues::default()).await;
        assert_eq!(text(&importer, document).await, "A new file");
        working.stop().await;
        let working = importer.start().await;
        let records = importer.records().await;
        assert_eq!(records.iter().filter(|(_, row)| row.status == "revoked").count(), 1000);
        assert_eq!(records.len(), 1001);
        working.stop().await;
    }

    async fn a_document_gets_the_text_of_its_file_again(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let mut anna = reader(test, "anna", &EDITOR).await;
        let working = importer.start().await;
        let first = add(&importer, &working, "the first text", ImportValues::default()).await;
        let second = add(&importer, &working, "the second text", ImportValues::default()).await;
        let corrected = DocumentInput {
            content: Some("corrected by hand".into()),
            ..Default::default()
        };
        change(&importer, first, corrected).await;
        let before = importer.document(&Actor::system(), first).await;
        let pictures = [first, second].map(|id| thumbnail(&importer, id).unwrap());
        let files = importer.files("media");
        test.search_updates().await;
        anna.heard(test).await;

        let (task, tasks) = read(&importer, anna.user, &[first, second]).await;
        let record = importer.record(&task).await;
        assert_eq!((record.trigger.as_str(), record.owner), ("api_upload", Some(anna.user)));
        assert_eq!(record.result, json!({ "document_count": 2, "operation": "reprocess" }));
        for (record, id) in ends(&importer, &tasks).await.into_iter().zip([first, second]) {
            assert_eq!((record.status.as_str(), record.trigger.as_str()), ("success", "manual"));
            assert_eq!((record.owner, record.private_input), (Some(anna.user), None));
            assert_eq!(record.result, json!({ "document_id": id }));
        }

        has_no_notes(&importer).await;

        // Only the text is another one. The time of the last change is about people.
        let after = importer.document(&Actor::system(), first).await;
        assert_eq!(after.content, "the first text");
        assert_eq!(Document { content: before.content.clone(), ..after }, before);
        assert_eq!(text(&importer, second).await, "the second text");
        assert_eq!(importer.files("media"), files);
        assert_eq!(importer.original(first).await.1, b"the first text");
        for (id, before) in [first, second].into_iter().zip(pictures) {
            assert_ne!(thumbnail(&importer, id).unwrap(), before, "{id}");
        }

        // The text of the person is not lost.
        let history = test.history(first).await;
        let last = history.last().unwrap();
        let change = json!({ "content": ["corrected by hand", "the first text"] });
        assert_eq!((last.action.as_str(), last.actor_id), ("update", None));
        assert_eq!(last.changes(), change);
        // Nothing has changed here, so the history says nothing.
        assert_eq!(test.history(second).await.len(), 1);
        // The index has the text already.
        assert_eq!(test.search_updates().await, [first]);
        let heard = anna.heard(test).await;
        for id in [first, second] {
            let is_about = |message: &LiveMessage| {
                matches!(message, LiveMessage::DocumentChanged { id: changed, .. } if *changed == id)
            };
            // Once for the text, and once when the thumbnail is at its place. If this is
            // the same moment, one message is enough.
            let count = heard.iter().filter(|message| is_about(message)).count();
            assert!([1, 2].contains(&count), "{id}: {heard:?}");
        }
        working.stop().await;
    }

    async fn the_newest_version_counts(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let (user, _) = importer.test.user("anna", &EDITOR).await;
        let working = importer.start().await;
        let id = add(&importer, &working, "the old version", ImportValues::default()).await;
        let target = ImportTarget::Version { document: id, label: None };
        let version = add(&importer, &working, "the new version", target).await;
        let old = thumbnail(&importer, id).unwrap();
        let corrected = DocumentInput { content: Some("corrected".into()), ..Default::default() };
        change(&importer, id, corrected).await;
        let new = thumbnail(&importer, version).unwrap();

        let (_, tasks) = read(&importer, user, &[id]).await;
        assert_eq!(ends(&importer, &tasks).await[0].status, "success");
        has_no_notes(&importer).await;
        assert_eq!(text(&importer, id).await, "the new version");
        assert_eq!(thumbnail(&importer, id).unwrap(), old);
        assert_ne!(thumbnail(&importer, version).unwrap(), new);
        working.stop().await;
    }

    async fn a_document_that_nobody_can_read_stays_as_it_is(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        // The administrator has turned these files off after their import.
        importer.settings.takes_office_files = false;
        let test = &importer.test;
        let (user, _) = test.user("anna", &EDITOR).await;
        let working = importer.start().await;
        let mut ids = Vec::new();
        for number in 0..5 {
            let content = format!("the text {number}");
            ids.push(add(&importer, &working, &content, ImportValues::default()).await);
        }
        let [fine, gone, other, unknown, removed] = ids[..] else { unreachable!() };
        fs::remove_file(original(&importer, gone)).unwrap();
        fs::write(original(&importer, other), "something that nobody knows").unwrap();
        let sql = "UPDATE depaper_document_files SET mime_type = 'application/msword' WHERE id =";
        test.sql(&format!("{sql} {unknown}")).await;
        // The type decides the usual ending.
        let letter = original(&importer, unknown);
        fs::rename(&letter, letter.with_extension("doc")).unwrap();
        // The task of the request comes first, and then somebody deletes a document.
        working.stop().await;
        let actor = test.actor(user).await;
        let selection = DocumentSelection::Ids(ids.clone());
        let task = test.archive.start_bulk_edit(&actor, &selection, &again()).await.unwrap();
        let files = importer.files("media");
        let working = importer.start().await;
        importer.end_of(&task).await;
        test.archive.move_to_trash(&Actor::system(), removed).await.unwrap();

        let mut ended = Vec::new();
        for (id, _) in importer.records().await {
            let record = importer.end_of(&id).await;
            if record.trigger == "manual" {
                ended.push(record);
            }
        }
        // Whoever reads the last one can be faster than the trash.
        for (record, (id, words)) in ended.iter().zip([
            (fine, None),
            (gone, Some("The original is not at its place in the media folder")),
            // Without an old installation, a person can change a file by hand.
            (other, None),
            (unknown, Some("application/msword")),
        ]) {
            let Some(words) = words else {
                assert_eq!(record.status, "success", "{record:?}");
                continue;
            };
            assert_eq!(record.status, "failure", "{record:?}");
            assert_eq!(record.result["document_id"], id);
            let message = record.message();
            assert!(message.starts_with("The document stays as it was. "), "{message}");
            assert!(message.contains(words), "{message}");
            // Nobody learns where the server has its files.
            assert!(!message.contains(importer.folder.path().to_str().unwrap()), "{message}");
        }
        assert_eq!(ended.len(), 5);
        has_no_notes(&importer).await;
        assert_eq!(importer.files("media"), files);
        assert_eq!(text(&importer, other).await, "something that nobody knows");
        for (number, id) in [(0, fine), (1, gone), (3, unknown)] {
            assert_eq!(text(&importer, id).await, format!("the text {number}"));
        }
        assert_eq!(fs::read(original(&importer, other)).unwrap(), b"something that nobody knows");
        has_no_notes(&importer).await;

        // The disk is not mounted anymore. No single document is the reason, so a
        // command ends.
        let (there, away) = (importer.path("media/documents/originals"), importer.path("away"));
        fs::rename(&there, &away).unwrap();
        let (_, tasks) = read(&importer, user, &[fine]).await;
        let record = ends(&importer, &tasks).await.remove(0);
        assert_eq!(record.status, "failure", "{record:?}");
        assert!(record.message().contains("perhaps its disk is not mounted"), "{record:?}");
        let (renewals, stop) = (Renewals::new(working.imports.clone()), Stop::new());
        let all = renewals.read_all(ids, WhatAgain::Everything, 1, &stop, |_| ());
        let error = all.await.unwrap_err();
        assert!(matches!(error, Error::MediaMissing { .. }), "{error:?}");
        fs::rename(&away, &there).unwrap();
        assert_eq!(text(&importer, fine).await, "the text 0");
        working.stop().await;
    }

    /// Reading takes long, and everybody can work with the document meanwhile.
    async fn a_document_that_changes_meanwhile_gets_nothing_wrong(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let pause = Pause::new(&mut importer);
        importer.at_once = 2;
        importer.settings.names = FileNames {
            template: Some("{{ title }}".into()),
            removes_missing: false,
        };
        let test = &importer.test;
        let (user, _) = test.user("anna", &EDITOR).await;
        let working = importer.start().await;
        let system = Actor::system();
        for step in ["name", "text", "version", "trash", "gone", "file"] {
            let values = ImportValues { title: Some(step.into()), ..Default::default() };
            let content = format!("a text for {step}");
            let id = add(&importer, &working, &content, values).await;
            let place = importer.path(&format!("media/documents/originals/{step}.txt"));
            pause.begin();
            let (_, tasks) = read(&importer, user, &[id]).await;
            pause.is_reached().await;
            let corrected = DocumentInput {
                content: Some("corrected meanwhile".into()),
                ..Default::default()
            };
            match step {
                "name" => {
                    let input = DocumentInput { title: Some("other".into()), ..Default::default() };
                    change(&importer, id, input).await;
                    let moves = Moves::new(working.imports.clone());
                    moves.rename_all(|_, _| ()).await.unwrap();
                    assert!(!place.exists());
                }
                "text" => change(&importer, id, corrected).await,
                "version" => {
                    // The import of the new version waits for the picture too.
                    let version = NewFile::default().insert_version(&test.database, id).await;
                    assert_ne!(version, id);
                }
                "trash" | "gone" => {
                    test.archive.move_to_trash(&system, id).await.unwrap();
                    if step == "gone" {
                        trash(&importer).empty(&system, Some(&[id])).await.unwrap();
                    }
                }
                _ => fs::write(&place, "another file").unwrap(),
            }
            let files = importer.files("media");
            pause.end();
            let record = ends(&importer, &tasks).await.remove(0);
            // The task ends a moment before its files have their places.
            has_no_notes(&importer).await;
            assert_eq!(importer.files("media"), files, "{step}");
            let words = match step {
                "name" => {
                    assert_eq!(record.status, "success", "{record:?}");
                    assert_eq!(text(&importer, id).await, content);
                    continue;
                }
                "text" => "Somebody has written another text while Depaper read the document",
                "version" => "It got a new version meanwhile",
                "trash" | "gone" => "The document is in the trash or removed",
                _ => "Somebody changed the document or its file",
            };
            assert_eq!(record.status, "failure", "{step}: {record:?}");
            assert!(record.message().contains(words), "{}", record.message());
            if step == "text" {
                assert_eq!(text(&importer, id).await, "corrected meanwhile");
            }
        }
        working.stop().await;
    }

    async fn an_interrupted_reading_starts_again(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let pause = Pause::new(&mut importer);
        let (user, _) = importer.test.user("anna", &EDITOR).await;
        let working = importer.start().await;
        let id = add(&importer, &working, "a text", ImportValues::default()).await;
        let corrected = DocumentInput { content: Some("corrected".into()), ..Default::default() };
        change(&importer, id, corrected).await;
        let files = importer.files("media");
        pause.begin();
        let (_, tasks) = read(&importer, user, &[id]).await;
        pause.is_reached().await;
        working.stop().await;
        // The end of the server is no attempt, so the same task waits.
        let record = importer.record(&tasks[0]).await;
        assert_eq!((record.status.as_str(), record.attempt), ("pending", 1), "{record:?}");
        assert_eq!(text(&importer, id).await, "corrected");
        assert_eq!(importer.files("media"), files);

        pause.end();
        let working = importer.start().await;
        let record = ends(&importer, &tasks).await.remove(0);
        assert_eq!((record.status.as_str(), record.attempt), ("success", 1), "{record:?}");
        has_no_notes(&importer).await;
        assert_eq!(text(&importer, id).await, "a text");
        assert_eq!(importer.files("scratch"), [""; 0]);
        working.stop().await;
    }

    /// The server was killed after the transaction of a reading: the new thumbnail waits
    /// beside the old one, and an old archive file has to go.
    async fn a_later_run_ends_what_a_reading_has_left(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let (system, folder) = (Actor::system(), importer.path("media/documents"));
        for step in ["start", "deleted", "deleted after the rename"] {
            let id = add(&importer, &working, &format!("a text for {step}"), ImportValues::default()).await;
            let place = folder.join(format!("depaper-thumbnails/{id:07}.webp"));
            let waiting = place.with_extension("new.webp");
            let old = folder.join(format!("archive/{id:07}.pdf"));
            // Any other picture will do.
            let picture = depaper_processing::neutral_thumbnail().webp;
            assert_ne!(fs::read(&place).unwrap(), picture);
            fs::write(&waiting, &picture).unwrap();
            fs::create_dir_all(old.parent().unwrap()).unwrap();
            fs::write(&old, "the old archive file").unwrap();
            let media = media(&importer);
            let known = |folder, name: String| {
                let (identity, checksum) = media.read_identity(folder, &name).unwrap();
                json!({ "identity": identity.as_str(), "checksum": checksum })
            };
            let new = known(Folder::Thumbnails, format!("{id:07}.new.webp"));
            let mut file = known(Folder::ArchiveFiles, format!("{id:07}.pdf"));
            file["folder"] = "archive".into();
            file["path"] = format!("{id:07}.pdf").into();
            // It was the first thumbnail of Depaper itself, and it has its place already.
            let of_the_old_program = folder.join(format!("thumbnails/{id:07}.webp"));
            if step == "deleted after the rename" {
                fs::create_dir_all(of_the_old_program.parent().unwrap()).unwrap();
                fs::rename(&place, &of_the_old_program).unwrap();
                fs::rename(&waiting, &place).unwrap();
                let sql = "UPDATE depaper_document_files SET has_own_thumbnail = false WHERE id =";
                test.sql(&format!("{sql} {id}")).await;
            }
            let note = json!({ "files": [file], "renewal": { "thumbnail": new } });
            test.sql(&format!(
                "INSERT INTO depaper_unfinished_removals (file_id, note) VALUES ({id}, '{note}')"
            )).await;
            if step != "start" {
                test.archive.move_to_trash(&system, id).await.unwrap();
                trash(&importer).empty(&system, Some(&[id])).await.unwrap();
                assert!(!place.exists() && !of_the_old_program.exists(), "{step}");
            } else {
                Renewals::new(working.imports.clone()).finish().await;
                assert_eq!(fs::read(&place).unwrap(), picture);
                let version = test.archive.stored_version(&system, id, Some(id)).await.unwrap();
                let loaded = media.load(Folder::Thumbnails, &format!("{id:07}.webp")).unwrap();
                let check = version.check_loaded(Folder::Thumbnails, &loaded);
                assert_eq!(check, depaper_core::FileCheck::Known);
            }
            has_no_notes(&importer).await;
            assert!(!waiting.exists() && !old.exists(), "{step}");
        }
        working.stop().await;
    }

    /// An older database came back without the end of a removal. A reading keeps the
    /// files that this old note names.
    async fn a_note_about_a_removal_never_becomes_one_about_a_reading(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let id = add(&importer, &working, "a text", ImportValues::default()).await;
        let other = importer.path("media/documents/originals/Other.txt");
        fs::write(&other, "of the removed document").unwrap();
        let (identity, checksum) = media(&importer).read_identity(Folder::Originals, "Other.txt").unwrap();
        let note = json!({ "files": [{
            "folder": "originals", "path": "Other.txt",
            "identity": identity.as_str(), "checksum": checksum,
        }]});
        importer.test.sql(&format!(
            "INSERT INTO depaper_unfinished_removals (file_id, note) VALUES ({id}, '{note}')"
        )).await;
        let (renewals, stop) = (Renewals::new(working.imports.clone()), Stop::new());
        let counts = renewals.read_all(vec![id], WhatAgain::Everything, 1, &stop, |_| ());
        assert_eq!(counts.await.unwrap().done, 1);
        has_no_notes(&importer).await;
        assert_eq!(fs::read(&other).unwrap(), b"of the removed document");
        assert!(original(&importer, id).exists());
        working.stop().await;
    }

    async fn only_the_last_attempt_counts_for_a_request(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let id = add(&importer, &working, "a text", ImportValues::default()).await;
        working.stop().await;
        let task = NewTask {
            kind: TaskKind::ReprocessDocument,
            trigger: Trigger::Manual,
            owner: None,
            input: Map::from_iter([("parent_task_id".to_owned(), json!("request"))]),
            private_input: Some(json!({"document": id, "read_by": 1}).to_string()),
        };
        let mut transaction = importer.test.database.begin().await.unwrap();
        let first = depaper_tasks::add(&mut transaction, &task).await.unwrap();
        transaction.commit().await.unwrap();
        importer.test.sql(&format!(
            "UPDATE depaper_tasks SET status = 'started', \
             claimed_by = '0b0f7f2e-5a0e-4a52-9d0c-6f1f6a0f3c11' WHERE id = {}", first.id
        )).await;
        let working = importer.start().await;
        let record = importer.end_of(&first.task_id).await;
        let next = record.result["next_task_id"].as_str().unwrap();
        assert_eq!(importer.end_of(next).await.status, "success");
        let query = Query::select()
            .columns(["task_id", "parent_task_id"].map(Alias::new))
            .from(Alias::new("depaper_tasks"))
            .take();
        let mut connection = importer.test.database.connection().await.unwrap();
        let rows: Vec<(String, Option<String>)> = connection.fetch_all(&query).await.unwrap();
        drop(connection);
        let readings: Vec<_> = rows.into_iter().filter(|(_, parent)| parent.is_some()).collect();
        assert_eq!(readings, [(next.to_owned(), Some("request".to_owned()))]);
        working.stop().await;
    }

    /// The disk with the originals hangs, and somebody starts the server again and
    /// again. The document is not the reason.
    async fn an_attempt_without_the_original_does_not_count(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let unread = add(&importer, &working, "a text", ImportValues::default()).await;
        let read = add(&importer, &working, "another text", ImportValues::default()).await;
        working.stop().await;
        let mut tasks = Vec::new();
        for input in [json!({"document": unread}), json!({"document": read, "read_by": 3})] {
            let task = NewTask {
                kind: TaskKind::ReprocessDocument,
                trigger: Trigger::Manual,
                owner: None,
                input: Map::new(),
                private_input: Some(input.to_string()),
            };
            let mut transaction = importer.test.database.begin().await.unwrap();
            tasks.push(depaper_tasks::add(&mut transaction, &task).await.unwrap().task_id);
            transaction.commit().await.unwrap();
        }
        // The server that had them is gone.
        importer.test.sql(
            "UPDATE depaper_tasks SET status = 'started', attempt = 3, \
             claimed_by = '0b0f7f2e-5a0e-4a52-9d0c-6f1f6a0f3c11' WHERE kind = 'reprocess_document'"
        ).await;
        let working = importer.start().await;
        let records = ends(&importer, &tasks).await;
        assert_eq!((&*records[0].status, records[0].attempt), ("success", 3), "{records:?}");
        assert_eq!((&*records[1].status, records[1].attempt), ("failure", 3), "{records:?}");
        assert!(records[1].message().contains("The server ended 3 times"), "{records:?}");
        working.stop().await;
    }

    async fn a_command_reads_the_documents_that_it_should(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let mut ids = Vec::new();
        for number in 0..6 {
            let content = format!("the text {number}");
            ids.push(add(&importer, &working, &content, ImportValues::default()).await);
        }
        let test = &importer.test;
        let has_archive = |id: i64| format!(
            "UPDATE depaper_document_files SET archive_path = '{id}.pdf', \
             archive_path_key = {id} WHERE id = {id}"
        );
        test.sql(&has_archive(ids[1])).await;
        test.sql(&has_archive(ids[2])).await;
        let lost = "UPDATE depaper_document_files SET lost_files = 'archive' WHERE id =";
        test.sql(&format!("{lost} {}", ids[2])).await;
        let system = Actor::system();
        test.archive.move_to_trash(&system, ids[3]).await.unwrap();
        let renewals = Renewals::new(working.imports.clone());
        let unread = async |document, without_archive| {
            renewals.unread(Unread { document, without_archive }).await.unwrap()
        };
        assert_eq!(unread(None, true).await, [ids[0], ids[2], ids[4], ids[5]]);
        let all = [ids[0], ids[1], ids[2], ids[4], ids[5]];
        assert_eq!(unread(None, false).await, all);
        assert_eq!(unread(Some(ids[1]), true).await, [0; 0]);
        assert_eq!(unread(Some(ids[1]), false).await, [ids[1]]);
        assert_eq!(unread(Some(ids[3]), false).await, [0; 0]);
        assert_eq!(unread(Some(99_999), false).await, [0; 0]);

        // One document that cannot be read does not end the others.
        fs::remove_file(original(&importer, ids[4])).unwrap();
        let corrected = DocumentInput { content: Some("corrected".into()), ..Default::default() };
        change(&importer, ids[5], corrected).await;
        let before = all.map(|id| thumbnail(&importer, id));
        let tasks = importer.records().await.len();
        let shown = Mutex::new(Vec::new());
        let show = |done: usize| shown.lock().unwrap().push(done);
        let stop = Stop::new();
        let counts = renewals.read_all(all.into(), WhatAgain::Thumbnail, 2, &stop, show);
        let counts = counts.await.unwrap();
        assert_eq!(counts, ReadCounts { done: 4, failed: 1, is_stopped: false });
        assert_eq!(shown.lock().unwrap().last(), Some(&5));
        for (id, before) in all.into_iter().zip(before) {
            assert_eq!(thumbnail(&importer, id) == before, id == ids[4], "{id}");
        }
        assert_eq!(text(&importer, ids[5]).await, "corrected");
        let counts = renewals.read_all(vec![ids[5]], WhatAgain::Everything, 1, &stop, |_| ());
        assert_eq!(counts.await.unwrap().done, 1);
        assert_eq!(text(&importer, ids[5]).await, "the text 5");
        assert_eq!(importer.records().await.len(), tasks);
        has_no_notes(&importer).await;

        let is_over = Stop::new();
        is_over.stop();
        let counts = renewals.read_all(all.into(), WhatAgain::Everything, 2, &is_over, |_| ());
        let counts = counts.await.unwrap();
        assert_eq!(counts, ReadCounts { done: 0, failed: 0, is_stopped: true });
        working.stop().await;
    }

    async fn the_old_program_keeps_its_files(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let working = importer.start().await;
        let id = add(&importer, &working, "a text", ImportValues::default()).await;
        working.stop().await;
        let test = &importer.test;
        // As a takeover leaves it: paperless-ngx has the thumbnail.
        let folder = importer.path("media/documents");
        let name = format!("{id:07}.webp");
        let old = folder.join("thumbnails").join(&name);
        fs::create_dir_all(old.parent().unwrap()).unwrap();
        fs::rename(folder.join("depaper-thumbnails").join(&name), &old).unwrap();
        test.sql("UPDATE depaper_installation SET takeover = 'finished'").await;
        test.sql("UPDATE depaper_document_files SET has_own_thumbnail = false").await;
        let picture = fs::read(&old).unwrap();
        importer.settings.old_files = Some(OldFiles::new(|files: Vec<FilePlace>| async move {
            Ok(files.into_iter().filter(|(folder, _)| *folder == Folder::OldThumbnails).collect())
        }));
        let working = importer.start().await;
        let renewals = Renewals::new(working.imports.clone());
        for _ in 0..2 {
            let stop = Stop::new();
            let counts = renewals.read_all(vec![id], WhatAgain::Everything, 1, &stop, |_| ());
            assert_eq!(counts.await.unwrap().done, 1);
            assert_eq!(fs::read(&old).unwrap(), picture);
            assert!(folder.join("depaper-thumbnails").join(&name).exists());
        }
        // The old program could have written another file over the original.
        let content = fs::read(original(&importer, id)).unwrap();
        fs::write(original(&importer, id), "a secret of somebody else").unwrap();
        let stop = Stop::new();
        let counts = renewals.read_all(vec![id], WhatAgain::Everything, 1, &stop, |_| ());
        assert_eq!(counts.await.unwrap(), ReadCounts { done: 0, failed: 1, is_stopped: false });
        assert_eq!(text(&importer, id).await, "a text");
        fs::write(original(&importer, id), content).unwrap();
        let system = Actor::system();
        let version = importer.test.archive.stored_version(&system, id, Some(id)).await.unwrap();
        let depaper_core::Location::At(place, _) = version.thumbnail() else { panic!("lost") };
        assert_eq!(place, Folder::Thumbnails);

        // The old data is gone, so nobody needs the old thumbnail anymore.
        importer.settings.old_files = None;
        importer.test.sql("UPDATE depaper_installation SET takeover = 'none'").await;
        trash(&importer).finish().await;
        assert!(!old.exists());
        assert!(folder.join("depaper-thumbnails").join(&name).exists());
        has_no_notes(&importer).await;
        working.stop().await;
    }
}

/// Somebody deletes the document after the note about its new files, and before they
/// belong to it.
#[tokio::test]
async fn a_document_that_goes_between_two_steps_gets_nothing() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let importer = Importer::new(database).await;
    let working = importer.start().await;
    let id = add(&importer, &working, "a text", ImportValues::default()).await;
    let corrected = DocumentInput {
        content: Some("corrected".into()),
        ..Default::default()
    };
    change(&importer, id, corrected).await;
    let files = importer.files("media");
    let picture =
        fs::read(importer.path(&format!("media/documents/depaper-thumbnails/{id:07}.webp")))
            .unwrap();
    let test = &importer.test;
    test.sql(&format!(
        "CREATE TRIGGER go AFTER INSERT ON depaper_unfinished_removals BEGIN \
         UPDATE depaper_documents SET deleted_at = 1 WHERE id = {id}; END"
    ))
    .await;
    let (renewals, stop) = (Renewals::new(working.imports.clone()), Stop::new());
    let counts = renewals.read_all(vec![id], WhatAgain::Everything, 1, &stop, |_| ());
    assert_eq!(counts.await.unwrap().failed, 1);
    test.sql("DROP TRIGGER go").await;
    has_no_notes(&importer).await;
    test.sql("UPDATE depaper_documents SET deleted_at = NULL")
        .await;
    assert_eq!(text(&importer, id).await, "corrected");
    assert_eq!(importer.files("media"), files);
    let now = importer.path(&format!("media/documents/depaper-thumbnails/{id:07}.webp"));
    assert_eq!(fs::read(now).unwrap(), picture);
    working.stop().await;
}

/// Whoever may only look at documents starts nothing.
#[tokio::test]
async fn the_rights_are_the_ones_for_a_change() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let importer = Importer::new(database).await;
    let test = &importer.test;
    let (anna, _) = test.user("anna", &EDITOR).await;
    let (ben, _) = test.user("ben", &["view_document"]).await;
    let owned = NewDocument {
        owner: Some(ben),
        ..Default::default()
    };
    let id = owned.insert(&test.database).await;
    for user in [anna, ben] {
        let actor = test.actor(user).await;
        let selection = DocumentSelection::Ids(vec![id]);
        let edit = again();
        let started = test.archive.start_bulk_edit(&actor, &selection, &edit);
        let error = started.await.unwrap_err();
        // The first one cannot see it, and learns nothing about it.
        let is_right = match user == anna {
            true => matches!(error, Error::Invalid(_)),
            false => matches!(error, Error::Forbidden(_)),
        };
        assert!(is_right, "{error:?}");
    }
    assert!(importer.records().await.is_empty());
}
