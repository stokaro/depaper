//! A name in the media folder is taken as long as anything knows it, also the
//! note about a removal or about an import. Here the same names and the same
//! content come and go, and no document loses its file.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::TestDatabase;
use depaper_core::{Actor, FileNames, ImportValues, Trash};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Query};
use depaper_database::{Connection, PathColumn, System};
use depaper_storage::{Folder, Identity, MediaStore};
use importer::{Importer, Working};
use serde_json::{Value, json};

const CONTENT: &[u8] = b"the rent for May";

/// So many documents come and go for each kind of round.
const ROUNDS: u32 = 24;

struct World {
    importer: Importer,
    media: MediaStore,
    trash: Trash,
}

impl World {
    async fn new(database: TestDatabase) -> Self {
        let mut importer = Importer::new(database).await;
        importer.settings.names = FileNames {
            template: Some("{{ title }}".into()),
            removes_missing: false,
        };
        let media = MediaStore::open(&importer.path("media")).unwrap();
        let archive = importer.test.archive.clone();
        let trash = Trash::new(archive, media.clone(), None, None);
        Self {
            importer,
            media,
            trash,
        }
    }

    /// Begins to import a file with this title. The content is always the same.
    async fn send(&self, working: &Working, title: &str) -> String {
        let values = ImportValues {
            title: Some(title.into()),
            ..Default::default()
        };
        let system = Actor::system();
        let task = working.upload(&system, "a.txt", CONTENT, values);
        task.await.unwrap()
    }

    async fn document_of(&self, task: &str) -> i64 {
        let record = self.importer.end_of(task).await;
        assert_eq!(record.status, "success", "{record:?}");
        record.result["document_id"].as_i64().unwrap()
    }

    async fn add(&self, working: &Working, title: &str) -> (i64, String) {
        let task = self.send(working, title).await;
        let id = self.document_of(&task).await;
        (id, self.name(id).await)
    }

    /// The name of an original, which is there with its content.
    async fn name(&self, id: i64) -> String {
        let (name, content) = self.importer.original(id).await;
        assert_eq!(content, CONTENT);
        name
    }

    async fn remove(&self, document: i64) {
        let system = Actor::system();
        let archive = &self.importer.test.archive;
        archive.move_to_trash(&system, document).await.unwrap();
        self.trash.empty(&system, Some(&[document])).await.unwrap();
    }

    fn identity(&self, folder: Folder, name: &str) -> Identity {
        self.media.identity(folder, name).unwrap()
    }

    /// What the trash has written about an original when it begins to remove it.
    fn begun_removal(&self, name: &str) -> Value {
        let (identity, checksum) = self.media.read_identity(Folder::Originals, name).unwrap();
        json!({ "files": [{
            "folder": "originals",
            "path": name,
            "identity": identity.as_str(),
            "checksum": checksum,
            "begun": identity.as_str(),
        }] })
    }

    /// Writes a note as a server that stopped has left it.
    async fn leave(&self, table: &str, id: i64, note: &Value) {
        let column = match table {
            "depaper_unfinished_imports" => "task_id",
            _ => "file_id",
        };
        let insert = format!("INSERT INTO {table} ({column}, note) VALUES ({id}, '{note}')");
        self.importer.test.sql(&insert).await;
    }

    async fn leave_removal(&self, version: i64, note: &Value) {
        self.leave("depaper_unfinished_removals", version, note)
            .await;
    }

    async fn leave_import(&self, task: i64, note: &Value) {
        self.leave("depaper_unfinished_imports", task, note).await;
    }

    fn path(&self, name: &str) -> PathBuf {
        self.media.folder(Folder::Originals).join(name)
    }

    fn has_original(&self, name: &str) -> bool {
        self.path(name).exists()
    }

    /// Whether an import copies its files at this moment. It has the lock of the
    /// media folder then, and the trash gets it next.
    fn is_storing(&self) -> bool {
        let names = self.importer.files("media/documents/originals");
        names.iter().any(|name| name.contains(".depaper-tmp"))
    }

