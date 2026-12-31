//! An export of the old installation of the tests, and what becomes of it.

#[path = "../../tests/common/mod.rs"]
mod common;

use depaper_storage::ExportSource;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use depaper_database::{Database, DatabaseSettings, Snapshot, System};
use serde_json::{Map, Value, json};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{AssertSqlSafe, Connection, SqliteConnection};
use tempfile::TempDir;

use common::{Installation, TestDatabase};

use super::Records;
use super::layout::{Model, models};
use super::read::{Exported, read};
use crate::Error;
use crate::old::{Kind, expression};
use crate::on_every_system;
use crate::replace::TABLES;

/// A database of v3.6.3. `tests/reference` explains where it comes from.
const OLD: &str = include_str!("../../tests/data/sqlite.sql");

async fn old_database(place: &Path) -> DatabaseSettings {
    let file = place.join("old.sqlite3");
    let options = SqliteConnectOptions::new().filename(&file);
    // The old tables have conditions with a regular expression.
    let options = options
        .create_if_missing(true)
        .foreign_keys(false)
        .with_regexp();
    let mut link = SqliteConnection::connect_with(&options).await.unwrap();
    sqlx::raw_sql(AssertSqlSafe(OLD))
        .execute(&mut link)
        .await
        .unwrap();
    link.close().await.unwrap();
    DatabaseSettings::sqlite(file)
}

/// The rows of a table with the values as the takeover reads them, as JSON.
async fn rows(old: &mut Snapshot, table: &str, columns: &[(&str, Kind)]) -> Vec<Vec<Value>> {
    let columns = columns.iter().map(|(name, kind)| {
        let value = expression(System::Sqlite, name, *kind);
        match kind {
            // The order of the names in it says nothing.
            Kind::Json => format!("json({value})"),
            _ => value,
        }
    });
    let columns = columns.collect::<Vec<_>>().join(", ");
    let sql = format!("SELECT json_array({columns}) FROM \"{table}\" ORDER BY 1");
    let rows: Vec<(String,)> = old.all(sql).await.unwrap();
    rows.iter()
        .map(|(row,)| serde_json::from_str(row).unwrap())
        .collect()
}

fn columns(model: &Model) -> Vec<(&'static str, Kind)> {
    let own = model
        .columns
        .values()
        .map(|column| (column.name, column.kind));
    [("id", Kind::Int)].into_iter().chain(own).collect()
}

/// The form that a value of the old database has in an export.
fn exported(value: Value, kind: Kind) -> Value {
    match (kind, value) {
        (_, Value::Null) => Value::Null,
        (Kind::Bool, value) => (value != 0).into(),

        (Kind::Time, value) => {
            let nanos = i128::from(value.as_i64().unwrap()) * 1000;
            let time = time::OffsetDateTime::from_unix_timestamp_nanos(nanos).unwrap();
            let format = &time::format_description::well_known::Rfc3339;
            time.format(format).unwrap().into()
        }
        (_, value) => value,
    }
}

/// The records that an export of this database has.
async fn records(old: &mut Snapshot) -> Vec<Value> {
    let mut records = Vec::new();
    for (name, model) in models().iter().filter(|(_, model)| !model.is_ignored) {
        let columns = columns(model);
        for row in rows(old, model.table, &columns).await {
            let mut values = row.into_iter().zip(&columns);
            let (pk, _) = values.next().unwrap();
            let fields = model.columns.keys().zip(values);
            let mut fields: Map<_, _> = fields
                .map(|(field, (value, (_, kind)))| ((*field).into(), exported(value, *kind)))
                .collect();
            for (field, list) in &model.lists {
                let sql = format!(
                    "SELECT {} FROM \"{}\" WHERE {} = {pk} ORDER BY id",
                    list.other_column, list.table, list.own_column
                );
                let others: Vec<(i64,)> = old.all(sql).await.unwrap();
                let others: Vec<_> = others.into_iter().map(|(other,)| other).collect();
                fields.insert((*field).into(), others.into());
            }
            records.push(json!({ "model": name, "pk": pk, "fields": fields }));
        }
    }
    records
}

struct Export(TempDir);

