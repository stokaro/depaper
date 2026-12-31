//! The command that reads an export into an empty archive.

mod backup;
#[path = "../../../crates/takeover/tests/common/mod.rs"]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use backup::{Backup, Fields, answer, program};
use common::Installation;
use depaper_archive::{FileToPack, Job, Zip, ZipMethod};
use depaper_database::System;
use depaper_storage::Folder;
use serde_json::Value;

/// What an export does not have, see `docs/export.md`, and what is different for each file.
const OTHER: [&str; 11] = [
    // Compare the decrypted records with protected_records.
    "depaper_configuration",
    "depaper_mail_accounts",
    "depaper_workflow_actions",
    "depaper_workflow_webhooks",
    "depaper_api_tokens",
    "depaper_file_identities",
    "depaper_processed_mails",
    "depaper_search_stamps",
    "depaper_tasks",
    "depaper_user_email_addresses",
    "depaper_workflow_runs",
];

/// Ciphertexts differ with each write. Use the export to check every field of
/// those records under the new key without printing any secret on failure.
fn protected_records(installation: &Installation, key: &str) -> BTreeMap<(String, String), Value> {
    let output = tempfile::tempdir().unwrap();
    let mut export = program(&installation.places, key, "document_exporter");
    let (code, log) = answer(
        export
            .arg("--data-only")
            .arg(output.path())
            .output()
            .unwrap(),
    );
    assert_eq!(code, Some(0), "{log}");
    let manifest = fs::read(output.path().join("manifest.json")).unwrap();
    let records: Vec<Value> = serde_json::from_slice(&manifest).unwrap();
    let mut result = BTreeMap::new();
    for mut record in records {
        let model = record["model"].as_str().unwrap();
        if matches!(
            model,
            "paperless.applicationconfiguration"
                | "paperless_mail.mailaccount"
                | "documents.workflowaction"
                | "documents.workflowactionwebhook"
        ) {
            result.insert(
                (model.to_owned(), record["pk"].to_string()),
                record["fields"].take(),
            );
        }
    }
    assert!(result.len() >= 4);
    result
}

/// The rows of all tables that an import has to fill.
async fn content(installation: &Installation) -> BTreeSet<String> {
    let rows = installation.content().await.into_iter();
    let rows = rows.filter(|row| !OTHER.contains(&row.split(':').next().unwrap()));
    rows.map(|row| compact(&row)).collect()
}

/// One form for the same JSON. An export has the times without the last three digits.
fn compact(row: &str) -> String {
    let (table, row) = row.split_once(": ").unwrap();
    let values = row.split('|').map(|value| match value.chars().next() {
        Some('{' | '[') => serde_json::from_str(value)
            .map_or_else(|_| value.to_owned(), |json: Value| json.to_string()),
        Some('1'..='9') if value.len() == 16 && value.parse::<i64>().is_ok() => {
            format!("{}000", &value[..13])
        }
        _ => value.to_owned(),
    });
    format!("{table}: {}", values.collect::<Vec<_>>().join("|"))
}

/// The names and the content of all files below a folder.
fn files(folder: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(&next).into_iter().flatten() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(folder).unwrap().display().to_string();
                found.insert(name, fs::read_to_string(&path).unwrap());
            }
        }
    }
    found.remove(".depaper-archive");
    found
}

/// An installation that has nothing yet.
struct Empty(Installation);

impl Empty {
    async fn new(system: System) -> Self {
        let installation = Installation::empty(system).await;
        for folder in ["consume", "scratch"] {
            fs::create_dir(installation.places.data_directory.join(folder)).unwrap();
        }
        Self(installation)
    }

    fn import(&self, export: &Path, options: &[&str]) -> (Option<i32>, String) {
        let mut command = program(
            &self.0.places,
            "another key of the tests",
            "document_importer",
        );
        answer(command.args(options).arg(export).output().unwrap())
    }

    fn folder(&self, folder: Folder) -> BTreeMap<String, String> {
        files(&self.0.places.media_directory.join(folder.path()))
    }
}

fn pack(folder: &Path, target: &Path, method: ZipMethod) {
    let file = fs::File::create(target).unwrap();
    let mut zip = Zip::new(file, method, &Job::new(), "unused.txt").unwrap();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.strip_prefix(folder).unwrap().to_str().unwrap();
            let file = fs::File::open(&path).unwrap();
            zip.add(FileToPack {
                name: name.into(),
                plain_name: "unused.bin".into(),
                modified: None,
                size: file.metadata().unwrap().len(),
                file,
            })
            .unwrap();
        }
    }
    zip.finish().unwrap();
}

#[tokio::test]
async fn the_zip_export_has_the_same_members_as_a_folder_and_restores_them() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let options = ["-sm", "-p", "-f"];
    backup.run_well(&options);
    let mut expected = files(backup.target.path());
    // Only a folder has the list of its files, because only there an export deletes some.
    assert!(expected.remove("depaper-files.sha256").is_some());
    let metadata = expected.get_mut("metadata.json").unwrap();
    let mut without: Value = serde_json::from_str(metadata).unwrap();
    let own = without["depaper"].as_object_mut().unwrap();
    assert!(own.remove("files_sha256").is_some());
    *metadata = without.to_string();
    let originals = backup
        .old
        .places
        .media_directory
        .join(Folder::Originals.path());
    let wanted = files(&originals);
    assert!(!wanted.is_empty());

    let target = tempfile::tempdir().unwrap();
    let zip = target.path().join("letters.2026.zip");
    for compression in [
        &[][..],
        &["--zip-compression", "stored"],
        &[
            "--zip-compression",
            "deflated",
            "--zip-compression-level",
            "0",
        ],
        &["--zip-compression", "bzip2", "--zip-compression-level", "1"],
        &["--zip-compression", "lzma"],
    ] {
        let mut command = backup.command(&options);
        command
            .args(["-z", "-zn", "letters.2026"])
            .args(compression)
            .arg(target.path());
        let (code, log) = answer(command.output().unwrap());
        assert_eq!(code, Some(0), "{compression:?}: {log}");
        assert!(zip.is_file());
        assert_eq!(fs::read_dir(target.path()).unwrap().count(), 1);
        let unpacked = tempfile::tempdir().unwrap();
        let folder = unpacked.path().join("copy");
        depaper_archive::unpack_export(&zip, &folder, 1 << 30, Job::new()).unwrap();
        // Keep the text of the records out of diagnostics.
        let mut actual = files(&folder);
        let metadata = actual.get_mut("metadata.json").unwrap();
        let read: Value = serde_json::from_str(metadata).unwrap();
        *metadata = read.to_string();
        assert!(expected.keys().eq(actual.keys()));
        for (name, text) in &expected {
            assert!(actual[name] == *text, "different contents for {name}");
        }
        let new = Empty::new(System::Sqlite).await;
        let (code, log) = new.import(&zip, &[]);
        assert_eq!(code, Some(0), "{compression:?}: {log}");
        assert_eq!(new.folder(Folder::Originals), wanted);
    }
}

#[tokio::test]
async fn a_missing_or_damaged_original_does_not_replace_a_completed_zip() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let folder = backup.target.path();
    let zip = folder.join("letters.zip");
    let options = ["--zip", "--zip-name", "letters.zip"];
    backup.run_well(&options);
    let previous = fs::read(&zip).unwrap();
    let another = folder.join("older.zip");
    fs::copy(&zip, &another).unwrap();
    let originals = backup
        .old
        .places
        .media_directory
        .join(Folder::Originals.path());
    let path = originals.join(files(&originals).first_key_value().unwrap().0);
    for missing in [false, true] {
        if missing {
            fs::remove_file(&path).unwrap();
        } else {
            fs::write(&path, "damaged").unwrap();
        }
        let (code, log) = backup.run(&["-z", "-zn", "letters", "-d"]);
        assert_eq!(code, Some(1), "{log}");
        assert!(
            log.contains(path.file_name().unwrap().to_str().unwrap()),
            "{log}"
        );
        assert!(fs::read(&zip).unwrap() == previous);
        assert!(fs::read(&another).unwrap() == previous);
        assert_eq!(fs::read_dir(folder).unwrap().count(), 2);
    }
}

