//! An export that is killed again and again. After each death, the target has the last complete
//! export, or the new one. Only a kill in the short moment when the new files replace the old
//! ones can leave files of both, and then the checksums in the manifest say so.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
#[path = "../../../crates/core/tests/common/files.rs"]
mod files;
mod killed;

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use common::{NewDocument, Test, TestDatabase};
use depaper_core::{Archive, Export, ExportChoices};
use depaper_database::Database;
use depaper_storage::{ExportFolder, Folder, MediaStore};
use files::Files;
use killed::{Server, read_database, server_settings, write_database};
use serde_json::{Value, json};
use uuid::Uuid;

const DOCUMENTS: usize = 40;
const ROUNDS: usize = 30;
const LONGEST: Duration = Duration::from_mins(3);

/// Without the settings it is an empty test.
#[tokio::test(flavor = "multi_thread")]
async fn server_process() {
    let Some(settings) = server_settings() else {
        return;
    };
    let path = |name: &str| PathBuf::from(settings[name].as_str().unwrap());
    let database = read_database(&settings["database"]);
    let archive = Archive::new(Database::connect(&database).await.unwrap());
    let archive = archive.with_secret_key(settings["key"].as_str().unwrap());
    let export = Export {
        database,
        media: MediaStore::open(&path("media")).unwrap(),
        target: path("target"),
        choices: ExportChoices {
            delete: true,
            split_manifest: settings["is_split"].as_bool().unwrap(),
            ..Default::default()
        },
        version: "1.0.0",
    };
    let export = archive.export(export, &|_, _| ()).await.unwrap();
    let exported = export.publish().await.unwrap();
    assert_eq!((exported.missing, exported.problems), (0, 0));
}

