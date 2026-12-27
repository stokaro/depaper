//! A server that is killed again and again while it fetches mails and imports their
//! files. Afterward, every file of every mail is one document.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;
#[allow(dead_code)]
mod killed;
mod mailroom;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use common::TestDatabase;
use depaper_core::{Archive, MailRuleInput, Mailroom};
use depaper_database::{Database, System};
use depaper_mail::Mailboxes;
use depaper_tasks::{Jobs, Limits, Patience};
use importer::{open, programs, settings};
use killed::{Server, read_database, server_settings, write_database};
use mailroom::{World, mail};
use serde_json::json;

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

/// Without the settings it is an empty test.
#[tokio::test(flavor = "multi_thread")]
async fn server_process() {
    let Some(server) = server_settings() else {
        return;
    };
    let folder = Path::new(server["folder"].as_str().unwrap());
    let database = Database::connect(&read_database(&server["database"]))
        .await
        .unwrap();
    depaper_processing::remove_leftovers(&folder.join("scratch")).unwrap();
    let archive = Archive::new(database).with_secret_key(server["key"].as_str().unwrap());
    let time = Duration::from_secs(60);
    let imports = open(archive, folder, &programs(), &settings(), time);
    let queue = imports.queue(LIMITS, Jobs::default()).await.unwrap();
    let room = Mailroom::new(imports, Mailboxes::new(None, true));
    let account = server["account"].as_i64().unwrap();
    tokio::spawn(async move {
        loop {
            let fetch = room.fetch(account).await.unwrap();
            assert_eq!(fetch.problems, [""; 0]);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    });
    queue.run(std::future::pending()).await;
}

on_every_system! {
    async fn every_file_of_a_mail_is_one_document(database: TestDatabase) {
        let hits = std::env::var("DEPAPER_TEST_HITS").ok().map(|hits| hits.parse().unwrap());
        let hits = hits.unwrap_or(match database.settings.system() {
            System::Sqlite => 25,
            // An interrupted import waits there until the lock is certainly free.
            System::Postgres | System::MariaDb => 8,
        });
        let database_settings = write_database(&database.settings);
        let world = World::new(database).await;
        world.rule("All", MailRuleInput::default()).await;
        let server = || Server::start(&json!({
            "folder": world.importer.folder.path(),
            "database": database_settings,
            "key": world.key,
            "account": world.account,
        }));
        let mut mails = 0;
        let mut round = 0;
        let mut interrupted = 0;
        let mut latest = Duration::from_millis(400);
        while interrupted < hits {
            round += 1;
            assert!(round < 20 * hits, "only {interrupted} kills hit something");
            for _ in 0..2 {
                mails += 1;
                let (first, second) = (format!("{mails} first"), format!("{mails} second"));
                world.server.put("INBOX", &mail(&format!("Mail {mails}"), &[
                    ("a.txt", "attachment", &first),
                    ("b.txt", "attachment", &second),
                ]));
            }
            world.server.heard("");
            let mut process = server();
            // The first command says that the process works.
            let start = Instant::now();
            while world.server.office().heard.is_empty() && start.elapsed() < Duration::from_secs(20) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            let moment = uuid::Uuid::new_v4().as_u128() % latest.as_micros();
            tokio::time::sleep(Duration::from_micros(moment as u64)).await;
            process.kill();
            // Something is left: a mail that nobody has taken, or a file.
            let is_open = |row: &mailroom::Seen| row.2 != "[]";
            let waiting = world.waiting().await;
            let known = waiting.len() + world.records().await.len();
            if known < mails || waiting.iter().any(is_open) {
                interrupted += 1;
                latest = latest * 5 / 4;
            } else {
                // Everything was faster.
                latest /= 2;
            }
        }

        let process = server();
        let start = Instant::now();
        loop {
            let waiting = world.waiting().await;
            let records = world.records().await.len();
            if waiting.len() + records == mails && waiting.iter().all(|row| row.2 == "[]") {
                break;
            }
            assert!(start.elapsed() < Duration::from_mins(4), "{waiting:?}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        drop(process);

        let mut contents = BTreeMap::new();
        for id in world.importer.document_ids().await {
            let document = world.importer.document(&world.test().system, id).await;
            *contents.entry(document.content.trim().to_owned()).or_insert(0) += 1;
        }
        // The same file can be in the way of three kills, and then its mail has failed.
        let failed = world.records().await;
        for record in &failed {
            assert_eq!(record.2, "FAILED");
            assert!(record.3.as_ref().unwrap().contains("ended 3 times"), "{record:?}");
        }
        for number in 1..=mails {
            let has_failed = failed.iter().any(|record| record.1 == format!("Mail {number}"));
            for part in ["first", "second"] {
                let count = contents.remove(&format!("{number} {part}")).unwrap_or(0);
                assert!(count == 1 || count == 0 && has_failed, "{number} {part}: {count}");
            }
        }
        assert_eq!(contents, BTreeMap::new());
        assert_eq!(world.server.letters("INBOX").len(), mails);
        println!("{interrupted} of {round} kills, {mails} mails, {} failed", failed.len());
    }
}
