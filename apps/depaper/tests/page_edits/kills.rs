//! A server that is killed again and again while pages move into new documents
//! and the old ones go to the trash. After each death, either the old document
//! is in the archive, or all new ones are, and no byte of the old file has
//! changed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use depaper_core::{
    Actor, Archive, DocumentSelection, FilePassword, ImportValues, Imports, Merge, PageEdit,
    PageRequest, SourceMode, Trigger,
};
use depaper_database::{Database, DatabaseSettings};
use depaper_storage::MediaStore;
use depaper_tasks::{Jobs, Limits, Patience};
use serde_json::json;

use super::{EVERYTHING, IN_PLACE_OF_THE_OLD, choice, pages, pdf, run};
use crate::common::{TestDatabase, random_password};
use crate::importer::{Importer, Record, open, settings, upload};
use crate::killed::{Server, read_database, server_settings, write_database};
use crate::{on_every_system, with_engines};

const LIMITS: Limits = Limits {
    at_once: 1,
    time: Duration::from_mins(1),
    // A living server shows itself every two seconds.
    patience: Patience {
        own_lock: Duration::from_millis(3500),
        other_lock: Duration::from_millis(4000),
        stop: Duration::from_millis(500),
    },
};

/// How many kills must hit an operation or one of its imports.
const HITS: usize = 10;

/// Only a server that does nothing needs so long until a kill hits its work.
const LONGEST: Duration = Duration::from_mins(3);

/// The copy of this program that the test kills. Without the settings, there is
/// nothing to do.
pub async fn serve() {
    let Some(server) = server_settings() else {
        return;
    };
    let folder = Path::new(server["folder"].as_str().unwrap());
    let database = read_database(&server["database"]);
    let database = Database::connect(&database).await.unwrap();
    // As the start of the real server does it.
    depaper_processing::remove_leftovers(&folder.join("scratch")).unwrap();
    let media = MediaStore::open(&folder.join("media")).unwrap();
    // The lock goes back at once, because the imports need it.
    media
        .lock(Duration::from_secs(10))
        .unwrap()
        .remove_leftovers();
    let imports = open(
        Archive::new(database),
        folder,
        &crate::programs(),
        &settings(),
        Duration::from_secs(60),
    );
    let queue = imports.queue(LIMITS, Jobs::default()).await.unwrap();
    queue.run(std::future::pending()).await;
}

fn start(importer: &Importer, database: &DatabaseSettings) -> Server {
    let settings = json!({
        "folder": importer.folder.path(),
        "database": write_database(database),
    });
    Server::start_as("the_server_of_page_edits", &settings)
}

/// Documents that wait for an operation.
struct Prepared {
    old: BTreeMap<i64, Vec<u8>>,
    new: Vec<Vec<String>>,
    edit: PageEdit,
}

/// An operation with the documents that it replaces.
struct Given {
    task: String,
    /// The numbers of the old documents, and the bytes of their files.
    old: BTreeMap<i64, Vec<u8>>,
    /// The words on the pages of each new document.
    new: Vec<Vec<String>>,
}

/// What the test finds after a death.
struct Found {
    /// The words of each document that nobody has uploaded.
    new: BTreeSet<Vec<String>>,
    /// The operations whose old documents are gone.
    replaced: usize,
}

struct World {
    importer: Importer,
    imports: Imports,
    actor: Actor,
    user: i64,
    given: Vec<Given>,
}

impl World {
    /// Uploads the documents for one operation with a server that nobody kills.
    async fn upload(&self, files: &[Vec<u8>]) -> BTreeMap<i64, Vec<u8>> {
        let working = self.importer.start().await;
        let mut documents = BTreeMap::new();
        for content in files {
            let values = ImportValues {
                owner_id: Some(self.user),
                ..Default::default()
            };
            let task = upload(&self.imports, &self.actor, "old.pdf", content, values).await;
            let record = self.importer.end_of(&task.unwrap()).await;
            let id = record.result["document_id"].as_i64();
            let id = id.unwrap_or_else(|| panic!("{record:?}"));
            documents.insert(id, content.clone());
        }
        working.stop().await;
        documents
    }