    /// Gives the task to a server that is gone already, and the name of its file
    /// to this document. The result is false if the import has ended before.
    async fn take_over(&self, task: &str, document: i64, name: &str) -> bool {
        let id = || Expr::col(Alias::new("id"));
        let mut transaction = self.importer.test.database.begin().await.unwrap();
        // The last transaction of an import begins with this row too.
        let line_up = Query::update()
            .table(Alias::new("depaper_installation"))
            .value(Alias::new("id"), id())
            .take();
        transaction.execute(&line_up).await.unwrap();
        let take = Query::update()
            .table(Alias::new("depaper_tasks"))
            .value(Alias::new("claimed_by"), uuid::Uuid::new_v4().to_string())
            .and_where(Expr::col(Alias::new("task_id")).eq(task))
            .and_where(Expr::col(Alias::new("status")).eq("started"))
            .take();
        if transaction.execute(&take).await.unwrap() == 0 {
            return false;
        }
        give(&mut transaction, document, name).await;
        transaction.commit().await.unwrap();
        true
    }

    /// The trash works while the last transaction of an import waits. The files
    /// are stored then and have no document yet.
    async fn finish_before_the_commit(&self) {
        let database = &self.importer.test.database;
        let mut transaction = database.begin().await.unwrap();
        if database.system() == System::Sqlite {
            // There is only one writer. The trash is one too, so either of them
            // can be the next.
            let write = Query::update()
                .table(Alias::new("depaper_installation"))
                .value(Alias::new("id"), Expr::col(Alias::new("id")))
                .take();
            transaction.execute(&write).await.unwrap();
            let release = async {
                tokio::time::sleep(Duration::from_millis(60)).await;
                drop(transaction);
            };
            tokio::join!(self.trash.finish(), release);
            return;
        }
        let row = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_installation"))
            .lock(LockType::Update)
            .take();
        let _: Vec<(i64,)> = transaction.fetch_all(&row).await.unwrap();
        self.trash.finish().await;
    }

    /// Removes a document and imports its file again, while the trash works at
    /// some moment of the import.
    async fn come_and_go(&self, working: &Working, has_stale_note: bool) {
        let mut longest = Duration::from_millis(300);
        for round in 0..ROUNDS {
            let (old, name) = self.add(working, "Rent").await;
            let note = self.begun_removal(&name);
            self.remove(old).await;
            assert!(!self.has_original(&name));
            if has_stale_note {
                self.leave_removal(old, &note).await;
            }
            let start = Instant::now();
            let task = self.send(working, "Rent").await;
            if round % 2 == 0 {
                let moment = uuid::Uuid::new_v4().as_u128() % longest.as_micros();
                tokio::time::sleep(Duration::from_micros(moment as u64)).await;
                self.trash.finish().await;
            } else {
                while !self.is_storing() && start.elapsed() < longest * 2 {
                    tokio::time::sleep(Duration::from_micros(200)).await;
                }
                self.finish_before_the_commit().await;
            }
            let new = self.document_of(&task).await;
            longest = start.elapsed();
            assert_eq!(self.importer.document_ids().await.len(), 2);
            self.name(new).await;
            self.trash.finish().await;
            self.name(new).await;
            self.remove(new).await;
        }
        assert_eq!(self.importer.files("media/documents/originals").len(), 1);
    }
}

/// Gives an original another name in the database, and not on the disk.
async fn give(connection: &mut Connection, version: i64, name: &str) {
    let path = PathColumn::Original.values(Some(name)).into_iter();
    let give = Query::update()
        .table(Alias::new("depaper_document_files"))
        .values(path.map(|(column, value)| (Alias::new(column), value.into())))
        .and_where(Expr::col(Alias::new("id")).eq(version))
        .take();
    assert_eq!(connection.execute(&give).await.unwrap(), 1);
}

