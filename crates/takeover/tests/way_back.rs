//! A start after paperless-ngx v3.6.3 has worked in the same media folder
//! again. docs/decisions/takeover.md says what each program can do to the
//! files of the other one.

mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use common::{Installation, Log, open_sqlite, sorted};
use depaper_database::{DatabaseSettings, System};
use depaper_storage::{Folder, Identity, MediaStore};
use depaper_takeover::{Confirmed, ignore, named_files, report, take_over};
use sqlx::{Connection, Executor};

const FILES: &str = "depaper_document_files WHERE id IN (1, 2, 3, 4, 5) ORDER BY id";
const LOST: &str = "are lost: those with";
const NEW: &str = "added after the takeover";
const UNREADABLE: &str = "but cannot read it now";
const GONE: &str = "is not there anymore";
const UNKNOWN: &str = "has no note about thumbnails";

/// The path of the original and of the archive file.
async fn paths(old: &Installation) -> Vec<String> {
    old.rows("id, original_path, archive_path", FILES).await
}

/// The documents with a lost file.
async fn lost(old: &Installation) -> Vec<String> {
    let condition = "depaper_document_files WHERE lost_files IS NOT NULL ORDER BY id";
    old.rows("id, lost_files", condition).await
}

fn file(old: &Installation, folder: &str, name: &str) -> PathBuf {
    let documents = old.places.media_directory.join("documents");
    documents.join(folder).join(name)
}

fn thumbnail(old: &Installation, id: i64) -> PathBuf {
    file(old, "thumbnails", &format!("{id:07}.webp"))
}

