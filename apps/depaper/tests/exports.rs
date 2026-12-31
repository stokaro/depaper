//! The command that writes the backup of an archive, and what is in it.
//!
//! `crates/core/tests/export.rs` has the cases with missing files and with changes during an
//! export.

mod backup;
#[path = "../../../crates/takeover/tests/common/mod.rs"]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use backup::{Backup, Fields, answer};
use common::Installation;
use depaper_core::{Archive, Export, ExportChoices};
use depaper_database::{Database, DatabaseSettings, System};
use depaper_storage::{Folder, MediaStore};
use serde_json::Value;
use sqlx::sqlite::{SqliteConnectOptions, SqliteRow};
use sqlx::{Column, ConnectOptions, Row, SqliteConnection, TypeInfo, ValueRef};

fn names(folder: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(place) = open.pop() {
        for entry in fs::read_dir(place).unwrap() {
            let entry = entry.unwrap();
            match entry.file_type().unwrap().is_dir() {
                true => open.push(entry.path()),
                false => {
                    let path = entry.path();
                    names.insert(path.strip_prefix(folder).unwrap().display().to_string());
                }
            }
        }
    }
    names
}

fn count(records: &[Value]) -> BTreeMap<&str, usize> {
    let mut count = BTreeMap::new();
    for record in records {
        *count.entry(record["model"].as_str().unwrap()).or_default() += 1;
    }
    count
}

on_every_old_system! {
    async fn a_backup_of_an_old_installation_is_complete(old: Installation) {
        let backup = Backup::new(old).await;
        let log = backup.run_well(&[]);
        assert!(log.contains("7 documents, "), "{log}");
        assert!(log.contains("passwords and other secrets"), "{log}");
        let records = backup.records();
        let count = count(&records);
        for (model, expected) in [
            ("documents.document", 10),
            ("documents.customfield", 10),
            ("documents.tag", 6),
            ("documents.note", 3),
            ("documents.sharelink", 3),
            ("documents.sharelinkbundle", 1),
            ("documents.savedviewfilterrule", 54),
            ("documents.workflow", 2),
            ("documents.workflowaction", 9),
            ("documents.ocrtemplatezone", 2),
            ("documents.documentbarcode", 2),
            ("auth.group", 2),
            ("contenttypes.contenttype", 44),
            ("mfa.authenticator", 2),
            ("paperless_mail.mailaccount", 2),
            ("paperless.applicationconfiguration", 1),
            ("socialaccount.socialaccount", 1),
        ] {
            assert_eq!(count.get(model), Some(&expected), "{model}: {count:?}");
        }
        for record in &records {
            for key in ["__exported_file_name__", "__exported_archive_name__", "__exported_thumbnail_name__"] {
                if let Some(name) = record.get(key) {
                    let file = backup.target.path().join(name.as_str().unwrap());
                    assert!(file.is_file(), "{key} of {}: {}", record["pk"], file.display());
                }
            }
        }
        // The same call again changes nothing.
        let before = names(backup.target.path());
        let log = backup.run_well(&["-cj", "-d"]);
        assert!(log.contains("0 files copied"), "{log}");
        assert_eq!(names(backup.target.path()), before);
        assert_eq!(backup.records(), records);
        // A smaller portion gives the same records, and so does one file for each document.
        backup.run_well(&["--batch-size", "1"]);
        assert_eq!(backup.records(), records);
        backup.run_well(&["-sm", "-na", "--no-thumbnail", "--batch-size=3"]);
        let mut apart = backup.records();
        for name in names(backup.target.path()) {
            if name.ends_with("-manifest.json") {
                let part = fs::read(backup.target.path().join(name)).unwrap();
                apart.extend(serde_json::from_slice::<Vec<Value>>(&part).unwrap());
            }
        }
        let key = |record: &Value| {
            let mut record = record.clone();
            for key in ["__exported_archive_name__", "__exported_thumbnail_name__"] {
                record.as_object_mut().unwrap().remove(key);
            }
            record.to_string()
        };
        let is_known = |record: &&Value| record["model"] != "depaper.documentmanifest";
        let apart: BTreeSet<_> = apart.iter().filter(is_known).map(key).collect();
        assert!(apart == records.iter().map(key).collect());
    }
}

