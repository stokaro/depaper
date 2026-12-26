//! A server that is killed again and again while it reads documents again. After
//! each death, every document has its original, a complete archive file and a
//! thumbnail, and no other file is there without a note about it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use depaper_core::{Actor, Archive, ImportValues, Moves, Renewals, WhatAgain};
use depaper_database::sea_query::{Alias, Query};
use depaper_database::{Database, DatabaseSettings};
use depaper_processing::{ArchiveFiles, Stop};
use depaper_storage::{Folder, MediaStore};
use serde_json::{Value, json};

use super::notes;
use crate::common::TestDatabase;
use crate::importer::{Importer, open, settings, upload};
use crate::killed::{Server, read_database, server_settings, write_database};
use crate::page_edits::pdf;
use crate::{on_every_system, with_engines};

const DOCUMENTS: usize = 4;

/// How many deaths must leave a note, so files are on their way.
const HITS: usize = 12;

/// How many of them must come while the new archive file has no name of its own: the old
/// one is gone, and the new one does not have its name yet.
const WITHOUT_NAME: usize = 3;

const LONGEST: Duration = Duration::from_mins(3);

fn rules() -> depaper_core::ImportSettings {
    let mut rules = settings();
    // Such a file has a text, so this is much faster than a scan.
    rules.processing.archive_files = ArchiveFiles::Always;
    rules
}

/// The copy of this program that the test kills. Without the settings, there is
/// nothing to do.
pub async fn serve() {
    let Some(server) = server_settings() else {
        return;
    };
    let folder = Path::new(server["folder"].as_str().unwrap());
    let database = Database::connect(&read_database(&server["database"]))
        .await
        .unwrap();
    let media = MediaStore::open(&folder.join("media")).unwrap();
    media
        .lock(Duration::from_secs(10))
        .unwrap()
        .remove_leftovers();
    let time = Duration::from_secs(60);
    let imports = open(
        Archive::new(database),
        folder,
        &crate::programs(),
        &rules(),
        time,
    );
    let moves = Moves::new(imports.clone());
    moves.repair().await.unwrap();
    let renewals = Renewals::new(imports);
    renewals.finish().await;
    let ids: Vec<i64> = serde_json::from_value(server["ids"].clone()).unwrap();
    let is_last = server["is_last"] == true;
    let read = async {
        loop {
            let stop = Stop::new();
            let counts = renewals.read_all(ids.clone(), WhatAgain::Everything, 2, &stop, |_| ());
            assert_eq!(counts.await.unwrap().done, ids.len());
            if is_last {
                moves.rename_all(|_, _| ()).await.unwrap();
                return;
            }
        }
    };
    tokio::select! {
        () = read => {}
        _ = moves.run() => {}
    }
}

