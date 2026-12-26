//! The files of documents that go for good. A file never goes before its
//! document, and never one of somebody else.

mod common;
#[path = "common/files.rs"]
mod files;
#[path = "common/log.rs"]
mod log;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use common::{NewDocument, NewFile, Test, TestDatabase};
use depaper_core::{Document, Error, OldFiles, Trash};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{PathColumn, System};
use depaper_storage::{Folder, Identity};
use files::{Files, OldDatabase};
use log::Log;
use serde_json::{Value, json};
use tokio::time::timeout;

/// The name of a copy that is not complete.
const LEFTOVER: &str = ".depaper-tmp-0123456789abcdef0123456789abcdef";

struct Archive {
    test: Test,
    files: Files,
}

impl Archive {
    async fn new() -> Self {
        Self::on(TestDatabase::create(System::Sqlite).await).await
    }

    async fn on(database: TestDatabase) -> Self {
        let test = Test::new(database).await;
        let files = Files::new();
        Self { test, files }
    }

    /// A document with its files. The original has this path.
    async fn document(&self, original: &str) -> i64 {
        let document = NewDocument::default().insert(&self.test.database).await;
        self.files
            .give(&self.test.database, document, original)
            .await;
        document
    }

    async fn version(&self, document: i64, original: &str) -> i64 {
        let file = NewFile::default();
        let version = file.insert_version(&self.test.database, document).await;
        self.files
            .give(&self.test.database, version, original)
            .await;
        version
    }

    async fn delete(&self, document: i64) {
        let archive = &self.test.archive;
        let deleted = archive.move_to_trash(&self.test.system, document).await;
        deleted.unwrap();
    }

    async fn empty(&self, trash: &Trash) {
        trash.empty(&self.test.system, None).await.unwrap();
    }

    /// The note about a removed version.
    async fn notes(&self) -> Vec<(i64, Value)> {
        let notes = Query::select()
            .columns(["file_id", "note"].map(Alias::new))
            .from(Alias::new("depaper_unfinished_removals"))
            .take();
        let mut connection = self.test.database.connection().await.unwrap();
        let notes: Vec<(i64, String)> = connection.fetch_all(&notes).await.unwrap();
        let read = |(id, note): (i64, String)| (id, serde_json::from_str(&note).unwrap());
        notes.into_iter().map(read).collect()
    }

    /// Writes a note as a server that stopped has left it.
    async fn note(&self, version: i64, note: &Value) {
        self.test
            .sql(&format!(
                "INSERT INTO depaper_unfinished_removals (file_id, note) VALUES ({version}, '{note}')"
            ))
            .await;
    }

    fn noted(&self, folder: Folder, path: &str) -> Value {
        let (identity, checksum) = self.files.media.read_identity(folder, path).unwrap();
        let name = match folder {
            Folder::Originals => "originals",
            Folder::ArchiveFiles => "archive",
            _ => "thumbnails",
        };
        json!({
            "folder": name,
            "path": path,
            "identity": identity.as_str(),
            "checksum": checksum,
        })
    }

    async fn have_old_database(&self) {
        let update = "UPDATE depaper_installation SET takeover = 'finished'";
        self.test.sql(update).await;
    }

    fn identity(&self, path: &str) -> Identity {
        self.files.media.identity(Folder::Originals, path).unwrap()
    }
}

/// The names of the three files of a version.
fn stored(version: i64, original: &str) -> [String; 3] {
    [
        format!("archive/{version:07}.pdf"),
        format!("depaper-thumbnails/{version:07}.webp"),
        format!("originals/{original}"),
    ]
}

#[tokio::test]
async fn all_versions_lose_their_files_and_no_other_document_does() {
    let archive = Archive::new().await;
    let gone = archive.document("2024/Rent/a.pdf").await;
    archive.version(gone, "2024/Rent/b.pdf").await;
    let there = archive.document("2024/c.pdf").await;
    // Nobody knows whose thumbnail this is.
    let old = format!("{gone:07}.webp");
    archive.files.write(Folder::OldThumbnails, &old, "old");
    archive.delete(gone).await;
    archive
        .empty(&archive.files.trash(&archive.test.archive))
        .await;
    let mut expected: Vec<_> = stored(there, "2024/c.pdf").into();
    expected.push(format!("thumbnails/{old}"));
    expected.sort();
    assert_eq!(archive.files.stored(), expected);
    assert!(archive.notes().await.is_empty());
}