#[tokio::test]
async fn a_zip_cannot_replace_a_file_in_a_folder_backup() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&["-f"]);
    let folder = backup.target.path();
    let original = folder.join("letters.zip");
    fs::write(&original, b"keep this file").unwrap();
    let before = files(folder);
    let (status, log) = backup.run(&["-z", "-zn", "letters"]);
    assert_eq!(status, Some(1), "{log}");
    assert!(log.contains("folder export"), "{log}");
    assert!(files(folder) == before);
}

#[tokio::test]
async fn zip_removes_only_verified_backups_when_asked() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let folder = backup.target.path();
    let old = folder.join("my.name.zip");
    let new = folder.join("my.name.v1.zip");
    backup.run_well(&["-z", "-zn", "my.name.zip"]);
    let complete = fs::read(&old).unwrap();
    let unrelated = folder.join("other.txt");
    fs::write(&unrelated, "Keep this").unwrap();
    backup.run_well(&["-z", "-sm", "-p", "-zn", "my.name.v1"]);
    assert!(new.is_file() && fs::read(&old).unwrap() == complete);
    let linked = folder.join("linked.zip");
    fs::copy(&old, &linked).unwrap();
    fs::hard_link(&linked, folder.join("second.zip")).unwrap();
    let sub = folder.join("more");
    fs::create_dir(&sub).unwrap();
    let nested = sub.join("nested.zip");
    fs::copy(&old, &nested).unwrap();
    let alias = folder.join("alias.zip");
    std::os::unix::fs::symlink(&nested, &alias).unwrap();
    let broken = folder.join("broken.zip");
    fs::write(&broken, &complete[..complete.len() / 2]).unwrap();

    let unpacked = tempfile::tempdir().unwrap();
    let copy = unpacked.path().join("export");
    depaper_archive::unpack_export(&old, &copy, 1 << 30, Job::new()).unwrap();
    let main = copy.join("manifest.json");
    let mut records: Vec<Value> = serde_json::from_slice(&fs::read(&main).unwrap()).unwrap();
    records.retain(|record| !record["model"].as_str().unwrap().starts_with("depaper."));
    for record in &mut records {
        record.as_object_mut().unwrap().remove("depaper");
    }
    fs::write(&main, serde_json::to_vec(&records).unwrap()).unwrap();
    fs::write(copy.join("metadata.json"), r#"{"version":"3.6.3"}"#).unwrap();
    let compatible = folder.join("archive.ZIP");
    pack(&copy, &compatible, ZipMethod::Deflate);
    fs::write(copy.join("keep.txt"), "Personal notes").unwrap();
    let extra = folder.join("extra.zip");
    pack(&copy, &extra, ZipMethod::Deflate);
    let before = fs::read(&extra).unwrap();
    records.push(serde_json::json!({"model":"socialaccount.socialapp","pk":1,"fields":{},"unknown":"keep.txt"}));
    fs::write(&main, serde_json::to_vec(&records).unwrap()).unwrap();
    let ignored = folder.join("ignored.zip");
    pack(&copy, &ignored, ZipMethod::Deflate);
    let protected = fs::read(&ignored).unwrap();
    let log = backup.run_well(&["-z", "-zn", "current.ZIP", "-d"]);
    assert!(fs::read(ignored).unwrap() == protected);
    assert!(log.contains("3 old files deleted"), "{log}");
    assert!(!old.exists() && !new.exists() && !compatible.exists());
    assert!(folder.join("current.ZIP").is_file());
    assert!(alias.is_symlink() && fs::read(nested).unwrap() == complete);
    assert!(fs::read(&linked).unwrap() == complete && folder.join("second.zip").is_file());
    assert!(fs::read(&broken).unwrap() == complete[..complete.len() / 2]);
    assert!(fs::read(extra).unwrap() == before);
    assert_eq!(fs::read_to_string(unrelated).unwrap(), "Keep this");
}

#[tokio::test]
async fn zip_with_only_records_does_not_retire_the_only_copy_of_the_files() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let folder = backup.target.path();
    backup.run_well(&["-z", "-zn", "full"]);
    let full = folder.join("full.zip");
    let previous = fs::read(&full).unwrap();
    let (status, log) = backup.run(&["-z", "-zn", "full", "--data-only"]);
    assert_eq!(status, Some(1), "{log}");
    backup.run_well(&["-z", "-zn", "early", "--data-only"]);
    backup.run_well(&["-z", "-zn", "later", "--data-only", "-d"]);
    assert!(folder.join("later.zip").is_file());
    assert!(!folder.join("early.zip").exists());
    assert!(fs::read(full).unwrap() == previous);
}

#[tokio::test]
async fn zip_keeps_a_repacked_backup_when_the_document_no_longer_matches() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&[]);
    let records = backup.records();
    let name = records
        .iter()
        .find_map(|r| r["__exported_file_name__"].as_str())
        .unwrap();
    fs::write(backup.target.path().join(name), b"Another file").unwrap();
    let target = tempfile::tempdir().unwrap();
    let other = target.path().join("old.zip");
    pack(backup.target.path(), &other, ZipMethod::Deflate);
    let previous = fs::read(&other).unwrap();
    let mut command = backup.command(&["-z", "-d", "-zn", "current"]);
    let (status, log) = answer(command.arg(target.path()).output().unwrap());
    assert_eq!(status, Some(0), "{log}");
    assert!(fs::read(other).unwrap() == previous);
}

#[tokio::test]
async fn zip_still_replaces_a_backup_when_an_optional_thumbnail_was_missing() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let thumbnails = backup
        .old
        .places
        .media_directory
        .join(Folder::OldThumbnails.path());
    let thumbnail = fs::read_dir(thumbnails)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::remove_file(thumbnail).unwrap();
    for _ in 0..2 {
        backup.run_well(&["-z", "-zn", "test"]);
    }
}

#[tokio::test]
async fn zip_refuses_to_replace_a_different_archive_even_with_delete() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let folder = backup.target.path();
    backup.run_well(&["-z", "-zn", "old"]);
    let before = fs::read(folder.join("old.zip")).unwrap();
    let source = tempfile::tempdir().unwrap();
    fs::write(
        source.path().join("metadata.json"),
        r#"{"version":"3.6.3"}"#,
    )
    .unwrap();
    fs::write(
        source.path().join("manifest.json"),
        r#"[{"model":"documents.document","pk":1,"fields":{}}]"#,
    )
    .unwrap();
    let other = folder.join("other.zip");
    pack(source.path(), &other, ZipMethod::Stored);
    let contents = fs::read(&other).unwrap();
    for options in [&["-z", "-zn", "other"][..], &["-z", "-zn", "other", "-d"]] {
        let (status, log) = backup.run(options);
        assert_eq!(status, Some(1), "{log}");
        assert!(log.contains("other.zip"), "{log}");
        assert!(fs::read(&other).unwrap() == contents);
        assert!(fs::read(folder.join("old.zip")).unwrap() == before);
    }
}

