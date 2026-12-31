//! The files of an export. The last complete one stays until the next one is complete, and
//! nothing that is missing goes unnoticed.
//!
//! `apps/depaper/tests/exports.rs` has the records and the command.

mod common;
#[path = "common/files.rs"]
mod files;
#[path = "common/log.rs"]
mod log;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::{Duration, Instant, SystemTime};

use common::{NewDocument, NewFile, Test, TestDatabase, random_password};
use depaper_core::{
    Actor, Archive, Document, DocumentInput, Error, Export, ExportChoices, Exported, SharingInput,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Database, System};
use depaper_storage::{Folder, StoredFile};
use files::Files;
use log::Log;
use serde_json::{Value, json};
use tempfile::TempDir;

struct Backup {
    test: Test,
    files: Files,
    target: TempDir,
}

/// What happens in the archive while an export copies files. It runs after the first one.
type Meanwhile = Box<dyn FnOnce(Database, Files) -> Pin<Box<dyn Future<Output = ()>>> + Send>;

fn names(folder: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(place) = open.pop() {
        for entry in fs::read_dir(place).unwrap() {
            let entry = entry.unwrap();
            match entry.file_type().unwrap().is_dir() {
                true => open.push(entry.path()),
                false => names.push(
                    entry
                        .path()
                        .strip_prefix(folder)
                        .unwrap()
                        .display()
                        .to_string(),
                ),
            }
        }
    }
    names.sort();
    names
}

impl Backup {
    async fn new(database: TestDatabase) -> Self {
        let mut test = Test::new(database).await;
        test.archive = test.archive.with_secret_key(&random_password());
        Self {
            test,
            files: Files::new(),
            target: tempfile::tempdir().unwrap(),
        }
    }

    async fn on_sqlite() -> Self {
        Self::new(TestDatabase::create(System::Sqlite).await).await
    }

    async fn document(&self, title: &str, original: &str) -> i64 {
        let document = NewDocument::titled(title).insert(&self.test.database).await;
        self.files
            .give(&self.test.database, document, original)
            .await;
        document
    }

    fn path(&self, name: &str) -> PathBuf {
        self.target.path().join(name)
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }

    fn json(&self, name: &str) -> Value {
        serde_json::from_str(&self.read(name)).unwrap()
    }

    /// Without the list of the files, which every export has.
    fn names(&self) -> Vec<String> {
        let mut names = names(self.target.path());
        names.retain(|name| name != LIST);
        names
    }

    /// Every file that the list names, and whether it has the checksum there.
    fn listed(&self) -> BTreeMap<String, bool> {
        let list = self.read(LIST);
        let lines = list.lines().map(|line| {
            let (sha256, name) = line.split_once("  ").unwrap();
            let there = fs::read(self.path(name)).is_ok_and(|content| sum(&content) == sha256);
            (name.to_owned(), there)
        });
        lines.collect()
    }

    fn records(&self, model: &str) -> Vec<Value> {
        let manifest = self.json("manifest.json");
        let records = manifest.as_array().unwrap().iter();
        records
            .filter(|record| record["model"] == model)
            .cloned()
            .collect()
    }

    fn export(&self, choices: ExportChoices) -> Export {
        Export {
            database: self.test.settings().clone(),
            media: self.files.media.clone(),
            target: self.target.path().into(),
            choices,
            version: "9.8.7",
        }
    }

    async fn run(&self, choices: ExportChoices) -> Result<Exported, Error> {
        let prepared = self.test.archive.export(self.export(choices), &|_, _| ());
        prepared.await?.publish().await
    }

    async fn run_well(&self, choices: ExportChoices) -> Exported {
        let exported = self.run(choices).await.unwrap();
        assert_eq!(
            (exported.missing, exported.problems),
            (0, 0),
            "{exported:?}"
        );
        exported
    }

    /// Runs an export, and lets something else happen after the first file. Another thread does
    /// it, with connections of its own.
    async fn run_while(&self, meanwhile: Meanwhile) -> Exported {
        let meanwhile = RefCell::new(Some(meanwhile));
        let (settings, media) = (
            self.test.settings().clone(),
            self.files.root().join("media"),
        );
        let show = |_, _| {
            let Some(meanwhile) = meanwhile.borrow_mut().take() else {
                return;
            };
            let (settings, media) = (settings.clone(), media.clone());
            let other = move || {
                let runtime = tokio::runtime::Builder::new_current_thread();
                let runtime = { runtime }.enable_all().build().unwrap();
                runtime.block_on(async {
                    let database = Database::connect(&settings).await.unwrap();
                    meanwhile(database, Files::with_media(&media)).await;
                });
            };
            std::thread::spawn(other).join().unwrap();
        };
        let export = self.export(ExportChoices::default());
        let prepared = self.test.archive.export(export, &show).await.unwrap();
        prepared.publish().await.unwrap()
    }
}

const LIST: &str = "depaper-files.sha256";

fn sum(content: &[u8]) -> String {
    let content = StoredFile::copy_from(&mut &*content, &mut std::io::sink());
    content.unwrap().sha256
}

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// Changes a file, and leaves its time as it was.
fn damage(path: &Path, content: &str) {
    let modified = fs::metadata(path).unwrap().modified().unwrap();
    fs::write(path, content).unwrap();
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
}

fn delete() -> ExportChoices {
    ExportChoices {
        delete: true,
        ..Default::default()
    }
}

on_every_system! {
    async fn an_export_has_all_files_and_the_next_one_copies_none(database: TestDatabase) {
        let backup = Backup::new(database).await;
        let first = backup.document("Rent", "2024/Rent.pdf").await;
        let second = backup.document("rent", "2024/rent-2.pdf").await;
        let deleted = backup.document("Old", "Old.pdf").await;
        let version = NewFile::default().insert_version(&backup.test.database, first).await;
        backup.files.give(&backup.test.database, version, "2024/Rent_v1.pdf").await;
        backup.test.archive.move_to_trash(&backup.test.system, deleted).await.unwrap();

        let exported = backup.run_well(ExportChoices::default()).await;
        assert_eq!((exported.documents, exported.copied, exported.unchanged), (3, 12, 0));
        let mut expected = vec!["manifest.json".to_owned(), "metadata.json".into()];
        // Two names that differ only in their case are one file on some disks.
        let stems = [
            (first, "2024-03-31 Rent"),
            (second, "2024-03-31 rent_01"),
            (deleted, "2024-03-31 Old"),
            (version, "2024-03-31 Rent_02"),
        ];
        for (id, stem) in stems {
            for (folder, ending) in [
                (Folder::Originals, ".pdf"),
                (Folder::ArchiveFiles, "-archive.pdf"),
                (Folder::Thumbnails, "-thumbnail.webp"),
            ] {
                let name = format!("{stem}{ending}");
                assert_eq!(backup.read(&name), format!("{folder:?} of {id}"));
                expected.push(name);
            }
        }
        expected.sort();
        assert_eq!(backup.names(), expected);

        // Nobody else on this computer can read the export, and the times stay.
        for name in backup.names() {
            assert_eq!(fs::metadata(backup.path(&name)).unwrap().mode() & 0o777, 0o600, "{name}");
        }
        let time = |path: PathBuf| fs::metadata(path).unwrap().modified().unwrap();
        let original = backup.files.path(Folder::Originals, "2024/Rent.pdf");
        assert_eq!(time(backup.path("2024-03-31 Rent.pdf")), time(original));

        let records = backup.records("documents.document");
        let ids: Vec<_> = records.iter().map(|record| record["pk"].as_i64().unwrap()).collect();
        assert_eq!(ids, [first, second, deleted, version]);
        assert_eq!(records[0]["__exported_file_name__"], "2024-03-31 Rent.pdf");
        assert_eq!(records[0]["__exported_thumbnail_name__"], "2024-03-31 Rent-thumbnail.webp");
        assert_eq!(records[0]["__exported_archive_name__"], "2024-03-31 Rent-archive.pdf");
        assert_eq!(records[0]["fields"]["filename"], "2024/Rent.pdf");
        assert_eq!(records[0]["fields"]["deleted_at"], Value::Null);
        assert_ne!(records[2]["fields"]["deleted_at"], Value::Null);
        assert_eq!(records[3]["fields"]["root_document"], first);
        assert_eq!(records[3]["fields"]["version_index"], 1);
        assert_eq!(backup.json("metadata.json"), json!({
            "version": "9.8.7",
            "depaper": {
                "files_sha256": sum(backup.read(LIST).as_bytes()),
                "format": 1,
                "split_manifest": false,
                "data_only": false,
                "no_archive": false,
                "no_thumbnail": false,
                "damaged": [],
            },
        }));
        let manifest = backup.json("manifest.json");
        assert_eq!(manifest[0], json!({
            "model": "depaper.installation",
            "pk": 1,
            "fields": { "format": 1, "version": "9.8.7", "last_document_id": version },
        }));

        let listed = backup.listed();
        assert!(listed.values().all(|is_right| *is_right));
        let names: Vec<_> = listed.into_keys().collect();
        assert_eq!(names, expected[..12]);

        let old = |name: &str| fs::metadata(backup.path(name)).unwrap().ino();
        let before = ["manifest.json", "metadata.json"].map(old);
        let exported = backup.run_well(ExportChoices::default()).await;
        assert_eq!((exported.copied, exported.unchanged), (0, 12));
        let after = ["manifest.json", "metadata.json"].map(old);
        assert!(before[0] != after[0] && before[1] != after[1]);
        let choices = ExportChoices { compare_json: true, ..Default::default() };
        backup.run_well(choices).await;
        assert_eq!(["manifest.json", "metadata.json"].map(old), after);
        assert_eq!(backup.names(), expected);
    }

    async fn the_state_is_the_one_of_the_start(database: TestDatabase) {
        let backup = Backup::new(database).await;
        let mut all = Vec::new();
        for title in ["First", "Renamed", "Removed", "Last"] {
            all.push(backup.document(title, &format!("{title}.pdf")).await);
        }
        let [_, renamed, removed, _] = all[..] else { panic!() };
        backup.test.archive.move_to_trash(&backup.test.system, removed).await.unwrap();
        let exported = backup.run_while(Box::new(move |database, files| Box::pin(async move {
            let trash = files.trash(&Archive::new(database.clone()));
            trash.empty(&Actor::system(), None).await.unwrap();
            // The files are still there, and the document is not.
            assert!(files.path(Folder::Originals, "Removed.pdf").exists());
            assert!(files.path(Folder::ArchiveFiles, &format!("{removed:07}.pdf")).exists());
            // Another one gets a new name, and its old name goes to a new document.
            files.write(Folder::Originals, "new/Renamed.pdf", "");
            let place = |name| files.path(Folder::Originals, name);
            fs::rename(place("Renamed.pdf"), place("new/Renamed.pdf")).unwrap();
            let moved = Query::update()
                .table(Alias::new("depaper_document_files"))
                .value(Alias::new("original_path"), "new/Renamed.pdf")
                .and_where(Expr::col(Alias::new("id")).eq(renamed))
                .take();
            database.connection().await.unwrap().execute(&moved).await.unwrap();
            let new = NewDocument::titled("New").insert(&database).await;
            files.give(&database, new, "Renamed.pdf").await;
        }))).await;
        assert_eq!((exported.documents, exported.missing, exported.problems), (4, 0, 0));
        for (id, title) in [(renamed, "Renamed"), (removed, "Removed")] {
            let name = format!("2024-03-31 {title}");
            assert_eq!(backup.read(&format!("{name}.pdf")), format!("Originals of {id}"));
            assert_eq!(backup.read(&format!("{name}-archive.pdf")), format!("ArchiveFiles of {id}"));
        }
        assert_eq!(backup.records("documents.document").len(), 4);
        // Now they can go.
        backup.files.trash(&backup.test.archive).finish().await;
        assert!(!backup.files.path(Folder::Originals, "Removed.pdf").exists());
        let exported = backup.run_well(delete()).await;
        assert_eq!((exported.documents, exported.copied, exported.deleted), (4, 3, 3));
    }
}