/// A document from a takeover has the thumbnail that paperless-ngx has made. A
/// picture of the first page must not stay for ever.
#[tokio::test]
async fn an_old_thumbnail_goes_with_the_old_database() {
    let archive = Archive::new().await;
    archive.have_old_database().await;
    let mut documents = Vec::new();
    for name in ["named.pdf", "gone.pdf", "replaced.pdf"] {
        let document = archive.document(name).await;
        let thumbnail = format!("{document:07}.webp");
        let old = format!("{:?} of {document}", Folder::Thumbnails);
        fs::remove_file(archive.files.path(Folder::Thumbnails, &thumbnail)).unwrap();
        archive.files.write(Folder::OldThumbnails, &thumbnail, &old);
        documents.push((document, thumbnail));
    }
    let update = "UPDATE depaper_document_files SET has_own_thumbnail = FALSE";
    archive.test.sql(update).await;
    let there = |position: usize| {
        let name = &documents[position].1;
        archive.files.path(Folder::OldThumbnails, name).exists()
    };
    let replaced = &documents[2].1;
    archive
        .files
        .write(Folder::OldThumbnails, replaced, "somebody else");
    for (document, _) in &documents {
        archive.delete(*document).await;
    }

    let old = OldDatabase::default();
    old.names(&[(Folder::OldThumbnails, &documents[0].1)]);
    let trash = archive
        .files
        .trash_beside(&archive.test.archive, old.question());
    archive.empty(&trash).await;
    assert_eq!([0, 1, 2].map(there), [true, false, true]);
    old.names(&[]);
    trash.finish().await;
    assert_eq!([0, 1, 2].map(there), [false, false, true]);
    assert!(archive.notes().await.is_empty());
}

#[tokio::test]
async fn the_folders_of_the_archive_stay() {
    let archive = Archive::new().await;
    let document = archive.document("a/b/c.pdf").await;
    archive.delete(document).await;
    archive
        .empty(&archive.files.trash(&archive.test.archive))
        .await;
    let folders = ["archive/", "depaper-thumbnails/", "originals/"];
    assert_eq!(archive.files.stored(), folders);
    assert!(archive.notes().await.is_empty());
}

#[tokio::test]
async fn a_folder_gets_the_originals_of_all_versions() {
    let archive = Archive::new().await;
    let one = archive.document("2023/Rent.pdf").await;
    let two = archive.document("2024/Rent.pdf").await;
    let second = archive.version(two, "2024/Rent_v2.pdf").await;
    let third = archive.version(two, "2024/Rent.v3.pdf").await;
    for document in [one, two] {
        archive.delete(document).await;
    }
    let trash = archive.files.trash_with_folder(&archive.test.archive);
    archive.empty(&trash).await;
    let expected = [
        ("Rent.pdf", one),
        ("Rent.v3.pdf", third),
        ("Rent_01.pdf", two),
        ("Rent_v2.pdf", second),
    ];
    let expected = expected.map(|(name, id)| (name.into(), format!("Originals of {id}")));
    assert_eq!(archive.files.set_aside(), expected);
    let folders = ["archive/", "depaper-thumbnails/", "originals/"];
    assert_eq!(archive.files.stored(), folders);
}

#[tokio::test]
async fn an_original_that_cannot_move_stays_with_its_other_files() {
    let archive = Archive::new().await;
    let document = archive.document("2024/Rent.pdf").await;
    archive.delete(document).await;
    let trash = archive.files.trash_with_folder(&archive.test.archive);
    fs::remove_dir(archive.files.folder()).unwrap();
    let log = Log::start();
    archive.empty(&trash).await;
    let there = stored(document, "2024/Rent.pdf");
    assert_eq!(archive.files.stored(), there);
    let lines = log.lines("cannot use the folder");
    assert_eq!(lines.len(), 1, "{lines:?}");
    let original = archive.files.path(Folder::Originals, "2024/Rent.pdf");
    for path in [original, archive.files.folder()] {
        assert!(lines[0].contains(path.to_str().unwrap()), "{lines:?}");
    }
    assert!(archive.get(document).await.is_err());

    // The next run does the rest.
    fs::create_dir(archive.files.folder()).unwrap();
    trash.finish().await;
    let content = format!("Originals of {document}");
    assert_eq!(archive.files.set_aside(), [("Rent.pdf".into(), content)]);
    assert!(archive.notes().await.is_empty());
}

#[tokio::test]
async fn a_missing_file_does_not_stop_the_others() {
    for missing in [Folder::ArchiveFiles, Folder::Originals] {
        let archive = Archive::new().await;
        let document = archive.document("Rent.pdf").await;
        let there = archive.document("There.pdf").await;
        let name = match missing {
            Folder::Originals => "Rent.pdf".to_owned(),
            _ => format!("{document:07}.pdf"),
        };
        fs::remove_file(archive.files.path(missing, &name)).unwrap();
        archive.delete(document).await;
        let log = Log::start();
        let trash = archive.files.trash_with_folder(&archive.test.archive);
        archive.empty(&trash).await;
        assert_eq!(archive.files.stored(), stored(there, "There.pdf"));
        let count = usize::from(missing != Folder::Originals);
        assert_eq!(archive.files.set_aside().len(), count);
        assert_eq!(log.lines("was missing already").len(), 1);
        assert!(archive.notes().await.is_empty());
    }
}