impl Export {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn write(&self, name: &str, records: &[Value]) {
        fs::write(self.0.path().join(name), Value::from(records).to_string()).unwrap();
    }

    async fn read(&self) -> Result<Exported, Error> {
        let (folder, file) = (self.0.path().to_owned(), self.0.path().join("new.sqlite3"));
        let _ = fs::remove_file(&file);
        read(ExportSource::new(&folder), file, None, false).await
    }

    async fn mistake(&self) -> String {
        match self.read().await {
            Ok(_) => "none".into(),
            Err(error) => error.to_string(),
        }
    }
}

#[tokio::test]
async fn separate_document_manifests_without_an_index() {
    for subfolder in ["", "json"] {
        let export = Export::new();
        let mut old = Snapshot::open(&old_database(export.0.path()).await)
            .await
            .unwrap();
        let (documents, main): (Vec<_>, Vec<_>) = records(&mut old)
            .await
            .into_iter()
            .partition(|record| record["model"] == "documents.document");
        assert!(!documents.is_empty());
        export.write("manifest.json", &main);
        let folder = export.0.path().join(subfolder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("unrelated.json"), b"ignored").unwrap();
        for (index, record) in documents.iter().enumerate() {
            let path = folder.join(format!("Note {index}-manifest.json"));
            fs::write(path, serde_json::to_vec(&[record]).unwrap()).unwrap();
        }
        let found = export.read().await.unwrap();
        let mut snapshot = Snapshot::open(&found.database).await.unwrap();
        let count: Vec<(i64,)> = snapshot
            .all("SELECT count(*) FROM documents_document".into())
            .await
            .unwrap();
        assert_eq!(count, [(documents.len() as i64,)]);
        let path = folder.join("Note 0-manifest.json");
        fs::write(&path, b"[").unwrap();
        assert_ne!(export.mistake().await, "none");
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(export.0.path().join("manifest.json"), path).unwrap();
        assert_ne!(export.mistake().await, "none");
    }
}

#[tokio::test]
async fn an_export_becomes_the_old_database_again() {
    let export = Export::new();
    let mut old = Snapshot::open(&old_database(export.0.path()).await)
        .await
        .unwrap();
    export.write("manifest.json", &records(&mut old).await);
    let found = export.read().await.unwrap();
    assert_eq!(found.installation, None);
    let mut new = Snapshot::open(&found.database).await.unwrap();
    let mut count = 0;
    for (name, model) in models().iter().filter(|(_, model)| !model.is_ignored) {
        let columns = columns(model);
        let mut rows_of = async |table: &str, columns: &[(&str, Kind)]| {
            let before = rows(&mut old, table, columns).await;
            assert_eq!(
                rows(&mut new, table, columns).await,
                before,
                "{name} {table}"
            );
            count += before.len();
        };
        rows_of(model.table, &columns).await;
        for list in model.lists.values() {
            let columns = [list.own_column, list.other_column].map(|it| (it, Kind::Int));
            rows_of(&list.table, &columns).await;
        }
    }
    assert!(count > 500, "{count}");
}

/// What an export does not have, see `docs/export.md`.
const NOT_EXPORTED: [&str; 4] = [
    "depaper_api_tokens",
    "depaper_processed_mails",
    "depaper_tasks",
    "depaper_workflow_runs",
];

/// The row with one form for the same JSON. An export has other spaces than the old database.
fn compact(row: &str) -> String {
    let (table, row) = row.split_once(": ").unwrap();
    let values = row.split('|').map(|value| match value.chars().next() {
        Some('{' | '[') => serde_json::from_str(value)
            .map_or_else(|_| value.to_owned(), |json: Value| json.to_string()),
        _ => value.to_owned(),
    });
    format!("{table}: {}", values.collect::<Vec<_>>().join("|"))
}

async fn import(database: &Database, export: &Export) -> Result<(), Error> {
    let folder = export.0.path().to_owned();
    let scratch = export.0.path().join("new.sqlite3");
    let _ = fs::remove_file(&scratch);
    let records = Records::read(ExportSource::new(&folder), scratch).await?;
    records.write(database, true, async |_| Ok(())).await
}

