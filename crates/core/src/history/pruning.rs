//! Removes the entries whose object is gone. A document takes its entries along
//! when it leaves the trash, so the others are mostly from an old installation.

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};

use super::ENTRIES;
use crate::access::column;
use crate::document::parts::{FILES, VALUES};
use crate::object::{LOCKS_AT_ONCE, repeated};
use crate::{Archive, Error, Kind};

/// The kinds of objects in the entries that have a table with an ID. The
/// takeover uses the same names.
const KINDS: [(&str, Kind); 15] = [
    ("user", Kind::User),
    ("group", Kind::Group),
    ("tag", Kind::Tag),
    ("correspondent", Kind::Correspondent),
    ("document_type", Kind::DocumentType),
    ("storage_path", Kind::StoragePath),
    ("saved_view", Kind::SavedView),
    ("ocr_template", Kind::OcrTemplate),
    ("note", Kind::Note),
    ("custom_field", Kind::CustomField),
    ("workflow", Kind::Workflow),
    ("share_link", Kind::ShareLink),
    ("share_link_bundle", Kind::ShareLinkBundle),
    ("mail_account", Kind::MailAccount),
    ("mail_rule", Kind::MailRule),
];

/// The object of a deleted entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pruned {
    /// For example `document` or `custom_field_value`
    pub kind: &'static str,
    pub object_id: i64,
}

impl Archive {
    /// Deletes every entry whose object does not exist anymore, or none of them
    /// if something fails. An entry about something in the trash stays. The
    /// result has one line for each entry.
    pub async fn prune_history(&self) -> Result<Vec<Pruned>, Error> {
        // The look at all entries keeps nobody waiting. An object that is gone
        // does not come back, because nobody gets its number again.
        let mut connection = self.database().connection().await?;
        let mut found = Vec::new();
        for (kind, exists) in objects() {
            for (entry, object_id) in lost(&mut connection, kind, exists).await? {
                found.push((entry, Pruned { kind, object_id }));
            }
        }
        drop(connection);
        found.sort_unstable_by_key(|(entry, _)| *entry);
        let (entries, pruned): (Vec<_>, Vec<_>) = found.into_iter().unzip();
        if entries.is_empty() {
            return Ok(pruned);
        }
        repeated(|| async {
            let mut transaction = self.database().begin().await?;
            for entries in entries.chunks(LOCKS_AT_ONCE) {
                let these = transaction
                    .system()
                    .id_in_set(Expr::col(Alias::new("id")), entries);
                let delete = Query::delete()
                    .from_table(Alias::new(ENTRIES))
                    .and_where(these)
                    .take();
                transaction.execute(&delete).await?;
            }
            transaction.commit().await?;
            Ok(())
        })
        .await?;
        Ok(pruned)
    }
}

/// Each kind of objects in the entries, with the table and the condition for the
/// row of the object.
fn objects() -> impl Iterator<Item = (&'static str, (&'static str, Expr))> {
    let same = |table, name, of_entry| column(table, name).eq(column(ENTRIES, of_entry));
    let with_id = KINDS.into_iter().map(move |(name, kind)| {
        let table = kind.place().table;
        (name, (table, same(table, "id", "object_id")))
    });
    // A version is a document in the entries.
    let documents = ("document", (FILES, same(FILES, "id", "object_id")));
    // A value has no number of its own.
    let of_value = same(VALUES, "document_id", "document_id");
    let of_value = of_value.and(same(VALUES, "field_id", "field_id"));
    let values = ("custom_field_value", (VALUES, of_value));
    [documents, values].into_iter().chain(with_id)
}

/// The entries of one kind without their object, with the ID of the object.
async fn lost(
    connection: &mut Connection,
    kind: &str,
    (table, is_object): (&'static str, Expr),
) -> Result<Vec<(i64, i64)>, Error> {
    let object = Query::select()
        .expr(Expr::val(1))
        .from(Alias::new(table))
        .and_where(is_object)
        .take();
    let entries = Query::select()
        .exprs(["id", "object_id"].map(|name| column(ENTRIES, name)))
        .from(Alias::new(ENTRIES))
        .and_where(column(ENTRIES, "object_kind").eq(kind))
        .and_where(Expr::exists(object).not())
        .order_by_expr(column(ENTRIES, "id"), Order::Asc)
        .take();
    Ok(connection.fetch_all(&entries).await?)
}