#[tokio::test]
async fn no_file_goes_before_the_database_is_final() {
    let archive = Archive::new().await;
    let document = archive.document("Rent.pdf").await;
    archive.delete(document).await;
    // The last statement of the transaction fails.
    archive
        .test
        .sql(
            "CREATE TRIGGER full BEFORE DELETE ON depaper_documents BEGIN SELECT RAISE(ABORT, \
             'no space'); END",
        )
        .await;
    let trash = archive.files.trash(&archive.test.archive);
    let emptied = trash.empty(&archive.test.system, None).await;
    assert!(matches!(emptied, Err(Error::Database(_))), "{emptied:?}");
    trash.finish().await;
    assert_eq!(archive.files.stored(), stored(document, "Rent.pdf"));
    assert!(archive.notes().await.is_empty());
    trash
        .restore(&archive.test.system, &[document])
        .await
        .unwrap();
    assert!(archive.get(document).await.is_ok());
}

/// A volume that is not mounted looks like an empty folder.
#[tokio::test]
async fn an_empty_media_folder_ends_no_note() {
    let archive = Archive::new().await;
    let gone = archive.document("Rent.pdf").await;
    let there = archive.document("There.pdf").await;
    archive.delete(gone).await;
    let documents = archive.files.documents();
    let away = archive.files.folder().join("away");
    fs::rename(&documents, &away).unwrap();
    for folder in [Folder::Originals, Folder::ArchiveFiles] {
        fs::create_dir_all(archive.files.media.folder(folder)).unwrap();
    }
    let trash = archive.files.trash(&archive.test.archive);
    let log = Log::start();
    archive.empty(&trash).await;
    assert_eq!(log.lines("the volume is not mounted").len(), 1);
    assert_eq!(archive.notes().await.len(), 1);
    fs::remove_dir_all(&documents).unwrap();
    fs::rename(&away, &documents).unwrap();
    trash.finish().await;
    assert_eq!(archive.files.stored(), stored(there, "There.pdf"));
    assert!(archive.notes().await.is_empty());
}

/// The same for the last document of an archive. Nothing else can tell whether
/// the folder is the right one.
#[tokio::test]
async fn an_empty_media_folder_ends_no_note_of_the_last_document() {
    let archive = Archive::new().await;
    let document = archive.document("Rent.pdf").await;
    archive.delete(document).await;
    let documents = archive.files.documents();
    let away = archive.files.folder().join("away");
    fs::rename(&documents, &away).unwrap();
    let trash = archive.files.trash(&archive.test.archive);
    archive.empty(&trash).await;
    assert_eq!(archive.notes().await.len(), 1);
    fs::rename(&away, &documents).unwrap();
    trash.finish().await;
    assert!(archive.notes().await.is_empty());
    assert!(!archive.files.path(Folder::Originals, "Rent.pdf").exists());
}

/// Every state that a server can leave when it stops between two steps.
#[tokio::test]
async fn a_later_run_finishes_each_step() {
    let folders = [Folder::Originals, Folder::ArchiveFiles, Folder::Thumbnails];
    for with_folder in [false, true] {
        // How many files are gone already, and what is in the folder.
        for (gone, copy) in [
            (0, None),
            (0, Some("Originals of 5")),
            (0, Some("of somebody else")),
            (1, Some("Originals of 5")),
            (2, Some("Originals of 5")),
            (3, Some("Originals of 5")),
        ] {
            for has_begun in [false, true] {
                if !has_begun && (gone > 0 || copy == Some("Originals of 5")) {
                    continue;
                }
                let archive = Archive::new().await;
                let there = archive.document("There.pdf").await;
                archive
                    .test
                    .sql("UPDATE depaper_installation SET last_document_id = 5")
                    .await;
                let names = ["2024/Rent.pdf", "0000005.pdf", "0000005.webp"];
                let mut noted = Vec::new();
                for (folder, name) in folders.into_iter().zip(names) {
                    archive
                        .files
                        .write(folder, name, &format!("{folder:?} of 5"));
                    let mut file = archive.noted(folder, name);
                    if has_begun {
                        file["begun"] = file["identity"].clone();
                    }
                    noted.push(file);
                }
                if has_begun && with_folder {
                    noted[0]["new_name"] = "Rent.pdf".into();
                }
                archive.note(5, &json!({ "files": noted })).await;
                for (folder, name) in folders.into_iter().zip(names).take(gone) {
                    fs::remove_file(archive.files.path(folder, name)).unwrap();
                }
                if let (true, Some(copy)) = (with_folder, copy) {
                    fs::write(archive.files.folder().join("Rent.pdf"), copy).unwrap();
                }
                // A copy to another disk that is not complete.
                let leftover = archive.files.folder().join(LEFTOVER);
                if with_folder && has_begun {
                    fs::write(&leftover, "Origi").unwrap();
                }
                let trash = match with_folder {
                    true => archive.files.trash_with_folder(&archive.test.archive),
                    false => archive.files.trash(&archive.test.archive),
                };
                let log = Log::start();
                trash.finish().await;
                let case = format!("{with_folder} {gone} {copy:?} {has_begun}");
                let mut expected: Vec<_> = stored(there, "There.pdf").into();
                expected.sort();
                assert_eq!(archive.files.stored(), expected, "{case}");
                assert!(archive.notes().await.is_empty(), "{case}");
                assert!(!leftover.exists());
                assert_eq!(log.lines("missing"), Vec::<String>::new(), "{case}");
                let own = "Originals of 5".to_owned();
                let expected = match (with_folder, copy) {
                    (false, _) => vec![],
                    (true, Some("of somebody else")) => vec![
                        ("Rent.pdf".to_owned(), "of somebody else".to_owned()),
                        ("Rent_01.pdf".into(), own),
                    ],
                    (true, _) => vec![("Rent.pdf".into(), own)],
                };
                assert_eq!(archive.files.set_aside(), expected, "{case}");
            }
        }
    }
}

