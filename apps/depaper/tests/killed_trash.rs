//! A server that is killed again and again while it empties the trash. After
//! each death, every document in the database has all its files, and every file
//! of a removed document has a note or is gone. With a folder for removed
//! originals, each original is there or still at its old place.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
#[path = "../../../crates/core/tests/common/files.rs"]
mod files;
mod killed;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{NewDocument, Test, TestDatabase};
use depaper_core::{Actor, Archive, Trash};
use depaper_database::sea_query::{Alias, Expr, Query, UnionType};
use depaper_database::{Database, System};
use depaper_storage::{Folder, MediaStore};
use files::Files;
use killed::{Server, read_database, server_settings, write_database};
use serde_json::json;

/// The documents that one round moves to the trash.
const IN_A_ROUND: i64 = 12;

/// Those that one transaction removes. So a kill can hit several of them.
const AT_ONCE: usize = 3;

const LONGEST: Duration = Duration::from_mins(3);

/// Without the settings it is an empty test.
#[tokio::test(flavor = "multi_thread")]
async fn server_process() {
    let Some(server) = server_settings() else {
        return;
    };
    let path = |name: &str| server[name].as_str().map(PathBuf::from);
    let database = read_database(&server["database"]);
    let archive = Archive::new(Database::connect(&database).await.unwrap());
    let media = MediaStore::open(&path("media").unwrap()).unwrap();
    // As the start of the real server does it.
    media
        .lock(Duration::from_secs(10))
        .unwrap()
        .remove_leftovers();
    let trash = Trash::new(archive, media, path("folder"), None);
    trash.finish().await;
    let ids: Vec<i64> = serde_json::from_value(server["ids"].clone()).unwrap();
    for ids in ids.chunks(AT_ONCE) {
        trash.empty(&Actor::system(), Some(ids)).await.unwrap();
    }
}

struct World {
    test: Test,
    files: Files,
    /// The folder for the originals, if there is one. If possible, it is on
    /// another disk, and then a move is a copy.
    folder: Option<tempfile::TempDir>,
    /// The documents that are still there, or have files.
    given: Vec<i64>,
    /// How many documents are gone, with everything that has to go.
    settled: usize,
}

impl World {
    async fn new(database: TestDatabase, has_folder: bool) -> Self {
        let other_disk = Path::new("/dev/shm");
        let folder = has_folder.then(|| match other_disk.is_dir() {
            true => tempfile::tempdir_in(other_disk),
            false => tempfile::tempdir(),
        });
        Self {
            test: Test::new(database).await,
            files: Files::new(),
            folder: folder.map(Result::unwrap),
            given: Vec::new(),
            settled: 0,
        }
    }

    /// All documents have the same name, so each one needs a new one in the
    /// folder. Some files are so large that a kill can hit their copy.
    async fn add(&mut self) {
        let document = NewDocument::titled("Rent")
            .insert(&self.test.database)
            .await;
        let (original, content) = (original(document), content(document));
        self.files
            .give_content(&self.test.database, document, &original, &content)
            .await;
        let system = Actor::system();
        let archive = &self.test.archive;
        archive.move_to_trash(&system, document).await.unwrap();
        self.given.push(document);
    }

    async fn numbers(&self, table: &str, column: &str) -> BTreeSet<i64> {
        let read = Query::select()
            .column(Alias::new(column))
            .from(Alias::new(table))
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        let rows: Vec<(i64,)> = connection.fetch_all(&read).await.unwrap();
        rows.into_iter().map(|(id,)| id).collect()
    }

    /// The database server can finish a commit after its client dies.
    /// Two reads could see the document before that commit and its note
    /// after it. Read both sets in one statement, including any overlap.
    async fn inventory(&self) -> (BTreeSet<i64>, BTreeSet<i64>) {
        let notes = Query::select()
            .expr(Expr::null())
            .column(Alias::new("file_id"))
            .from(Alias::new("depaper_unfinished_removals"))
            .take();
        let read = Query::select()
            .column(Alias::new("id"))
            .expr(Expr::null())
            .from(Alias::new("depaper_documents"))
            .union(UnionType::All, notes)
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        let rows: Vec<(Option<i64>, Option<i64>)> = connection.fetch_all(&read).await.unwrap();
        let mut there = BTreeSet::new();
        let mut notes = BTreeSet::new();
        for (document, note) in rows {
            there.extend(document);
            notes.extend(note);
        }
        (there, notes)
    }

