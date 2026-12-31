//! The files of a document follow its data. The tests are here and not beside
//! the code, because a template needs a program that is its own child process.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
#[path = "../../../crates/core/tests/common/files.rs"]
mod files;
mod importer;
#[path = "../../../crates/core/tests/common/log.rs"]
mod log;
#[path = "../../../crates/core/tests/common/many.rs"]
mod many;
#[path = "moves/retag.rs"]
mod retag;

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use common::{NewDocument, NewFile, Test, TestDatabase, named};
use depaper_core::{
    Actor, BulkInput, Correspondent, CustomField, CustomFieldInput, DataType, Document,
    DocumentDetails, DocumentInput, DocumentType, Error, FileCheck, FileNames, LabelInput,
    LabelSelection, Moves, NotOpened, OldFiles, Renamed, SharingInput, StoragePath,
    StoragePathInput, StoredVersion, Tag, TagInput,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{PathColumn, System};
use depaper_storage::{ARCHIVE_MARKER, Error as StorageError, Folder};
use files::{Files, OldDatabase};
use importer::{programs, settings};
use log::Log;
use serde_json::json;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

/// How many times a test of two changes at once tries it.
const PAIRS: u64 = 100;

const FORMAT: &str = "{{ created_year }}/{{ correspondent }}/{{ title }}";

struct World {
    test: Test,
    files: Files,
    moves: Moves,
    worker: Option<JoinHandle<()>>,
}

impl World {
    /// An archive with a worker.
    async fn new(database: TestDatabase, template: &str) -> Self {
        Self::beside(database, template, None).await
    }

    async fn beside(database: TestDatabase, template: &str, old: Option<&OldDatabase>) -> Self {
        let mut world = Self::without_worker(database, template, old).await;
        world.start();
        world
    }

    async fn without_worker(
        database: TestDatabase,
        template: &str,
        old: Option<&OldDatabase>,
    ) -> Self {
        Self::with_files(database, template, old, Files::new()).await
    }

    async fn with_files(
        database: TestDatabase,
        template: &str,
        old: Option<&OldDatabase>,
        files: Files,
    ) -> Self {
        let test = Test::new(database).await;
        if old.is_some() {
            test.sql("UPDATE depaper_installation SET takeover = 'finished'")
                .await;
        }
        for name in ["data", "scratch"] {
            fs::create_dir(files.root().join(name)).unwrap();
        }
        // Each start of a server does this. If the disk takes no change, it goes on
        // without the markers.
        files.media.mark();
        let old = old.map(OldDatabase::question);
        let moves = moves(&test, &files, template, old);
        Self {
            test,
            files,
            moves,
            worker: None,
        }
    }

    fn start(&mut self) {
        let moves = self.moves.clone();
        self.worker = Some(tokio::spawn(async move { moves.run().await }));
    }

    /// The same archive with another template and without a worker, as for a
    /// command.
    fn with_template(&self, template: &str) -> Moves {
        moves(&self.test, &self.files, template, None)
    }

    async fn add(&self, title: &str, path: &str) -> i64 {
        self.insert(&NewDocument::titled(title), path).await
    }

    async fn insert(&self, document: &NewDocument, path: &str) -> i64 {
        let id = document.insert(&self.test.database).await;
        self.files.give(&self.test.database, id, path).await;
        id
    }

    async fn add_version(&self, document: i64, path: &str) -> i64 {
        let version = NewFile::default();
        let version = version.insert_version(&self.test.database, document).await;
        self.files.give(&self.test.database, version, path).await;
        version
    }

    async fn change(&self, id: i64, input: DocumentInput) -> Result<Document, Error> {
        let archive = &self.test.archive;
        let document = archive.open::<Document>(&self.test.system, id).await?;
        let details = (DocumentDetails::all(), false);
        let sharing = SharingInput::default();
        let changed = document.change(&input, &sharing, details);
        Ok(changed.await?.shown().unwrap().object)
    }

    /// A storage path with this name, which many documents can get.
    async fn storage_path(&self, name: &str, path: &str) -> i64 {
        let input = StoragePathInput {
            label: named(name),
            path: Some(path.into()),
        };
        let created = self.test.create::<StoragePath>(input).await;
        created.object.label.id
    }

    async fn put_into(&self, storage_path: i64, documents: &[i64]) {
        for id in documents {
            let input = DocumentInput {
                storage_path_id: Some(Some(storage_path)),
                ..Default::default()
            };
            self.change(*id, input).await.unwrap();
        }
    }

    async fn rename(&self, id: i64, title: &str) -> Document {
        let input = DocumentInput {
            title: Some(title.into()),
            ..Default::default()
        };
        self.change(id, input).await.unwrap()
    }

    /// The paths of a version in the database, and the contents there.
    async fn paths(&self, version: i64) -> (String, String) {
        let paths = Query::select()
            .columns(["original_path", "archive_path"].map(Alias::new))
            .from(Alias::new("depaper_document_files"))
            .and_where(Expr::col(Alias::new("id")).eq(version))
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        connection.fetch_one(&paths).await.unwrap()
    }

    /// The paths of a version, whose files must be there and be the right ones.
    async fn right(&self, version: i64) -> (String, String) {
        let (original, archive) = self.paths(version).await;
        for (folder, path) in [
            (Folder::Originals, &original),
            (Folder::ArchiveFiles, &archive),
        ] {
            let content = fs::read_to_string(self.files.path(folder, path));
            let content = content.unwrap_or_else(|error| panic!("{path}: {error}"));
            assert_eq!(content, format!("{folder:?} of {version}"), "{path}");
        }
        (original, archive)
    }

    async fn stored_version(&self, id: i64) -> StoredVersion {
        let (archive, system) = (&self.test.archive, &self.test.system);
        archive.stored_version(system, id, None).await.unwrap()
    }

    /// Opens both files of a version like the server, and checks their contents.
    async fn read(&self, version: &mut StoredVersion) {
        let (archive, system) = (&self.test.archive, &self.test.system);
        for folder in [Folder::Originals, Folder::ArchiveFiles] {
            let opened = archive.open_version(system, &self.files.media, version, folder);
            let mut opened = opened.await.unwrap();
            assert_ne!(opened.check, FileCheck::Other);
            let mut content = String::new();
            opened.file.read_to_string(&mut content).unwrap();
            assert_eq!(content, format!("{folder:?} of {}", version.id));
        }
    }

    /// The time of the last change in the database.
    async fn modified_at(&self, id: i64) -> i64 {
        let time = Query::select()
            .column(Alias::new("modified_at"))
            .from(Alias::new("depaper_documents"))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        let (time,): (i64,) = connection.fetch_one(&time).await.unwrap();
        time
    }

    /// How many documents have something left to do.
    async fn open(&self) -> i64 {
        let count = Query::select()
            .expr(Expr::col(Alias::new("document_id")).count())
            .from(Alias::new("depaper_unfinished_moves"))
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        let (count,): (i64,) = connection.fetch_one(&count).await.unwrap();
        count
    }

    /// Everything in the folders except for the thumbnails and the markers.
    fn stored(&self) -> Vec<String> {
        let mut stored = self.files.stored();
        stored.retain(|name| {
            !name.starts_with("depaper-thumbnails/") && !name.ends_with(ARCHIVE_MARKER)
        });
        stored
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if let Some(worker) = &self.worker {
            worker.abort();
        }
    }
}

fn moves(test: &Test, files: &Files, template: &str, old: Option<OldFiles>) -> Moves {
    let mut settings = settings();
    settings.names = FileNames {
        template: Some(template.into()).filter(|text: &String| !text.is_empty()),
        removes_missing: false,
    };
    settings.old_files = old;
    let time = Duration::from_secs(60);
    let archive = test.archive.clone();
    let imports = importer::open(archive, files.root(), &programs(), &settings, time);
    Moves::new(imports)
}

fn both(name: &str) -> (String, String) {
    (format!("{name}.pdf"), format!("{name}.pdf"))
}

async fn sqlite() -> TestDatabase {
    TestDatabase::create(System::Sqlite).await
}

on_every_system! {
    async fn the_files_have_the_new_name_when_the_change_returns(database: TestDatabase) {
        let world = World::new(database, FORMAT).await;
        let bank = world.test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let id = world.add("Rent", "2024/none/Rent.pdf").await;
        let version = world.add_version(id, "2024/none/Rent_v2.pdf").await;
        let other = world.add("Other", "2024/none/Other.pdf").await;
        let input = DocumentInput { correspondent_id: Some(Some(bank)), ..Default::default() };
        let changed = world.change(id, input).await.unwrap();
        assert_eq!(world.right(id).await, both("2024/Bank/Rent"));
        assert_eq!(world.right(version).await, both("2024/Bank/Rent_v2"));
        assert_eq!(changed.modified_at, world.modified_at(id).await);
        assert_eq!(changed.first_file().unwrap().archive_path.as_deref(), Some("2024/Bank/Rent.pdf"));
        assert_eq!(world.open().await, 0);

        // The other document is not touched, and its folder stays.
        assert_eq!(world.paths(other).await, ("2024/none/Other.pdf".into(), format!("{other:07}.pdf")));
        assert_eq!(world.stored(), [
            format!("archive/{other:07}.pdf"),
            "archive/2024/Bank/Rent.pdf".into(),
            "archive/2024/Bank/Rent_v2.pdf".into(),
            "originals/2024/Bank/Rent.pdf".into(),
            "originals/2024/Bank/Rent_v2.pdf".into(),
            "originals/2024/none/Other.pdf".into(),
        ]);
        world.rename(other, "Third").await;
        assert_eq!(world.right(other).await, both("2024/none/Third"));
        common::check_path_keys(&world.test.database).await;

        // Nothing is written if the names stay.
        let input = DocumentInput { archive_serial_number: Some(Some(5)), ..Default::default() };
        world.change(id, input).await.unwrap();
        let moved = "depaper_documents WHERE moved_at IS NOT NULL";
        assert_eq!(count(&world, moved).await, 2);
        let now = "depaper_documents WHERE moved_at = modified_at";
        assert_eq!(count(&world, now).await, 1);
    }

    /// The second change can come at each moment of a move: #412.
    async fn the_second_of_two_quick_changes_returns_the_new_name_and_time(database: TestDatabase) {
        let world = World::new(database, "{{ title }}").await;
        let id = world.add("Rent", "Rent.pdf").await;
        for pair in 0..PAIRS {
            let title = format!("Rent {pair}");
            let second = async {
                let is_first_there = format!("depaper_documents WHERE title = '{title}'");
                while count(&world, &is_first_there).await == 0 {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                tokio::time::sleep(Duration::from_millis(pair * 7 % 50)).await;
                let number = Some(Some(i64::try_from(pair).unwrap()));
                let input = DocumentInput { archive_serial_number: number, ..Default::default() };
                world.change(id, input).await.unwrap()
            };
            let (first, second) = tokio::join!(world.rename(id, &title), second);
            assert_eq!(world.right(id).await, both(&title));
            for changed in [&first, &second] {
                let path = changed.first_file().unwrap().archive_path.clone();
                assert_eq!(path, Some(format!("{title}.pdf")));
            }
            assert_eq!(second.modified_at, world.modified_at(id).await, "pair {pair}");
        }
    }

    /// Two documents want the same two names, so one often gets the name that the
    /// other one just had.
    async fn a_reader_beside_moving_files_gets_the_right_ones(database: TestDatabase) {
        let world = World::new(database, "{{ title }}").await;
        // As if they came from before Depaper noted what it sees.
        let ids = [world.add("A", "A.pdf").await, world.add("B", "B.pdf").await];
        world.test.sql("DELETE FROM depaper_file_identities").await;
        let end = Instant::now() + Duration::from_secs(4);
        let rename = async |id: i64| {
            let mut moves = 0;
            while Instant::now() < end {
                for title in ["B", "A"] {
                    world.rename(id, title).await;
                    moves += 1;
                }
            }
            moves
        };
        let read = async |id: i64| {
            let mut reads = 0;
            while Instant::now() < end {
                let mut version = world.stored_version(id).await;
                tokio::time::sleep(Duration::from_millis(reads % 20)).await;
                world.read(&mut version).await;
                reads += 1;
            }
            reads
        };
        let (first, second, reads, more) =
            tokio::join!(rename(ids[0]), rename(ids[1]), read(ids[0]), read(ids[1]));
        assert!(first > 5 && second > 5 && reads > 20 && more > 20, "{first} {second} {reads} {more}");
    }

    async fn many_documents_move_after_one_request(database: TestDatabase) {
        let world = World::new(database, "{{ correspondent }} {{ tag_list }}/{{ title }}").await;
        let tag = world.test.tag("Paid", None).await;
        let mut ids = Vec::new();
        for number in 0..30 {
            // All of them want the same name.
            ids.push(world.add("Same", &format!("a/{number}.pdf")).await);
        }
        let user = many::administrator(&world.test).await;
        let change = async |input: BulkInput| {
            many::change_documents(&world.test, &user, &ids, &input).await.unwrap().unwrap();
            until("all marks are gone", async || world.open().await == 0).await;
        };
        change(BulkInput { add_tags: vec![tag], ..Default::default() }).await;
        let mut paths = Vec::new();
        for id in &ids {
            paths.push(world.right(*id).await.0);
        }
        let expected = (1..30).map(|number| format!("none Paid/Same_{number:02}.pdf"));
        let expected: Vec<_> = ["none Paid/Same.pdf".to_owned()].into_iter().chain(expected).collect();
        assert_eq!(paths, expected);
        assert_eq!(world.stored().len(), 60);
        assert_eq!(world.open().await, 0);

        // The first name becomes free, and the next change takes it.
        let last = ids[29];
        world.rename(ids[0], "Another").await;
        assert_eq!(world.right(last).await.0, "none Paid/Same_29.pdf");
        world.rename(last, "Same").await;
        assert_eq!(world.right(last).await, both("none Paid/Same"));

        // The same for something that a document has only one of.
        let bank = world.test.create::<Correspondent>(named("Bank")).await.object.label.id;
        change(BulkInput { correspondent_id: Some(Some(bank)), ..Default::default() }).await;
        for id in &ids {
            assert!(world.right(*id).await.0.starts_with("Bank Paid/"), "{id}");
        }
    }

    async fn documents_in_the_trash_keep_their_names(database: TestDatabase) {
        let world = World::new(database, "{{ title }}").await;
        let id = world.add("Rent", "Old.pdf").await;
        let version = world.add_version(id, "Old_v2.pdf").await;
        let (archive, system) = (&world.test.archive, &world.test.system);
        archive.move_to_trash(system, id).await.unwrap();
        let all = world.with_template("{{ title }}").rename_all(|_, _| ()).await.unwrap();
        assert_eq!(all, Renamed::default());
        assert_eq!(world.paths(id).await.0, "Old.pdf");
        let trash = world.files.trash(archive);
        trash.restore(system, &[id]).await.unwrap();
        assert_eq!(world.right(id).await, both("Rent"));
        assert_eq!(world.right(version).await, both("Rent_v2"));

        archive.move_version_to_trash(system, id, version).await.unwrap();
        world.rename(id, "New").await;
        assert_eq!(world.right(version).await, both("Rent_v2"));
        trash.restore(system, &[version]).await.unwrap();
        assert_eq!(world.right(version).await, both("New_v2"));
        assert_eq!(world.open().await, 0);
    }

    async fn the_command_moves_everything_once(database: TestDatabase) {
        let world = World::without_worker(database, "{{ title }}", None).await;
        let mut ids = Vec::new();
        for number in 0..250 {
            let title = format!("Rent {}", number % 50);
            ids.push(world.add(&title, &format!("{number}.pdf")).await);
        }
        let mut shown = Vec::new();
        let renamed = world.moves.rename_all(|done, all| shown.push((done, all))).await.unwrap();
        assert_eq!(renamed, Renamed { documents: 250, moved: 250, failed: 0, waiting: 0 });
        assert_eq!(shown, [(0, 250), (200, 250), (250, 250)]);
        for (number, id) in ids.iter().enumerate() {
            let same = number / 50;
            let suffix = if same == 0 { String::new() } else { format!("_{same:02}") };
            assert_eq!(world.right(*id).await, both(&format!("Rent {}{suffix}", number % 50)));
        }
        // The search and the open pages learn about the new time.
        assert_eq!(count(&world, "depaper_search_stamps").await, 250);
        assert!(count(&world, "depaper_live_events").await > 0);
        // The history has no entry for a move, as in v3.6.3.
        assert_eq!(count(&world, "depaper_history_entries").await, 0);
        world.test.sql("DELETE FROM depaper_search_stamps").await;
        world.test.sql("DELETE FROM depaper_live_events").await;
        let before = world.modified_at(ids[100]).await;
        let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(renamed, Renamed { documents: 250, ..Default::default() });
        assert_eq!(world.modified_at(ids[100]).await, before);
        assert_eq!(world.open().await, 0);
        for table in ["depaper_search_stamps", "depaper_live_events"] {
            assert_eq!(count(&world, table).await, 0, "{table}");
        }

        // The last file fills a gap, and all others stay where they are.
        world.test.sql("UPDATE depaper_documents SET title = 'Same'").await;
        let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!((renamed.moved, renamed.failed), (250, 0));
        let (gap, last) = (world.right(ids[10]).await, world.right(ids[249]).await);
        assert_eq!((&gap, &last), (&both("Same_10"), &both("Same_249")));
        world.rename(ids[10], "Another").await;
        let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!((renamed.moved, renamed.failed), (2, 0));
        assert_eq!(world.right(ids[249]).await, gap);
        let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(renamed.moved, 0);
        for (number, id) in ids.iter().enumerate() {
            let title = format!("UPDATE depaper_documents SET title = 'Rent {}' WHERE id = {id}", number % 50);
            world.test.sql(&title).await;
        }
        world.moves.rename_all(|_, _| ()).await.unwrap();

        // Two documents change their names with each other, and a number that
        // nobody needs anymore goes.
        world.test.sql("UPDATE depaper_documents SET title = 'x' WHERE title = 'Rent 1'").await;
        world.test.sql("UPDATE depaper_documents SET title = 'Rent 1' WHERE title = 'Rent 2'").await;
        world.test.sql("UPDATE depaper_documents SET title = 'Rent 2' WHERE title = 'x'").await;
        let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!((renamed.moved, renamed.failed), (10, 0));
        for title in ["Rent 1", "Rent 2"] {
            let paths = world.files.stored();
            for suffix in ["", "_01", "_02", "_03", "_04"] {
                let name = format!("originals/{title}{suffix}.pdf");
                assert!(paths.contains(&name), "{name}");
            }
        }
        let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(renamed.moved, 0);
        for id in ids {
            world.right(id).await;
        }
        // Without a template, they get their numbers again.
        let renamed = world.with_template("").rename_all(|_, _| ()).await.unwrap();
        assert_eq!((renamed.moved, renamed.failed), (250, 0));
        assert_eq!(world.right(9).await, both("0000009"));
    }

    /// The error never passes. So the others get their names, and the log has one
    /// line for each bad document.
    async fn a_document_that_the_database_refuses_does_not_stop_the_others(
        database: TestDatabase
    ) {
        let log = Log::start();
        let mut world = World::without_worker(database, "new/{{ title }}", None).await;
        let mut ids = Vec::new();
        for number in 0..30 {
            ids.push(world.add(&format!("Rent {number}"), &format!("old/{number}.pdf")).await);
        }
        let marks = "INSERT INTO depaper_unfinished_moves (document_id, mark, waits)";
        world.test.sql(&format!("{marks} SELECT id, 1, FALSE FROM depaper_documents")).await;
        // Of the second one, the database does not even take that it keeps its
        // names.
        let (bad, worse, table) = (ids[2], ids[7], "depaper_document_files");
        let has_new_path = "NEW.original_path <> OLD.original_path";
        let rows = format!("NEW.id = {worse} OR (NEW.id = {bad} AND {has_new_path})");
        world.test.refuse("UPDATE", table, &rows).await;

        world.start();
        until("the others have their names", async || world.open().await == 1).await;
        let check = async |folder: &str| {
            for (number, id) in ids.iter().enumerate() {
                let original = world.right(*id).await.0;
                let is_bad = [bad, worse].contains(id);
                let expected = match is_bad {
                    true => format!("old/{number}.pdf"),
                    false => format!("{folder}/Rent {number}.pdf"),
                };
                assert_eq!(original, expected);
            }
            assert_eq!(world.stored().len(), 60);
        };
        check("new").await;
        // Perhaps the path has the name of a label that is private.
        assert!(world.stored_version(bad).await.has_hidden_name());
        look_again(&world).await;
        world.rename(ids[3], "Rent 3").await;
        for id in [bad, worse] {
            let reason = format!("the files of the document {id} keep their names, and the server");
            assert_eq!(log.lines(&reason).len(), 1, "{:?}", log.lines(""));
        }

        let command = world.with_template("again/{{ title }}");
        let renamed = command.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(renamed, Renamed { documents: 30, moved: 28, failed: 2, waiting: 0 });
        check("again").await;

        world.test.refuse_nothing(table).await;
        for (id, title) in [(bad, "Bad"), (worse, "Worse")] {
            world.rename(id, title).await;
            assert_eq!(world.right(id).await, both(&format!("new/{title}")));
            assert!(!world.stored_version(id).await.has_hidden_name());
        }
        assert_eq!(world.open().await, 0);
    }

    async fn a_renamed_choice_moves_the_documents_that_have_it(database: TestDatabase) {
        let world = World::new(database, "{{ custom_fields.State.value }}/{{ title }}").await;
        let choices = |label: &str| Some(json!({ "select_options": [{ "label": label, "id": "a" }] }));
        let input = CustomFieldInput {
            name: Some("State".into()),
            data_type: Some(DataType::Select),
            extra_data: choices("Open"),
            ..Default::default()
        };
        let field = world.test.create::<CustomField>(input).await.object.id;
        let (one, other) = (world.add("One", "1.pdf").await, world.add("Other", "2.pdf").await);
        let input = DocumentInput {
            custom_fields: Some(vec![(field, json!("a"))]),
            ..Default::default()
        };
        world.change(one, input).await.unwrap();
        assert_eq!(world.right(one).await, both("Open/One"));
        let input = CustomFieldInput { extra_data: choices("Paid"), ..Default::default() };
        world.test.change::<CustomField>(field, input).await;
        until("the file has the new choice", async || {
            world.paths(one).await == both("Paid/One") && world.open().await == 0
        })
        .await;
        world.right(one).await;
        assert_eq!(world.paths(other).await.0, "2.pdf");
    }
}

on_every_system! {
    async fn a_changed_storage_path_moves_all_its_documents(database: TestDatabase) {
        let mut world = World::without_worker(database, FORMAT, None).await;
        let archive = world.test.archive.clone();
        let system = world.test.system.clone();
        let shelf = world.storage_path("Shelf", "old/{{ title }}").await;
        let attic = world.storage_path("Attic", "attic/{{ title }}").await;
        let mut ids = Vec::new();
        for number in 0..100 {
            let new = NewDocument {
                storage_path: Some(shelf),
                ..NewDocument::titled(&format!("Rent {number}"))
            };
            ids.push(world.insert(&new, &format!("old/Rent {number}.pdf")).await);
        }
        let others = [world.add("One", "own/1.pdf").await, world.add("Two", "2.pdf").await];
        world.put_into(attic, &others[..1]).await;
        world.moves.rename_all(|_, _| ()).await.unwrap();
        let trashed = ids.pop().unwrap();
        archive.move_to_trash(&system, trashed).await.unwrap();
        world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(world.open().await, 0);
        let unchanged = [both("attic/One"), both("2024/none/Two")];
        let time = world.modified_at(others[0]).await;

        // Nothing here can change a name.
        let rule = StoragePathInput {
            label: LabelInput { match_text: Some("rent".into()), ..Default::default() },
            path: Some("old/{{ title }}".into()),
        };
        world.test.change::<StoragePath>(shelf, rule).await;
        assert_eq!(world.open().await, 0);

        // The change and the marks are one transaction, and no server runs now.
        let path = "{{ document.storage_path.name }}/{{ title }}";
        let input = StoragePathInput { path: Some(path.into()), ..Default::default() };
        world.test.change::<StoragePath>(shelf, input).await;
        assert_eq!(world.open().await, 100);
        assert_eq!(world.right(ids[0]).await, both("old/Rent 0"));
        world.start();
        until("all marks are gone", async || world.open().await == 0).await;
        for (number, id) in ids.iter().enumerate() {
            assert_eq!(world.right(*id).await, both(&format!("Shelf/Rent {number}")));
        }

        // The template has the name.
        let input = StoragePathInput { label: named("Box"), ..Default::default() };
        world.test.change::<StoragePath>(shelf, input).await;
        until("the last file has the new name", async || {
            world.paths(ids[98]).await == both("Box/Rent 98") && world.open().await == 0
        })
        .await;
        for (number, id) in ids.iter().enumerate() {
            assert_eq!(world.right(*id).await, both(&format!("Box/Rent {number}")));
        }
        for (id, paths) in others.iter().zip(&unchanged) {
            assert_eq!(world.right(*id).await, *paths);
        }
        assert_eq!(world.modified_at(others[0]).await, time);
        // A document in the trash keeps its name until it comes back.
        assert_eq!(world.right(trashed).await, both("old/Rent 99"));
        world.files.trash(&archive).restore(&system, &[trashed]).await.unwrap();
        until("the file has the new name", async || {
            world.paths(trashed).await == both("Box/Rent 99") && world.open().await == 0
        })
        .await;
        world.right(trashed).await;
    }

    async fn files_move_after_storage_paths_are_deleted(database: TestDatabase) {
        let world = World::new(database, FORMAT).await;
        let (archive, system) = (&world.test.archive, &world.test.system);
        let mut paths = Vec::new();
        let mut ids = Vec::new();
        for name in ["One", "Two", "Three"] {
            let path = world.storage_path(name, &format!("{name}/{{{{ title }}}}")).await;
            let id = world.add(name, &format!("{name}.pdf")).await;
            world.put_into(path, &[id]).await;
            assert_eq!(world.right(id).await, both(&format!("{name}/{name}")));
            paths.push(path);
            ids.push(id);
        }
        archive.delete::<StoragePath>(system, paths[0]).await.unwrap();
        until("the file has its default name", async || {
            world.paths(ids[0]).await == both("2024/none/One") && world.open().await == 0
        })
        .await;

        // Somebody who may not delete one of them deletes none.
        let (user, _) = world.test.user("ada", &["view_storagepath", "delete_storagepath"]).await;
        let (other, _) = world.test.user("bert", &[]).await;
        let mine = format!("UPDATE depaper_storage_paths SET owner_id = {user} WHERE id = {}", paths[1]);
        let others = format!("UPDATE depaper_storage_paths SET owner_id = {other} WHERE id = {}", paths[2]);
        world.test.sql(&mine).await;
        world.test.sql(&others).await;
        let both_of_them = LabelSelection::<StoragePath>::Ids(paths[1..].to_vec());
        let user = world.test.actor(user).await;
        let refused = archive.delete_labels(&user, &both_of_them, None).await;
        assert!(refused.is_err());
        assert_eq!(world.open().await, 0);
        assert_eq!(world.right(ids[1]).await, both("Two/Two"));

        archive.delete_labels(system, &both_of_them, None).await.unwrap();
        until("all marks are gone", async || world.open().await == 0).await;
        for (id, name) in ids.iter().zip(["One", "Two", "Three"]) {
            assert_eq!(world.right(*id).await, both(&format!("2024/none/{name}")));
        }
    }

    /// Each document gets the storage path before or after the change of the
    /// template. If it is before, the change has to find it.
    async fn a_document_gets_a_storage_path_while_the_template_changes(database: TestDatabase) {
        let world = World::new(database, FORMAT).await;
        let shelf = world.storage_path("Shelf", "0/{{ title }}").await;
        let mut ids = Vec::new();
        for number in 0..12 {
            ids.push(world.add(&format!("Rent {number}"), &format!("{number}.pdf")).await);
        }
        for turn in 1..=4 {
            let input = StoragePathInput {
                path: Some(format!("{turn}/{{{{ title }}}}")),
                ..Default::default()
            };
            let given = &ids[(turn - 1) * 3..turn * 3];
            tokio::join!(
                async { world.test.change::<StoragePath>(shelf, input).await },
                world.put_into(shelf, given),
            );
        }
        until("all marks are gone", async || world.open().await == 0).await;
        for (number, id) in ids.iter().enumerate() {
            assert_eq!(world.right(*id).await, both(&format!("4/Rent {number}")));
        }
    }
}

/// A backup gives each file another number. The first move reads the file, and the
/// next ones know it.
#[tokio::test]
async fn a_move_notes_the_number_of_a_file_from_a_backup() {
    let world = World::new(sqlite().await, "{{ title }}").await;
    let id = world.add("One", "1.pdf").await;
    let change = "UPDATE depaper_file_identities SET original = '1-2-3.4', archive = NULL";
    world.test.sql(change).await;
    world.rename(id, "Two").await;
    let (original, archive) = world.right(id).await;
    let media = &world.files.media;
    let there = [
        (Folder::Originals, original),
        (Folder::ArchiveFiles, archive),
    ]
    .map(|(folder, path)| media.identity(folder, &path).unwrap());
    let noted = Query::select()
        .columns(["original", "archive"].map(Alias::new))
        .from(Alias::new("depaper_file_identities"))
        .and_where(Expr::col(Alias::new("file_id")).eq(id))
        .take();
    let mut connection = world.test.database.connection().await.unwrap();
    let noted: (String, String) = connection.fetch_one(&noted).await.unwrap();
    assert_eq!(
        [noted.0, noted.1],
        there.map(|identity| identity.as_str().to_owned())
    );
}

/// Lets the worker look for all marks.
async fn look_again(world: &World) {
    let label = world.test.create::<Correspondent>(named("Any")).await;
    let id = label.object.label.id;
    let input = named("Another");
    world.test.change::<Correspondent>(id, input).await;
}

/// Nobody can move any file now, and that passes. Each change says why, however often
/// the worker tries it again in the meantime.
#[tokio::test]
async fn a_folder_that_nobody_can_lock_only_lets_the_moves_wait() {
    let log = Log::start();
    let world = World::new(sqlite().await, "{{ title }}").await;
    let (one, other, first) = (
        world.add("One", "1.pdf").await,
        world.add("Other", "2.pdf").await,
        world.add("First", "3.pdf").await,
    );
    // Then the first look of the worker is over. It could find a mark before the
    // request comes, and say the reason once more.
    world.rename(first, "New first").await;
    until("no mark is open", async || world.open().await == 0).await;
    let lock = world.files.root().join("media/media.lock");
    let _ = fs::remove_file(&lock);
    fs::create_dir(&lock).unwrap();
    let reasons = || {
        log.lines("the files of changed documents keep their names for now")
            .len()
    };
    let rename = async |id: i64| {
        let (start, before) = (Instant::now(), reasons());
        world.rename(id, &format!("New {id}")).await;
        // Nobody waits for something that does not come. That would be five seconds.
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(reasons() > before, "{:?}", log.lines(""));
        assert_eq!(world.right(id).await.0, format!("{id}.pdf"));
    };
    rename(one).await;
    let before = reasons();
    look_again(&world).await;
    until("another try", async || reasons() > before).await;
    rename(other).await;
    assert_eq!(world.open().await, 2);

    // The first success brings the others along.
    fs::remove_dir(&lock).unwrap();
    let last = world.add("Last", "4.pdf").await;
    world.rename(last, &format!("New {last}")).await;
    until("all marks are gone", async || world.open().await == 0).await;
    for id in [one, other, last] {
        assert_eq!(world.right(id).await, both(&format!("New {id}")));
    }
}

/// The start of a server ends the other moves.
#[tokio::test]
async fn a_note_that_cannot_end_does_not_stop_the_others() {
    let log = Log::start();
    let mut world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
    let bad = stopped_at(&world, Stop::Links).await;
    let good = world.add("Good", "good.pdf").await;
    world.rename(good, "Better").await;
    let folder = Folder::Originals;
    let (identity, checksum) = world.files.media.read_identity(folder, "good.pdf").unwrap();
    let [old, new] = ["good.pdf", "better.pdf"].map(|path| world.files.path(folder, path));
    fs::hard_link(old, &new).unwrap();
    let note = json!({ "files": [{
        "version": good, "part": "original", "from": "good.pdf", "to": "better.pdf",
        "identity": identity.as_str(), "checksum": checksum,
    }] });
    let rows = format!("depaper_unfinished_moves SET note = '{note}' WHERE document_id = {good}");
    world.test.sql(&format!("UPDATE {rows}")).await;

    let table = "depaper_unfinished_moves";
    world
        .test
        .refuse("UPDATE", table, &format!("NEW.document_id = {bad}"))
        .await;
    world.moves.repair().await.unwrap();
    assert!(!new.exists());
    let notes = format!("{table} WHERE note IS NOT NULL");
    assert_eq!(count(&world, &notes).await, 1);
    let reason = |id: i64| format!("the last move of the files of the document {id}");
    assert_eq!(log.lines(&reason(bad)).len(), 1, "{:?}", log.lines(""));
    assert!(log.lines(&reason(good)).is_empty());

    // The marks of the others count, and nobody looks at the bad one again.
    world.start();
    until("the good one has its name", async || {
        world.paths(good).await.0 == "2024/Better.pdf"
    })
    .await;
    look_again(&world).await;
    world.rename(good, "Best").await;
    assert_eq!(world.right(good).await, both("2024/Best"));
    assert_eq!(world.open().await, 1);
    assert_eq!(log.lines(&format!("document {bad},")).len(), 1);
    world.right(bad).await;

    world.test.refuse_nothing(table).await;
    world.rename(bad, "Repaired").await;
    assert_eq!(world.right(bad).await, both("2024/Repaired"));
    assert_eq!(world.open().await, 0);
    assert_eq!(world.stored().len(), 4);
}

async fn count(world: &World, rows: &str) -> i64 {
    let rows = Expr::cust(format!("(SELECT COUNT(*) FROM {rows})"));
    let rows = Query::select().expr(rows).take();
    let mut connection = world.test.database.connection().await.unwrap();
    let (count,): (i64,) = connection.fetch_one(&rows).await.unwrap();
    count
}

async fn until(what: &str, mut is_there: impl AsyncFnMut() -> bool) {
    let start = Instant::now();
    while !is_there().await {
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn a_file_that_cannot_move_keeps_its_name() {
    let log = Log::start();
    let world = World::new(sqlite().await, FORMAT).await;
    let id = world.add("Rent", "2024/none/Rent.pdf").await;
    let old = world.paths(id).await;
    // A file is where the folder should be.
    world.files.write(Folder::Originals, "2025", "of the user");
    let input = DocumentInput {
        created: depaper_core::Date::from_calendar_date(2025, depaper_core::Month::May, 1).ok(),
        ..Default::default()
    };
    let changed = world.change(id, input).await.unwrap();
    assert_eq!(changed.created.year(), 2025);
    assert_eq!(world.right(id).await, old);
    assert_eq!(world.open().await, 0);
    let reason = format!("the files of the document {id} keep their names: ");
    assert_eq!(log.lines(&reason).len(), 1, "{:?}", log.lines(""));
    fs::remove_file(world.files.path(Folder::Originals, "2025")).unwrap();
    world.rename(id, "Rent").await;
    assert_eq!(world.right(id).await, both("2025/none/Rent"));

    // The name is too long for the disk, but not for the title.
    let long = "ä".repeat(127);
    world.rename(id, &long).await;
    assert_eq!(world.right(id).await, both("2025/none/Rent"));
    assert_eq!(log.lines(&reason).len(), 2);
}

/// As in v3.6.3. A name that is too long is the exception.
#[tokio::test]
async fn a_text_that_is_no_name_gives_the_default_name() {
    let log = Log::start();
    let template = "{% if title == 'Long' %}{{ 'ab/' * 400 }}{% else %}\
                    {{ 6 // (title | length) }}/{{ title }}{% endif %}";
    let world = World::new(sqlite().await, template).await;
    let id = world.add("Rent", "Rent.pdf").await;
    let version = world.add_version(id, "Rent_v2.pdf").await;
    let default = both(&format!("{id:07}"));
    for title in ["..", ""] {
        world.rename(id, "Rent").await;
        assert_eq!(world.right(id).await, both("1/Rent"));
        world.rename(id, title).await;
        assert_eq!(world.right(id).await, default, "{title:?}");
        let second = both(&format!("{id:07}_v2"));
        assert_eq!(world.right(version).await, second, "{title:?}");
        assert!(!world.stored_version(id).await.has_hidden_name());
        assert_eq!(world.open().await, 0);
    }
    let reason = format!("no name for the files of the document {id}, so they get their default");
    assert_eq!(log.lines(&reason).len(), 2, "{:?}", log.lines(""));

    world.rename(id, "Rent").await;
    world.rename(id, "Long").await;
    assert_eq!(world.right(id).await, both("1/Rent"));
    let reason = format!("the files of the document {id} keep their names: ");
    assert_eq!(log.lines(&reason).len(), 1);

    world.rename(id, "..").await;
    let command = world.with_template(template);
    let renamed = command.rename_all(|_, _| ()).await.unwrap();
    let nothing = Renamed {
        documents: 1,
        ..Default::default()
    };
    assert_eq!(renamed, nothing);
}

#[tokio::test]
async fn a_missing_file_can_come_back_at_the_new_place() {
    let log = Log::start();
    let world = World::new(sqlite().await, "{{ title }}").await;
    let id = world.add("Rent", "Rent.pdf").await;
    world.rename(id, "Rent").await;
    let archive = world.right(id).await.1;
    let original = world.files.path(Folder::Originals, "Rent.pdf");
    let content = fs::read(&original).unwrap();
    fs::remove_file(&original).unwrap();
    world.rename(id, "New").await;
    // Both files move, or none.
    assert_eq!(world.paths(id).await, ("Rent.pdf".into(), archive));
    let missing = log.lines("Rent.pdf\" is missing");
    assert_eq!(missing.len(), 1, "{:?}", log.lines(""));

    // Another file at the new place is not the right one.
    let new = world.files.path(Folder::Originals, "New.pdf");
    fs::write(&new, "something else").unwrap();
    world.rename(id, "New").await;
    assert_eq!(world.paths(id).await.0, "Rent.pdf");
    fs::write(&new, content).unwrap();
    world.rename(id, "New").await;
    assert_eq!(world.right(id).await, both("New"));
    assert_eq!(world.stored(), ["archive/New.pdf", "originals/New.pdf"]);
}

#[tokio::test]
async fn empty_folders_go_and_those_of_the_archive_stay() {
    let world = World::new(sqlite().await, "{{ title }}").await;
    let id = world.add("Rent", "2024/Old/a.pdf").await;
    world.rename(id, "New").await;
    assert_eq!(world.right(id).await, both("New"));
    let in_folders = |names: [&str; 2]| {
        for folder in [Folder::Originals, Folder::ArchiveFiles] {
            let entries = fs::read_dir(world.files.media.folder(folder)).unwrap();
            let entries = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
            let mut entries: Vec<_> = entries.collect();
            entries.sort();
            assert_eq!(entries, names, "{folder:?}");
        }
    };
    in_folders([ARCHIVE_MARKER, "New.pdf"]);
    // The last file leaves the folder of the archive.
    world
        .with_template("{{ created_year }}/{{ title }}")
        .rename_all(|_, _| ())
        .await
        .unwrap();
    let year = world
        .paths(id)
        .await
        .0
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    in_folders([ARCHIVE_MARKER, &year]);
}

/// The media folder of a disk that is not mounted.
struct Away {
    here: PathBuf,
    away: PathBuf,
}

impl Away {
    /// The folder has nothing now, or only the files of one document, because
    /// somebody is just bringing a backup back.
    async fn new(world: &World, only: Option<i64>) -> Self {
        let here = world.files.root().join("media/documents");
        let away = world.files.root().join("away");
        fs::rename(&here, &away).unwrap();
        fs::create_dir_all(here.join("originals")).unwrap();
        if let Some(id) = only {
            let (original, archive) = world.paths(id).await;
            for path in [
                format!("originals/{original}"),
                format!("archive/{archive}"),
            ] {
                fs::create_dir_all(here.join(&path).parent().unwrap()).unwrap();
                fs::copy(away.join(&path), here.join(&path)).unwrap();
            }
        }
        // The markers of a server say nothing about the files. So another one does not
        // start here.
        let media = &world.files.media;
        assert!(media.mark().is_empty() && here.join("originals").join(ARCHIVE_MARKER).exists());
        let start = world.test.archive.check_media(media).await;
        let is_refused = matches!(start, Err(Error::MediaMissing { .. }));
        assert_eq!(is_refused, only.is_none(), "{start:?}");
        Self { here, away }
    }

    fn come_back(self) {
        fs::remove_dir_all(&self.here).unwrap();
        fs::rename(self.away, self.here).unwrap();
    }
}

/// The time passes for the server, but not for the test.
async fn an_hour_later() {
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(3601)).await;
    tokio::time::resume();
}

#[tokio::test]
async fn a_note_stays_until_its_files_are_there() {
    for (stop, has_others) in Stop::ALL
        .into_iter()
        .flat_map(|stop| [(stop, false), (stop, true)])
    {
        let log = Log::start();
        let mut world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
        let id = stopped_at(&world, stop).await;
        let other = world.add("Other", "other.pdf").await;
        let notes = "depaper_unfinished_moves WHERE note IS NOT NULL";
        let away = Away::new(&world, has_others.then_some(other)).await;
        for _ in 0..2 {
            let repaired = world.moves.repair().await;
            let is_away = matches!(repaired, Err(Error::MediaMissing { .. }));
            assert_eq!(is_away, !has_others, "{stop:?} {repaired:?}");
            assert_eq!(count(&world, notes).await, 1, "{stop:?} {has_others}");
        }
        // The names are in the log, and only once.
        let lines = log.lines("2024/New.pdf");
        assert_eq!(lines.len(), usize::from(has_others), "{stop:?} {lines:?}");
        world.start();
        world.rename(id, "Third").await;
        assert_eq!(count(&world, notes).await, 1, "{stop:?} {has_others}");
        if has_others {
            // In most cases, only the note knows the first name.
            world.rename(other, "New").await;
            let names = world.right(other).await;
            assert_eq!(names, both("2024/New_01"), "{stop:?}");
        }

        away.come_back();
        world.read(&mut world.stored_version(id).await).await;
        world.moves.repair().await.unwrap();
        world.right(id).await;
        let mut stored = world.stored();
        stored.retain(|path| !stop.left().contains(&&**path));
        assert_eq!(stored.len(), 4, "{stop:?} {stored:?}");
        assert_eq!(count(&world, notes).await, 0, "{stop:?} {has_others}");
        world.rename(id, "Third").await;
        assert_eq!(world.right(id).await, both("2024/Third"), "{stop:?}");
        // The document knows the names of the copies as long as it is there.
        let left = i64::from(!stop.left().is_empty());
        assert_eq!(world.open().await, left, "{stop:?}");
    }
}

#[tokio::test]
async fn a_change_without_the_folder_moves_the_files_later() {
    for has_others in [false, true] {
        let log = Log::start();
        let world = World::new(sqlite().await, "{{ title }}").await;
        let mut ids = Vec::new();
        for number in 0..3 {
            ids.push(world.add("Old", &format!("{number}.pdf")).await);
        }
        let other = world.add("Other", "Other.pdf").await;
        let away = Away::new(&world, has_others.then_some(other)).await;
        for id in &ids {
            world.rename(*id, &format!("New {id}")).await;
            // Nobody sees a name that does not follow the document.
            assert!(world.stored_version(*id).await.has_hidden_name() || !has_others);
        }
        assert_eq!(world.open().await, 3, "{has_others}");
        if has_others {
            an_hour_later().await;
            let second = both(&format!("New {}", ids[1]));
            assert_ne!(world.paths(ids[1]).await, second);
            assert_eq!(world.open().await, 3);
            let missing = log.lines("pdf\" is missing");
            assert_eq!(missing.len(), 3, "{missing:?}");
        }
        away.come_back();
        if !has_others {
            world.rename(other, "Another").await;
            until("all marks are gone", async || world.open().await == 0).await;
        }
        // The last look perhaps still works, and then the next one counts.
        until("all marks are gone", async || {
            an_hour_later().await;
            tokio::time::sleep(Duration::from_millis(300)).await;
            world.open().await == 0
        })
        .await;
        for id in ids {
            assert_eq!(world.right(id).await, both(&format!("New {id}")));
            assert!(!world.stored_version(id).await.has_hidden_name());
        }
    }
}

on_every_system! {
    /// One server has read the file names. While its template runs, another
    /// server starts a move and stops just after it makes a second name.
    async fn a_check_that_keeps_the_names_cannot_end_another_move(database: TestDatabase) {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let template = "{{ title }}";
        let world = World::without_worker(database, template, None).await;
        let id = world.add("Rent", "scan.pdf").await;
        world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(world.right(id).await, both("Rent"));
        world.test.sql(&format!(
            "INSERT INTO depaper_unfinished_moves (document_id, mark, waits) VALUES ({id}, 7, FALSE)"
        )).await;

        let mut programs = programs();
        let root = world.files.root();
        symlink(&programs.own, root.join("server")).unwrap();
        programs.own = root.join("template");
        let script = r#"#!/bin/sh
set -e
cd "${0%/*}"
: > planning
steps=0
while [ ! -f proceed ]; do
    steps=$((steps + 1))
    [ "$steps" -lt 2000 ] || exit 1
    sleep 0.02
done
exec ./server "$@"
"#;
        fs::write(&programs.own, script).unwrap();
        fs::set_permissions(&programs.own, fs::Permissions::from_mode(0o700)).unwrap();
        let mut settings = settings();
        settings.names.template = Some(template.into());
        let imports = importer::open(world.test.archive.clone(), root, &programs, &settings, Duration::from_secs(60));
        let check = tokio::spawn(async move { Moves::new(imports).rename_all(|_, _| ()).await });
        let start = Instant::now();
        while !root.join("planning").exists() {
            assert!(!check.is_finished() && start.elapsed() < Duration::from_secs(30));
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        let folder = Folder::ArchiveFiles;
        let (identity, checksum) = world.files.media.read_identity(folder, "Rent.pdf").unwrap();
        let note = json!({ "files": [{
            "version": id, "part": "archive", "from": "Rent.pdf", "to": "New.pdf",
            "identity": identity.as_str(), "checksum": checksum, "was_there": false,
        }] });
        world.test.sql(&format!("UPDATE depaper_unfinished_moves SET note = '{note}'")).await;
        let extra = world.files.path(folder, "New.pdf");
        fs::hard_link(world.files.path(folder, "Rent.pdf"), &extra).unwrap();
        fs::write(root.join("proceed"), "").unwrap();
        let result = check.await.unwrap().unwrap();
        assert_eq!((result.failed, result.moved), (0, 0));
        assert_eq!(world.open().await, 1, "the other move still needs its note");
        world.moves.repair().await.unwrap();
        assert!(!extra.exists(), "an archive copy has no note after repair");
        assert_eq!(world.right(id).await, both("Rent"));
    }
}

/// An administrator has given a file its new name by hand, or the old database
/// has it under this one. Then a server stops before its own database knows it.
#[tokio::test]
async fn a_file_that_had_its_new_name_before_the_move_is_not_lost() {
    for is_needed in [false, true] {
        let old = OldDatabase::default();
        old.names(&[]);
        let world = World::without_worker(sqlite().await, "{{ title }}", Some(&old)).await;
        let id = world.add("Rent", "a.pdf").await;
        let archive = world.paths(id).await.1;
        let folder = Folder::Originals;
        let (identity, checksum) = world.files.media.read_identity(folder, "a.pdf").unwrap();
        let [from, to] = ["a.pdf", "Rent.pdf"].map(|path| world.files.path(folder, path));
        fs::rename(from, to).unwrap();
        let note = json!({ "files": [{
            "version": id, "part": "original", "from": "a.pdf", "to": "Rent.pdf",
            "identity": identity.as_str(), "checksum": checksum, "was_there": true,
        }] });
        world.rename(id, "Rent").await;
        let update = format!("UPDATE depaper_unfinished_moves SET note = '{note}'");
        world.test.sql(&update).await;
        if is_needed {
            old.names(&[(folder, "Rent.pdf")]);
        }
        // The next look asks for another name.
        world.rename(id, "Third").await;
        world.moves.repair().await.unwrap();
        assert_eq!(world.right(id).await, ("a.pdf".into(), archive));
        world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(world.right(id).await, both("Third"));
        let has_old_name = world.stored().contains(&"originals/Rent.pdf".to_owned());
        assert_eq!(has_old_name, is_needed);
        assert_eq!(world.stored().len(), 2 + usize::from(is_needed));
    }
}

/// `Rent_01` can be the second file with the name `Rent`, and the first one with
/// its own name. On some disks, `rent` is one of them too.
#[tokio::test]
async fn two_names_that_meet_in_one_turn_become_different() {
    for has_worker in [false, true] {
        let mut world = World::without_worker(sqlite().await, "{{ title }}", None).await;
        let mut ids = Vec::new();
        for (number, title) in ["Rent", "Rent", "Rent_01", "rent"].into_iter().enumerate() {
            ids.push(world.add(title, &format!("{number}.pdf")).await);
        }
        if has_worker {
            let marks = "INSERT INTO depaper_unfinished_moves (document_id, mark, waits)
                         SELECT id, 1, FALSE FROM depaper_documents";
            world.test.sql(marks).await;
            world.start();
            until("all marks are gone", async || world.open().await == 0).await;
        } else {
            let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
            assert_eq!((renamed.moved, renamed.failed), (4, 0));
        }
        let mut before = Vec::new();
        for id in &ids {
            before.push(world.right(*id).await);
        }
        let first = ["Rent", "Rent_01", "Rent_01_01"].map(both);
        assert_eq!(before[..3], first);
        let command = world.with_template("{{ title }}");
        let renamed = command.rename_all(|_, _| ()).await.unwrap();
        assert_eq!((renamed.moved, renamed.failed), (0, 0));
        for (id, before) in ids.iter().zip(before) {
            assert_eq!(world.right(*id).await, before);
        }
    }
}

on_every_system! {
    /// A turn reads the names in the notes about moves only once. After that, it
    /// asks the old database for the first time, so others work at that moment.
    async fn a_name_that_somebody_takes_during_a_turn_stays_theirs(database: TestDatabase) {
        let world = World::without_worker(database, "{{ title }}", None).await;
        world.test.sql("UPDATE depaper_installation SET takeover = 'finished'").await;
        let id = world.add("New", "Rent.pdf").await;
        let (database, media) = (world.test.database.clone(), world.files.media.clone());
        let imported = Arc::new(OnceLock::new());
        let by_hand = world.files.path(Folder::Originals, "New_01.pdf");
        let (new, path) = (Arc::clone(&imported), by_hand.clone());
        let others = OldFiles::new(move |places| {
            let (database, media, new) = (database.clone(), media.clone(), Arc::clone(&new));
            let path = path.clone();
            async move {
                // Other servers and new imports cannot take a name without it.
                let lock = media.lock(Duration::ZERO);
                assert!(matches!(lock, Err(StorageError::LockTimeout { .. })));
                let asks = |name: &str| places.contains(&(Folder::Originals, name.into()));
                // An import had the name in its note, and ends now. Only the
                // database knows the name, because the file is gone again.
                if asks("Rent.pdf") && new.get().is_none() {
                    let id = NewDocument::titled("New").insert(&database).await;
                    let path = PathColumn::Original.values(Some("New.pdf")).into_iter();
                    let update = Query::update()
                        .table(Alias::new("depaper_document_files"))
                        .values(path.map(|(column, value)| (Alias::new(column), value.into())))
                        .and_where(Expr::col(Alias::new("id")).eq(id))
                        .take();
                    database.connection().await.unwrap().execute(&update).await.unwrap();
                    new.set(id).unwrap();
                }
                // The turn has seen in the folder that this name is free.
                if asks("New_01.pdf") && !path.exists() {
                    fs::write(&path, "by hand").unwrap();
                }
                Ok(Vec::new())
            }
        });
        let moves = moves(&world.test, &world.files, "{{ title }}", Some(others));
        let renamed = moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!((renamed.moved, renamed.failed), (1, 0));
        assert_eq!(world.right(id).await, ("New_02.pdf".into(), "New.pdf".into()));
        assert_eq!(fs::read_to_string(&by_hand).unwrap(), "by hand");
        let version = world.stored_version(*imported.get().unwrap()).await;
        assert_eq!(version.shown_original(), "New.pdf");
        assert!(!world.files.path(Folder::Originals, "New.pdf").exists());
        assert_eq!(world.open().await, 0);
    }
}

/// `Rent` and `rent` are one name on some disks. Nobody knows this before the
/// folder has the first one.
async fn names_that_differ_only_in_case(files: Files, tells_apart: bool) {
    let world = World::with_files(sqlite().await, "{{ title }}", None, files).await;
    let titles = ["Rent", "rent", "Rent_01", "RENT", "rent_01"];
    let mut ids = Vec::new();
    for (number, title) in titles.into_iter().enumerate() {
        ids.push(world.add(title, &format!("{number}.pdf")).await);
    }
    let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
    assert_eq!((renamed.moved, renamed.failed), (5, 0));
    let mut before = Vec::new();
    for id in &ids {
        before.push(world.right(*id).await);
    }
    if tells_apart {
        assert_eq!(before, titles.map(both));
    }
    let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
    assert_eq!((renamed.moved, renamed.failed), (0, 0));
    for (id, before) in ids.iter().zip(before) {
        assert_eq!(world.right(*id).await, before);
    }
    assert_eq!(world.stored().len(), 10, "{:?}", world.stored());
    assert_eq!(world.open().await, 0);
}

#[tokio::test]
async fn names_that_differ_only_in_case_stay_apart() {
    let files = Files::new();
    let probe = files.root().join("Case");
    fs::write(&probe, "").unwrap();
    let tells_apart = !files.root().join("case").exists();
    names_that_differ_only_in_case(files, tells_apart).await;
}

#[tokio::test]
#[ignore = "needs a disk that ignores case, run `tools/test-disks.sh mount`"]
async fn names_that_differ_only_in_case_get_numbers() {
    let (files, _folder) = on_test_disk("any-case/media");
    names_that_differ_only_in_case(files, false).await;
}

#[tokio::test]
#[ignore = "needs a disk without links, run `tools/test-disks.sh mount`"]
async fn names_that_differ_only_in_case_get_numbers_without_links() {
    let (files, _folder) = on_test_disk("no-links");
    names_that_differ_only_in_case(files, false).await;
}

/// Two documents with the same file, as after a second import. Both should get
/// a new name, and the server stopped when only the first one of the result had
/// it. The disk has no links, so this file has no other name.
async fn stopped_twins(world: &World, to: [&str; 2], is_lower: bool, has_ids: bool) -> [i64; 2] {
    let (database, folder) = (&world.test.database, Folder::Originals);
    let time = std::time::SystemTime::now() - Duration::from_secs(1000);
    let mut twins = Vec::new();
    for from in ["2023/a.pdf", "2023/b.pdf"] {
        let id = NewDocument::titled("Rent").insert(database).await;
        world.files.write(folder, from, "the same file");
        let path = world.files.path(folder, from);
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(time).unwrap();
        world.files.give_known(database, id, from).await;
        twins.push((id, from));
    }
    if !is_lower {
        twins.reverse();
    }
    for ((id, from), to) in twins.iter().zip(to) {
        let (identity, checksum) = world.files.media.read_identity(folder, from).unwrap();
        // Some disks give each file another number at the next mount.
        let identity = match has_ids {
            true => identity.as_str(),
            false => "of the last mount",
        };
        let note = json!({ "files": [{
            "version": id, "part": "original", "from": from, "to": to,
            "identity": identity, "checksum": checksum,
        }] });
        let insert = format!(
            "INSERT INTO depaper_unfinished_moves (document_id, waits, note)
             VALUES ({id}, FALSE, '{note}')"
        );
        world.test.sql(&insert).await;
    }
    if !has_ids {
        world.test.sql("DELETE FROM depaper_file_identities").await;
    }
    let [from, to] = [twins[0].1, to[0]].map(|path| world.files.path(folder, path));
    fs::create_dir_all(to.parent().unwrap()).unwrap();
    fs::rename(from, to).unwrap();
    [twins[0].0, twins[1].0]
}

/// The same content says nothing about the owner of a file.
async fn twins_keep_their_files(files: impl Fn() -> Files, to: [&str; 2]) {
    for (is_lower, has_ids) in [(true, true), (true, false), (false, true), (false, false)] {
        let world = World::with_files(sqlite().await, "", None, files()).await;
        let twins = stopped_twins(&world, to, is_lower, has_ids).await;
        let read = async |id: i64| {
            let mut version = world.stored_version(id).await;
            let (archive, system) = (&world.test.archive, &world.test.system);
            let media = &world.files.media;
            let opened = archive.open_version(system, media, &mut version, Folder::Originals);
            let mut content = String::new();
            let mut file = opened.await.unwrap().file;
            file.read_to_string(&mut content).unwrap();
            assert_eq!(content, "the same file");
        };
        for id in twins {
            read(id).await;
        }
        for _ in 0..2 {
            world.moves.repair().await.unwrap();
            let mut stored = world.stored();
            stored.retain(|path| path.starts_with("originals/2"));
            assert_eq!(
                stored,
                ["originals/2023/a.pdf", "originals/2023/b.pdf"],
                "{is_lower} {has_ids}"
            );
            assert_eq!(world.open().await, 0, "{is_lower} {has_ids}");
        }
        for id in twins {
            read(id).await;
        }
    }
}

#[tokio::test]
async fn twins_with_one_new_name_keep_their_files() {
    twins_keep_their_files(Files::new, ["2024/Rent.pdf"; 2]).await;
}

#[tokio::test]
#[ignore = "needs a disk without links, run `tools/test-disks.sh mount`"]
async fn twins_whose_names_differ_only_in_case_keep_their_files() {
    let folders = std::cell::RefCell::new(Vec::new());
    let files = || {
        let (files, folder) = on_test_disk("no-links");
        folders.borrow_mut().push(folder);
        files
    };
    twins_keep_their_files(files, ["2024/Rent_06.pdf", "2024/rent_06.pdf"]).await;
}

/// A new media folder on one of the disks for the tests.
fn on_test_disk(name: &str) -> (Files, tempfile::TempDir) {
    let disk = std::env::temp_dir().join("depaper-test-disks").join(name);
    assert!(disk.exists(), "run tools/test-disks.sh mount");
    let folder = tempfile::tempdir_in(disk).unwrap();
    (Files::with_media(folder.path()), folder)
}

/// Without an old installation, a user can change a file by hand. The server
/// stops when it has only its new name, and the disk gives it another number.
#[tokio::test]
async fn a_file_that_was_changed_by_hand_is_found_after_a_stop() {
    for has_changed_later in [false, true] {
        let log = Log::start();
        let world = World::without_worker(sqlite().await, "{{ title }}", None).await;
        let id = world.add("Rent", "a.pdf").await;
        let archive = world.paths(id).await.1;
        let folder = Folder::Originals;
        world.files.write(folder, "a.pdf", "changed by hand");
        let (_, checksum) = world.files.media.read_identity(folder, "a.pdf").unwrap();
        let note = json!({ "files": [{
            "version": id, "part": "original", "from": "a.pdf", "to": "Rent.pdf",
            "identity": "of the last mount", "checksum": checksum,
        }] });
        world.rename(id, "Rent").await;
        let update = format!("UPDATE depaper_unfinished_moves SET note = '{note}'");
        world.test.sql(&update).await;
        let [from, to] = ["a.pdf", "Rent.pdf"].map(|path| world.files.path(folder, path));
        fs::rename(from, &to).unwrap();
        if has_changed_later {
            fs::write(&to, "changed again").unwrap();
        }
        let content = fs::read_to_string(&to).unwrap();
        for _ in 0..2 {
            let mut version = world.stored_version(id).await;
            let (shared, system) = (&world.test.archive, &world.test.system);
            let opened = shared.open_version(system, &world.files.media, &mut version, folder);
            let mut opened = opened.await.unwrap();
            let mut read = String::new();
            opened.file.read_to_string(&mut read).unwrap();
            assert_eq!(read, content);
            world.moves.repair().await.unwrap();
        }
        // Nobody can be sure about a file that nobody has read, so it stays, and
        // the note too.
        let place = if has_changed_later {
            "Rent.pdf"
        } else {
            "a.pdf"
        };
        let mut there = [format!("archive/{archive}"), format!("originals/{place}")];
        there.sort();
        assert_eq!(world.stored(), there);
        let lines = log.lines("the right file is neither at");
        assert_eq!(lines.len(), usize::from(has_changed_later));
        assert!(
            lines.iter().all(|line| line.contains("Rent.pdf")),
            "{lines:?}"
        );
    }
}

/// A share or a disk that takes no change for now is not the fault of any
/// document.
#[tokio::test]
#[ignore = "needs a read-only disk, run `tools/test-disks.sh mount`"]
async fn a_disk_that_takes_no_change_lets_the_moves_wait() {
    let log = Log::start();
    let media = std::env::temp_dir().join("depaper-test-disks/read-only/media");
    assert!(media.exists(), "run tools/test-disks.sh mount");
    let files = Files::with_media(&media);
    let mut world = World::with_files(sqlite().await, "{{ title }}", None, files).await;
    let id = NewDocument::titled("Rent")
        .insert(&world.test.database)
        .await;
    let path = "UPDATE depaper_document_files SET original_path = 'a.txt', archive_path = NULL";
    world.test.sql(path).await;
    world.start();
    world.rename(id, "New").await;
    for _ in 0..3 {
        assert_eq!(world.open().await, 1);
        an_hour_later().await;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    assert_eq!(world.open().await, 1);
    // The log blames the disk, and no document.
    assert!(!log.lines("read-only file system").is_empty());
    assert_eq!(log.lines("the files of the document").len(), 0);
}

#[tokio::test]
async fn only_the_archive_file_is_missing() {
    let world = World::without_worker(sqlite().await, "{{ title }}", None).await;
    let id = world.add("Rent", "a.pdf").await;
    let paths = world.paths(id).await;
    fs::remove_file(world.files.path(Folder::ArchiveFiles, &paths.1)).unwrap();
    let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
    assert_eq!(
        renamed,
        Renamed {
            documents: 1,
            failed: 1,
            ..Default::default()
        }
    );
    assert_eq!(world.paths(id).await, paths);
    assert_eq!(world.stored(), ["originals/a.pdf"]);
}

#[tokio::test]
async fn a_client_can_save_what_it_has_read_before_the_move() {
    let world = World::without_worker(sqlite().await, "{{ title }}", None).await;
    let id = world.add("Rent", "Rent.pdf").await;
    let seen = world.rename(id, "New").await.modified_at;
    let since = |time, title: &str| DocumentInput {
        title: Some(title.into()),
        unchanged_since: Some(time),
        ..Default::default()
    };
    // Two moves in a row, and nothing else.
    world.moves.rename_all(|_, _| ()).await.unwrap();
    let first = world.modified_at(id).await;
    let other = world.with_template("{{ title }}-{{ doc_pk }}");
    other.rename_all(|_, _| ()).await.unwrap();
    assert!(seen < first && first < world.modified_at(id).await);
    for time in [seen, first] {
        let changed = world.change(id, since(time, "Another")).await;
        assert!(changed.is_ok(), "{changed:?}");
        // A change is not a move.
        let refused = world.change(id, since(time, "Third")).await;
        assert!(
            matches!(refused, Err(Error::ChangedMeanwhile)),
            "{refused:?}"
        );
        let back = "UPDATE depaper_documents SET modified_at = moved_at";
        world.test.sql(back).await;
    }
    let refused = world.change(id, since(seen - 1, "Third")).await;
    assert!(
        matches!(refused, Err(Error::ChangedMeanwhile)),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_change_does_not_wait_long_for_the_folder() {
    let world = World::new(sqlite().await, "{{ title }}").await;
    let id = world.add("Rent", "Rent.pdf").await;
    let lock = world.files.media.lock(Duration::from_secs(10)).unwrap();
    let start = Instant::now();
    let changed = world.rename(id, "New").await;
    let took = start.elapsed().as_secs_f64();
    assert!((4.9..8.0).contains(&took), "{took}");
    assert_eq!(changed.title, "New");
    assert_eq!(world.paths(id).await.0, "Rent.pdf");
    drop(lock);
    until("the file has the new name", async || {
        world.paths(id).await == both("New")
    })
    .await;
    world.right(id).await;
}

/// A workflow can give the document to somebody else while the original request waits
/// for a move. Its answer keeps the version that the editor saved.
#[tokio::test]
async fn a_move_does_not_show_a_later_private_change() {
    let world = World::new(sqlite().await, "{{ title }}").await;
    let test = &world.test;
    let (anna, _) = test
        .user("anna", &["view_document", "change_document"])
        .await;
    let (ben, _) = test.user("ben", &[]).await;
    let mut rent = NewDocument::titled("Rent");
    rent.owner = Some(anna);
    let id = world.insert(&rent, "Rent.pdf").await;
    let actor = test.actor(anna).await;
    let document = test.archive.open::<Document>(&actor, id).await.unwrap();
    let input = DocumentInput {
        title: Some("Lease".into()),
        ..Default::default()
    };
    let lock = world.files.media.lock(Duration::from_secs(10)).unwrap();
    let other = async {
        until("the move is pending", async || world.open().await == 1).await;
        // The second change commits before the worker can finish the move.
        test.sql(&format!(
            "UPDATE depaper_documents SET owner_id = {ben}, title = 'Private', \
             modified_at = modified_at + 1 WHERE id = {id}"
        ))
        .await;
        drop(lock);
    };
    let details = (DocumentDetails::all(), false);
    let sharing = SharingInput::default();
    let (saved, ()) = tokio::join!(document.change(&input, &sharing, details), other);
    assert_eq!(saved.unwrap().shown().unwrap().object.title, "Lease");
}

/// The server looks at the names once for both, and the second one finds nothing
/// to do. Its client still gets the names.
#[tokio::test]
async fn two_changes_at_once_both_return_the_new_names() {
    let world = World::new(sqlite().await, "{{ title }}").await;
    let id = world.add("Rent", "Rent.pdf").await;
    let lock = world.files.media.lock(Duration::from_secs(10)).unwrap();
    let second = async {
        until("the first change has a mark", async || {
            world.open().await == 1
        })
        .await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        world.rename(id, "Two").await
    };
    let release = async {
        let is_changed = "depaper_documents WHERE title = 'Two'";
        until("the second change", async || {
            count(&world, is_changed).await == 1
        })
        .await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        drop(lock);
    };
    let (first, second, ()) = tokio::join!(world.rename(id, "One"), second, release);
    assert_eq!(world.right(id).await, both("Two"));
    let now = world.modified_at(id).await;
    for changed in [first, second] {
        assert_eq!(changed.modified_at, now);
        let file = changed.first_file().unwrap();
        assert_eq!(file.archive_path.as_deref(), Some("Two.pdf"));
    }
}

/// The second change comes when the first one has a new name for the file, but
/// has not written it down.
#[tokio::test]
async fn a_name_that_was_not_used_is_free_for_the_next_look() {
    let old = OldDatabase::default();
    old.names(&[]);
    let mut world = World::without_worker(sqlite().await, "{{ title }}", Some(&old)).await;
    let id = world.add("Rent", "Rent.pdf").await;
    let (asked, go) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let is_first = Arc::new(AtomicBool::new(true));
    let question = {
        let (asked, go) = (Arc::clone(&asked), Arc::clone(&go));
        OldFiles::new(move |_| {
            let (asked, go) = (Arc::clone(&asked), Arc::clone(&go));
            let is_first = is_first.swap(false, Ordering::Relaxed);
            async move {
                if is_first {
                    asked.notify_one();
                    go.notified().await;
                }
                Ok(Vec::new())
            }
        })
    };
    world.moves = moves(&world.test, &world.files, "{{ title }}", Some(question));
    world.start();
    let second = async {
        asked.notified().await;
        let input = DocumentInput {
            archive_serial_number: Some(Some(7)),
            ..Default::default()
        };
        world.change(id, input).await.unwrap()
    };
    let release = async {
        let is_changed = "depaper_documents WHERE archive_serial_number = 7";
        until("the second change", async || {
            count(&world, is_changed).await == 1
        })
        .await;
        go.notify_one();
    };
    let (first, second, ()) = tokio::join!(world.rename(id, "New"), second, release);
    assert_eq!(world.right(id).await, both("New"));
    let now = world.modified_at(id).await;
    assert_eq!([first.modified_at, second.modified_at], [now, now]);
}

#[tokio::test]
async fn a_file_of_the_old_database_keeps_its_name_too() {
    let old = OldDatabase::default();
    let world = World::beside(sqlite().await, "{{ title }}", Some(&old)).await;
    let id = world.add("Rent", "Rent.pdf").await;
    let archive = world.paths(id).await.1;
    old.names(&[
        (Folder::Originals, "Rent.pdf"),
        (Folder::ArchiveFiles, &archive),
    ]);
    world.rename(id, "New").await;
    assert_eq!(world.right(id).await, both("New"));
    let expected = [
        format!("archive/{archive}"),
        "archive/New.pdf".into(),
        "originals/New.pdf".into(),
        "originals/Rent.pdf".into(),
    ];
    assert_eq!(world.stored(), expected);
    // The next name is only one of Depaper.
    world.rename(id, "Third").await;
    assert_eq!(world.right(id).await, both("Third"));
    assert_eq!(world.stored().len(), 4);
    // The old name has this very file.
    world.rename(id, "Rent").await;
    let (original, _) = world.right(id).await;
    assert_eq!(original, "Rent.pdf");
    assert_eq!(world.stored().len(), 3);
    world.rename(id, "Last").await;
    assert_eq!(world.stored().len(), 4);

    // Nobody can ask, so nothing moves and nothing goes.
    old.close();
    world.rename(id, "Unknown").await;
    assert_eq!(world.right(id).await, both("Last"));
    assert_eq!(world.open().await, 1);
    old.names(&[]);
    let renamed = moves(
        &world.test,
        &world.files,
        "{{ title }}",
        Some(old.question()),
    );
    let renamed = renamed.rename_all(|_, _| ()).await.unwrap();
    assert_eq!((renamed.moved, renamed.failed, renamed.waiting), (1, 0, 0));
    assert_eq!(world.right(id).await, both("Unknown"));
    assert_eq!(
        world.stored(),
        ["archive/Unknown.pdf", "originals/Unknown.pdf"]
    );
    assert_eq!(world.open().await, 0);
}

/// Where a server can stop while it moves an original and its archive file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Noted,
    /// Only the original has its second name.
    FirstLink,
    Links,
    /// The new names are on another disk.
    Copies,
    /// The files cannot have two names.
    Renamed,
    Final,
    FinalCopies,
    FirstGone,
    AllGone,
}

impl Stop {
    const ALL: [Self; 9] = [
        Self::Noted,
        Self::FirstLink,
        Self::Links,
        Self::Copies,
        Self::Renamed,
        Self::Final,
        Self::FinalCopies,
        Self::FirstGone,
        Self::AllGone,
    ];

    fn is_final(self) -> bool {
        use Stop::{AllGone, Final, FinalCopies, FirstGone};
        [Final, FinalCopies, FirstGone, AllGone].contains(&self)
    }

    /// The files that stay without a document. Here everything is on one disk,
    /// and there nobody knows whether a file is a copy.
    fn left(self) -> &'static [&'static str] {
        match self {
            Self::Copies => &["archive/2024/New.pdf", "originals/2024/New.pdf"],
            _ => &[],
        }
    }
}

/// The state that a server leaves when it stops there. The document is called
/// `New`, and its original is still `a.pdf` for everybody who does not know the
/// note.
async fn stopped_at(world: &World, stop: Stop) -> i64 {
    let id = world.add("Rent", "2023/a.pdf").await;
    world.rename(id, "New").await;
    let archive = world.paths(id).await.1;
    let parts = [
        (Folder::Originals, "original", "2023/a.pdf"),
        (Folder::ArchiveFiles, "archive", &*archive),
    ];
    let mut files = Vec::new();
    for (index, (folder, part, from)) in parts.into_iter().enumerate() {
        let (identity, checksum) = world.files.media.read_identity(folder, from).unwrap();
        files.push(json!({
            "version": id,
            "part": part,
            "from": from,
            "to": "2024/New.pdf",
            "identity": identity.as_str(),
            "checksum": checksum,
        }));
        let [old, new] = [from, "2024/New.pdf"].map(|path| world.files.path(folder, path));
        if stop == Stop::Noted || (stop == Stop::FirstLink && index == 1) {
            continue;
        }
        fs::create_dir_all(new.parent().unwrap()).unwrap();
        match stop {
            Stop::Copies | Stop::FinalCopies => {
                fs::copy(&old, &new).unwrap();
                let time = fs::metadata(&old).unwrap().modified().unwrap();
                fs::File::options()
                    .write(true)
                    .open(&new)
                    .unwrap()
                    .set_modified(time)
                    .unwrap();
            }
            _ => fs::hard_link(&old, &new).unwrap(),
        }
        if matches!(stop, Stop::Renamed | Stop::AllGone) || (stop == Stop::FirstGone && index == 0)
        {
            fs::remove_file(old).unwrap();
        }
    }
    let note = json!({ "files": files }).to_string();
    let mut connection = world.test.database.connection().await.unwrap();
    let update = Query::update()
        .table(Alias::new("depaper_unfinished_moves"))
        .value(Alias::new("note"), note)
        .take();
    connection.execute(&update).await.unwrap();
    if stop.is_final() {
        drop(connection);
        finish(world).await;
    }
    id
}

/// The database has the new names.
async fn finish(world: &World) {
    let paths = [PathColumn::Original, PathColumn::Archive];
    let paths = paths.map(|column| column.values(Some("2024/New.pdf")));
    let paths = paths.into_iter().flatten();
    let update = Query::update()
        .table(Alias::new("depaper_document_files"))
        .values(paths.map(|(column, value)| (Alias::new(column), value.into())))
        .take();
    let mut connection = world.test.database.connection().await.unwrap();
    connection.execute(&update).await.unwrap();
    drop(connection);
    let marks = "UPDATE depaper_unfinished_moves SET mark = NULL";
    world.test.sql(marks).await;
}

async fn competing_moves(database: TestDatabase) -> (World, i64, i64, PathBuf, PathBuf) {
    competing_beside(database, None).await
}

async fn competing_beside(
    database: TestDatabase,
    old: Option<&OldDatabase>,
) -> (World, i64, i64, PathBuf, PathBuf) {
    let world = World::without_worker(database, "{{ title }}", old).await;
    let first = world.add("First", "first.pdf").await;
    let second = world.add("Second", "second.pdf").await;
    let folder = Folder::ArchiveFiles;
    let target = "Rent_v2.pdf";
    let extra = world.files.path(folder, target);
    for id in [first, second] {
        world.rename(id, "Rent").await;
        let (_, from) = world.right(id).await;
        let (identity, checksum) = world.files.media.read_identity(folder, &from).unwrap();
        let note = json!({"files":[{
            "part":"archive", "version":id, "from":from, "to":target,
            "identity":identity.as_str(), "checksum":checksum,
        }]});
        let update = Query::update()
            .table(Alias::new("depaper_unfinished_moves"))
            .value(Alias::new("note"), note.to_string())
            .and_where(Expr::col(Alias::new("document_id")).eq(id))
            .take();
        let mut connection = world.test.database.connection().await.unwrap();
        connection.execute(&update).await.unwrap();
    }
    // Only one name reached disk before the stop. Both versions still have
    // their original paths in the database.
    let (_, archive) = world.paths(first).await;
    let kept = world.files.path(folder, &archive);
    (world, first, second, kept, extra)
}

on_every_system! {
    async fn two_interrupted_moves_must_not_forget_a_shared_destination(database: TestDatabase) {
        let (world, first, second, kept, extra) = competing_moves(database).await;
        fs::hard_link(kept, &extra).unwrap();
        world.moves.repair().await.unwrap();
        world.right(first).await;
        world.right(second).await;
        let saved = format!(
            "depaper_unfinished_moves WHERE document_id = {first} AND old_names IS NOT NULL"
        );
        assert_eq!(count(&world, &saved).await, 1);
        assert_eq!(count(&world, "depaper_unfinished_moves WHERE old_names IS NOT NULL").await, 1);
        world.moves.rename_all(|_, _| ()).await.unwrap();
        world.right(first).await;
        world.right(second).await;
        assert!(!extra.exists());
        assert_eq!(world.open().await, 0);
    }
}

on_every_system! {
    async fn two_interrupted_moves_leave_an_independent_copy_alone(database: TestDatabase) {
        let (world, first, second, kept, extra) = competing_moves(database).await;
        fs::copy(&kept, &extra).unwrap();
        let content = fs::read(&kept).unwrap();
        world.moves.repair().await.unwrap();
        assert_eq!(count(&world, "depaper_unfinished_moves WHERE old_names IS NOT NULL").await, 0);
        world.moves.rename_all(|_, _| ()).await.unwrap();
        world.right(first).await;
        world.right(second).await;
        assert_eq!(fs::read(extra).unwrap(), content);
        assert_eq!(world.open().await, 0);
    }
}

on_every_system! {
    async fn two_interrupted_moves_recheck_a_link_before_cleanup(database: TestDatabase) {
        let (world, first, second, kept, extra) = competing_moves(database).await;
        fs::hard_link(&kept, &extra).unwrap();
        world.moves.repair().await.unwrap();
        fs::remove_file(&extra).unwrap();
        let content = fs::read(&kept).unwrap();
        fs::copy(&kept, &extra).unwrap();
        world.moves.rename_all(|_, _| ()).await.unwrap();
        world.right(first).await;
        world.right(second).await;
        assert_eq!(fs::read(extra).unwrap(), content);
        assert_eq!(world.open().await, 0);
    }
}

on_every_system! {
    async fn two_interrupted_moves_recognize_a_link_after_a_time_change(database: TestDatabase) {
        let (world, first, second, kept, extra) = competing_moves(database).await;
        fs::hard_link(kept, &extra).unwrap();
        let time = std::time::SystemTime::now() - Duration::from_secs(1000);
        fs::File::open(&extra).unwrap().set_modified(time).unwrap();
        world.moves.repair().await.unwrap();
        world.moves.rename_all(|_, _| ()).await.unwrap();
        world.right(first).await;
        world.right(second).await;
        assert!(!extra.exists());
        assert_eq!(world.open().await, 0);
    }
}

on_every_system! {
    async fn two_interrupted_moves_must_not_adopt_a_replacement_when_the_file_is_missing(database: TestDatabase) {
        let (world, first, second, kept, extra) = competing_moves(database).await;
        fs::hard_link(&kept, &extra).unwrap();
        world.moves.repair().await.unwrap();
        fs::remove_file(&extra).unwrap();
        fs::copy(&kept, &extra).unwrap();
        let content = fs::read(&kept).unwrap();
        let previous = world.paths(first).await.1;
        fs::remove_file(kept).unwrap();
        world.rename(first, "Rent_v2").await;
        world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(world.paths(first).await.1, previous);
        // On a case-sensitive disk use two directory entries to make both
        // spellings resolve to the same independent replacement.
        let alias = extra.with_file_name("rent_v2.pdf");
        if !alias.exists() {
            fs::hard_link(&extra, &alias).unwrap();
        }
        world.rename(first, "rent_v2").await;
        world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(world.paths(first).await.1, previous);
        assert_eq!(fs::read(alias).unwrap(), content);
        assert_eq!(fs::read(extra).unwrap(), content);
        world.right(second).await;
    }

    async fn two_interrupted_moves_cannot_give_a_replacement_to_the_trash(database: TestDatabase) {
        let old = OldDatabase::default();
        let (world, first, second, kept, extra) = competing_beside(database, Some(&old)).await;
        old.names(&[(Folder::Originals, "first.pdf")]);
        fs::hard_link(&kept, &extra).unwrap();
        world.moves.repair().await.unwrap();
        fs::remove_file(&extra).unwrap();
        fs::copy(&kept, &extra).unwrap();
        let content = fs::read(&kept).unwrap();
        world.rename(first, "Rent_v2").await;
        world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_ne!(world.right(first).await.1, "Rent_v2.pdf");
        old.names(&[]);
        let (archive, system) = (&world.test.archive, &world.test.system);
        archive.move_to_trash(system, first).await.unwrap();
        let trash = world.files.trash_with_folder(archive);
        assert_eq!(trash.empty(system, None).await.unwrap(), [first]);
        assert_eq!(fs::read(extra).unwrap(), content);
        world.right(second).await;
    }
}

#[tokio::test]
async fn the_only_name_of_one_twin_can_be_a_second_link_of_the_other() {
    let world = World::without_worker(sqlite().await, "", None).await;
    let target = "2024/Rent.pdf";
    stopped_twins(&world, [target; 2], true, true).await;
    let path = |name| world.files.path(Folder::Originals, name);
    let extra = path(target);
    let first = path("2023/a.pdf");
    let second = path("2023/b.pdf");
    fs::remove_file(&second).unwrap();
    fs::hard_link(&extra, &second).unwrap();
    for _ in 0..2 {
        world.moves.repair().await.unwrap();
    }
    assert_eq!(fs::read_to_string(first).unwrap(), "the same file");
    assert_eq!(fs::read_to_string(second).unwrap(), "the same file");
    assert!(!extra.exists());
    world.moves.rename_all(|_, _| ()).await.unwrap();
    assert_eq!(world.open().await, 0);
}

#[tokio::test]
async fn a_removal_leaves_an_independent_replacement_of_the_shared_link() {
    let (world, first, second, kept, extra) = competing_moves(sqlite().await).await;
    fs::hard_link(&kept, &extra).unwrap();
    world.moves.repair().await.unwrap();
    assert!(extra.exists());
    fs::remove_file(&extra).unwrap();
    let content = fs::read(&kept).unwrap();
    fs::copy(&kept, &extra).unwrap();
    let (archive, system) = (&world.test.archive, &world.test.system);
    archive.move_to_trash(system, first).await.unwrap();
    let trash = world.files.trash_with_folder(archive);
    assert_eq!(trash.empty(system, None).await.unwrap(), [first]);
    assert_eq!(fs::read(extra).unwrap(), content);
    world.right(second).await;
}

#[tokio::test]
async fn the_next_start_ends_a_move_that_stopped_anywhere() {
    let log = Log::start();
    for stop in Stop::ALL {
        let world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
        let id = stopped_at(&world, stop).await;
        for _ in 0..2 {
            world.moves.repair().await.unwrap();
            let (original, archive) = world.right(id).await;
            assert_eq!(original == "2024/New.pdf", stop.is_final(), "{stop:?}");
            // Nothing has two names, and no folder is empty.
            let own = [
                format!("archive/{archive}"),
                format!("originals/{original}"),
            ];
            let left = stop.left().iter().map(|path| (*path).to_owned());
            let mut expected: Vec<_> = own.into_iter().chain(left).collect();
            expected.sort();
            assert_eq!(world.stored(), expected, "{stop:?}");
            assert_eq!(world.open().await, i64::from(!stop.is_final()), "{stop:?}");
        }
        for path in stop.left() {
            let line = log.lines(path);
            assert!(!line.is_empty(), "{stop:?} {path}");
            fs::remove_file(world.files.root().join("media/documents").join(path)).unwrap();
        }
        world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(world.right(id).await, both("2024/New"), "{stop:?}");
        let expected = ["archive/2024/New.pdf", "originals/2024/New.pdf"];
        assert_eq!(world.stored(), expected, "{stop:?}");
        assert_eq!(world.open().await, 0, "{stop:?}");
    }
}

#[tokio::test]
async fn a_removal_takes_all_names_of_a_move_that_stopped() {
    let all = Stop::ALL.map(|stop| [(stop, false), (stop, true)]);
    for (stop, is_repaired) in all.into_iter().flatten() {
        let world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
        let id = stopped_at(&world, stop).await;
        // A copy that nobody could remove goes with its document.
        if is_repaired {
            world.moves.repair().await.unwrap();
            let left = stop.left().len();
            assert_eq!(world.stored().len(), 2 + left, "{stop:?}");
        }
        let (archive, system) = (&world.test.archive, &world.test.system);
        archive.move_to_trash(system, id).await.unwrap();
        let trash = world.files.trash_with_folder(archive);
        assert_eq!(trash.empty(system, None).await.unwrap(), [id], "{stop:?}");
        assert!(world.stored().is_empty(), "{stop:?} {:?}", world.stored());
        let set_aside = world.files.set_aside();
        assert_eq!(set_aside.len(), 1, "{stop:?} {set_aside:?}");
        assert_eq!(set_aside[0].1, format!("{:?} of {id}", Folder::Originals));
        assert_eq!(world.open().await, 0, "{stop:?}");
        assert_eq!(count(&world, "depaper_unfinished_removals").await, 0);
    }
}

#[tokio::test]
async fn a_document_comes_back_from_the_trash_after_a_move_that_stopped() {
    let all = Stop::ALL.map(|stop| [(stop, false), (stop, true)]);
    for (stop, is_repaired_there) in all.into_iter().flatten() {
        let world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
        let id = stopped_at(&world, stop).await;
        let (archive, system) = (&world.test.archive, &world.test.system);
        archive.move_to_trash(system, id).await.unwrap();
        if is_repaired_there {
            world.moves.repair().await.unwrap();
            world.right(id).await;
        }
        let trash = world.files.trash(archive);
        trash.restore(system, &[id]).await.unwrap();
        world.read(&mut world.stored_version(id).await).await;

        world.moves.repair().await.unwrap();
        world.right(id).await;
        for path in stop.left() {
            fs::remove_file(world.files.root().join("media/documents").join(path)).unwrap();
        }
        world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(world.right(id).await, both("2024/New"), "{stop:?}");
        let expected = ["archive/2024/New.pdf", "originals/2024/New.pdf"];
        assert_eq!(world.stored(), expected, "{stop:?}");
        assert_eq!(world.open().await, 0, "{stop:?}");
    }
}

async fn join(world: &World, root: i64, other: i64) {
    let actor = many::administrator(&world.test).await;
    let others = [other];
    let joined = many::join_documents(&world.test, &actor, root, &others, None);
    joined.await.unwrap().unwrap();
}

/// The files of a document belong to another one from one moment to the next, and
/// some of them have only the names in the note.
#[tokio::test]
async fn a_document_becomes_a_version_after_a_move_that_stopped() {
    for stop in Stop::ALL {
        let world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
        let id = stopped_at(&world, stop).await;
        let root = world.add("Contract", "root.pdf").await;
        join(&world, root, id).await;
        let (archive, system) = (&world.test.archive, &world.test.system);
        let version = archive.stored_version(system, root, Some(id)).await;
        world.read(&mut version.unwrap()).await;

        world.moves.repair().await.unwrap();
        world.right(id).await;
        for path in stop.left() {
            fs::remove_file(world.files.root().join("media/documents").join(path)).unwrap();
        }
        world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(world.right(root).await, both("2024/Contract"), "{stop:?}");
        assert_eq!(world.right(id).await, both("2024/Contract_v2"), "{stop:?}");
        assert_eq!(world.stored().len(), 4, "{stop:?} {:?}", world.stored());
        assert_eq!(world.open().await, 0, "{stop:?}");
    }
}

#[tokio::test]
async fn the_old_names_of_a_document_go_after_it_became_a_version() {
    let old = OldDatabase::default();
    let world = World::beside(sqlite().await, "{{ title }}", Some(&old)).await;
    let root = world.add("Contract", "Contract.pdf").await;
    let id = world.add("Rent", "Rent.pdf").await;
    let archive = world.paths(id).await.1;
    old.names(&[
        (Folder::Originals, "Rent.pdf"),
        (Folder::ArchiveFiles, &archive),
    ]);
    world.rename(id, "New").await;
    join(&world, root, id).await;
    // Nobody asks for the new names, so the server has to see the work itself.
    until("the version has its name", async || {
        world.paths(id).await == both("Contract_v2")
    })
    .await;
    let old_name = "originals/Rent.pdf".to_owned();
    assert!(world.stored().contains(&old_name));

    old.names(&[]);
    let renamed = moves(
        &world.test,
        &world.files,
        "{{ title }}",
        Some(old.question()),
    );
    renamed.rename_all(|_, _| ()).await.unwrap();
    let expected = [
        "archive/Contract.pdf",
        "archive/Contract_v2.pdf",
        "originals/Contract.pdf",
        "originals/Contract_v2.pdf",
    ];
    assert_eq!(world.stored(), expected);
    world.right(id).await;
    assert_eq!(world.open().await, 0);
}

/// A damaged database or a later version can have such a text. It can be the only
/// way to a file, so nobody writes over it.
#[tokio::test]
async fn a_note_that_nobody_can_read_stays() {
    for (column, has_mark) in [("note", false), ("note", true), ("old_names", false)] {
        let mut world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
        let id = stopped_at(&world, Stop::Links).await;
        let other = world.add("Contract", "other.pdf").await;
        let mark = if has_mark { "mark" } else { "NULL" };
        let damage = format!(
            "UPDATE depaper_unfinished_moves SET mark = {mark}, note = NULL, {column} = '{{'"
        );
        world.test.sql(&damage).await;
        let texts = format!("depaper_unfinished_moves WHERE {column} = '{{'");
        let before = world.right(id).await;

        world.moves.repair().await.unwrap();
        world.moves.rename_all(|_, _| ()).await.unwrap();
        assert_eq!(world.right(other).await, both("2024/Contract"));
        assert_eq!(count(&world, &texts).await, 1, "{column} {has_mark}");
        let actor = many::administrator(&world.test).await;
        for (root, one) in [(id, other), (other, id)] {
            let joined = many::join_documents(&world.test, &actor, root, &[one], None).await;
            let words = joined.unwrap().unwrap_err();
            assert!(words.contains("The log of the server"), "{words}");
        }
        world.start();
        world.rename(id, "Third").await;
        world.rename(other, "Lease").await;
        assert_eq!(world.right(other).await, both("2024/Lease"));
        assert_eq!(world.right(id).await, before, "{column} {has_mark}");
        assert_eq!(count(&world, &texts).await, 1, "{column} {has_mark}");
    }
}

/// On some disks, `A.pdf` and `a.pdf` are one file. As long as another document
/// has one of them without a file, nobody can say which disk this is.
#[tokio::test]
async fn an_old_name_in_doubt_stays_known() {
    let world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
    let id = stopped_at(&world, Stop::Final).await;
    let database = &world.test.database;
    let other = NewDocument::titled("Other").insert(database).await;
    // On a case-insensitive disk A.pdf is still a hard link to New.pdf.
    // Give the other document its own file without overwriting the first one.
    let alternate = world.files.path(Folder::Originals, "2023/A.pdf");
    if alternate.exists() {
        fs::remove_file(&alternate).unwrap();
    }
    world.files.give(database, other, "2023/A.pdf").await;
    fs::remove_file(alternate).unwrap();
    // On a disk that does not tell them apart, this was the old name too.
    let old = world.files.path(Folder::Originals, "2023/a.pdf");
    if !old.exists() {
        fs::hard_link(world.files.path(Folder::Originals, "2024/New.pdf"), &old).unwrap();
    }
    let has_old_name = || {
        let stored = world.stored();
        stored.contains(&"originals/2023/a.pdf".to_owned())
    };
    for _ in 0..2 {
        world.moves.repair().await.unwrap();
        assert_eq!(world.right(id).await, both("2024/New"));
        assert!(has_old_name());
        assert_eq!(world.open().await, 1);
    }
    let remove = format!("DELETE FROM depaper_documents WHERE id = {other}");
    world.test.sql(&remove).await;
    world.moves.rename_all(|_, _| ()).await.unwrap();
    assert!(!has_old_name());
    assert_eq!(world.open().await, 0);
}

#[tokio::test]
async fn a_reader_finds_the_files_of_a_move_that_stopped() {
    for stop in Stop::ALL {
        let world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
        let id = stopped_at(&world, stop).await;
        // As if they came from before Depaper noted what it sees.
        for has_identities in [true, false] {
            if !has_identities {
                world.test.sql("DELETE FROM depaper_file_identities").await;
            }
            world.read(&mut world.stored_version(id).await).await;
        }
    }
}

#[tokio::test]
async fn a_reader_with_an_old_answer_gets_the_right_file() {
    for has_old_data in [false, true] {
        let world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
        if has_old_data {
            let taken = "UPDATE depaper_installation SET takeover = 'finished'";
            world.test.sql(taken).await;
        }
        let id = stopped_at(&world, Stop::Noted).await;
        let mut before = world.stored_version(id).await;
        let last = Path::new(&before.shown_archive().unwrap()).to_owned();
        for (folder, old) in [
            (Folder::Originals, "2023/a.pdf".as_ref()),
            (Folder::ArchiveFiles, &*last),
        ] {
            let [old, new] = [old, "2024/New.pdf".as_ref()]
                .map(|path: &Path| world.files.path(folder, path.to_str().unwrap()));
            fs::create_dir_all(new.parent().unwrap()).unwrap();
            fs::rename(&old, new).unwrap();
            fs::write(&old, "of somebody else").unwrap();
        }
        finish(&world).await;
        world.read(&mut before).await;
        assert_eq!(before.shown_original(), "2024/New.pdf");
        assert_eq!(before.shown_archive().as_deref(), Some("2024/New.pdf"));
    }
}

/// The move can end between the look at its note and the opening of the file, and
/// then the new name can go to another document.
#[test]
fn a_reader_does_not_get_the_next_file_with_a_noted_name() {
    // With one thread for files, the test can stop a reader before it opens one.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build();
    runtime.unwrap().block_on(async {
        let world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
        let id = stopped_at(&world, Stop::Renamed).await;
        let mut version = world.stored_version(id).await;
        let (archive, media) = (world.test.archive.clone(), world.files.media.clone());
        let reader = tokio::spawn(async move {
            let (system, folder) = (Actor::system(), Folder::Originals);
            let opened = archive.open_version(&system, &media, &mut version, folder);
            let mut content = String::new();
            let mut file = opened.await.unwrap().file;
            file.read_to_string(&mut content).unwrap();
            content
        });
        // It looks for the old name first.
        tokio::task::yield_now().await;
        let (go, wait) = std::sync::mpsc::channel();
        let thread = tokio::task::spawn_blocking(move || wait.recv().unwrap());
        // Now it reads the note.
        tokio::time::sleep(Duration::from_millis(500)).await;
        let [noted, next] =
            ["2024/New.pdf", "2024/Next.pdf"].map(|path| world.files.path(Folder::Originals, path));
        fs::rename(&noted, next).unwrap();
        fs::write(&noted, "of somebody else").unwrap();
        for change in [
            "UPDATE depaper_document_files SET original_path = '2024/Next.pdf'",
            "DELETE FROM depaper_unfinished_moves",
        ] {
            world.test.sql(change).await;
        }
        go.send(()).unwrap();
        thread.await.unwrap();
        assert_eq!(reader.await.unwrap(), format!("Originals of {id}"));
    });
}

/// A file that is not there is an error, also while its move is noted.
#[tokio::test]
async fn a_reader_does_not_wait_for_a_file_that_is_missing() {
    let world = World::without_worker(sqlite().await, "2024/{{ title }}", None).await;
    let id = stopped_at(&world, Stop::Noted).await;
    fs::remove_file(world.files.path(Folder::Originals, "2023/a.pdf")).unwrap();
    let mut version = world.stored_version(id).await;
    let start = Instant::now();
    for _ in 0..2 {
        let (archive, system) = (&world.test.archive, &world.test.system);
        let (media, folder) = (&world.files.media, Folder::Originals);
        let error = archive
            .open_version(system, media, &mut version, folder)
            .await;
        assert!(matches!(error, Err(NotOpened::Storage(_))), "{error:?}");
        world.test.sql("DELETE FROM depaper_unfinished_moves").await;
    }
    assert!(start.elapsed() < Duration::from_secs(5));
}

/// The owner of a document learns nothing about a label that is hidden from
/// them.
#[tokio::test]
async fn a_path_with_a_hidden_label_goes_with_the_label() {
    let world = World::new(sqlite().await, FORMAT).await;
    let (owner, _) = world.test.user("ada", &["view_document"]).await;
    let secret = world.test.create::<Correspondent>(named("Secret")).await;
    let id = world.add("Rent", "2024/none/Rent.pdf").await;
    let to_owner = format!("UPDATE depaper_documents SET owner_id = {owner} WHERE id = {id}");
    world.test.sql(&to_owner).await;
    let owner = world.test.actor(owner).await;
    let shown = async || {
        let version = world.test.archive.stored_version(&owner, id, None).await;
        let version = version.unwrap();
        (version.shown_original(), version.has_hidden_name())
    };
    let label = |correspondent| DocumentInput {
        correspondent_id: Some(correspondent),
        ..Default::default()
    };
    world
        .change(id, label(Some(secret.object.label.id)))
        .await
        .unwrap();
    assert_eq!(world.right(id).await, both("2024/Secret/Rent"));
    assert!(shown().await.1);
    world.change(id, label(None)).await.unwrap();
    assert_eq!(world.right(id).await, both("2024/none/Rent"));
    assert_eq!(shown().await, ("2024/none/Rent.pdf".into(), false));
}

on_every_system! {
    /// After the deletion, nobody knows anymore that the label was hidden. v3.6.3
    /// keeps the names of the files until the next change of the document.
    async fn a_path_with_a_hidden_label_goes_with_a_deleted_label(database: TestDatabase) {
        let template = "{{ correspondent }}/{{ document_type }}/{{ tag_list }}/{{ title }}";
        let mut world = World::without_worker(database, template, None).await;
        let system = world.test.system.clone();
        let (owner, _) = world.test.user("ada", &["view_document"]).await;
        let to_delete = [
            world.test.create::<Correspondent>(named("Secret c")).await.object.label.id,
            world.test.create::<DocumentType>(named("Secret d")).await.object.label.id,
            world.test.create::<Tag>(TagInput { label: named("Secret t"), ..Default::default() }).await.object.label.id,
        ];
        let below = TagInput { label: named("Secret below"), parent_id: Some(Some(to_delete[2])), ..Default::default() };
        let below = world.test.create::<Tag>(below).await.object.label.id;
        let labels = |tags: &[i64]| DocumentInput {
            correspondent_id: Some(Some(to_delete[0])),
            document_type_id: Some(Some(to_delete[1])),
            tags: Some(tags.to_vec()),
            ..Default::default()
        };
        let mut ids = Vec::new();
        for number in 0..3 {
            let id = world.add(&format!("Rent {number}"), &format!("{number}.pdf")).await;
            world.change(id, labels(&[to_delete[2], below])).await.unwrap();
            ids.push(id);
        }
        let to_owner = format!("UPDATE depaper_documents SET owner_id = {owner}");
        world.test.sql(&to_owner).await;
        world.moves.rename_all(|_, _| ()).await.unwrap();
        let first = "Secret c/Secret d/Secret below,Secret t/Rent 0";
        assert_eq!(world.right(ids[0]).await, both(first));
        let archive = world.test.archive.clone();
        archive.move_to_trash(&system, ids[2]).await.unwrap();

        let owner = world.test.actor(owner).await;
        let shown = async |id: i64| {
            let version = archive.stored_version(&owner, id, None).await.unwrap();
            version.shown_original() + &version.shown_archive().unwrap_or_default()
        };
        // Alone, or together with others.
        archive.delete::<Correspondent>(&system, to_delete[0]).await.unwrap();
        let one = LabelSelection::<DocumentType>::Ids(vec![to_delete[1]]);
        archive.delete_labels(&system, &one, None).await.unwrap();
        archive.delete::<Tag>(&system, to_delete[2]).await.unwrap();
        assert_eq!(world.open().await, 3);
        for id in &ids {
            assert_eq!(shown(*id).await, "", "{id}");
        }
        world.start();
        until("all marks are gone", async || world.open().await == 0).await;
        for id in &ids[..2] {
            let name = both(&format!("none/none/Rent {}", id - ids[0]));
            assert_eq!(world.right(*id).await, name);
            assert_eq!(shown(*id).await, name.0.repeat(2));
        }
        // It keeps its name in the trash, and nobody sees it.
        assert!(world.right(ids[2]).await.0.starts_with("Secret c/"));
        assert_eq!(shown(ids[2]).await, "");
        world.files.trash(&archive).restore(&system, &[ids[2]]).await.unwrap();
        until("the mark is gone", async || world.open().await == 0).await;
        let name = both("none/none/Rent 2");
        assert_eq!(world.right(ids[2]).await, name);
        assert_eq!(shown(ids[2]).await, name.0.repeat(2));
    }
}

/// Beside an old installation, on a disk where this original cannot have a
/// second name.
async fn files_wait_for_the_end_of_the_old_data(files: Files, original: &str) {
    let log = Log::start();
    let old = OldDatabase::default();
    let world = World::with_files(sqlite().await, "{{ title }}", Some(&old), files).await;
    let database = &world.test.database;
    let mut ids = Vec::new();
    for title in ["Rent", "Letter"] {
        let id = NewDocument::titled(title).insert(database).await;
        let path = if title == "Rent" { original } else { "own.txt" };
        if title != "Rent" {
            world.files.write(Folder::Originals, path, "of Depaper");
        }
        world.files.give_known(database, id, path).await;
        ids.push(id);
    }
    let paths = world.paths(ids[0]).await;
    old.names(&[
        (Folder::Originals, original),
        (Folder::ArchiveFiles, &paths.1),
    ]);
    for _ in 0..2 {
        let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
        // The other document does not wait.
        assert_eq!((renamed.failed, renamed.waiting), (0, 1));
        assert_eq!(world.paths(ids[0]).await, paths);
        assert_eq!(world.paths(ids[1]).await, both("Letter"));
        assert!(world.files.path(Folder::Originals, original).exists());
        assert!(world.files.path(Folder::ArchiveFiles, &paths.1).exists());
    }
    let waiting = log.lines("cannot have a second name on this disk");
    assert_eq!(waiting.len(), 1, "{:?}", log.lines(""));

    old.names(&[]);
    let renamed = world.moves.rename_all(|_, _| ()).await.unwrap();
    assert_eq!((renamed.moved, renamed.waiting), (1, 0));
    assert_eq!(world.paths(ids[0]).await, both("Rent"));
    assert_eq!(world.open().await, 0);
    for folder in [Folder::Originals, Folder::ArchiveFiles] {
        for name in ["Rent.pdf", "Letter.pdf"] {
            let path = world.files.path(folder, name);
            // The next test finds the disk as before.
            if folder == Folder::Originals && name == "Rent.pdf" {
                fs::rename(path, world.files.path(folder, original)).unwrap();
            } else {
                fs::remove_file(path).unwrap();
            }
        }
    }
    for id in ids {
        let thumbnail = format!("{id:07}.webp");
        fs::remove_file(world.files.path(Folder::Thumbnails, &thumbnail)).unwrap();
    }
    for folder in Folder::ALL {
        let _ = fs::remove_file(world.files.path(folder, ARCHIVE_MARKER));
    }
}

#[tokio::test]
#[ignore = "needs a disk without links, run `tools/test-disks.sh mount`"]
async fn a_disk_without_links_keeps_the_names_of_the_old_data() {
    let (files, _folder) = on_test_disk("no-links");
    files.write(Folder::Originals, "a.txt", "content");
    files_wait_for_the_end_of_the_old_data(files, "a.txt").await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "needs a file of another user, run `tools/test-disks.sh mount`"]
async fn a_file_of_another_user_keeps_the_name_of_the_old_data() {
    let media = std::env::temp_dir().join("depaper-test-disks/other-user/media");
    assert!(media.exists(), "run tools/test-disks.sh mount");
    files_wait_for_the_end_of_the_old_data(Files::with_media(&media), "a.txt").await;
}
