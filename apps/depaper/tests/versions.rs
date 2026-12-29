//! A new version of a document: what changes, what stays, and what happens if
//! the document is not there anymore when the file arrives.
//!
//! `crates/core/tests/versions.rs` is about the versions that are there.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use std::collections::BTreeMap;
use std::fs;
use std::time::{Duration, SystemTime};

use common::live::reader;
use common::{HistoryEntry, TestDatabase, named};
use depaper_core::{
    Actor, Correspondent, Date, Document, DocumentInput, Error, ImportTarget, ImportValues,
    LiveMessage, Month, SharingInput, Tag, TagInput, Trash, User, UserInput,
};
use depaper_storage::MediaStore;
use importer::{Importer, Record, Working, upload};
use serde_json::{Value, json};

const USER: [&str; 4] = [
    "add_document",
    "view_document",
    "change_document",
    "delete_document",
];

fn version_of(document: i64, label: Option<&str>) -> ImportTarget {
    ImportTarget::Version {
        document,
        label: label.map(Into::into),
    }
}

fn owned_by(actor: &Actor) -> ImportValues {
    ImportValues {
        owner_id: actor.user_id(),
        ..Default::default()
    }
}

fn trash(importer: &Importer) -> Trash {
    let media = MediaStore::open(&importer.path("media")).unwrap();
    Trash::new(importer.test.archive.clone(), media, None, None)
}

/// Waits for the end of an import, and returns the number of its file.
async fn number_of(importer: &Importer, task: &str) -> i64 {
    let record = importer.end_of(task).await;
    assert_eq!(record.status, "success", "{record:?}");
    record.result["document_id"].as_i64().unwrap()
}

async fn add(
    importer: &Importer,
    working: &Working,
    actor: &Actor,
    content: &str,
    target: impl Into<ImportTarget>,
) -> i64 {
    let task = working.upload(actor, "a.txt", content.as_bytes(), target);
    number_of(importer, &task.await.unwrap()).await
}

/// The names and the contents of all files in the media folder, with the time
/// of their last change.
fn media(importer: &Importer) -> BTreeMap<String, (Vec<u8>, SystemTime)> {
    let names = importer.files("media").into_iter();
    let read = |name: String| {
        let path = importer.path("media").join(&name);
        let time = fs::metadata(&path).unwrap().modified().unwrap();
        (name, (fs::read(path).unwrap(), time))
    };
    names.map(read).collect()
}

/// The numbers of the versions, the newest one first.
async fn numbers(importer: &Importer, document: i64) -> Vec<i32> {
    let document = importer.document(&Actor::system(), document).await;
    let versions = document.versions.iter();
    versions.map(|version| version.version_number).collect()
}

/// The file of a refused version is still there, and nothing else is left.
fn is_kept(importer: &Importer, record: &Record, content: &str) {
    assert_eq!(record.status, "failure", "{record:?}");
    let message = record.message();
    assert!(
        message.contains("The document cannot get this version."),
        "{message}"
    );
    assert_eq!(
        fs::read(importer.kept_file(record)).unwrap(),
        content.as_bytes()
    );
}