#[tokio::test]
async fn a_restore_retries_after_only_some_recorded_names_survive() {
    use depaper_core::{Restore, RestoreError, RestoredFile, RestoredFiles};
    use depaper_storage::ExportSource;

    let backup = Backup::on_sqlite().await;
    fs::write(backup.path("manifest.json"), "[]").unwrap();
    fs::write(backup.path("letter.txt"), "A letter").unwrap();
    let folder = Folder::Originals;
    let originals = backup.files.path(folder, "");
    backup.files.write(folder, "elsewhere.txt", "unrelated");
    let start = || {
        Restore::new(
            &backup.test.archive,
            backup.files.media.clone(),
            files::OldDatabase::default().question(),
            ExportSource::new(backup.target.path()),
            backup.path("manifest.json"),
            None,
        )
    };
    let batch = [RestoredFiles {
        files: ["one.txt", "two.txt", "three.txt", "four.txt"]
            .map(|name| RestoredFile {
                what: name.into(),
                from: "letter.txt".into(),
                folder,
                to: name.into(),
                checksum: None,
            })
            .into(),
        ..RestoredFiles::default()
    }];

    // Stop with the journal still present and no committed document.
    let first = start();
    first
        .alone(async |restored| first.store(restored, &batch).await)
        .await
        .unwrap()
        .unwrap();
    drop(first);
    // A crash before directory sync can lose any subset of the new names.
    // A different file could then occupy one of them.
    fs::remove_file(originals.join("two.txt")).unwrap();
    let held = backup.files.root().join("held.txt");
    fs::rename(originals.join("three.txt"), &held).unwrap();
    backup.files.write(folder, "three.txt", "other writer");
    damage(&originals.join("four.txt"), "new text");
    let second = start();
    let result = second
        .alone(async |restored| {
            assert_eq!(
                names(&originals),
                ["elsewhere.txt", "four.txt", "three.txt"]
            );
            second.store(restored, &batch).await
        })
        .await;
    assert!(
        matches!(
            &result,
            Err(Error::Restore(RestoreError::Place {
                what,
                source: depaper_storage::Error::AlreadyExists { .. },
            })) if what == "three.txt"
        ),
        "{result:?}"
    );
    assert_eq!(
        fs::read(originals.join("three.txt")).unwrap(),
        b"other writer"
    );
    fs::rename(
        originals.join("three.txt"),
        backup.files.root().join("other.txt"),
    )
    .unwrap();
    assert_eq!(fs::read(originals.join("four.txt")).unwrap(), b"new text");
    fs::rename(
        originals.join("four.txt"),
        backup.files.root().join("changed.txt"),
    )
    .unwrap();
    let retry = start();
    retry
        .alone(async |restored| retry.store(restored, &batch).await)
        .await
        .unwrap()
        .unwrap();
    for file in &batch[0].files {
        assert_eq!(fs::read(originals.join(&file.to)).unwrap(), b"A letter");
    }
    assert_eq!(
        fs::read(originals.join("elsewhere.txt")).unwrap(),
        b"unrelated"
    );
    assert_eq!(fs::read(backup.path("letter.txt")).unwrap(), b"A letter");
    assert_eq!(fs::read(held).unwrap(), b"A letter");
}

#[tokio::test]
async fn a_restore_reports_the_first_bad_file_and_can_retry_the_whole_batch() {
    use depaper_core::{Restore, RestoreError, RestoredFile, RestoredFiles};
    use depaper_storage::ExportSource;

    for prefix in ["", "letters/"] {
        let backup = Backup::on_sqlite().await;
        fs::write(backup.path("manifest.json"), "[]").unwrap();
        fs::write(backup.path("letter.txt"), "A letter").unwrap();
        let folder = Folder::Originals;
        let originals = backup.files.path(folder, "");
        backup.files.write(folder, "elsewhere.txt", "unrelated");
        let restore = Restore::new(
            &backup.test.archive,
            backup.files.media.clone(),
            files::OldDatabase::default().question(),
            ExportSource::new(backup.target.path()),
            backup.path("manifest.json"),
            None,
        );
        let batch = |bad: bool, collision: bool| RestoredFiles {
            files: (0..20)
                .map(|i| {
                    let number = if collision && i == 17 { 3 } else { i };
                    RestoredFile {
                        what: format!("letter {i}"),
                        from: "letter.txt".into(),
                        folder,
                        to: format!("{prefix}{number}.txt"),
                        checksum: (bad && (i == 2 || i == 5)).then(|| "0".repeat(64)),
                    }
                })
                .collect(),
            ..RestoredFiles::default()
        };
        for bad in [true, false] {
            let result = restore
                .alone(async |restored| restore.store(restored, &[batch(bad, !bad)]).await)
                .await;
            if bad {
                assert!(
                    matches!(&result, Err(Error::Restore(RestoreError::Content(what))) if what == "letter 2"),
                    "{result:?}"
                );
            } else {
                // The first file at this name is already in the journal and on disk.
                assert!(
                    matches!(
                        &result,
                        Err(Error::Storage(depaper_storage::Error::AlreadyExists { .. }))
                    ),
                    "{result:?}"
                );
            }
            assert_eq!(names(&originals), ["elsewhere.txt"]);
            assert_eq!(
                fs::read(originals.join("elsewhere.txt")).unwrap(),
                b"unrelated"
            );
            assert_eq!(fs::read(backup.path("letter.txt")).unwrap(), b"A letter");
        }
        let result = restore
            .alone(async |restored| {
                restore.store(restored, &[batch(false, false)]).await?;
                Ok::<_, Error>(restored.files)
            })
            .await
            .unwrap();
        assert_eq!(result, Some(20));
        for i in 0..20 {
            assert_eq!(
                fs::read(originals.join(format!("{prefix}{i}.txt"))).unwrap(),
                b"A letter"
            );
        }
    }
}

