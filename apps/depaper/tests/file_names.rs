//! The names of new files in the media folder: what a template gives, a name
//! that nothing else has, and the default name when no other one is possible.
//!
//! `crates/file-names` has the tests for the language and for the rules.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::pin::Pin;
use std::time::{Duration, Instant};

use common::{TestDatabase, named};
use depaper_core::{
    Actor, Correspondent, CustomField, CustomFieldInput, DataType, Date, Document, DocumentDetails,
    DocumentInput, DocumentType, FileNames, FilePlace, ImportTarget, ImportValues, Month, Moves,
    OldFiles, SharingInput, StoragePath, StoragePathInput, Tag, TagInput,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, Query};
use depaper_file_names::Runner;
use depaper_storage::{Folder, MediaStore};
use importer::{Importer, Working, upload};
use serde_json::json;

/// Needs more memory than a template can have, after a few steps.
const TOO_LARGE: &str =
    "{% set x = 'a' * 10**6 %}{% set y = 'b' * 10**6 %}{{ x | replace('a', y) }}";

/// A change of the archive that waits for its moment.
type Change<'a> = Pin<Box<dyn Future<Output = ()> + 'a>>;

fn rules(template: &str) -> FileNames {
    FileNames {
        template: Some(template.into()),
        removes_missing: false,
    }
}

/// A document from May 2024 with this title.
fn titled(title: &str) -> ImportValues {
    ImportValues {
        title: Some(title.into()),
        created: Date::from_calendar_date(2024, Month::May, 6).ok(),
        ..Default::default()
    }
}

async fn number_of(importer: &Importer, task: &str) -> i64 {
    let record = importer.end_of(task).await;
    assert_eq!(record.status, "success", "{record:?}");
    record.result["document_id"].as_i64().unwrap()
}

async fn send(working: &Working, name: &str, target: impl Into<ImportTarget>) -> String {
    let content = uuid::Uuid::new_v4().to_string();
    let content = format!("a text with {content}");
    let system = Actor::system();
    let task = working.upload(&system, name, content.as_bytes(), target);
    task.await.unwrap()
}

/// Imports a new text file. The result is the number of its document or
/// version.
async fn add(
    importer: &Importer,
    working: &Working,
    name: &str,
    target: impl Into<ImportTarget>,
) -> i64 {
    number_of(importer, &send(working, name, target).await).await
}

/// The name of an original. The file is there, and it is the right one.
async fn name(importer: &Importer, id: i64) -> String {
    importer.original(id).await.0
}

/// Imports a document with this title, and returns the name of its file.
async fn name_for(importer: &Importer, working: &Working, title: &str) -> String {
    let id = add(importer, working, "a.txt", titled(title)).await;
    name(importer, id).await
}

fn version_of(document: i64) -> ImportTarget {
    ImportTarget::Version {
        document,
        label: None,
    }
}

