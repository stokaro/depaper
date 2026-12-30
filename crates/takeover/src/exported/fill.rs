//! Puts the records of an export into a temporary database with the tables of the old one.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;

use depaper_database::sea_query::{Alias, Query, Value};
use depaper_database::{DatabaseSettings, Scratch, Snapshot};

use super::layout::{self, Model};
use super::record::Record;
use super::{Mistake, value};
use crate::Error;
use crate::old::{
    ACTION_OBJECTS, CONFIGURATION, Column, Kind, OTHER_TABLES, TABLES, TRIGGER_OBJECTS,
};

/// What an export of Depaper says about a record beside its fields.
pub const EXTRAS: &str = "depaper_extras";
/// The names of the files in the export.
pub const FILES: &str = "exported_files";

/// The values that Depaper adds to a record.
#[rustfmt::skip]
const OWN: [(&str, &str, Kind); 9] = [
    ("auditlog.logentry", "document", Kind::Int),
    ("auditlog.logentry", "field", Kind::Int),
    ("auditlog.logentry", "object_kind", Kind::Text),
    ("auth.user", "is_internal", Kind::Bool),
    ("documents.document", "deleted_alone_at", Kind::Time),
    ("documents.document", "last_version_number", Kind::Int),
    ("documents.document", "mail_layout", Kind::Int),
    ("documents.sharelink", "first_file", Kind::Bool),
    ("mfa.authenticator", "last_used_step", Kind::Int),
];

/// So many rows, or so many bytes, get into the file together.
const ROWS: usize = 500;
const BYTES: usize = 1 << 20;

/// The tables of the temporary database, and the rows on their way there.
pub struct Tables {
    scratch: Scratch,
    batch: Batch,
}

/// Check the same record shapes when recognizing an old backup. The
/// exporter discards each batch without creating a database.
pub(super) struct Batch {
    models: BTreeMap<&'static str, Model>,
    waiting: BTreeMap<String, Rows>,
    count: usize,
    bytes: usize,
    /// The numbers of the records of each type.
    known: BTreeMap<&'static str, HashSet<i64>>,
}

struct Rows {
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
}

impl Tables {
    pub async fn create(file: PathBuf) -> Result<Self, Error> {
        let batch = Batch::new();
        let sql = statements(&batch.models);
        Ok(Self {
            scratch: Scratch::create(file, sql).await?,
            batch,
        })
    }

    pub fn add(&mut self, record: Record) -> Result<(), Mistake> {
        self.batch.add(record)
    }

    pub fn is_full(&self) -> bool {
        self.batch.is_full()
    }
}

impl Batch {
    pub fn new() -> Self {
        Self {
            models: layout::models(),
            waiting: BTreeMap::new(),
            count: 0,
            bytes: 0,
            known: BTreeMap::new(),
        }
    }

