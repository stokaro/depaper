//! The rows of a document that goes for good.

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query, SelectStatement};
use serde_json::{Map, Value};

use super::entries::{Entry, documents_of, still_there};
use super::notes::{self, NotedFile};
use crate::document::custom_field;
use crate::document::parts::FILES;
use crate::object::Change;
use crate::{Error, Kind, moves, search, sharing};

const HISTORY: &str = "depaper_history_entries";
const BUNDLES: &str = "depaper_share_link_bundles";

/// What is gone from the database.
#[derive(Clone, Debug, Default)]
pub(super) struct Removed {
    pub entries: Vec<i64>,
    /// All versions of these entries. Their files are still there.
    pub versions: Vec<i64>,
    /// The files that were lost before, and have no note.
    pub lost: Vec<NotedFile>,
}

impl Removed {
    pub fn extend(&mut self, other: Self) {
        self.entries.extend(other.entries);
        self.versions.extend(other.versions);
        self.lost.extend(other.lost);
    }
}

/// Removes these entries of the trash with everything that belongs to them, and
/// writes a note about their files. An entry that somebody has restored or
/// removed meanwhile is no error.
pub(super) async fn remove(
    change: &mut Change<'_>,
    ids: &[i64],
    before: Option<i64>,
) -> Result<Removed, Error> {
    let system = change.connection.system();
    let documents = documents_of(change.connection, ids).await?;
    let fields = custom_field::hold_all_ends(change.connection, &documents).await?;
    let entries = still_there(change.connection, change.actor, ids, before).await?;
    if entries.is_empty() {
        return Ok(Removed::default());
    }
    let (alone, documents): (Vec<&Entry>, Vec<&Entry>) =
        entries.iter().partition(|entry| entry.is_version());
    let alone: Vec<_> = alone.iter().map(|entry| entry.id).collect();
    let documents: Vec<_> = documents.iter().map(|entry| entry.id).collect();
    let connection = &mut *change.connection;
    let mut versions = versions_of(connection, &documents).await?;
    versions.extend(&alone);

    let more_names = moves::give_up(connection, &documents, &versions).await?;
    let lost = notes::write(connection, &versions, &more_names).await?;
    // A foreign key would remove these too, but then nobody hears of it.
    custom_field::remove_links_to(change, &documents, &fields).await?;
    let connection = &mut *change.connection;
    let links = share_links_of(connection, &documents, &versions).await?;
    sharing::remove_all(connection, "document", &versions).await?;
    sharing::remove_all(connection, "share_link", &links).await?;
    pack_bundles_again(connection, &documents, &versions).await?;

    forget_missing_words(connection, &versions).await?;

    let column = |name| Expr::col(Alias::new(name));
    let of_versions = column("object_kind")
        .eq("document")
        .and(system.id_in_set(column("object_id"), &versions));
    let of_documents = system.id_in_set(column("document_id"), &documents);
    for entries in [of_documents, of_versions] {
        let delete = Query::delete()
            .from_table(Alias::new(HISTORY))
            .and_where(entries)
            .take();
        connection.execute(&delete).await?;
    }

    // The versions too: the index can still have their texts.
    let of_versions = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(FILES))
        .and_where(system.id_in_set(column("id"), &versions))
        .take();
    search::update_later(connection, of_versions).await?;
    // Texts, tags, values, notes, share links and versions go with them.
    for (table, ids) in [(Kind::Document.place().table, &documents), (FILES, &alone)] {
        if ids.is_empty() {
            continue;
        }
        let delete = Query::delete()
            .from_table(Alias::new(table))
            .and_where(system.id_in_set(column("id"), ids))
            .take();
        connection.execute(&delete).await?;
    }
    Ok(Removed {
        entries: entries.iter().map(|entry| entry.id).collect(),
        versions,
        lost,
    })
}

/// The record of an import stays, but not the list of what the document lacks,
/// because it has words of the text.
async fn forget_missing_words(connection: &mut Connection, versions: &[i64]) -> Result<(), Error> {
    const TASKS: &str = "depaper_tasks";
    const LIST: &str = "missing";
    let column = |name| Expr::col(Alias::new(name));
    let of_versions = connection.system();
    let of_versions = of_versions.id_in_set(column("document_id"), versions);
    let tasks = Query::select()
        .columns(["id", "result"].map(Alias::new))
        .from(Alias::new(TASKS))
        .and_where(of_versions)
        .and_where(column("result").like(format!("%\"{LIST}\"%")))
        .take();
    let tasks: Vec<(i64, String)> = connection.fetch_all(&tasks).await?;
    for (id, result) in tasks {
        // The queue has written it. A text that nobody can read goes completely.
        let mut result: Map<String, Value> = serde_json::from_str(&result).unwrap_or_default();
        result.remove(LIST);
        let update = Query::update()
            .table(Alias::new(TASKS))
            .value(Alias::new("result"), Value::Object(result).to_string())
            .and_where(column("id").eq(id))
            .take();
        connection.execute(&update).await?;
    }
    Ok(())
}

async fn versions_of(connection: &mut Connection, documents: &[i64]) -> Result<Vec<i64>, Error> {
    let of_documents = connection
        .system()
        .id_in_set(Expr::col(Alias::new("document_id")), documents);
    let versions = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(FILES))
        .and_where(of_documents)
        .take();
    ids(connection, &versions).await
}

async fn share_links_of(
    connection: &mut Connection,
    documents: &[i64],
    versions: &[i64],
) -> Result<Vec<i64>, Error> {
    let links = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(Kind::ShareLink.place().table))
        .and_where(names_one(connection, documents, versions))
        .take();
    ids(connection, &links).await
}

/// The packed file of a bundle still has the document, and the row that says so
/// goes. So the bundle has to be packed again before somebody gets it.
async fn pack_bundles_again(
    connection: &mut Connection,
    documents: &[i64],
    versions: &[i64],
) -> Result<(), Error> {
    let bundles = Query::select()
        .column(Alias::new("bundle_id"))
        .from(Alias::new("depaper_share_link_bundle_documents"))
        .and_where(names_one(connection, documents, versions))
        .take();
    let update = Query::update()
        .table(Alias::new(BUNDLES))
        .value(Alias::new("status"), "pending")
        .value(Alias::new("built_at"), Option::<i64>::None)
        .value(Alias::new("size_bytes"), Option::<i64>::None)
        .and_where(Expr::col(Alias::new("id")).in_subquery(bundles))
        .take();
    connection.execute(&update).await?;
    Ok(())
}

/// The condition for a row about one of these documents or versions.
fn names_one(connection: &Connection, documents: &[i64], versions: &[i64]) -> Expr {
    let system = connection.system();
    let of_documents = system.id_in_set(Expr::col(Alias::new("document_id")), documents);
    of_documents.or(system.id_in_set(Expr::col(Alias::new("file_id")), versions))
}

async fn ids(connection: &mut Connection, rows: &SelectStatement) -> Result<Vec<i64>, Error> {
    let ids: Vec<(i64,)> = connection.fetch_all(rows).await?;
    Ok(ids.into_iter().map(|(id,)| id).collect())
}
