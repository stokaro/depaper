//! Who changed what. Each function here writes in the transaction of the change.
//! `shown.rs` reads the entries, and `pruning.rs` removes old ones.

mod pruning;
mod shown;

use depaper_database::Connection;
use depaper_database::sea_query::{
    Alias, Expr, ExprTrait, Order, Query, SelectStatement, UnionType,
};
use serde_json::{Value, json};

use crate::label::Label;
use crate::object::Change;
use crate::{Error, now};

pub use pruning::Pruned;
pub use shown::{HistoryActor, HistoryEntry};

const ENTRIES: &str = "depaper_history_entries";

/// The key for the IDs of the objects in an entry. The API does not show it. An
/// entry keeps the names of its time, and the ID says whether a reader may see
/// them.
pub const IDS: &str = "ids";

const COLUMNS: [&str; 8] = [
    "object_kind",
    "document_id",
    "object_id",
    "action",
    "recorded_at",
    "actor_id",
    "remote_address",
    "changes",
];

pub(crate) const CREATE: &str = "create";
pub(crate) const UPDATE: &str = "update";

/// Write the first entry directly from the file. Building a JSON value first
/// would keep an extra copy of the whole text until the insert finishes.
pub(crate) async fn creation(
    change: &mut Change<'_>,
    document: i64,
    fields: &[(&str, String)],
    content: std::borrow::Cow<'_, str>,
) -> Result<(), Error> {
    let fields = fields.iter().map(|(key, value)| (*key, value.as_str()));
    let values: std::collections::BTreeMap<_, _> = fields
        .chain([("content", content.as_ref())])
        .map(|(name, value)| (name, ["None", value]))
        .collect();
    let changes = serde_json::to_string(&values).expect("a map of strings is JSON");
    drop(content);
    write_entries(change, vec![(CREATE, document, document, changes)]).await
}

/// Records a change of a file of a document. The first file has the ID of the
/// document, and stands for the document itself. `changes` has the form of the
/// API.
pub(crate) async fn record(
    change: &mut Change<'_>,
    action: &'static str,
    document: i64,
    file: i64,
    changes: &Value,
) -> Result<(), Error> {
    let changes = changes.to_string();
    write_entries(change, vec![(action, document, file, changes)]).await
}

/// Gives the entries of documents that are versions of `root` now to these
/// versions, so a reader finds them under the same number as before.
///
/// An old installation has the ones for custom fields apart, and only for the
/// document itself. A version has no custom fields, so they become entries of the
/// file.
pub(crate) async fn give_to_versions(
    connection: &mut Connection,
    documents: &[i64],
    root: i64,
) -> Result<(), Error> {
    let column = |name| Expr::col(Alias::new(name));
    let of_these = connection
        .system()
        .id_in_set(column("document_id"), documents);
    // In this order: MariaDB reads a column after its change.
    let update = Query::update()
        .table(Alias::new(ENTRIES))
        .value(Alias::new("object_id"), column("document_id"))
        .value(Alias::new("object_kind"), "document")
        .value(Alias::new("document_id"), root)
        .and_where(of_these)
        .and_where(column("object_kind").is_in(["document", "custom_field_value"]))
        .take();
    connection.execute(&update).await?;
    Ok(())
}

/// A change of a document, for [`record_all`].
pub(crate) struct Entry {
    pub action: &'static str,
    pub document: i64,
    /// In the form of the API.
    pub changes: Value,
}

/// How many entries one statement writes, and how many bytes of changes. A
/// statement has a limit for its values, and MariaDB also one for its length.
const ENTRIES_AT_ONCE: usize = 500;
const BYTES_AT_ONCE: usize = 1 << 20;

/// Records changes of many documents. The entries of a document follow the
/// order of the list.
pub(crate) async fn record_all(
    change: &mut Change<'_>,
    entries: impl IntoIterator<Item = Entry>,
) -> Result<(), Error> {
    let mut part = Entries::default();
    for entry in entries {
        part.add(change, entry).await?;
    }
    part.finish(change).await
}

/// Entries that wait for the next statement. Many entries with long texts are
/// never in memory all at once.
#[derive(Default)]
pub(crate) struct Entries {
    rows: Vec<(&'static str, i64, i64, String)>,
    bytes: usize,
}

impl Entries {
    pub async fn add(&mut self, change: &mut Change<'_>, entry: Entry) -> Result<(), Error> {
        if !change.keeps_history {
            return Ok(());
        }
        let changes = entry.changes.to_string();
        if self.rows.len() == ENTRIES_AT_ONCE || self.bytes + changes.len() > BYTES_AT_ONCE {
            write_entries(change, std::mem::take(&mut self.rows)).await?;
            self.bytes = 0;
        }
        self.bytes += changes.len();
        let document = entry.document;
        self.rows.push((entry.action, document, document, changes));
        Ok(())
    }

