//! What the database says about the entries of the index.

use std::collections::BTreeMap;

use depaper_database::sea_query::{
    Alias, Asterisk, Cond, Expr, ExprTrait, Func, Order, Query, SelectStatement, UnionType,
};
use depaper_database::{Connection, FromRow, System};
use depaper_search::{CustomText, Entry, Index, Stamp};

use super::{STAMPS, blocking};
use crate::access::column;
use crate::document::{CustomValue, Document, Text, parts};
use crate::object::{existing, ids, visible};
use crate::{Actor, Date, Error, Kind, custom_field};

/// A document, and what the index knows its state by: the stamp, and the time of
/// the last change. Each function that changes a document must write a stamp,
/// but if one forgets it, the time is still there. A document that is gone or in
/// the trash has no state.
pub(super) type State = (i64, Option<Stamp>);

/// How much text is in memory at one time, unless one document has more.
const MOST_TEXT: i64 = 8 << 20;

/// All documents that the index must have, in the order of their IDs.
pub(super) async fn all(connection: &mut Connection) -> Result<Vec<State>, Error> {
    let documents = with_stamp(existing::<Document>())
        .expr(Kind::Document.column("id"))
        .expr(stamp())
        .expr(modified())
        .order_by_expr(Kind::Document.column("id"), Order::Asc)
        .take();
    states(connection, &documents).await
}

/// Read the full set for this search, including the IDs needed for scoring.
pub(super) async fn visible_ids(
    connection: &mut Connection,
    actor: &Actor,
) -> Result<Vec<i64>, Error> {
    if connection.system() != System::Sqlite {
        return ids::<Document>(connection, visible::<Document>(actor)).await;
    }

    // SQLite sends each row across a thread boundary. Pack the IDs into a
    // single value, bounded to about 5.3 MiB even for signed 64-bit numbers.
    // Fetch one extra ID to detect overflow. Never combine two snapshots.
    sqlite_ids(connection, actor, 1 << 18).await
}

async fn sqlite_ids(
    connection: &mut Connection,
    actor: &Actor,
    most: usize,
) -> Result<Vec<i64>, Error> {
    let rows = existing::<Document>()
        .cond_where(actor.document_list_condition())
        .take();
    let limited = rows
        .clone()
        .expr(Kind::Document.column("id"))
        .limit((most + 1) as u64)
        .take();
    let packed = Query::select()
        .expr(Expr::cust("json_group_array(id)"))
        .from_subquery(limited, Alias::new("allowed"))
        .take();
    let (text,): (String,) = connection.fetch_one(&packed).await?;
    if let Some(ids) = whole_ids(&text, most) {
        return Ok(ids);
    }
    drop(text);
    ids::<Document>(connection, rows).await
}

fn whole_ids(text: &str, most: usize) -> Option<Vec<i64>> {
    let ids: Vec<i64> = serde_json::from_str(text).ok()?;
    (ids.len() <= most).then_some(ids)
}

#[test]
fn a_large_visibility_set_never_turns_into_a_partial_one() {
    let two = "[4,9223372036854775807]";
    assert_eq!(whole_ids("[]", 2), Some(vec![]));
    assert_eq!(whole_ids(two, 2), Some(vec![4, i64::MAX]));
    assert_eq!(whole_ids(two, 1), None);
    assert_eq!(whole_ids("[4,null]", 2), None);
}

#[tokio::test]
async fn search_sees_every_id_even_when_they_do_not_fit_in_one_value() {
    use depaper_database::{Database, DatabaseSettings};
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::{ConnectOptions, Connection as _};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ids.sqlite3");
    let mut setup = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true)
        .connect()
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE depaper_documents (id INTEGER PRIMARY KEY, deleted_at INTEGER, owner_id INTEGER);
         CREATE TABLE depaper_object_user_grants (object_kind, object_id, user_id, can_view);
         CREATE TABLE depaper_object_group_grants (object_kind, object_id, group_id, can_view);
         CREATE TABLE depaper_user_groups (user_id, group_id);
         INSERT INTO depaper_documents VALUES
            (4, NULL, NULL), (6, NULL, 7), (8, 1, NULL), (9223372036854775807, NULL, NULL);",
    )
    .execute(&mut setup)
    .await
    .unwrap();
    setup.close().await.unwrap();
    let database = Database::connect(&DatabaseSettings::sqlite(path))
        .await
        .unwrap();
    let mut connection = database.connection().await.unwrap();
    let public = Actor::for_messages(&mut connection, None).await.unwrap();
    for (actor, expected) in [
        (public, vec![4, i64::MAX]),
        (Actor::system(), vec![4, 6, i64::MAX]),
    ] {
        for most in 1..=4 {
            let mut ids = sqlite_ids(&mut connection, &actor, most).await.unwrap();
            ids.sort_unstable();
            assert_eq!(ids, expected);
        }
    }
}

