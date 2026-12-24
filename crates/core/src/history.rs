//! Who changed what. Each function writes in the transaction of the change.

use depaper_database::sea_query::{Alias, Expr, Query, SelectStatement};
use serde_json::{Value, json};

use crate::object::Change;
use crate::{Error, now};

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
    if !change.keeps_history {
        return Ok(());
    }
    let mut values = vec!["document".into(), document.into(), file.into()];
    values.extend(circumstances(change, action, changes));
    let insert = Query::insert()
        .into_table(Alias::new("depaper_history_entries"))
        .columns(COLUMNS.map(Alias::new))
        .values_panic(values)
        .take();
    change.connection.execute(&insert).await?;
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
        .exprs(circumstances(change, UPDATE, changes))
        .from_subquery(documents, named)
        .take();
    let insert = Query::insert()
        .into_table(Alias::new("depaper_history_entries"))
        .columns(COLUMNS.map(Alias::new))
        .select_from(entries)
        .expect("the query has all columns")
        .take();
    change.connection.execute(&insert).await?;
    Ok(())
}

fn circumstances(change: &Change<'_>, action: &'static str, changes: &Value) -> [Expr; 5] {
    let address = change.actor.address().map(|address| address.to_string());
    [
        action.into(),
        now().into(),
        change.actor.user_id().into(),
        address.into(),
        changes.to_string().into(),
    ]
}

/// The text for a value that is not there.
pub(crate) const NOTHING: &str = "None";

/// The new value of a custom field, also of one that the document lost.
pub(crate) fn custom_field(name: &str, value: &str) -> Value {
    json!({ "custom_fields": { "type": "custom_field", "field": name, "value": value } })
}

/// Tags that a document got or lost.
pub(crate) fn tags(are_new: bool, names: &[&str]) -> Value {
    let operation = if are_new { "add" } else { "delete" };
    json!({ "tags": { "type": "m2m", "operation": operation, "objects": names } })
}
