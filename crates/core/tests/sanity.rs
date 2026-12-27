//! The check of the stored files names what is wrong, and nothing else.

mod common;
#[path = "common/files.rs"]
mod files;
#[path = "common/log.rs"]
mod log;

use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::time::Duration;

use common::{NewDocument, NewFile, Test, TestDatabase};
use depaper_core::{Actor, FilePlace, OldFiles, Sanity, SanityReport};
use depaper_database::System;
use depaper_storage::Folder;
use files::Files;
use log::Log;
use serde_json::json;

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

    fn sanity(&self) -> Sanity {
        Sanity::new(self.test.archive.clone(), self.files.media.clone(), None)
    }

    async fn check(&self) -> SanityReport {
        self.sanity().check(|_, _| ()).await.unwrap()
    }

    /// A document with this title and its files.
    async fn document(&self, title: &str) -> i64 {
        let document = NewDocument::titled(title);
        let id = document.insert(&self.test.database).await;
        let name = format!("{title}.pdf");
        self.files.give(&self.test.database, id, &name).await;
        id
    }

    /// All problems as lines, without the folder of this test.
    async fn problems(&self) -> Vec<String> {
        lines(&self.check().await, &self.files)
    }
}

fn lines(report: &SanityReport, files: &Files) -> Vec<String> {
    let documents = report.documents.iter().flat_map(|document| {
        let lines = document.lines();
        lines.map(move |(level, text)| {
            format!(
                "{} #{} {}: {text}",
                level.name(),
                document.id,
                document.title
            )
        })
    });
    let others = report.others.iter().map(ToString::to_string);
    let root = format!("{}/", files.documents().display());
    let lines = documents.chain(others);
    // Each path is in quotes.
    let lines = lines.map(|line| line.replace(&root, "").replace('"', ""));
    lines.collect()
}