#[tokio::test]
async fn a_zip_restores_the_originals_and_leaves_no_private_copy() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&["-sm", "-p"]);
    let folder = tempfile::tempdir().unwrap();
    let zip = folder.path().join("backup");
    let originals = backup
        .old
        .places
        .media_directory
        .join(Folder::Originals.path());
    let wanted = files(&originals);
    assert!(!wanted.is_empty());
    for method in [
        ZipMethod::Stored,
        ZipMethod::Deflate,
        ZipMethod::Bzip2,
        ZipMethod::Lzma,
    ] {
        pack(backup.target.path(), &zip, method);
        let new = Empty::new(System::Sqlite).await;
        let (code, log) = new.import(&zip, &[]);
        assert_eq!(code, Some(0), "{method:?}: {log}");
        assert_eq!(new.folder(Folder::Originals), wanted);
        let (code, log) = new.import(&zip, &[]);
        assert_eq!(code, Some(1), "{log}");
        assert!(log.contains("this archive has documents"), "{log}");
        assert_eq!(new.folder(Folder::Originals), wanted);
        let scratch = new.0.places.data_directory.join("scratch");
        assert_eq!(fs::read_dir(scratch).unwrap().count(), 0);
    }
}

#[tokio::test]
async fn a_damaged_zip_is_refused_before_any_document_is_written() {
    let folder = tempfile::tempdir().unwrap();
    let zip = folder.path().join("backup.zip");
    fs::write(&zip, b"PK\x03\x04broken").unwrap();
    let new = Empty::new(System::Sqlite).await;
    let (code, log) = new.import(&zip, &[]);
    assert_eq!(code, Some(1), "{log}");
    assert!(log.contains("cannot unpack"), "{log}");
    assert!(new.folder(Folder::Originals).is_empty());
    let scratch = new.0.places.data_directory.join("scratch");
    assert_eq!(fs::read_dir(scratch).unwrap().count(), 0);
}

#[tokio::test]
async fn a_link_to_the_first_file_needs_the_installation_record() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let sql = "UPDATE depaper_share_links SET document_id = 1, file_id = 1 WHERE id = 1";
    backup.old.test.run_sql(sql).await;
    backup.run_well(&[]);
    let mut records = backup.records();
    let folder = backup.target.path();
    let manifest = folder.join("manifest.json");
    let mut incomplete = records.clone();
    incomplete.retain(|record| record["model"] != "depaper.installation");
    fs::write(&manifest, serde_json::to_vec(&incomplete).unwrap()).unwrap();
    let new = Empty::new(System::Sqlite).await;
    new.0.start().await.unwrap();
    let (code, log) = new.import(folder, &[]);
    assert_eq!(code, Some(1), "{log}");
    assert!(log.contains("depaper.installation"), "{log}");
    assert!(new.folder(Folder::Originals).is_empty());
    assert!(new.0.rows("id", "depaper_share_links").await.is_empty());

    let pinned = records
        .iter_mut()
        .find(|r| r["depaper"]["first_file"] == true)
        .unwrap();
    pinned["depaper"]["first_file"] = Value::Null;
    fs::write(&manifest, serde_json::to_vec(&records).unwrap()).unwrap();
    let (code, log) = new.import(folder, &[]);
    assert_eq!(code, Some(1), "{log}");
    assert!(log.contains("first_file"), "{log}");
    assert!(new.0.rows("id", "depaper_share_links").await.is_empty());
}

/// Changing a late record or one of its file names must leave no earlier record behind.
#[tokio::test]
async fn bad_records_and_missing_files_leave_the_archive_empty() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&[]);
    let new = Empty::new(System::Sqlite).await;
    let folder = backup.target.path();
    let manifest = folder.join("manifest.json");
    let records = backup.records();
    let original = "__exported_file_name__";
    let named = |field: &str| {
        let name = records.iter().find_map(|r| r.get(field)).unwrap();
        folder.join(name.as_str().unwrap())
    };
    let scratch = new.0.places.data_directory.join("scratch");
    let refused = |source: &Path| {
        let (code, log) = new.import(source, &[]);
        assert_eq!(code, Some(1), "{log}");
        assert!(new.folder(Folder::Originals).is_empty());
        assert!(new.folder(Folder::ArchiveFiles).is_empty());
        assert_eq!(fs::read_dir(&scratch).unwrap().count(), 0);
        log
    };
    let mut unknown = records.clone();
    let mut fields = Fields::new();
    fields.insert("title".into(), Value::from("a private value"));
    unknown.push(serde_json::json!({
        "model": "new.record", "pk": 716, "fields": fields
    }));
    fs::write(&manifest, serde_json::to_vec(&unknown).unwrap()).unwrap();
    let log = refused(folder);
    assert!(log.contains("new.record 716"), "{log}");
    assert!(!log.contains("a private value"), "{log}");
    let before = content(&new.0).await;

    let mut outside = records.clone();
    let document = outside
        .iter_mut()
        .find(|r| r.get(original).is_some())
        .unwrap();
    document[original] = Value::from("../elsewhere");
    fs::write(&manifest, serde_json::to_vec(&outside).unwrap()).unwrap();
    let zipped = tempfile::tempdir().unwrap();
    let zip = zipped.path().join("export.zip");
    pack(folder, &zip, ZipMethod::Deflate);
    refused(&zip);
    fs::write(&manifest, serde_json::to_vec(&records).unwrap()).unwrap();

    for key in [original, "__exported_archive_name__"] {
        let path = named(key);
        let source = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        refused(folder);
        fs::write(&path, &source).unwrap();
        let other = zipped.path().join("external");
        fs::rename(&path, &other).unwrap();
        std::os::unix::fs::symlink(&other, &path).unwrap();
        refused(folder);
        fs::remove_file(&path).unwrap();
        fs::rename(&other, &path).unwrap();
        assert_eq!(fs::read(path).unwrap(), source);
    }
    assert_eq!(content(&new.0).await, before);
    fs::remove_file(named("__exported_thumbnail_name__")).unwrap();
    let (code, log) = new.import(folder, &[]);
    assert_eq!(code, Some(0), "{log}");
    assert_eq!(new.folder(Folder::Originals).len(), 10);
}