/// The media folder comes to a disk that takes two names for one, for example
/// on a Mac. Only one of the two files is there then.
async fn one_file_for_two_names(world: &World) {
    let working = world.importer.start().await;
    world.add(&working, "Main").await;
    for (name, other_name, new_title) in [
        ("Rent", "rent", "RENT"),
        ("Müller", "MU\u{308}LLER", "müller"),
        ("Straße", "STRASSE", "strasse"),
    ] {
        for has_key in [true, false] {
            let removed = world.add(&working, name).await.0;
            let (other, own_name) = world.add(&working, "Other").await;
            fs::remove_file(world.path(&own_name)).unwrap();
            let database = &world.importer.test.database;
            let mut connection = database.connection().await.unwrap();
            give(&mut connection, other, &format!("{other_name}.txt")).await;
            drop(connection);
            if !has_key {
                // A row of an older version. The next start gives it a key.
                let forget = "UPDATE depaper_document_files SET original_path_key = NULL";
                world
                    .importer
                    .test
                    .sql(&format!("{forget} WHERE id = {other}"))
                    .await;
            }
            world.remove(removed).await;
            let path = world.path(&format!("{name}.txt"));
            assert_eq!(fs::read(&path).unwrap(), CONTENT, "{name}");
            // The name is taken too, although its own file is not there.
            let (new, new_name) = world.add(&working, new_title).await;
            assert_eq!(new_name, format!("{new_title}_01.txt"));
            world.remove(new).await;
            world.remove(other).await;
            // Nobody else has this name now, so the note removes the file.
            world.trash.finish().await;
            assert!(!path.exists(), "{name}");
        }
    }
    working.stop().await;
}

/// This is the disk of a Mac, and of many network shares.
#[tokio::test]
#[ignore = "needs a disk that ignores case, run `tools/test-disks.sh mount`"]
async fn a_disk_that_ignores_case_has_one_file_for_two_names() {
    let disk = std::env::temp_dir().join("depaper-test-disks/any-case/media");
    assert!(disk.exists(), "run tools/test-disks.sh mount");
    let directory = tempfile::tempdir_in(disk).unwrap();
    let world = World::new(TestDatabase::create(System::Sqlite).await).await;
    let media = world.importer.path("media");
    fs::remove_dir_all(&media).unwrap();
    std::os::unix::fs::symlink(directory.path(), &media).unwrap();
    MediaStore::open(&media).unwrap();
    one_file_for_two_names(&world).await;

    let working = world.importer.start().await;
    let (removed, _) = world.add(&working, "Rent").await;
    let (other, own_name) = world.add(&working, "Other").await;
    fs::remove_file(world.path(&own_name)).unwrap();
    let database = &world.importer.test.database;
    give(&mut database.connection().await.unwrap(), other, "rent.txt").await;
    // The disk finds the one file under both names.
    world.name(removed).await;
    world.name(other).await;
    world.remove(removed).await;
    assert_eq!(world.name(other).await, "rent.txt");
    working.stop().await;
}

