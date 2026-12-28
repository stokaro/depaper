//! A server that is killed again and again while the files of its documents get
//! other names, and while it imports, changes, removes and reads documents again.
//!
//! After each death, every version in the database has its files: at the paths
//! in the database, or where a note says. Their content is the one of the
//! import. No other file is there without a note about it.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
#[path = "../../../crates/core/tests/common/files.rs"]
mod files;
mod importer;
mod killed;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use common::{NewDocument, NewFile, Test, TestDatabase, named};
use depaper_core::{
    Actor, Archive, BulkAction, BulkEdit, BulkInput, Correspondent, Document, DocumentDetails,
    DocumentInput, DocumentSelection, Error, FileNames, ImportTarget, Imports, Moves, OtherProblem,
    Sanity, SharingInput, Trash, Trigger,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, Database, System};
use depaper_storage::{Folder, MediaStore};
use depaper_tasks::{Jobs, Limits};
use files::Files;
use importer::{PATIENCE, programs, settings};
use killed::{Server, read_database, server_settings, write_database};
use ring::digest::{SHA256, digest};
use serde_json::{Value, json};

/// So few titles that many documents want the same name.
const TITLES: [&str; 5] = ["Rent", "Letter", "2024/Bill", "rent", "Größe"];

const TEMPLATES: [&str; 4] = [
    "{{ created_year }}/{{ title }}",
    "{{ title }}",
    "{{ doc_pk }}/{{ title }}",
    "{{ correspondent }}/{{ title }}",
];

const DOCUMENTS: usize = 60;

/// What a server does.
const EVERYTHING: &str = "everything";
const NO_IMPORTS: &str = "no imports";
/// It ends what the others have left.
const ENDS: &str = "the end";
/// Only what the command `document_renamer` does.
const RENAMES: &str = "names";

const LONGEST: Duration = Duration::from_mins(4);

fn random_time(below: usize) -> u64 {
    u64::try_from(random(below)).unwrap()
}

fn random(below: usize) -> usize {
    let random = uuid::Uuid::new_v4().as_u128() % below as u128;
    usize::try_from(random).unwrap()
}

/// Without the settings it is an empty test.
#[tokio::test(flavor = "multi_thread")]
async fn server_process() {
    let Some(server) = server_settings() else {
        return;
    };
    let root = PathBuf::from(server["root"].as_str().unwrap());
    let log = fs::File::options()
        .create(true)
        .append(true)
        .open(root.join("log.txt"));
    let log = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(std::sync::Mutex::new(log.unwrap()));
    let level = match server["work"] == RENAMES {
        true => tracing::Level::INFO,
        false => tracing::Level::DEBUG,
    };
    log.with_max_level(level).init();
    tracing::info!("the server starts with {}", server["template"]);
    let database = read_database(&server["database"]);
    let archive = Archive::new(Database::connect(&database).await.unwrap());
    let media = MediaStore::open(&root.join("media")).unwrap();
    let mut rules = settings();
    rules.names = FileNames {
        template: server["template"].as_str().map(Into::into),
        removes_missing: false,
    };
    let time = Duration::from_secs(60);
    let imports = importer::open(archive.clone(), &root, &programs(), &rules, time);
    // As the start of the real server does it.
    let lock = media.lock(Duration::from_secs(10)).unwrap();
    lock.remove_leftovers();
    drop(lock);
    let moves = Moves::new(imports.clone());
    moves.repair().await.unwrap();
    let trash = Trash::new(archive.clone(), media, Some(root.join("trash")), None);
    trash.finish().await;
    let limits = Limits {
        at_once: 2,
        time,
        patience: PATIENCE,
    };
    let queue = imports.queue(limits, Jobs::default()).await.unwrap();
    if server["work"] == RENAMES {
        moves.rename_all(|_, _| ()).await.unwrap();
        return;
    }
    if server["work"] == ENDS {
        let database = archive_is_idle(&server);
        queue.run(database).await;
        moves.rename_all(|_, _| ()).await.unwrap();
        trash.finish().await;
        return;
    }
    let work = async {
        tokio::join!(
            queue.run(std::future::pending()),
            moves.run(),
            change(&archive, &server),
            change(&archive, &server),
            import(&archive, &imports, &server),
            remove(&archive, &trash),
            rename(&moves),
        );
    };
    work.await;
}