on_every_old_system! {
    async fn scheduled_workflows_stay_off_after_an_export_restore(old: Installation) {
        let system = old.places.database.system();
        let backup = Backup::new(old).await;
        // Workflow 1 only runs on import. Workflow 2 has a schedule and a manual trigger.
        backup.old.test.run_sql("UPDATE depaper_workflows SET is_enabled = TRUE").await;
        backup.run_well(&[]);
        let new = Empty::new(system).await;
        let (code, log) = new.import(backup.target.path(), &[]);
        assert_eq!(code, Some(0), "{log}");
        let active = "depaper_workflows WHERE is_enabled = TRUE";
        assert_eq!(new.0.rows("id", active).await, ["1"]);
        let paused = "depaper_workflows WHERE schedule_needs_review = TRUE";
        assert_eq!(new.0.rows("id", paused).await, ["2"]);
        assert_eq!(backup.old.rows("id", paused).await.len(), 0);
    }

    async fn a_restore_verifies_public_zips_before_committing(old: Installation) {
        let system = old.places.database.system();
        let backup = Backup::new(old).await;
        let media = &backup.old.places.media_directory;
        let bundles = media.join(Folder::ShareLinkBundles.path());
        fs::create_dir_all(&bundles).unwrap();
        let source = backup.old.rows("original_path", "depaper_document_files WHERE id = 2").await;
        let file = fs::File::open(media.join(Folder::Originals.path()).join(&source[0])).unwrap();
        let path = bundles.join("share.zip");
        let mut zip = Zip::bundle(fs::File::create(&path).unwrap(), &Job::new()).unwrap();
        zip.add(FileToPack {
            name: "shared.txt".into(),
            plain_name: "shared.txt".into(),
            size: file.metadata().unwrap().len(),
            file,
            modified: None,
        })
        .unwrap();
        let (_, size) = zip.finish().unwrap();
        let sum = depaper_storage::MediaStore::open(media).unwrap()
            .checksum(Folder::ShareLinkBundles, "share.zip").unwrap().sha256;
        let table = "depaper_share_link_bundles";
        backup.old.test.run_sql(&format!(
            "UPDATE {table} SET status = 'ready', file_path = 'share.zip', size_bytes = {size}, file_checksum = '{sum}', last_error = NULL"
        )).await;
        backup.run_well(&[]);
        let folder = backup.target.path();
        let new = Empty::new(system).await;
        let (code, log) = new.import(folder, &[]);
        assert_eq!(code, Some(0), "{log}");
        let fields = "slug, status, file_checksum";
        assert_eq!(new.0.rows(fields, table).await, backup.old.rows(fields, table).await);
        assert_eq!(new.0.rows("packed_files", table).await, ["[2]"]);
        let stamps = "depaper_search_stamps ORDER BY document_id";
        let ids = new.0.rows("id", "depaper_documents ORDER BY id").await;
        assert!(!ids.is_empty());
        assert_eq!(new.0.rows("document_id", stamps).await, ids);
        // Simulate a clock that moved back before a second restore.
        new.0.test.run_sql("UPDATE depaper_search_stamps SET stamp = 4000000000000000").await;
        let restored = new.0.places.media_directory.join(Folder::ShareLinkBundles.path()).join("share.zip");
        assert_eq!(fs::read(&restored).unwrap(), fs::read(&path).unwrap());

        // Replacing a record alone must forget the old verification. The
        // next start checks the files, just as on upgrade.
        new.0.test.run_sql(&format!("UPDATE {table} SET packing = 9")).await;
        // A task of the old record could otherwise publish its result
        // under the new address as soon as the number is reused.
        new.0.test.run_sql(r#"INSERT INTO depaper_tasks
            (task_id, kind, trigger_source, status, created_at, input, private_input, attempt, is_acknowledged)
            VALUES ('02d6b3ac-38a3-4ee3-bfbd-b17b21904201', 'build_share_link', 'manual', 'started', 1,
                    '{}', '{"bundle":1,"packing":9}', 1, false)"#).await;
        let (code, log) = new.import(folder, &["--data-only"]);
        assert_eq!(code, Some(1), "{log}");
        assert!(log.contains("packing task"), "{log}");
        let unchanged = "depaper_search_stamps WHERE stamp = 4000000000000000 ORDER BY document_id";
        assert_eq!(new.0.rows("document_id", unchanged).await, ids);
        assert_eq!(new.0.rows("packing, file_checksum", table).await, [format!("9|{sum}")]);
        new.0.test.run_sql("UPDATE depaper_tasks SET status = 'success' WHERE kind = 'build_share_link'").await;
        let (code, log) = new.import(folder, &["--data-only"]);
        assert_eq!(code, Some(0), "{log}");
        assert_eq!(new.0.rows("packing, file_checksum, packed_files", table).await, ["0|-|-"]);
        let newer = "depaper_search_stamps WHERE stamp > 4000000000000000 ORDER BY document_id";
        assert_eq!(new.0.rows("document_id", newer).await, ids);
        assert_eq!(new.0.rows("id", "depaper_document_files WHERE has_own_thumbnail").await.len(), 10);

        let exported = fs::read_dir(folder.join("share_link_bundles")).unwrap()
            .next().unwrap().unwrap().path();
        fs::write(exported, "unknown contents").unwrap();
        let other = Empty::new(system).await;
        let (code, log) = other.import(folder, &[]);
        assert_eq!(code, Some(0), "{log}");
        assert_eq!(other.0.rows("slug", table).await, backup.old.rows("slug", table).await);
        assert_eq!(other.0.rows("status, file_checksum, file_path", table).await, ["failed|-|-"]);
        assert!(other.0.rows("last_error", table).await[0].contains("QuarantinedBundle"));
        let private = other.0.places.data_directory.join(format!("depaper-quarantine-bundle-1-{}.zip",
            depaper_storage::MediaStore::open(&other.0.places.media_directory).unwrap()
                .checksum(Folder::ShareLinkBundles, "share.zip").unwrap().sha256));
        assert_eq!(fs::read(private).unwrap(), b"unknown contents");
    }
}

on_every_old_system! {
    async fn restore_scan_originals_without_running_the_import_again(old: Installation) {
        let system = old.places.database.system();
        let backup = Backup::new(old).await;
        let media = &backup.old.places.media_directory;
        let scans = media.join(Folder::ScanSources.path());
        fs::create_dir_all(&scans).unwrap();
        let key = "41f005cd-25fa-4cae-87fd-612450faaeeb";
        let [_,_,_,scan,_,_,_] = depaper_test_documents::barcodes::samples();
        fs::write(scans.join(key),&scan.content).unwrap();
        let sum = depaper_storage::MediaStore::open(media).unwrap()
            .checksum(Folder::ScanSources, key).unwrap().sha256;
        let users=backup.old.rows("id","depaper_users ORDER BY id").await;
        let owner=&users[0];
        let input = r#"{"filename":"scanner.tiff"}"#;
        backup.old.test.run_sql(&format!(
            "INSERT INTO depaper_tasks (id,task_id,kind,trigger_source,status,created_at,input,attempt,is_acknowledged,owner_id)
             VALUES (9971,'{key}','consume_file','api_upload','failure',123,'{input}',1,FALSE,{owner})"
        )).await;
        backup.old.test.run_sql(&format!(
            "INSERT INTO depaper_scan_sources (task_id,sender_id,storage_id,checksum,parts) VALUES (9971,{owner},'{key}','{sum}',2)"
        )).await;
        // A successful task can preserve an input without importing a document.
        let skipped = "41f005cd-25fa-4cae-87fd-612450faaeec";
        fs::write(scans.join(skipped), b"Skipped by a workflow").unwrap();
        let skipped_sum = depaper_storage::MediaStore::open(media).unwrap()
            .checksum(Folder::ScanSources, skipped).unwrap().sha256;
        let name = r#"{"filename":"skipped.txt"}"#;
        let result = r#"{"scan_original":true,"workflow_skipped":true}"#;
        backup.old.test.run_sql(&format!(
            "INSERT INTO depaper_tasks (id,task_id,kind,trigger_source,status,created_at,input,attempt,is_acknowledged,owner_id,result)
             VALUES (9972,'{skipped}','consume_file','api_upload','success',123,'{name}',1,FALSE,{owner},'{result}')"
        )).await;
        backup.old.test.run_sql(&format!(
            "INSERT INTO depaper_scan_sources (task_id,sender_id,storage_id,checksum,parts) VALUES (9972,{owner},'{skipped}','{skipped_sum}',1)"
        )).await;
        backup.run_well(&[]);
        let exported = backup.target.path().join("scan_sources").join(key);
        assert!(exported.is_file());
        assert_eq!(fs::read(&exported).unwrap(),scan.content);
        let new = Empty::new(system).await;
        let (code, log) = new.import(backup.target.path(), &[]);
        assert_eq!(code, Some(0), "{log}");
        let records = new.0.rows("status, owner_id, result", "depaper_tasks WHERE id IN (SELECT task_id FROM depaper_scan_sources)").await;
        assert_eq!(records.len(), 2);
        let failure = records.iter().find(|row| row.starts_with(&format!("failure|{owner}|"))).unwrap();
        assert!(failure.contains("scan_original"));
        let saved = records.iter().find(|row| row.starts_with(&format!("success|{owner}|"))).unwrap();
        assert!(saved.contains("scan_original"));
        assert!(saved.contains("The original was saved before the export."), "{saved}");
        let kept = new.0.places.media_directory.join(Folder::ScanSources.path()).join(skipped);
        assert_eq!(fs::read(kept).unwrap(), b"Skipped by a workflow");
        let path=new.0.places.media_directory.join(Folder::ScanSources.path()).join(key);
        assert_eq!(fs::read(path).unwrap(),scan.content);
        fs::write(exported,b"changed").unwrap();
        let refused=Empty::new(system).await;
        let (code,_) = refused.import(backup.target.path(), &[]);
        assert_ne!(code,Some(0));
        assert!(refused.0.rows("id","depaper_documents").await.is_empty());
    }
}

on_every_old_system! {
    async fn a_public_link_keeps_the_first_file_after_a_restore(old: Installation) {
        let system = old.places.database.system();
        let backup = Backup::new(old).await;
        // A join keeps a link to the first file by storing the ID even for the root.
        let sql = "UPDATE depaper_share_links SET document_id = 1, file_id = 1 WHERE id = 1";
        backup.old.test.run_sql(sql).await;
        let links = "depaper_share_links ORDER BY id";
        let before = backup.old.rows("id, document_id, file_id", links).await;
        assert_eq!(before[0], "1|1|1");
        for options in [&[][..], &["-sm", "-p", "-f"]] {
            backup.run_well(options);
            let new = Empty::new(system).await;
            let (code, log) = new.import(backup.target.path(), &[]);
            assert_eq!(code, Some(0), "{log}");
            let actual = new.0.rows("id, document_id, file_id", links).await;
            assert_eq!(actual, before);
        }
    }

    async fn an_export_gives_the_same_archive_again(old: Installation) {
        let system = old.places.database.system();
        let backup = Backup::new(old).await;
        let mut revisions = BTreeSet::new();
        assert_eq!(backup.old.rows("ai_revision", "depaper_workflows").await, ["-", "-"]);
        for options in [&[][..], &["-sm", "-p", "-f"]] {
            backup.run_well(options);
            let new = Empty::new(system).await;
            let (code, log) = new.import(backup.target.path(), &[]);
            assert_eq!(code, Some(0), "{log}");
            // The checks can miss the engines here.
            assert!(!log.contains("WARN depaper::importer"), "{log}");

            let before = protected_records(&backup.old, &backup.key);
            let restored = protected_records(&new.0, "another key of the tests");
            assert!(before == restored, "the restored records do not open with the new key");

            // Depaper keeps its own thumbnails in another folder than the old installation.
            let own = "depaper_document_files WHERE has_own_thumbnail";
            assert_eq!(new.0.rows("id", own).await.len(), 10);
            let no = if system == System::Postgres { "false" } else { "0" };
            let sql = format!("UPDATE depaper_document_files SET has_own_thumbnail = {no}");
            new.0.test.run_sql(&sql).await;
            // Even a previously disabled rule needs a review if it is ever enabled.
            let paused = "depaper_workflows WHERE schedule_needs_review = TRUE";
            assert_eq!(new.0.rows("id", paused).await, ["2"]);
            // Restoring either export must invalidate prior local approvals,
            // even for a disabled rule. Check this before comparing the rest.
            let restored = new.0.rows("ai_revision", "depaper_workflows").await;
            assert_eq!(restored.len(), 2);
            for revision in restored {
                assert!(revisions.insert(uuid::Uuid::parse_str(&revision).unwrap()));
            }
            let sql = format!("UPDATE depaper_workflows SET schedule_needs_review = {no}, ai_revision = NULL");
            new.0.test.run_sql(&sql).await;
            let (before, after) = (content(&backup.old).await, content(&new.0).await);
            let missing: Vec<_> = before.difference(&after).collect();
            let more: Vec<_> = after.difference(&before).collect();
            assert!(
                missing.is_empty() && more.is_empty(),
                "missing {missing:#?}\nmore {more:#?}"
            );
            let media = &backup.old.places.media_directory;
            for (from, to) in [
                (Folder::Originals, Folder::Originals),
                (Folder::ArchiveFiles, Folder::ArchiveFiles),
                (Folder::OldThumbnails, Folder::Thumbnails),
            ] {
                let wanted = files(&media.join(from.path()));
                assert!(!wanted.is_empty());
                assert_eq!(new.folder(to), wanted);
            }

            // The same export again: nothing changes.
            let (code, log) = new.import(backup.target.path(), &[]);
            assert_eq!(code, Some(1), "{log}");
            assert!(log.contains("this archive has documents"), "{log}");
            assert_eq!(content(&new.0).await, after);
        }
    }
}

on_every_old_system! {
    async fn a_failed_restore_does_not_consume_document_numbers(old: Installation) {
        let system = old.places.database.system();
        let backup = Backup::new(old).await;
        backup.run_well(&[]);
        let new = Empty::new(system).await;
        let folder = backup.target.path();
        let path = backup.records().into_iter()
            .filter_map(|record| record["__exported_file_name__"].as_str().map(|name| folder.join(name)))
            .next_back().unwrap();
        fs::write(&path, "different contents").unwrap();
        let (code, log) = new.import(folder, &["--batch-size", "1"]);
        assert_eq!(code, Some(1), "{log}");
        assert!(log.contains("another content"), "{log}");
        assert!(new.folder(Folder::Originals).is_empty());
        assert_eq!(new.0.rows("last_document_id", "depaper_installation").await, ["0"]);
    }
}

#[tokio::test]
async fn a_thumbnail_already_there_survives_the_restore() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&[]);
    let new = Empty::new(System::Sqlite).await;
    let folder = new.0.places.media_directory.join(Folder::Thumbnails.path());
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(depaper_storage::thumbnail_name(1));
    fs::write(&path, "kept").unwrap();
    let (code, log) = new.import(backup.target.path(), &[]);
    assert_eq!(fs::read(path).unwrap(), b"kept");
    assert_eq!(code, Some(1), "{log}");
    assert!(new.folder(Folder::Originals).is_empty());
}