#[tokio::test]
async fn a_full_restore_rechecks_an_empty_archive_after_preflight() {
    let source = Export::new();
    let mut old = Snapshot::open(&old_database(source.0.path()).await)
        .await
        .unwrap();
    source.write("manifest.json", &records(&mut old).await);
    let new = Installation::empty(System::Sqlite).await;
    let database = new.start().await.unwrap();
    let folder = source.0.path();
    let checked = Records::read(ExportSource::new(folder), folder.join("checked.sqlite3"))
        .await
        .unwrap();
    // Other work finished after the command first saw the empty archive.
    import(&database, &source).await.unwrap();
    new.test
        .run_sql("UPDATE depaper_documents SET title = 'Arrived later'")
        .await;
    let before = new.content().await;
    let error = checked
        .write(&database, false, async |_| Ok::<_, Error>(()))
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Export(super::Mistake::NotEmpty)));
    assert!(new.content().await == before);
}

/// The takeover of an installation, and the import of its export into an empty Depaper, have
/// to give the same archive apart from schedule review and local workflow versions.
#[tokio::test]
async fn an_import_gives_the_same_archive_as_the_takeover() {
    let taken = Installation::old(System::Sqlite).await;
    taken.start().await.unwrap();
    let settings = DatabaseSettings::sqlite(taken.old_file());
    let export = Export::new();
    let mut old = Snapshot::open(&settings).await.unwrap();
    export.write("manifest.json", &records(&mut old).await);

    let new = Installation::empty(System::Sqlite).await;
    let database = new.start().await.unwrap();
    import(&database, &export).await.unwrap();
    let is_exported = |row: &String| {
        let table = row.split(':').next().unwrap();
        !NOT_EXPORTED.contains(&table) && table != "depaper_file_identities"
    };
    let content = async |installation: &Installation| {
        // The takeover has looked at the files too.
        let no_files = "UPDATE depaper_document_files SET lost_files = NULL, loss_is_known = 0";
        installation.test.run_sql(no_files).await;
        let content = installation.content().await.into_iter();
        let content = content.filter(is_exported);
        content.map(|row| compact(&row)).collect::<BTreeSet<_>>()
    };
    let mut taken = content(&taken).await;
    // The fixture has one workflow with a schedule, already off. Only an
    // export loses the run history, so only a restore needs a review.
    // Neither path transfers approval for mail or webhooks.
    assert!(taken.remove("depaper_workflows: -|2|0|-|Everything|-1|0|-"));
    assert!(taken.insert("depaper_workflows: -|2|0|-|Everything|-1|1|-".into()));
    assert!(taken.len() > 200, "{}", taken.len());
    let same = async || {
        // This import writes only records. The next start checks its public ZIPs.
        new.start().await.unwrap();
        let mut new = content(&new).await;
        let mut versions = BTreeSet::new();
        for row in new.clone() {
            if let Some(fields) = row.strip_prefix("depaper_workflows: ") {
                let (version, rest) = fields.split_once('|').unwrap();
                assert!(versions.insert(uuid::Uuid::parse_str(version).unwrap()));
                assert!(new.remove(&row));
                assert!(new.insert(format!("depaper_workflows: -|{rest}")));
            }
        }
        let missing: Vec<_> = taken.difference(&new).collect();
        let more: Vec<_> = new.difference(&taken).collect();
        assert!(
            missing.is_empty() && more.is_empty(),
            "missing {missing:#?}\nmore {more:#?}"
        );
        versions
    };
    let before = same().await;
    assert!(!before.is_empty());
    // The second time, every record is there already.
    import(&database, &export).await.unwrap();
    assert!(before.is_disjoint(&same().await));
    // Nothing stays of what a replaced record had before, also not in a column that the import
    // does not know.
    let unchanged = change_everything(&new).await;
    assert_eq!(unchanged, [""; 0]);
    import(&database, &export).await.unwrap();
    same().await;
}