fn start(
    importer: &Importer,
    database: &DatabaseSettings,
    ids: &BTreeMap<i64, Vec<u8>>,
    is_last: bool,
) -> Server {
    let settings = json!({
        "folder": importer.folder.path(),
        "database": write_database(database),
        "ids": ids.keys().collect::<Vec<_>>(),
        "is_last": is_last,
    });
    Server::start_as("the_server_of_renewals", &settings)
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

/// The notes about files that get other names.
pub async fn moves(importer: &Importer) -> Vec<(i64, Option<String>)> {
    let notes = Query::select()
        .columns(["document_id", "note"].map(Alias::new))
        .from(Alias::new("depaper_unfinished_moves"))
        .take();
    let mut connection = importer.test.database.connection().await.unwrap();
    connection.fetch_all(&notes).await.unwrap()
}

async fn check(importer: &Importer, ids: &BTreeMap<i64, Vec<u8>>) -> BTreeSet<String> {
    type Row = (i64, Option<String>, Option<String>);
    let mut known = BTreeSet::new();
    let moves = moves(importer).await;
    let removals = notes(importer).await;
    let read = Query::select()
        .columns(["id", "archive_path", "archive_checksum"].map(Alias::new))
        .from(Alias::new("depaper_document_files"))
        .take();
    let mut connection = importer.test.database.connection().await.unwrap();
    let rows: Vec<Row> = connection.fetch_all(&read).await.unwrap();
    drop(connection);
    assert_eq!(rows.len(), ids.len());
    for note in moves.iter().filter_map(|(_, note)| note.as_ref()) {
        collect(&serde_json::from_str(note).unwrap(), &mut known);
    }
    let of_removals: Vec<(i64, Value)> = removals
        .iter()
        .map(|(id, note)| (*id, serde_json::from_str(note).unwrap()))
        .collect();
    let media = MediaStore::open(&importer.path("media")).unwrap();
    for (id, archive, checksum) in rows {
        let name = format!("{id:07}");
        let original = importer.path(&format!("media/documents/originals/{name}.pdf"));
        assert!(
            std::fs::read(original).unwrap() == ids[&id],
            "{id} has another original"
        );
        let (archive, checksum) = (archive.unwrap(), checksum.unwrap());
        // The mover of the dead server can have given it the next name already.
        let mut names = BTreeSet::from([archive.clone()]);
        for (_, note) in moves.iter().filter(|(document, _)| *document == id) {
            let note = note
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .unwrap();
            collect(&note.unwrap_or(Value::Null), &mut names);
        }
        let is_complete = |name: &String| {
            let found = media.read_identity(Folder::ArchiveFiles, name);
            found.is_ok_and(|(_, found)| found == checksum)
        };
        assert!(
            names.iter().any(is_complete),
            "{id} has lost {archive}: {moves:?}"
        );
        known.insert(archive);
        // At every moment, there is a complete picture.
        let picture = importer.path(&format!("media/documents/depaper-thumbnails/{name}.webp"));
        let picture = std::fs::read(picture).unwrap();
        assert!(
            image::load_from_memory(&picture).is_ok(),
            "{id} has a damaged picture"
        );
        known.extend([format!("{name}.pdf"), format!("{name}.webp")]);
    }
    for (_, note) in &of_removals {
        collect(note, &mut known);
    }
    // The name beside a thumbnail is in a note in another form.
    let coming = |name: &str| {
        of_removals.iter().any(|(id, note)| {
            name.starts_with(&format!("{id:07}")) && !note["renewal"]["thumbnail"].is_null()
        })
    };
    for name in importer.files("media/documents") {
        let (_, path) = name.split_once('/').unwrap_or(("", &name));
        let is_unfinished = name.contains(".depaper-tmp-");
        assert!(
            is_unfinished || known.contains(path) || coming(path),
            "nobody knows {name}: {of_removals:?}"
        );
    }
    importer.files("media/documents").into_iter().collect()
}

on_every_system! {
    async fn a_kill_leaves_every_document_complete(database: TestDatabase) {
        let settings = database.settings.clone();
        let mut importer = with_engines(Importer::new(database).await);
        importer.settings = rules();
        let working = importer.start().await;
        let mut ids = BTreeMap::new();
        for index in 0..DOCUMENTS {
            let content = pdf(&[&format!("Letter{index}"), "Second"], false);
            let values = ImportValues::default();
            let system = Actor::system();
            let task = upload(&working.imports, &system, "a.pdf", &content, values);
            let record = importer.end_of(&task.await.unwrap()).await;
            let id = record.result["document_id"].as_i64();
            ids.insert(id.unwrap_or_else(|| panic!("{record:?}")), content);
        }
        working.stop().await;
        let before = check(&importer, &ids).await;
        let (mut round, mut hits, mut without_name) = (0, 0, 0);
        let places: Vec<_> = ids.keys().collect();
        let places: Vec<_> = places
            .into_iter()
            .map(|id| importer.path(&format!("media/documents/archive/{id:07}.pdf")))
            .collect();
        let begin = Instant::now();
        while hits < HITS || without_name < WITHOUT_NAME {
            assert!(begin.elapsed() < LONGEST, "only {hits} of {round} kills hit some work");
            let of_the_dead: BTreeSet<_> = notes(&importer).await.into_iter().collect();
            let mut server = start(&importer, &settings, &ids, false);
            let start = Instant::now();
            // Files are on their way only for a small part of the time. In every third
            // round, a new name in the folder is the sign and not a note. So a file
            // whose note comes too late has no note when the server dies. In another one,
            // the sign is an old archive file that is gone.
            let names: BTreeSet<_> = importer.files("media/documents").into_iter().collect();
            let is_new = |name: &String| {
                !names.contains(name) && !name.contains(".depaper-tmp-")
            };
            loop {
                let is_time = match round % 3 {
                    0 => notes(&importer).await.iter().any(|note| !of_the_dead.contains(note)),
                    1 => importer.files("media/documents").iter().any(is_new),
                    _ => places.iter().any(|place| !place.exists()),
                };
                if is_time {
                    break;
                }
                assert!(start.elapsed() < LONGEST, "the server reads nothing");
                // The runtime sleeps for a millisecond at least, and that is too long here.
                std::thread::sleep(Duration::from_micros(50));
            }
            let longest = if round % 3 == 0 { 25_000 } else { 3_000 };
            let moment = uuid::Uuid::new_v4().as_u128() % longest;
            tokio::time::sleep(Duration::from_micros(moment as u64)).await;
            server.kill();
            round += 1;
            let left = notes(&importer).await;
            if !(left.is_empty() && moves(&importer).await.is_empty()) {
                hits += 1;
            }
            let waits = |note: &str| {
                let note: Value = serde_json::from_str(note).unwrap();
                note["files"] == json!([]) && note["renewal"]["archive"].is_object()
            };
            without_name += usize::from(left.iter().any(|(_, note)| waits(note)));
            check(&importer, &ids).await;
        }

        let mut server = start(&importer, &settings, &ids, true);
        let start = Instant::now();
        while !server.is_done() {
            assert!(start.elapsed() < LONGEST, "the server does not come to an end");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(check(&importer, &ids).await, before);
        assert!(notes(&importer).await.is_empty() && moves(&importer).await.is_empty());
        println!("{hits} of {round} kills left files on their way, {without_name} without a name");
    }
}