/// One row of an old table, as SQLite gives it.
fn old_fields(row: &SqliteRow) -> Fields {
    let mut fields = Fields::new();
    for column in row.columns() {
        let place = column.ordinal();
        let raw = row.try_get_raw(place).unwrap();
        let value = match raw.type_info().name() {
            _ if raw.is_null() => Value::Null,
            "INTEGER" | "BOOLEAN" => row.get_unchecked::<i64, _>(place).into(),
            "REAL" => row.get_unchecked::<f64, _>(place).into(),
            _ => row.get_unchecked::<String, _>(place).into(),
        };
        fields.insert(column.name().into(), value);
    }
    fields
}

async fn old_table(connection: &mut SqliteConnection, sql: &str) -> Vec<Fields> {
    let query = sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()));
    let rows = query.fetch_all(connection).await;
    rows.unwrap_or_else(|error| panic!("{sql}: {error}"))
        .iter()
        .map(old_fields)
        .collect()
}

/// Whether the export says the same as the old database, in the form of the contract.
fn is_same(old: &Value, new: &Value) -> bool {
    if old == new {
        return true;
    }
    match (old, new) {
        (Value::Number(old), Value::Bool(new)) => old.as_i64() == Some(i64::from(*new)),
        (Value::Number(old), Value::String(new)) => old.as_f64() == new.parse().ok(),
        (Value::Number(old), Value::Number(new)) => old.as_f64() == new.as_f64(),
        (Value::String(old), Value::String(new)) => {
            // A time has six digits there and three here.
            let time = old.replacen(' ', "T", 1);
            new.strip_suffix('Z')
                .is_some_and(|new| time == new.trim_end_matches(".000") || time.starts_with(new))
        }
        // JSON is a text there.
        (Value::String(old), new) => {
            serde_json::from_str::<Value>(old).is_ok_and(|old| old == *new)
        }
        _ => false,
    }
}

/// `docs/export.md` has the reason for each of them.
const DIFFERENCES: [&str; 13] = [
    "auditlog.logentry.actor_email",
    "auditlog.logentry.additional_data",
    "auditlog.logentry.changes",
    "auditlog.logentry.content_type",
    "auditlog.logentry.object_repr",
    "documents.document.content_length is not in the export",
    "documents.document.modified",
    "documents.document.tags",
    "documents.document.transaction_id",
    "documents.note.deleted_at",
    "documents.note.transaction_id",
    "documents.sharelink.deleted_at",
    "documents.sharelink.transaction_id",
];

/// Another file that has taken the place of a ZIP does not belong in a backup.
#[tokio::test]
async fn the_export_leaves_a_replaced_zip_alone() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let DatabaseSettings::Sqlite { file, .. } = &backup.old.places.database else {
        panic!()
    };
    let folder = Folder::ShareLinkBundles;
    let media = MediaStore::open(&backup.old.places.media_directory).unwrap();
    fs::create_dir_all(media.folder(folder)).unwrap();
    let path = media.folder(folder).join("test.zip");
    fs::write(&path, "original").unwrap();
    let sum = media.checksum(folder, "test.zip").unwrap().sha256;
    let mut connection = common::open_sqlite(file).await;
    sqlx::query("UPDATE depaper_share_link_bundles SET status = 'ready', file_path = 'test.zip', file_checksum = ?")
        .bind(sum).execute(&mut connection).await.unwrap();
    fs::write(&path, "replaced").unwrap();
    let log = backup.run_well(&[]);
    assert!(
        log.contains("the file of the share link bundle 1 is not in the export"),
        "{log}"
    );
    assert!(
        names(backup.target.path())
            .iter()
            .all(|name| !name.ends_with(".zip"))
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "replaced");

    // A previous export at the same address may still contain another member.
    fs::write(&path, "original").unwrap();
    backup.run_well(&[]);
    let zip = names(backup.target.path())
        .into_iter()
        .find(|name| name.ends_with(".zip"))
        .unwrap();
    let exported = backup.target.path().join(zip);
    assert_eq!(fs::read_to_string(&exported).unwrap(), "original");
    fs::write(&path, "next set").unwrap();
    let next = media.checksum(folder, "test.zip").unwrap().sha256;
    sqlx::query("UPDATE depaper_share_link_bundles SET packing = packing + 1, file_checksum = ?")
        .bind(next)
        .execute(&mut connection)
        .await
        .unwrap();
    fs::write(&path, "replaced").unwrap();
    backup.run_well(&["--delete"]);
    assert!(!exported.exists());
    assert_eq!(fs::read_to_string(path).unwrap(), "replaced");
}

