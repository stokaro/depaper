//! A server that is killed again and again during its imports. After each
//! death, every file is a complete document, or it is still there.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::TestDatabase;
use depaper_core::{Actor, Archive, ImportValues, Imports};
use depaper_database::sea_query::{Alias, Query};
use depaper_database::{Database, DatabaseSettings, Password, ServerSettings, System};
use depaper_storage::MediaStore;
use depaper_tasks::{Jobs, Limits, Patience};
use importer::{Importer, Record, consume, open, programs, settings, upload};
use serde_json::{Value, json};

/// Tells a copy of this test program to be the server. It has the folder and
/// the database.
const SERVER: &str = "DEPAPER_TEST_IMPORT_SERVER";

const LIMITS: Limits = Limits {
    at_once: 2,
    time: Duration::from_mins(1),
    // A living server shows itself every two seconds.
    patience: Patience {
        own_lock: Duration::from_millis(3500),
        other_lock: Duration::from_millis(4000),
        stop: Duration::from_millis(500),
    },
};

/// Only a server that imports nothing needs so long until a kill hits an import.
const LONGEST: Duration = Duration::from_mins(2);

/// Without the variable it is an empty test.
#[tokio::test(flavor = "multi_thread")]
async fn server_process() {
    let Ok(server) = std::env::var(SERVER) else {
        return;
    };
    let server: Value = serde_json::from_str(&server).unwrap();
    let folder = Path::new(server["folder"].as_str().unwrap());
    let database = Database::connect(&read_settings(&server["database"]))
        .await
        .unwrap();
    // As the start of the real server does it.
    depaper_processing::remove_leftovers(&folder.join("scratch")).unwrap();
    let media = MediaStore::open(&folder.join("media")).unwrap();
    media
        .lock(Duration::from_secs(10))
        .unwrap()
        .remove_leftovers();
    let imports = open(Archive::new(database), folder, &programs(), &settings());
    let queue = imports.queue(LIMITS, Jobs::default()).await.unwrap();
    queue.run(std::future::pending()).await;
}

fn write_settings(settings: &DatabaseSettings) -> Value {
    match settings {
        DatabaseSettings::Sqlite { file, .. } => json!({ "file": file }),
        DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server) => json!({
            "is_postgres": settings.system() == System::Postgres,
            "host": server.host,
            "port": server.port,
            "name": server.name,
            "user": server.user,
            "password": server.password.expose(),
        }),
    }
}

fn read_settings(value: &Value) -> DatabaseSettings {
    let text = |name: &str| value[name].as_str().unwrap();
    if value["file"].is_string() {
        return DatabaseSettings::sqlite(PathBuf::from(text("file")));
    }
    let port = value["port"].as_u64().unwrap().try_into().unwrap();
    let password = Password::new(text("password"));
    let server = ServerSettings::new(text("host"), port, text("name"), text("user"), password);
    match value["is_postgres"].as_bool().unwrap() {
        true => DatabaseSettings::Postgres(server),
        false => DatabaseSettings::MariaDb(server),
    }
}

struct Server(Child);