#[tokio::test]
async fn the_note_of_an_earlier_restore_batch_keeps_a_missing_name() {
    use depaper_core::{Restore, RestoreError, RestoredFile, RestoredFiles};
    use depaper_storage::ExportSource;

    let backup = Backup::on_sqlite().await;
    fs::write(backup.path("manifest.json"), "[]").unwrap();
    fs::write(backup.path("letter.txt"), "A letter").unwrap();
    let restore = Restore::new(
        &backup.test.archive,
        backup.files.media.clone(),
        files::OldDatabase::default().question(),
        ExportSource::new(backup.target.path()),
        backup.path("manifest.json"),
        None,
    );
    let batch = |name: &str| {
        [RestoredFiles {
            files: vec![RestoredFile {
                what: name.into(),
                from: "letter.txt".into(),
                folder: Folder::Originals,
                to: name.into(),
                checksum: None,
            }],
            ..RestoredFiles::default()
        }]
    };
    let first = backup.files.path(Folder::Originals, "Letter.txt");
    for (number, name) in ["Letter.txt", "LETTER.TXT"].into_iter().enumerate() {
        let held = backup.files.root().join(format!("held-{number}.txt"));
        let result = restore
            .alone(async |restored| {
                restore.store(restored, &batch("Letter.txt")).await?;
                // A missing file still belongs to the first note. A disjoint
                // batch can proceed before we encounter the same name again.
                fs::rename(&first, &held).unwrap();
                restore.store(restored, &batch("second.txt")).await?;
                restore.store(restored, &batch(name)).await
            })
            .await;
        assert!(
            matches!(&result, Err(Error::Restore(RestoreError::Taken(what))) if what == name),
            "{result:?}"
        );
        assert_eq!(fs::read(&held).unwrap(), b"A letter");
        assert_eq!(fs::read(backup.path("letter.txt")).unwrap(), b"A letter");
        assert!(!first.exists());
        assert!(!backup.files.path(Folder::Originals, name).exists());
        assert!(!backup.files.path(Folder::Originals, "second.txt").exists());
    }
}

#[tokio::test]
async fn a_missing_file_keeps_the_last_export() {
    let backup = Backup::on_sqlite().await;
    let first = backup.document("First", "First.pdf").await;
    backup.run_well(ExportChoices::default()).await;
    let last = ["manifest.json", "metadata.json"].map(|name| backup.read(name));

    // The first document gets another file in the place of its old one.
    backup
        .files
        .write(Folder::ArchiveFiles, &format!("{first:07}.pdf"), "new text");
    let sum = backup
        .files
        .media
        .checksum(Folder::ArchiveFiles, &format!("{first:07}.pdf"));
    let sum = sum.unwrap().sha256;
    let change =
        format!("UPDATE depaper_document_files SET archive_checksum = '{sum}' WHERE id = {first}");
    backup.test.sql(&change).await;
    let missing = backup.document("Missing", "Missing.pdf").await;
    let lost = backup.document("Lost", "Lost.pdf").await;
    backup.document("New", "New.pdf").await;
    fs::remove_file(backup.files.path(Folder::Originals, "Missing.pdf")).unwrap();
    // Depaper knows that this file is gone. The one at its place is from somebody else.
    backup
        .test
        .sql(&format!(
            "UPDATE depaper_document_files SET lost_files = 'archive' WHERE id = {lost}"
        ))
        .await;
    for _ in 0..2 {
        let log = Log::start();
        let exported = backup.run(delete()).await.unwrap();
        assert_eq!(
            (exported.missing, exported.problems, exported.deleted),
            (2, 2, 0)
        );
        assert_eq!(log.lines("the original file of the document").len(), 1);
        assert_eq!(
            log.lines(&format!(
                "the archive file of the document {lost} is missing"
            ))
            .len(),
            1
        );
        let lines = log.lines("2 files are missing");
        assert!(
            lines[0].contains("keeps the last complete export"),
            "{lines:?}"
        );
        // The last export is as it was, and the new files are beside it.
        assert_eq!(
            ["manifest.json", "metadata.json"].map(|name| backup.read(name)),
            last
        );
        assert_eq!(
            backup.read("2024-03-31 First-archive.pdf"),
            format!("ArchiveFiles of {first}")
        );
        assert!(backup.path("2024-03-31 New.pdf").exists());
        assert!(backup.path("2024-03-31 Missing-archive.pdf").exists());
        // It says which files are new, so that a later deletion knows them.
        assert_eq!(names(&backup.path(".depaper-export")), ["placed"]);
    }

    backup.files.write(
        Folder::Originals,
        "Missing.pdf",
        &format!("Originals of {missing}"),
    );
    backup
        .test
        .sql("UPDATE depaper_document_files SET lost_files = NULL")
        .await;
    backup.run_well(ExportChoices::default()).await;
    assert_eq!(backup.records("documents.document").len(), 4);
    assert_eq!(backup.read("2024-03-31 First-archive.pdf"), "new text");
}

#[tokio::test]
async fn a_good_copy_in_the_export_stays() {
    let backup = Backup::on_sqlite().await;
    let gone = backup.document("Gone", "Gone.pdf").await;
    let damaged = backup.document("Damaged", "Damaged.pdf").await;
    backup.run_well(ExportChoices::default()).await;
    fs::remove_file(backup.files.path(Folder::Originals, "Gone.pdf")).unwrap();
    backup
        .files
        .write(Folder::Originals, "Damaged.pdf", "0000000000000000000");
    for compare_checksums in [false, true] {
        let log = Log::start();
        let choices = ExportChoices {
            compare_checksums,
            ..Default::default()
        };
        let exported = backup.run(choices).await.unwrap();
        assert_eq!((exported.missing, exported.problems), (0, 2));
        assert_eq!(log.lines("the good copy").len(), 2);
        for (id, title) in [(gone, "Gone"), (damaged, "Damaged")] {
            assert_eq!(
                backup.read(&format!("2024-03-31 {title}.pdf")),
                format!("Originals of {id}")
            );
        }
        assert_eq!(
            backup.json("metadata.json")["depaper"]["damaged"],
            json!([])
        );
    }
}

#[tokio::test]
async fn a_damaged_file_is_named_until_it_is_right() {
    let backup = Backup::on_sqlite().await;
    let id = backup.document("Damaged", "Damaged.pdf").await;
    let place = backup.files.path(Folder::Originals, "Damaged.pdf");
    let right = fs::read_to_string(&place).unwrap();
    let wrong = right.replace("of", "xx");
    damage(&place, &wrong);
    let missing = backup.document("Missing", "Missing.pdf").await;
    let other = backup.files.path(Folder::Originals, "Missing.pdf");
    let content = fs::read_to_string(&other).unwrap();
    fs::remove_file(&other).unwrap();
    // An export that is not complete does not forget it.
    let exported = backup.run(ExportChoices::default()).await.unwrap();
    assert_eq!((exported.missing, exported.problems), (1, 2));
    assert!(!backup.path("2024-03-31 Damaged.pdf").exists());
    fs::write(&other, content).unwrap();
    for _ in 0..2 {
        let log = Log::start();
        let exported = backup.run(ExportChoices::default()).await.unwrap();
        assert_eq!((exported.missing, exported.problems), (0, 1));
        assert_eq!(
            log.lines(&format!(
                "the original file of the document {id} is damaged"
            ))
            .len(),
            1
        );
        assert_eq!(backup.read("2024-03-31 Damaged.pdf"), wrong);
        let sum = backup
            .files
            .media
            .checksum(Folder::Originals, "Damaged.pdf")
            .unwrap()
            .sha256;
        assert_eq!(
            backup.json("metadata.json")["depaper"]["damaged"],
            json!([
                { "document": id, "file": "original", "name": "2024-03-31 Damaged.pdf", "sha256": sum },
            ])
        );
    }
    // The good file has the size and the time of the wrong one.
    damage(&place, &right);
    backup.run_well(ExportChoices::default()).await;
    assert_eq!(backup.read("2024-03-31 Damaged.pdf"), right);
    assert_eq!(
        backup.json("metadata.json")["depaper"]["damaged"],
        json!([])
    );
    assert_eq!(backup.records("documents.document")[1]["pk"], missing);
}

#[tokio::test]
async fn a_missing_thumbnail_is_no_loss() {
    let backup = Backup::on_sqlite().await;
    let id = backup.document("Rent", "Rent.pdf").await;
    fs::remove_file(
        backup
            .files
            .path(Folder::Thumbnails, &format!("{id:07}.webp")),
    )
    .unwrap();
    let log = Log::start();
    backup.run_well(ExportChoices::default()).await;
    assert_eq!(
        log.lines(&format!(
            "the thumbnail file of the document {id} is not in the export"
        ))
        .len(),
        1
    );
    assert_eq!(backup.names().len(), 4);
}

#[tokio::test]
async fn only_the_checksum_finds_a_wrong_file_in_the_export() {
    let backup = Backup::on_sqlite().await;
    let id = backup.document("Rent", "Rent.pdf").await;
    backup.run_well(ExportChoices::default()).await;
    let copy = backup.path("2024-03-31 Rent.pdf");
    let right = fs::read_to_string(&copy).unwrap();
    damage(&copy, &right.replace("of", "xx"));
    backup.run_well(ExportChoices::default()).await;
    assert_ne!(fs::read_to_string(&copy).unwrap(), right);
    let choices = ExportChoices {
        compare_checksums: true,
        ..Default::default()
    };
    let exported = backup.run_well(choices).await;
    assert_eq!((exported.copied, exported.unchanged), (1, 2));
    assert_eq!(
        fs::read_to_string(&copy).unwrap(),
        format!("Originals of {id}")
    );

    // Another time is enough, and it is the only reason to read a file.
    let thumbnail = backup.path("2024-03-31 Rent-thumbnail.webp");
    let time = SystemTime::now() - Duration::from_secs(60);
    File::options()
        .write(true)
        .open(thumbnail)
        .unwrap()
        .set_modified(time)
        .unwrap();
    let exported = backup.run_well(ExportChoices::default()).await;
    assert_eq!((exported.copied, exported.unchanged), (1, 2));
}