on_every_system! {
    async fn an_archive_without_damage_has_no_problem(database: TestDatabase) {
        let archive = Archive::on(database).await;
        let report = archive.check().await;
        assert!(report.is_clean() && report.checked == 0);
        // More than one question to the database gets, and names in folders.
        for number in 0..60 {
            archive.document(&format!("2024/Größe {number}")).await;
        }
        let database = &archive.test.database;
        let version = NewFile::default().insert_version(database, 1).await;
        archive.files.give(database, version, "2024/Newer.pdf").await;
        archive.test.archive.move_to_trash(&Actor::system(), 2).await.unwrap();
        let progress = RefCell::new(Vec::new());
        let show = |done, all| progress.borrow_mut().push((done, all));
        let report = archive.sanity().check(show).await.unwrap();
        assert!(report.is_clean(), "{:?}", lines(&report, &archive.files));
        assert_eq!(report.checked, 60);
        assert_eq!(*progress.borrow(), [(50, 61), (61, 61)]);
    }

    async fn each_kind_of_damage_has_its_words(database: TestDatabase) {
        let archive = Archive::on(database).await;
        for title in ["thumbnail", "original", "archive", "changed", "both", "whole"] {
            archive.document(title).await;
        }
        let files = &archive.files;
        let path = |folder, name: &str| files.path(folder, name);
        fs::rename(path(Folder::Thumbnails, "0000001.webp"), path(Folder::Thumbnails, "x")).unwrap();
        fs::remove_file(path(Folder::Originals, "original.pdf")).unwrap();
        fs::remove_file(path(Folder::ArchiveFiles, "0000003.pdf")).unwrap();
        files.write(Folder::Originals, "changed.pdf", "Originals of 4 ");
        files.write(Folder::ArchiveFiles, "0000005.pdf", "other");
        files.write(Folder::Thumbnails, "0000005.webp", "");
        files.write(Folder::Originals, "orphan.txt", "x");
        // The damage of a document in the trash counts too.
        archive.test.archive.move_to_trash(&Actor::system(), 4).await.unwrap();
        let sum = |folder, name: &str| files.media.checksum(folder, name).unwrap().sha256;
        let changed = sum(Folder::Originals, "changed.pdf");
        let other = sum(Folder::ArchiveFiles, "0000005.pdf");
        files.write(Folder::Originals, "right", "Originals of 4");
        files.write(Folder::ArchiveFiles, "right", "ArchiveFiles of 5");
        let (right, right_archive) = (sum(Folder::Originals, "right"), sum(Folder::ArchiveFiles, "right"));
        fs::remove_file(path(Folder::Originals, "right")).unwrap();
        fs::remove_file(path(Folder::ArchiveFiles, "right")).unwrap();

        let expected = [
            "error #1 thumbnail: the thumbnail is missing: depaper-thumbnails/0000001.webp".to_owned(),
            "error #2 original: the original is missing: originals/original.pdf".into(),
            "error #3 archive: the archive file is missing: archive/0000003.pdf".into(),
            format!(
                "error #4 changed: the original is damaged or was changed: its checksum is \
                 {changed}, and the database has {right}: originals/changed.pdf"
            ),
            "error #5 both: the thumbnail cannot be read: depaper-thumbnails/0000005.webp is empty".into(),
            format!(
                "error #5 both: the archive file is damaged or was changed: its checksum is \
                 {other}, and the database has {right_archive}: archive/0000005.pdf"
            ),
            "this file belongs to nothing: depaper-thumbnails/x".into(),
            "this file belongs to nothing: originals/orphan.txt".into(),
        ];
        assert_eq!(archive.problems().await, expected);
        let counts = archive.check().await.counts();
        let numbers = (counts.checked, counts.with_errors, counts.with_information, counts.global_warnings);
        assert_eq!(numbers, (6, 5, 0, 2));
    }

    /// The database can say something that is not possible, for example after somebody has changed
    /// it by hand.
    async fn a_document_with_wrong_data_is_named(database: TestDatabase) {
        let archive = Archive::on(database).await;
        for title in ["a", "b", "c", "d"] {
            archive.document(title).await;
        }
        let sql = async |statement: &str| archive.test.sql(statement).await;
        sql("UPDATE depaper_document_files SET archive_checksum = NULL WHERE id = 1").await;
        sql("UPDATE depaper_document_files SET archive_path = NULL, archive_path_key = 0 WHERE id = 2").await;
        sql("UPDATE depaper_document_texts SET content = '' WHERE file_id IN (3, 2)").await;
        sql("DELETE FROM depaper_document_texts WHERE file_id = 4").await;
        let no_text = "there is no text, so a search finds only the other fields";
        assert_eq!(archive.problems().await, [
            "error #1 a: the database has an archive file without a checksum".into(),
            "error #2 b: the database has the checksum of an archive file, and no archive file".into(),
            format!("information #2 b: {no_text}"),
            format!("information #3 c: {no_text}"),
            format!("information #4 d: {no_text}"),
            "this file belongs to nothing: archive/0000002.pdf".into(),
        ]);
        let counts = archive.check().await.counts();
        assert_eq!((counts.with_errors, counts.with_information), (2, 3));
    }

    /// The files of the logo and of bundles belong to no document.
    async fn a_file_that_something_else_uses_is_no_problem(database: TestDatabase) {
        let archive = Archive::on(database).await;
        let files = &archive.files;
        for (folder, name) in [
            (Folder::Logo, "saved.png"),
            (Folder::Logo, "of the settings.png"),
            (Folder::Logo, "old.png"),
            (Folder::ShareLinkBundles, "a.zip"),
            (Folder::ShareLinkBundles, "secret-of-a-link.zip"),
        ] {
            files.write(folder, name, "x");
        }
        let sql = async |statement: &str| archive.test.sql(statement).await;
        sql("INSERT INTO depaper_configuration (name, value) VALUES ('app_logo', '\"logo/saved.png\"')").await;
        sql("INSERT INTO depaper_share_link_bundles (id, slug, file_version, created_at, status, file_path) \
             VALUES (1, 'a', 'archive', 1, 'ready', 'a.zip'), (2, 'c', 'archive', 1, 'pending', NULL)").await;
        let removed = files.root().join("media/removed");
        fs::create_dir(&removed).unwrap();
        fs::write(removed.join("Rent.pdf"), "x").unwrap();
        let sanity = archive.sanity().without_folder(Some(removed));
        let sanity = sanity.with_logo(Some("/logo/of the settings.png".into()));
        let report = sanity.check(|_, _| ()).await.unwrap();
        let found: Vec<_> = lines(&report, files);
        assert_eq!(found, [
            // Whoever reads the log must not get the address of a link.
            "a file in share_link_bundles belongs to no share link, and its name begins with secr; \
             the whole name could be the address of a link".to_owned(),
            format!("this file belongs to nothing: {}", files.path(Folder::Logo, "old.png").display()),
        ]);
    }

    /// An import and a move write a note before the first file gets its name.
    async fn a_file_on_its_way_is_no_problem(database: TestDatabase) {
        let archive = Archive::on(database).await;
        let files = &archive.files;
        for title in ["a", "b", "c"] {
            archive.document(title).await;
        }
        let identity = |name: &str| {
            let (identity, _) = files.media.read_identity(Folder::Originals, name).unwrap();
            identity.as_str().to_owned()
        };
        // The first one has both names, and the second one only the new one. The third one keeps
        // its old name for now.
        let moved = |version: i64, from: &str, to: &str| {
            let move_ = json!({
                "version": version, "part": "original", "from": from, "to": to, "identity": identity(from),
            });
            json!({ "files": [move_] }).to_string()
        };
        let notes = [moved(1, "a.pdf", "new/a.pdf"), moved(2, "b.pdf", "new/b.pdf")];
        files.write(Folder::Originals, "new/a.pdf", "Originals of 1");
        fs::rename(files.path(Folder::Originals, "b.pdf"), files.path(Folder::Originals, "new/b.pdf")).unwrap();
        files.write(Folder::Originals, "old/c.pdf", "Originals of 3");
        let old = json!([{ "version": 3, "part": "original", "path": "old/c.pdf" }]);
        for (document, note, old) in [
            (1, Some(&notes[0]), None),
            (2, Some(&notes[1]), None),
            (3, None, Some(old.to_string())),
        ] {
            let text = |text: Option<&str>| text.map_or("NULL".into(), |text| format!("'{text}'"));
            let (note, old) = (text(note.map(String::as_str)), text(old.as_deref()));
            archive.test.sql(&format!(
                "INSERT INTO depaper_unfinished_moves (document_id, waits, note, old_names) \
                 VALUES ({document}, FALSE, {note}, {old})"
            )).await;
        }
        assert_eq!(archive.problems().await, [""; 0]);

        // A wrong file under the new name is still a problem.
        files.write(Folder::Originals, "new/b.pdf", "other");
        let found = archive.problems().await;
        assert_eq!(found, ["error #2 b: the original is missing: originals/b.pdf"]);
    }

    /// The old database still names the file, so its old name stays. The server opens only the new
    /// one.
    async fn a_good_copy_under_an_old_name_hides_no_damage(database: TestDatabase) {
        let archive = Archive::on(database).await;
        let files = &archive.files;
        for (document, title) in [(1, "a"), (2, "b"), (3, "c")] {
            archive.document(title).await;
            files.write(Folder::Originals, &format!("old/{title}.pdf"), &format!("Originals of {document}"));
            let old = json!([{ "version": document, "part": "original", "path": format!("old/{title}.pdf") }]);
            archive.test.sql(&format!(
                "INSERT INTO depaper_unfinished_moves (document_id, waits, old_names) \
                 VALUES ({document}, FALSE, '{old}')"
            )).await;
        }
        assert_eq!(archive.problems().await, [""; 0]);
        fs::remove_file(files.path(Folder::Originals, "a.pdf")).unwrap();
        files.write(Folder::Originals, "b.pdf", "other");
        let found = archive.problems().await;
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0], "error #1 a: the original is missing: originals/a.pdf");
        assert!(found[1].starts_with("error #2 b: the original is damaged or was changed: "), "{found:?}");
    }
}