/// Two servers have got the media folders of each other. The paths are the same
/// in both, because they come from the numbers.
#[tokio::test]
async fn the_files_of_another_archive_stay() {
    for (by_schedule, with_folder) in [(true, false), (true, true), (false, false), (false, true)] {
        let (archive, other) = (Archive::new().await, Archive::new().await);
        for number in 1..=4 {
            let path = format!("{number:07}.pdf");
            for archive in [&archive, &other] {
                assert_eq!(archive.document(&path).await, number);
            }
            for folder in [Folder::Originals, Folder::ArchiveFiles, Folder::Thumbnails] {
                let name = match folder {
                    Folder::Thumbnails => format!("{number:07}.webp"),
                    _ => path.clone(),
                };
                other
                    .files
                    .write(folder, &name, &format!("{folder:?} of the other"));
            }
        }
        let own_folder = archive.files.trash(&archive.test.archive);
        for document in [1, 2, 3] {
            archive.delete(document).await;
        }
        archive
            .test
            .sql("UPDATE depaper_documents SET deleted_at = added_at + 1 WHERE id < 4")
            .await;
        if !by_schedule {
            // The server stops after the database is final.
            fs::remove_dir_all(archive.files.documents()).unwrap();
            own_folder.empty_old(30).await.unwrap();
            assert_eq!(archive.notes().await.len(), 3);
        }
        let trash = match with_folder {
            true => other.files.trash_with_folder(&archive.test.archive),
            false => other.files.trash(&archive.test.archive),
        };
        let before = other.files.stored();
        assert_eq!(before.len(), 12);
        let log = Log::start();
        match by_schedule {
            true => assert_eq!(trash.empty_old(30).await.unwrap(), 3),
            false => trash.finish().await,
        }
        assert_eq!(other.files.stored(), before);
        let content = fs::read_to_string(other.files.path(Folder::Originals, "0000001.pdf"));
        assert_eq!(content.unwrap(), "Originals of the other");
        assert!(other.files.set_aside().is_empty());
        let lines = log.lines("is not the file of the removed document");
        assert_eq!(lines.len(), 9, "{lines:?}");
        let lines = log.lines("the media folder of another archive");
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("0000001.pdf"), "{lines:?}");
    }
}

/// A copy of the media folder on another disk has the same files with other
/// numbers. The removal began before.
#[tokio::test]
async fn a_copied_file_is_still_the_known_one() {
    for with_folder in [false, true] {
        let archive = Archive::new().await;
        let there = archive.document("There.pdf").await;
        archive.files.write(Folder::Originals, "Rent.pdf", "rent");
        let mut file = archive.noted(Folder::Originals, "Rent.pdf");
        file["begun"] = file["identity"].clone();
        file["new_name"] = "Rent.pdf".into();
        archive.note(5, &json!({ "files": [file] })).await;
        let before = archive.identity("Rent.pdf");
        archive.copy_again(Folder::Originals, "Rent.pdf");
        assert_ne!(archive.identity("Rent.pdf"), before);
        let trash = match with_folder {
            true => archive.files.trash_with_folder(&archive.test.archive),
            false => archive.files.trash(&archive.test.archive),
        };
        trash.finish().await;
        assert_eq!(archive.files.stored(), stored(there, "There.pdf"));
        let expected = match with_folder {
            true => vec![("Rent.pdf".to_owned(), "rent".to_owned())],
            false => vec![],
        };
        assert_eq!(archive.files.set_aside(), expected);
        assert!(archive.notes().await.is_empty());
    }
}