#[tokio::test]
async fn a_deletion_takes_only_files_of_earlier_exports_and_only_in_an_export() {
    let backup = Backup::on_sqlite().await;
    let id = backup.document("Rent", "Rent.pdf").await;
    // The folder of somebody, with a file that a system has made.
    write(&backup.path("photos/1.jpg"), "a photo");
    write(&backup.path(".DS_Store"), "");
    let before = backup.names();
    let error = backup.run(delete()).await.unwrap_err();
    assert!(
        matches!(&error, Error::NotAnExport { other, .. } if other.ends_with("photos")),
        "{error}"
    );
    assert_eq!(backup.names(), before);
    let exported = backup.run_well(ExportChoices::default()).await;
    assert_eq!(exported.deleted, 0);

    // Now it is an export.
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("letter.txt"), "a letter").unwrap();
    symlink(outside.path(), backup.path("link")).unwrap();
    write(&backup.path("photos/@eaDir/1.jpg"), "of the storage server");
    write(&backup.path("deep/er/empty.txt"), "");
    fs::create_dir(backup.path("empty")).unwrap();
    remove(&backup, id).await;
    backup.document("New", "New.pdf").await;
    let log = Log::start();
    let exported = backup.run_well(delete()).await;
    // The three files of the old document.
    assert_eq!(exported.deleted, 3);
    let lines = log.lines("because they have changed, or nobody knows");
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("3 files or links in"), "{lines:?}");
    assert!(lines[0].contains("photos/1.jpg"), "{lines:?}");
    assert_eq!(
        backup.names(),
        [
            ".DS_Store",
            "2024-03-31 New-archive.pdf",
            "2024-03-31 New-thumbnail.webp",
            "2024-03-31 New.pdf",
            "deep/er/empty.txt",
            "link",
            "manifest.json",
            "metadata.json",
            "photos/1.jpg",
            "photos/@eaDir/1.jpg",
        ]
    );
    assert!(backup.path("empty").is_dir() && backup.path("link").is_symlink());
    assert_eq!(backup.read("photos/1.jpg"), "a photo");
    assert_eq!(
        fs::read_to_string(outside.path().join("letter.txt")).unwrap(),
        "a letter"
    );

    // The media folder of an archive, for example by a mount.
    write(&backup.path("mount/documents/.depaper-archive"), "");
    write(
        &backup.path("mount/documents/originals/1.pdf"),
        "a document",
    );
    let error = backup.run(delete()).await.unwrap_err();
    assert!(
        error.to_string().contains("belongs to an archive"),
        "{error}"
    );
    assert!(backup.path("mount/documents/originals/1.pdf").exists());
}

/// Somebody has written a note into a file of the last export, and the note is nowhere else.
#[tokio::test]
async fn a_deletion_leaves_a_changed_file_of_the_last_export() {
    let backup = Backup::on_sqlite().await;
    let id = backup.document("Rent", "Rent.pdf").await;
    backup.document("Bill", "Bill.pdf").await;
    backup.run_well(ExportChoices::default()).await;
    for name in ["2024-03-31 Rent.pdf", "2024-03-31 Rent-thumbnail.webp"] {
        // Neither the size nor the time tells it.
        damage(&backup.path(name), &backup.read(name).to_uppercase());
    }
    remove(&backup, id).await;
    assert_eq!(backup.run_well(delete()).await.deleted, 1);
    assert!(!backup.path("2024-03-31 Rent-archive.pdf").exists());
    let note = |name: &str| backup.read(name);
    assert_eq!(note("2024-03-31 Rent.pdf"), format!("ORIGINALS OF {id}"));
    assert_eq!(
        note("2024-03-31 Rent-thumbnail.webp"),
        format!("THUMBNAILS OF {id}")
    );
}

/// Not every export deletes, and a deletion can fail. A later one still knows the files.
#[tokio::test]
async fn a_later_deletion_still_knows_the_files_of_earlier_exports() {
    let backup = Backup::on_sqlite().await;
    let split = || ExportChoices {
        use_filename_format: true,
        split_manifest: true,
        ..Default::default()
    };
    let first = backup.document("First", "2023/First.pdf").await;
    let second = backup.document("Second", "2024/Second.pdf").await;
    backup.document("Third", "Third.pdf").await;
    backup.run_well(split()).await;
    assert!(backup.path("2023/First-manifest.json").exists());
    remove(&backup, first).await;
    let choices = || ExportChoices {
        use_filename_format: true,
        ..Default::default()
    };
    backup.run_well(choices()).await;
    remove(&backup, second).await;
    backup.run_well(choices()).await;
    assert!(backup.listed().into_values().all(|is_right| is_right));

    let deletes = || ExportChoices {
        delete: true,
        ..choices()
    };
    let allow = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(backup.path("2023"), mode).unwrap();
    };
    allow(0o500);
    let exported = backup.run(deletes()).await.unwrap();
    allow(0o700);
    // Four files of the second document, and the manifest of the third.
    assert_eq!((exported.deleted, exported.problems), (5, 4));
    assert!(!backup.path("2024").exists());
    assert_eq!(backup.run_well(deletes()).await.deleted, 4);
    let expected = [
        "Third-archive.pdf",
        "Third-thumbnail.webp",
        "Third.pdf",
        "manifest.json",
        "metadata.json",
    ];
    assert_eq!(backup.names(), expected);
    assert!(!backup.path("2023").exists());
}

/// The first export has stopped before its last step. Then the archive has changed.
#[tokio::test]
async fn a_deletion_knows_the_files_of_an_export_that_has_stopped() {
    for is_first in [true, false] {
        let backup = Backup::on_sqlite().await;
        backup.document("Bill", "Bill.pdf").await;
        if !is_first {
            backup.run_well(ExportChoices::default()).await;
        }
        let id = backup.document("Rent", "Rent.pdf").await;
        let export = backup.export(ExportChoices::default());
        drop(
            backup
                .test
                .archive
                .export(export, &|_, _| ())
                .await
                .unwrap(),
        );
        assert_eq!(backup.path("manifest.json").exists(), !is_first);
        assert!(backup.path("2024-03-31 Rent-thumbnail.webp").exists());
        write(&backup.path("notes.txt"), "my notes");
        damage(&backup.path("2024-03-31 Rent.pdf"), "a note in the copy");
        remove(&backup, id).await;
        assert_eq!(backup.run_well(delete()).await.deleted, 2);
        let expected = [
            "2024-03-31 Bill-archive.pdf",
            "2024-03-31 Bill-thumbnail.webp",
            "2024-03-31 Bill.pdf",
            "2024-03-31 Rent.pdf",
            "manifest.json",
            "metadata.json",
            "notes.txt",
        ];
        assert_eq!(backup.names(), expected);
        assert!(!backup.path(".depaper-export").exists());
    }
}

/// A kill came after the new list, and before the metadata with its checksum.
#[tokio::test]
async fn a_list_that_a_killed_export_has_noted_is_right() {
    let backup = Backup::on_sqlite().await;
    let id = backup.document("Rent", "Rent.pdf").await;
    backup.run_well(ExportChoices::default()).await;
    backup.document("Bill", "Bill.pdf").await;
    let export = backup.export(ExportChoices::default());
    drop(
        backup
            .test
            .archive
            .export(export, &|_, _| ())
            .await
            .unwrap(),
    );
    let metadata = backup.read("metadata.json");
    let list = sum(backup.read(LIST).as_bytes());
    fs::write(
        backup.path("metadata.json"),
        metadata.replace(&list, &sum(b"another list")),
    )
    .unwrap();
    let placed = backup.path(".depaper-export/placed");
    let notes = fs::read_to_string(&placed).unwrap();
    fs::write(&placed, format!("{notes}{list}  {LIST}\n")).unwrap();
    write(&backup.path(".depaper-export/mixed"), "");
    remove(&backup, id).await;
    // Only the list has the checksum of the thumbnail.
    assert_eq!(backup.run_well(delete()).await.deleted, 3);
    assert_eq!(backup.names().len(), 5);
    // The next list leaves out what is gone.
    backup.run_well(ExportChoices::default()).await;
    assert_eq!(backup.listed().len(), 3);
    assert!(backup.listed().into_values().all(|is_right| is_right));
}