/// The current states of the documents that this reader can see.
pub(super) async fn visible_states(
    connection: &mut Connection,
    actor: &Actor,
) -> Result<Vec<State>, Error> {
    states(connection, &visible_rows(actor)).await
}

fn visible_rows(actor: &Actor) -> SelectStatement {
    with_stamp(visible::<Document>(actor))
        .expr(Kind::Document.column("id"))
        .expr(stamp())
        .expr(modified())
        .take()
}

/// A word with no competition still needs a document that would
/// survive the same check as the full ranking.
pub(super) async fn current(
    connection: &mut Connection,
    actor: &Actor,
    id: i64,
    expected: Stamp,
) -> Result<bool, Error> {
    let rows = visible_rows(actor)
        .and_where(Kind::Document.column("id").eq(id))
        .take();
    Ok(states(connection, &rows).await? == [(id, Some(expected))])
}

/// The documents with a stamp or a time that is not older than `since`.
pub(super) async fn changed(connection: &mut Connection, since: i64) -> Result<Vec<State>, Error> {
    let rows = recent_changes(connection.system(), since);
    let mut states = if connection.system() == System::Sqlite {
        sqlite_changes(connection, &rows, 1 << 17).await?
    } else {
        states(connection, &rows).await?
    };
    states.sort_unstable();
    Ok(states)
}

// Bound the result to a little over 8 MiB even with three signed i64s
// per document. A single value crosses the SQLite worker boundary.
fn packed_changes(rows: &SelectStatement, most: usize) -> SelectStatement {
    let limited = Query::select()
        .column(Asterisk)
        .from_subquery(rows.clone(), Alias::new("changes"))
        .limit((most + 1) as u64)
        .take();
    Query::select()
        .expr(Expr::cust(
            "json_group_array(json_array(document_id, stamp, modified_at))",
        ))
        .from_subquery(limited, Alias::new("limited"))
        .take()
}

async fn sqlite_changes(
    connection: &mut Connection,
    rows: &SelectStatement,
    most: usize,
) -> Result<Vec<State>, Error> {
    let (text,): (String,) = connection.fetch_one(&packed_changes(rows, most)).await?;
    if let Ok(changes) = serde_json::from_str::<Vec<(i64, i64, Option<i64>)>>(&text)
        && changes.len() <= most
    {
        return Ok(unpack(changes));
    }
    // Discard the first snapshot. A concurrent change can move a document
    // across the boundary, so never append a second result to a partial one.
    drop(text);
    states(connection, rows).await
}

fn recent_changes(system: System, since: i64) -> SelectStatement {
    let is_same = Kind::Document.column("id").equals((STAMPS, "document_id"));
    let recent = modified().gte(since);
    let recent = if system == System::Sqlite {
        // Without statistics, SQLite prefers the index on deleted_at
        // and visits every active document on each search. Get the IDs
        // from the time range first. The outer query still checks trash.
        let ids = Query::select()
            .expr(Kind::Document.column("id"))
            .from(Alias::new(Kind::Document.place().table))
            .and_where(recent)
            .take();
        Kind::Document.column("id").in_subquery(ids)
    } else {
        recent
    };
    let mut modified_since = with_stamp(existing::<Document>())
        .expr(Kind::Document.column("id"))
        .expr(stamp())
        .expr(modified())
        .and_where(recent)
        .take();
    let union = if system == System::Sqlite {
        // A restore can stamp the whole archive at once. Each document
        // has at most one stamp. Read those recent stamps on the first
        // side only, so SQLite need not sort the union to remove duplicates.
        modified_since.cond_where(
            Cond::any()
                .add(column(STAMPS, "stamp").is_null())
                .add(column(STAMPS, "stamp").lt(since)),
        );
        UnionType::All
    } else {
        UnionType::Distinct
    };
    // Without a time, the document is gone.
    Query::select()
        .expr(column(STAMPS, "document_id"))
        .expr(column(STAMPS, "stamp"))
        .expr(modified())
        .from(Alias::new(STAMPS))
        .left_join(
            Alias::new(Kind::Document.place().table),
            Cond::all().add(is_same).add(Kind::Document.exists()),
        )
        .and_where(column(STAMPS, "stamp").gte(since))
        .union(union, modified_since)
        .take()
}