    /// Uploads documents for one operation of each kind, and then asks for all of
    /// them. The server for the uploads would end an operation that it has begun.
    async fn give(&mut self) {
        let mut prepared = Vec::new();
        for kind in 0..3 {
            prepared.push(self.prepare(self.given.len() + kind).await);
        }
        for prepared in prepared {
            self.ask(prepared).await;
        }
    }

    /// The words are new each time, so every page tells where it comes from.
    async fn prepare(&self, index: usize) -> Prepared {
        let word = |page: &str| format!("Page{page}of{index}");
        let words = ["A", "B", "C"].map(word);
        let texts: Vec<_> = words.iter().map(String::as_str).collect();
        let (files, new, edit) = match index % 3 {
            0 => {
                let edit = PageEdit::Choose {
                    results: vec![vec![choice(1, 0)], vec![choice(3, 0), choice(2, 0)]],
                    output: IN_PLACE_OF_THE_OLD,
                };
                let new = vec![vec![word("A")], vec![word("C"), word("B")]];
                (vec![pdf(&texts, false)], new, edit)
            }
            1 => {
                let files = texts.iter().map(|word| pdf(&[word], false)).collect();
                let edit = PageEdit::Merge(Merge {
                    deletes_originals: true,
                    ..Default::default()
                });
                (files, vec![words.to_vec()], edit)
            }
            _ => {
                let password = random_password();
                let paths = ["plain.pdf", "locked.pdf"].map(|name| self.importer.path(name));
                std::fs::write(&paths[0], pdf(&texts, false)).unwrap();
                let [plain, locked] = paths.each_ref().map(|path| path.to_str().unwrap());
                let arguments = [
                    "--encrypt",
                    &password,
                    &password,
                    "256",
                    "--",
                    plain,
                    locked,
                ];
                run("qpdf", &arguments);
                let files = vec![std::fs::read(locked).unwrap()];
                let edit = PageEdit::RemovePassword {
                    password: FilePassword(password),
                    output: IN_PLACE_OF_THE_OLD,
                };
                (files, vec![words.to_vec()], edit)
            }
        };
        Prepared {
            old: self.upload(&files).await,
            new,
            edit,
        }
    }

    async fn ask(&mut self, prepared: Prepared) {
        let Prepared { old, new, edit } = prepared;
        let request = PageRequest {
            edit,
            mode: SourceMode::LatestVersion,
            trigger: Trigger::ApiUpload,
        };
        let selection = DocumentSelection::Ids(old.keys().copied().collect());
        let task = self
            .imports
            .start_page_edit(&self.actor, &selection, &request);
        let task = task.await.unwrap();
        self.given.push(Given { task, old, new });
    }

    /// How many tasks have no end yet.
    async fn open_tasks(&self) -> usize {
        self.with_status("pending").await.len() + self.with_status("started").await.len()
    }

    async fn with_status(&self, status: &str) -> BTreeSet<String> {
        let records = self.importer.records().await.into_iter();
        let records = records.filter(|(_, record)| record.status == status);
        records.map(|(task, _)| task).collect()
    }

    /// The records from this task on, to explain a failure.
    async fn since(&self, task: &str) -> Vec<(String, Record)> {
        let mut records = self.importer.records().await;
        let first = records.iter().position(|(id, _)| id == task);
        records.split_off(first.unwrap())
    }