/// The server has stopped after the last file, and no document is left that
/// could show whether the media folder is there. So the note waits for one.
#[tokio::test]
async fn the_note_of_the_last_document_goes_after_the_next_import() {
    let archive = Archive::new().await;
    let document = archive.document("Rent.pdf").await;
    let mut file = archive.noted(Folder::Originals, "Rent.pdf");
    file["begun"] = file["identity"].clone();
    archive.delete(document).await;
    archive
        .empty(&archive.files.trash(&archive.test.archive))
        .await;
    archive.note(document, &json!({ "files": [file] })).await;
    let trash = archive.files.trash(&archive.test.archive);
    let log = Log::start();
    trash.finish().await;
    assert_eq!(archive.notes().await.len(), 1);
    archive.document("Next.pdf").await;
    trash.finish().await;
    assert!(archive.notes().await.is_empty());
    assert_eq!(log.lines("Rent.pdf"), Vec::<String>::new());
}

on_every_system! {
    /// The notes behind it, in the same portion and in the next one, are not about
    /// this problem.
    async fn a_note_that_nobody_can_change_does_not_stop_the_others(database: TestDatabase) {
        const TABLE: &str = "depaper_unfinished_removals";
        let archive = Archive::on(database).await;
        let there = archive.document("There.pdf").await;
        let mut documents = Vec::new();
        for number in 0..53 {
            documents.push(archive.document(&format!("{number}.pdf")).await);
        }
        let bad = documents[1];
        for document in &documents {
            archive.delete(*document).await;
        }
        let of_bad = format!("OLD.file_id = {bad}");
        let trash = archive.files.trash(&archive.test.archive);
        let is_named = |log: &Log| log.lines(&format!("the removed version {bad},")).len();

        archive.test.refuse("UPDATE", TABLE, &of_bad).await;
        let log = Log::start();
        archive.empty(&trash).await;
        assert_eq!(is_named(&log), 1);
        let mut expected = [stored(there, "There.pdf"), stored(bad, "1.pdf")].concat();
        expected.sort();
        for _ in 0..2 {
            assert_eq!(archive.files.stored(), expected);
            let notes = archive.notes().await;
            assert_eq!(notes.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [bad]);
            let log = Log::start();
            trash.finish().await;
            assert_eq!(is_named(&log), 1);
        }

        // Its files go, and only the note cannot.
        archive.test.refuse_nothing(TABLE).await;
        archive.test.refuse("DELETE", TABLE, &of_bad).await;
        let last = archive.document("Last.pdf").await;
        archive.delete(last).await;
        archive.empty(&trash).await;
        let log = Log::start();
        trash.finish().await;
        assert_eq!(is_named(&log), 1);
        assert_eq!(archive.files.stored(), stored(there, "There.pdf"));
        assert_eq!(archive.notes().await.len(), 1);

        archive.test.refuse_nothing(TABLE).await;
        let log = Log::start();
        trash.finish().await;
        assert_eq!(is_named(&log), 0);
        assert!(archive.notes().await.is_empty());
        assert_eq!(archive.files.stored(), stored(there, "There.pdf"));
    }
}

/// Nobody can remove a file then, so the run ends at once.
#[tokio::test]
async fn a_folder_that_nobody_can_lock_keeps_all_notes() {
    let archive = Archive::new().await;
    let mut documents = Vec::new();
    for name in ["One.pdf", "Two.pdf"] {
        documents.push(archive.document(name).await);
    }
    for document in &documents {
        archive.delete(*document).await;
    }
    let before = archive.files.stored();
    let lock = archive.files.root().join("media/media.lock");
    let _ = fs::remove_file(&lock);
    fs::create_dir(&lock).unwrap();
    let trash = archive.files.trash(&archive.test.archive);
    let log = Log::start();
    archive.empty(&trash).await;
    assert_eq!(log.lines("the files of removed documents stay").len(), 1);
    assert_eq!(log.lines("the removed version"), [""; 0]);
    assert_eq!(archive.files.stored(), before);
    assert_eq!(archive.notes().await.len(), 2);
    fs::remove_dir(&lock).unwrap();
    trash.finish().await;
    assert!(archive.notes().await.is_empty());
    assert_eq!(
        archive.files.stored(),
        ["archive/", "depaper-thumbnails/", "originals/"]
    );
}

/// One transaction removes 200 documents. The second one does not work here.
#[tokio::test]
async fn the_files_of_the_first_portion_go_at_once() {
    let archive = Archive::new().await;
    let (documents, last) = archive.more_than_one_portion().await;
    archive
        .test
        .sql(&format!(
            "CREATE TRIGGER full BEFORE DELETE ON depaper_documents WHEN OLD.id = {last} BEGIN \
             SELECT RAISE(ABORT, 'no space'); END"
        ))
        .await;
    let trash = archive.files.trash(&archive.test.archive);
    let emptied = trash.empty(&archive.test.system, None).await;
    assert!(matches!(emptied, Err(Error::Database(_))), "{emptied:?}");
    assert!(!archive.files.path(Folder::Originals, "First.pdf").exists());
    assert!(archive.files.path(Folder::Originals, "Last.pdf").exists());
    assert!(archive.notes().await.is_empty());
    let old = trash.count_old(0, i64::MAX).await.unwrap();
    assert_eq!(old, documents.len() - 200);
}