/// Gives every column of the replaced tables another value, and returns those where this is not
/// possible.
async fn change_everything(installation: &Installation) -> Vec<String> {
    let DatabaseSettings::Sqlite { file, .. } = &installation.places.database else {
        unreachable!()
    };
    let options = SqliteConnectOptions::new().filename(file);
    let options = options.foreign_keys(false).with_regexp();
    let mut link = SqliteConnection::connect_with(&options).await.unwrap();
    let mut unchanged = Vec::new();
    for (table, columns) in installation.tables(&installation.places.database).await {
        if !TABLES.iter().any(|replaced| replaced.new == table) {
            continue;
        }
        for column in columns.split(", ") {
            // The database makes one of them from the owner, and the other has a test of its own.
            if [r#""id""#, r#""owner_key""#, r#""version_number""#].contains(&column) {
                continue;
            }
            let other = format!(
                "CASE typeof({column}) WHEN 'text' THEN {column} || 'x' WHEN 'null' THEN 7 + id \
                 ELSE CASE WHEN {column} IN (0, 1) THEN 1 - {column} ELSE {column} + 1000 END END"
            );
            let mut is_changed = false;
            for value in [other.as_str(), "NULL"] {
                let sql = format!("UPDATE {table} SET {column} = {value}");
                if sqlx::raw_sql(AssertSqlSafe(sql))
                    .execute(&mut link)
                    .await
                    .is_ok()
                {
                    is_changed = true;
                    break;
                }
            }
            if !is_changed {
                unchanged.push(format!("{table}.{column}"));
            }
        }
    }
    unchanged
}

#[tokio::test]
async fn what_does_not_fit_is_named() {
    let export = Export::new();
    let group =
        |pk: i64, fields: Value| json!({ "model": "auth.group", "pk": pk, "fields": fields });
    let staff = || group(1, json!({ "name": "Staff", "permissions": [] }));
    let installation = |format: i64| {
        let fields = json!({ "format": format, "version": "1", "last_document_id": 7 });
        json!({ "model": "depaper.installation", "pk": 1, "fields": fields })
    };
    let mut group_file = staff();
    group_file["__exported_attachment_name__"] = "secret".into();
    let mut misplaced = staff();
    misplaced["__exported_file_name__"] = "secret".into();
    let mut extra = installation(1);
    extra["fields"]["future"] = "secret".into();
    let mut index = installation(1);
    index["__exported_file_name__"] = "secret".into();
    for (records, wanted) in [
        (vec![], "none"),
        (
            vec![group_file],
            "auth.group 1 has the field __exported_attachment_name__",
        ),
        (
            vec![misplaced],
            "auth.group 1 has the field __exported_file_name__",
        ),
        (vec![extra], "depaper.installation 1 has the field future"),
        (
            vec![index],
            "depaper.installation 1 has the field __exported_file_name__",
        ),
        (
            vec![
                staff(),
                group(2, json!({ "name": "Family", "permissions": [] })),
            ],
            "none",
        ),
        (vec![installation(1), staff()], "none"),
        (vec![installation(4)], "the export has the format 4"),
        (
            vec![staff(), staff()],
            "the export has the record auth.group 1 twice",
        ),
        (
            vec![json!({ "model": "documents.planet", "pk": 5, "fields": {} })],
            "does not know: documents.planet 5",
        ),
        (
            vec![group(
                1,
                json!({ "name": "secret", "permissions": [], "color": 1 }),
            )],
            "auth.group 1 has the field color, which",
        ),
        (
            vec![group(1, json!({ "permissions": [] }))],
            "auth.group 1 has no field name",
        ),
        (
            vec![group(1, json!({ "name": 5, "permissions": [] }))],
            "the field name of auth.group 1 is not a text",
        ),
        (
            vec![group(1, json!({ "name": "secret", "permissions": [12] }))],
            "the field permissions of auth.group 1 names a auth.permission that is not in",
        ),
    ] {
        export.write("manifest.json", &records);
        let found = export.mistake().await;
        assert!(found.contains(wanted), "{found}");
        assert!(!found.contains("secret"), "{found}");
    }
    let whole = json!([
        staff(),
        group(2, json!({ "name": "Family", "permissions": [] }))
    ]);
    let whole = whole.to_string();
    for length in [0, 1, whole.len() / 2, whole.len() - 1] {
        fs::write(export.0.path().join("manifest.json"), &whole[..length]).unwrap();
        let found = export.mistake().await;
        assert!(found.contains("ends too early"), "{length}: {found}");
    }
}