    /// The promise of the whole operation.
    async fn check(&self) -> Found {
        let there: BTreeSet<_> = self.importer.document_ids().await.into_iter().collect();
        let old: BTreeSet<_> = self
            .given
            .iter()
            .flat_map(|given| given.old.keys())
            .collect();
        let mut new = BTreeSet::new();
        for id in there.iter().filter(|id| !old.contains(id)) {
            let (_, content) = self.importer.original(*id).await;
            let words = pages(self.importer.folder.path(), &content).into_iter();
            let words: Vec<_> = words.map(|(word, _)| word).collect();
            let thumbnail = format!("media/documents/depaper-thumbnails/{id:07}.webp");
            assert!(
                self.importer.path(&thumbnail).exists(),
                "{id} has no thumbnail"
            );
            assert!(new.insert(words.clone()), "{words:?} is there twice");
        }
        let mut replaced = 0;
        for given in &self.given {
            for (id, content) in &given.old {
                // Also in the trash, somebody can get the file back.
                let stored = self.importer.original(*id).await.1;
                assert!(stored == *content, "the file of {id} has changed");
            }
            let left = given.old.keys().filter(|id| there.contains(id)).count();
            assert!(
                left == 0 || left == given.old.len(),
                "only a part of {:?} is gone",
                given.old.keys()
            );
            if left == 0 {
                replaced += 1;
                for words in &given.new {
                    assert!(new.contains(words), "{words:?} is lost");
                }
            }
        }
        Found { new, replaced }
    }
}

on_every_system! {
    async fn a_kill_leaves_the_old_document_or_all_new_ones(database: TestDatabase) {
        let settings = database.settings.clone();
        let importer = with_engines(Importer::new(database).await);
        let (user, _) = importer.test.user("ada", &EVERYTHING).await;
        let actor = importer.test.actor(user).await;
        let imports = importer.imports();
        let mut world = World { importer, imports, actor, user, given: Vec::new() };
        let (mut round, mut hits) = (0, 0);
        let mut latest = Duration::from_millis(400);
        let mut last_hit = Instant::now();
        while hits < HITS {
            assert!(last_hit.elapsed() < LONGEST, "only {hits} of {round} kills hit some work");
            if world.open_tasks().await < 2 {
                world.give().await;
            }
            // The record of a task stays like this for a while when its server is
            // dead. Such a task is no work of the next one.
            let of_the_dead = world.with_status("started").await;
            let mut server = start(&world.importer, &settings);
            let begin = Instant::now();
            while world.with_status("started").await.is_subset(&of_the_dead)
                && world.open_tasks().await > 0
            {
                assert!(begin.elapsed() < Duration::from_secs(30), "the server begins nothing");
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            // A random moment from the first step of the operation until its last
            // import.
            let moment = uuid::Uuid::new_v4().as_u128() % latest.as_micros();
            tokio::time::sleep(Duration::from_micros(moment as u64)).await;
            server.kill();
            round += 1;
            if world.with_status("started").await.is_subset(&of_the_dead) {
                latest = (latest / 2).max(Duration::from_millis(50));
            } else {
                latest = (latest * 3 / 2).min(Duration::from_secs(4));
                hits += 1;
                last_hit = Instant::now();
            }
            world.check().await;
        }

        // One more operation of each kind, which nobody disturbs. Only the
        // server of the test works on them.
        let disturbed = world.given.len();
        world.give().await;
        let server = start(&world.importer, &settings);
        for _ in 0..900 {
            if world.open_tasks().await == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if world.open_tasks().await > 0 {
            panic!("no end: {:#?}", world.since(&world.given[disturbed].task).await);
        }
        assert!(world.importer.is_tidy().await);
        drop(server);
        let found = world.check().await;
        let there = world.importer.document_ids().await;
        for given in &world.given[disturbed..] {
            if given.old.keys().any(|id| there.contains(id)) {
                let records = world.since(&given.task).await;
                panic!("{:?} replaced nothing: {records:#?}", given.new);
            }
        }
        println!(
            "{hits} of {round} kills hit some work; {} of {} operations replaced their documents, \
             and {} new documents are there",
            found.replaced,
            world.given.len(),
            found.new.len(),
        );
        // A failed import keeps its file, and nothing else is left.
        let records = world.importer.records().await;
        let failed = records.iter().filter(|(_, record)| {
            record.status == "failure"
                && record.result["error_message"]
                    .as_str()
                    .is_some_and(|message| message.contains("Depaper keeps the file as "))
        });
        assert_eq!(world.importer.files("data").len(), failed.count());
        assert_eq!(world.importer.files("scratch"), [""; 0]);
    }
}