    /// Checks a record and keeps it until the batch is written or cleared.
    pub fn add(&mut self, record: Record) -> Result<(), Mistake> {
        let shown = record.to_string();
        let field = |name: &str| (shown.clone(), layout::shown(name));
        let Some((name, model)) = self.models.get_key_value(record.model.as_str()) else {
            return Err(Mistake::Type { record: shown });
        };
        if model.is_ignored {
            return Ok(());
        }
        let (name, table) = (*name, model.table);
        // File checks page through the documents after ID zero.
        if name == "documents.document" && record.pk <= 0 {
            return Err(Mistake::Value {
                record: shown,
                field: "pk".into(),
                wanted: "a positive document ID",
            });
        }
        if !self.known.entry(name).or_default().insert(record.pk) {
            return Err(Mistake::Twice { record: shown });
        }
        let mut row = vec![("id".to_owned(), Value::from(record.pk))];
        let mut links = Vec::new();
        for (name, json) in &record.fields {
            let place = name.as_str();
            if let Some(column) = model.columns.get(place) {
                let Some(value) = value::value(column, json) else {
                    let (record, field) = field(name);
                    let wanted = value::name(column.kind);
                    return Err(Mistake::Value {
                        record,
                        field,
                        wanted,
                    });
                };
                self.bytes += json.get().len();
                row.push((column.name.to_owned(), value));
            } else if let Some(list) = model.lists.get(place) {
                let Ok(others) = serde_json::from_str::<Vec<i64>>(json.get()) else {
                    let (record, field) = field(name);
                    return Err(Mistake::Value {
                        record,
                        field,
                        wanted: "a list of numbers",
                    });
                };
                // A list that names something twice means it once.
                let mut seen = BTreeSet::new();
                for other in others.into_iter().filter(|other| seen.insert(*other)) {
                    let columns = [list.own_column, list.other_column].map(str::to_owned);
                    let row = columns.into_iter().zip([record.pk, other].map(Value::from));
                    links.push((list.table.clone(), row.collect()));
                }
            } else if !model.unused.contains(&place) {
                let (record, field) = field(name);
                return Err(Mistake::Field { record, field });
            }
        }
        let wanted = model.columns.keys().chain(model.lists.keys());
        if let Some(name) = wanted
            .copied()
            .find(|name| !record.fields.contains_key(*name))
        {
            let (record, field) = field(name);
            return Err(Mistake::Missing { record, field });
        }
        for (key, json) in &record.depaper {
            let mut own = OWN.iter().filter(|(model, ..)| *model == name);
            let Some((_, own, kind)) = own.find(|(_, own, _)| own == key) else {
                let (record, field) = field(key);
                return Err(Mistake::Field { record, field });
            };
            let column = Column::new(own, *kind);
            let column = if key == "first_file" {
                column
            } else {
                column.or_empty()
            };
            let Some(value) = value::value(&column, json) else {
                let (record, field) = field(key);
                let wanted = value::name(*kind);
                return Err(Mistake::Value {
                    record,
                    field,
                    wanted,
                });
            };
            let row = [
                ("model", name.into()),
                ("pk", record.pk.into()),
                ("name", key.as_str().into()),
                ("value", value),
            ];
            links.push((EXTRAS.into(), named(row)));
        }
        for (key, file) in &record.files {
            if !super::files::allowed(name, key) {
                let (record, field) = field(key);
                return Err(Mistake::Field { record, field });
            }
            let Some(file) = file.as_str() else {
                let (record, field) = field(key);
                return Err(Mistake::Value {
                    record,
                    field,
                    wanted: "a text",
                });
            };
            let row = [
                ("model", name.into()),
                ("pk", record.pk.into()),
                ("kind", key.as_str().into()),
                ("name", file.into()),
            ];
            links.push((FILES.into(), named(row)));
        }
        self.keep(table.to_owned(), row);
        for (table, row) in links {
            self.keep(table, row);
        }
        Ok(())
    }

    fn keep(&mut self, table: String, row: Vec<(String, Value)>) {
        let (columns, values): (Vec<_>, Vec<_>) = row.into_iter().unzip();
        self.count += 1;
        let rows = self.waiting.entry(table).or_insert_with(|| Rows {
            columns,
            rows: Vec::new(),
        });
        rows.rows.push(values);
    }

    fn is_full(&self) -> bool {
        self.count >= ROWS || self.bytes >= BYTES
    }

    pub fn check(&mut self, record: Record) -> Result<(), Mistake> {
        self.add(record)?;
        if self.is_full() {
            self.waiting.clear();
            (self.count, self.bytes) = (0, 0);
        }
        Ok(())
    }
}

impl Tables {
    /// Writes the rows that wait.
    pub async fn write(&mut self) -> Result<(), Error> {
        (self.batch.count, self.batch.bytes) = (0, 0);
        for (table, rows) in std::mem::take(&mut self.batch.waiting) {
            let mut insert = Query::insert();
            insert
                .into_table(Alias::new(table))
                .columns(rows.columns.into_iter().map(Alias::new));
            for row in rows.rows {
                insert.values_panic(row.into_iter().map(Into::into));
            }
            self.scratch.insert(&insert).await?;
        }
        Ok(())
    }

    /// Ends the filling, and makes sure that each reference leads to a record.
    pub async fn finish(mut self) -> Result<DatabaseSettings, Error> {
        self.write().await?;
        let names: BTreeMap<_, _> = self
            .batch
            .models
            .iter()
            .map(|(name, it)| (it.table, *name))
            .collect();
        let settings = self.scratch.finish().await?;
        let mut snapshot = Snapshot::open(&settings).await?;
        for (name, model) in &self.batch.models {
            let own = model.columns.iter().filter(|(_, it)| it.kind == Kind::Int);
            let own = own.map(|(field, it)| (*field, model.table.to_owned(), "id", it.name));
            let lists = model.lists.iter();
            let lists =
                lists.map(|(field, it)| (*field, it.table.clone(), it.own_column, it.other_column));
            for (field, table, id, column) in own.chain(lists) {
                let Some(target) = layout::target(column) else {
                    continue;
                };
                let sql = format!(
                    "SELECT CAST(own.\"{id}\" AS INTEGER) FROM \"{table}\" AS own \
                     LEFT JOIN \"{target}\" AS other ON other.id = own.\"{column}\" \
                     WHERE own.\"{column}\" IS NOT NULL AND other.id IS NULL \
                     ORDER BY 1 LIMIT 1"
                );
                if let Some((pk,)) = snapshot.all::<(i64,)>(sql).await?.first() {
                    return Err(Error::Export(Mistake::Reference {
                        record: format!("{name} {pk}"),
                        field: field.into(),
                        wanted: names.get(target).copied().unwrap_or(target),
                    }));
                }
            }
        }
        Ok(settings)
    }
}