/// The schedule has made its list. Before it comes to the last document,
/// somebody restores this one and deletes it again.
#[tokio::test]
async fn the_schedule_looks_at_the_time_again() {
    let archive = Archive::new().await;
    let (documents, last) = archive.more_than_one_portion().await;
    let update = "UPDATE depaper_documents SET deleted_at = added_at + 1";
    archive.test.sql(update).await;
    archive
        .test
        .sql(&format!(
            "CREATE TRIGGER again AFTER DELETE ON depaper_documents WHEN OLD.id = {} BEGIN UPDATE \
             depaper_documents SET deleted_at = {} WHERE id = {last}; END",
            documents[0],
            i64::MAX
        ))
        .await;
    let trash = archive.files.trash(&archive.test.archive);
    assert_eq!(trash.empty_old(30).await.unwrap(), documents.len() - 1);
    assert!(archive.files.path(Folder::Originals, "Last.pdf").exists());
    trash.restore(&archive.test.system, &[last]).await.unwrap();
    assert!(archive.get(last).await.is_ok());
}

/// The administrator has made the folder read-only after the start.
#[tokio::test]
async fn an_original_that_cannot_enter_the_folder_keeps_its_other_files() {
    let archive = Archive::new().await;
    let document = archive.document("2024/Rent.pdf").await;
    archive.delete(document).await;
    let trash = archive.files.trash_with_folder(&archive.test.archive);
    let mode = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(archive.files.folder(), mode).unwrap();
    };
    mode(0o555);
    let log = Log::start();
    archive.empty(&trash).await;
    mode(0o755);
    let there = stored(document, "2024/Rent.pdf");
    assert_eq!(archive.files.stored(), there);
    let lines = log.lines("cannot move the original");
    assert_eq!(lines.len(), 1, "{lines:?}");
    for path in &there {
        assert!(lines[0].contains(path), "{path} is not in {lines:?}");
    }
    let notes = archive.notes().await;
    assert_eq!(notes[0].1["files"].as_array().unwrap().len(), 3);

    trash.finish().await;
    let content = format!("Originals of {document}");
    assert_eq!(archive.files.set_aside(), [("Rent.pdf".into(), content)]);
    let folders = ["archive/", "depaper-thumbnails/", "originals/"];
    assert_eq!(archive.files.stored(), folders);
    assert!(archive.notes().await.is_empty());
}

/// Another program has put a file there after the work began.
#[tokio::test]
async fn a_new_file_at_the_old_place_stays() {
    let archive = Archive::new().await;
    archive.document("There.pdf").await;
    archive.files.write(Folder::Originals, "Rent.pdf", "old");
    let mut file = archive.noted(Folder::Originals, "Rent.pdf");
    file["begun"] = file["identity"].clone();
    archive.note(5, &json!({ "files": [file] })).await;
    let path = archive.files.path(Folder::Originals, "Rent.pdf");
    fs::remove_file(&path).unwrap();
    fs::write(&path, "the file of another program").unwrap();
    let log = Log::start();
    archive.files.trash(&archive.test.archive).finish().await;
    assert!(path.exists());
    assert_eq!(
        log.lines("is not the file of the removed document").len(),
        1
    );
    assert!(archive.notes().await.is_empty());
}

#[tokio::test]
async fn a_file_that_another_document_has_now_stays() {
    let archive = Archive::new().await;
    let document = archive.document("Rent.pdf").await;
    let file = archive.noted(Folder::Originals, "Rent.pdf");
    archive.note(77, &json!({ "files": [file] })).await;
    // Without a stored path, the name comes from the number.
    let default = archive.document("0000002.pdf").await;
    assert_eq!(default, 2);
    archive
        .test
        .sql(
            "UPDATE depaper_document_files SET original_path = NULL, original_path_key = 0 \
             WHERE id = 2",
        )
        .await;
    let file = archive.noted(Folder::Originals, "0000002.pdf");
    archive.note(78, &json!({ "files": [file] })).await;
    // The document itself is there again, after an older database came back.
    let back = archive.document("Back.pdf").await;
    let file = archive.noted(Folder::ArchiveFiles, "0000003.pdf");
    // No row names a thumbnail, so only the number of the version protects it.
    let thumbnail = archive.noted(Folder::Thumbnails, "0000003.webp");
    archive
        .note(back, &json!({ "files": [file, thumbnail] }))
        .await;
    let before = archive.files.stored();
    archive.files.trash(&archive.test.archive).finish().await;
    assert_eq!(archive.files.stored(), before);
    assert!(archive.notes().await.is_empty());
    assert!(archive.get(document).await.is_ok());
}