/// The archive has lost the content of a document, and the export of last week still has it.
#[tokio::test]
async fn a_deletion_leaves_all_old_files_if_the_archive_has_a_damaged_one() {
    let backup = Backup::on_sqlite().await;
    let id = backup.document("Rent", "Rent.pdf").await;
    backup.run_well(ExportChoices::default()).await;
    backup.files.write(Folder::Originals, "Rent.pdf", "damaged");
    let sql = format!("UPDATE depaper_documents SET title = 'Lease' WHERE id = {id}");
    backup.test.sql(&sql).await;
    let log = Log::start();
    let exported = backup.run(delete()).await.unwrap();
    assert_eq!((exported.problems, exported.deleted), (1, 0));
    assert_eq!(log.lines("nothing was deleted").len(), 1);
    assert_eq!(
        backup.read("2024-03-31 Rent.pdf"),
        format!("Originals of {id}")
    );
    // Somebody brings it back.
    fs::copy(
        backup.path("2024-03-31 Rent.pdf"),
        backup.files.path(Folder::Originals, "Rent.pdf"),
    )
    .unwrap();
    assert_eq!(backup.run_well(delete()).await.deleted, 3);
}

/// The manifest names it as a thumbnail, so a restore would show it for this document.
#[tokio::test]
async fn a_file_with_the_name_of_a_missing_thumbnail_gets_another_name() {
    for folder in ["bills", "share_link_bundles 2024", "share_link_bundles"] {
        let backup = Backup::on_sqlite().await;
        let id = backup.document("Rent", &format!("{folder}/Rent.pdf")).await;
        lose_thumbnail(&backup, id);
        let name = format!("{folder}/Rent-thumbnail.webp");
        write(&backup.path(&name), "a picture of somebody");
        let log = Log::start();
        let choices = ExportChoices {
            use_filename_format: true,
            ..Default::default()
        };
        backup.run_well(choices).await;
        assert!(!backup.path(&name).exists());
        let mut kept = backup.names();
        kept.retain(|name| name.contains("/Rent-thumbnail.kept-"));
        assert_eq!(kept.len(), 1, "{folder}");
        assert_eq!(backup.read(&kept[0]), "a picture of somebody");
        assert_eq!(log.lines("so it has a new name now").len(), 1);
    }
}

fn lose_thumbnail(backup: &Backup, id: i64) {
    let name = format!("{id:07}.webp");
    fs::remove_file(backup.files.path(Folder::Thumbnails, &name)).unwrap();
}

/// The second document has the old name of the first one, and its own thumbnail is missing.
#[tokio::test]
async fn a_thumbnail_of_another_document_goes_also_after_a_failure() {
    let backup = Backup::on_sqlite().await;
    let [first, second] = two_scans(&backup).await;
    let choices = || ExportChoices {
        use_folder_prefix: true,
        ..Default::default()
    };
    backup.run_well(choices()).await;
    remove(&backup, first).await;
    lose_thumbnail(&backup, second);
    let name = "thumbnails/2024-03-31 Scan-thumbnail.webp";
    let allow = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(backup.path("thumbnails"), mode).unwrap();
    };
    allow(0o500);
    backup.run(choices()).await.unwrap_err();
    allow(0o700);
    assert_eq!(backup.read(name), format!("Thumbnails of {first}"));
    backup.run_well(choices()).await;
    assert!(!backup.path(name).exists());
}

/// A note of a killed export can be older than the list, and a file has only one content.
#[tokio::test]
async fn an_old_note_does_not_give_a_file_a_wrong_checksum() {
    let backup = Backup::on_sqlite().await;
    let id = backup.document("Rent", "Rent.pdf").await;
    backup.document("Bill", "Bill.pdf").await;
    backup.run_well(ExportChoices::default()).await;
    backup.document("Water", "Water.pdf").await;
    let export = backup.export(ExportChoices::default());
    let stopped = backup.test.archive.export(export, &|_, _| ()).await;
    drop(stopped.unwrap());
    let placed = backup.path(".depaper-export/placed");
    let mut notes = fs::read_to_string(&placed).unwrap();
    for name in ["2024-03-31 Rent.pdf", "2024-03-31 Bill-thumbnail.webp"] {
        notes += &format!("{}  {name}\n", sum(b"an older content"));
    }
    fs::write(&placed, notes).unwrap();
    remove(&backup, id).await;
    backup.run_well(ExportChoices::default()).await;
    let listed = backup.listed();
    assert_eq!(listed.len(), 9);
    assert!(listed.into_values().all(|is_right| is_right));
    assert_eq!(backup.run_well(delete()).await.deleted, 3);
}

/// A server can have lost its right to one folder of the backup for a day.
#[tokio::test]
async fn files_in_a_folder_that_one_export_cannot_read_stay_in_the_list() {
    let backup = Backup::on_sqlite().await;
    let choices = |delete| ExportChoices {
        use_filename_format: true,
        delete,
        ..Default::default()
    };
    let id = backup.document("Rent", "2023/Rent.pdf").await;
    backup.document("Bill", "Bill.pdf").await;
    backup.run_well(choices(false)).await;
    remove(&backup, id).await;
    let allow = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(backup.path("2023"), mode).unwrap();
    };
    allow(0o000);
    backup.run_well(choices(false)).await;
    allow(0o700);
    assert_eq!(backup.run_well(choices(true)).await.deleted, 3);
    assert!(!backup.path("2023").exists());
}

/// An export of an earlier release, or of paperless-ngx, has no list. Its manifest has the
/// checksums of the documents.
#[tokio::test]
async fn without_a_list_the_manifest_says_which_documents_can_go() {
    for split_manifest in [false, true] {
        let backup = Backup::on_sqlite().await;
        let choices = |delete| ExportChoices {
            split_manifest,
            delete,
            ..Default::default()
        };
        let id = backup.document("Rent", "Rent.pdf").await;
        backup.document("Bill", "Bill.pdf").await;
        backup.run_well(choices(false)).await;
        // A list of somebody, with the right checksum of a file that is not from an export.
        write(&backup.path("photos/1.jpg"), "a photo");
        let foreign = format!("{}  photos/1.jpg\n", sum(b"a photo"));
        write(&backup.path(LIST), &foreign);
        remove(&backup, id).await;
        // The original, the archive file, and with a split manifest the one of the document.
        let deleted = 2 + u64::from(split_manifest);
        assert_eq!(backup.run_well(choices(true)).await.deleted, deleted);
        assert_eq!(backup.read("photos/1.jpg"), "a photo");
        // Nobody can say where this thumbnail comes from.
        assert!(backup.path("2024-03-31 Rent-thumbnail.webp").exists());
        assert!(!backup.listed().contains_key("photos/1.jpg"));
        assert_eq!(
            backup.listed().get("2024-03-31 Bill-thumbnail.webp"),
            Some(&true)
        );
        // From now on, the thumbnails have checksums too.
        let bill = backup.records("documents.document");
        if let Some(bill) = bill.first() {
            backup.document("Water", "Water.pdf").await;
            remove(&backup, bill["pk"].as_i64().unwrap()).await;
            assert_eq!(backup.run_well(choices(true)).await.deleted, 3);
            assert!(!backup.path("2024-03-31 Bill-thumbnail.webp").exists());
        }
    }
}

/// Others have files with these names too.
#[tokio::test]
async fn a_name_alone_makes_no_export() {
    let foreign = r#"{"name": "a web application", "icons": []}"#;
    let old = r#"[{"model": "documents.tag", "pk": 1, "fields": {"name": "Bill"}}]"#;
    for (files, content, is_export) in [
        (&["export-bank.zip"][..], foreign, false),
        (&["manifest.json", "metadata.json"], foreign, false),
        (&["manifest.json", "version.json"], foreign, false),
        (&["manifest.json"], old, false),
        // Of an old release of paperless-ngx.
        (&["manifest.json", "version.json"], old, true),
    ] {
        let backup = Backup::on_sqlite().await;
        write(&backup.path("photos/1.jpg"), "a photo");
        for file in files {
            write(&backup.path(file), content);
        }
        let before = backup.names();
        let result = backup.run(delete()).await;
        assert_eq!(result.is_ok(), is_export, "{files:?}: {result:?}");
        assert_eq!(backup.names() == before, !is_export, "{files:?}");
        assert!(backup.path("photos/1.jpg").exists());
        assert!(!backup.path(".depaper-export").exists());
    }
}

/// Two documents of the same scanner: their files have the same size and the same time.
async fn two_scans(backup: &Backup) -> [i64; 2] {
    let mut ids = [0; 2];
    for (id, path) in ids.iter_mut().zip(["1.pdf", "2.pdf"]) {
        *id = backup.document("Scan", path).await;
        for (folder, name) in [
            (Folder::Originals, path.to_owned()),
            (Folder::ArchiveFiles, format!("{id:07}.pdf")),
            (Folder::Thumbnails, format!("{id:07}.webp")),
        ] {
            let file = File::options()
                .write(true)
                .open(backup.files.path(folder, &name));
            let time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
            file.unwrap().set_modified(time).unwrap();
        }
    }
    ids
}

async fn swap_titles(backup: &Backup, [first, second]: [i64; 2]) {
    for (id, title) in [(first, "Scan_01"), (second, "Scan")] {
        let sql = format!("UPDATE depaper_documents SET title = '{title}' WHERE id = {id}");
        backup.test.sql(&sql).await;
    }
}