fn named<const COUNT: usize>(row: [(&str, Value); COUNT]) -> Vec<(String, Value)> {
    let row = row.into_iter();
    row.map(|(name, value)| (name.to_owned(), value)).collect()
}

/// All tables that the takeover reads, also those that no export has. They stay empty.
fn statements(models: &BTreeMap<&'static str, Model>) -> String {
    let mut tables: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    let mut add = |table: &str, columns: &mut dyn Iterator<Item = &'static str>| {
        tables.entry(table.into()).or_default().extend(columns);
    };
    for table in TABLES.iter().chain([&CONFIGURATION]) {
        add(table.name, &mut table.columns.iter().map(|it| it.name));
    }
    for (table, columns) in OTHER_TABLES {
        add(table, &mut columns.iter().copied());
    }
    for link in TRIGGER_OBJECTS.iter().chain(ACTION_OBJECTS) {
        let columns = [link.own_column, link.object_column];
        add(&link.table(), &mut columns.into_iter());
    }
    for model in models.values() {
        add(model.table, &mut model.columns.values().map(|it| it.name));
        for list in model.lists.values() {
            let columns = [list.own_column, list.other_column];
            add(&list.table, &mut columns.into_iter());
        }
    }
    add(EXTRAS, &mut ["model", "pk", "name", "value"].into_iter());
    add(FILES, &mut ["model", "pk", "kind", "name"].into_iter());
    let tables = tables.into_iter().map(|(table, columns)| {
        // The takeover asks for the last number that a table has given.
        let id = "\"id\" INTEGER PRIMARY KEY AUTOINCREMENT";
        let columns = columns.into_iter().filter(|name| *name != "id");
        let columns: String = columns
            .map(|name| {
                // A record number is always an integer. Match the ID's affinity
                // so SQLite can use the entire index in correlated lookups.
                if matches!(table.as_str(), FILES | EXTRAS) && name == "pk" {
                    format!(", \"{name}\" INTEGER")
                } else {
                    format!(", \"{name}\"")
                }
            })
            .collect();
        format!("CREATE TABLE \"{table}\" ({id}{columns})")
    });
    let index = format!("CREATE UNIQUE INDEX the_name_of_a_file ON {FILES} (model, pk, kind)");
    let extras = format!("CREATE INDEX the_values_of_a_record ON {EXTRAS} (model, pk, name)");
    tables.chain([index, extras]).collect::<Vec<_>>().join("; ")
}

// SQLite compares the type of the outer ID with the indexed column.
// A prefix lookup on model alone scans all files for every document.
#[tokio::test]
async fn each_export_lookup_uses_the_record_number() {
    let dir = tempfile::tempdir().unwrap();
    let tables = Tables::create(dir.path().join("records")).await.unwrap();
    let settings = tables.finish().await.unwrap();
    let mut snapshot = Snapshot::open(&settings).await.unwrap();
    for (records, model, links, result, field, value, index) in [
        (
            "documents_document",
            "documents.document",
            FILES,
            "name",
            "kind",
            "__exported_file_name__",
            "the_name_of_a_file",
        ),
        (
            "auditlog_logentry",
            "auditlog.logentry",
            EXTRAS,
            "value",
            "name",
            "document",
            "the_values_of_a_record",
        ),
    ] {
        let sql = format!(
            "EXPLAIN QUERY PLAN SELECT (SELECT {result} FROM {links} WHERE model = '{model}' \
             AND pk = d.id AND {field} = '{value}') FROM {records} d WHERE d.id > 0 ORDER BY d.id LIMIT 500"
        );
        let plan: Vec<(i64, i64, i64, String)> = snapshot.all(sql).await.unwrap();
        assert!(
            plan.iter().any(|(_, _, _, detail)| {
                detail.contains(index)
                    && detail.contains("pk=?")
                    && detail.contains(&format!("{field}=?"))
            }),
            "{plan:?}"
        );
    }
}