/// Waits until no import is left.
async fn archive_is_idle(server: &Value) {
    let database = Database::connect(&read_database(&server["database"])).await;
    let mut connection = database.unwrap().connection().await.unwrap();
    let notes = Query::select()
        .column(Alias::new("task_id"))
        .from(Alias::new("depaper_unfinished_imports"))
        .take();
    let tasks = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("status")).is_in(["pending", "started"]))
        .take();
    loop {
        let notes: Vec<(i64,)> = connection.fetch_all(&notes).await.unwrap();
        let tasks: Vec<(i64,)> = connection.fetch_all(&tasks).await.unwrap();
        if notes.is_empty() && tasks.is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Two changes of one document can meet, and it can go at any moment.
fn is_fine<T>(result: Result<T, Error>) {
    match result {
        Ok(_) | Err(Error::NotFound | Error::Forbidden(_) | Error::Invalid(_)) => {}
        Err(error) => eprintln!("a change failed: {error}"),
    }
}

async fn ids(archive: &Archive) -> Vec<i64> {
    let system = Actor::system();
    let list = archive.list(&system, common::everything::<Document>());
    list.await.map_or(Vec::new(), |list| list.all_ids.unwrap())
}

async fn change(archive: &Archive, server: &Value) {
    let system = Actor::system();
    // A task needs an account.
    let token = archive.token_of(server["user"].as_i64().unwrap()).await;
    let user = archive.by_token(&token.unwrap()).await.unwrap().unwrap();
    loop {
        let ids = ids(archive).await;
        if ids.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
            continue;
        }
        let input = DocumentInput {
            title: Some(TITLES[random(TITLES.len())].into()),
            ..Default::default()
        };
        let id = ids[random(ids.len())];
        if let Ok(document) = archive.open::<Document>(&system, id).await {
            let sharing = SharingInput::default();
            let details = (DocumentDetails::default(), false);
            is_fine(document.change(&input, &sharing, details).await);
        }
        if random(10) == 0 {
            let many = ids.iter().copied().take(20).collect();
            let new = server["correspondent"].as_i64().filter(|_| random(2) == 0);
            let edit = BulkEdit {
                method: "set_correspondent",
                action: BulkAction::Change(Box::new(BulkInput {
                    correspondent_id: Some(new),
                    ..Default::default()
                })),
                trigger: Trigger::ApiUpload,
            };
            let selection = DocumentSelection::Ids(many);
            is_fine(archive.start_bulk_edit(&user, &selection, &edit).await);
        }
        if random(20) == 0 {
            // Only the imported ones have a content that somebody can read.
            let last = ids.iter().rev().copied().take(3).collect();
            let edit = BulkEdit {
                method: "reprocess",
                action: BulkAction::ReadAgain,
                trigger: Trigger::ApiUpload,
            };
            let selection = DocumentSelection::Ids(last);
            is_fine(archive.start_bulk_edit(&user, &selection, &edit).await);
        }
    }
}