on_every_system! {
    async fn a_new_version_changes_only_the_file(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (user, _) = test.user("ada", &[&USER[..], &["view_tag", "view_correspondent"]].concat()).await;
        let actor = test.actor(user).await;
        let inbox = TagInput {
            label: named("inbox"),
            is_inbox_tag: Some(true),
            ..Default::default()
        };
        let inbox = test.create::<Tag>(inbox).await.object.label.id;
        let paid = test.tag("paid", None).await;
        let bank = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let working = importer.start().await;
        let values = ImportValues {
            title: Some("Contract".into()),
            created: Date::from_calendar_date(2019, Month::May, 6).ok(),
            correspondent_id: Some(bank),
            archive_serial_number: Some(12),
            tags: vec![paid],
            ..owned_by(&actor)
        };
        let task = working.upload(&actor, "draft.txt", b"about a walrus", values).await.unwrap();
        let document = number_of(&importer, &task).await;
        // Without its inbox tag, the document is done.
        let mut tags = importer.document(&actor, document).await.tags;
        tags.retain(|tag| *tag != inbox);
        let done = DocumentInput { tags: Some(tags), ..Default::default() };
        let opened = test.archive.open::<Document>(&test.system, document).await.unwrap();
        opened.change(&done, &SharingInput::default(), Default::default()).await.unwrap();
        let before = importer.document(&actor, document).await;
        let files = media(&importer);
        test.search_updates().await;

        let target = version_of(document, Some(" signed "));
        let task = working.upload(&actor, "final.txt", b"about a heron", target).await.unwrap();
        let record = importer.end_of(&task).await;
        let version = number_of(&importer, &task).await;
        assert_eq!((record.owner, record.private_input), (Some(user), None));
        assert_ne!(version, document);

        let after = importer.document(&actor, document).await;
        assert_eq!((after.current_file_id, &*after.content), (version, "about a heron"));
        let versions: Vec<_> = after.versions.iter().map(|found| {
            (found.id, found.version_number, found.version_label.as_deref())
        }).collect();
        assert_eq!(versions, [(version, 1, Some("signed")), (document, 0, None)]);
        assert!(after.modified_at > before.modified_at);
        assert_eq!(after.versions[1], before.versions[0]);
        // Everything else is as before.
        let expected = depaper_core::Document {
            current_file_id: after.current_file_id,
            content: after.content.clone(),
            modified_at: after.modified_at,
            page_count: after.page_count,
            versions: after.versions.clone(),
            ..before
        };
        assert_eq!(after, expected);
        assert_eq!(test.search_updates().await, [document]);
        let changes: Vec<_> = test.history(document).await.iter()
            .map(|entry: &HistoryEntry| (entry.actor_id, entry.changes())).collect();
        assert_eq!(changes.last().unwrap(), &(Some(user), json!({"Version Added": ["None", version]})));

        // No file of the older version has changed, and the new one has its own.
        let mut now = media(&importer);
        for (name, file) in &files {
            assert_eq!(now.remove(name).as_ref(), Some(file), "{name}");
        }
        let original = format!("documents/originals/{document:07}_v2.txt");
        assert_eq!(now.remove(&original).unwrap().0, b"about a heron");
        let thumbnail = format!("documents/depaper-thumbnails/{version:07}.webp");
        assert!(now.remove(&thumbnail).is_some());
        assert!(now.is_empty(), "{:?}", now.keys());
        assert!(importer.is_tidy().await);
        assert_eq!(importer.files("data"), [""; 0]);
        working.stop().await;
    }

    /// The numbers of the versions never come back, and an older version that is
    /// restored does not become the newest one.
    async fn a_number_is_never_used_again(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let system = Actor::system();
        let trash = trash(&importer);
        let document = add(&importer, &working, &system, "text 0", ImportValues::default()).await;
        let mut versions = Vec::new();
        for number in 1..=3 {
            let text = format!("text {number}");
            versions.push(add(&importer, &working, &system, &text, version_of(document, None)).await);
        }
        let newest = test.archive.move_version_to_trash(&system, document, versions[2]).await;
        assert_eq!(newest.unwrap(), versions[1]);
        let fourth = add(&importer, &working, &system, "text 4", version_of(versions[0], None)).await;
        assert_eq!(numbers(&importer, document).await, [4, 2, 1, 0]);
        trash.restore(&system, &[versions[2]]).await.unwrap();
        assert_eq!(numbers(&importer, document).await, [4, 3, 2, 1, 0]);
        assert_eq!(importer.document(&system, document).await.content, "text 4");

        // Nothing is left of the newest one, except for its number.
        test.archive.move_version_to_trash(&system, document, fourth).await.unwrap();
        trash.empty(&system, Some(&[fourth])).await.unwrap();
        trash.finish().await;
        let of_fourth = [format!("{fourth:07}"), format!("{document:07}_v5")];
        assert!(!importer.files("media").iter().any(|name| of_fourth.iter().any(|part| name.contains(part))));
        let fifth = add(&importer, &working, &system, "text 5", version_of(document, None)).await;
        assert!(fifth > fourth);
        assert_eq!(numbers(&importer, document).await, [5, 3, 2, 1, 0]);
        working.stop().await;
    }

    async fn a_version_never_follows_a_document_through_a_merge(database: TestDatabase) {
        use depaper_core::{Import, Trigger, VersionMerge};

        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (user, _) = test.user("ada", &USER).await;
        let ada = test.actor(user).await;
        let working = importer.start().await;
        let root = add(&importer, &working, &ada, "kept", owned_by(&ada)).await;
        let other = add(&importer, &working, &ada, "moved", owned_by(&ada)).await;
        working.stop().await;

        let imports = importer.imports();
        let receive = async |bytes: &[u8]| {
            let mut file = imports.receive(&ada, None).await.unwrap();
            file.write(bytes).await.unwrap();
            Import {
                file,
                name: "private.txt".into(),
                trigger: Trigger::WebUi,
                target: version_of(other, None),
            }
        };
        let merge = VersionMerge {
            documents: vec![root, other],
            root,
            label: None,
            trigger: Trigger::WebUi,
        };
        // One worker starts the merge first. A version is already in the
        // queue, and another upload is still sending its bytes.
        let joined = imports.start_version_merge(&ada, &merge).await.unwrap();
        let pending = receive(b"still in transit").await;
        let queued = imports.add_for_document(&ada, receive(b"queued").await).await.unwrap();
        let working = importer.start().await;
        let record = importer.end_of(&joined).await;
        assert_eq!(record.status, "success", "{record:?}");
        let denied = imports.add_for_document(&ada, pending).await;
        assert!(matches!(denied, Err(Error::NotFound)), "{denied:?}");
        is_kept(&importer, &importer.end_of(&queued).await, "queued");
        assert_eq!(numbers(&importer, root).await, [1, 0]);
        assert_eq!(importer.document(&ada, root).await.content, "moved");
        working.stop().await;
    }

    async fn a_document_that_is_gone_gets_no_version(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let system = Actor::system();
        let working = importer.start().await;
        let (user, _) = test.user("ada", &USER).await;
        let ada = test.actor(user).await;
        let mut documents = Vec::new();
        for text in ["in the trash", "removed", "hidden", "later"] {
            documents.push(add(&importer, &working, &ada, text, owned_by(&ada)).await);
        }
        working.stop().await;
        let files = media(&importer);

        // The files arrive while the documents are still there.
        let imports = importer.imports();
        let mut tasks = Vec::new();
        for document in &documents {
            let content = format!("for {document}");
            let task = upload(&imports, &ada, "new.txt", content.as_bytes(), version_of(*document, None));
            tasks.push((task.await.unwrap(), content));
        }
        let [in_trash, removed, hidden, later] = documents[..] else { unreachable!() };
        let trash = trash(&importer);
        test.archive.move_to_trash(&system, removed).await.unwrap();
        trash.empty(&system, None).await.unwrap();
        trash.finish().await;
        test.archive.move_to_trash(&system, in_trash).await.unwrap();
        let (other, _) = test.user("ben", &USER).await;
        let opened = test.archive.open::<depaper_core::Document>(&system, hidden).await.unwrap();
        let share = SharingInput { owner: Some(Some(other)), grants: None };
        opened.change(&Default::default(), &share, Default::default()).await.unwrap();

        let working = importer.start().await;
        for (task, content) in &tasks[..3] {
            is_kept(&importer, &importer.end_of(task).await, content);
        }
        // All three have the same words. They tell nothing about the document.
        let words = async |task: &str| {
            let message = importer.end_of(task).await.message().to_owned();
            message.split_once(" Depaper keeps").unwrap().0.to_owned()
        };
        let first = words(&tasks[0].0).await;
        assert_eq!([words(&tasks[1].0).await, words(&tasks[2].0).await], [&*first, &*first]);
        number_of(&importer, &tasks[3].0).await;
        assert_eq!(numbers(&importer, later).await, [1, 0]);
        assert!(importer.is_tidy().await);
        let now = media(&importer);
        for (name, file) in &files {
            match name.contains(&format!("{removed:07}")) {
                true => assert!(!now.contains_key(name)),
                false => assert_eq!(now.get(name), Some(file)),
            }
        }
        // Two files of the only new version.
        assert_eq!(now.len(), files.len());
        trash.restore(&system, &[in_trash]).await.unwrap();
        assert_eq!(numbers(&importer, in_trash).await, [0]);
        working.stop().await;
    }

    /// Nobody gets a version from an account that cannot sign in anymore, also
    /// not when the task belongs to somebody else.
    async fn the_last_transaction_checks_the_document_again(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let system = Actor::system();
        let working = importer.start().await;
        let (user, _) = test.user("ada", &USER).await;
        let ada = test.actor(user).await;
        let mut documents = Vec::new();
        for text in ["in the trash", "hidden", "no permission"] {
            documents.push(add(&importer, &working, &ada, text, owned_by(&ada)).await);
        }
        let store = MediaStore::open(&importer.path("media")).unwrap();
        let before = media(&importer);
        for (round, document) in (1..).zip(&documents) {
            // The import before needs the media folder once more after its end.
            // It gives the lock back after its note is gone, and can do that
            // only while this thread is free.
            assert!(importer.is_tidy().await);
            let store = store.clone();
            let lock = move || store.lock(Duration::from_secs(20)).unwrap();
            let lock = tokio::task::spawn_blocking(lock).await.unwrap();
            let content = format!("for {document}");
            let task = working.upload(&ada, "new.txt", content.as_bytes(), version_of(*document, None));
            let task = task.await.unwrap();
            // The version has its number, so the import has checked everything and
            // waits for the media folder.
            let last = documents[2] + round;
            let waits = format!("depaper_installation WHERE last_document_id = {last}");
            test.wait_for(1, &waits).await;
            match round {
                1 => test.archive.move_to_trash(&system, *document).await.unwrap(),
                2 => {
                    let (other, _) = test.user("ben", &USER).await;
                    let share = SharingInput { owner: Some(Some(other)), grants: None };
                    let opened = test.archive.open::<depaper_core::Document>(&system, *document);
                    let opened = opened.await.unwrap();
                    opened.change(&Default::default(), &share, Default::default()).await.unwrap();
                }
                _ => {
                    let none = UserInput { permissions: Some(vec![]), ..Default::default() };
                    test.change::<User>(user, none).await;
                }
            }
            drop(lock);
            is_kept(&importer, &importer.end_of(&task).await, &content);
        }
        assert!(importer.is_tidy().await);
        assert_eq!(media(&importer), before);
        trash(&importer).restore(&system, &documents[..1]).await.unwrap();
        for document in documents {
            assert_eq!(numbers(&importer, document).await, [0]);
        }
        working.stop().await;
    }

    async fn a_user_without_an_account_adds_no_version(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let system = Actor::system();
        let working = importer.start().await;
        let document = add(&importer, &working, &system, "first", ImportValues::default()).await;
        working.stop().await;
        let imports = importer.imports();
        let mut tasks = Vec::new();
        for name in ["ada", "ben"] {
            let (user, _) = test.user(name, &USER).await;
            let actor = test.actor(user).await;
            let task = upload(&imports, &actor, "new.txt", name.as_bytes(), version_of(document, None));
            tasks.push((task.await.unwrap(), name, user));
        }
        let inactive = UserInput { is_active: Some(false), ..Default::default() };
        test.change::<User>(tasks[0].2, inactive).await;
        let give = format!("UPDATE depaper_tasks SET owner_id = {} WHERE owner_id = {}", tasks[0].2, tasks[1].2);
        test.sql(&give).await;
        let working = importer.start().await;
        for (task, content, _) in &tasks {
            is_kept(&importer, &importer.end_of(task).await, content);
        }
        assert_eq!(numbers(&importer, document).await, [0]);
        working.stop().await;
    }

    async fn an_upload_for_a_document_needs_the_right_for_it(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let (ada, _) = test.user("ada", &USER).await;
        let (ben, _) = test.user("ben", &USER).await;
        let (ada, ben) = (test.actor(ada).await, test.actor(ben).await);
        let document = add(&importer, &working, &ada, "first", owned_by(&ada)).await;
        for (actor, target, expected) in [(&ben, document, "Forbidden"), (&ada, 999_999, "NotFound")] {
            let refused = working.upload(actor, "a.txt", b"second", version_of(target, None)).await;
            assert!(format!("{refused:?}").contains(expected), "{refused:?}");
        }
        let long = "x".repeat(65);
        let refused = working.upload(&ada, "a.txt", b"second", version_of(document, Some(&long))).await;
        assert!(matches!(refused, Err(Error::Invalid(_))), "{refused:?}");
        assert_eq!(importer.records().await.len(), 1);
        // The file of the first document goes after the end of its import.
        assert!(importer.is_tidy().await);
        assert_eq!(importer.files("data"), [""; 0]);
        working.stop().await;
    }

    /// Each version has a number of its own, and the one with the highest number
    /// counts, whichever server or request is faster.
    async fn versions_at_the_same_moment_have_different_numbers(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.at_once = 4;
        let test = &importer.test;
        let system = Actor::system();
        let trash = trash(&importer);
        let first = importer.start().await;
        let second = importer.start().await;
        let document = add(&importer, &first, &system, "first", ImportValues::default()).await;
        let old = add(&importer, &first, &system, "old", version_of(document, None)).await;
        let gone = add(&importer, &first, &system, "gone", version_of(document, None)).await;
        test.archive.move_version_to_trash(&system, document, gone).await.unwrap();

        let mut tasks = Vec::new();
        for index in 0..12 {
            let working = if index % 2 == 0 { &first } else { &second };
            let content = format!("version {index}");
            let task = working.upload(&system, "a.txt", content.as_bytes(), version_of(document, None));
            tasks.push((task.await.unwrap(), content));
            // Other changes of the versions come between them.
            match index {
                2 => drop(test.archive.move_version_to_trash(&system, document, old).await.unwrap()),
                5 => trash.restore(&system, &[old]).await.unwrap(),
                8 => drop(trash.empty(&system, Some(&[gone])).await.unwrap()),
                _ => {}
            }
        }
        let mut contents = BTreeMap::new();
        for (task, content) in &tasks {
            contents.insert(number_of(&importer, task).await, content);
        }
        assert_eq!(contents.len(), tasks.len());
        let found = importer.document(&system, document).await;
        let expected: Vec<_> = (3..=14).rev().chain([1, 0]).collect();
        assert_eq!(numbers(&importer, document).await, expected);
        assert_eq!(found.current_file_id, found.versions[0].id);
        assert_eq!(&found.content, contents[&found.current_file_id]);
        for (version, content) in contents {
            assert_eq!(importer.original(version).await.1, content.as_bytes());
        }
        assert!(importer.is_tidy().await);
        first.stop().await;
        second.stop().await;
    }

    /// The document goes to the trash, or for good, while its version arrives.
    /// The version is a part of the document, or its file is still there.
    async fn a_version_or_its_file_survives_the_trash(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let system = Actor::system();
        let trash = trash(&importer);
        let working = importer.start().await;
        let (mut added, mut kept) = (0, 0);
        for round in 0..12_u64 {
            let document = add(&importer, &working, &system, &format!("first {round}"), ImportValues::default()).await;
            let content = format!("second {round}");
            let task = working.upload(&system, "a.txt", content.as_bytes(), version_of(document, None)).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(round * 12)).await;
            test.archive.move_to_trash(&system, document).await.unwrap();
            let record = if round % 3 == 0 {
                // The files of the version must not go while it is not there yet.
                trash.empty(&system, Some(&[document])).await.unwrap();
                trash.finish().await;
                importer.end_of(&task).await
            } else {
                let record = importer.end_of(&task).await;
                trash.restore(&system, &[document]).await.unwrap();
                record
            };
            if record.status == "failure" {
                is_kept(&importer, &record, &content);
                kept += 1;
                continue;
            }
            added += 1;
            let version = record.result["document_id"].as_i64().unwrap();
            if round % 3 == 0 {
                // It went together with its document.
                let path = format!("media/documents/originals/{document:07}_v2.txt");
                assert!(!importer.path(&path).exists());
                continue;
            }
            assert_eq!(importer.original(version).await.1, content.as_bytes());
            assert_eq!(numbers(&importer, document).await, [1, 0]);
        }
        println!("{added} versions added, {kept} files kept");
        assert!(importer.is_tidy().await);
        let documents = importer.document_ids().await;
        let mut expected = 0;
        for document in documents {
            expected += 2 * numbers(&importer, document).await.len();
        }
        assert_eq!(importer.files("media").len(), expected);
        working.stop().await;
    }

    /// By default, Depaper adds a file again. With the setting, it refuses each
    /// file that is there already, also as a version and also in the trash.
    async fn the_same_content_follows_the_rules_for_duplicates(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let working = importer.start().await;
        let system = Actor::system();
        let document = add(&importer, &working, &system, "one", ImportValues::default()).await;
        let other = add(&importer, &working, &system, "other", ImportValues::default()).await;
        add(&importer, &working, &system, "two", version_of(document, None)).await;
        for text in ["two", "one", "other"] {
            add(&importer, &working, &system, text, version_of(document, None)).await;
        }
        assert_eq!(numbers(&importer, document).await, [4, 3, 2, 1, 0]);
        working.stop().await;

        importer.settings.deletes_duplicates = true;
        let test = &importer.test;
        let working = importer.start().await;
        let third = add(&importer, &working, &system, "three", version_of(document, None)).await;
        test.archive.move_version_to_trash(&system, document, third).await.unwrap();
        let files = media(&importer);
        // The newest one, an older one, another document, one in the trash.
        for (text, target) in [("two", document), ("one", document), ("other", document),
                               ("three", document), ("one", other)] {
            let task = working.upload(&system, "a.txt", text.as_bytes(), version_of(target, None));
            let task = task.await.unwrap();
            let record = importer.end_of(&task).await;
            assert_eq!(record.status, "failure", "{text}: {record:?}");
            assert_ne!(record.result["duplicate_of"], Value::Null, "{text}: {record:?}");
            if text == "three" {
                use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
                assert_eq!(record.result["duplicate_of"], document);
                assert_eq!(record.result["duplicate_in_trash"], true);
                let matched = Query::select()
                    .column(Alias::new("duplicate_file_id"))
                    .from(Alias::new("depaper_tasks"))
                    .and_where(Expr::col(Alias::new("task_id")).eq(task))
                    .take();
                let mut connection = test.database.connection().await.unwrap();
                let (file,): (Option<i64>,) = connection.fetch_one(&matched).await.unwrap();
                assert_eq!(file, Some(third));
            }
        }
        assert_eq!(media(&importer), files);
        assert_eq!(numbers(&importer, document).await, [4, 3, 2, 1, 0]);
        working.stop().await;
    }

    async fn an_upload_key_belongs_to_one_document(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (user, _) = test.user("ada", &USER).await;
        let ada = test.actor(user).await;
        let working = importer.start().await;
        let mut documents = Vec::new();
        for text in ["one", "two"] {
            documents.push(add(&importer, &working, &ada, text, owned_by(&ada)).await);
        }
        let send = async |target: ImportTarget| {
            let mut received = working.imports.receive(&ada, Some("key")).await.unwrap();
            received.write(b"the same file").await.unwrap();
            let import = depaper_core::Import {
                file: received,
                name: "a.txt".into(),
                trigger: depaper_tasks::Trigger::WebUi,
                target,
            };
            working.imports.add(&ada, import).await
        };
        let first = send(version_of(documents[0], None)).await.unwrap();
        let version = number_of(&importer, &first).await;
        // The path can name another version of the same document.
        assert_eq!(send(version_of(version, None)).await.unwrap(), first);
        for other in [version_of(documents[1], None), owned_by(&ada).into()] {
            let refused = send(other).await;
            assert!(refused.is_err(), "{refused:?}");
        }
        assert_eq!(numbers(&importer, documents[0]).await, [1, 0]);
        assert_eq!(numbers(&importer, documents[1]).await, [0]);
        working.stop().await;
    }

    async fn a_shared_document_does_not_reveal_the_trash_in_live_messages(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.deletes_duplicates = true;
        let test = &importer.test;
        let ada = reader(test, "ada", &USER).await;
        let mut ben = reader(test, "ben", &USER).await;
        let actor = test.actor(ada.user).await;
        let working = importer.start().await;
        let document = add(&importer, &working, &actor, "first", owned_by(&actor)).await;
        let version = add(&importer, &working, &actor, "second", version_of(document, None)).await;
        let opened = test.archive.open::<Document>(&test.system, document).await.unwrap();
        let share = common::grants(common::holders(&[ben.user], &[]), Default::default());
        let share = SharingInput { owner: None, grants: Some(common::input(&share)) };
        opened.change(&Default::default(), &share, Default::default()).await.unwrap();
        test.archive.move_version_to_trash(&test.system, document, version).await.unwrap();
        ben.heard(test).await;
        let actor = test.actor(ben.user).await;
        let task = working.upload(&actor, "b.txt", b"second", owned_by(&actor)).await.unwrap();
        assert_eq!(importer.end_of(&task).await.status, "failure");
        let heard = ben.heard(test).await;
        let last = heard.iter().rev().find_map(|message| match message {
            LiveMessage::Import(import) if import.task_id == task => Some(import.step),
            _ => None,
        });
        assert_eq!(last, Some(depaper_core::ImportStep::DocumentAlreadyExists));
        working.stop().await;
    }

    async fn whoever_sees_the_document_hears_of_a_new_version(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let mut ada = reader(test, "ada", &USER).await;
        let mut ben = reader(test, "ben", &USER).await;
        let mut carl = reader(test, "carl", &USER).await;
        let actor = test.actor(ada.user).await;
        let working = importer.start().await;
        let document = add(&importer, &working, &actor, "first", owned_by(&actor)).await;
        let opened = test.archive.open::<depaper_core::Document>(&test.system, document).await.unwrap();
        let share = common::grants(common::holders(&[ben.user], &[]), Default::default());
        let share = SharingInput { owner: None, grants: Some(common::input(&share)) };
        opened.change(&Default::default(), &share, Default::default()).await.unwrap();
        for browser in [&mut ada, &mut ben, &mut carl] {
            browser.heard(test).await;
        }

        let version = add(&importer, &working, &actor, "second", version_of(document, None)).await;
        let changes = |heard: &[LiveMessage]| {
            let changed = heard.iter().filter_map(|message| match message {
                LiveMessage::DocumentChanged { id, .. } => Some(*id),
                _ => None,
            });
            changed.collect::<Vec<_>>()
        };
        let heard = ada.heard(test).await;
        assert_eq!(changes(&heard), [document]);
        let last = heard.iter().rev().find_map(|message| match message {
            LiveMessage::Import(import) => Some((import.step, import.document_id)),
            _ => None,
        });
        assert_eq!(last, Some((depaper_core::ImportStep::Finished, Some(version))));
        let heard = ben.heard(test).await;
        assert_eq!((changes(&heard), heard.len()), (vec![document], 1), "{heard:?}");
        assert_eq!(carl.heard(test).await, []);
        working.stop().await;
    }
}