#[tokio::test]
async fn only_an_interrupted_restore_accounts_for_the_first_originals() {
    use depaper_core::{Archive, OldFiles, Restore, RestoredFile, RestoredFiles};
    use depaper_storage::{ExportSource, MediaStore};

    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&[]);
    let new = Empty::new(System::Sqlite).await;
    let folder = backup.target.path();
    let from = backup
        .records()
        .into_iter()
        .find_map(|record| record["__exported_file_name__"].as_str().map(str::to_owned))
        .unwrap();
    let source = folder.join(&from);
    let bytes = fs::read(&source).unwrap();
    let originals = new.0.places.media_directory.join(Folder::Originals.path());
    let archive = Archive::new(new.0.start().await.unwrap());
    let restore = Restore::new(
        &archive,
        MediaStore::open(&new.0.places.media_directory).unwrap(),
        OldFiles::new(|_| async { Ok(Vec::new()) }),
        ExportSource::new(folder),
        folder.join("manifest.json"),
        None,
    );
    let batch = [RestoredFiles {
        files: vec![RestoredFile {
            what: "first".into(),
            from,
            folder: Folder::Originals,
            to: "Bills//./started.txt".into(),
            checksum: None,
        }],
        ..RestoredFiles::default()
    }];
    restore
        .alone(async |work| restore.store(work, &batch).await)
        .await
        .unwrap()
        .unwrap();
    drop(restore);
    archive.close().await;
    let first = originals.join("Bills/started.txt");
    let check = || {
        let (code, log) = new.import(folder, &[]);
        assert_eq!(code, Some(1), "{log}");
        assert!(log.contains("never had a document"), "{log}");
        assert_eq!(fs::read(&first).unwrap(), bytes);
    };
    // Neither ordinary startup nor a different file gets the exception.
    new.0.start_fails(&["never had a document"]).await;
    let other = originals.join("unrelated");
    fs::write(&other, "not an import").unwrap();
    check();
    assert_eq!(fs::read(&other).unwrap(), b"not an import");
    fs::remove_file(other).unwrap();
    fs::write(&source, "a different source").unwrap();
    check();
    fs::write(&source, &bytes).unwrap();
    let (code, log) = new.import(folder, &[]);
    assert_eq!(code, Some(0), "{log}");
    assert!(!first.exists());
    assert_eq!(fs::read(&source).unwrap(), bytes);
    assert!(
        new.0
            .rows("task_id", "depaper_unfinished_imports")
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn a_records_only_restore_accepts_existing_media_and_leaves_it_alone() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&["--data-only"]);
    let new = Empty::new(System::Sqlite).await;
    let originals = new.0.places.media_directory.join(Folder::Originals.path());
    fs::create_dir_all(&originals).unwrap();
    fs::write(originals.join("already.txt"), b"already here").unwrap();
    let before = new.folder(Folder::Originals);
    for _ in 0..2 {
        let (code, log) = new.import(backup.target.path(), &["--data-only"]);
        assert_eq!(code, Some(0), "{log}");
        assert_eq!(new.folder(Folder::Originals), before);
        assert!(!new.0.rows("id", "depaper_documents").await.is_empty());
    }
}