    /// Writes the last ones.
    pub async fn finish(self, change: &mut Change<'_>) -> Result<(), Error> {
        write_entries(change, self.rows).await
    }
}

/// Each entry has its action, its document, the file and the changes.
async fn write_entries(
    change: &mut Change<'_>,
    entries: Vec<(&'static str, i64, i64, String)>,
) -> Result<(), Error> {
    if !change.keeps_history || entries.is_empty() {
        return Ok(());
    }
    let mut insert = Query::insert()
        .into_table(Alias::new(ENTRIES))
        .columns(COLUMNS.map(Alias::new))
        .take();
    for (action, document, file, changes) in entries {
        let mut values = vec!["document".into(), document.into(), file.into()];
        values.extend(circumstances(change, action, changes.into()));
        insert.values_panic(values);
    }
    change.connection.execute_owned(insert).await?;
    Ok(())
}

/// Records the same change for many documents. The query has their IDs in its
/// only column.
pub(crate) async fn record_for_all(
    change: &mut Change<'_>,
    documents: SelectStatement,
    changes: &Value,
) -> Result<(), Error> {
    if !change.keeps_history {
        return Ok(());
    }
    let id = || Expr::col(Alias::new("id"));
    let (documents, named) = (documents, Alias::new("changed"));
    let entries = Query::select()
        .expr(Expr::val("document"))
        .exprs([id(), id()])
        .exprs(circumstances(change, UPDATE, changes.to_string().into()))
        .from_subquery(documents, named)
        .take();
    insert(change, entries).await
}

/// Which documents have which objects: a table, its column for the document,
/// and the one for the object.
pub(crate) type Assigned = (&'static str, &'static str, &'static str);

/// The objects whose entries one statement writes. SQLite joins at most 500
/// parts of a query.
const OBJECTS_AT_ONCE: usize = 250;

/// Records what happens to the documents of many objects, such as tags. Each
/// part has the ID of an object and the change of its documents. The entries of
/// a document follow the order of the parts.
pub(crate) async fn record_for_each(
    change: &mut Change<'_>,
    (table, document, object): Assigned,
    parts: &[(i64, Value)],
) -> Result<(), Error> {
    if !change.keeps_history {
        return Ok(());
    }
    let of_part = |name| Expr::col((Alias::new("parts"), Alias::new(name)));
    let of_table = |name| (Alias::new(table), Alias::new(name));
    for parts in parts.chunks(OBJECTS_AT_ONCE) {
        let mut rows = parts.iter().zip(0_i64..).map(|((id, changes), place)| {
            Query::select()
                .expr_as(Expr::val(*id), Alias::new("object"))
                .expr_as(Expr::val(changes.to_string()), Alias::new("changes"))
                .expr_as(Expr::val(place), Alias::new("place"))
                .take()
        });
        let mut all = rows.next().expect("a chunk is never empty");
        for row in rows {
            all.union(UnionType::All, row);
        }
        let entries = Query::select()
            .expr(Expr::val("document"))
            .exprs([document, document].map(|name| Expr::col(of_table(name))))
            .exprs(circumstances(change, UPDATE, of_part("changes")))
            .from_subquery(all, Alias::new("parts"))
            .inner_join(
                Alias::new(table),
                of_part("object").equals(of_table(object)),
            )
            .order_by_expr(of_part("place"), Order::Asc)
            .take();
        insert(change, entries).await?;
    }
    Ok(())
}

/// Writes the entries that this query makes. It has all columns.
async fn insert(change: &mut Change<'_>, entries: SelectStatement) -> Result<(), Error> {
    let insert = Query::insert()
        .into_table(Alias::new(ENTRIES))
        .columns(COLUMNS.map(Alias::new))
        .select_from(entries)
        .expect("the query has all columns")
        .take();
    change.connection.execute(&insert).await?;
    Ok(())
}

fn circumstances(change: &Change<'_>, action: &'static str, changes: Expr) -> [Expr; 5] {
    let address = change.actor.address().map(|address| address.to_string());
    [
        action.into(),
        now().into(),
        change.actor.user_id().into(),
        address.into(),
        changes,
    ]
}

/// The text for a value that is not there.
pub(crate) const NOTHING: &str = "None";

/// The new value of a custom field, also of one that the document lost.
pub(crate) fn custom_field(id: i64, name: &str, value: &str) -> Value {
    json!({ "custom_fields": {
        "type": "custom_field",
        "field": name,
        "value": value,
        IDS: [id],
    } })
}

/// Tags that a document got or lost.
pub(crate) fn tags(are_new: bool, tags: &[&Label]) -> Value {
    let operation = if are_new { "add" } else { "delete" };
    let names: Vec<_> = tags.iter().map(|tag| &tag.name).collect();
    let ids: Vec<_> = tags.iter().map(|tag| tag.id).collect();
    json!({ "tags": { "type": "m2m", "operation": operation, "objects": names, IDS: ids } })
}