on_every_system! {
    async fn a_name_in_other_letters_is_the_same_one(database: TestDatabase) {
        one_file_for_two_names(&World::new(database).await).await;
    }

    async fn two_files_that_differ_in_case_stay_two(database: TestDatabase) {
        let world = World::new(database).await;
        let working = world.importer.start().await;
        let (upper, name) = world.add(&working, "RENT").await;
        if world.has_original("rent.txt") {
            // This disk has only one file for both.
            working.stop().await;
            return;
        }
        // The template gives the same names as in paperless-ngx.
        let (lower, other_name) = world.add(&working, "rent").await;
        assert_eq!([&*name, &*other_name], ["RENT.txt", "rent.txt"]);
        world.remove(upper).await;
        assert!(!world.has_original("RENT.txt"));
        world.name(lower).await;
        working.stop().await;
    }

    /// The server has stopped between the file and its note.
    async fn a_stale_note_about_a_removal_takes_no_new_file(database: TestDatabase) {
        let world = World::new(database).await;
        let working = world.importer.start().await;
        // Without any document, the media folder looks as if it is not mounted.
        world.add(&working, "Main").await;
        world.come_and_go(&working, true).await;
        working.stop().await;
    }

    async fn a_removed_document_can_come_back_at_once(database: TestDatabase) {
        let world = World::new(database).await;
        let working = world.importer.start().await;
        world.add(&working, "Main").await;
        world.come_and_go(&working, false).await;
        // Nothing knows the name anymore.
        assert_eq!(world.add(&working, "Rent").await.1, "Rent.txt");
        working.stop().await;
    }

    /// The number, the size and the time of the file are those of the note. A
    /// file system gives the number of a removed file to a new one.
    async fn a_note_about_an_import_takes_no_file_of_a_document(database: TestDatabase) {
        let world = World::new(database).await;
        let working = world.importer.start().await;
        let (id, name) = world.add(&working, "Rent").await;
        assert!(world.importer.is_tidy().await);
        working.stop().await;
        let source = world.importer.file("letter.txt", CONTENT);
        let thumbnail = format!("{id:07}.webp");
        let files = [
            ("originals", Folder::Originals, &name),
            ("thumbnails", Folder::Thumbnails, &thumbnail),
        ];
        let files = files.map(|(word, folder, name)| {
            json!([word, name, world.identity(folder, name).as_str()])
        });
        let identity = Identity::of(&fs::symlink_metadata(&source).unwrap());
        let note = json!({
            "source": {
                "folder": world.importer.path("consume").to_str().unwrap(),
                "name": "letter.txt",
                "identity": identity.as_str(),
            },
            "identity": identity.as_str(),
            "delete_source": false,
            "files": files,
        });
        world.leave_import(4711, &note).await;
        let working = world.importer.start().await;
        assert!(world.importer.is_tidy().await);
        assert_eq!(world.name(id).await, name);
        assert!(world.media.folder(Folder::Thumbnails).join(&thumbnail).exists());
        assert!(source.exists());
        working.stop().await;
    }

    /// Another server has taken the work over, for example because this one hung,
    /// and has stored the same file with the same name.
    async fn a_lost_import_takes_no_file_of_a_document(database: TestDatabase) {
        let world = World::new(database).await;
        let working = world.importer.start().await;
        let main = world.add(&working, "Main").await.0;
        for title in ["Rent 1", "Rent 2"] {
            let name = format!("{title}.txt");
            // The import has stored its file and cannot write the document, so it
            // tries that again every two seconds.
            let test = &world.importer.test;
            test.refuse("INSERT", "depaper_documents", "NEW.title LIKE 'Rent%'").await;
            let task = world.send(&working, title).await;
            while !world.has_original(&name) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            assert!(world.take_over(&task, main, &name).await);
            test.refuse_nothing("depaper_documents").await;
            // The attempt that lost its task.
            world.importer.end_of(&task).await;
            let mut records = world.importer.records().await;
            let (last, _) = records.pop().unwrap();
            let record = world.importer.end_of(&last).await;
            assert_eq!(record.status, "success", "{record:?}");
            assert!(world.importer.is_tidy().await);
            world.name(main).await;
        }
        working.stop().await;
        world.name(main).await;
    }

    async fn a_name_in_a_note_is_taken(database: TestDatabase) {
        let world = World::new(database).await;
        let removal = |name: &str| json!({ "files": [{ "folder": "originals", "path": name }] });
        world.leave_removal(77, &removal("Rent.txt")).await;
        // On some disks, two names that differ in their case are one file.
        world.leave_removal(78, &removal("letter.txt")).await;
        // Nobody can look for this source, so the note stays.
        let note = json!({
            "source": { "folder": format!("/{}", "a".repeat(300)), "name": "a", "identity": "1-2-3.4" },
            "identity": "1-2-3.4",
            "delete_source": false,
            "files": [["originals", "Bill.txt", "1-2-3.4"]],
        });
        world.leave_import(4711, &note).await;
        let working = world.importer.start().await;
        for (title, name) in [("Rent", "Rent_01.txt"), ("LETTER", "LETTER_01.txt"), ("Bill", "Bill_01.txt")] {
            assert_eq!(world.add(&working, title).await.1, name);
        }
        // The trash leaves a file to the import that knows it.
        let bill = world.media.folder(Folder::Originals).join("Bill.txt");
        fs::write(&bill, CONTENT).unwrap();
        world.leave_removal(79, &world.begun_removal("Bill.txt")).await;
        world.trash.finish().await;
        assert!(bill.exists());
        // The first two notes are done now.
        assert_eq!(world.add(&working, "Rent").await.1, "Rent.txt");
        working.stop().await;
    }
}