/// `Rent.pdf` and `rent.pdf` can be one file. If one of them is missing, nobody
/// can say it.
#[tokio::test]
async fn a_file_in_doubt_waits_until_that_is_clear() {
    let archive = Archive::new().await;
    let gone = archive.document("rent.pdf").await;
    let there = archive.document("There.pdf").await;
    let name = async |path: &str| {
        let values = PathColumn::Original.values(Some(path)).into_iter();
        let update = Query::update()
            .table(Alias::new("depaper_document_files"))
            .values(values.map(|(column, value)| (Alias::new(column), value.into())))
            .and_where(Expr::col(Alias::new("id")).eq(there))
            .take();
        let mut connection = archive.test.database.connection().await.unwrap();
        connection.execute(&update).await.unwrap();
    };
    name("Rent.pdf").await;
    archive.delete(gone).await;
    let trash = archive.files.trash(&archive.test.archive);
    let log = Log::start();
    archive.empty(&trash).await;
    assert_eq!(log.lines("almost the same name").len(), 1);
    let original = archive.files.path(Folder::Originals, "rent.pdf");
    assert!(original.exists());
    let notes = archive.notes().await;
    assert_eq!(notes[0].1["files"].as_array().unwrap().len(), 1);

    name("There.pdf").await;
    trash.finish().await;
    assert!(!original.exists());
    assert_eq!(archive.files.stored(), stored(there, "There.pdf"));
    assert!(archive.notes().await.is_empty());
}

#[tokio::test]
async fn a_file_that_the_old_database_names_waits() {
    let archive = Archive::new().await;
    archive.have_old_database().await;
    let document = archive.document("2024/Rent.pdf").await;
    let there = archive.document("There.pdf").await;
    archive.delete(document).await;
    let old = OldDatabase::default();
    let archive_file = format!("{document:07}.pdf");
    old.names(&[
        (Folder::Originals, "2024/Rent.pdf"),
        (Folder::ArchiveFiles, &archive_file),
    ]);
    let trash = archive
        .files
        .trash_beside(&archive.test.archive, old.question());
    let log = Log::start();
    archive.empty(&trash).await;
    let [archive_name, _, original] = stored(document, "2024/Rent.pdf");
    let mut expected: Vec<_> = stored(there, "There.pdf").into();
    expected.extend([archive_name, original]);
    expected.sort();
    // The thumbnail of Depaper is unknown to the old installation.
    assert_eq!(archive.files.stored(), expected);
    assert_eq!(log.lines("the old database still names it").len(), 2);
    let notes = archive.notes().await;
    assert_eq!(notes[0].1["files"].as_array().unwrap().len(), 2);

    // Later runs do not repeat the names.
    let log = Log::start();
    trash.finish().await;
    assert!(log.lines("Rent.pdf").is_empty());
    assert_eq!(log.lines("old-database report").len(), 1);
    assert_eq!(archive.files.stored(), expected);

    old.names(&[]);
    trash.finish().await;
    assert_eq!(archive.files.stored(), stored(there, "There.pdf"));
    assert!(archive.notes().await.is_empty());
}

/// The old database can be slow. The question about its names must not take a
/// connection from the other work.
#[tokio::test]
async fn the_question_for_old_names_holds_no_connection() {
    let archive = Archive::new().await;
    archive.have_old_database().await;
    let document = archive.document("Rent.pdf").await;
    archive.delete(document).await;
    let database = archive.test.database.clone();
    let question = OldFiles::new(move |_| {
        let database = database.clone();
        async move {
            let mut all = Vec::new();
            for _ in 0..database.most_connections() {
                let connection = timeout(Duration::from_secs(5), database.connection()).await;
                all.push(connection.map_err(|_| "a connection is in use")?);
            }
            Ok(Vec::new())
        }
    });
    let trash = archive.files.trash_beside(&archive.test.archive, question);
    archive.empty(&trash).await;
    assert!(
        archive
            .files
            .stored()
            .iter()
            .all(|name| name.ends_with('/'))
    );
    assert!(archive.notes().await.is_empty());
}

/// An administrator has moved the media folder. Some disks have one file for two
/// names of the old installation, and others have two.
#[tokio::test]
async fn an_old_name_in_other_letters_keeps_a_file_without_its_own() {
    let archive = Archive::new().await;
    archive.have_old_database().await;
    let document = archive.document("Rent.pdf").await;
    archive.document("There.pdf").await;
    archive.delete(document).await;
    let old = OldDatabase::default();
    old.names(&[(Folder::Originals, "RENT.pdf")]);
    let trash = archive
        .files
        .trash_beside(&archive.test.archive, old.question());
    archive.empty(&trash).await;
    let path = archive.files.path(Folder::Originals, "Rent.pdf");
    assert!(path.exists());
    let other = archive.files.path(Folder::Originals, "RENT.pdf");
    if other.exists() {
        // This disk has only one file for both.
        return;
    }
    fs::write(&other, "the other one").unwrap();
    trash.finish().await;
    assert!(!path.exists());
    assert_eq!(fs::read_to_string(&other).unwrap(), "the other one");
}