async fn remove(backup: &Backup, document: i64) {
    let (archive, system) = (&backup.test.archive, &backup.test.system);
    archive.move_to_trash(system, document).await.unwrap();
    let trash = backup.files.trash(archive);
    trash.empty(system, None).await.unwrap();
    trash.finish().await;
}

impl Backup {
    /// Each document of the manifest has its own three files, in these folders.
    fn check_files(&self, folders: [&str; 3]) {
        let mut records = self.records("documents.document");
        for part in self.records("depaper.documentmanifest") {
            let part = self.json(part["fields"]["file"].as_str().unwrap());
            records.push(part[0].clone());
        }
        assert!(!records.is_empty());
        let files = [
            ("__exported_file_name__", "Originals"),
            ("__exported_archive_name__", "ArchiveFiles"),
            ("__exported_thumbnail_name__", "Thumbnails"),
        ];
        for record in records {
            for ((key, kind), folder) in files.iter().zip(folders) {
                let name = record[key].as_str().unwrap();
                assert!(name.starts_with(folder), "{name}");
                let expected = format!("{kind} of {}", record["pk"]);
                assert_eq!(self.read(name), expected, "{name}");
            }
        }
    }
}

/// After a change of spelling, the new name can already lead to the old copy.
#[tokio::test]
async fn a_thumbnail_at_the_new_name_is_compared_by_content() {
    let backup = Backup::on_sqlite().await;
    let id = backup.document("Rent", "Lease.pdf").await;
    backup.run_well(delete()).await;
    // Give the file its new name explicitly, so the test also runs on case-sensitive disks.
    let thumbnail = |title: &str| backup.path(&format!("2024-03-31 {title}-thumbnail.webp"));
    fs::rename(thumbnail("Rent"), thumbnail("Lease")).unwrap();
    backup
        .test
        .sql(&format!(
            "UPDATE depaper_documents SET title = 'Lease' WHERE id = {id}"
        ))
        .await;
    let exported = backup.run_well(delete()).await;
    assert_eq!((exported.copied, exported.unchanged), (2, 1));
    backup.check_files([""; 3]);
}

/// The size and the time of a file say nothing if its name has another owner now.
#[tokio::test]
async fn a_name_can_go_to_another_document() {
    for split_manifest in [false, true] {
        let choices = || ExportChoices {
            split_manifest,
            ..Default::default()
        };
        let backup = Backup::on_sqlite().await;
        let ids = two_scans(&backup).await;
        backup.run_well(choices()).await;
        backup.check_files([""; 3]);
        assert_eq!(backup.run_well(choices()).await.unchanged, 6);

        swap_titles(&backup, ids).await;
        assert_eq!(backup.run_well(choices()).await.copied, 6);
        backup.check_files([""; 3]);

        // This one says whose the names are now, and does not write the files.
        swap_titles(&backup, [ids[1], ids[0]]).await;
        let only_data = ExportChoices {
            data_only: true,
            ..choices()
        };
        backup.run_well(only_data).await;
        assert_eq!(backup.run_well(choices()).await.copied, 6);
        backup.check_files([""; 3]);

        remove(&backup, ids[1]).await;
        let title = "UPDATE depaper_documents SET title = 'Scan'";
        backup.test.sql(title).await;
        let deletes = ExportChoices {
            delete: true,
            ..choices()
        };
        backup.run_well(deletes).await;
        assert_eq!(backup.names().len(), 5 + usize::from(split_manifest));
        backup.check_files([""; 3]);
    }
}

#[tokio::test]
async fn a_thumbnail_of_another_document_does_not_stay() {
    let backup = Backup::on_sqlite().await;
    let [first, second] = two_scans(&backup).await;
    backup.run_well(ExportChoices::default()).await;
    let thumbnail = |id| {
        backup
            .files
            .path(Folder::Thumbnails, &format!("{id:07}.webp"))
    };
    // The copy of its own thumbnail is a good one.
    fs::remove_file(thumbnail(first)).unwrap();
    backup.run_well(ExportChoices::default()).await;
    let name = "2024-03-31 Scan-thumbnail.webp";
    assert_eq!(backup.read(name), format!("Thumbnails of {first}"));
    remove(&backup, first).await;
    fs::remove_file(thumbnail(second)).unwrap();
    backup.run_well(ExportChoices::default()).await;
    assert!(!backup.path(name).exists());
}

/// The manifest has the address of a bundle, and the log must not have it.
#[tokio::test]
async fn the_log_has_no_address_of_a_bundle() {
    let backup = Backup::on_sqlite().await;
    let mut slug = random_password();
    slug.retain(|sign| sign.is_ascii_alphanumeric());
    let sql = format!(
        "INSERT INTO depaper_share_link_bundles \
         (id, slug, file_version, created_at, status, file_path, file_checksum) \
         VALUES (17, '{slug}', 'archive', 1, 'ready', '{slug}.zip', '{}')",
        "0".repeat(64)
    );
    backup.test.sql(&sql).await;
    let log = Log::start();
    backup.run_well(ExportChoices::default()).await;
    assert_eq!(log.lines("the share link bundle 17 is not in").len(), 1);
    // The file of an earlier export, in a folder that nobody can change now.
    let name = format!("share_link_bundles/{slug}.zip");
    write(&backup.path(&name), "a bundle");
    let list = format!("{}{}  {name}\n", backup.read(LIST), sum(b"a bundle"));
    let metadata = backup.read("metadata.json");
    let proof = sum(backup.read(LIST).as_bytes());
    write(&backup.path(LIST), &list);
    write(
        &backup.path("metadata.json"),
        &metadata.replace(&proof, &sum(list.as_bytes())),
    );
    let allow = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(backup.path("share_link_bundles"), mode).unwrap();
    };
    allow(0o500);
    let exported = backup.run(delete()).await.unwrap();
    allow(0o700);
    assert_eq!((exported.deleted, exported.problems), (0, 1));
    assert_eq!(log.lines("cannot delete an old file").len(), 1);
    assert!(log.lines(&slug).is_empty());
}

/// The rights in the target were changed after the last export.
#[tokio::test]
async fn a_folder_that_cannot_change_keeps_the_last_export() {
    let backup = Backup::on_sqlite().await;
    let ids = two_scans(&backup).await;
    let choices = || ExportChoices {
        use_folder_prefix: true,
        ..Default::default()
    };
    let folders = ["originals", "archive", "thumbnails"];
    backup.run_well(choices()).await;
    let content = || {
        let names = backup.names().into_iter();
        names
            .map(|name| (backup.read(&name), name))
            .collect::<Vec<_>>()
    };
    let before = content();
    swap_titles(&backup, ids).await;
    for folder in folders {
        let allow = |mode| {
            let mode = fs::Permissions::from_mode(mode);
            fs::set_permissions(backup.path(folder), mode).unwrap();
        };
        allow(0o500);
        let error = backup.run(choices()).await.unwrap_err().to_string();
        allow(0o700);
        let names_it = error.contains("no permission") && error.contains(folder);
        assert!(names_it, "{error}");
        assert!(content() == before, "{folder}");
    }
    backup.run_well(choices()).await;
    backup.check_files(folders);
}

#[tokio::test]
async fn the_packer_gets_manifest_names_and_only_present_files() {
    let backup = Backup::on_sqlite().await;
    backup.document("First", "Receipts/one.pdf").await;
    let second = backup.document("Second", "receipts/two.pdf").await;
    let missing = backup
        .files
        .path(Folder::Thumbnails, &format!("{second:07}.webp"));
    fs::remove_file(missing).unwrap();
    let choices = ExportChoices {
        use_filename_format: true,
        split_manifest: true,
        ..Default::default()
    };
    let mut members = Vec::new();
    let prepared = backup
        .test
        .archive
        .export_with_names(backup.export(choices), &|_, _| (), &mut |name| {
            members.push(name.to_owned());
            Ok(())
        })
        .await
        .unwrap();
    let result = prepared.publish().await.unwrap();
    assert_eq!(result.problems, 0);
    members.sort();
    assert_eq!(
        members,
        [
            "Receipts/one-archive.pdf",
            "Receipts/one-manifest.json",
            "Receipts/one-thumbnail.webp",
            "Receipts/one.pdf",
            "manifest.json",
            "metadata.json",
            "receipts/two-archive.pdf",
            "receipts/two-manifest.json",
            "receipts/two.pdf"
        ]
    );
    for member in members {
        assert!(backup.path(&member).is_file(), "{member}");
    }
}

#[tokio::test]
async fn a_failed_export_in_a_used_folder_cannot_authorize_deletion() {
    let backup = Backup::on_sqlite().await;
    write(&backup.path("other.txt"), "keep");
    // At least one original must be present for the media volume check.
    backup.document("Present", "present.pdf").await;
    backup.document("Missing", "missing.pdf").await;
    fs::remove_file(backup.files.path(Folder::Originals, "missing.pdf")).unwrap();
    assert_eq!(
        backup.run(ExportChoices::default()).await.unwrap().missing,
        1
    );
    assert!(matches!(
        backup.run(delete()).await,
        Err(Error::NotAnExport { .. })
    ));
    assert_eq!(backup.read("other.txt"), "keep");
}