impl Server {
    fn start(importer: &Importer, database: &DatabaseSettings) -> Self {
        let server = json!({
            "folder": importer.folder.path(),
            "database": write_settings(database),
        });
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["server_process", "--exact", "--nocapture"])
            .env(SERVER, server.to_string())
            .stdout(Stdio::null())
            .spawn();
        Self(child.unwrap())
    }

    fn kill(&mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A file that somebody gave to Depaper.
struct Given {
    name: String,
    content: Vec<u8>,
    /// Only for a file of the folder.
    path: Option<PathBuf>,
}

impl Given {
    fn new(index: usize) -> Self {
        let line = format!("Line of the file {index}\n");
        // Some are so large that a kill can hit the writing of a part.
        let lines = if index.is_multiple_of(3) { 60_000 } else { 1 };
        Self {
            name: format!("{index}.txt"),
            content: line.repeat(lines).into(),
            path: None,
        }
    }

    async fn give(&mut self, importer: &Importer, imports: &Imports, actor: &Actor, index: usize) {
        if index.is_multiple_of(2) {
            let owner_id = actor.user_id();
            let values = ImportValues {
                owner_id,
                ..Default::default()
            };
            upload(imports, actor, &self.name, &self.content, values)
                .await
                .unwrap();
        } else {
            let path = importer.file(&self.name, &self.content);
            consume(imports, &path).await;
            self.path = Some(path);
        }
    }
}

/// The imports that run, or did so when their server died.
async fn started(importer: &Importer, attempt: i32) -> BTreeSet<String> {
    let records = importer.records().await.into_iter();
    let started =
        records.filter(|(_, record)| record.status == "started" && record.attempt >= attempt);
    started.map(|(id, _)| id).collect()
}

/// The imports with something left to do. Behind the commit, this is the note
/// about the source.
async fn at_work(importer: &Importer) -> BTreeSet<String> {
    let notes = importer.notes().await.into_iter();
    let mut imports = started(importer, 1).await;
    imports.extend(notes.map(|task| format!("note of {task}")));
    imports
}

/// Every file is a document or still there. Returns the documents by the name
/// of the file.
async fn check(importer: &Importer, given: &[Given]) -> BTreeMap<String, i64> {
    let system = Actor::system();
    let mut documents = BTreeMap::new();
    for id in importer.document_ids().await {
        let document = importer.document(&system, id).await;
        let file = document.first_file().unwrap();
        let name = file.original_name.clone().unwrap();
        let given = given.iter().find(|given| given.name == name).unwrap();
        assert_eq!(document.content.as_bytes(), given.content);
        let media = importer.path("media/documents");
        let original = fs::read(media.join(format!("originals/{id:07}.txt"))).unwrap();
        assert!(
            original == given.content,
            "the document {id} has another file"
        );
        assert!(
            media
                .join(format!("depaper-thumbnails/{id:07}.webp"))
                .exists()
        );
        assert!(!importer.test.history(id).await.is_empty());
        let double = documents.insert(name.clone(), id);
        assert_eq!(double, None, "{name} was imported twice");
    }
    let waiting = importer.files("data").into_iter();
    let waiting: Vec<_> = waiting
        .map(|name| fs::read(importer.path("data").join(name)).unwrap())
        .collect();
    let records = importer.records().await;
    let successes = records
        .iter()
        .filter(|(_, record)| record.status == "success");
    let successes: Vec<_> = successes
        .map(|(_, record)| record.result["document_id"].as_i64())
        .collect();
    assert_eq!(successes.len(), documents.len());
    for given in given {
        if let Some(id) = documents.get(&given.name) {
            assert!(successes.contains(&Some(*id)));
            continue;
        }
        let is_there = match &given.path {
            Some(path) => fs::read(path).unwrap() == given.content,
            None => waiting.contains(&given.content),
        };
        assert!(is_there, "{} is lost", given.name);
    }
    documents
}

/// Waits until the server has nothing to do.
async fn wait_for_rest(importer: &Importer) -> Vec<(String, Record)> {
    for _ in 0..600 {
        let records = importer.records().await;
        let is_open =
            |(_, record): &(String, Record)| matches!(&*record.status, "pending" | "started");
        if !records.iter().any(is_open) {
            return records;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the server does not come to an end");
}

/// The last messages of all imports: the file, the step and the document.
async fn ends(importer: &Importer) -> Vec<(String, String, Option<i64>)> {
    let read = Query::select()
        .column(Alias::new("event"))
        .from(Alias::new("depaper_live_events"))
        .take();
    let mut connection = importer.test.database.connection().await.unwrap();
    let events: Vec<(String,)> = connection.fetch_all(&read).await.unwrap();
    let events = events.into_iter().map(|(event,)| {
        let event: Value = serde_json::from_str(&event).unwrap();
        let text = |field: &str| event[field].as_str().unwrap().to_owned();
        let document = event["document_id"].as_i64();
        (text("file_name"), text("step"), document)
    });
    let is_end = |(_, step, _): &(_, String, _)| ["finished", "failed"].contains(&&**step);
    events.filter(is_end).collect()
}

on_every_system! {
    async fn a_file_is_a_document_or_still_there(database: TestDatabase) {
        let settings = database.settings.clone();
        // How many kills must hit an import.
        let hits = std::env::var("DEPAPER_TEST_HITS").ok().map(|hits| hits.parse().unwrap());
        let hits = hits.unwrap_or(match settings.system() {
            System::Sqlite => 40,
            // Each interrupted import waits there until the lock is certainly
            // free.
            System::Postgres | System::MariaDb => 14,
        });
        let importer = Importer::new(database).await;
        let (user, _) = importer.test.user("ada", &["add_document"]).await;
        let actor = importer.test.actor(user).await;
        // The test only adds files. The other process imports them.
        let imports = importer.imports();
        let mut given: Vec<Given> = Vec::new();
        let (mut round, mut interrupted) = (0, 0);
        // The moments that matter most: files without a document, and a
        // document whose source is still there.
        let (mut before_commit, mut after_commit) = (0, 0);
        // Most kills come at a random moment of an import. The latest one
        // follows the length of an import on this computer.
        let mut latest = Duration::from_millis(200);
        let mut last_hit = Instant::now();
        while interrupted < hits {
            let time = last_hit.elapsed();
            assert!(time < LONGEST, "only {interrupted} of {round} kills hit an import");
            while given.len() < 2 * round + 3 {
                let index = given.len();
                let mut new = Given::new(index);
                new.give(&importer, &imports, &actor, index).await;
                given.push(new);
            }
            let before = at_work(&importer).await;
            let files = importer.files("media");
            let mut server = Server::start(&importer, &settings);
            // On a database server, the next attempt begins after some seconds.
            let attempt = if round % 4 == 3 && !before.is_empty() { 2 } else { 1 };
            let start = Instant::now();
            while started(&importer, attempt).await.is_subset(&before)
                && start.elapsed() < Duration::from_secs(8)
            {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            if round % 4 == 1 {
                // The thumbnail is the last file before the commit.
                let is_new = |name: &String| name.ends_with(".webp") && !files.contains(name);
                while !importer.files("media").iter().any(is_new)
                    && start.elapsed() < Duration::from_secs(8)
                {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            } else {
                let moment = uuid::Uuid::new_v4().as_u128() % latest.as_micros();
                tokio::time::sleep(Duration::from_micros(moment as u64)).await;
            }
            server.kill();
            round += 1;
            if at_work(&importer).await.is_subset(&before) {
                // The import was faster.
                latest = (latest / 2).max(Duration::from_millis(1));
            } else {
                latest = latest * 5 / 4;
                interrupted += 1;
                last_hit = Instant::now();
            }
            let documents = check(&importer, &given).await;
            before_commit += usize::from(importer.files("media").len() > 2 * documents.len());
            let mut sources = importer.files("data");
            // These are copies of files in the folder.
            sources.retain(|name| !name.ends_with(".part"));
            let sources = sources.len() + importer.files("consume").len();
            after_commit += usize::from(sources > given.len() - documents.len());
        }

        let mut server = Server::start(&importer, &settings);
        let records = wait_for_rest(&importer).await;
        assert!(importer.is_tidy().await);
        server.kill();
        let documents = check(&importer, &given).await;
        // A file without a document was interrupted three times. The last record
        // says where it is.
        let missing = given.iter().filter(|given| !documents.contains_key(&given.name));
        let mut kept = Vec::new();
        for given in missing {
            let of_file = |record: &&Record| {
                let message = record.result["error_message"].as_str().unwrap_or_default();
                message.starts_with(&format!("{}: ", given.name))
            };
            let records: Vec<_> = records.iter().map(|(_, record)| record).filter(of_file).collect();
            assert_eq!(records.len(), 3, "{records:?}");
            let place = match &given.path {
                Some(path) => path.clone(),
                None => importer.kept_file(records[2]),
            };
            assert_eq!(fs::read(&place).unwrap(), given.content);
            if given.path.is_none() {
                kept.push(place.strip_prefix(importer.path("data")).unwrap().to_str().unwrap().to_owned());
            }
        }
        // The browsers hear of one end for each file, whatever happened before.
        let mut ends = ends(&importer).await;
        ends.sort();
        let of_file = |given: &Given| match documents.get(&given.name) {
            Some(id) => (given.name.clone(), "finished".to_owned(), Some(*id)),
            None => (given.name.clone(), "failed".to_owned(), None),
        };
        let mut expected: Vec<_> = given.iter().map(of_file).collect();
        expected.sort();
        assert_eq!(ends, expected);
        println!(
            "{interrupted} of {round} rounds hit an import, {before_commit} between its files and \
             the commit, {after_commit} between the commit and the end of the source; {} documents \
             and {} files without one",
            documents.len(),
            given.len() - documents.len()
        );
        kept.sort();
        assert_eq!(importer.files("data"), kept);
        assert_eq!(importer.files("media").len(), 2 * documents.len());
        assert_eq!(importer.files("scratch"), [""; 0]);
    }
}