#[tokio::test]
async fn recovery_without_a_phrase_is_explicit_and_never_weakens_a_login() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup
        .old
        .test
        .run_sql("UPDATE depaper_workflows SET is_enabled=TRUE")
        .await;
    let protected = backup.old.rows("user_id", "depaper_second_factors").await;
    assert!(!protected.is_empty());
    let recovery = ["--skip-secrets"];
    let new = Empty::new(System::Sqlite).await;
    let folder = backup.target.path();
    backup.run_well(&[]);
    assert_eq!(new.import(folder, &recovery).0, Some(1));
    backup.run_well(&["--passphrase", PHRASE]);
    for option in [
        &["--skip-secrets", "--passphrase", PHRASE][..],
        &["--skip-secrets", "--data-only"],
    ] {
        assert_eq!(new.import(folder, option).0, Some(2));
    }
    let (code, log) = new.import(folder, &recovery);
    assert_eq!(code, Some(0), "{log}");
    assert!(log.contains("createsuperuser") && log.contains("disabled") && !log.contains(PHRASE));
    let active = new.0.rows("id", "depaper_users WHERE is_active").await;
    assert!(protected.iter().all(|id| !active.contains(id)));
    for source in [
        "depaper_share_links",
        "depaper_share_link_bundles",
        "depaper_second_factors",
        "depaper_mail_rules WHERE is_enabled",
        "depaper_workflows WHERE is_enabled",
        "depaper_workflow_actions WHERE passwords IS NOT NULL",
        "depaper_workflow_webhooks WHERE headers IS NOT NULL",
        "depaper_configuration WHERE name LIKE '%api_key'",
    ] {
        assert!(new.0.rows("1", source).await.is_empty(), "{source}");
    }
    let table = "depaper_documents ORDER BY id";
    assert_eq!(
        backup.old.rows("id", table).await,
        new.0.rows("id", table).await
    );
    let links = Folder::ShareLinkBundles;
    assert!(new.folder(links).is_empty());
}

#[tokio::test]
async fn recovery_discards_encrypted_mail_in_a_reference_backup() {
    let folder = tempfile::tempdir().unwrap();
    example(folder.path(), FIELD, FIELD, 1_000_000);
    let new = Empty::new(System::Sqlite).await;
    let (code, log) = new.import(folder.path(), &["--skip-secrets"]);
    assert_eq!(code, Some(0), "{log}");
    assert!(log.contains("mail") && !log.contains(FIELD));
    assert_eq!(
        new.0
            .rows("id", "depaper_mail_accounts WHERE refresh_token IS NULL")
            .await,
        ["1"]
    );
    let target = tempfile::tempdir().unwrap();
    let mut command = program(
        &new.0.places,
        "another key of the tests",
        "document_exporter",
    );
    let (code, log) = answer(
        command
            .arg("--data-only")
            .arg(target.path())
            .output()
            .unwrap(),
    );
    assert_eq!(code, Some(0), "{log}");
    let rows: Vec<Value> =
        serde_json::from_slice(&fs::read(target.path().join("manifest.json")).unwrap()).unwrap();
    let account = rows
        .iter()
        .find(|r| r["model"] == "paperless_mail.mailaccount")
        .unwrap();
    assert!(account["fields"]["password"] == "");
}

#[tokio::test]
async fn protected_backups_keep_their_passphrase_file_outside_the_target() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&[]);
    let folder = backup.target.path();
    let home = tempfile::tempdir().unwrap();
    let key = folder.join("private.txt");
    let alias = home.path().join("key");
    std::os::unix::fs::symlink(&key, &alias).unwrap();
    fs::write(&key, PHRASE).unwrap();
    let before = fs::read(folder.join("manifest.json")).unwrap();
    for (path, extra) in [(&key, &["-d"][..]), (&alias, &[][..])] {
        let mut args = vec!["--passphrase-file", path.to_str().unwrap()];
        args.extend_from_slice(extra);
        let (status, log) = backup.run(&args);
        assert!(key.is_file(), "removed the file needed for recovery");
        assert!(
            status == Some(1) && log.contains("outside") && !log.contains(PHRASE),
            "{log}"
        );
        assert!(fs::read(folder.join("manifest.json")).unwrap() == before);
    }
}

#[tokio::test]
async fn protected_backups_replace_only_verified_archives_for_the_same_phrase() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let nightly = backup.target.path().join("nightly.zip");
    let other = backup.target.path().join("other.zip");
    let write = ["-z", "-zn", "nightly", "--passphrase", PHRASE];
    backup.run_well(&write);
    let original = fs::read(&nightly).unwrap();
    let wrong = ["-z", "-zn", "nightly", "--passphrase", "a different phrase"];
    assert_eq!(backup.run(&wrong).0, Some(1));
    assert!(fs::read(&nightly).unwrap() == original);
    backup.run_well(&write);
    assert!(fs::read(&nightly).unwrap() != original);
    backup.run_well(&["-z", "-zn", "other", "--passphrase", "a different phrase"]);
    let kept = fs::read(&other).unwrap();
    backup.run_well(&["-z", "-zn", "next", "-d", "--passphrase", PHRASE]);
    assert!(!nightly.exists());
    assert!(fs::read(&other).unwrap() == kept);
}

async fn ready_bundle() -> Backup {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let media = depaper_storage::MediaStore::open(&backup.old.places.media_directory).unwrap();
    let folder = Folder::ShareLinkBundles;
    fs::create_dir_all(media.folder(folder)).unwrap();
    let name = "private-token-213.zip";
    fs::write(media.folder(folder).join(name), "test content").unwrap();
    let sum = media.checksum(folder, name).unwrap().sha256;
    backup.old.test.run_sql(&format!(
        "UPDATE depaper_share_link_bundles SET slug = 'private-token-213', status='ready', file_path='{name}', file_checksum='{sum}'"
    )).await;
    backup
}

#[tokio::test]
async fn protected_backups_do_not_leave_plain_link_names_alongside() {
    let backup = ready_bundle().await;
    backup.run_well(&[]);
    let plain = backup
        .target
        .path()
        .join("share_link_bundles/private-token-213.zip");
    assert!(plain.is_file());
    let (code, log) = backup.run(&["--passphrase", PHRASE]);
    assert!(code == Some(1) && log.contains("fresh folder") && !log.contains("private-token-213"));
    assert_eq!(fs::read_to_string(plain).unwrap(), "test content");
}

#[tokio::test]
async fn protected_backups_never_print_the_link_on_a_restore_conflict() {
    let backup = ready_bundle().await;
    backup.run_well(&["--passphrase", PHRASE]);
    let saved = files(backup.target.path());
    assert!(
        saved
            .iter()
            .all(|(name, data)| !name.contains("private-token-213")
                && !data.contains("private-token-213"))
    );
    let new = Empty::new(System::Sqlite).await;
    new.0.start().await.unwrap();
    let folder = new
        .0
        .places
        .media_directory
        .join(Folder::ShareLinkBundles.path());
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("private-token-213.zip"), "keep this").unwrap();
    let (code, log) = new.import(backup.target.path(), &["--passphrase", PHRASE]);
    assert_eq!(code, Some(1));
    assert!(log.contains("share link bundle") && !log.contains("private-token-213"));
    assert_eq!(
        fs::read_to_string(folder.join("private-token-213.zip")).unwrap(),
        "keep this"
    );
}