/// Each field of each record is the one of the old database, apart from what
/// `docs/export.md` names.
#[tokio::test]
async fn the_records_are_those_of_the_old_database() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&["--data-only"]);
    let old_file = backup.old.old_file();
    let options = SqliteConnectOptions::new()
        .filename(old_file)
        .read_only(true);
    let mut old = options.connect().await.unwrap();
    let mut differences = BTreeMap::<String, Vec<String>>::new();
    let mut found = BTreeMap::<String, BTreeSet<i64>>::new();
    let mut permissions = BTreeMap::new();
    let records = backup.records();
    for record in &records {
        if record["model"] == "auth.permission" {
            permissions.insert(
                record["pk"].as_i64().unwrap(),
                record["fields"]["codename"].clone(),
            );
        }
    }
    for record in &records {
        let model = record["model"].as_str().unwrap();
        let id = record["pk"].as_i64().unwrap();
        let fields = record["fields"].as_object().unwrap();
        let number = |name: &str| fields[name].as_i64().unwrap_or_default();
        let table = match model {
            "depaper.installation" | "auth.permission" | "contenttypes.contenttype" => continue,
            "guardian.userobjectpermission" | "guardian.groupobjectpermission" => continue,
            model => model.replace('.', "_"),
        };
        // Some records have no number of their own in Depaper.
        let condition = match model {
            "documents.customfieldinstance" => format!(
                "document_id = {} AND field_id = {}",
                number("document"),
                number("field")
            ),
            "documents.uisettings" | "mfa.authenticator" => {
                let kind = fields.get("type").and_then(Value::as_str);
                let kind = kind
                    .map(|kind| format!(" AND type = '{kind}'"))
                    .unwrap_or_default();
                format!("user_id = {}{kind}", number("user"))
            }
            "documents.documentbarcode" => format!(
                "document_id = {} AND value = '{}'",
                number("document"),
                fields["value"].as_str().unwrap()
            ),
            _ => format!("id = {id}"),
        };
        let rows = old_table(
            &mut old,
            &format!("SELECT * FROM {table} WHERE {condition}"),
        )
        .await;
        let Some(row) = rows.first() else {
            differences
                .entry(format!("{model}: not there before"))
                .or_default()
                .push(id.to_string());
            continue;
        };
        let old_id = row["id"].as_i64().unwrap();
        found.entry(table.clone()).or_default().insert(old_id);
        for (name, value) in fields {
            let old_value = match (row.get(name), row.get(&format!("{name}_id"))) {
                (Some(value), _) | (None, Some(value)) => value.clone(),
                (None, None) => {
                    // A list of links has a table.
                    let link = match (model, name.as_str()) {
                        ("auth.user", "user_permissions") | ("auth.group", "permissions") => {
                            let own = model.trim_start_matches("auth.");
                            let sql = format!(
                                "SELECT codename FROM {table}_{name} JOIN auth_permission \
                                 ON auth_permission.id = permission_id WHERE {own}_id = {old_id}"
                            );
                            let codes = old_table(&mut old, &sql).await;
                            let old: BTreeSet<_> = codes
                                .iter()
                                .map(|row| row["codename"].to_string())
                                .collect();
                            let new = value.as_array().unwrap().iter();
                            let new = new.map(|id| permissions[&id.as_i64().unwrap()].to_string());
                            assert_eq!(old, new.collect(), "{model} {id}");
                            continue;
                        }
                        _ => format!(
                            "SELECT * FROM {table}_{name} WHERE {}_id = {old_id} ORDER BY id",
                            table.split_once('_').unwrap().1.trim_start_matches("mail_")
                        ),
                    };
                    let rows = old_table(&mut old, &link).await;
                    let own = format!("{}_id", table.rsplit('_').next().unwrap());
                    let ids = rows.iter().map(|row| {
                        let mut others = row
                            .iter()
                            .filter(|(name, _)| *name != "id" && **name != own);
                        others.next().unwrap().1.clone()
                    });
                    let mut ids: Vec<_> = ids.collect();
                    let mut new = value.as_array().unwrap().clone();
                    let order = |id: &Value| id.as_i64();
                    ids.sort_by_key(order);
                    new.sort_by_key(order);
                    if ids != new {
                        differences
                            .entry(format!("{model}.{name}"))
                            .or_default()
                            .push(format!("{id}: {ids:?} -> {new:?}"));
                    }
                    continue;
                }
            };
            if !is_same(&old_value, value) {
                differences
                    .entry(format!("{model}.{name}"))
                    .or_default()
                    .push(format!("{id}: {old_value} -> {value}"));
            }
        }
        for name in row.keys() {
            let short = name.strip_suffix("_id").unwrap_or(name);
            if name != "id" && !fields.contains_key(name) && !fields.contains_key(short) {
                differences
                    .entry(format!("{model}.{name} is not in the export"))
                    .or_default();
            }
        }
    }
    for (table, ids) in &found {
        let rows = old_table(&mut old, &format!("SELECT id FROM {table}")).await;
        let left: Vec<_> = rows
            .iter()
            .map(|row| row["id"].as_i64().unwrap())
            .filter(|id| !ids.contains(id))
            .collect();
        if !left.is_empty() {
            differences
                .entry(format!("{table}: left out"))
                .or_default()
                .push(format!("{left:?}"));
        }
    }
    // The fixture lacks the ZIP. No path or build information may go out.
    for (field, change) in [
        ("status", r#"1: "ready" -> "failed""#),
        ("built_at", r#"1: "2026-12-22 23:12:03.060837" -> null"#),
        (
            "file_path",
            r#"1: "uPAI2WN2cw3V3pvrOETm8AE4gvLpheXrIZYhiIYfDCRMyGsW08.zip" -> """#,
        ),
        ("size_bytes", "1: 35141 -> null"),
        (
            "last_error",
            r#"1: null -> {"exception_type":"QuarantinedBundle"}"#,
        ),
    ] {
        let name = format!("documents.sharelinkbundle.{field}");
        assert_eq!(
            differences.remove(&name),
            Some(vec![change.to_owned()]),
            "{name}"
        );
    }
    let found: Vec<_> = differences.keys().map(String::as_str).collect();
    assert_eq!(found, DIFFERENCES, "{differences:#?}");
}

/// Tables that are not in an export. `docs/export.md` names the ones that a user can miss, and
/// the others are for the work of the server.
const OTHER_TABLES: [&str; 24] = [
    "depaper_api_tokens",
    "depaper_file_identities",
    "depaper_folder_files",
    "depaper_job_runs",
    "depaper_live_events",
    "depaper_mails_in_work",
    "depaper_processed_mails",
    "depaper_provider_sign_ins",
    // The restored scan is a finished task and never starts its parts again.
    "depaper_scan_parts",
    // Keep both original files, but do not pair new pages with scans from another server.
    "depaper_scan_sides",
    "depaper_schema_migrations",
    "depaper_schema_migrations_log",
    "depaper_search_stamps",
    "depaper_sessions",
    "depaper_tasks",
    "depaper_unfinished_bundle_files",
    "depaper_unfinished_imports",
    "depaper_unfinished_moves",
    "depaper_unfinished_removals",
    "depaper_upload_keys",
    "depaper_user_email_addresses",
    // A restore must never replay mail queued on the server that made the export.
    "depaper_workflow_deliveries",
    "depaper_workflow_events",
    "depaper_workflow_runs",
];

/// These columns are not in an export, or only in the order of the records. A new column makes
/// the test fail until it is here, or in `crates/core/src/export`. Those that end with `_fold`
/// or `_sort` are made from another one.
const OTHER_COLUMNS: &[(&str, &[&str])] = &[
    ("depaper_document_barcodes", &["position"]),
    (
        "depaper_document_files",
        &[
            "archive_path_key",
            // The server counts the text again.
            "character_count",
            "has_followed_path",
            "has_own_thumbnail",
            "loss_is_known",
            "lost_files",
            "original_path_key",
        ],
    ),
    ("depaper_document_links", &["position"]),
    // The current file is the newest version that is not in the trash.
    (
        "depaper_documents",
        &["current_file_id", "modified_before_move", "moved_at"],
    ),
    (
        "depaper_installation",
        &[
            "created_at",
            "created_by_version",
            "ignored_old_added_at",
            "old_installation_seen",
            "takeover",
            "takeover_attempt",
            "takeover_finished_at",
            "takeover_last_document_id",
            "takeover_started_at",
            "uuid",
        ],
    ),
    ("depaper_saved_view_rules", &["position"]),
    ("depaper_saved_views", &["name_copy"]),
    ("depaper_share_link_bundle_documents", &["position"]),
    (
        "depaper_share_link_bundles",
        &["file_checksum", "packed_files", "packing"],
    ),
    // The role says it.
    ("depaper_workflow_action_objects", &["object_kind"]),
    ("depaper_workflow_trigger_objects", &["object_kind"]),
    ("depaper_workflow_triggers", &["position"]),
    // Approvals and workflow versions are local. At restore time the triggers
    // determine which schedules need review because exports omit run history.
    (
        "depaper_workflows",
        &[
            "ai_revision",
            "mail_revision",
            "schedule_needs_review",
            "webhook_revision",
        ],
    ),
];

/// Changes one column after the other, and looks whether the export is another one then.
#[tokio::test]
async fn every_column_is_in_the_export_or_has_a_reason() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    // The old installation predates scans. Include one so that changing
    // any of its stored fields must also change this data-only export.
    let key = "0bff8ed6-4d51-4db4-bf85-bf55f92aca15";
    let input = r#"{"filename":"stack.pdf"}"#;
    backup.old.test.run_sql(&format!(
        "INSERT INTO depaper_tasks (id,task_id,kind,trigger_source,status,created_at,input,attempt,is_acknowledged)
         VALUES (9971,'{key}','consume_file','folder_consume','failure',123,'{input}',1,FALSE)"
    )).await;
    let checksum = "a".repeat(64);
    backup
        .old
        .test
        .run_sql(&format!(
            "INSERT INTO depaper_scan_sources (task_id,storage_id,checksum,parts)
         VALUES (9971,'{key}','{checksum}',2)"
        ))
        .await;
    let settings = &backup.old.places.database;
    let DatabaseSettings::Sqlite { file, .. } = settings else {
        panic!()
    };
    let archive = Archive::new(Database::connect(settings).await.unwrap());
    let archive = archive.with_secret_key(&backup.key);
    let manifest = async || {
        let export = Export {
            database: settings.clone(),
            media: MediaStore::open(&backup.old.places.media_directory).unwrap(),
            target: backup.target.path().into(),
            choices: ExportChoices {
                data_only: true,
                ..Default::default()
            },
            version: "1",
        };
        let export = archive.export(export, &|_, _| ()).await;
        let published = export.ok()?.publish().await;
        published.ok()?;
        Some(fs::read(backup.target.path().join("manifest.json")).unwrap())
    };
    let before = manifest().await.unwrap();
    let options = SqliteConnectOptions::new()
        .filename(file)
        .foreign_keys(false);
    let mut database = options.connect().await.unwrap();
    let columns = old_table(
        &mut database,
        "SELECT tables.name AS table_name, columns.name AS name, columns.type AS type \
         FROM sqlite_schema AS tables JOIN pragma_table_xinfo(tables.name) AS columns \
         WHERE tables.type = 'table' AND tables.name LIKE 'depaper_%' AND hidden = 0 \
         ORDER BY tables.name, columns.name",
    )
    .await;
    let text = |column: &Fields, name: &str| column[name].as_str().unwrap().to_owned();
    let mut tables = BTreeMap::<String, Vec<(String, String)>>::new();
    for column in &columns {
        let of_table = tables.entry(text(column, "table_name")).or_default();
        of_table.push((text(column, "name"), text(column, "type")));
    }
    let mut run = async |sql: String| {
        let query = sqlx::raw_sql(sqlx::AssertSqlSafe(sql));
        let done = query.execute(&mut database).await;
        done.map(|done| done.rows_affected())
    };
    let mut left = BTreeMap::<String, Vec<String>>::new();
    let is_made = |name: &str| name.ends_with("_fold") || name.ends_with("_sort");
    for (table, columns) in tables {
        if OTHER_TABLES.contains(&&*table) {
            continue;
        }
        let all: Vec<_> = columns
            .iter()
            .map(|(name, _)| format!("\"{name}\""))
            .collect();
        let all = all.join(", ");
        let save = format!("CREATE TABLE saved AS SELECT {all} FROM {table}");
        run(save).await.unwrap();
        for (name, kind) in columns
            .iter()
            .filter(|(name, _)| name != "id" && !is_made(name))
        {
            let column = format!("\"{name}\"");
            let values = match kind.as_str() {
                "DATE" => vec!["'2001-02-03'".into()],
                "REAL" => vec![format!("COALESCE({column}, 0) + 7")],
                // SQLite has no type for yes and no.
                "INTEGER" | "BIGINT" => vec![
                    format!("COALESCE({column}, 0) + 100000"),
                    format!("NOT {column}"),
                ],
                "TEXT" => vec![format!("COALESCE({column}, '') || 'x'")],
                kind => panic!("the type {kind} of {table}.{name}"),
            };
            // Only one row can have a new value where no two rows may have the same one.
            let conditions = ["TRUE".to_owned(), format!("{column} IS NOT NULL")];
            let mut is_exported = false;
            for (value, condition) in values
                .iter()
                .flat_map(|value| conditions.iter().map(move |condition| (value, condition)))
            {
                let change = format!("UPDATE {table} SET {column} = {value} WHERE {condition}");
                let is_changed = run(change).await.is_ok_and(|rows| rows > 0);
                is_exported |= is_changed && manifest().await.as_ref() != Some(&before);
                if is_exported {
                    break;
                }
            }
            if !is_exported {
                left.entry(table.clone()).or_default().push(name.clone());
            }
            let restore =
                format!("DELETE FROM {table}; INSERT INTO {table} ({all}) SELECT {all} FROM saved");
            run(restore).await.unwrap();
        }
        run("DROP TABLE saved".into()).await.unwrap();
    }
    assert_eq!(manifest().await.unwrap(), before);
    let expected = OTHER_COLUMNS.iter().map(|(table, columns)| {
        let columns = columns.iter().map(|column| (*column).to_owned());
        ((*table).to_owned(), columns.collect())
    });
    assert_eq!(left, expected.collect(), "{left:#?}");
}