fn read(path: &Path) -> Value {
    let text = fs::read(path).unwrap();
    serde_json::from_slice(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The titles of an export that is there as a whole. Nothing is one with files of two exports.
fn titles(target: &Path) -> Option<BTreeSet<String>> {
    let sum = |name: &Value| {
        let name = name.as_str().unwrap();
        // The same code reads a file of the export here as in the program.
        let content = fs::read(target.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
        let sum = ring::digest::digest(&ring::digest::SHA256, &content);
        let sum = sum.as_ref().iter().map(|byte| format!("{byte:02x}"));
        sum.collect::<String>()
    };
    let mut records: Vec<Value> =
        serde_json::from_value(read(&target.join("manifest.json"))).unwrap();
    let parts = records
        .iter()
        .filter(|record| record["model"] == "depaper.documentmanifest");
    let mut more = Vec::new();
    for part in parts {
        let file = &part["fields"]["file"];
        if part["fields"]["sha256"] != sum(file) {
            return None;
        }
        let part: Vec<Value> =
            serde_json::from_value(read(&target.join(file.as_str().unwrap()))).unwrap();
        more.extend(part);
    }
    records.extend(more);
    let mut titles = BTreeSet::new();
    for record in records
        .iter()
        .filter(|record| record["model"] == "documents.document")
    {
        for (file, checksum) in [
            ("__exported_file_name__", "checksum"),
            ("__exported_archive_name__", "archive_checksum"),
        ] {
            if record["fields"][checksum] != sum(&record[file]) {
                return None;
            }
        }
        let thumbnail = record["__exported_thumbnail_name__"].as_str().unwrap();
        let thumbnail = fs::read_to_string(target.join(thumbnail)).unwrap();
        if thumbnail != format!("Thumbnails of {}", record["pk"]) {
            return None;
        }
        titles.insert(format!("{} {}", record["pk"], record["fields"]["title"]));
    }
    Some(titles)
}

async fn kill_again_and_again(database: TestDatabase, is_split: bool) {
    let settings = write_database(&database.settings);
    let test = Test::new(database).await;
    let (files, target) = (Files::new(), tempfile::tempdir().unwrap());
    let mut documents = Vec::new();
    for _ in 0..DOCUMENTS {
        let id = NewDocument::titled("Rent").insert(&test.database).await;
        let content = format!("the letter {id}").repeat(20_000);
        files
            .give_content(&test.database, id, &format!("{id}.txt"), &content)
            .await;
        // Neither the size nor the time of a file says which document it belongs to.
        for (folder, name) in [
            (Folder::Originals, format!("{id}.txt")),
            (Folder::ArchiveFiles, format!("{id:07}.pdf")),
            (Folder::Thumbnails, format!("{id:07}.webp")),
        ] {
            let file = File::options().write(true).open(files.path(folder, &name));
            let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
            file.unwrap().set_modified(time).unwrap();
        }
        documents.push(id);
    }
    let settings = json!({
        "database": settings,
        "media": files.media.folder(Folder::Originals).ancestors().nth(2).unwrap(),
        "target": target.path(),
        "key": Uuid::new_v4().to_string(),
        "is_split": is_split,
    });
    let finish = |mut server: Server| async move {
        let start = Instant::now();
        while !server.is_done() {
            assert!(start.elapsed() < LONGEST, "the export does not end");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        start.elapsed()
    };
    let mut whole = finish(Server::start(&settings)).await;
    let mut last = titles(target.path()).unwrap();
    let (mut killed, mut new, mut mixed) = (0, 0, 0);
    for round in 0..ROUNDS {
        // Each document gets the name of the one behind it, so each file replaces another one.
        documents.rotate_left(1);
        for (place, id) in documents.iter().enumerate() {
            let title = match place % 2 {
                0 => "Rent".to_owned(),
                _ => format!("Rent of round {round}"),
            };
            test.sql(&format!(
                "UPDATE depaper_documents SET title = '{title}', created = '20{:02}-01-01' WHERE id = {id}",
                place + 10
            ))
            .await;
        }
        let mut server = Server::start(&settings);
        // Some of them come to their end.
        let part = Uuid::new_v4().as_u128() as f64 / u128::MAX as f64;
        let moment = whole.mul_f64(1.3 * part);
        let start = Instant::now();
        while start.elapsed() < moment && !server.is_done() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        if server.is_done() {
            whole = start.elapsed();
        } else {
            server.kill();
            killed += 1;
            whole = whole.mul_f64(1.05);
        }
        // Another export can begin, although nobody has ended this one.
        drop(ExportFolder::open(target.path()).unwrap());
        match titles(target.path()) {
            Some(found) if found == last => {}
            Some(found) => {
                assert!(
                    found
                        .iter()
                        .any(|title| title.contains(&format!("round {round}")))
                );
                new += 1;
                last = found;
            }
            None => {
                mixed += 1;
                finish(Server::start(&settings)).await;
                last = titles(target.path()).expect("the next export repairs it");
            }
        }
    }
    finish(Server::start(&settings)).await;
    let found = titles(target.path()).unwrap();
    assert_eq!(found.len(), DOCUMENTS);
    // A killed process may leave private scratch files. Outside the work
    // directory each document has three files and perhaps a manifest. The export has a
    // manifest, its metadata and the list of its files.
    let files: BTreeSet<_> = fs::read_dir(target.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name != depaper_storage::EXPORT_WORK)
        .collect();
    let expected = 3 + DOCUMENTS * (3 + usize::from(is_split));
    assert_eq!(files.len(), expected, "{files:?}");
    println!(
        "{killed} of {ROUNDS} exports were killed, {new} got complete, {mixed} had files of two"
    );
    assert!(
        killed > ROUNDS / 4 && mixed < killed / 2,
        "{killed} {mixed}"
    );
}

on_every_system! {
    async fn the_last_export_stays_until_the_next_one_is_complete(database: TestDatabase) {
        kill_again_and_again(database, false).await;
    }

    async fn the_manifests_of_the_documents_stay_too(database: TestDatabase) {
        kill_again_and_again(database, true).await;
    }
}
