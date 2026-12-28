//! What Depaper remembers about the files of the consumption folder. Here the
//! test is the watcher, so it can offer a file at any moment.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::TestDatabase;
use depaper_core::{Actor, FolderFile, FolderFiles, ImportValues, Known, Leftover, Offered};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_storage::{Apart, OwnFolder};
use importer::{Importer, Record, STILL, file_at, folder_file, is_gone};

/// Bytes that have no known type.
const NOISE: [u8; 6] = [0x81, 0x9e, 0x03, 0xf5, 0x00, 0xc4];

async fn offer(files: &FolderFiles, file: &FolderFile, is_first: bool) -> Offered {
    let values = || async { Ok(ImportValues::default()) };
    let offered = files.offer(file, values, is_first, STILL);
    offered.await.unwrap()
}

/// The deletion of the file before can take the name away for a moment. Then the watcher
/// comes again too.
async fn offer_path(files: &FolderFiles, path: &Path, is_first: bool) -> Offered {
    for _ in 0..1000 {
        if let Ok(file) = file_at(path) {
            let offered = offer(files, &file, is_first).await;
            if !matches!(offered, Offered::HasChanged) {
                return offered;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no file at {path:?}")
}

/// The end of the import that an offer has begun.
async fn end_of(importer: &Importer, offered: Offered) -> Record {
    match offered {
        Offered::Taken(task) => importer.end_of(&task).await,
        other => panic!("{other:?}"),
    }
}

async fn known(importer: &Importer, files: &FolderFiles) -> Vec<(PathBuf, bool)> {
    let mut known = files.taken(&importer.path("consume")).await.unwrap();
    known.sort();
    known
}

/// Waits until nothing is left to do for the files of the folder.
async fn has_no_rows(importer: &Importer, files: &FolderFiles) -> bool {
    for _ in 0..500 {
        if known(importer, files).await.is_empty() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

/// Writes the row of a file, as if another server had had it.
async fn remember(importer: &Importer, file: &FolderFile, content: &[u8], state: &str) {
    let path = file.path();
    importer
        .test
        .sql(&format!(
            "INSERT INTO depaper_folder_files (path_key, folder, path, identity, checksum, state) \
         VALUES ('{}', '{}', '{}', '{}', '{}', '{state}')",
            sha256(path.as_os_str().as_bytes()),
            file.folder.display(),
            path.display(),
            file.identity.as_str(),
            sha256(content),
        ))
        .await;
}

/// Waits until no file has a deletion without an end, and returns the states of the
/// rows by the names of their files.
async fn ends(importer: &Importer) -> BTreeMap<String, String> {
    let select = Query::select()
        .columns(["path", "state"].map(Alias::new))
        .from(Alias::new("depaper_folder_files"))
        .take();
    for _ in 0..600 {
        let mut connection = importer.test.database.connection().await.unwrap();
        let rows: Vec<(String, String)> = connection.fetch_all(&select).await.unwrap();
        if rows.iter().all(|(_, state)| state != "imported") {
            let name = |path: &str| path.rsplit('/').next().unwrap().to_owned();
            return rows
                .into_iter()
                .map(|(path, state)| (name(&path), state))
                .collect();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("a deletion has no end")
}

async fn state_of(importer: &Importer, path: &Path) -> Option<String> {
    let select = Query::select()
        .column(Alias::new("state"))
        .from(Alias::new("depaper_folder_files"))
        .and_where(Expr::col(Alias::new("path")).eq(path.to_str().unwrap()))
        .take();
    let mut connection = importer.test.database.connection().await.unwrap();
    let row: Option<(String,)> = connection.fetch_optional(&select).await.unwrap();
    row.map(|(state,)| state)
}

/// The name that Depaper gives a file for the time of its deletion.
fn removal_name(path: &Path) -> PathBuf {
    let file = folder_file(path);
    let name = file.name.to_str().unwrap();
    path.with_file_name(format!(
        ".depaper_0123abcd_{}_{name}",
        file.identity.as_str()
    ))
}

fn touch(path: &Path) {
    let time = fs::metadata(path).unwrap().modified().unwrap() + Duration::from_secs(60);
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

on_every_system! {
    async fn one_of_many_watchers_takes_a_file(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let files = importer.imports().folder_files();
        for round in 0..5 {
            let path = importer.file(&format!("{round}.txt"), b"text");
            let calls = AtomicUsize::new(0);
            let file = folder_file(&path);
            let values = || async {
                calls.fetch_add(1, Ordering::Relaxed);
                Ok(ImportValues::default())
            };
            let offers = (0..10).map(|_| files.offer(&file, values, true, STILL));
            let offers = futures_util::future::join_all(offers).await;
            let mut taken = 0;
            for offered in offers {
                match offered.unwrap() {
                    Offered::Taken(_) => taken += 1,
                    other => assert_eq!(other, Offered::Later),
                }
            }
            assert_eq!(taken, 1);
            assert!(calls.into_inner() > 0);
        }
        assert_eq!(importer.records().await.len(), 5);
        assert_eq!(known(&importer, &files).await.len(), 5);
    }

    async fn a_failed_file_waits_for_another_content_or_a_start(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let files = working.imports.folder_files();
        let path = importer.file("scan.pdf", &NOISE.repeat(50));
        let failed = Offered::Known(Known::Failed);
        let record = end_of(&importer, offer_path(&files, &path, true).await).await;
        assert_eq!((&*record.status, &*record.trigger), ("failure", "folder_consume"));
        assert_eq!(offer_path(&files, &path, false).await, failed);
        for _ in 0..2 {
            touch(&path);
            assert_eq!(offer_path(&files, &path, false).await, failed);
        }
        // Another file with the same bytes.
        fs::remove_file(&path).unwrap();
        importer.file("scan.pdf", &NOISE.repeat(50));
        assert_eq!(offer_path(&files, &path, false).await, failed);
        assert_eq!(importer.records().await.len(), 1);

        let mut other = NOISE.repeat(50);
        other[7] += 1;
        importer.file("scan.pdf", &other);
        end_of(&importer, offer_path(&files, &path, false).await).await;
        end_of(&importer, offer_path(&files, &path, true).await).await;
        assert_eq!(importer.records().await.len(), 3);
        assert_eq!(known(&importer, &files).await, [("scan.pdf".into(), true)]);

        // The watcher has seen that the file was away.
        files.forget(&importer.path("other"), &["scan.pdf".into()]).await.unwrap();
        assert_eq!(offer_path(&files, &path, false).await, failed);
        files.forget(&importer.path("consume"), &["scan.pdf".into()]).await.unwrap();
        assert_eq!(known(&importer, &files).await, []);
        end_of(&importer, offer_path(&files, &path, false).await).await;
        working.stop().await;
    }

    /// A scanner can use one name for all papers.
    async fn a_name_can_come_again_at_any_moment(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let imports = importer.imports();
        let files = imports.folder_files();
        let path = importer.file("scan.txt", b"first");
        let old = folder_file(&path);
        let Offered::Taken(replaced) = offer(&files, &old, true).await else { panic!() };
        // The import has not begun, and the file is another one now.
        importer.file("next.txt", b"second");
        fs::rename(importer.path("consume/next.txt"), &path).unwrap();
        assert_eq!(offer_path(&files, &path, false).await, Offered::Later);
        assert_eq!(known(&importer, &files).await, [("scan.txt".into(), false)]);
        // A file that waits is not forgotten.
        files.forget(&importer.path("consume"), &["scan.txt".into()]).await.unwrap();
        assert_eq!(known(&importer, &files).await.len(), 1);

        let working = importer.start().await;
        let record = importer.end_of(&replaced).await;
        assert_eq!(record.status, "failure");
        assert!(record.message().contains("changed since"), "{record:?}");
        assert_eq!(fs::read(&path).unwrap(), b"second");
        for content in [&b"second"[..], b"third", b"fourth"] {
            importer.file("scan.txt", content);
            let record = end_of(&importer, offer_path(&files, &path, false).await).await;
            assert_eq!(record.status, "success", "{record:?}");
            let document = record.result["document_id"].as_i64().unwrap();
            assert_eq!(importer.original(document).await.1, content);
            assert!(importer.is_tidy().await);
            assert!(is_gone(&path).await);
            assert!(has_no_rows(&importer, &files).await);
        }
        working.stop().await;

        // Somebody has written to the file since the watcher looked.
        importer.file("scan.txt", b"fifth");
        let old = folder_file(&path);
        touch(&path);
        assert_eq!(offer(&files, &old, false).await, Offered::HasChanged);
        // The file goes while its import waits.
        let file = folder_file(&path);
        let taken = offer(&files, &file, false).await;
        fs::remove_file(&path).unwrap();
        let working = importer.start().await;
        assert_eq!(end_of(&importer, taken).await.status, "failure");
        assert_eq!(known(&importer, &files).await, []);
        assert_eq!(offer(&files, &file, false).await, Offered::HasChanged);
        assert_eq!(importer.records().await.len(), 5);
        assert_eq!(importer.document_ids().await.len(), 3);
        working.stop().await;
    }

    async fn a_file_that_stops_the_server_is_not_tried_for_ever(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let started = importer.path("started");
        let slow = format!("echo >> '{}'; sleep 60", started.display());
        let good = importer.programs.clone();
        importer.before_programs(&slow);
        let path = importer.file("a.txt", b"text");
        let files = importer.imports().folder_files();
        assert!(matches!(offer_path(&files, &path, true).await, Offered::Taken(_)));
        for attempt in 1..=3 {
            let working = importer.start().await;
            while fs::read(&started).map_or(0, |lines| lines.len()) < attempt {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            // A watcher that starts now waits for the import.
            assert_eq!(offer_path(&files, &path, true).await, Offered::Later);
            working.stop().await;
        }
        importer.programs = good;
        let working = importer.start().await;
        let interrupted = Offered::Known(Known::Interrupted);
        assert_eq!(offer_path(&files, &path, true).await, interrupted);
        touch(&path);
        assert_eq!(offer_path(&files, &path, true).await, interrupted);
        let records = importer.records().await;
        assert_eq!(records.len(), 3);
        assert!(records.iter().all(|(_, record)| record.status == "failure"), "{records:?}");
        assert_eq!(fs::read(&path).unwrap(), b"text");

        // Somebody has put it there again while no server ran. The old file is not
        // deleted, because the disk could give its number to the new one. Then Depaper
        // takes the two for one file with a new time.
        fs::rename(&path, importer.path("taken out")).unwrap();
        importer.file("a.txt", b"text");
        touch(&path);
        let record = end_of(&importer, offer_path(&files, &path, true).await).await;
        assert_eq!(record.status, "success");
        working.stop().await;
    }

    /// The server was killed four times while it read the file. The file is not the reason.
    async fn a_file_that_nobody_has_read_is_tried_again(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        // Recover the interrupted task without letting a new worker read the file.
        importer.at_once = 0;
        let path = importer.file("a.txt", b"text");
        let files = importer.imports().folder_files();
        let offered = offer_path(&files, &path, true).await;
        for _ in 0..4 {
            importer.test.sql("UPDATE depaper_tasks SET status = 'started', \
                started_at = created_at, claimed_by = 'gone'").await;
            let working = importer.start().await;
            let start = Instant::now();
            while importer.records().await[0].1.status == "started" {
                assert!(start.elapsed() < Duration::from_secs(30));
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            working.stop().await;
            let records = importer.records().await;
            assert_eq!((records.len(), records[0].1.attempt), (1, 1), "{records:?}");
            assert_eq!(records[0].1.status, "pending");
        }
        importer.at_once = 1;
        let working = importer.start().await;
        assert_eq!(end_of(&importer, offered).await.status, "success");
        assert_eq!(importer.records().await.len(), 1);
        assert_eq!(importer.document_ids().await.len(), 1);
        assert!(is_gone(&path).await);
        working.stop().await;
    }

    /// The first attempt has read the file, and the server was killed while the second one
    /// did it again.
    async fn each_attempt_reads_its_file_anew(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let started = importer.path("started");
        let slow = format!("echo > '{}'; sleep 60", started.display());
        let good = importer.programs.clone();
        importer.before_programs(&slow);
        let path = importer.file("a.txt", b"text");
        let files = importer.imports().folder_files();
        assert!(matches!(offer_path(&files, &path, true).await, Offered::Taken(_)));
        let working = importer.start().await;
        while !started.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        working.stop().await;
        importer.programs = good;

        // This attempt ends after its begin and before it reads the file.
        let consume = OwnFolder { path: importer.path("consume"), is_closed: false };
        importer.settings.apart = Arc::new(Apart::new(vec![consume]));
        let working = importer.start().await;
        let second = importer.records().await[1].0.clone();
        assert_eq!(importer.end_of(&second).await.status, "failure");
        working.stop().await;
        importer.settings.apart = Arc::default();
        // Now it looks like one of a server that was killed at this moment.
        importer.test.sql("UPDATE depaper_tasks SET status = 'started', claimed_by = 'gone', \
            finished_at = NULL, private_input = (SELECT private_input FROM (SELECT * FROM \
            depaper_tasks) AS old WHERE attempt = 1) WHERE attempt = 2").await;
        importer.test.sql("UPDATE depaper_folder_files SET state = 'waiting'").await;

        let working = importer.start().await;
        assert_eq!(importer.end_of(&second).await.status, "success");
        assert_eq!(importer.records().await.len(), 2);
        assert_eq!(importer.document_ids().await.len(), 1);
        working.stop().await;
    }

    /// Without the right to delete the file, only one document comes from it.
    async fn a_file_that_stays_is_not_imported_again(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let files = working.imports.folder_files();
        let path = importer.file("a.txt", b"text");
        assert_eq!(end_of(&importer, offer_path(&files, &path, true).await).await.status, "success");
        assert!(is_gone(&path).await && has_no_rows(&importer, &files).await);
        // As the row is when the deletion was refused. Root may delete always.
        let old = folder_file(&importer.file("a.txt", b"text"));
        remember(&importer, &old, b"text", "stored").await;
        let stored = Offered::Known(Known::Stored);
        assert_eq!(offer_path(&files, &path, true).await, stored);
        assert_eq!(offer_path(&files, &path, false).await, stored);
        touch(&path);
        assert_eq!(offer_path(&files, &path, true).await, stored);
        importer.file("a.txt", b"other");
        assert_eq!(end_of(&importer, offer_path(&files, &path, false).await).await.status, "success");
        working.stop().await;
    }

    /// A server stops between the import and the deletion. The next one does the
    /// rest, and meanwhile the names are free for new files.
    async fn the_next_server_deletes_what_is_imported(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let system = Actor::system();
        let working = importer.start().await;
        for content in [&b"one"[..], b"two", b"three"] {
            let task = working.upload(&system, "a.txt", content, ImportValues::default()).await;
            assert_eq!(importer.end_of(&task.unwrap()).await.status, "success");
        }
        working.stop().await;
        let originals = importer.files("media/documents/originals");

        let imported = importer.file("imported.txt", b"one");
        let scan = importer.file("scan.txt", b"two");
        let gone = importer.file("gone.txt", b"three");
        // Its document is not there any more.
        let removed = importer.file("removed.txt", b"four");
        for (path, content) in
            [(&imported, &b"one"[..]), (&scan, b"two"), (&gone, b"three"), (&removed, b"four")]
        {
            remember(&importer, &folder_file(path), content, "imported").await;
        }
        // The folder leads into the archive, and no check has seen it.
        let own = importer.path("media/documents/originals").join(&originals[0]);
        let content = fs::read(&own).unwrap();
        remember(&importer, &folder_file(&own), &content, "imported").await;
        fs::remove_file(&gone).unwrap();
        // The scanner uses its only name again.
        importer.file("next.part", b"next");
        fs::rename(importer.path("consume/next.part"), &scan).unwrap();

        let working = importer.start().await;
        let files = working.imports.folder_files();
        assert_eq!(offer_path(&files, &imported, true).await, Offered::Later);
        assert_eq!(offer_path(&files, &imported, false).await, Offered::Later);
        // No watcher forgets it before its end.
        files.forget(&importer.path("consume"), &["imported.txt".into()]).await.unwrap();
        assert_eq!(state_of(&importer, &imported).await.unwrap(), "imported");
        let record = end_of(&importer, offer_path(&files, &scan, true).await).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert!(is_gone(&scan).await);
        // The worker comes for the first file with this name, and finds this one.
        importer.file("scan.txt", &NOISE.repeat(50));
        let record = end_of(&importer, offer_path(&files, &scan, false).await).await;
        assert_eq!(record.status, "failure", "{record:?}");

        let mut states = Vec::new();
        for _ in 0..600 {
            states.clear();
            for path in [&imported, &gone, &scan, &removed, &own] {
                states.push(state_of(&importer, path).await);
            }
            if !states.contains(&Some("imported".into())) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let states: Vec<_> = states.iter().map(Option::as_deref).collect();
        assert_eq!(states, [None, None, Some("failed"), Some("kept"), Some("kept")]);
        assert!(!imported.exists());
        assert_eq!(fs::read(&scan).unwrap(), NOISE.repeat(50));
        assert_eq!(fs::read(&removed).unwrap(), b"four");
        assert_eq!(fs::read(&own).unwrap(), content);
        // The file does not come back as a new document.
        for is_first in [false, true] {
            let offered = offer_path(&files, &removed, is_first).await;
            assert_eq!(offered, Offered::Known(Known::Kept));
        }
        assert_eq!(importer.document_ids().await.len(), 4);
        working.stop().await;
    }

    /// Each paper has the same name, and the scanner does not wait for the deletion.
    async fn a_scanner_can_use_one_name_for_ever(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let files = working.imports.folder_files();
        let path = importer.path("consume/scan.txt");
        for index in 0..30 {
            let content = format!("paper {index}");
            importer.file("scan.part", content.as_bytes());
            fs::rename(importer.path("consume/scan.part"), &path).unwrap();
            // The import has ended, and perhaps the last paper was still there.
            let record = end_of(&importer, offer_path(&files, &path, false).await).await;
            assert_eq!(record.status, "success", "{index}: {record:?}");
        }
        assert!(is_gone(&path).await && has_no_rows(&importer, &files).await);
        assert_eq!(importer.files("consume"), Vec::<String>::new());
        let documents = importer.document_ids().await;
        assert_eq!(documents.len(), 30);
        let mut contents = Vec::new();
        for id in documents {
            contents.push(String::from_utf8(importer.original(id).await.1).unwrap());
        }
        contents.sort();
        let mut expected: Vec<_> = (0..30).map(|index| format!("paper {index}")).collect();
        expected.sort();
        assert_eq!(contents, expected);
        working.stop().await;
    }

    /// The settings lead to the originals, and no other check has seen it.
    async fn a_file_of_the_archive_is_no_new_document(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let originals = importer.path("media/documents/originals");
        let link = importer.path("link");
        std::os::unix::fs::symlink(&originals, &link).unwrap();
        let working = importer.start().await;
        let files = working.imports.folder_files();
        let path = importer.file("a.txt", b"text");
        let record = end_of(&importer, offer_path(&files, &path, true).await).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert!(is_gone(&path).await);
        working.stop().await;
        let before = importer.files("media/documents/originals");
        let first = importer.document_ids().await[0];

        for deletes_duplicates in [true, false] {
            importer.settings.deletes_duplicates = deletes_duplicates;
            let working = importer.start().await;
            let files = working.imports.folder_files();
            for folder in [&originals, &link] {
                let own = folder.join(&before[0]);
                let record = end_of(&importer, offer_path(&files, &own, true).await).await;
                assert_eq!(record.status, "failure", "{record:?}");
                assert!(record.message().contains("a file of the archive itself"), "{record:?}");
                assert!(record.stays_in_its_folder(), "{record:?}");
                assert_eq!(state_of(&importer, &own).await.as_deref(), Some("failed"));
            }
            assert!(importer.is_tidy().await);
            assert_eq!(importer.files("media/documents/originals"), before);
            assert_eq!(importer.document_ids().await, [first]);
            assert_eq!(importer.original(first).await.1, b"text");

            // A copy of it in another folder is a file like every other one.
            let copy = importer.file("copy.txt", b"text");
            let record = end_of(&importer, offer_path(&files, &copy, true).await).await;
            let expected = if deletes_duplicates { "failure" } else { "success" };
            assert_eq!(record.status, expected, "{record:?}");
            assert!(is_gone(&copy).await);
            working.stop().await;
        }
    }

    /// A template makes a folder without a marker, and the settings lead to it. The file
    /// has a second name there, and the database still has the first one.
    async fn a_file_on_its_way_is_a_file_of_the_archive(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.deletes_duplicates = true;
        let originals = importer.path("media/documents/originals");
        fs::create_dir_all(originals.join("2024")).unwrap();
        let mut ways = Vec::new();
        for (way, has_both) in [("moves", true), ("moves", false), ("stays", true)] {
            let working = importer.start().await;
            let content = format!("{way} {has_both}").into_bytes();
            let values = ImportValues::default();
            let task = working.upload(&Actor::system(), "a.txt", &content, values).await;
            assert_eq!(importer.end_of(&task.unwrap()).await.status, "success");
            working.stop().await;
            let ids = importer.document_ids().await;
            let id = *ids.iter().max().unwrap();
            let from = importer.original(id).await.0;
            let to = format!("2024/{id}.txt");
            let (old, new) = (originals.join(&from), originals.join(&to));
            match has_both {
                true => fs::hard_link(&old, &new).unwrap(),
                false => fs::rename(&old, &new).unwrap(),
            }
            let identity = folder_file(&new).identity;
            let text = match way {
                "moves" => serde_json::json!({ "files": [{
                    "version": id, "part": "original", "from": from, "to": to,
                    "identity": identity.as_str(), "checksum": sha256(&content),
                }] }),
                _ => serde_json::json!([{ "version": id, "part": "original", "path": to }]),
            };
            let column = if way == "moves" { "note" } else { "old_names" };
            // No server has looked at the names of the new document yet.
            importer.test.sql("DELETE FROM depaper_unfinished_moves WHERE mark IS NOT NULL").await;
            importer
                .test
                .sql(&format!(
                    "INSERT INTO depaper_unfinished_moves (document_id, waits, {column}) \
                     VALUES ({id}, false, '{text}')"
                ))
                .await;
            ways.push((new, content, has_both));
        }

        let ids = importer.document_ids().await;
        let working = importer.start().await;
        let files = working.imports.folder_files();
        for (path, content, _) in &ways {
            let record = end_of(&importer, offer_path(&files, path, true).await).await;
            assert!(record.message().contains("a file of the archive itself"), "{record:?}");
            assert_eq!(fs::read(path).unwrap(), *content);
            // A copy of it is a duplicate, wherever the file of the archive is now.
            let copy = importer.file("copy.txt", content);
            let record = end_of(&importer, offer_path(&files, &copy, true).await).await;
            assert_eq!(record.status, "failure", "{record:?}");
            assert!(record.message().contains("has this file already"), "{record:?}");
            assert_eq!(importer.document_ids().await, ids);
        }
        working.stop().await;

        // Another server has imported them, and now their deletion is the next step.
        importer.test.sql("DELETE FROM depaper_folder_files").await;
        ways.retain(|(.., has_both)| *has_both);
        for (path, content, _) in &ways {
            remember(&importer, &folder_file(path), content, "imported").await;
        }
        let working = importer.start().await;
        assert!(ends(&importer).await.values().all(|state| state == "kept"));
        assert!(ways.iter().all(|(path, ..)| path.exists()));
        working.stop().await;
    }

    /// A kill in the middle of a deletion leaves a name of Depaper. The row says what
    /// has to happen to the file, also when the scanner has used the old name again.
    async fn the_next_server_ends_each_deletion(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        for content in [&b"one"[..], b"two", b"three"] {
            let values = ImportValues::default();
            let task = working.upload(&Actor::system(), "a.txt", content, values).await;
            assert_eq!(importer.end_of(&task.unwrap()).await.status, "success");
        }
        working.stop().await;
        let before = importer.document_ids().await;
        let files = importer.imports().folder_files();
        let begin = async |name: &str, content: &[u8], state| {
            let path = importer.file(name, content);
            remember(&importer, &folder_file(&path), content, state).await;
            let own = removal_name(&path);
            fs::rename(&path, &own).unwrap();
            own
        };
        // The number of the file is another one, as on some file systems.
        let renumber = |own: &Path| {
            fs::copy(own, importer.path("consume/copy.part")).unwrap();
            fs::rename(importer.path("consume/copy.part"), own).unwrap();
        };
        begin("simple.txt", b"one", "imported").await;
        renumber(&begin("number.txt", b"two", "imported").await);
        // Another paper came between the look and the new name.
        let other = begin("other.txt", b"three", "imported").await;
        fs::write(&other, "OTHER").unwrap();
        // Somebody has deleted its document for good.
        begin("deleted.txt", b"four", "imported").await;
        // The scanner uses its only name again.
        begin("scan.txt", b"one", "imported").await;
        begin("scan-deleted.txt", b"five", "imported").await;
        let mut offers = Vec::new();
        for name in ["scan.txt", "scan-deleted.txt"] {
            let path = importer.file(name, format!("next {name}").as_bytes());
            offers.push(offer_path(&files, &path, true).await);
        }

        let working = importer.start().await;
        for offered in offers {
            assert_eq!(end_of(&importer, offered).await.status, "success");
        }
        let states = ends(&importer).await;
        let kept: Vec<_> = states.iter().map(|(name, state)| (&**name, &**state)).collect();
        let invented = "scan-deleted-depaper-0123abcd.txt";
        assert_eq!(kept, [("deleted.txt", "kept"), (invented, "kept")]);
        assert_eq!(importer.files("consume"), ["deleted.txt", "other.txt", invented]);
        let read = |name: &str| fs::read(importer.path("consume").join(name)).unwrap();
        assert_eq!((read("other.txt"), read("deleted.txt")), (b"OTHER".into(), b"four".into()));
        assert_eq!(read(invented), b"five");
        // Nothing comes back as a new document.
        for name in ["deleted.txt", invented] {
            for is_first in [false, true] {
                let path = importer.path("consume").join(name);
                let offered = offer_path(&files, &path, is_first).await;
                assert_eq!(offered, Offered::Known(Known::Kept));
            }
        }
        assert_eq!(importer.document_ids().await.len(), before.len() + 2);
        working.stop().await;
    }

    /// A server stops between the new name in the row and the one of the file.
    async fn a_row_leads_to_its_file_before_the_file_has_the_name(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let folder = importer.path("consume");
        for (content, state) in [(&b"text"[..], None), (b"gone", Some("kept"))] {
            let working = importer.start().await;
            if state.is_none() {
                let values = ImportValues::default();
                let task = working.upload(&Actor::system(), "a.txt", content, values).await;
                assert_eq!(importer.end_of(&task.unwrap()).await.status, "success");
            }
            working.stop().await;
            let path = importer.file("scan.txt", content);
            let own = removal_name(&path);
            let next = folder.join("scan-depaper-0123abcd.txt");
            let mut file = folder_file(&path);
            file.name = next.file_name().unwrap().into();
            file.identity = file.identity.only_size();
            remember(&importer, &file, content, "imported").await;
            fs::rename(&path, &own).unwrap();
            importer.file("scan.txt", b"of somebody");

            let files = importer.imports().folder_files();
            let name = Path::new(own.file_name().unwrap());
            for is_abandoned in [false, true] {
                let found = files.finish(&folder, name, is_abandoned).await.unwrap();
                assert_eq!(found.unwrap(), Leftover::Expected);
            }
            let working = importer.start().await;
            let ends = ends(&importer).await;
            let name = "scan-depaper-0123abcd.txt".to_owned();
            assert_eq!(ends.get(&name).map(String::as_str), state);
            assert!(!own.exists() && next.exists() == state.is_some());
            if state.is_some() {
                let offered = offer_path(&files, &next, true).await;
                assert_eq!(offered, Offered::Known(Known::Kept));
            }
            assert_eq!(fs::read(&path).unwrap(), b"of somebody");
            working.stop().await;
        }
    }

    /// The imported files have to stay, and new papers have their names.
    async fn the_row_gets_a_new_name_before_the_file(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let values = ImportValues::default();
        let task = working.upload(&Actor::system(), "a.txt", b"text", values).await;
        assert_eq!(importer.end_of(&task.unwrap()).await.status, "success");
        working.stop().await;
        let consume = importer.path("consume");
        let hide = async |name: &str, content: &[u8]| {
            let path = importer.file(name, content);
            remember(&importer, &folder_file(&path), content, "imported").await;
            let own = removal_name(&path);
            fs::rename(&path, &own).unwrap();
            importer.file(name, b"the next paper");
            own
        };
        // No document has this content, and nobody can give the file its new name yet.
        let blocked = hide("blocked.txt", b"gone").await;
        let blocked_name = consume.join("blocked-depaper-0123abcd.txt");
        fs::create_dir(&blocked_name).unwrap();
        // The disk with the only copy is away.
        let away = hide("away.txt", b"text").await;
        let away_name = consume.join("away-depaper-0123abcd.txt");
        let stored = importer.path("media/documents/originals/0000001.txt");
        fs::rename(&stored, importer.path("stored.txt")).unwrap();

        let working = importer.start().await;
        for name in [&blocked_name, &away_name] {
            let start = Instant::now();
            while state_of(&importer, name).await.is_none() {
                assert!(start.elapsed() < Duration::from_secs(60), "{name:?}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            assert_eq!(state_of(&importer, name).await.as_deref(), Some("imported"));
        }
        assert!(blocked.exists());
        fs::remove_dir(&blocked_name).unwrap();
        fs::rename(importer.path("stored.txt"), &stored).unwrap();

        let ends = ends(&importer).await;
        let kept = ("blocked-depaper-0123abcd.txt".to_owned(), "kept".to_owned());
        assert_eq!(ends, BTreeMap::from([kept]));
        assert!(!blocked.exists() && !away.exists() && !away_name.exists());
        assert_eq!(fs::read(&blocked_name).unwrap(), b"gone");
        for name in ["blocked.txt", "away.txt"] {
            assert_eq!(fs::read(consume.join(name)).unwrap(), b"the next paper");
        }
        working.stop().await;
    }

    /// A server was killed when the file had only a name of Depaper. The next server
    /// knows the old name, and then a new paper gets this one.
    async fn a_deleted_document_does_not_come_back(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let path = importer.file("scan.txt", b"gone for good");
        remember(&importer, &folder_file(&path), b"gone for good", "imported").await;
        fs::rename(&path, removal_name(&path)).unwrap();

        let working = importer.start().await;
        // The first look at the rows is over.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let files = importer.imports().folder_files();
        let path = importer.file("scan.txt", b"the next paper");
        let offered = offer_path(&files, &path, true).await;
        assert_eq!(end_of(&importer, offered).await.status, "success");
        let ends = ends(&importer).await;
        let invented = "scan-depaper-0123abcd.txt";
        assert_eq!(ends, BTreeMap::from([(invented.to_owned(), "kept".to_owned())]));
        assert_eq!(importer.files("consume"), [invented]);
        let path = importer.path("consume").join(invented);
        assert_eq!(offer_path(&files, &path, true).await, Offered::Known(Known::Kept));
        assert_eq!(importer.document_ids().await.len(), 1);
        working.stop().await;
    }

    /// It can be the place of a share that is away. The file is on the share, and it
    /// would come back as a new document.
    async fn an_empty_folder_does_not_say_that_a_file_is_gone(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let values = ImportValues::default();
        let task = working.upload(&Actor::system(), "a.txt", b"text", values).await;
        assert_eq!(importer.end_of(&task.unwrap()).await.status, "success");
        working.stop().await;
        let consume = importer.path("consume");
        for name in ["share", "beside"] {
            fs::create_dir(consume.join(name)).unwrap();
        }
        let [away, beside] = ["share/away.txt", "beside/scan.txt"].map(|name| importer.file(name, b"text"));
        for path in [&away, &beside] {
            remember(&importer, &folder_file(path), b"text", "imported").await;
        }
        fs::remove_file(&away).unwrap();

        let working = importer.start().await;
        let start = Instant::now();
        while beside.exists() {
            assert!(start.elapsed() < Duration::from_secs(60));
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        // The server looks at both of them at the same moment.
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_eq!(state_of(&importer, &away).await.as_deref(), Some("imported"));
        importer.file("share/other.txt", b"other");
        assert!(ends(&importer).await.is_empty());
        working.stop().await;
    }

    /// Everybody who may write to the folder can give a file such a name. Nobody finds
    /// out in this way what the archive has.
    async fn a_name_of_depaper_without_a_row_goes(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let files = working.imports.folder_files();
        let folder = importer.path("consume");
        let path = importer.file("a.txt", b"text");
        assert_eq!(end_of(&importer, offer_path(&files, &path, true).await).await.status, "success");
        assert!(is_gone(&path).await);
        let finish = async |own: &Path, is_abandoned| {
            let (folder, name) = (own.parent().unwrap(), own.file_name().unwrap());
            files.finish(folder, name.as_ref(), is_abandoned).await.unwrap().unwrap()
        };
        for (name, content) in [("copy.txt", &b"text"[..]), ("other.txt", b"other")] {
            let path = importer.file(name, content);
            let own = removal_name(&path);
            fs::rename(&path, &own).unwrap();
            assert_eq!(finish(&own, false).await, Leftover::Waits);
            assert!(own.exists());
            assert_eq!(finish(&own, true).await, Leftover::Back(name.into()));
            assert_eq!(fs::read(&path).unwrap(), content);
            fs::remove_file(&path).unwrap();
        }
        // A kill between the two names of a file. Only the one of Depaper goes.
        let other = importer.file("other.txt", b"other");
        for is_abandoned in [false, true] {
            let own = removal_name(&other);
            fs::hard_link(&other, &own).unwrap();
            assert_eq!(finish(&own, is_abandoned).await, Leftover::Gone);
            assert_eq!(importer.files("consume"), ["other.txt"]);
        }
        // The same name in another folder has a row, and this one does not.
        fs::create_dir(folder.join("sub")).unwrap();
        let below = importer.file("sub/other.txt", b"other");
        remember(&importer, &folder_file(&other), b"other", "imported").await;
        let own = removal_name(&other);
        let below_own = folder.join("sub").join(own.file_name().unwrap());
        fs::rename(&below, &below_own).unwrap();
        assert_eq!(finish(&below_own, true).await, Leftover::Back("other.txt".into()));
        assert!(files.finish(&folder, "missing".as_ref(), true).await.unwrap().is_err());
        working.stop().await;
    }

    /// Linux takes any bytes as a name, and an old scanner writes some of them.
    async fn a_name_does_not_need_to_be_unicode(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let files = working.imports.folder_files();
        let name = OsStr::from_bytes(b"M\xfcller.txt");
        let path = importer.path("consume").join(name);
        // Not each file system of a developer takes it.
        if fs::write(&path, NOISE.repeat(50)).is_err() {
            return;
        }
        let record = end_of(&importer, offer_path(&files, &path, true).await).await;
        assert_eq!(record.status, "failure");
        assert_eq!(known(&importer, &files).await, [(name.into(), true)]);
        assert_eq!(offer_path(&files, &path, false).await, Offered::Known(Known::Failed));
        fs::write(&path, "text").unwrap();
        let record = end_of(&importer, offer_path(&files, &path, false).await).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert!(is_gone(&path).await && has_no_rows(&importer, &files).await);
        let document = importer.document_ids().await[0];
        let document = importer.document(&Actor::system(), document).await;
        assert_eq!(document.title, "M\u{fffd}ller");
        working.stop().await;
    }
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let sum = Sha256::digest(bytes);
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}