/// `docker stop` sends this signal. The program ends while a thread still copies, so the copies
/// have to be gone before that.
#[tokio::test]
async fn a_signal_during_a_copy_leaves_the_last_export_and_no_copy() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    backup.run_well(&[]);
    let before = names(backup.target.path());
    let records = backup.records();
    let originals = MediaStore::open(&backup.old.places.media_directory).unwrap();
    let originals = originals.folder(Folder::Originals);
    for name in names(&originals) {
        let file = fs::File::options()
            .write(true)
            .open(originals.join(name))
            .unwrap();
        file.set_len(64 * 1024 * 1024).unwrap();
    }
    let work = backup.target.path().join(depaper_storage::EXPORT_WORK);
    let copied = || {
        if !work.is_dir() {
            return 0;
        }
        let files = names(&work);
        let sizes = files
            .iter()
            .filter_map(|name| Some(fs::metadata(work.join(name)).ok()?.len()));
        sizes.sum::<u64>()
    };
    let target = backup.target.path().display().to_string();
    let mut program = backup.command(&[&target]);
    let mut program = program
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    while copied() < 1024 * 1024 {
        assert!(
            program.try_wait().unwrap().is_none(),
            "nothing was slow enough"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let signal = std::process::Command::new("kill")
        .args(["-TERM", &program.id().to_string()])
        .status();
    assert!(signal.unwrap().success());
    let (code, log) = answer(program.wait_with_output().unwrap());
    assert_eq!(code, Some(1), "{log}");
    assert!(log.contains("a signal ended the program"), "{log}");
    let mut after = names(backup.target.path());
    after.retain(|name| {
        let marks = ["lock", "empty-start", "other-start"];
        !marks
            .iter()
            .any(|mark| *name == format!("{}/{mark}", depaper_storage::EXPORT_WORK))
    });
    assert_eq!(after, before);
    assert_eq!(backup.records(), records);
}

#[tokio::test]
async fn a_wrong_call_changes_nothing() {
    let backup = Backup::new(Installation::old(System::Sqlite).await).await;
    let places = &backup.old.places;
    fs::create_dir(places.data_directory.join("export")).unwrap();
    // SQLite makes files beside a database that somebody reads, and each command writes into
    // the log.
    let files = || {
        let mut files = names(&places.data_directory);
        files.retain(|name| {
            let is_of_database = name.ends_with("-shm") || name.ends_with("-wal");
            !is_of_database && !name.starts_with("log/")
        });
        files
    };
    let before = files();
    for (options, code, reason) in [
        (&["-z", "-c"][..], 1, "--compare-checksums"),
        (&["-z", "-cj"], 1, "--compare-json"),
        (&["--zip-compression", "stored"], 1, "need --zip"),
        (&["--zip-compression-level", "-3"], 1, "need --zip"),
        (&["-z", "--zip-compression", "zstd"], 1, "issues/534"),
        (&["-z", "--zip-compression", "rar"], 1, "--zip-compression"),
        (
            &["-z", "--zip-compression-level", "-1"],
            1,
            "--zip-compression-level",
        ),
        (
            &["-z", "--zip-compression-level", "10"],
            1,
            "--zip-compression-level",
        ),
        (
            &["-z", "--zip-compression=bzip2", "--zip-compression-level=0"],
            1,
            "--zip-compression-level",
        ),
        (
            &["-z", "--zip-compression=lzma", "--zip-compression-level=1"],
            1,
            "--zip-compression-level",
        ),
        (
            &[
                "-z",
                "--zip-compression=stored",
                "--zip-compression-level=0",
            ],
            1,
            "--zip-compression-level",
        ),
        (&["-z", "-zn", "../other"], 1, "--zip-name"),
        (&["-z", "-zn", "sub/file"], 1, "--zip-name"),
        (&["-z", "-zn", "sub\\file"], 1, "--zip-name"),
        (&["-z", "-zn", ""], 1, "--zip-name"),
        (&["--passphrase", ""], 1, "empty passphrase"),
        (&["--batch-size", "0"], 2, "--batch-size"),
        (&["--unknown"], 2, "--unknown"),
    ] {
        let (found, log) = backup.run(options);
        assert_eq!(found, Some(code), "{options:?}: {log}");
        assert!(log.contains(reason), "{options:?}: {log}");
    }
    for (folder, options, reason) in [
        ("nothing", &[][..], "create it"),
        ("db.sqlite3", &[], "create it"),
        ("media/documents/originals", &[], "PAPERLESS_MEDIA_ROOT"),
        ("consume", &[], "PAPERLESS_CONSUMPTION_DIR"),
        ("", &[], "PAPERLESS_DATA_DIR"),
        ("export", &["-d"], "PAPERLESS_DATA_DIR"),
    ] {
        let target = places.data_directory.join(folder).display().to_string();
        let arguments: Vec<_> = options.iter().copied().chain([&*target]).collect();
        let (code, log) = answer(backup.command(&arguments).output().unwrap());
        assert_eq!(code, Some(1), "{folder}: {log}");
        assert!(log.contains(reason), "{folder}: {log}");
        let is_plain = |sign: char| !sign.is_control() || sign == '\n';
        assert!(log.chars().all(is_plain), "{log:?}");
    }
    assert_eq!(files(), before);
    let help = backup.command(&["--help"]).output().unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    for text in [
        "paperless-ngx cannot import it",
        "API tokens",
        "task history",
        "server settings",
        "new empty folder",
        "separate verified copy",
        "-cj",
        "-sm",
        "--delete",
    ] {
        assert!(help.contains(text), "{help}");
    }
}