#[tokio::test]
async fn recent_stamps_cover_both_clocks_and_each_deletion_exactly_once() {
    use depaper_database::{Database, DatabaseSettings};
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::{ConnectOptions, Connection as _};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("changes.sqlite3");
    let mut setup = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true)
        .connect()
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TABLE depaper_documents (id INTEGER PRIMARY KEY, deleted_at INTEGER, modified_at INTEGER NOT NULL);
         CREATE TABLE depaper_search_stamps (document_id BIGINT PRIMARY KEY, stamp BIGINT NOT NULL);
         INSERT INTO depaper_documents VALUES
            (1, NULL, 3), (2, NULL, 4), (3, NULL, 4), (4, NULL, -9223372036854775808),
            (5, 6, 8), (6, NULL, 9), (9223372036854775807, NULL, 9223372036854775807);
         INSERT INTO depaper_search_stamps VALUES
            (2, 4), (3, 1), (4, 8), (5, 10), (7, 11), (9223372036854775807, 9223372036854775807);",
    )
    .execute(&mut setup)
    .await
    .unwrap();
    setup.close().await.unwrap();
    let database = Database::connect(&DatabaseSettings::sqlite(path))
        .await
        .unwrap();
    let mut connection = database.connection().await.unwrap();
    let entry = |stamp, modified| Some(Stamp { stamp, modified });
    let expected = [
        (2, entry(4, 4)),
        (3, entry(1, 4)),
        (4, entry(8, i64::MIN)),
        (5, None),
        (6, entry(9, 9)),
        (7, None),
        (i64::MAX, entry(i64::MAX, i64::MAX)),
    ];
    let recent = changed(&mut connection, 4).await.unwrap();
    assert_eq!(recent, expected);
    let rows = recent_changes(System::Sqlite, 4);
    for most in [1, expected.len() - 1, expected.len(), expected.len() + 1] {
        let mut found = sqlite_changes(&mut connection, &rows, most).await.unwrap();
        found.sort_unstable();
        assert_eq!(found, expected);
    }
}