    /// Returns the documents that are still in the database.
    async fn check(&mut self) -> BTreeSet<i64> {
        let (there, notes) = self.inventory().await;
        let set_aside: Vec<_> = self.set_aside();
        for id in &self.given {
            let place = self.files.path(Folder::Originals, &original(*id));
            let others = [
                self.files
                    .path(Folder::ArchiveFiles, &format!("{id:07}.pdf")),
                self.files
                    .path(Folder::Thumbnails, &format!("{id:07}.webp")),
            ];
            let original = fs::read_to_string(place).ok();
            if there.contains(id) {
                assert_eq!(original, Some(content(*id)), "{id}");
                assert!(others.iter().all(|path| path.exists()), "{id}");
                assert!(!notes.contains(id), "{id} has a note");
                continue;
            }
            let copies = set_aside.iter().filter(|(_, found)| *found == content(*id));
            let copies = copies.count();
            assert!(copies <= 1, "{id} is there {copies} times");
            let is_at_its_place = original == Some(content(*id));
            let has_to_stay = self.folder.is_some();
            assert!(
                is_at_its_place || copies == 1 || !has_to_stay,
                "{id} is lost"
            );
            // Nobody would find them again.
            let has_files = original.is_some() || others.iter().any(|path| path.exists());
            assert!(
                !has_files || notes.contains(id),
                "{id} has files and no note"
            );
        }
        // Whatever is left to do has a note. So nobody touches the others again,
        // and the next check does not need to read them.
        let is_open = |id: &i64| there.contains(id) || notes.contains(id);
        let (open, settled): (Vec<i64>, Vec<i64>) = self.given.iter().partition(|id| is_open(id));
        if let Some(folder) = &self.folder {
            for id in &settled {
                let copy = set_aside.iter().find(|(_, found)| *found == content(*id));
                fs::remove_file(folder.path().join(&copy.unwrap().0)).unwrap();
            }
        }
        self.settled += settled.len();
        self.given = open;
        there
    }

    /// The complete files in the folder. A copy that has just begun has another
    /// name.
    fn set_aside(&self) -> Vec<(String, String)> {
        let Some(folder) = &self.folder else {
            return Vec::new();
        };
        let entries = fs::read_dir(folder.path()).unwrap();
        let entries = entries.map(|entry| entry.unwrap().path());
        let entries = entries.map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            (name, fs::read_to_string(path).unwrap())
        });
        entries
            .filter(|(name, _)| name.starts_with("Rent"))
            .collect()
    }

    fn start(&self, database: &serde_json::Value, ids: &BTreeSet<i64>) -> Server {
        Server::start(&json!({
            "database": database,
            "media": self.files.documents().parent().unwrap(),
            "folder": self.folder.as_ref().map(tempfile::TempDir::path),
            "ids": ids,
        }))
    }
}

fn original(document: i64) -> String {
    format!("{document}/Rent.txt")
}

fn content(document: i64) -> String {
    let content = format!("{:?} of {document}", Folder::Originals);
    match document % 3 {
        0 => content.repeat(50_000),
        _ => content,
    }
}

/// Kills a server until many kills have left files without a document.
async fn kill_again_and_again(database: TestDatabase, has_folder: bool) {
    let settings = write_database(&database.settings);
    let hits = std::env::var("DEPAPER_TEST_HITS")
        .ok()
        .map(|hits| hits.parse().unwrap());
    let hits = hits.unwrap_or(match database.settings.system() {
        System::Sqlite => 30,
        System::Postgres | System::MariaDb => 15,
    });
    let mut world = World::new(database, has_folder).await;
    // Without any original, the media folder would count as missing.
    world.files.write(Folder::Originals, "other.txt", "other");
    // The kills that left files without a document, and those that left
    // documents in the trash.
    let (mut with_files, mut with_documents, mut round) = (0, 0, 0);
    let mut latest = Duration::from_millis(300);
    let start = Instant::now();
    while with_files < hits {
        let time = start.elapsed();
        assert!(
            time < LONGEST,
            "only {with_files} of {round} kills left files"
        );
        for _ in 0..IN_A_ROUND {
            world.add().await;
        }
        let before = world.check().await;
        let mut server = world.start(&settings, &before);
        let begin = Instant::now();
        // The start of a process takes some time.
        while world.numbers("depaper_documents", "id").await == before
            && begin.elapsed() < Duration::from_secs(8)
        {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        let moment = uuid::Uuid::new_v4().as_u128() % latest.as_micros();
        tokio::time::sleep(Duration::from_micros(moment as u64)).await;
        let was_done = server.is_done();
        if !was_done {
            server.kill();
        }
        latest = match was_done {
            true => (latest / 2).max(Duration::from_millis(1)),
            false => latest * 5 / 4,
        };
        round += 1;
        let left = world.check().await;
        let notes = world
            .numbers("depaper_unfinished_removals", "file_id")
            .await;
        with_files += usize::from(!notes.is_empty());
        with_documents += usize::from(!left.is_empty());
    }

    let left = world.check().await;
    let mut server = world.start(&settings, &left);
    while !server.is_done() {
        assert!(
            start.elapsed() < 2 * LONGEST,
            "the server does not come to an end"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(world.check().await.is_empty());
    assert!(
        world
            .numbers("depaper_unfinished_removals", "file_id")
            .await
            .is_empty()
    );
    let expected = ["archive/", "depaper-thumbnails/", "originals/other.txt"];
    assert_eq!(world.files.stored(), expected);
    assert!(world.given.is_empty());
    // No unfinished copy is left either.
    if let Some(folder) = &world.folder {
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
    println!(
        "{with_files} of {round} kills left files without a document, {with_documents} left \
         documents in the trash; {} documents",
        world.settled
    );
}

on_every_system! {
    async fn a_document_has_its_files_until_it_is_gone(database: TestDatabase) {
        kill_again_and_again(database, false).await;
    }

    async fn an_original_is_always_in_one_of_the_two_folders(database: TestDatabase) {
        kill_again_and_again(database, true).await;
    }
}