#[tokio::test]
async fn the_only_original_can_be_missing() {
    let archive = Archive::new().await;
    archive.document("Rent").await;
    let files = &archive.files;
    let original = files.path(Folder::Originals, "Rent.pdf");
    fs::remove_file(&original).unwrap();
    assert_eq!(
        archive.problems().await,
        ["error #1 Rent: the original is missing: originals/Rent.pdf"]
    );
    // The guard for imports must still refuse this folder.
    assert!(
        archive
            .test
            .archive
            .check_media(&files.media)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn the_only_original_can_be_on_its_way() {
    let archive = Archive::new().await;
    let id = archive.document("Rent").await;
    let files = &archive.files;
    let identity = files
        .media
        .read_identity(Folder::Originals, "Rent.pdf")
        .unwrap()
        .0;
    let note = json!({ "files": [{
        "version": id, "part": "original", "from": "Rent.pdf", "to": "Lease.pdf",
        "identity": identity.as_str(),
    }] });
    archive.test.sql(&format!(
        "INSERT INTO depaper_unfinished_moves (document_id, waits, note) VALUES ({id}, FALSE, '{note}')"
    )).await;
    fs::rename(
        files.path(Folder::Originals, "Rent.pdf"),
        files.path(Folder::Originals, "Lease.pdf"),
    )
    .unwrap();
    assert!(archive.problems().await.is_empty());
}

/// Without the disk, each file would be missing.
#[tokio::test]
async fn a_disk_that_goes_away_is_one_problem() {
    let archive = Archive::new().await;
    for number in 0..60 {
        archive.document(&format!("Letter {number}")).await;
    }
    let (documents, away) = (archive.files.documents(), archive.files.root().join("away"));
    let take_away = |done, _| {
        if done == 50 {
            fs::rename(&documents, &away).unwrap();
            fs::create_dir(&documents).unwrap();
        }
    };
    let error = archive.sanity().check(take_away).await.unwrap_err();
    assert!(error.to_string().contains("media"), "{error}");
    fs::remove_dir(&documents).unwrap();
    fs::rename(&away, &documents).unwrap();
    assert_eq!(archive.problems().await, [""; 0]);
}

#[tokio::test]
async fn a_version_is_named_with_its_number() {
    let archive = Archive::new().await;
    let database = &archive.test.database;
    let document = archive.document("Rent").await;
    for name in ["2.pdf", "3.pdf"] {
        let version = NewFile::default().insert_version(database, document).await;
        archive.files.give(database, version, name).await;
    }
    for name in ["Rent.pdf", "2.pdf"] {
        fs::remove_file(archive.files.path(Folder::Originals, name)).unwrap();
    }
    assert_eq!(
        archive.problems().await,
        [
            "error #1 Rent: the original is missing: originals/Rent.pdf",
            "error #1 Rent: version 2: the original is missing: originals/2.pdf",
        ]
    );
    assert_eq!(archive.check().await.counts().with_errors, 1);
}

/// Depaper has noted it at the start, after a look into the folder of an old installation.
#[tokio::test]
async fn a_lost_file_is_not_the_one_at_its_place() {
    let archive = Archive::new().await;
    archive.document("Rent").await;
    let lost = "UPDATE depaper_document_files SET lost_files = 'original,thumbnail'";
    archive.test.sql(lost).await;
    assert_eq!(
        archive.problems().await,
        [
            "error #1 Rent: the thumbnail is missing, and it was not there before either: \
             depaper-thumbnails/0000001.webp",
            "error #1 Rent: the original is missing, and it was not there before either: \
             originals/Rent.pdf",
        ]
    );
}

/// Somebody copies the archive through macOS, or gives a file another name by hand.
#[tokio::test]
async fn a_file_with_almost_the_right_name_is_named_too() {
    let archive = Archive::new().await;
    archive.document("Größe").await;
    archive.document("Rent").await;
    let path = |name: &str| archive.files.path(Folder::Originals, name);
    fs::rename(path("Größe.pdf"), path("Gro\u{308}ße.pdf")).unwrap();
    fs::rename(path("Rent.pdf"), path("rent.pdf")).unwrap();
    if path("Rent.pdf").exists() {
        // This disk takes both names for one file, and then all is well.
        return;
    }
    let found = archive.problems().await;
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(found[0].starts_with("error #1 Größe: the original cannot be read: "));
    assert!(found[0].contains("another Unicode form"), "{found:?}");
    assert_eq!(
        found[1],
        "error #2 Rent: the original is missing: originals/Rent.pdf"
    );
    assert_eq!(
        found[2],
        r"this file belongs to nothing: originals/Gro\u{308}ße.pdf"
    );
    assert_eq!(found[3], "this file belongs to nothing: originals/rent.pdf");
}

#[tokio::test]
async fn files_of_systems_are_not_named() {
    let archive = Archive::new().await;
    archive.document("Rent").await;
    for name in [
        "2024/Thumbs.db",
        ".DS_Store",
        "@eaDir/Rent.pdf",
        "2024/.hidden",
    ] {
        archive.files.write(Folder::Originals, name, "x");
    }
    let circle = archive.files.path(Folder::Originals, "circle");
    symlink(archive.files.documents(), circle).unwrap();
    assert_eq!(
        archive.problems().await,
        [
            "this file belongs to nothing: originals/2024/.hidden",
            "this file belongs to nothing: originals/circle",
        ]
    );
}

/// Without a permission, the check goes on with everything else.
#[tokio::test]
async fn what_nobody_can_read_is_one_problem() {
    let archive = Archive::new().await;
    for title in ["closed/a", "b", "c"] {
        archive.document(title).await;
    }
    let path = |name: &str| archive.files.path(Folder::Originals, name);
    let mode = |name: &str, mode| fs::set_permissions(path(name), fs::Permissions::from_mode(mode));
    mode("closed", 0).unwrap();
    mode("b.pdf", 0).unwrap();
    fs::remove_file(path("c.pdf")).unwrap();
    // Root can read everything.
    let is_root = fs::read(path("b.pdf")).is_ok();
    let found = archive.problems().await;
    mode("closed", 0o755).unwrap();
    if is_root {
        return;
    }
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(
        found[0].starts_with(
            "error #1 closed/a: the original cannot be read: Depaper has no permission"
        )
    );
    assert!(
        found[1].starts_with("error #2 b: the original cannot be read: Depaper has no permission")
    );
    assert_eq!(
        found[2],
        "error #3 c: the original is missing: originals/c.pdf"
    );
    assert!(
        found[3].starts_with("Depaper cannot look into a folder"),
        "{found:?}"
    );
}

/// Beside an old installation, both programs have files in one folder.
#[tokio::test]
async fn a_file_of_the_old_installation_is_not_a_stray_one() {
    let archive = Archive::new().await;
    archive.document("Rent").await;
    archive.files.write(Folder::Originals, "old.pdf", "x");
    archive.files.write(Folder::Originals, "new.pdf", "x");
    let seen = "UPDATE depaper_installation SET old_installation_seen = 'yes'";
    archive.test.sql(seen).await;
    let with = async |old: Option<OldFiles>| {
        let sanity = Sanity::new(
            archive.test.archive.clone(),
            archive.files.media.clone(),
            old,
        );
        lines(&sanity.check(|_, _| ()).await.unwrap(), &archive.files)
    };
    let knows = OldFiles::new(|places: Vec<FilePlace>| async {
        let old = places.into_iter().filter(|(_, name)| name == "old.pdf");
        Ok(old.collect())
    });
    let found = with(Some(knows)).await;
    assert_eq!(found, ["this file belongs to nothing: originals/new.pdf"]);
    let away = OldFiles::new(|_| async { Err("the server is away".to_owned()) });
    let found = with(Some(away)).await;
    assert_eq!(
        found,
        [
            "Depaper does not use 2 files, and cannot ask the database of paperless-ngx for them: \
          the server is away"
        ]
    );
}

#[tokio::test]
async fn a_check_changes_nothing() {
    let archive = Archive::new().await;
    archive.document("Rent").await;
    archive.document("damaged").await;
    archive.files.write(Folder::Originals, "damaged.pdf", "x");
    archive
        .files
        .write(Folder::Originals, "2024/stray.pdf", "x");
    let folders = [
        "originals",
        "archive",
        "depaper-thumbnails",
        "originals/2024",
    ];
    let state = || {
        let folders = folders
            .iter()
            .map(|folder| archive.files.documents().join(folder));
        let all = folders.flat_map(|folder| {
            let files = fs::read_dir(&folder)
                .unwrap()
                .map(|file| file.unwrap().path());
            files.chain([folder.clone()]).collect::<Vec<_>>()
        });
        let mut all: Vec<_> = all
            .map(|path| {
                let file = fs::symlink_metadata(&path).unwrap();
                let times = [
                    file.atime(),
                    file.atime_nsec(),
                    file.ctime(),
                    file.ctime_nsec(),
                ];
                (path, file.ino(), file.size(), times)
            })
            .collect();
        all.sort();
        all
    };
    // The next access gets a new time also from a system that saves some of them.
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(1_000_000);
    for (path, ..) in state() {
        let times = fs::FileTimes::new().set_accessed(long_ago);
        fs::File::open(path).unwrap().set_times(times).unwrap();
    }
    // `state` itself reads the folders, so their times of access say nothing.
    let without_folders = |state: Vec<(std::path::PathBuf, u64, u64, [i64; 4])>| {
        let files = state.into_iter().filter(|(path, ..)| path.is_file());
        files.collect::<Vec<_>>()
    };
    let before = without_folders(state());
    assert_eq!(archive.check().await.counts().with_errors, 1);
    let after = without_folders(state());
    if cfg!(target_os = "linux") {
        assert_eq!(after, before);
    }
}

#[tokio::test]
async fn an_empty_place_of_the_media_folder_is_no_damage() {
    let archive = Archive::new().await;
    archive.document("Rent").await;
    fs::remove_dir_all(archive.files.documents()).unwrap();
    let error = archive.sanity().check(|_, _| ()).await.unwrap_err();
    assert!(
        matches!(error, depaper_core::Error::MediaMissing { .. }),
        "{error}"
    );
}

/// Many problems must not push everything else out of the log.
#[tokio::test]
async fn the_log_has_each_problem_up_to_a_limit() {
    let archive = Archive::new().await;
    for title in ["Rent\n2024", "Whole"] {
        let document = NewDocument::titled(title)
            .insert(&archive.test.database)
            .await;
        let name = format!("{document}.pdf");
        archive
            .files
            .give(&archive.test.database, document, &name)
            .await;
    }
    fs::remove_file(archive.files.path(Folder::Originals, "1.pdf")).unwrap();
    archive.files.write(Folder::Originals, "stray.pdf", "x");
    let log = Log::start();
    archive.check().await.tell_log();
    let text = log.lines("").join("\n");
    for part in [
        "the check found a problem",
        r#"title="Rent\n2024""#,
        "the original is missing",
        "this file belongs to nothing",
        "1 document has errors, 0 documents have warnings, 0 documents have information, and there \
         is 1 global warning; 2 documents checked",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains("Whole"), "{text}");

    archive
        .test
        .sql("UPDATE depaper_document_texts SET content = ''")
        .await;
    for number in 0..150 {
        let without_text = NewFile {
            text: String::new(),
            ..Default::default()
        };
        let document = NewDocument {
            title: format!("Photo {number}"),
            file: without_text,
            ..Default::default()
        };
        let database = &archive.test.database;
        let document = document.insert(database).await;
        let name = format!("{document}.pdf");
        archive.files.give(database, document, &name).await;
    }
    for number in 0..1100 {
        archive
            .files
            .write(Folder::ArchiveFiles, &format!("{number}.txt"), "");
    }
    let log = Log::start();
    archive.check().await.tell_log();
    let text = log.lines("").join("\n");
    let count = |part: &str| text.lines().filter(|line| line.contains(part)).count();
    // Two documents have more than a missing text.
    assert_eq!(count("the check has a note about a document"), 99, "{text}");
    assert_eq!(count("this file belongs to nothing"), 999);
    assert!(text.contains("the log has 1100 of 1254 problems"), "{text}");
}