#[tokio::test]
async fn stray_scratch_files_do_not_make_a_folder_an_export() {
    let backup = Backup::on_sqlite().await;
    write(&backup.path("other.txt"), "keep");
    write(&backup.path("old.zip"), "old");
    write(&backup.path(".depaper-export/0"), "unfinished");
    assert!(matches!(
        backup.run(delete()).await,
        Err(Error::NotAnExport { .. })
    ));
    assert_eq!(backup.read("other.txt"), "keep");
    assert_eq!(backup.read("old.zip"), "old");
}

#[tokio::test]
async fn a_media_path_cannot_put_an_original_in_the_work_folder() {
    let backup = Backup::on_sqlite().await;
    let first = backup.document("First", ".depaper-export/one.pdf").await;
    let second = backup.document("Second", ".Depaper-Export/two.pdf").await;
    backup
        .run_well(ExportChoices {
            use_filename_format: true,
            ..Default::default()
        })
        .await;
    for (name, id) in [
        ("_.depaper-export/one.pdf", first),
        ("_.Depaper-Export/two.pdf", second),
    ] {
        assert!(backup.read("manifest.json").contains(name));
        assert_eq!(
            backup.read(name),
            format!("{:?} of {id}", Folder::Originals)
        );
    }
    assert!(!backup.path(".depaper-export").exists());
}

#[tokio::test]
async fn an_empty_folder_and_a_broken_first_export_can_be_cleaned() {
    let backup = Backup::on_sqlite().await;
    backup.document("Rent", "Rent.pdf").await;
    backup.document("Missing", "Missing.pdf").await;
    let missing = backup.files.path(Folder::Originals, "Missing.pdf");
    let content = fs::read(&missing).unwrap();
    fs::remove_file(&missing).unwrap();
    // A cron job calls it like this from the first day on.
    for _ in 0..2 {
        let log = Log::start();
        assert_eq!(backup.run(delete()).await.unwrap().missing, 1);
        assert_eq!(log.lines("has no complete export").len(), 1);
        assert!(!backup.path("manifest.json").exists());
    }
    write(&backup.path("old.txt"), "");
    fs::write(&missing, content).unwrap();
    assert_eq!(backup.run_well(delete()).await.deleted, 0);
    assert!(backup.path("old.txt").exists());
    assert!(!backup.path(".depaper-export").exists());
}

