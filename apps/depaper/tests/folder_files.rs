//! What Depaper remembers about the files of the consumption folder. Here the
//! test is the watcher, so it can offer a file at any moment.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::TestDatabase;
use depaper_core::{Actor, FolderFile, FolderFiles, ImportValues, Known, Offered};
use importer::{Importer, Record, folder_file};

/// Bytes that have no known type.
const NOISE: [u8; 6] = [0x81, 0x9e, 0x03, 0xf5, 0x00, 0xc4];

async fn offer(files: &FolderFiles, file: &FolderFile, is_first: bool) -> Offered {
    let values = || async { Ok(ImportValues::default()) };
    files.offer(file, values, is_first).await.unwrap()
}

async fn offer_path(files: &FolderFiles, path: &Path, is_first: bool) -> Offered {
    offer(files, &folder_file(path), is_first).await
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
            let offers = (0..10).map(|_| files.offer(&file, values, true));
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
            assert!(!path.exists());
            assert_eq!(known(&importer, &files).await, []);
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
        let good = importer.programs.file.clone();
        importer.programs.file = importer.program("slow", &slow);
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
        importer.programs.file = good;
        let working = importer.start().await;
        let interrupted = Offered::Known(Known::Interrupted);
        assert_eq!(offer_path(&files, &path, true).await, interrupted);
        touch(&path);
        assert_eq!(offer_path(&files, &path, true).await, interrupted);
        let records = importer.records().await;
        assert_eq!(records.len(), 3);
        assert!(records.iter().all(|(_, record)| record.status == "failure"), "{records:?}");
        assert_eq!(fs::read(&path).unwrap(), b"text");

        // Somebody has put it there again while no server ran.
        fs::remove_file(&path).unwrap();
        importer.file("other", b"");
        importer.file("a.txt", b"text");
        touch(&path);
        let record = end_of(&importer, offer_path(&files, &path, true).await).await;
        assert_eq!(record.status, "success");
        working.stop().await;
    }

    /// Without the right to delete the file, only one document comes from it.
    async fn a_file_that_stays_is_not_imported_again(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let working = importer.start().await;
        let files = working.imports.folder_files();
        let path = importer.file("a.txt", b"text");
        assert_eq!(end_of(&importer, offer_path(&files, &path, true).await).await.status, "success");
        assert!(importer.is_tidy().await);
        // As the row is when the deletion was refused. Root may delete always.
        let old = folder_file(&importer.file("a.txt", b"text"));
        importer.test.sql(&format!(
            "INSERT INTO depaper_folder_files (path_key, path, identity, checksum, state) VALUES \
             ('{}', '{}', '{}', '{}', 'stored')",
            sha256(path.to_str().unwrap().as_bytes()),
            path.display(),
            old.identity.as_str(),
            sha256(b"text"),
        )).await;
        let stored = Offered::Known(Known::Stored);
        assert_eq!(offer_path(&files, &path, true).await, stored);
        assert_eq!(offer_path(&files, &path, false).await, stored);
        touch(&path);
        assert_eq!(offer_path(&files, &path, true).await, stored);
        importer.file("a.txt", b"other");
        assert_eq!(end_of(&importer, offer_path(&files, &path, false).await).await.status, "success");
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
        assert!(importer.is_tidy().await);
        assert!(!path.exists());
        assert_eq!(known(&importer, &files).await, []);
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