/// The records of the old installation of the tests, for changes.
struct Manifest(Vec<Value>);

impl Manifest {
    async fn old() -> Self {
        let place = tempfile::tempdir().unwrap();
        let settings = old_database(place.path()).await;
        Self(records(&mut Snapshot::open(&settings).await.unwrap()).await)
    }

    fn fields(&mut self, model: &str, pk: i64) -> &mut Map<String, Value> {
        let mut records = self.0.iter_mut();
        let record = records.find(|record| record["model"] == model && record["pk"] == pk);
        record.unwrap()["fields"].as_object_mut().unwrap()
    }

    /// Two records change the values of some fields.
    fn swap(&mut self, model: &str, [first, second]: [i64; 2], fields: &[&str]) {
        for field in fields {
            let old = self.fields(model, first)[*field].take();
            let old = std::mem::replace(&mut self.fields(model, second)[*field], old);
            self.fields(model, first)[*field] = old;
        }
    }

    async fn import(&self, database: &Database) -> Result<(), Error> {
        let export = Export::new();
        export.write("manifest.json", &self.0);
        import(database, &export).await
    }
}

on_every_system! {
    async fn an_import_over_other_records(test: TestDatabase) {
        let here = Installation::with(test);
        let database = here.start().await.unwrap();
        let mut records = Manifest::old().await;
        records.import(&database).await.unwrap();
        let (yes, no) = match here.places.database.system() {
            System::Postgres => ("true", "false"),
            System::Sqlite | System::MariaDb => ("1", "0"),
        };
        for sql in [
            // Tokens, and rights for a tag that the export does not have.
            "INSERT INTO depaper_api_tokens (user_id, token, created_at) \
             VALUES (3, 'three', 1), (6, 'six', 1)".to_owned(),
            format!(
                "INSERT INTO depaper_tags (id, name, name_sort, name_fold, color, is_inbox_tag, \
                 match_text, match_algorithm, match_ignores_case, owner_id) \
                 VALUES (99, 'New', 'new', 'new', '#000000', {no}, '', 0, {no}, 3)"
            ),
            format!(
                "INSERT INTO depaper_object_user_grants \
                 (object_kind, object_id, user_id, can_view, can_change, can_delete) \
                 VALUES ('tag', 99, 3, {yes}, {no}, {no}), ('tag', 99, 6, {yes}, {no}, {no}), \
                 ('tag', 2, 6, {yes}, {no}, {no})"
            ),
            "INSERT INTO depaper_user_groups (user_id, group_id) VALUES (6, 1)".to_owned(),
            // A workflow that got one of the triggers.
            format!(
                "INSERT INTO depaper_workflows (id, name, position, is_enabled) \
                 VALUES (99, 'Mine', 0, {yes})"
            ),
            "UPDATE depaper_workflow_triggers SET workflow_id = 99 WHERE id = 3".to_owned(),
            // A local workflow has a letter for a document about to be replaced.
            // An unrelated notice has no document and survives the restore.
            "INSERT INTO depaper_workflow_deliveries \
             (id, workflow_id, document_id, payload, recipients, created_at, try_at, attempts) \
             VALUES ('old',99,1,'letter',1,1,1,0),('notice',99,NULL,'notice',1,1,1,0), \
                    ('replaced',1,NULL,'letter',1,1,1,0)".to_owned(),
            // A view with the name of one in the export.
            "UPDATE depaper_saved_views SET id = 99 WHERE id = 2".to_owned(),
        ] {
            here.test.run_sql(&sql).await;
        }
        // The counters, as if Depaper had added these rows.
        for table in ["depaper_tags", "depaper_workflows", "depaper_saved_views"] {
            let sql = match here.places.database.system() {
                System::Sqlite => {
                    format!("UPDATE sqlite_sequence SET seq = 99 WHERE name = '{table}'")
                }
                System::Postgres => {
                    format!("SELECT setval(pg_get_serial_sequence('{table}', 'id'), 99)")
                }
                System::MariaDb => format!("ALTER TABLE {table} AUTO_INCREMENT = 100"),
            };
            here.test.run_sql(&sql).await;
        }
        records.swap("auth.user", [3, 4], &["username"]);
        records.swap("documents.tag", [1, 5], &["name", "owner"]);
        records.swap("documents.document", [1, 2], &["filename", "archive_filename"]);
        records.fields("documents.document", 1)["title"] = "Another title".into();
        records.import(&database).await.unwrap();
        assert_eq!(here.rows("id", "depaper_workflow_deliveries").await, ["notice"]);

        // Number 3 is another person now, and 6 is the same one.
        assert_eq!(here.rows("user_id, token", "depaper_api_tokens").await, ["6|six"]);
        let grants = "depaper_object_user_grants WHERE object_kind = 'tag' AND object_id = 99";
        assert_eq!(here.rows("user_id", grants).await, ["6"]);
        // The export says who has rights for a tag that it has.
        let grants = "depaper_object_user_grants WHERE object_id = 2 AND user_id = 6 \
                      AND object_kind = 'tag'";
        assert_eq!(here.rows("user_id", grants).await, [""; 0]);
        let names = here.rows("id, username", "depaper_users WHERE id IN (3, 4) ORDER BY id");
        assert_eq!(names.await, ["3|bert", "4|anna"]);
        // Nobody lost what only this installation has.
        let tags = "depaper_tags WHERE id IN (1, 5, 99) ORDER BY id";
        assert_eq!(
            here.rows("id, name, owner_id", tags).await,
            ["1|Geschlossen|2", "5|Inbox|2", "99|New|3"]
        );
        let paths = "depaper_document_files WHERE id IN (1, 2) ORDER BY id";
        assert_eq!(
            here.rows("id, original_path", paths).await,
            ["1|archive/none/Picture.png", "2|2024/Kontoauszug März 2024.pdf"]
        );
        let titles = here.rows("title", "depaper_documents WHERE id = 1").await;
        assert_eq!(titles, ["Another title"]);
        // The trigger stays at its workflow, and the one of the export has a free number.
        let triggers = "depaper_workflow_triggers WHERE workflow_id IN (2, 99) ORDER BY id";
        let triggers = here.rows("id, workflow_id", triggers).await;
        assert_eq!(triggers, ["2|2", "3|99", "4|2", "5|2", "6|2"]);
        let views = "depaper_saved_views WHERE name = 'Plain' ORDER BY id";
        assert_eq!(here.rows("id, name_copy", views).await, ["2|1", "99|0"]);
        // The next row gets a new number, also above those that only this installation has.
        here.check_counters().await;
    }

    async fn a_version_that_only_this_installation_has_stays(test: TestDatabase) {
        let here = Installation::with(test);
        let database = here.start().await.unwrap();
        let mut records = Manifest::old().await;
        records.import(&database).await.unwrap();
        let files = "depaper_document_files WHERE document_id = 1 ORDER BY version_number";
        let before = here.rows("id, version_number", files).await;
        let document = "depaper_documents WHERE id = 1";
        let current = here.rows("current_file_id, last_version_number", document).await;

        // The export is from the time before the newest version.
        let newest = records.0.iter().position(|record| {
            record["model"] == "documents.document" && record["pk"] == 10
        });
        records.0.remove(newest.unwrap());
        records.0.retain(|record| record["fields"]["object_pk"] != "10");
        for _ in 0..2 {
            records.import(&database).await.unwrap();
            assert_eq!(here.rows("id, version_number", files).await, before);
            let now = here.rows("current_file_id, last_version_number", document).await;
            assert_eq!(now, current);
        }
    }

    async fn an_import_that_does_not_fit_changes_nothing(test: TestDatabase) {
        let here = Installation::with(test);
        let database = here.start().await.unwrap();
        let mut records = Manifest::old().await;
        records.import(&database).await.unwrap();
        here.test.run_sql("UPDATE depaper_users SET username = 'guest' WHERE id = 7").await;
        here.test.run_sql("UPDATE depaper_tags SET name = 'New' WHERE id = 3").await;
        let before = here.content().await;
        for (model, pk, field, value, wanted) in [
            // The name of a record that is here and not in the export.
            ("auth.user", 7, "username", "guest", "users"),
            ("documents.tag", 3, "name", "New", "tags"),
        ] {
            let mut changed = Manifest(records.0.clone());
            let record = changed.0.iter_mut().find(|record| {
                record["model"] == model && record["pk"] == pk
            });
            record.unwrap()["pk"] = 98.into();
            changed.fields(model, 98)[field] = value.into();
            let error = changed.import(&database).await.unwrap_err().to_string();
            println!("{error}");
            assert!(error.contains(wanted), "{error}");
            assert!(!error.contains(value), "{error}");
            assert_eq!(here.content().await, before);
        }
        // Here a document of its own, and in the export a version of another one.
        records.fields("documents.document", 4)["root_document"] = 3.into();
        records.fields("documents.document", 4)["version_index"] = 1.into();
        let error = records.import(&database).await.unwrap_err().to_string();
        assert!(error.contains("document 4"), "{error}");
        assert_eq!(here.content().await, before);
    }
}