const PHRASE: &str = "the test backup façade";

fn saved_metadata(backup: &Backup) -> Value {
    serde_json::from_slice(&fs::read(backup.target.path().join("metadata.json")).unwrap()).unwrap()
}

#[tokio::test]
async fn protected_backups_need_the_phrase_and_every_value_intact() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let options = ["--passphrase", PHRASE];
    let write = || {
        let log = backup.run_well(&options);
        assert!(!log.contains(PHRASE));
        (saved_metadata(&backup), backup.records())
    };
    let (meta, records) = write();
    let (again, mut changed) = write();
    assert_eq!(meta["depaper"]["format"], 3);
    assert_ne!(
        meta["__crypto__"]["__salt_hex__"],
        again["__crypto__"]["__salt_hex__"]
    );
    let mut protected = 0;
    for (before, after) in records.iter().zip(&changed) {
        for (name, value) in before["fields"].as_object().unwrap() {
            if value.get("__protected__").is_some() {
                assert!(after["fields"][name] != *value);
                protected += 1;
            }
        }
    }
    assert!(protected >= 8);
    let new = Empty::new(System::Sqlite).await;
    let refuse = |args: &[&str]| {
        let (code, log) = new.import(backup.target.path(), args);
        assert_eq!(code, Some(1));
        assert!(log.contains("passphrase") && !log.contains(PHRASE), "{log}");
        assert!(!new.0.places.data_directory.join("depaper.sqlite3").exists());
    };
    refuse(&[]);
    refuse(&["--passphrase", "some other test phrase"]);
    // Nothing about the protected fields has changed. A new delivery
    // address must invalidate the main manifest nevertheless.
    let mut redirected = changed.clone();
    let account = redirected
        .iter_mut()
        .find(|row| row["model"] == "paperless_mail.mailaccount")
        .unwrap();
    account["fields"]["imap_server"] = "wrong.example.invalid".into();
    fs::write(
        backup.target.path().join("manifest.json"),
        serde_json::to_vec(&redirected).unwrap(),
    )
    .unwrap();
    refuse(&options);
    let record = changed
        .iter_mut()
        .find(|row| row["model"] == "mfa.authenticator")
        .unwrap();
    record["fields"]["data"] = Value::Null;
    fs::write(
        backup.target.path().join("manifest.json"),
        serde_json::to_vec(&changed).unwrap(),
    )
    .unwrap();
    refuse(&options);
}

on_every_old_system! {
    async fn protected_backups_keep_credentials_links_and_second_factors(old: Installation) {
        let system = old.places.database.system();
        let backup = Backup::new(old).await;
        let keys=["llm_api_key","remote_ocr_api_key","llm_embedding_api_key"];
        for key in keys {
            backup.old.test.run_sql(&format!("DELETE FROM depaper_configuration WHERE name='{key}'")).await;
            backup.old.test.run_sql(&format!(
                r#"INSERT INTO depaper_configuration (name,value) VALUES ('{key}','"private-test-213-{key}"')"#
            )).await;
        }
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("key");
        fs::write(&file,format!("{PHRASE}\r\n")).unwrap();
        let log = backup.run_well(&["-z", "-sm", "-zn","full.v1", "--passphrase-file", file.to_str().unwrap()]);
        assert!(!log.contains(PHRASE));
        let path = backup.target.path().join("full.v1.zip");
        let unpacked = dir.path().join("files");
        depaper_archive::unpack_export(&path, &unpacked, 1 << 30, Job::new()).unwrap();
        let text = fs::read_to_string(unpacked.join("manifest.json")).unwrap();
        let records: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(!text.contains(PHRASE));
        assert!(!text.contains("private-test-213-")&&!log.contains("private-test-213-"));
        let settings=records.iter().find(|row|row["model"]=="paperless.applicationconfiguration").unwrap();
        for key in keys {
            assert!(settings["fields"][key]["__protected__"].is_string());
        }
        for (model, name) in [
            ("paperless_mail.mailaccount","password"),
            ("mfa.authenticator","data"),
            ("documents.sharelink","slug"),
            ("documents.sharelinkbundle","slug"),
            ("documents.workflowaction","passwords"),
            ("documents.workflowactionwebhook","headers"),
        ] {
            assert!(records.iter().any(|row| row["model"] == model && row["fields"][name]["__protected__"].is_string()), "{model}.{name}");
        }
        let new = Empty::new(system).await;
        let (code, log) = new.import(&path, &["--passphrase",PHRASE]);
        assert_eq!(code,Some(0),"{log}");
        let sealed="depaper_configuration WHERE name LIKE '%api_key' AND value LIKE 'sealed:1:%'";
        assert_eq!(new.0.rows("name",sealed).await.len(),3);
        assert!(protected_records(&backup.old,&backup.key) == protected_records(&new.0,"another key of the tests"));
        for (table, columns) in [
            ("depaper_second_factors","user_id, kind, secret"),
            ("depaper_share_links","id, slug"),
            ("depaper_share_link_bundles","id, slug"),
        ] {
            // JSON whitespace and the database row order are not part of the backup.
            let canonical = |rows: Vec<String>| {
                let mut values: Vec<_> = rows.iter().map(|row| compact(&format!("{table}: {row}"))).collect();
                values.sort();
                values
            };
            assert!(canonical(backup.old.rows(columns,table).await)==canonical(new.0.rows(columns,table).await),"{table}");
        }
    }
}

// The synthetic Fernet example in #213, also used in the token records that never become logins.
const FIELD: &str = "674141414141426c555f45414141414141414141414141414141414141414141414754707931614c7869565278377643612d4a47656a31304f5a6b45523143733044502d4f7036384f766d4539337a4d716c7850326770526e66707a3878364c6f413d3d";

fn example(folder: &Path, mail: &str, social: &str, rounds: i64) {
    let metadata = serde_json::json!({"version":"3.6.3","__crypto__":{
        "__key_algo__":"pbkdf2_sha256","__key_iters__":rounds,"__key_size__":32,
        "__salt_hex__":"000102030405060708090a0b0c0d0e0f"
    }});
    let records = serde_json::json!([
        {"pk":1,"model":"paperless_mail.mailaccount","fields":{
            "name":"For letters","owner":null,"imap_server":"letters.invalid","imap_port":993,
            "imap_security":1,"username":"reader","password":mail,"is_token":false,
            "refresh_token":FIELD,"expiration":null,"character_set":"UTF-8","account_type":1
        }},
        {"pk":2,"model":"socialaccount.socialtoken","fields":{"token":social,"token_secret":""}}
    ]);
    fs::write(folder.join("metadata.json"), metadata.to_string()).unwrap();
    fs::write(folder.join("manifest.json"), records.to_string()).unwrap();
}

#[tokio::test]
async fn protected_fields_are_checked_before_the_first_change() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path();
    let new = Empty::new(System::Sqlite).await;
    new.0.start().await.unwrap();
    let before = new.0.content().await;
    let media = files(&new.0.places.media_directory);
    let pass = ["--passphrase", "pässword"];
    for (mail, social, rounds, arguments, reason) in [
        (FIELD, FIELD, 1_000_000, &[][..], "passphrase"),
        (
            FIELD,
            FIELD,
            1_000_000,
            &["--passphrase", "wrong phrase"],
            "damaged",
        ),
        (&FIELD[..198], FIELD, 1_000_000, &pass, "damaged"),
        (FIELD, "broken", 1_000_000, &pass, "damaged"),
        (FIELD, FIELD, 10_000_000_000, &pass, "iterations"),
    ] {
        example(source, mail, social, rounds);
        let (code, log) = new.import(source, arguments);
        assert!(
            !["tok-ä", FIELD, "pässword", "wrong phrase"]
                .iter()
                .any(|text| log.contains(text))
        );
        assert_eq!(code, Some(1), "{log}");
        assert!(log.contains(reason), "{log}");
        assert!(before == new.0.content().await);
        assert!(media == files(&new.0.places.media_directory));
    }
}