on_every_system! {
    async fn a_template_names_documents_and_versions(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = rules("{{ created_year }}/{{ correspondent }}/{{ title }}");
        let test = &importer.test;
        let bank = test.create::<Correspondent>(named("Bank: A/B")).await.object.label.id;
        let working = importer.start().await;
        let of_bank = || ImportValues { correspondent_id: Some(bank), ..titled("Same") };

        let first = add(&importer, &working, "a.txt", of_bank()).await;
        assert_eq!(name(&importer, first).await, "2024/Bank- A-B/Same.txt");
        let second = add(&importer, &working, "a.txt", of_bank()).await;
        assert_eq!(name(&importer, second).await, "2024/Bank- A-B/Same_01.txt");

        for (number, expected) in [(2, "Same_v2"), (3, "Same_v3")] {
            let version = add(&importer, &working, "b.txt", version_of(first)).await;
            let expected = format!("2024/Bank- A-B/{expected}.txt");
            assert_eq!(name(&importer, version).await, expected, "{number}");
        }
        // The version belongs to the second document, whose name has a number.
        let version = add(&importer, &working, "b.txt", version_of(second)).await;
        assert_eq!(name(&importer, version).await, "2024/Bank- A-B/Same_v2_01.txt");

        assert_eq!(name_for(&importer, &working, "Same").await, "2024/none/Same.txt");
        // The first files stay where they are.
        assert_eq!(name(&importer, first).await, "2024/Bank- A-B/Same.txt");
        working.stop().await;
        assert!(importer.is_tidy().await);
    }

    async fn all_values_of_a_new_document_are_known(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let test = &importer.test;
        let (user, _) = test.user("ada", &["add_document", "view_document", "view_tag", "view_customfield"]).await;
        let actor = test.actor(user).await;
        let top = test.tag("top", None).await;
        let below = test.tag("Below", Some(top)).await;
        let inbox = TagInput { label: named("inbox"), is_inbox_tag: Some(true), ..Default::default() };
        test.create::<Tag>(inbox).await;
        let field = CustomFieldInput {
            name: Some("State".into()),
            data_type: Some(DataType::Select),
            extra_data: Some(json!({ "select_options": [{ "label": "Paid" }] })),
            ..Default::default()
        };
        let field = test.create::<CustomField>(field).await.object;
        let choice = field.extra_data()["select_options"][0]["id"].clone();

        importer.settings.names = rules(
            "{{ tag_list }}/{{ owner_username }}-{{ asn }}-{{ custom_fields.State.value }}/\
             {{ doc_pk }}-{{ document.id }}-{{ original_name }}-{{ document.content[:6] }}-\
             {{ document.mime_type | length }}-{{ document.checksum | length }}-\
             {{ document.archive_checksum is none }}-{{ document.filename is none }}",
        );
        let working = importer.start().await;
        let values = ImportValues {
            tags: vec![below],
            archive_serial_number: Some(77),
            custom_fields: vec![(field.id, choice)],
            owner_id: Some(user),
            ..titled("T")
        };
        let task = working.upload(&actor, "scan 1.txt", b"walrus and heron", values);
        let id = number_of(&importer, &task.await.unwrap()).await;
        let expected = format!(
            "Below,inbox,top/ada-77-Paid/{id:07}-{id}-scan 1-walrus-10-64-True-True.txt"
        );
        assert_eq!(name(&importer, id).await, expected);
        working.stop().await;
    }

    async fn the_storage_path_wins(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = rules("format/{{ title }}");
        let test = &importer.test;
        test.sql(
            "INSERT INTO depaper_storage_paths (id, name, name_fold, name_sort, path, match_text, \
             match_algorithm, match_ignores_case) VALUES \
             (1, 'Bills', 'bills', 'bills', 'bills/{{ title }}', '', 0, TRUE)",
        )
        .await;
        let working = importer.start().await;
        let values = ImportValues { storage_path_id: Some(1), ..titled("Rent") };
        let id = add(&importer, &working, "a.txt", values).await;
        assert_eq!(name(&importer, id).await, "bills/Rent.txt");
        let version = add(&importer, &working, "a.txt", version_of(id)).await;
        assert_eq!(name(&importer, version).await, "bills/Rent_v2.txt");
        working.stop().await;

        // The path is gone since the upload.
        let values = ImportValues { storage_path_id: Some(1), ..titled("Late") };
        let task = upload(&importer.imports(), &test.system, "a.txt", b"late", values).await;
        test.sql("UPDATE depaper_documents SET storage_path_id = NULL; DELETE FROM depaper_storage_paths").await;
        let working = importer.start().await;
        let id = number_of(&importer, &task.unwrap()).await;
        assert_eq!(name(&importer, id).await, "format/Late.txt");
        working.stop().await;
    }

    async fn without_a_template_files_have_their_numbers(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let first = add(&importer, &working, "a.txt", titled("Rent")).await;
        assert_eq!(name(&importer, first).await, format!("{first:07}.txt"));
        let originals = importer.path("media/documents/originals");
        fs::write(originals.join(format!("{first:07}_v2.txt")), "of somebody else").unwrap();
        for expected in ["_v2_01", "_v3"] {
            let version = add(&importer, &working, "a.txt", version_of(first)).await;
            assert_eq!(name(&importer, version).await, format!("{first:07}{expected}.txt"));
        }
        working.stop().await;
    }

    async fn a_name_that_is_not_possible_becomes_the_default_name(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let outside = tempfile::tempdir().unwrap();
        let originals = importer.path("media/documents/originals");
        fs::create_dir_all(&originals).unwrap();
        symlink(outside.path(), originals.join("link")).unwrap();
        fs::write(originals.join("file"), "of somebody else").unwrap();
        for (template, title) in [
            ("{{ title }}/x", ".."),
            ("../../{{ title }}", "a"),
            ("link/{{ title }}", "a"),
            ("link/new/{{ title }}", "a"),
            ("file/{{ title }}", "a"),
            ("{{ title * 3 }}/x", &"ä".repeat(100)),
            ("{{ (title ~ '/') * 11 }}x", &"a".repeat(100)),
            ("{{ correspondent[1:0] }}", "a"),
            ("{{ nope }}", "a"),
            ("{{ title", "a"),
            (".depaper-tmp-0123456789abcdef0123456789abcdef/../{{ title }}", "a"),
            ("{% for a in range(100000) %}{% for b in range(100000) %}{% endfor %}{% endfor %}", "a"),
            // The system ends the process of this one.
            (TOO_LARGE, "a"),
        ] {
            importer.settings.names = rules(template);
            let working = importer.start().await;
            let id = add(&importer, &working, "a.txt", titled(title)).await;
            assert_eq!(name(&importer, id).await, format!("{id:07}.txt"), "{template}");
            let version = add(&importer, &working, "a.txt", version_of(id)).await;
            assert_eq!(name(&importer, version).await, format!("{id:07}_v2.txt"), "{template}");
            working.stop().await;
        }
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        assert_eq!(fs::read(originals.join("file")).unwrap(), b"of somebody else");
    }

    async fn a_missing_file_keeps_its_name(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = rules("{{ title }}");
        let working = importer.start().await;
        let first = add(&importer, &working, "a.txt", titled("Rent")).await;
        let other = add(&importer, &working, "a.txt", titled("Other")).await;
        let originals = importer.path("media/documents/originals");
        fs::remove_file(originals.join("Rent.txt")).unwrap();
        assert_eq!(name_for(&importer, &working, "Rent").await, "Rent_01.txt");
        // The usual name of a file without a stored one is its name too.
        let usual = format!(
            "UPDATE depaper_document_files SET original_path = NULL, original_path_key = 0 \
             WHERE id = {first}"
        );
        importer.test.sql(&usual).await;
        let title = format!("{first:07}");
        assert_eq!(name_for(&importer, &working, &title).await, format!("{title}_01.txt"));
        assert_eq!(name(&importer, other).await, "Other.txt");
        working.stop().await;
    }

    async fn an_old_database_keeps_its_names(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = rules("{{ title }}");
        importer.test.sql("UPDATE depaper_installation SET takeover = 'finished'").await;
        let old = |answer: Option<Vec<FilePlace>>| {
            OldFiles::new(move |files| {
                let answer = answer.clone();
                async move {
                    let named = answer.ok_or("it is locked")?;
                    Ok(files.into_iter().filter(|file| named.contains(file)).collect())
                }
            })
        };
        let named: Vec<_> = (1..40).map(|number| format!("Rent_{number:02}.txt")).collect();
        let named = named.into_iter().chain(["Rent.txt".into()]);
        let named = named.map(|name| (Folder::Originals, name)).collect();
        importer.settings.old_files = Some(old(Some(named)));
        let working = importer.start().await;
        assert_eq!(name_for(&importer, &working, "Rent").await, "Rent_40.txt");
        assert_eq!(name_for(&importer, &working, "Rent").await, "Rent_41.txt");
        working.stop().await;

        // Nobody knows which names are free, but a new number is.
        for answer in [Some(old(None)), None] {
            importer.settings.old_files = answer;
            let working = importer.start().await;
            let id = add(&importer, &working, "a.txt", titled("Rent")).await;
            assert_eq!(name(&importer, id).await, format!("{id:07}.txt"));
            let version = add(&importer, &working, "a.txt", version_of(id)).await;
            assert_eq!(name(&importer, version).await, format!("{version:07}.txt"));
            working.stop().await;
        }
    }

    async fn imports_at_the_same_moment_get_different_names(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = rules("{{ created_year }}/{{ title }}");
        importer.at_once = 6;
        let working = importer.start().await;
        let main = add(&importer, &working, "a.txt", titled("Main")).await;
        let mut documents = Vec::new();
        let mut versions = Vec::new();
        for _ in 0..6 {
            documents.push(send(&working, "a.txt", titled("Same")).await);
            versions.push(send(&working, "a.txt", version_of(main)).await);
        }
        let mut names = BTreeSet::new();
        for task in &documents {
            let id = number_of(&importer, task).await;
            names.insert(name(&importer, id).await);
        }
        let expected = ["", "_01", "_02", "_03", "_04", "_05"];
        let expected = expected.map(|number| format!("2024/Same{number}.txt"));
        assert!(names.iter().eq(&expected), "{names:?}");
        for task in &versions {
            number_of(&importer, task).await;
        }
        let main = importer.document(&Actor::system(), main).await;
        assert_eq!(main.versions.len(), 7);
        for version in &main.versions[..6] {
            // The name and the database have the same number.
            let expected = format!("2024/Main_v{}.txt", version.version_number + 1);
            assert_eq!(name(&importer, version.id).await, expected);
        }
        assert!(importer.is_tidy().await);
        // Nothing is left of the names that did not come true.
        let files = importer.files("media/documents/originals");
        assert_eq!(files.len(), 13, "{files:?}");
        working.stop().await;
    }

    /// Between these two zones, it is another day at each moment.
    async fn the_day_of_the_import_is_the_one_of_the_installation(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = rules("{{ added }}");
        let mut days = Vec::new();
        for hours in [-12, 14] {
            importer.settings.time_zone = depaper_config::TimeZone::fixed(jiff::tz::offset(hours));
            let working = importer.start().await;
            days.push(name_for(&importer, &working, "a").await);
            working.stop().await;
        }
        assert!(days[0] < days[1], "{days:?}");
    }

    /// The import has made the name already, and waits for the media folder. The
    /// change cannot find the document yet.
    async fn a_change_during_the_import_counts_for_the_new_document(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = rules("{{ correspondent }}/{{ document_type }}/{{ title }}");
        let test = &importer.test;
        let (archive, system) = (&test.archive, &test.system);
        // Only a server can try a template.
        let working = importer.start().await;
        let bank = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let bill = test.create::<DocumentType>(named("Bill")).await.object.label.id;
        let path = |path: &str| StoragePathInput {
            path: Some(path.into()),
            ..Default::default()
        };
        let shelf = StoragePathInput {
            label: named("Shelf"),
            ..path("{{ document.storage_path.name }}/{{ title }}")
        };
        let shelf = test.create::<StoragePath>(shelf).await.object.label.id;
        let of_bank = || ImportValues { correspondent_id: Some(bank), ..Default::default() };
        let is_bill = || ImportValues { document_type_id: Some(bill), ..Default::default() };
        let on_shelf = || ImportValues { storage_path_id: Some(shelf), ..Default::default() };
        let changes: [(_, Change<'_>, _); 7] = [
            (
                of_bank(),
                Box::pin(async { drop(test.change::<Correspondent>(bank, named("Savings")).await) }),
                "Savings/none",
            ),
            (
                of_bank(),
                Box::pin(async { archive.delete::<Correspondent>(system, bank).await.unwrap() }),
                "none/none",
            ),
            (
                is_bill(),
                Box::pin(async { drop(test.change::<DocumentType>(bill, named("Receipt")).await) }),
                "none/Receipt",
            ),
            (
                is_bill(),
                Box::pin(async { archive.delete::<DocumentType>(system, bill).await.unwrap() }),
                "none/none",
            ),
            (
                on_shelf(),
                Box::pin(async {
                    let input = StoragePathInput { label: named("Attic"), path: None };
                    drop(test.change::<StoragePath>(shelf, input).await);
                }),
                "Attic",
            ),
            (
                on_shelf(),
                Box::pin(async {
                    drop(test.change::<StoragePath>(shelf, path("new/{{ title }}")).await);
                }),
                "new",
            ),
            (
                on_shelf(),
                Box::pin(async { archive.delete::<StoragePath>(system, shelf).await.unwrap() }),
                "none/none",
            ),
        ];
        let media = MediaStore::open(&importer.path("media")).unwrap();
        let moves = Moves::new(working.imports.clone());
        let worker = tokio::spawn(async move { moves.run().await });
        let marks = "depaper_unfinished_moves WHERE mark IS NOT NULL";
        for (number, (values, change, folder)) in (1..).zip(changes) {
            assert!(importer.is_tidy().await);
            let media = media.clone();
            let lock = move || media.lock(Duration::from_secs(20)).unwrap();
            let lock = tokio::task::spawn_blocking(lock).await.unwrap();
            let task = send(&working, &format!("{number}.txt"), values).await;
            let waits = format!("depaper_installation WHERE last_document_id = {number}");
            test.wait_for(1, &waits).await;
            tokio::time::sleep(Duration::from_millis(500)).await;
            change.await;
            drop(lock);
            let id = number_of(&importer, &task).await;
            test.wait_for(0, marks).await;
            assert_eq!(name(&importer, id).await, format!("{folder}/{number}.txt"));
        }
        worker.abort();
        working.stop().await;
    }

    /// The server looks at the names of each new document once more. If that changed
    /// the document, a search right after an import would wait for the index again.
    async fn the_look_at_the_names_after_an_import_is_no_change(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = rules("{{ created_year }}/{{ title }}");
        let test = &importer.test;
        let working = importer.start().await;
        let id = add(&importer, &working, "a.txt", titled("Rent")).await;
        let marks = "depaper_unfinished_moves WHERE mark IS NOT NULL";
        test.wait_for(1, marks).await;
        let state = async || {
            let state = Query::select()
                .column((Alias::new("depaper_documents"), Alias::new("modified_at")))
                .column((Alias::new("depaper_search_stamps"), Alias::new("stamp")))
                .from(Alias::new("depaper_documents"))
                .from(Alias::new("depaper_search_stamps"))
                .take();
            let mut connection = test.database.connection().await.unwrap();
            connection.fetch_all::<(i64, i64)>(&state).await.unwrap()
        };
        let before = state().await;
        assert_eq!(before.len(), 1);

        let moves = Moves::new(working.imports.clone());
        let worker = tokio::spawn(async move { moves.run().await });
        test.wait_for(0, marks).await;
        assert_eq!(state().await, before);
        assert_eq!(name(&importer, id).await, "2024/Rent.txt");
        worker.abort();
        working.stop().await;
    }

    async fn missing_values_can_disappear(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = FileNames {
            removes_missing: true,
            ..rules("{{ created_year }}/{{ correspondent }}/{{ title }} {{ asn }}")
        };
        let working = importer.start().await;
        assert_eq!(name_for(&importer, &working, "Rent").await, "2024/Rent.txt");
        assert_eq!(name_for(&importer, &working, "Ma\u{308}rz").await, "2024/M\u{e4}rz.txt");
        assert_eq!(name_for(&importer, &working, "a -none- b").await, "2024/a -none- b.txt");
        working.stop().await;
    }
}

/// Some file systems refuse a name only when a file gets it, and another
/// program can be faster. Here it is the other program. The import waits before
/// that moment, because a transaction does not let it write its note.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_refused_at_the_last_moment_becomes_the_default_name() {
    let mut importer = Importer::new(TestDatabase::create(System::Sqlite).await).await;
    importer.settings.names = rules("{{ title }}");
    let media = MediaStore::open(&importer.path("media")).unwrap();
    // After allocating a number the import still needs a write transaction to
    // read the workflows. It runs the template only after that transaction.
    let naming = importer.path("naming");
    importer.before_programs(&format!(
        "if [ \"$2\" = '{}' ]; then touch '{}'; fi",
        depaper_file_names::TASK,
        naming.display()
    ));
    let working = importer.start().await;
    let database = &importer.test.database;

    let lock = media.lock(Duration::from_secs(5)).unwrap();
    let task = send(&working, "a.txt", titled("Rent")).await;
    until("the template for the file name", async || naming.exists()).await;
    let transaction = database.begin().await.unwrap();
    drop(lock);
    let originals = importer.path("media/documents/originals");
    until("the copy of the file", async || {
        importer.files("media/documents/originals").len() == 1
    })
    .await;
    fs::write(originals.join("Rent.txt"), "of somebody else").unwrap();
    drop(transaction);

    let id = number_of(&importer, &task).await;
    assert_eq!(name(&importer, id).await, format!("{id:07}.txt"));
    assert!(importer.is_tidy().await);
    let files = importer.files("media/documents/originals");
    assert_eq!(files, [format!("{id:07}.txt"), "Rent.txt".into()]);
    let other = fs::read(originals.join("Rent.txt")).unwrap();
    assert_eq!(other, b"of somebody else");
    working.stop().await;
}