#[tokio::test]
async fn each_kind_of_file_can_have_a_folder() {
    let backup = Backup::on_sqlite().await;
    let first = backup.document("Rent", "2024/Acme/Rent.pdf").await;
    let second = backup.document("Rent", "Rent.pdf").await;
    backup.test.sql(&format!("INSERT INTO depaper_notes (id, document_id, created_at, format, content) VALUES (7, {second}, 0, 'plain', 'a note')")).await;
    let choices = ExportChoices {
        use_filename_format: true,
        use_folder_prefix: true,
        split_manifest: true,
        no_thumbnail: true,
        ..Default::default()
    };
    backup.run_well(choices.clone()).await;
    let expected = [
        "archive/2024/Acme/Rent-archive.pdf",
        "archive/Rent-archive.pdf",
        "json/2024/Acme/Rent-manifest.json",
        "json/Rent-manifest.json",
        "manifest.json",
        "metadata.json",
        "originals/2024/Acme/Rent.pdf",
        "originals/Rent.pdf",
    ];
    assert_eq!(backup.names(), expected);
    let folders = ["archive", "json/2024", "originals/2024/Acme"];
    for folder in folders {
        assert_eq!(
            fs::metadata(backup.path(folder))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
    let models = |manifest: &Value| {
        let mut models = BTreeMap::new();
        for record in manifest.as_array().unwrap() {
            *models
                .entry(record["model"].as_str().unwrap().to_owned())
                .or_insert(0) += 1;
        }
        models
    };
    let apart = backup.json("json/Rent-manifest.json");
    assert_eq!(apart[0]["pk"], second);
    assert_eq!(apart[0]["__exported_file_name__"], "originals/Rent.pdf");
    assert_eq!(apart[0].get("__exported_thumbnail_name__"), None);
    assert_eq!(apart[1]["fields"]["note"], "a note");
    assert_eq!(apart.as_array().unwrap().len(), 2);
    let main = models(&backup.json("manifest.json"));
    assert!(!main.contains_key("documents.document") && !main.contains_key("documents.note"));
    // The main file names the others with their checksums.
    let parts = backup.records("depaper.documentmanifest");
    assert_eq!(parts[0]["pk"], first);
    assert_eq!(parts[1]["fields"]["file"], "json/Rent-manifest.json");
    assert_eq!(parts[1]["fields"]["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(
        backup.json("metadata.json")["depaper"]["split_manifest"],
        true
    );

    // Without files, the names are still in the records.
    let choices = ExportChoices {
        data_only: true,
        delete: true,
        no_archive: true,
        ..Default::default()
    };
    let exported = backup.run_well(choices).await;
    assert_eq!((exported.copied, exported.deleted), (0, 6));
    assert_eq!(backup.names(), ["manifest.json", "metadata.json"]);
    let record = &backup.records("documents.document")[0];
    assert_eq!(record["__exported_file_name__"], "2024-03-31 Rent.pdf");
    assert_eq!(record.get("__exported_archive_name__"), None);
}

#[tokio::test]
async fn an_export_keeps_other_files_in_the_work_directory() {
    let backup = Backup::on_sqlite().await;
    backup.document("First", "a.pdf").await;
    let files = [
        ".depaper-export/personal/notes.txt",
        ".depaper-export/0",
        ".depaper-export/name-Ä",
        ".depaper-export/waiting/pending.pdf",
    ];
    for name in files {
        write(&backup.path(name), "other material");
    }
    backup.run_well(ExportChoices::default()).await;
    for name in files {
        assert_eq!(backup.read(name), "other material");
    }
    assert!(!backup.path("pending.pdf").exists());
    backup.check_files([""; 3]);
}

#[tokio::test]
async fn an_export_refuses_an_existing_marker_with_data_or_a_link() {
    let outside = tempfile::tempdir().unwrap();
    let note = outside.path().join("notes.txt");
    for marker in ["mixed", "lock", "empty-start", "other-start"] {
        for kind in ["link", "hard link", "file"] {
            let backup = Backup::on_sqlite().await;
            let work = backup.path(".depaper-export");
            fs::create_dir(&work).unwrap();
            let path = work.join(marker);
            fs::write(&note, "other material").unwrap();
            match kind {
                "link" => symlink(&note, &path).unwrap(),
                "hard link" => fs::hard_link(&note, &path).unwrap(),
                _ => fs::write(&path, "other material").unwrap(),
            }
            let result = backup.run(ExportChoices::default()).await;
            assert_eq!(fs::read_to_string(&note).unwrap(), "other material");
            assert!(result.is_err(), "{marker} as a {kind}");
            assert_eq!(fs::read_to_string(&path).unwrap(), "other material");
        }
    }
}

/// `docker stop` ends the program at once. It does not wait for the thread that copies a file,
/// so this thread cannot be the one that cleans up.
#[tokio::test(flavor = "multi_thread")]
async fn an_export_that_stops_in_a_copy_leaves_no_file() {
    let backup = Backup::on_sqlite().await;
    backup.document("Rent", "a.pdf").await;
    backup.run_well(ExportChoices::default()).await;
    let original = backup.files.path(Folder::Originals, "a.pdf");
    let original = File::options().write(true).open(original).unwrap();
    original.set_len(256 * 1024 * 1024).unwrap();
    let work = backup.path(".depaper-export");
    let copies = || async {
        loop {
            let runs = fs::read_dir(&work).into_iter().flatten().flatten();
            let files = runs.flat_map(|run| fs::read_dir(run.path()).into_iter().flatten());
            let sizes = files
                .flatten()
                .map(|file| file.metadata().map_or(0, |file| file.len()));
            if sizes.max() > Some(1024 * 1024) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    let export = backup.export(ExportChoices::default());
    tokio::select! {
        _ = backup.test.archive.export(export, &|_, _| ()) => panic!("nothing was slow enough"),
        () = copies() => {}
    }
    let left = fs::read_dir(&work).unwrap();
    let left: BTreeSet<_> = left.map(|entry| entry.unwrap().file_name()).collect();
    let marks = ["lock", "mixed", "empty-start", "other-start"];
    assert!(
        left.iter()
            .all(|name| marks.iter().any(|mark| name == *mark)),
        "{left:?}"
    );
}

#[tokio::test]
async fn the_log_names_what_a_killed_export_has_left() {
    let backup = Backup::on_sqlite().await;
    backup.document("Rent", "a.pdf").await;
    let log = Log::start();
    backup.run_well(ExportChoices::default()).await;
    assert!(log.lines("from before this export").is_empty());
    write(&backup.path(".depaper-export/old/a.pdf"), "a copy");
    backup.run_well(ExportChoices::default()).await;
    let lines = log.lines("from before this export");
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].contains(".depaper-export\" has 1 files or folders"),
        "{lines:?}"
    );
    assert_eq!(backup.read(".depaper-export/old/a.pdf"), "a copy");
}

#[tokio::test]
async fn one_export_at_a_time_writes_into_a_folder() {
    let backup = Backup::on_sqlite().await;
    backup.document("Rent", "Rent.pdf").await;
    // What a killed one has left.
    write(&backup.path(".depaper-export/3"), "half of a file");
    write(
        &backup.path(".depaper-export/waiting/2024-03-31 Rent.pdf"),
        "a wrong file",
    );
    let export = || {
        backup
            .test
            .archive
            .export(backup.export(ExportChoices::default()), &|_, _| ())
    };
    let first = export().await.unwrap();
    let error = export().await.err().unwrap();
    assert!(error.to_string().contains("another export"), "{error}");
    first.publish().await.unwrap();
    assert_eq!(backup.read("2024-03-31 Rent.pdf"), "Originals of 1");
    // The earlier files are neither used nor removed.
    assert_eq!(backup.read(".depaper-export/3"), "half of a file");
    assert_eq!(
        backup.read(".depaper-export/waiting/2024-03-31 Rent.pdf"),
        "a wrong file"
    );
    let before = backup.names();
    assert_eq!(before.len(), 7);
    drop(export().await.unwrap());
    assert_eq!(backup.names(), before);
}

#[tokio::test]
async fn a_target_that_cannot_work_is_an_error() {
    let backup = Backup::on_sqlite().await;
    backup.document("Rent", "Rent.pdf").await;
    let place = tempfile::tempdir().unwrap();
    fs::write(place.path().join("file"), "").unwrap();
    fs::create_dir(place.path().join("closed")).unwrap();
    fs::set_permissions(
        place.path().join("closed"),
        fs::Permissions::from_mode(0o500),
    )
    .unwrap();
    // The rights do not stop root.
    let is_root = File::create(place.path().join("closed/probe")).is_ok();
    for (name, reason) in [
        ("nothing", "create it"),
        ("file", "create it"),
        ("closed", "permission"),
    ] {
        if is_root && name == "closed" {
            continue;
        }
        let export = Export {
            target: place.path().join(name),
            ..backup.export(delete())
        };
        let error = backup
            .test
            .archive
            .export(export, &|_, _| ())
            .await
            .err()
            .unwrap();
        assert!(error.to_string().contains(reason), "{name}: {error}");
    }
    assert!(!place.path().join("nothing").exists());
    // A folder with the name of a file.
    fs::create_dir(backup.path("2024-03-31 Rent.pdf")).unwrap();
    let error = backup.run(ExportChoices::default()).await.unwrap_err();
    assert!(
        error.to_string().contains("is not a regular file"),
        "{error}"
    );
}

/// The server goes on by itself when an export has ended.
#[tokio::test]
async fn the_files_of_a_removed_document_wait_for_the_end_of_an_export() {
    let backup = Backup::on_sqlite().await;
    let id = backup.document("Rent", "Rent.pdf").await;
    backup.document("Other", "Other.pdf").await;
    let (test, original) = (
        &backup.test,
        backup.files.path(Folder::Originals, "Rent.pdf"),
    );
    test.archive.move_to_trash(&test.system, id).await.unwrap();
    let mark = backup.files.media.begin_export().unwrap();
    let log = Log::start();
    let trash = backup.files.trash(&test.archive);
    trash.empty(&test.system, None).await.unwrap();
    trash.finish().await;
    assert!(original.exists());
    assert_eq!(log.lines("an export runs").len(), 1);
    // The end of another export is not enough.
    for another in [false, true] {
        if another {
            drop(backup.files.media.begin_export().unwrap());
        }
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(61)).await;
        tokio::time::resume();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(original.exists());
    }
    drop(mark);
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(61)).await;
    tokio::time::resume();
    let start = Instant::now();
    while original.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "the file does not go"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(backup.files.path(Folder::Originals, "Other.pdf").exists());
}

/// The words can be in the records, in the history and in the files.
#[tokio::test]
async fn no_word_of_a_removed_document_is_in_an_export() {
    let backup = Backup::on_sqlite().await;
    let (database, system) = (&backup.test.database, &backup.test.system);
    let words = ["Firstword", "Secondword"];
    let mut document = NewDocument::titled("Rent");
    document.file.text = words[0].into();
    let id = document.insert(database).await;
    let version = NewFile::default().insert_version(database, id).await;
    for (id, word) in [id, version].into_iter().zip(words) {
        let path = format!("{word}.pdf");
        backup.files.give_content(database, id, &path, word).await;
    }
    // The text belongs to the newest version, and the history has it too.
    let input = DocumentInput {
        content: Some(words[1].into()),
        ..Default::default()
    };
    let document = backup.test.archive.open::<Document>(system, id).await;
    let sharing = SharingInput::default();
    let changed = document
        .unwrap()
        .change(&input, &sharing, Default::default());
    changed.await.unwrap();
    backup.document("Other", "Other.pdf").await;
    let found = || {
        let names = backup.names().into_iter();
        let all: String = names
            .map(|name| name.clone() + &backup.read(&name))
            .collect();
        words.map(|word| all.contains(word))
    };
    backup.run_well(ExportChoices::default()).await;
    assert_eq!(found(), [true, true]);

    let trash = backup.files.trash(&backup.test.archive);
    backup.test.archive.move_to_trash(system, id).await.unwrap();
    trash.empty(system, None).await.unwrap();
    trash.finish().await;
    backup.run_well(delete()).await;
    assert_eq!(found(), [false, false]);
}

/// A folder on one of the disks for tests.
fn on_disk(name: &str) -> TempDir {
    let disk = std::env::temp_dir().join("depaper-test-disks").join(name);
    assert!(disk.exists(), "run tools/test-disks.sh mount");
    tempfile::tempdir_in(disk).unwrap()
}

#[tokio::test]
#[ignore = "needs a full disk, run `tools/test-disks.sh mount`"]
async fn a_full_disk_keeps_the_last_export() {
    let mut backup = Backup::on_sqlite().await;
    backup.target = on_disk("small");
    // The disk has 4 MB.
    let large = async |title: &str| {
        let document = NewDocument::titled(title)
            .insert(&backup.test.database)
            .await;
        let content = format!("{title:09}\n").repeat(150_000);
        let name = format!("{title}.txt");
        let files = &backup.files;
        files
            .give_content(&backup.test.database, document, &name, &content)
            .await;
        document
    };
    large("First").await;
    backup.run_well(ExportChoices::default()).await;
    let before = (backup.names(), backup.read("manifest.json"));
    let others = [large("Second").await, large("Third").await];
    for _ in 0..2 {
        let error = backup.run(ExportChoices::default()).await.unwrap_err();
        assert!(error.to_string().contains("is full"), "{error}");
        assert_eq!(backup.read("manifest.json"), before.1);
        assert!(before.0.iter().all(|name| backup.path(name).exists()));
        // The notes about the files that had enough space.
        assert_eq!(names(&backup.path(".depaper-export")), ["placed"]);
    }
    backup
        .test
        .sql(&format!(
            "DELETE FROM depaper_documents WHERE id = {}",
            others[1]
        ))
        .await;
    backup.run_well(delete()).await;
    assert_eq!(backup.records("documents.document").len(), 2);
    assert_eq!(backup.names().len(), 8);
}

#[tokio::test]
#[ignore = "needs disks that ignore case, run `tools/test-disks.sh mount`"]
async fn a_disk_that_changes_names_and_times_works_too() {
    // The second one keeps only each second one of the seconds. On Linux, it takes two letters
    // for the same only if they are in ASCII.
    for (disk, title) in [("any-case/media", "BÜRO"), ("no-links", "BüRO")] {
        let mut backup = Backup::on_sqlite().await;
        backup.target = on_disk(disk);
        let first = backup.document("Büro", "1.pdf").await;
        let second = backup.document("büro", "2.pdf").await;
        backup.run_well(delete()).await;
        let expected = |stems: [&str; 2]| {
            let endings = [".pdf", "-archive.pdf", "-thumbnail.webp"];
            let names = stems
                .iter()
                .flat_map(|stem| endings.map(|ending| format!("2024-03-31 {stem}{ending}")));
            let mut names: Vec<_> = names
                .chain(["manifest.json".into(), "metadata.json".into()])
                .collect();
            names.sort();
            names
        };
        assert_eq!(backup.names(), expected(["Büro", "büro_01"]), "{disk}");
        let exported = backup.run_well(delete()).await;
        assert_eq!((exported.copied, exported.deleted), (0, 0), "{disk}");
        // The file keeps its old name there, and still belongs to the export.
        backup
            .test
            .sql(&format!(
                "UPDATE depaper_documents SET title = '{title}' WHERE id = {first}"
            ))
            .await;
        let exported = backup.run_well(delete()).await;
        assert_eq!((exported.copied, exported.deleted), (0, 0), "{disk}");
        for (id, stem) in [(first, title), (second, "büro_01")] {
            assert_eq!(
                backup.read(&format!("2024-03-31 {stem}.pdf")),
                format!("Originals of {id}")
            );
        }
    }
}