fn entries(root: &Path) -> BTreeSet<std::path::PathBuf> {
    let mut names = BTreeSet::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for file in fs::read_dir(dir).unwrap() {
            let file = file.unwrap();
            // Startup records the error in the normal log, even on a fresh installation.
            if file.path() == root.join("log") {
                continue;
            }
            if file.file_type().unwrap().is_dir() {
                pending.push(file.path());
            }
            names.insert(file.path().strip_prefix(root).unwrap().to_path_buf());
        }
    }
    names
}

#[tokio::test]
async fn protected_fields_fail_before_opening_a_new_archive() {
    let source = tempfile::tempdir().unwrap();
    example(source.path(), FIELD, FIELD, 1_000_000);
    let new = Empty::new(System::Sqlite).await;
    let data = &new.0.places.data_directory;
    let before = entries(data);
    let (code, log) = new.import(source.path(), &["--passphrase", "not the key"]);
    assert_eq!(code, Some(1), "{log}");
    assert!(log.contains("damaged"), "{log}");
    assert_eq!(entries(data), before);
}

#[tokio::test]
async fn protected_fields_never_become_literal_passwords_on_null_settings() {
    let source = tempfile::tempdir().unwrap();
    example(source.path(), FIELD, FIELD, 1_000_000);
    fs::write(
        source.path().join("metadata.json"),
        r#"{"version":"3.6.3","__crypto__":null}"#,
    )
    .unwrap();
    let new = Empty::new(System::Sqlite).await;
    let (code, log) = new.import(source.path(), &["--passphrase", "pässword"]);
    assert_eq!(code, Some(1), "{log}");
    assert!(log.contains("encryption settings"), "{log}");
}

#[tokio::test]
async fn protected_fields_refuse_a_pipe_without_waiting_for_a_writer() {
    use rustix::fs::{CWD, FileType, Mode, mknodat};
    let source = tempfile::tempdir().unwrap();
    example(source.path(), FIELD, FIELD, 1_000_000);
    let pipe = source.path().join("pipe");
    mknodat(CWD, &pipe, FileType::Fifo, Mode::RUSR | Mode::WUSR, 0).unwrap();
    let new = Empty::new(System::Sqlite).await;
    let mut command = program(
        &new.0.places,
        "another key of the tests",
        "document_importer",
    );
    let mut child = command
        .arg(source.path())
        .arg("--passphrase-file")
        .arg(pipe)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed().as_secs() >= 8 {
            let _ = child.kill();
            let _ = child.wait();
            panic!("reading a passphrase waited for the other end of the pipe");
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
    let (code, log) = answer(child.wait_with_output().unwrap());
    assert_eq!(code, Some(1), "{log}");
    assert!(log.contains("regular file"), "{log}");
}

on_every_old_system! {
    async fn protected_mail_reaches_the_archive_under_its_own_key(old: Installation) {
        let folder = tempfile::tempdir().unwrap();
        example(folder.path(), FIELD, FIELD, 1_000_000);
        let new = Empty::new(old.places.database.system()).await;
        let private = tempfile::tempdir().unwrap();
        let file = private.path().join("phrase");
        fs::write(&file, "pässword\r\n").unwrap();
        let options = ["--passphrase-file", file.to_str().unwrap()];
        let (code, log) = new.import(folder.path(), &options);
        assert!(
            !["tok-ä", FIELD, "pässword"]
                .iter()
                .any(|text| log.contains(text))
        );
        assert_eq!(code, Some(0), "{log}");
        let protected = "depaper_mail_accounts WHERE password LIKE 'sealed:1:%' AND refresh_token LIKE 'sealed:1:%'";
        assert_eq!(new.0.rows("id", protected).await, ["1"]);
        // Only the explicit, separate command to make a plain export may write a readable password.
        let output = tempfile::tempdir().unwrap();
        let mut export = program(
            &new.0.places,
            "another key of the tests",
            "document_exporter",
        );
        let (code, log) = answer(
            export
                .arg("--data-only")
                .arg(output.path())
                .output()
                .unwrap(),
        );
        assert_eq!(code, Some(0), "{log}");
        let data = fs::read(output.path().join("manifest.json")).unwrap();
        let records: Vec<Value> = serde_json::from_slice(&data).unwrap();
        let account = records
            .iter()
            .find(|r| r["model"] == "paperless_mail.mailaccount")
            .unwrap();
        assert!(
            account["fields"]["password"] == "tok-ä" && account["fields"]["refresh_token"] == "tok-ä"
        );
    }
}

#[tokio::test]
async fn imported_mail_passwords_are_protected_before_the_server_starts() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&[]);
    let new = Empty::new(System::Sqlite).await;
    let (code, log) = new.import(backup.target.path(), &[]);
    assert_eq!(code, Some(0), "{log}");
    let accounts = "depaper_mail_accounts";
    assert!(!new.0.rows("id", accounts).await.is_empty());
    let plain = format!("{accounts} WHERE password NOT LIKE 'sealed:1:%'");
    assert!(new.0.rows("id", &plain).await.is_empty());
}

#[tokio::test]
async fn recovery_keeps_the_last_copy_after_backup_rotation() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&[]);
    let new = Empty::new(System::Sqlite).await;
    new.0.start().await.unwrap();
    let media = depaper_storage::MediaStore::open(&new.0.places.media_directory).unwrap();
    let dir = media.folder(Folder::Originals);
    fs::create_dir_all(&dir).unwrap();
    let original = dir.join("first.txt");
    fs::write(&original, b"the only copy").unwrap();
    let identity = media.identity(Folder::Originals, "first.txt").unwrap();
    let checksum = media
        .checksum(Folder::Originals, "first.txt")
        .unwrap()
        .sha256;
    let export = tempfile::tempdir().unwrap();
    fs::write(export.path().join("manifest.json"), b"[]").unwrap();
    fs::write(export.path().join("letter.txt"), b"a replacement").unwrap();
    let note = serde_json::json!({
        "attempt": "fab28e67-c9c6-40cf-b952-f4046a0ad7b4",
        "export": export.path().join("manifest.json"),
        "files": [["originals","first.txt",identity.as_str(),1,checksum,"letter.txt"]],
        "left_out": []
    });
    let sql = format!(
        "INSERT INTO depaper_unfinished_imports (task_id, note) VALUES (-1, '{}')",
        note.to_string().replace('\'', "''")
    );
    new.0.test.run_sql(&sql).await;
    let (code, log) = new.import(backup.target.path(), &["--data-only"]);
    assert_eq!(code, Some(0), "{log}");
    assert_eq!(fs::read(&original).unwrap(), b"the only copy");
}

#[tokio::test]
async fn no_document_can_skip_the_file_checks_with_an_invalid_id() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&[]);
    let new = Empty::new(System::Sqlite).await;
    let mut records = backup.records();
    let folder = backup.target.path();
    for invalid in [0, -1] {
        let entry = records
            .iter_mut()
            .find(|row| row["model"] == "documents.document")
            .unwrap();
        entry["pk"] = invalid.into();
        fs::write(
            folder.join("manifest.json"),
            serde_json::to_vec(&records).unwrap(),
        )
        .unwrap();
        let (code, log) = new.import(folder, &[]);
        assert_eq!(code, Some(1), "{log}");
        assert!(log.contains("positive document ID"), "{log}");
        assert!(new.folder(Folder::Originals).is_empty());
    }
}