async fn import(archive: &Archive, imports: &Imports, server: &Value) {
    if server["work"] == NO_IMPORTS {
        return;
    }
    let system = Actor::system();
    loop {
        let ids = ids(archive).await;
        let target = match random(2) {
            0 if !ids.is_empty() => ImportTarget::Version {
                document: ids[random(ids.len())],
                label: None,
            },
            _ => ImportTarget::default(),
        };
        let content = format!("a text with {}", uuid::Uuid::new_v4());
        is_fine(importer::upload(imports, &system, "Rent.txt", content.as_bytes(), target).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn remove(archive: &Archive, trash: &Trash) {
    let system = Actor::system();
    loop {
        let ids = ids(archive).await;
        if ids.len() > DOCUMENTS / 2 {
            for _ in 0..3 {
                is_fine(archive.move_to_trash(&system, ids[random(ids.len())]).await);
            }
        }
        for _ in 0..3 {
            let id = ids.get(random(DOCUMENTS)).copied().unwrap_or(1);
            match random(2) {
                0 => is_fine(trash.restore(&system, &[id]).await),
                _ => is_fine(trash.empty(&system, Some(&[id])).await),
            }
        }
        if random(5) == 0 {
            is_fine(trash.empty(&system, None).await);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn rename(moves: &Moves) {
    loop {
        if let Err(error) = moves.rename_all(|_, _| ()).await {
            eprintln!("the command failed: {error}");
        }
    }
}

struct World {
    test: Test,
    files: Files,
    /// The account for changes of many documents.
    user: i64,
    correspondent: i64,
}

/// A version in the database.
type Version = (
    i64,
    i64,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
);

impl World {
    async fn new(database: TestDatabase) -> Self {
        let (test, files) = (Test::new(database).await, Files::new());
        for name in ["data", "scratch"] {
            fs::create_dir(files.root().join(name)).unwrap();
        }
        let (user, _) = test
            .user("anna", &["view_document", "change_document"])
            .await;
        let bank = test.create::<Correspondent>(named("Bank")).await;
        Self {
            test,
            files,
            user,
            correspondent: bank.object.label.id,
        }
    }

    async fn fill(&self) {
        let count = self.versions().await.len();
        for _ in count..DOCUMENTS {
            let title = TITLES[random(TITLES.len())];
            self.add(title, random(4) == 0).await;
        }
    }

    /// The server may move or purge a document as soon as it sees it.
    async fn add(&self, title: &str, with_version: bool) {
        let mut transaction = self.test.database.begin().await.unwrap();
        let document = NewDocument::titled(title).write(&mut transaction).await;
        self.give(&mut transaction, document).await;
        if with_version {
            let version = NewFile::default()
                .write_version(&mut transaction, document)
                .await;
            self.give(&mut transaction, version).await;
        }
        transaction.commit().await.unwrap();
    }

    async fn give(&self, connection: &mut Connection, version: i64) {
        let content = format!("the original {version}").repeat(1 + random(3) * 10_000);
        let path = format!("in/{version}.pdf");
        self.files.write(Folder::Originals, &path, &content);
        self.files.give_known_in(connection, version, &path).await;
    }

    async fn versions(&self) -> Vec<Version> {
        let columns = [
            "id",
            "document_id",
            "original_path",
            "archive_path",
            "checksum",
            "archive_checksum",
        ];
        let versions = Query::select()
            .columns(columns.map(Alias::new))
            .from(Alias::new("depaper_document_files"))
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        connection.fetch_all(&versions).await.unwrap()
    }

    async fn notes(&self, table: &str, id: &str) -> BTreeMap<i64, Value> {
        let notes = Query::select()
            .columns([id, "note"].map(Alias::new))
            .from(Alias::new(table))
            .and_where(Expr::col(Alias::new("note")).is_not_null())
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        let notes: Vec<(i64, String)> = connection.fetch_all(&notes).await.unwrap();
        let notes = notes.into_iter();
        notes
            .map(|(id, note)| (id, serde_json::from_str(&note).unwrap()))
            .collect()
    }

    /// The notes about files that a server moves.
    async fn moves(&self) -> BTreeMap<i64, Value> {
        self.notes("depaper_unfinished_moves", "document_id").await
    }

    /// Waits until a server has a note about files that it moves.
    async fn wait_for_a_move(&self) {
        let start = Instant::now();
        while self.moves().await.is_empty() {
            assert!(start.elapsed() < LONGEST, "no server moves a file");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }

    fn has(&self, folder: Folder, path: &str, checksum: &str) -> bool {
        let content = fs::read(self.files.path(folder, path));
        content.is_ok_and(|content| {
            let found = digest(&SHA256, &content);
            let found: String = found
                .as_ref()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            found == checksum
        })
    }

    /// What the servers have said about a file.
    fn log(&self, path: &str) -> String {
        let log = fs::read_to_string(self.files.root().join("log.txt")).unwrap();
        let is_start = |line: &&str| line.contains("the server starts");
        let lines = log
            .lines()
            .filter(|line| line.contains(path) || is_start(line));
        let lines: Vec<_> = lines.collect();
        let first = lines.iter().position(|line| !is_start(line));
        let first = first.unwrap_or(lines.len());
        lines[first.saturating_sub(2)..].join("\n")
    }

    /// Whether an import has left this file and said so. Its name is almost the
    /// one of another file that was missing at this moment.
    fn is_left_by_import(&self, path: &str) -> bool {
        let log = self.log(path);
        let mut lines = log.lines();
        lines.any(|line| line.contains(&format!("{path} is noted for an interrupted import")))
    }

    /// The old names that something else can have too.
    async fn names_in_doubt(&self) -> BTreeSet<String> {
        let names = Query::select()
            .column(Alias::new("old_names"))
            .from(Alias::new("depaper_unfinished_moves"))
            .and_where(Expr::col(Alias::new("old_names")).is_not_null())
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        let names: Vec<(String,)> = connection.fetch_all(&names).await.unwrap();
        let mut known = BTreeSet::new();
        for (names,) in names {
            collect(&serde_json::from_str(&names).unwrap(), &mut known);
        }
        known
    }

    /// Returns how many documents have files on their way.
    async fn check(&self) -> usize {
        // The database can still end the last transaction of a dead server. So
        // the order is the one in which names go from one table to the next.
        let imports = self.notes("depaper_unfinished_imports", "task_id").await;
        let moves = self.moves().await;
        let versions = self.versions().await;
        let removals = self.notes("depaper_unfinished_removals", "file_id").await;
        let mut known = self.names_in_doubt().await;
        for note in [&moves, &imports, &removals]
            .into_iter()
            .flat_map(BTreeMap::values)
        {
            collect(note, &mut known);
        }
        for (id, document, original, archive, checksum, archive_checksum) in versions {
            let original = original.unwrap_or_else(|| panic!("{id} has no name"));
            let files = [
                Some((Folder::Originals, "original", original, checksum)),
                archive.map(|path| {
                    (
                        Folder::ArchiveFiles,
                        "archive",
                        path,
                        archive_checksum.unwrap(),
                    )
                }),
            ];
            for (folder, part, path, checksum) in files.into_iter().flatten() {
                let noted = moves
                    .get(&document)
                    .and_then(|note| note["files"].as_array());
                let noted = noted.into_iter().flatten().find(|file| {
                    file["version"] == json!(id) && file["part"] == part && file["from"] == *path
                });
                let is_there = self.has(folder, &path, &checksum)
                    || noted.is_some_and(|file| {
                        self.has(folder, file["to"].as_str().unwrap(), &checksum)
                    });
                assert!(is_there, "{id} has lost {path}: {noted:?}");
                known.insert(path);
            }
        }
        for name in self.files.stored() {
            let path = ["originals/", "archive/"]
                .into_iter()
                .find_map(|folder| name.strip_prefix(folder));
            let is_file = path.is_some_and(|path| !path.is_empty() && !path.ends_with('/'));
            let is_unfinished = name.contains(".depaper-tmp-");
            if let Some(path) = path.filter(|_| is_file && !is_unfinished) {
                assert!(
                    known.contains(path) || self.is_left_by_import(path),
                    "nobody knows {name}: {}",
                    self.log(path)
                );
            }
        }
        self.check_like_an_administrator().await;
        moves.len()
    }

    /// The check of the program knows where each file is, also while it moves. Returns how many
    /// documents it has read.
    async fn check_like_an_administrator(&self) -> usize {
        let media = self.files.media.clone();
        let sanity = Sanity::new(self.test.archive.clone(), media, None);
        let report = sanity.check(|_, _| ()).await.unwrap();
        for document in &report.documents {
            for (level, text) in document.lines() {
                // The texts of these documents are not in the database.
                assert_eq!(level.name(), "information", "{}: {text}", document.id);
            }
        }
        for other in &report.others {
            let OtherProblem::Stray(path) = other else {
                panic!("{other}");
            };
            let path = path.strip_prefix(self.files.documents()).unwrap();
            let path = path.to_str().unwrap().split_once('/').unwrap().1;
            assert!(self.is_left_by_import(path), "{other}: {}", self.log(path));
        }
        report.checked
    }

    fn start(&self, database: &Value, template: &str, work: &str) -> Server {
        Server::start(&json!({
            "database": database,
            "root": self.files.root(),
            "user": self.user,
            "correspondent": self.correspondent,
            "template": template,
            "work": work,
        }))
    }
}

/// All texts in a note.
fn collect(note: &Value, texts: &mut BTreeSet<String>) {
    match note {
        Value::String(text) => _ = texts.insert(text.clone()),
        Value::Array(values) => values.iter().for_each(|value| collect(value, texts)),
        Value::Object(values) => values.values().for_each(|value| collect(value, texts)),
        _ => {}
    }
}

/// Kills servers again and again, and then lets one come to its end. Returns
/// the folders without a file.
async fn kill_servers(world: &World, database: &Value, kills: u32, work: &str) -> BTreeSet<String> {
    let (mut with_notes, mut count) = (0, 0);
    let start = Instant::now();
    while count < kills || with_notes < kills / 4 {
        count += 1;
        assert!(start.elapsed() < LONGEST * (1 + count / 50), "too slow");
        // Files are on their way only for a small part of the time.
        let is_during_move = count % 2 == 0 || count > kills;
        world.fill().await;
        world.check().await;
        let template = TEMPLATES[random(TEMPLATES.len())];
        // Sometimes two of them work on the same documents, and one is left.
        let servers = 1 + usize::from(random(3) == 0);
        let servers = (0..servers).map(|_| world.start(database, template, work));
        for mut server in servers.collect::<Vec<_>>() {
            let time = if is_during_move {
                world.wait_for_a_move().await;
                random(20_000)
            } else {
                // The start takes a part of this time.
                400_000 + random(1_600_000)
            };
            tokio::time::sleep(Duration::from_micros(time.try_into().unwrap())).await;
            server.kill();
        }
        with_notes += u32::from(world.check().await > 0);
    }
    let mut server = world.start(database, TEMPLATES[0], ENDS);
    let end = Instant::now();
    while !server.is_done() {
        assert!(
            end.elapsed() < LONGEST,
            "the server does not come to an end"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(world.check().await, 0);
    let versions = world.versions().await;
    let mut expected = BTreeSet::new();
    for (_, _, original, archive, ..) in &versions {
        expected.insert(format!("originals/{}", original.as_ref().unwrap()));
        expected.extend(archive.as_ref().map(|path| format!("archive/{path}")));
    }
    let stored = world.files.stored().into_iter();
    let stored = stored.filter(|name| !name.starts_with("depaper-thumbnails/"));
    let (folders, stored): (BTreeSet<_>, BTreeSet<_>) =
        stored.partition(|name| name.ends_with('/'));
    let left = stored.difference(&expected).filter(|name| {
        let path = name.split_once('/').map_or("", |(_, path)| path);
        !world.is_left_by_import(path)
    });
    let left: Vec<_> = left.collect();
    let lost: Vec<_> = expected.difference(&stored).collect();
    assert!(
        left.is_empty() && lost.is_empty(),
        "left: {left:?}, lost: {lost:?}"
    );
    println!(
        "{with_notes} of {count} kills left files on their way; {} versions; empty: {folders:?}",
        versions.len()
    );
    folders
}

/// Waits until the command has ended, or until it is time for its death.
async fn is_done_before(command: &mut Server, mut dies: impl AsyncFnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if command.is_done() {
            return true;
        }
        if dies().await {
            return false;
        }
        assert!(
            start.elapsed() < LONGEST,
            "the command does not come to an end"
        );
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

on_every_system! {
    async fn every_file_is_where_the_database_or_a_note_says(database: TestDatabase) {
        let settings = write_database(&database.settings);
        let kills = std::env::var("DEPAPER_TEST_KILLS").ok();
        let kills = kills.map(|kills| kills.parse().unwrap());
        let kills = kills.unwrap_or(match database.settings.system() {
            System::Sqlite => 12,
            System::Postgres | System::MariaDb => 8,
        });
        let world = World::new(database).await;
        let empty = kill_servers(&world, &settings, kills, NO_IMPORTS).await;
        assert!(empty.is_empty(), "{empty:?}");
        kill_servers(&world, &settings, kills, EVERYTHING).await;
    }

    /// Documents come, go, and get other names and files, all at the same time.
    async fn a_check_beside_a_server_sees_no_problem(database: TestDatabase) {
        let settings = write_database(&database.settings);
        let world = World::new(database).await;
        world.fill().await;
        let mut server = world.start(&settings, TEMPLATES[0], EVERYTHING);
        world.wait_for_a_move().await;
        let (start, mut rounds, mut checked) = (Instant::now(), 0, 0);
        while start.elapsed() < Duration::from_secs(20) || rounds < 10 {
            assert!(start.elapsed() < LONGEST, "too slow");
            checked += world.check_like_an_administrator().await;
            rounds += 1;
            world.fill().await;
        }
        assert!(!server.is_done());
        server.kill();
        println!("{rounds} checks of {checked} documents");
        assert!(checked > 100);
    }

    async fn a_command_that_is_killed_can_run_again(database: TestDatabase) {
        // The command looks at 200 documents at once.
        const COUNT: usize = 300;
        const KILLS: usize = 8;
        let settings = write_database(&database.settings);
        let world = World::new(database).await;
        for _ in 0..COUNT {
            let title = TITLES[random(TITLES.len())];
            world.add(title, false).await;
        }
        let (mut kills, mut with_notes) = (0, 0);
        for template in &TEMPLATES[..2] {
            // The last one comes to its end.
            for kill in 0..=KILLS {
                let old = world.moves().await;
                let mut command = world.start(&settings, template, RENAMES);
                let (start, time) = (Instant::now(), Duration::from_millis(random_time(1000)));
                let is_done = is_done_before(&mut command, async || match kill {
                    KILLS => false,
                    // Every second one dies while it moves files, and the others
                    // at any moment, for example during the start.
                    _ if kill % 2 == 0 => {
                        let new = world.moves().await;
                        !new.is_empty() && new != old
                    }
                    _ => start.elapsed() > time,
                });
                if is_done.await {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(random_time(20))).await;
                command.kill();
                kills += 1;
                with_notes += u32::from(world.check().await > 0);
            }
            assert_eq!(world.check().await, 0);
            assert_eq!(world.files.stored().len(), 3 * COUNT);
        }
        println!("{with_notes} of {kills} kills left files on their way");
        assert!(kills > 0);
    }
}