/// Nobody knows what the old installation needs.
#[tokio::test]
async fn an_old_database_without_an_answer_keeps_every_file() {
    let archive = Archive::new().await;
    archive.have_old_database().await;
    let document = archive.document("Rent.pdf").await;
    archive.delete(document).await;
    let old = OldDatabase::default();
    let log = Log::start();
    archive
        .empty(&archive.files.trash(&archive.test.archive))
        .await;
    assert_eq!(log.lines("cannot ask the old database").len(), 1);
    let trash = archive
        .files
        .trash_beside(&archive.test.archive, old.question());
    let log = Log::start();
    trash.finish().await;
    assert_eq!(log.lines("it is locked").len(), 1);
    assert_eq!(archive.files.stored(), stored(document, "Rent.pdf"));
    assert_eq!(archive.notes().await.len(), 1);
    old.names(&[]);
    trash.finish().await;
    assert!(archive.notes().await.is_empty());
}

/// Somebody has changed files by hand. Or the old installation has given a place
/// to another document since the takeover, and has forgotten it again.
#[tokio::test]
async fn only_known_files_go() {
    for has_old_database in [false, true] {
        let archive = Archive::new().await;
        let old = OldDatabase::default();
        old.names(&[]);
        if has_old_database {
            archive.have_old_database().await;
        }
        let copied = archive.document("Copied.pdf").await;
        let changed = archive.document("Changed.pdf").await;
        let lost = archive.document("Lost.pdf").await;
        let missing = archive.document("Missing.pdf").await;
        let unknown = archive.document("Unknown.pdf").await;
        let path = archive.files.path(Folder::Originals, "Changed.pdf");
        fs::write(path, "of another document").unwrap();
        // The same content from a backup.
        let before = archive.identity("Copied.pdf");
        archive.copy_again(Folder::Originals, "Copied.pdf");
        assert_ne!(archive.identity("Copied.pdf"), before);
        fs::remove_file(archive.files.path(Folder::Originals, "Missing.pdf")).unwrap();
        let archive_file = format!("{unknown:07}.pdf");
        archive.copy_again(Folder::ArchiveFiles, &archive_file);
        for (value, id) in [
            ("lost_files = 'original'", lost),
            ("lost_files = 'original'", missing),
            ("archive_checksum = NULL", unknown),
        ] {
            let update = format!("UPDATE depaper_document_files SET {value} WHERE id = {id}");
            archive.test.sql(&update).await;
        }
        for document in [copied, changed, lost, missing, unknown] {
            archive.delete(document).await;
        }
        let trash = archive
            .files
            .trash_beside(&archive.test.archive, old.question());
        let log = Log::start();
        archive.empty(&trash).await;
        let archive_file = format!("archive/{archive_file}");
        let expected = [
            &*archive_file,
            "depaper-thumbnails/",
            "originals/Changed.pdf",
            "originals/Lost.pdf",
        ];
        assert_eq!(archive.files.stored(), expected);
        let lines = log.lines("is not the file of the removed document");
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("Changed.pdf"));
        assert!(lines[1].contains(&archive_file));
        // Nothing is at the place of the missing file, so nothing stays there.
        let lines = log.lines("was lost or replaced before");
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("originals/Lost.pdf"), "{lines:?}");
        assert!(log.lines("Missing.pdf").is_empty());
        // The first original was the right one.
        assert!(log.lines("another archive").is_empty());
        assert!(archive.notes().await.is_empty());
    }
}

impl Archive {
    /// Moves more documents to the trash than one transaction removes. The first
    /// and the last one have files. Returns all of them, and the last one.
    async fn more_than_one_portion(&self) -> (Vec<i64>, i64) {
        let mut documents = vec![self.document("First.pdf").await];
        for _ in 0..200 {
            let document = NewDocument::default().insert(&self.test.database).await;
            documents.push(document);
        }
        let last = self.document("Last.pdf").await;
        documents.push(last);
        for document in &documents {
            self.delete(*document).await;
        }
        (documents, last)
    }

    /// Puts a file with the same content at the place of this one.
    fn copy_again(&self, folder: Folder, name: &str) {
        let path = self.files.path(folder, name);
        let copy = path.with_extension("new");
        fs::write(&copy, fs::read(&path).unwrap()).unwrap();
        fs::rename(copy, path).unwrap();
    }

    async fn get(&self, document: i64) -> Result<Document, Error> {
        let (archive, system) = (&self.test.archive, &self.test.system);
        let found = archive.get::<Document>(system, document, false).await;
        found.map(|found| found.object)
    }
}