fn write(path: &PathBuf, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// Adds the files that a real installation has besides the originals.
async fn add_other_files(old: &Installation) {
    let archived = "documents_document WHERE archive_filename IS NOT NULL";
    for name in old.old_rows("archive_filename", archived).await {
        write(&file(old, "archive", &name), &format!("archive {name}"));
    }
    for id in old.old_rows("id", "documents_document").await {
        write(&thumbnail(old, id.parse().unwrap()), &format!("page {id}"));
    }
}

/// Gives the old database the checksums that the files really have.
async fn correct_checksums(old: &Installation) {
    for (folder, path, column) in [
        (Folder::Originals, "filename", "checksum"),
        (Folder::ArchiveFiles, "archive_filename", "archive_checksum"),
    ] {
        let named = format!("documents_document WHERE {path} IS NOT NULL");
        for row in old.old_rows(&format!("id, {path}"), &named).await {
            let (id, name) = row.split_once('|').unwrap();
            let folder_path = old.places.media_directory.join(folder.path());
            if folder_path.join(name).exists() {
                let checksum = checksum(old, folder, name);
                old.run_old(&format!(
                    "UPDATE documents_document SET {column} = '{checksum}' WHERE id = {id}"
                ))
                .await;
            }
        }
    }
}

/// Copies all files to another place, with a new number and a new time.
fn copy_media(old: &Installation) {
    let media = &old.places.media_directory;
    let (documents, copy) = (media.join("documents"), media.join("copy"));
    let copied = Command::new("cp")
        .arg("-R")
        .args([&documents, &copy])
        .status();
    assert!(copied.unwrap().success());
    fs::remove_dir_all(&documents).unwrap();
    fs::rename(&copy, &documents).unwrap();
}

fn checksum(old: &Installation, folder: Folder, name: &str) -> String {
    let media = MediaStore::find(&old.places.media_directory).unwrap();
    media.checksum(folder, name).unwrap().sha256
}

/// Renames the original of a document as v3.6.3 does it after a new title.
async fn rename(old: &Installation, id: i64, from: &str, to: &str) {
    fs::rename(old.original(from), old.original(to)).unwrap();
    // The value that was there before can still be the one of another document.
    old.run_old(&format!(
        "UPDATE documents_document SET filename = '{to}' WHERE id = {id}"
    ))
    .await;
}

/// Gives the original of a document a second name, as Depaper does it, and leaves
/// the old one to paperless-ngx.
async fn give_name(old: &Installation, id: i64, from: &str, to: &str) {
    let new = old.original(to);
    fs::create_dir_all(new.parent().unwrap()).unwrap();
    fs::hard_link(old.original(from), &new).unwrap();
    let mut names = old_names(old, id).await;
    names.push(from.into());
    let names = names
        .iter()
        .map(|path| serde_json::json!({"version": id, "part": "original", "path": path}));
    let names = serde_json::Value::from_iter(names);
    for sql in [
        format!(
            "UPDATE depaper_document_files SET original_path = '{to}', original_path_key = NULL \
             WHERE id = {id}"
        ),
        format!("DELETE FROM depaper_unfinished_moves WHERE document_id = {id}"),
        format!(
            "INSERT INTO depaper_unfinished_moves (document_id, old_names) VALUES ({id}, '{names}')"
        ),
    ] {
        old.test.run_sql(&sql).await;
    }
}

/// The names of the original that Depaper has noted beside its path.
async fn old_names(old: &Installation, id: i64) -> Vec<String> {
    let notes = format!("depaper_unfinished_moves WHERE document_id = {id}");
    let notes = old.rows("old_names", &notes).await;
    let notes = notes
        .iter()
        .flat_map(|note| serde_json::from_str::<Vec<serde_json::Value>>(note).unwrap());
    notes
        .map(|name| name["path"].as_str().unwrap().to_owned())
        .collect()
}

/// Adds a document that belongs to somebody else, with its own thumbnail.
async fn add(old: &Installation, id: i64, name: &str) {
    old.run_old(&format!(
        "INSERT INTO documents_document (id, title, content, mime_type, checksum, created, \
         modified, added, filename) VALUES ({id}, 'New', '', 'text/plain', 'new {id}', \
         '2099-12-23', '2099-12-23 10:00:00', '2099-12-23 10:00:{:02}', '{name}')",
        id % 60
    ))
    .await;
    assert!(!old.original(name).exists());
    write(&old.original(name), &format!("of somebody else {id}"));
    write(&thumbnail(old, id), &format!("page of somebody else {id}"));
}

/// Removes a row, as an empty or an older database does not have it.
async fn forget(old: &Installation, condition: &str) {
    if old.places.database.system() == System::Postgres {
        old.drop_foreign_keys().await;
    }
    old.run_old(&format!("DELETE FROM documents_document WHERE {condition}"))
        .await;
}

/// Deletes a document from the trash.
async fn delete(old: &Installation, id: i64, name: &str) {
    fs::remove_file(old.original(name)).unwrap();
    let _ = fs::remove_file(thumbnail(old, id));
    forget(old, &format!("id = {id}")).await;
}

/// The media folder of a new or a restored installation.
fn empty_media(old: &Installation) {
    let documents = old.places.media_directory.join("documents");
    fs::remove_dir_all(&documents).unwrap();
    fs::create_dir_all(documents.join("originals")).unwrap();
}

async fn start(old: &Installation) -> Log {
    let log = Log::start();
    old.start().await.unwrap().close().await;
    log
}

const TEXT: &str = "1999/A text.txt";
const WORKFLOW: &str = "archive/Äcme & Söhne/by workflow.txt";

on_both_systems! {
    async fn a_start_without_a_way_back_changes_nothing(old: Installation) {
        add_other_files(&old).await;
        start(&old).await;
        let before = old.content().await;
        let log = start(&old).await;
        assert!(old.content().await == before);
        assert_eq!(log.lines("paperless-ngx has"), [""; 0]);
        assert_eq!(log.lines(NEW), [""; 0]);
    }

    async fn renamed_files_are_found_again(old: Installation) {
        add_other_files(&old).await;
        start(&old).await;
        let before = paths(&old).await;
        let old_before = old.old_content().await;
        // Two documents change their places, and one goes to a free one.
        rename(&old, 3, TEXT, "between").await;
        rename(&old, 5, WORKFLOW, TEXT).await;
        rename(&old, 3, "between", WORKFLOW).await;
        fs::rename(file(&old, "archive", "archive/none/Picture.pdf"), file(&old, "archive", "Picture 2.pdf")).unwrap();
        old.run_old("UPDATE documents_document SET archive_filename = 'Picture 2.pdf' WHERE id = 2").await;
        // A new title changes the names of both files of a document.
        rename(&old, 2, "archive/none/Picture.png", "Picture 2.png").await;
        let log = start(&old).await;
        let after = paths(&old).await;
        assert_eq!(after[0], before[0]);
        assert_eq!(after[1], before[1].replace("archive/none/Picture.", "Picture 2."));
        assert_eq!(after[2], before[2].replace(TEXT, WORKFLOW));
        assert_eq!(after[4], before[4].replace(WORKFLOW, TEXT));
        let lines = log.lines("has renamed files of the documents and versions with the IDs 2, 3, 5 ");
        assert_eq!(lines.len(), 1);
        assert_eq!(log.lines(LOST), [""; 0]);
        assert!(old.old_content().await != old_before);
        // The readers of these documents may not know the new titles.
        let followed = "depaper_document_files WHERE has_followed_path ORDER BY id";
        assert_eq!(old.rows("id", followed).await, ["2", "3", "5"]);

        let log = start(&old).await;
        assert_eq!(paths(&old).await, after);
        assert_eq!(log.lines("renamed"), [""; 0]);
    }

    /// Depaper gives a file a second name, and paperless-ngx keeps the first one.
    async fn a_file_keeps_the_name_that_depaper_has_given(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        let new = file(&old, "originals", "2024/New.txt");
        fs::create_dir_all(new.parent().unwrap()).unwrap();
        fs::hard_link(old.original(TEXT), &new).unwrap();
        let moved = "UPDATE depaper_document_files SET original_path = '2024/New.txt', \
                     original_path_key = NULL WHERE id = 3";
        old.test.run_sql(moved).await;
        let note = |paths: &[&str]| {
            let names = paths.iter().map(|path| format!(
                r#"{{"version":3,"part":"original","path":"{path}"}}"#
            ));
            format!("[{}]", names.collect::<Vec<_>>().join(","))
        };
        old.test.run_sql(&format!(
            "INSERT INTO depaper_unfinished_moves (document_id, old_names) VALUES (3, '{}')",
            note(&[TEXT])
        )).await;
        let names = async || old.rows("old_names", "depaper_unfinished_moves").await;
        let expected = paths(&old).await;
        assert!(expected[2].contains("2024/New.txt"));
        let text = report(&old.places).await.unwrap();
        let line = format!("  3: {:?} is now {new:?}\n", old.original(TEXT));
        assert!(text.contains(&line), "{text}");

        // A restored backup has two files in place of the two names.
        for is_restored in [false, true] {
            if is_restored {
                copy_media(&old);
            }
            let log = start(&old).await;
            assert_eq!(log.lines("renamed"), [""; 0]);
            assert_eq!(paths(&old).await, expected);
            assert_eq!(names().await, [note(&[TEXT])]);
        }

        // After a way back, paperless-ngx renames its file.
        fs::remove_file(old.original(TEXT)).unwrap();
        fs::hard_link(&new, old.original(TEXT)).unwrap();
        rename(&old, 3, TEXT, "Later.txt").await;
        for _ in 0..2 {
            start(&old).await;
            assert_eq!(paths(&old).await, expected);
            assert_eq!(names().await, [note(&[TEXT, "Later.txt"])]);
        }
        assert_eq!(lost(&old).await, [""; 0]);
        let followed = "depaper_document_files WHERE has_followed_path";
        assert_eq!(old.rows("id", followed).await, [""; 0]);

        // Without the data of Depaper, nobody would know the new name.
        assert!(new.exists());
        let confirmed = Confirmed { delete_depaper_data: true, delete_changes_since_takeover: true };
        take_over(&old.places, confirmed).await.unwrap();
        assert!(!new.exists() && old.original("Later.txt").exists());
    }

    /// The two names are two files in a copy of the folder, for example in a
    /// restored backup. Then only the old database can say which one is right, and
    /// Depaper must not forget the name that it has given.
    async fn a_name_of_depaper_is_known_until_the_document_is_gone(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        give_name(&old, 3, TEXT, "2024/New.txt").await;
        let mut known = vec![TEXT.to_owned()];
        let (mut path, mut old_path) = ("2024/New.txt".to_owned(), TEXT);
        // The second way back has another name to remember.
        for name in ["Later.txt", "Last.txt"] {
            copy_media(&old);
            rename(&old, 3, old_path, name).await;
            known.push(std::mem::replace(&mut path, name.into()));
            old_path = name;
            for _ in 0..2 {
                start(&old).await;
                assert!(paths(&old).await[2].starts_with(&format!("3|{path}|")));
                assert_eq!(old_names(&old, 3).await, known);
            }
            assert_eq!(lost(&old).await, [""; 0]);
            // Depaper moves it again before the next way back.
            let moved = format!("2025/{name}");
            give_name(&old, 3, name, &moved).await;
            known.push(name.into());
            path = moved;
        }

        // paperless-ngx deletes the document, and the last file of Depaper is
        // lost. The one before is still there.
        copy_media(&old);
        delete(&old, 3, old_path).await;
        fs::remove_file(old.original(&path)).unwrap();
        start(&old).await;
        let found = paths(&old).await[2].clone();
        assert_eq!(lost(&old).await, ["3|thumbnail"]);
        let mut names = known.iter();
        assert!(names.any(|name| found.starts_with(&format!("3|{name}|"))), "{found}");
        assert_eq!(old_names(&old, 3).await, known);
    }

    /// Without the name of Depaper, the files of such a document would be gone.
    async fn a_document_that_only_depaper_has_is_named(old: Installation) {
        const GONE_THERE: &str = "from the takeover anymore";
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        for (id, from) in [(3, TEXT), (5, WORKFLOW)] {
            give_name(&old, id, from, &format!("2024/New {id}.txt")).await;
        }
        assert_eq!(start(&old).await.lines(GONE_THERE), [""; 0]);
        let before = paths(&old).await;
        delete(&old, 3, TEXT).await;
        let log = start(&old).await;
        let lines = log.lines(GONE_THERE);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains(": those with the ID 3. "), "{lines:?}");
        assert!(lines[0].contains("documents/originals/2024/New 3.txt\". Their"), "{lines:?}");
        // paperless-ngx has deleted the thumbnail, and this is no news.
        assert_eq!(lost(&old).await, ["3|thumbnail"]);
        assert_eq!(log.lines(LOST), [""; 0]);
        assert_eq!(paths(&old).await, before);
        assert_eq!(start(&old).await.lines(GONE_THERE), [""; 0]);
        let text = report(&old.places).await.unwrap();
        let (_, list) = text.split_once("does not have these documents").unwrap();
        assert!(list.contains("empty the trash:\n  document 3, original: \""), "{text}");
        assert!(!list.contains("  document 5"), "{text}");

        // Nobody would know this file after a new takeover.
        let confirmed = Confirmed { delete_depaper_data: true, delete_changes_since_takeover: true };
        let log = Log::start();
        take_over(&old.places, confirmed).await.unwrap();
        assert!(old.original("2024/New 3.txt").exists());
        assert!(!old.original("2024/New 5.txt").exists());
        let lines = log.lines("Depaper does not know it anymore");
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("2024/New 3.txt"), "{lines:?}");
    }

    /// paperless-ngx does not know the names of Depaper, and can give one of them
    /// to a new document.
    async fn a_name_of_depaper_can_go_to_a_new_document(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        give_name(&old, 3, TEXT, "2024/New.txt").await;
        fs::remove_file(old.original("2024/New.txt")).unwrap();
        add(&old, 700, "2024/New.txt").await;
        for _ in 0..2 {
            start(&old).await;
            assert!(paths(&old).await[2].starts_with(&format!("3|{TEXT}|")));
            // Nothing says that the other file is one of this document.
            assert_eq!(old_names(&old, 3).await, [TEXT]);
            assert_eq!(lost(&old).await, [""; 0]);
        }
    }

    /// Depaper was stopped while a file had only its new name.
    async fn a_file_on_its_way_is_not_lost(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        old.run_old("ALTER TABLE documents_document RENAME TO away").await;
        fs::rename(old.original(TEXT), old.original("New.txt")).unwrap();
        old.test.run_sql(&format!(
            r#"INSERT INTO depaper_unfinished_moves (document_id, note) VALUES (3, '{{"files":[
               {{"version":3,"part":"original","from":"{TEXT}","to":"New.txt","identity":"1"}}]}}')"#
        )).await;
        start(&old).await;
        assert_eq!(lost(&old).await, [""; 0]);
        old.test.run_sql("DELETE FROM depaper_unfinished_moves").await;
        old.test.run_sql("UPDATE depaper_installation SET old_installation_seen = ''").await;
        start(&old).await;
        assert_eq!(lost(&old).await, ["3|original"]);
    }

    /// Depaper was stopped after it had read a document again: the new thumbnail is at
    /// the place of the old one, and only the note says so.
    async fn a_new_thumbnail_is_not_a_lost_one(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        old.run_old("ALTER TABLE documents_document RENAME TO away").await;
        old.test.run_sql("UPDATE depaper_document_files SET has_own_thumbnail = TRUE WHERE id = 1").await;
        write(&file(&old, "depaper-thumbnails", "0000001.webp"), "the new page");
        let checksum = checksum(&old, Folder::Thumbnails, "0000001.webp");
        let note = format!(
            r#"{{"files":[],"renewal":{{"thumbnail":{{"identity":"1","checksum":"{checksum}"}}}}}}"#
        );
        old.test.run_sql(&format!(
            "INSERT INTO depaper_unfinished_removals (file_id, note) VALUES (1, '{note}')"
        )).await;
        start(&old).await;
        assert_eq!(lost(&old).await, [""; 0]);
        old.test.run_sql("DELETE FROM depaper_unfinished_removals").await;
        old.test.run_sql("UPDATE depaper_installation SET old_installation_seen = ''").await;
        start(&old).await;
        assert_eq!(lost(&old).await, ["1|thumbnail"]);
    }

    /// The file at the old place belongs to somebody else now.
    async fn a_place_with_another_document_is_not_used(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        let before = paths(&old).await;
        delete(&old, 5, WORKFLOW).await;
        // The archive file of a new document, whose original is elsewhere.
        old.run_old("UPDATE documents_document SET archive_filename = NULL WHERE id = 2").await;
        write(&file(&old, "archive", "archive/none/Picture.pdf"), "of somebody else");
        add(&old, 100, WORKFLOW).await;
        add(&old, 101, "other.txt").await;
        old.run_old("UPDATE documents_document SET archive_filename = 'archive/none/Picture.pdf' WHERE id = 101").await;
        let files = || [WORKFLOW, "other.txt"].map(|name| fs::read(old.original(name)).unwrap());
        let contents = files();
        for _ in 0..2 {
            let log = start(&old).await;
            assert_eq!(paths(&old).await, before);
            assert_eq!(lost(&old).await, ["2|archive", "5|original,thumbnail"]);
            let lines = log.lines(LOST);
            assert_eq!(lines.len(), 1);
            for text in [
                "files of 2 documents and versions are lost: those with the IDs 2, 5. ",
                "documents/archive/archive/none/Picture.pdf\", \"",
                "\"depaper old-database report\"",
                "--delete-changes-since-takeover",
                "removes all documents that were added in Depaper",
            ] {
                assert!(lines[0].contains(text), "{lines:?}");
            }
        }
        assert_eq!(files(), contents);

        // The other documents go, but only the right file ends the loss. The
        // next start finds it, also when paperless-ngx has not worked.
        forget(&old, "id >= 100").await;
        start(&old).await;
        assert_eq!(lost(&old).await, ["2|archive", "5|original,thumbnail"]);
        write(&old.original(WORKFLOW), WORKFLOW);
        start(&old).await;
        assert_eq!(paths(&old).await, before);
        assert_eq!(lost(&old).await, ["2|archive", "5|thumbnail"]);
        write(&thumbnail(&old, 5), "page 5");
        start(&old).await;
        assert_eq!(lost(&old).await, ["2|archive"]);
    }

    /// v3.6.3 worked with another database and the same media folder. The one
    /// that Depaper knows says that nothing has changed.
    async fn a_file_of_another_installation_is_not_used(old: Installation) {
        add_other_files(&old).await;
        old.run_old("UPDATE documents_document SET archive_checksum = NULL").await;
        start(&old).await;
        // The takeover has seen the right archive file.
        let archive = "archive/none/Picture.pdf";
        let checksum = checksum(&old, Folder::ArchiveFiles, archive);
        let noted = "depaper_document_files WHERE id = 2";
        assert_eq!(old.rows("archive_checksum", noted).await, [checksum]);

        write(&file(&old, "archive", archive), "a private bill");
        write(&thumbnail(&old, 5), "a private page");
        write(&thumbnail(&old, 100), "a new document");
        for _ in 0..2 {
            let log = start(&old).await;
            assert_eq!(lost(&old).await, ["2|archive", "5|thumbnail"]);
            assert_eq!(log.lines(LOST).len(), 1);
        }
    }

    /// The export of v3.6.3 cuts the times after the milliseconds, and the
    /// import writes all files again.
    async fn an_export_and_an_import_lose_nothing(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        old.run_old("UPDATE documents_document SET added = '2026-12-23 10:00:37.002702'").await;
        start(&old).await;
        let before = paths(&old).await;
        old.run_old("UPDATE documents_document SET added = '2026-12-23 10:00:37.002000'").await;
        for is_new_folder in [false, true] {
            if is_new_folder {
                copy_media(&old);
            }
            let log = start(&old).await;
            assert_eq!(paths(&old).await, before);
            assert_eq!(lost(&old).await, [""; 0]);
            assert_eq!([log.lines(LOST).len(), log.lines(NEW).len()], [0, 0]);
        }
        // A new title after the import.
        rename(&old, 3, TEXT, "renamed.txt").await;
        start(&old).await;
        assert_eq!(paths(&old).await[2], before[2].replace(TEXT, "renamed.txt"));
    }

    /// Only a regular file with a content can be the right one.
    async fn a_folder_or_an_empty_thumbnail_is_a_lost_file(old: Installation) {
        add_other_files(&old).await;
        write(&thumbnail(&old, 1), "");
        let log = start(&old).await;
        // It was so before the takeover.
        assert_eq!(log.lines(LOST), [""; 0]);
        assert_eq!(lost(&old).await, ["1|thumbnail"]);

        fs::remove_file(old.original(TEXT)).unwrap();
        fs::create_dir(old.original(TEXT)).unwrap();
        fs::remove_file(old.original(WORKFLOW)).unwrap();
        symlink("/etc/hostname", old.original(WORKFLOW)).unwrap();
        write(&thumbnail(&old, 2), "");
        write(&thumbnail(&old, 100), "a new document");
        let log = start(&old).await;
        assert_eq!(lost(&old).await, ["1|thumbnail", "2|thumbnail", "3|original", "5|original"]);
        assert!(log.lines(LOST)[0].contains("with the IDs 2, 3, 5. "));
    }

    /// A development version took the data over, and made no notes.
    async fn files_without_a_note_are_not_the_fault_of_paperless(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        old.test.run_sql("DELETE FROM depaper_file_identities;
             UPDATE depaper_installation SET old_installation_seen = NULL").await;
        let count = old.rows("count(*)", "depaper_document_files").await;
        // Also after a start that ended before its message.
        for unknown in [1, 1, 0] {
            if unknown == 0 {
                ignore(&old.places).await.unwrap();
            }
            let log = start(&old).await;
            assert_eq!([log.lines(UNKNOWN).len(), log.lines(LOST).len()], [unknown, 0]);
            let lost = lost(&old).await;
            assert_eq!(lost.len().to_string(), count[0]);
            assert!(lost.iter().all(|row| row.ends_with("|thumbnail")), "{lost:?}");
        }
        assert!(report(&old.places).await.unwrap().contains("  document 1, thumbnail: "));
    }

    /// Depaper began with an empty archive, and an old installation has the same
    /// media folder. The administrator has said so, or not yet.
    async fn an_archive_beside_an_old_installation_knows_its_files(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        for (new, mark) in [(100, "NULL"), (101, "'declined'")] {
            old.test.run_sql(&format!(
                "UPDATE depaper_installation SET takeover = {mark}, old_installation_seen = NULL"
            )).await;
            let log = start(&old).await;
            assert_eq!([log.lines(LOST).len(), log.lines(NEW).len()], [0, 0]);
            let seen = "depaper_installation WHERE old_installation_seen IS NOT NULL";
            assert_eq!(old.rows("count(*)", seen).await, ["1"]);

            write(&old.original(WORKFLOW), "of the old installation");
            write(&thumbnail(&old, 5), "of the old installation");
            write(&thumbnail(&old, new), "a new document");
            let log = start(&old).await;
            assert_eq!(lost(&old).await, ["5|original,thumbnail"]);
            let lines = log.lines(LOST);
            assert!(lines.len() == 1 && !lines[0].contains("take-over"), "{lines:?}");
            let text = report(&old.places).await.unwrap();
            assert!(text.contains("  document 5, original: ") && !text.contains("Only "), "{text}");

            write(&old.original(WORKFLOW), WORKFLOW);
            write(&thumbnail(&old, 5), "page 5");
            start(&old).await;
            assert_eq!(lost(&old).await, [""; 0]);
        }
        // The mark of the user also ends the messages about lost files.
        fs::remove_file(old.original(WORKFLOW)).unwrap();
        assert_eq!(start(&old).await.lines(LOST), [""; 0], "nobody has worked there");
        fs::remove_file(thumbnail(&old, 100)).unwrap();
        assert_eq!(start(&old).await.lines(LOST).len(), 1);
        ignore(&old.places).await.unwrap();
        assert_eq!(start(&old).await.lines(LOST), [""; 0]);
        assert_eq!(lost(&old).await, ["5|original"]);
    }

    /// The old database is older than the files, and somebody has copied them.
    /// So only the content tells which file is which, and two have the same.
    async fn no_document_takes_the_place_of_an_equal_one(old: Installation) {
        add_other_files(&old).await;
        for name in [TEXT, WORKFLOW] {
            write(&old.original(name), "the same");
        }
        correct_checksums(&old).await;
        start(&old).await;
        let before = paths(&old).await;
        old.run_old(&format!(
            "UPDATE documents_document SET filename = 'older.txt' WHERE id = 5;
             UPDATE documents_document SET filename = '{WORKFLOW}' WHERE id = 3"
        )).await;
        copy_media(&old);
        start(&old).await;
        assert_eq!(paths(&old).await, before);
        assert_eq!(lost(&old).await, [""; 0]);

        // The same with files that really have these names.
        fs::rename(old.original(WORKFLOW), old.original("older.txt")).unwrap();
        fs::rename(old.original(TEXT), old.original(WORKFLOW)).unwrap();
        copy_media(&old);
        write(&thumbnail(&old, 100), "a new document");
        start(&old).await;
        let after = paths(&old).await;
        assert_eq!(after[2], before[2].replace(TEXT, WORKFLOW));
        assert_eq!(after[4], before[4].replace(WORKFLOW, "older.txt"));
        assert_eq!(lost(&old).await, [""; 0]);
    }

    /// A number after the takeover means two documents. The one of Depaper has
    /// lost its file, and the name was free for the other one.
    async fn the_same_number_is_not_the_same_document(old: Installation) {
        start(&old).await;
        let last = old.rows("takeover_last_document_id + 1", "depaper_installation").await;
        let id: i64 = last[0].parse().unwrap();
        let name = format!("{id:07}.txt");
        write(&old.original(&name), "of Depaper");
        let picture = file(&old, "depaper-thumbnails", &format!("{id:07}.webp"));
        write(&picture, "page of Depaper");
        let checksum = checksum(&old, Folder::Originals, &name);
        old.test.run_sql(&format!(
            "INSERT INTO depaper_documents (id, title, title_fold, title_sort, created, added_at, \
             modified_at, current_file_id, last_version_number) \
             VALUES ({id}, 'New', 'new', 'new', '2026-12-22', 0, 0, {id}, 0);
             INSERT INTO depaper_document_files (id, document_id, version_number, added_at, \
             mime_type, checksum, has_own_thumbnail) \
             VALUES ({id}, {id}, 0, 0, 'text/plain', '{checksum}', true);
             INSERT INTO depaper_file_identities (file_id, thumbnail) VALUES ({id}, '{}')",
            Identity::of(&fs::metadata(&picture).unwrap()).as_str()
        )).await;
        let mine = format!("depaper_document_files WHERE id = {id}");
        assert_eq!(start(&old).await.lines(LOST), [""; 0]);
        assert_eq!(old.rows("lost_files", &mine).await, ["-"]);

        fs::remove_file(old.original(&name)).unwrap();
        add(&old, id, &name).await;
        let log = start(&old).await;
        assert_eq!([log.lines(LOST).len(), log.lines(NEW).len()], [1, 1]);
        // Its thumbnail is in the folder of Depaper.
        assert_eq!(old.rows("lost_files", &mine).await, ["original"]);
        // The readers of the document may see this content.
        write(&old.original(&name), "of Depaper");
        let log = start(&old).await;
        assert_eq!([log.lines(LOST).len(), log.lines(NEW).len()], [0, 1]);
        assert_eq!(old.rows("lost_files", &mine).await, ["-"]);
    }

    /// One document is gone, and another one has got its name. The database has
    /// a path only once, so the lost document gives it up.
    async fn a_name_goes_from_one_document_to_another(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        let before = paths(&old).await;
        delete(&old, 5, WORKFLOW).await;
        rename(&old, 3, TEXT, WORKFLOW).await;
        let after = async |old: &Installation| {
            let after = paths(old).await;
            assert_eq!(after[2], before[2].replace(TEXT, WORKFLOW));
            assert_eq!(after[4], before[4].replace(WORKFLOW, "0000005.txt"));
            assert_eq!(lost(old).await, ["5|original,thumbnail"]);
        };
        let log = start(&old).await;
        after(&old).await;
        assert_eq!(log.lines(LOST).len(), 1);
        assert!(log.lines(LOST)[0].contains("the ID 5. "));
        assert_eq!(log.lines("has renamed files of the documents and versions with the ID 3 ").len(), 1);
        assert_eq!(log.lines(UNREADABLE), [""; 0]);
        start(&old).await;
        after(&old).await;
        // The administrator needs the old name to find the file in a backup.
        let text = report(&old.places).await.unwrap();
        let line = text.lines().find(|line| line.starts_with("  document 5, original: "));
        let line = line.unwrap();
        let (place, old_place) = line.split_once(". It was ").unwrap();
        assert!(place.ends_with("documents/originals/0000005.txt\""), "{line}");
        assert!(old_place.contains(&format!("documents/originals/{WORKFLOW}\" before")), "{line}");
        write(&old.original("0000005.txt"), WORKFLOW);
        start(&old).await;
        assert_eq!(lost(&old).await, ["5|thumbnail"]);
        assert!(!report(&old.places).await.unwrap().contains(WORKFLOW));
    }

    /// v3.6.3 gives documents with one title names with numbers, and moves all
    /// of them up when the first one goes.
    async fn only_the_deleted_one_of_three_documents_with_one_title_is_lost(old: Installation) {
        let names = ["Same.txt", "Same_01.txt", "Same_02.txt"];
        for (id, name) in (100..).zip(names) {
            add(&old, id, name).await;
        }
        start(&old).await;
        delete(&old, 100, names[0]).await;
        rename(&old, 101, names[1], names[0]).await;
        rename(&old, 102, names[2], names[1]).await;
        for _ in 0..2 {
            start(&old).await;
            let new = "depaper_document_files WHERE id >= 100 ORDER BY id";
            let found = old.rows("id, original_path, lost_files", new).await;
            assert_eq!(found, ["100|0000100.txt|original,thumbnail", "101|Same.txt|-", "102|Same_01.txt|-"]);
        }
        for (id, name) in [(101, names[0]), (102, names[1])] {
            let content = fs::read_to_string(old.original(name)).unwrap();
            assert_eq!(content, format!("of somebody else {id}"));
        }
    }

    /// Somebody started v3.6.3 with an empty database and the old files. It
    /// writes over the thumbnail of the document with the same number.
    async fn a_new_old_database_takes_no_original_away(old: Installation) {
        add_other_files(&old).await;
        start(&old).await;
        let before = paths(&old).await;
        forget(&old, "id > 0").await;
        add(&old, 1, "0000001.txt").await;
        for _ in 0..2 {
            let log = start(&old).await;
            assert_eq!(paths(&old).await, before);
            assert_eq!(lost(&old).await, ["1|thumbnail"]);
            assert_eq!(log.lines(LOST).len(), 1);
            assert!(log.lines(NEW)[0].contains("with the ID 1. "));
        }
    }

    /// The same with an empty media folder. The new document has the name of an
    /// old one.
    async fn a_new_old_database_with_a_new_media_folder_shows_nothing_private(old: Installation) {
        add_other_files(&old).await;
        start(&old).await;
        let before = old.content().await;
        forget(&old, "id > 0").await;
        empty_media(&old);
        // A folder without any original can be a volume that is not mounted.
        let log = start(&old).await;
        assert!(old.content().await == before);
        assert_eq!(log.lines(LOST), [""; 0]);

        add(&old, 1, TEXT).await;
        let log = start(&old).await;
        assert_eq!([log.lines(LOST).len(), log.lines(NEW).len()], [1, 1]);
        let count = old.rows("count(*)", "depaper_document_files").await;
        assert_eq!(lost(&old).await.len().to_string(), count[0]);
    }

    /// A backup from the time before document 5, with the files of today or
    /// with those of the backup. The next document gets the number again.
    async fn a_restored_backup_gives_a_number_to_another_document(old: Installation) {
        add_other_files(&old).await;
        start(&old).await;
        let before = paths(&old).await;
        forget(&old, "id = 5").await;
        add(&old, 5, "archive/Äcme & Söhne/by workflow_01.txt").await;
        for _ in 0..2 {
            let log = start(&old).await;
            assert_eq!(paths(&old).await, before);
            assert_eq!(lost(&old).await, ["5|thumbnail"]);
            assert!(log.lines(NEW)[0].contains("with the ID 5. "));
        }

        forget(&old, "id = 5").await;
        fs::remove_file(old.original(WORKFLOW)).unwrap();
        add(&old, 5, WORKFLOW).await;
        let log = start(&old).await;
        assert_eq!(paths(&old).await, before);
        assert_eq!(lost(&old).await, ["5|original,thumbnail"]);
        assert!(log.lines(NEW)[0].contains("with the ID 5. "));
    }

    /// v3.6.3 made the archive file again, so it has another content, and the
    /// document has a new title. The old database says that the file is right,
    /// but it says the same about a file of another installation.
    async fn a_new_archive_file_is_not_the_known_one(old: Installation) {
        add_other_files(&old).await;
        start(&old).await;
        let before = paths(&old).await;
        let (from, to) = (file(&old, "archive", "archive/none/Picture.pdf"), file(&old, "archive", "New.pdf"));
        fs::remove_file(from).unwrap();
        write(&to, "made again");
        write(&thumbnail(&old, 2), "another page");
        let checksum = checksum(&old, Folder::ArchiveFiles, "New.pdf");
        old.run_old(&format!(
            "UPDATE documents_document SET archive_filename = 'New.pdf', archive_checksum = '{checksum}' WHERE id = 2"
        )).await;
        for _ in 0..2 {
            assert_eq!(start(&old).await.lines(LOST).len(), 1);
            assert_eq!(paths(&old).await, before);
            assert_eq!(lost(&old).await, ["2|archive,thumbnail"]);
        }
    }

    /// v3.6.3 gave the name of document 3 to somebody else. Then the old data
    /// is not readable, and nobody can ask it.
    async fn old_data_that_cannot_be_read_shows_nothing_private(old: Installation) {
        add_other_files(&old).await;
        start(&old).await;
        let before = paths(&old).await;
        let seen = old.rows("old_installation_seen", "depaper_installation").await;
        rename(&old, 3, TEXT, "renamed.txt").await;
        add(&old, 100, TEXT).await;

        let mut cases: Vec<(&str, &str)> = vec![
            ("ALTER TABLE documents_document RENAME COLUMN filename TO x", "ALTER TABLE documents_document RENAME COLUMN x TO filename"),
            ("ALTER TABLE documents_document RENAME TO away", "ALTER TABLE away RENAME TO documents_document"),
            ("ALTER TABLE django_migrations RENAME TO away", "ALTER TABLE away RENAME TO django_migrations"),
        ];
        if old.places.database.system() == System::Sqlite {
            cases.extend([("damaged", ""), ("empty", ""), ("gone", "")]);
        }
        for (index, (change, back)) in cases.into_iter().enumerate() {
            let copy = old.places.data_directory.join("copy");
            let is_file = back.is_empty();
            match change {
                "damaged" => {
                    fs::rename(old.old_file(), &copy).unwrap();
                    fs::write(old.old_file(), "no database at all".repeat(1000)).unwrap();
                }
                "empty" => {
                    fs::rename(old.old_file(), &copy).unwrap();
                    fs::write(old.old_file(), "").unwrap();
                }
                "gone" => fs::rename(old.old_file(), &copy).unwrap(),
                sql => old.run_old(sql).await,
            }
            for _ in 0..2 {
                let log = start(&old).await;
                assert_eq!(paths(&old).await, before, "{change}");
                assert_eq!(lost(&old).await, ["3|original"], "{change}");
                assert_eq!(log.lines(LOST).len(), 1, "{change}");
                let is_readable = index == 0 || change == "damaged";
                let expected = if is_readable { [1, 0] } else { [0, 1] };
                assert_eq!([log.lines(UNREADABLE).len(), log.lines(GONE).len()], expected, "{change}");
            }
            if is_file {
                fs::rename(&copy, old.old_file()).unwrap();
            } else {
                old.run_old(back).await;
            }
            // The old data says where the file is now.
            assert_eq!(start(&old).await.lines(LOST), [""; 0], "{change}");
            assert_eq!(paths(&old).await[2], before[2].replace(TEXT, "renamed.txt"), "{change}");
            // Back to the state before.
            old.test.run_sql(&format!(
                "UPDATE depaper_document_files SET original_path = '{TEXT}', \
                 original_path_key = NULL WHERE id = 3;
                 UPDATE depaper_installation SET old_installation_seen = '{}'", seen[0]
            )).await;
        }
    }

    /// Most administrators remove the old data one day. Then nothing gets lost,
    /// and only the first start looks at every file.
    async fn without_the_old_data_only_the_first_start_looks_at_all_files(old: Installation) {
        add_other_files(&old).await;
        start(&old).await;
        let before = old.content().await;
        old.run_old("ALTER TABLE documents_document RENAME TO away").await;
        for _ in 0..2 {
            let log = start(&old).await;
            assert_eq!([log.lines(LOST).len(), log.lines(GONE).len()], [0, 1]);
            assert!(old.content().await == before);
        }
        write(&old.original(TEXT), "of somebody else");
        start(&old).await;
        assert!(old.content().await == before);

        // But a new thumbnail means that v3.6.3 has worked again.
        write(&thumbnail(&old, 100), "a new page");
        start(&old).await;
        assert_eq!(lost(&old).await, ["3|original"]);
    }

    /// The disk is new, and nobody has kept the times of the files.
    async fn a_copy_of_the_media_folder_loses_nothing(old: Installation) {
        add_other_files(&old).await;
        correct_checksums(&old).await;
        start(&old).await;
        let before = paths(&old).await;
        copy_media(&old);
        old.run_old("ALTER TABLE documents_document RENAME TO away").await;
        let log = start(&old).await;
        assert_eq!(lost(&old).await, [""; 0]);
        assert_eq!(log.lines(LOST), [""; 0]);
        assert_eq!(paths(&old).await, before);
        // The next look needs no checksum, because the new values are known.
        old.test.run_sql("UPDATE depaper_document_files SET checksum = 'another'").await;
        write(&thumbnail(&old, 100), "a new document");
        start(&old).await;
        assert_eq!(lost(&old).await, [""; 0]);
    }

    /// The complete lists, and the end of the messages about them.
    async fn a_known_loss_is_not_repeated(old: Installation) {
        add_other_files(&old).await;
        for id in 100..112 {
            add(&old, id, &format!("{id}.txt")).await;
        }
        start(&old).await;
        for id in 100..112 {
            delete(&old, id, &format!("{id}.txt")).await;
        }
        add(&old, 200, "200.txt").await;
        let log = start(&old).await;
        assert!(log.lines(LOST)[0].contains("108, 109 and 2 more. "));
        assert!(log.lines(LOST)[0].contains("documents/thumbnails/0000104.webp\" and 14 more. "));
        let text = report(&old.places).await.unwrap();
        for line in [
            "  document 100, original: ",
            "documents/originals/100.txt\"\n  document 100, thumbnail: ",
            "documents/thumbnails/0000111.webp\"\n",
            "\n  200\n",
        ] {
            assert!(text.contains(line), "{line} {text}");
        }

        ignore(&old.places).await.unwrap();
        for _ in 0..2 {
            let log = start(&old).await;
            assert_eq!([log.lines(LOST).len(), log.lines(NEW).len()], [0, 0]);
        }
        // The report still has them, and a new loss is news.
        assert!(report(&old.places).await.unwrap().contains("  document 111, original: "));
        delete(&old, 5, WORKFLOW).await;
        let log = start(&old).await;
        assert!(log.lines(LOST)[0].contains("the ID 5. "));
    }

    async fn new_documents_of_the_old_program_are_reported_until_a_decision(old: Installation) {
        start(&old).await;
        let before = old.content().await;
        add(&old, 100, "a.txt").await;
        for _ in 0..2 {
            let log = start(&old).await;
            let lines = log.lines(NEW);
            assert_eq!(lines.len(), 1);
            for text in [
                "has 1 document or version that",
                "with the ID 100. ",
                "upload them in Depaper",
                "--delete-changes-since-takeover",
                "removes all documents that were added in Depaper",
                "Rights and users",
                "\"depaper old-database ignore\"",
            ] {
                assert!(lines[0].contains(text), "{text}: {lines:?}");
            }
        }
        ignore(&old.places).await.unwrap();
        assert_eq!(start(&old).await.lines(NEW), [""; 0]);
        // The decision is only about the documents that were there.
        add(&old, 101, "b.txt").await;
        let lines = start(&old).await.lines(NEW);
        assert!(lines[0].contains("with the ID 101. "), "{lines:?}");
        assert!(old.content().await == before);
    }

    /// The way out that the messages name.
    async fn a_second_takeover_has_the_files_and_rights_of_the_old_program(old: Installation) {
        start(&old).await;
        delete(&old, 5, WORKFLOW).await;
        add(&old, 100, WORKFLOW).await;
        old.run_old("UPDATE documents_document SET owner_id = 4 WHERE id = 3").await;
        start(&old).await;
        let owner = "depaper_documents WHERE id = 3";
        assert_eq!(old.rows("owner_id", owner).await, ["3"]);
        let without_original = "depaper_document_files WHERE lost_files LIKE '%original%'";
        assert_eq!(old.rows("id", without_original).await, ["5"]);
        // A document that Depaper added, with its own thumbnail.
        old.test.run_sql("UPDATE depaper_document_files SET has_own_thumbnail = (id = 1);
             UPDATE depaper_installation SET last_document_id = 200, ignored_old_added_at = 9223372036854775807").await;

        let confirmed = Confirmed { delete_depaper_data: true, delete_changes_since_takeover: true };
        take_over(&old.places, confirmed).await.unwrap();
        start(&old).await;
        assert_eq!(old.rows("owner_id", owner).await, ["4"]);
        let new = "depaper_document_files WHERE id = 100";
        assert_eq!(old.rows("original_path", new).await, [WORKFLOW]);
        assert_eq!(old.rows("id", without_original).await, [""; 0]);
        let own = "depaper_document_files WHERE has_own_thumbnail";
        assert_eq!(old.rows("count(*)", own).await, ["0"]);
        assert_eq!(start(&old).await.lines("paperless-ngx"), [""; 0]);

        // Depaper has given higher numbers than paperless-ngx before.
        add(&old, 101, "b.txt").await;
        let lines = start(&old).await.lines(NEW);
        assert!(lines[0].contains("with the ID 101. "), "{lines:?}");
    }

    /// Before a file of a removed document goes, Depaper asks this.
    async fn the_old_database_names_its_files(old: Installation) {
        old.run_old("UPDATE documents_document SET filename = NULL WHERE id = 6").await;
        let originals = |names: &[&str]| -> Vec<_> {
            names.iter().map(|name| (Folder::Originals, (*name).to_owned())).collect()
        };
        let media_type = &old.old_rows("mime_type", "documents_document WHERE id = 6").await[0];
        assert_eq!(media_type, "text/plain");
        // The last one is a decomposed letter, as macOS writes it.
        let mut asked = originals(&[TEXT, "1999/a TEXT.txt", "0000006.txt", &WORKFLOW.replace('Ä', "A\u{308}")]);
        // The answer has the names of the old database.
        let named = originals(&["0000006.txt", TEXT, WORKFLOW]);
        asked.extend(originals(&["0000003.txt", "2026/Invoice 2.txt", "none.txt"]));
        // The same name in another folder is another file.
        asked.push((Folder::ArchiveFiles, TEXT.into()));
        asked.push((Folder::Thumbnails, "0000001.webp".into()));
        assert_eq!(named_files(&old.places, asked.clone()).await.unwrap(), named);
        // The number alone names a thumbnail.
        let thumbnail = |name: &str| (Folder::OldThumbnails, name.to_owned());
        let of_nobody = thumbnail("0000099.webp");
        let thumbnails = vec![thumbnail("0000001.webp"), of_nobody];
        let named = named_files(&old.places, thumbnails).await.unwrap();
        assert_eq!(named, [thumbnail("0000001.webp")]);
        let archived = "documents_document WHERE archive_filename IS NOT NULL";
        let archived = sorted(old.old_rows("archive_filename", archived).await);
        let archived: Vec<_> = archived.into_iter().map(|name| (Folder::ArchiveFiles, name)).collect();
        assert!(!archived.is_empty());
        assert_eq!(named_files(&old.places, archived.clone()).await.unwrap(), archived);

        old.run_old("ALTER TABLE documents_document RENAME TO away").await;
        assert_eq!(named_files(&old.places, asked).await.unwrap(), []);
    }

    /// Somebody who empties the trash believes that the files are gone.
    async fn the_report_names_the_files_that_wait(old: Installation) {
        start(&old).await;
        let none = report(&old.places).await.unwrap();
        assert!(!none.contains("removed for good"), "{none}");
        assert!(none.contains("the passwords of 2 mail accounts in clear text"), "{none}");
        let note = |waits: bool, name: &str| format!(
            r#"{{"files":[{{"folder":"originals","path":"{name}"}},{{"folder":"archive","path":"{name}"}}],"waits":{waits}}}"#
        );
        old.test.run_sql(&format!(
            "INSERT INTO depaper_unfinished_removals (file_id, note) VALUES (70, '{}'), (71, '{}')",
            note(true, "Waits.pdf"), note(false, "Goes.pdf")
        )).await;
        for takeover in ["'finished'", "'declined'"] {
            old.test.run_sql(&format!("UPDATE depaper_installation SET takeover = {takeover}")).await;
            let text = report(&old.places).await.unwrap();
            for folder in ["originals", "archive"] {
                let line = format!("  70: {:?}\n", file(&old, folder, "Waits.pdf"));
                assert!(text.contains(&line), "{text}");
            }
            assert!(!text.contains("Goes.pdf"), "{text}");
            assert!(!text.contains("read these documents"), "{text}");
        }
        // A document that is still there got a new archive file.
        let note = r#"{"files":[{"folder":"archive","path":"Old.pdf"}],"waits":true,"renewal":{}}"#;
        old.test.run_sql(&format!(
            "INSERT INTO depaper_unfinished_removals (file_id, note) VALUES (1, '{note}')"
        )).await;
        let text = report(&old.places).await.unwrap();
        let (removed, replaced) = text.split_once("Depaper has read these documents").unwrap();
        assert!(removed.contains("Waits.pdf") && !removed.contains("Old.pdf"), "{text}");
        assert!(replaced.contains(&format!("  1: {:?}\n", file(&old, "archive", "Old.pdf"))), "{text}");
    }

    /// The import was stopped before its files had their names, and v3.6.3 took
    /// these names for its own documents.
    async fn an_unfinished_import_does_not_own_the_files_of_old_documents(old: Installation) {
        start(&old).await;
        add(&old, 100, "0000100.txt").await;
        let note = |files: &str| format!(
            r#"{{"delete_source":false,"files":[{files}],"identity":"1","source":{{"file":"a"}}}}"#
        );
        let thumbnail = r#"["thumbnails","0000100.webp","1-2-3.4"]"#;
        let archive = r#"["archive","0000100.txt","1-2-3.4"]"#;
        let original = r#"["originals","0000100.txt","1-2-3.4"]"#;
        let before = note(&[original, archive, thumbnail].join(","));
        // Also when the user keeps the data of Depaper.
        for takeover in ["'finished'", "'declined'", "NULL"] {
            old.test.run_sql(&format!(
                "DELETE FROM depaper_unfinished_imports;
                 INSERT INTO depaper_unfinished_imports (task_id, note) VALUES (7, '{before}'), (8, '{}');
                 UPDATE depaper_installation SET takeover = {takeover}", note("")
            )).await;
            start(&old).await;
            let notes = old.rows("note", "depaper_unfinished_imports ORDER BY task_id").await;
            assert_eq!(notes, [note(&[archive, thumbnail].join(",")), note("")], "{takeover}");
        }
    }
}

/// Depaper began with an empty MariaDB database, and v3.6.3 used it later. There
/// is no takeover from MariaDB, but both programs use one media folder.
#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn an_unfinished_import_does_not_own_the_files_of_paperless_on_mariadb() {
    let old = Installation::empty(System::MariaDb).await;
    start(&old).await;
    old.test
        .run_sql(
            "CREATE TABLE django_migrations (id BIGINT PRIMARY KEY, name VARCHAR(255) NOT NULL);
         CREATE TABLE documents_document (id INT PRIMARY KEY, filename VARCHAR(1024),
             archive_filename VARCHAR(1024));
         INSERT INTO documents_document VALUES (1, '0000001.pdf', NULL), (2, NULL, 'a.pdf')",
        )
        .await;
    let note = |files: &str| format!(r#"{{"files":[{files}],"identity":"1"}}"#);
    let thumbnail = r#"["thumbnails","0000001.webp","1-2-3.4"]"#;
    let archive = r#"["archive","0000001.pdf","1-2-3.4"]"#;
    let original = r#"["originals","0000001.pdf","1-2-3.4"]"#;
    let before = note(&[original, archive, thumbnail].join(","));
    old.test
        .run_sql(&format!(
            "INSERT INTO depaper_unfinished_imports (task_id, note) VALUES (7, '{before}');
             UPDATE depaper_installation SET takeover = 'declined'"
        ))
        .await;
    old.test
        .run_sql(
            "ALTER TABLE documents_document ADD mime_type VARCHAR(256) NOT NULL DEFAULT 'image/png'",
        )
        .await;
    let files = |names: &[&str], folder| -> Vec<_> {
        names
            .iter()
            .map(|name| (folder, (*name).to_owned()))
            .collect()
    };
    let mut named = files(&["0000001.pdf", "0000002.png"], Folder::Originals);
    named.extend(files(&["a.pdf"], Folder::ArchiveFiles));
    let mut asked = files(&["0000001.PDF", "0000002.png", "a.pdf"], Folder::Originals);
    asked.extend(files(&["A.pdf"], Folder::ArchiveFiles));
    assert_eq!(named_files(&old.places, asked).await.unwrap(), named);
    // The first document has its original, and the second one has not.
    write(&old.original("0000001.txt"), "text");
    let checksum = checksum(&old, Folder::Originals, "0000001.txt");
    for id in [1, 2] {
        old.test
            .run_sql(&format!(
                "INSERT INTO depaper_documents (id, title, title_fold, title_sort, created, \
                 added_at, modified_at, current_file_id, last_version_number) \
                 VALUES ({id}, 'New', 'new', 'new', '2026-12-22', 0, 0, {id}, 0);
                 INSERT INTO depaper_document_files (id, document_id, version_number, added_at, \
                 mime_type, checksum, has_own_thumbnail) \
                 VALUES ({id}, {id}, 0, 0, 'text/plain', '{checksum}', true)"
            ))
            .await;
    }
    let log = start(&old).await;
    assert_eq!(log.lines("cannot compare"), [""; 0]);
    let notes = old.rows("note", "depaper_unfinished_imports").await;
    assert_eq!(notes, [note(&[archive, thumbnail].join(","))]);
    let expected = ["1|thumbnail", "2|original,thumbnail"];
    let lost = "depaper_document_files WHERE lost_files IS NOT NULL ORDER BY id";
    assert_eq!(old.rows("id, lost_files", lost).await, expected);
    assert_eq!([log.lines(UNKNOWN).len(), log.lines(LOST).len()], [1, 1]);
    let text = report(&old.places).await.unwrap();
    assert!(text.contains("  document 2, original: "), "{text}");
    ignore(&old.places).await.unwrap();
    let log = start(&old).await;
    assert_eq!([log.lines(UNKNOWN).len(), log.lines(LOST).len()], [0, 0]);
}

/// Another program has the old database open and lets nobody read.
#[tokio::test]
async fn a_locked_old_database_shows_nothing_private() {
    let mut old = Installation::old(System::Sqlite).await;
    add_other_files(&old).await;
    start(&old).await;
    rename(&old, 3, TEXT, "renamed.txt").await;
    add(&old, 100, TEXT).await;
    if let DatabaseSettings::Sqlite { timeout, .. } = &mut old.places.database {
        *timeout = Duration::from_millis(200);
    }
    let mut other = open_sqlite(&old.old_file()).await;
    other.execute("PRAGMA journal_mode = DELETE").await.unwrap();
    other.execute("BEGIN EXCLUSIVE").await.unwrap();
    let log = start(&old).await;
    assert_eq!(log.lines(UNREADABLE).len(), 1);
    assert_eq!(lost(&old).await, ["3|original"]);
    other.close().await.unwrap();
    start(&old).await;
    assert_eq!(lost(&old).await, [""; 0]);
}

/// On such a disk, the path that Depaper knows opens the private file of
/// another document whose name differs only in the case.
#[tokio::test]
#[ignore = "needs a disk that ignores case, run `tools/test-disks.sh mount`"]
async fn a_name_in_another_case_shows_nothing_private() {
    let disk = std::env::temp_dir().join("depaper-test-disks/any-case/media");
    assert!(disk.exists(), "run tools/test-disks.sh mount");
    let directory = tempfile::tempdir_in(disk).unwrap();
    let mut old = Installation::empty(System::Sqlite).await;
    old.places.media_directory = directory.path().into();
    old.add_old_database().await;
    add_other_files(&old).await;
    start(&old).await;
    let before = paths(&old).await;

    // One document gets a new name, and another one is deleted.
    rename(&old, 3, TEXT, "renamed.txt").await;
    add(&old, 100, "1999/a TEXT.TXT").await;
    delete(&old, 5, WORKFLOW).await;
    add(&old, 101, &WORKFLOW.to_lowercase()).await;
    for (id, name) in [(100, TEXT), (101, WORKFLOW)] {
        let content = fs::read_to_string(old.original(name)).unwrap();
        assert_eq!(content, format!("of somebody else {id}"));
    }
    for _ in 0..2 {
        start(&old).await;
        let after = paths(&old).await;
        assert_eq!(after[2], before[2].replace(TEXT, "renamed.txt"));
        assert_eq!(after[4], before[4]);
        assert_eq!(lost(&old).await, ["5|original,thumbnail"]);
    }

    // The same document with another case keeps its file.
    fs::rename(old.original("renamed.txt"), old.original("Renamed.txt")).unwrap();
    old.run_old("UPDATE documents_document SET filename = 'Renamed.txt' WHERE id = 3")
        .await;
    start(&old).await;
    assert_eq!(lost(&old).await, ["5|original,thumbnail"]);
}

/// Somebody stops a long start, for example because the port is still closed.
/// The next one does not begin again.
#[tokio::test]
async fn a_start_that_was_stopped_goes_on() {
    let old = Installation::old(System::Sqlite).await;
    for number in 1000..2200 {
        write(&old.original(&format!("{number}.txt")), "text");
    }
    old.run_old(
        "WITH RECURSIVE numbers (id) AS (SELECT 1000 UNION ALL SELECT id + 1 FROM numbers \
         WHERE id < 2199) INSERT INTO documents_document (id, title, content, mime_type, \
         checksum, created, modified, added, filename) SELECT id, 'Text', '', 'text/plain', id, \
         '2026-12-23', '2026-12-23 10:00:00', '2026-12-23 10:00:00', id || '.txt' FROM numbers",
    )
    .await;
    correct_checksums(&old).await;
    start(&old).await;
    let noted = "depaper_file_identities WHERE file_id >= 1000 ORDER BY file_id";
    let before = old.rows("original", noted).await;
    copy_media(&old);
    write(&thumbnail(&old, 1), "a new page");

    // An error in the second step.
    old.test
        .run_sql(
            "CREATE TRIGGER stop BEFORE INSERT ON depaper_file_identities \
             WHEN NEW.file_id = 2100 BEGIN SELECT RAISE(ABORT, 'stopped'); END",
        )
        .await;
    let log = Log::start();
    assert!(old.start().await.is_err());
    assert_eq!(log.lines("Depaper looks at its ").len(), 1);
    let after = old.rows("original", noted).await;
    assert!(
        before[..900]
            .iter()
            .zip(&after)
            .all(|(old, new)| old != new)
    );
    assert_eq!(before[1100..], after[1100..]);

    old.test.run_sql("DROP TRIGGER stop").await;
    start(&old).await;
    let complete = old.rows("original", noted).await;
    assert_eq!(complete[..900], after[..900]);
    assert_ne!(complete[1100..], before[1100..]);
    assert_eq!(
        old.rows(
            "id",
            "depaper_document_files WHERE lost_files LIKE '%original%'"
        )
        .await,
        [""; 0]
    );

    // All files have the same content. The first document gets the name of the
    // last one, which has another name too, but is in a later step.
    fs::rename(old.original("2199.txt"), old.original("new.txt")).unwrap();
    fs::rename(old.original("1000.txt"), old.original("2199.txt")).unwrap();
    old.run_old(
        "UPDATE documents_document SET filename = 'new.txt' WHERE id = 2199;
         UPDATE documents_document SET filename = '2199.txt' WHERE id = 1000",
    )
    .await;
    copy_media(&old);
    write(&thumbnail(&old, 1), "another page");
    start(&old).await;
    let moved = "depaper_document_files WHERE id IN (1000, 2199) ORDER BY id";
    let expected = ["1000|2199.txt", "2199|new.txt"];
    assert_eq!(old.rows("id, original_path", moved).await, expected);
    let lost = "depaper_document_files WHERE lost_files LIKE '%original%'";
    assert_eq!(old.rows("id", lost).await, [""; 0]);
}