async fn until(what: &str, mut is_there: impl AsyncFnMut() -> bool) {
    for _ in 0..600 {
        if is_there().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the test waits for {what}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_import_does_not_wait_for_tested_templates() {
    let mut importer = Importer::new(TestDatabase::create(System::Sqlite).await).await;
    importer.settings.names = rules("{{ title }}");
    let working = importer.start().await;
    let document = add(&importer, &working, "a.txt", titled("First")).await;
    let test = &importer.test;
    let mut tested = Vec::new();
    for name in ["ada", "ben", "cleo", "dan"] {
        let (user, _) = test.user(name, &["view_document"]).await;
        let (actor, imports) = (test.actor(user).await, working.imports.clone());
        test.sql("UPDATE depaper_documents SET owner_id = NULL")
            .await;
        // The system stops it after some seconds of the processor.
        let slow = "{{ range(10**5) | unique }}";
        tested.push(tokio::spawn(async move {
            imports.try_file_name(&actor, slow, document).await
        }));
    }
    assert_eq!(name_for(&importer, &working, "Rent").await, "Rent.txt");
    assert!(tested.iter().all(|tested| !tested.is_finished()));
    for tested in tested {
        assert_eq!(tested.await.unwrap().unwrap(), None);
    }
    working.stop().await;
}

/// Needs about a second for a document with "zebra" in its title, on any
/// computer, and almost nothing for the others.
fn slow_template() -> String {
    let mut runner = Runner::new(env!("CARGO_BIN_EXE_depaper").into());
    let mut count = 1000;
    loop {
        let slow = format!("range({count}) | unique | list | length");
        let start = Instant::now();
        runner.try_out(&format!("{{{{ {slow} }}}}")).unwrap();
        if start.elapsed() > Duration::from_millis(800) {
            return format!(
                "{{% if 'zebra' in title %}}{{{{ {slow} }}}}{{% endif %}}{{{{ title }}}}"
            );
        }
        count += count / 4;
    }
}

/// The documents with the slow template need much longer than anybody waits.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_template_holds_up_no_other_document() {
    const SLOW: usize = 14;
    let mut importer = Importer::new(TestDatabase::create(System::Sqlite).await).await;
    importer.settings.names = rules("{{ title }}");
    let working = importer.start().await;
    let test = &importer.test;
    let path = |path: String| StoragePathInput {
        label: named("Shelf"),
        path: Some(path),
    };
    let shelf = test.create::<StoragePath>(path("{{ title }}".into())).await;
    let shelf = shelf.object.label.id;
    for number in 0..SLOW {
        let values = ImportValues {
            storage_path_id: Some(shelf),
            ..titled(&format!("zebra {number}"))
        };
        add(&importer, &working, "a.txt", values).await;
    }
    let rent = add(&importer, &working, "a.txt", titled("Rent")).await;
    let moves = Moves::new(working.imports.clone());
    let worker = tokio::spawn(async move { moves.run().await });
    let marks = "depaper_unfinished_moves WHERE mark IS NOT NULL";
    test.wait_for(0, marks).await;

    test.change::<StoragePath>(shelf, path(slow_template()))
        .await;
    let is_open = async || {
        let left = Query::select()
            .expr(Expr::cust(format!("(SELECT COUNT(*) FROM {marks})")))
            .take();
        let mut connection = test.database.connection().await.unwrap();
        let (left,): (i64,) = connection.fetch_one(&left).await.unwrap();
        assert!(left > 2, "the slow documents are done too early: {left}");
    };
    for title in ["Bill", "Letter", "Contract"] {
        let document = test.archive.open::<Document>(&test.system, rent).await;
        let input = DocumentInput {
            title: Some(title.into()),
            ..Default::default()
        };
        let sharing = SharingInput::default();
        let details = (DocumentDetails::default(), false);
        let changed = document.unwrap().change(&input, &sharing, details).await;
        changed.unwrap();
        assert_eq!(name(&importer, rent).await, format!("{title}.txt"));
        is_open().await;
    }
    let new = add(&importer, &working, "a.txt", titled("New")).await;
    test.wait_for(0, &format!("{marks} AND document_id = {new}"))
        .await;
    is_open().await;
    worker.abort();
    working.stop().await;
}