#[tokio::test]
async fn the_search_checks_recent_changes_by_time_even_without_statistics() {
    use depaper_database::sea_query::SqliteQueryBuilder;
    use sqlx::{AssertSqlSafe, Connection as _, SqliteConnection};
    let mut db = SqliteConnection::connect("sqlite::memory:").await.unwrap();
    sqlx::raw_sql(
        "CREATE TABLE depaper_documents (id INTEGER PRIMARY KEY, deleted_at BIGINT, modified_at BIGINT NOT NULL);
         CREATE INDEX depaper_documents_deleted ON depaper_documents(deleted_at);
         CREATE INDEX depaper_documents_modified ON depaper_documents(modified_at, id);
         CREATE TABLE depaper_search_stamps (document_id BIGINT PRIMARY KEY, stamp BIGINT NOT NULL);
         CREATE INDEX depaper_search_stamps_stamp ON depaper_search_stamps(stamp);
         INSERT INTO depaper_documents VALUES
           (1, NULL, 99), (2, NULL, 100), (3, NULL, 115), (4, NULL, 45),
           (5, 50, 101), (6, 50, 107), (7, NULL, 100);
         INSERT INTO depaper_search_stamps VALUES (3, 60), (4, 100), (6, 115), (7, 120), (8, 105);"
    ).execute(&mut db).await.unwrap();
    let sql = recent_changes(System::Sqlite, 100).to_string(SqliteQueryBuilder);
    let mut rows: Vec<(i64, i64, Option<i64>)> = sqlx::query_as(AssertSqlSafe(sql.clone()))
        .fetch_all(&mut db)
        .await
        .unwrap();
    rows.sort_unstable();
    assert_eq!(
        rows,
        [
            (2, 100, Some(100)),
            (3, 60, Some(115)),
            (4, 100, Some(45)),
            (6, 115, None),
            (7, 120, Some(100)),
            (8, 105, None)
        ]
    );
    let sql =
        packed_changes(&recent_changes(System::Sqlite, 100), 200).to_string(SqliteQueryBuilder);
    let plan: Vec<(i64, i64, i64, String)> =
        sqlx::query_as(AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
            .fetch_all(&mut db)
            .await
            .unwrap();
    for index in ["depaper_documents_modified", "depaper_search_stamps_stamp"] {
        assert!(
            plan.iter()
                .any(|(_, _, _, line)| line.contains("SEARCH") && line.contains(index)),
            "{plan:?}"
        );
    }
    // The subquery alone could satisfy the time index check. The outer
    // lookup must also avoid walking the entire set outside the trash.
    for (_, _, _, line) in &plan {
        assert!(!line.contains("TEMP B-TREE"), "{plan:?}");
        assert!(!line.starts_with("SCAN depaper_documents"), "{plan:?}");
        if line.contains("depaper_documents_deleted") {
            assert!(line.contains("rowid=?"), "{plan:?}");
        }
    }
}

/// A trashed document also has no active search state. For private
/// passage cleanup require the absence of the document row itself.
pub(super) async fn removals(
    connection: &mut Connection,
    since: i64,
) -> Result<Vec<(i64, i64)>, Error> {
    let is_same = Kind::Document.column("id").equals((STAMPS, "document_id"));
    let deleted = Query::select()
        .expr(column(STAMPS, "document_id"))
        .expr(column(STAMPS, "stamp"))
        .from(Alias::new(STAMPS))
        .left_join(Alias::new(Kind::Document.place().table), is_same)
        .and_where(column(STAMPS, "stamp").gte(since))
        .and_where(Kind::Document.column("id").is_null())
        .take();
    Ok(connection.fetch_all(&deleted).await?)
}

/// The highest stamp of a document or version that is gone for good, or 0.
pub(super) async fn last_removal(connection: &mut Connection) -> Result<i64, Error> {
    let documents = Kind::Document.place().table;
    let is_same = Kind::Document.column("id").equals((STAMPS, "document_id"));
    let last = Query::select()
        .expr(Func::max(column(STAMPS, "stamp")))
        .from(Alias::new(STAMPS))
        .left_join(Alias::new(documents), is_same)
        .and_where(Kind::Document.column("id").is_null())
        .take();
    let (last,): (Option<i64>,) = connection.fetch_one(&last).await?;
    Ok(last.unwrap_or(0))
}

async fn states(
    connection: &mut Connection,
    documents: &SelectStatement,
) -> Result<Vec<State>, Error> {
    let rows: Vec<(i64, i64, Option<i64>)> = connection.fetch_all(documents).await?;
    Ok(unpack(rows))
}

fn unpack(rows: Vec<(i64, i64, Option<i64>)>) -> Vec<State> {
    let states = rows.into_iter().map(|(id, stamp, modified)| {
        let stamp = modified.map(|modified| Stamp { stamp, modified });
        (id, stamp)
    });
    states.collect()
}

/// Adds the table with the stamps to a query for documents.
fn with_stamp(mut documents: SelectStatement) -> SelectStatement {
    let is_same = Kind::Document.column("id").equals((STAMPS, "document_id"));
    documents.left_join(Alias::new(STAMPS), is_same).take()
}

/// Documents from an old installation have no stamp before their first change.
fn stamp() -> Expr {
    Func::coalesce([column(STAMPS, "stamp"), modified()]).into()
}

fn modified() -> Expr {
    Kind::Document.column("modified_at")
}

/// The documents whose entry has to change. If `are_all`, then the index must
/// have no other ones either.
pub(super) async fn differences(
    index: Index,
    states: Vec<State>,
    are_all: bool,
) -> Result<Vec<State>, Error> {
    blocking(move || {
        let entries = index.stamps()?;
        let mut different = Vec::new();
        let mut entries = entries.into_iter().peekable();
        for (id, stamp) in states {
            while let Some((other, _)) = entries.next_if(|(entry, _)| *entry < id) {
                if are_all {
                    different.push((other, None));
                }
            }
            let mut found = None;
            let mut count = 0;
            while let Some((_, stamp)) = entries.next_if(|(entry, _)| *entry == id) {
                found = Some(stamp);
                count += 1;
            }
            if found != stamp || count > 1 {
                different.push((id, stamp));
            }
        }
        if are_all {
            different.extend(entries.map(|(id, _)| (id, None)));
        }
        different.dedup();
        Ok(different)
    })
    .await
}

#[derive(FromRow)]
struct Row {
    id: i64,
    stamp: i64,
    title: String,
    created: Date,
    added_at: i64,
    modified_at: i64,
    correspondent_id: Option<i64>,
    document_type_id: Option<i64>,
    storage_path_id: Option<i64>,
    archive_serial_number: Option<i64>,
    current_file_id: i64,
}

/// The entries of some documents, without their texts. The stamps are from the
/// first query, so an entry can only be newer than its stamp says. Then the
/// next look finds the difference.
pub(super) struct Entries {
    /// The file with the text of each entry, and the size of the text.
    entries: Vec<(Entry, i64, i64)>,
}

impl Entries {
    pub async fn read(connection: &mut Connection, documents: &[i64]) -> Result<Self, Error> {
        let system = connection.system();
        let rows = with_stamp(existing::<Document>())
            .exprs(
                [
                    "id",
                    "title",
                    "created",
                    "added_at",
                    "modified_at",
                    "correspondent_id",
                    "document_type_id",
                    "storage_path_id",
                    "archive_serial_number",
                    "current_file_id",
                ]
                .map(|name| Kind::Document.column(name)),
            )
            .expr_as(stamp(), Alias::new("stamp"))
            .and_where(system.id_in_set(Kind::Document.column("id"), documents))
            .take();
        let rows: Vec<Row> = connection.fetch_all(&rows).await?;
        let ids: Vec<_> = rows.iter().map(|row| row.id).collect();
        let current: Vec<_> = rows.iter().map(|row| row.current_file_id).collect();
        let mut files = files(connection, &ids, &current).await?;
        let mut tags = parts::tags(connection, &ids).await?;
        let mut notes = notes(connection, &ids).await?;
        let mut fields = custom_fields(connection, &ids).await?;
        let mut barcodes = barcodes(connection, &current).await?;
        let entries = rows.into_iter().map(|row| {
            let first = files.remove(&row.id).unwrap_or_default();
            // The first file can be the current one too.
            let current = match row.current_file_id == row.id {
                true => first.clone(),
                false => files.remove(&row.current_file_id).unwrap_or_default(),
            };
            let created = row.created - Date::from_julian_day(UNIX_EPOCH).unwrap_or(Date::MIN);
            let entry = Entry {
                id: row.id,
                stamp: row.stamp,
                title: row.title,
                content: String::new(),
                correspondent: row.correspondent_id,
                document_type: row.document_type_id,
                storage_path: row.storage_path_id,
                tags: tags.remove(&row.id).unwrap_or_default(),
                original_name: first.original_name,
                checksum: first.checksum,
                serial_number: row.archive_serial_number,
                page_count: current.page_count.map(i64::from),
                created: created.whole_days(),
                added: row.added_at,
                modified: row.modified_at,
                notes: notes.remove(&row.id).unwrap_or_default(),
                custom_fields: fields.remove(&row.id).unwrap_or_default(),
                barcodes: barcodes.remove(&row.current_file_id).unwrap_or_default(),
            };
            (entry, row.current_file_id, current.text_size)
        });
        Ok(Self {
            entries: entries.collect(),
        })
    }

    /// Some complete entries. The result is empty at the end.
    pub async fn next(&mut self, connection: &mut Connection) -> Result<Vec<Entry>, Error> {
        let mut size = 0;
        let mut count = 0;
        for (_, _, text) in self.entries.iter().rev() {
            size += text;
            if count > 0 && size > MOST_TEXT {
                break;
            }
            count += 1;
        }
        let part = self.entries.split_off(self.entries.len() - count);
        let files: Vec<_> = part.iter().map(|(_, file, _)| *file).collect();
        let mut texts = match files.is_empty() {
            true => BTreeMap::new(),
            false => parts::texts(connection, Text::All, &files).await?,
        };
        let entries = part.into_iter().map(|(entry, file, _)| Entry {
            content: texts.remove(&file).unwrap_or_default(),
            ..entry
        });
        Ok(entries.collect())
    }
}

/// The Julian day of 1970-01-01.
const UNIX_EPOCH: i32 = 2_440_588;

#[derive(Clone, Default, FromRow)]
struct File {
    id: i64,
    original_name: Option<String>,
    checksum: String,
    page_count: Option<i32>,
    text_size: i64,
}

/// The first and the current files of documents, by their ID.
async fn files(
    connection: &mut Connection,
    first: &[i64],
    current: &[i64],
) -> Result<BTreeMap<i64, File>, Error> {
    const TEXTS: &str = "depaper_document_texts";
    let mut ids = [first, current].concat();
    ids.sort_unstable();
    ids.dedup();
    let size = Func::cust(Alias::new("OCTET_LENGTH")).arg(column(TEXTS, "content"));
    let size = Func::coalesce([size.into(), Expr::val(0_i64)]);
    let is_same = column(TEXTS, "file_id").equals((parts::FILES, "id"));
    let files = Query::select()
        .exprs(
            ["id", "original_name", "checksum", "page_count"]
                .map(|name| column(parts::FILES, name)),
        )
        .expr_as(size, Alias::new("text_size"))
        .from(Alias::new(parts::FILES))
        .left_join(Alias::new(TEXTS), is_same)
        .and_where(
            connection
                .system()
                .id_in_set(column(parts::FILES, "id"), &ids),
        )
        .take();
    let files: Vec<File> = connection.fetch_all(&files).await?;
    Ok(files.into_iter().map(|file| (file.id, file)).collect())
}

/// The text and the author of each note.
async fn notes(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<BTreeMap<i64, Vec<(String, Option<i64>)>>, Error> {
    let of_documents = connection
        .system()
        .id_in_set(column(parts::NOTES, "document_id"), documents);
    let rows = Query::select()
        .exprs(["document_id", "content", "author_id"].map(|name| column(parts::NOTES, name)))
        .from(Alias::new(parts::NOTES))
        .and_where(of_documents)
        // The others belong to one version.
        .and_where(column(parts::NOTES, "file_id").is_null())
        .order_by_expr(column(parts::NOTES, "id"), Order::Asc)
        .take();
    let mut notes: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let rows: Vec<(i64, String, Option<i64>)> = connection.fetch_all(&rows).await?;
    for (document, text, author) in rows {
        notes.entry(document).or_default().push((text, author));
    }
    Ok(notes)
}

/// The ID and the text of each custom field with a value.
async fn custom_fields(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<BTreeMap<i64, Vec<(i64, CustomText)>>, Error> {
    let fields = parts::custom_fields(connection, documents).await?;
    let has_values = fields.values().flatten().any(|field| field.value.is_some());
    let choices = match has_values {
        true => choices(connection).await?,
        false => BTreeMap::new(),
    };
    let texts = fields.into_iter().map(|(document, values)| {
        let texts = values.into_iter().filter_map(|field| {
            let value = field.value?;
            if let (Some(choices), CustomValue::Text(id)) = (choices.get(&field.field_id), &value) {
                let label = choices.get(id)?.clone();
                return Some((field.field_id, CustomText::Label(label)));
            }
            let text = match value {
                CustomValue::Text(text) => text,
                CustomValue::Date(date) => date.to_string(),
                CustomValue::Boolean(value) => value.to_string(),
                CustomValue::Integer(number) => number.to_string(),
                CustomValue::Number(number) => number.to_string(),
                CustomValue::Documents(ids) => {
                    let ids: Vec<_> = ids.iter().map(i64::to_string).collect();
                    ids.join(" ")
                }
            };
            Some((field.field_id, CustomText::Value(text)))
        });
        (document, texts.collect())
    });
    Ok(texts.collect())
}

/// The label of each choice by its ID, for each select field.
async fn choices(
    connection: &mut Connection,
) -> Result<BTreeMap<i64, BTreeMap<String, String>>, Error> {
    let fields = Query::select()
        .columns(["id", "extra_data"].map(Alias::new))
        .from(Alias::new(parts::FIELDS))
        .and_where(Expr::col(Alias::new("data_type")).eq("select"))
        .take();
    let fields: Vec<(i64, Option<String>)> = connection.fetch_all(&fields).await?;
    let fields = fields.into_iter().map(|(id, data)| {
        let choices = custom_field::choices(data.as_deref()).into_iter();
        (id, choices.collect())
    });
    Ok(fields.collect())
}

/// The value and the format of each barcode, by the ID of the file.
async fn barcodes(
    connection: &mut Connection,
    files: &[i64],
) -> Result<BTreeMap<i64, Vec<(String, String)>>, Error> {
    let of_files = connection
        .system()
        .id_in_set(Expr::col(Alias::new("file_id")), files);
    let rows = Query::select()
        .columns(["file_id", "value", "format"].map(Alias::new))
        .from(Alias::new("depaper_document_barcodes"))
        .and_where(of_files)
        .order_by(Alias::new("position"), Order::Asc)
        .take();
    let mut barcodes: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let rows: Vec<(i64, String, String)> = connection.fetch_all(&rows).await?;
    for (file, value, format) in rows {
        barcodes.entry(file).or_default().push((value, format));
    }
    Ok(barcodes)
}