/// An export of Depaper says more than one of paperless-ngx.
#[tokio::test]
async fn an_export_of_depaper_says_more() {
    let here = Installation::empty(System::Sqlite).await;
    let database = here.start().await.unwrap();
    let mut records = Manifest::old().await;
    let add = |records: &mut Manifest, model: &str, pk: i64, own: Value| {
        let mut all = records.0.iter_mut();
        let record = all.find(|record| record["model"] == model && record["pk"] == pk);
        record.expect(model)["depaper"] = own;
    };
    let fields = json!({ "format": 1, "version": "0.1.0", "last_document_id": 500 });
    let installation = json!({ "model": "depaper.installation", "pk": 1, "fields": fields });
    records.0.insert(0, installation);
    // Document 6 is in the trash. Now 1 is it too, and its version 10 was there before.
    let time = "2026-12-26T10:00:00.500Z";
    for id in [1, 8, 10] {
        let fields = records.fields("documents.document", id);
        fields["deleted_at"] = time.into();
        fields["transaction_id"] = "00000000-0000-0000-0000-000000000001".into();
    }
    let alone = json!({ "deleted_alone_at": "2026-12-25T10:00:00Z", "mail_layout": 2 });
    add(&mut records, "documents.document", 10, alone);
    add(
        &mut records,
        "documents.document",
        1,
        json!({ "last_version_number": 9 }),
    );
    add(&mut records, "auth.user", 5, json!({ "is_internal": true }));
    let entry = records
        .0
        .iter_mut()
        .find(|record| record["model"] == "auditlog.logentry");
    let entry = entry.unwrap();
    entry["fields"]["changes"] = json!({ "tags": { "type": "m2m", "ids": [1] } });
    entry["depaper"] = json!({ "object_kind": "custom_field_value", "document": 3, "field": 4 });
    let number = entry["pk"].clone();
    records.import(&database).await.unwrap();

    let users = "depaper_users WHERE is_internal = 1 ORDER BY id";
    // Without the word of the export, AnonymousUser is a person like the others.
    assert_eq!(here.rows("username", users).await, ["former"]);
    let document = "depaper_documents WHERE id = 1";
    let document = here
        .rows("current_file_id, last_version_number, deleted_at", document)
        .await;
    assert_eq!(document, ["8|9|1798279200500000"]);
    let version = "depaper_document_files WHERE id = 10";
    let version = here.rows("mail_layout, deleted_at", version).await;
    assert_eq!(version, ["2|1798192800000000"]);
    let entry = format!("depaper_history_entries WHERE id = {number}");
    assert_eq!(
        here.rows("object_kind, document_id, field_id, changes", &entry)
            .await,
        [r#"custom_field_value|3|4|{"tags":{"ids":[1],"type":"m2m"}}"#]
    );
    let last = "depaper_installation";
    assert_eq!(here.rows("last_document_id", last).await, ["500"]);

    add(&mut records, "auth.user", 5, json!({ "is_new": true }));
    let error = records.import(&database).await.unwrap_err().to_string();
    assert!(
        error.contains("auth.user 5") && error.contains("is_new"),
        "{error}"
    );
}
