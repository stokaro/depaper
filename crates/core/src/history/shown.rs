//! What a reader gets of the history.
//!
//! An entry keeps the names of its time, and a reader may see less than the
//! user who made the change. So a reader gets the IDs, as in the document, but a
//! name only if they can see the object now.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{Alias, ExprTrait, Order, Query};
use depaper_database::{Connection, FromRow};
use serde_json::{Map, Value};

use super::{ENTRIES, IDS};
use crate::access::column;
use crate::document::version::{main_document, require_for_this};
use crate::{Access, Action, Actor, Archive, Error, Kind, Right};

const USERS: &str = "depaper_users";

/// The number of objects without a name for this reader. An object that is gone
/// is one of them, so nobody learns which ones still exist.
const HIDDEN: &str = "hidden";

/// The places of files at an earlier time. They can have the name of any label
/// that the document had, and nobody knows which one.
const PLACES: [&str; 2] = ["filename", "archive_filename"];

/// One change of a document.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryEntry {
    pub id: i64,
    /// Microseconds since 1970.
    pub recorded_at: i64,
    /// `create` or `update`
    pub action: String,
    /// In the form of the API
    pub changes: Map<String, Value>,
    /// Nothing for a change by the server, and if the account is gone.
    pub actor: Option<HistoryActor>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryActor {
    pub id: i64,
    /// Empty if the reader may not see it.
    pub username: String,
}

#[derive(FromRow)]
struct Row {
    id: i64,
    recorded_at: i64,
    action: String,
    changes: String,
    actor_id: Option<i64>,
    username: Option<String>,
}

impl Archive {
    /// The changes of a document, the newest one first. `file` is the document or
    /// one of its versions, which has entries of its own.
    ///
    /// Only the owner and superusers can read it, and everybody if there is no
    /// owner. It has everything that the document ever contained, and whoever
    /// shares a document gives away its present state.
    pub async fn history(&self, actor: &Actor, file: i64) -> Result<Vec<HistoryEntry>, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        if !self.keeps_history() {
            return Err(Error::NoHistory);
        }
        actor.require(Right::To(Action::View, Kind::HistoryEntry))?;
        let mut connection = self.database().connection().await?;
        let document = main_document(&mut connection, file).await?;
        require_for_this(&mut connection, actor, Access::Share, document).await?;
        let rows = read(&mut connection, document, file).await?;
        let mut entries: Vec<_> = rows.into_iter().map(HistoryEntry::from).collect();
        match actor.is_superuser() {
            true => entries
                .iter_mut()
                .flat_map(HistoryEntry::objects)
                .for_each(|change| {
                    change.remove(IDS);
                }),
            false => for_reader(&mut connection, actor, &mut entries).await?,
        }
        Ok(entries)
    }
}

async fn read(connection: &mut Connection, document: i64, file: i64) -> Result<Vec<Row>, Error> {
    let kind = || column(ENTRIES, "object_kind");
    let mut of_file = kind()
        .eq("document")
        .and(column(ENTRIES, "object_id").eq(file));
    if file == document {
        // An old installation has these for the values of custom fields.
        of_file = of_file.or(kind().eq("custom_field_value"));
    }
    let rows = Query::select()
        .exprs(
            ["id", "recorded_at", "action", "changes", "actor_id"]
                .map(|name| column(ENTRIES, name)),
        )
        .expr(column(USERS, "username"))
        .from(Alias::new(ENTRIES))
        .left_join(
            Alias::new(USERS),
            column(USERS, "id").equals((Alias::new(ENTRIES), Alias::new("actor_id"))),
        )
        .and_where(column(ENTRIES, "document_id").eq(document))
        .and_where(of_file)
        .order_by_expr(column(ENTRIES, "recorded_at"), Order::Desc)
        .order_by_expr(column(ENTRIES, "id"), Order::Desc)
        .take();
    Ok(connection.fetch_all(&rows).await?)
}

impl From<Row> for HistoryEntry {
    fn from(row: Row) -> Self {
        let actor = row.actor_id.zip(row.username);
        Self {
            id: row.id,
            recorded_at: row.recorded_at,
            action: row.action,
            // Only an old installation can have something else than an object.
            changes: serde_json::from_str(&row.changes).unwrap_or_default(),
            actor: actor.map(|(id, username)| HistoryActor { id, username }),
        }
    }
}

impl HistoryEntry {
    /// The changes that name other objects. The usual ones are lists with the old
    /// and the new value.
    fn objects(&mut self) -> impl Iterator<Item = &mut Map<String, Value>> {
        self.changes.values_mut().filter_map(Value::as_object_mut)
    }
}

/// Takes away what the reader cannot see now.
async fn for_reader(
    connection: &mut Connection,
    reader: &Actor,
    entries: &mut Vec<HistoryEntry>,
) -> Result<(), Error> {
    entries.retain_mut(|entry| {
        let all = entry.changes.len();
        entry.changes.retain(|name, _| !PLACES.contains(&&**name));
        entry.changes.len() == all || !entry.changes.is_empty()
    });
    let mut ids = BTreeSet::new();
    for change in entries.iter_mut().flat_map(HistoryEntry::objects) {
        if is_list_of_objects(change) {
            ids.extend(ids_in(change).into_iter().flatten());
        }
    }
    let tags = visible_tags(connection, reader, &ids).await?;
    let sees_fields = reader.may(Right::To(Action::View, Kind::CustomField));
    let sees_users = reader.may(Right::To(Action::View, Kind::User));
    for entry in entries {
        for change in entry.objects() {
            if is_list_of_objects(change) {
                name_objects(change, &tags);
            } else if !sees_fields {
                for name in ["field", "value"] {
                    change.insert(name.into(), "".into());
                }
            }
            change.remove(IDS);
        }
        let actor = entry.actor.as_mut().filter(|_| !sees_users);
        if let Some(actor) = actor.filter(|actor| reader.user_id() != Some(actor.id)) {
            actor.username.clear();
        }
    }
    Ok(())
}

fn is_list_of_objects(change: &Map<String, Value>) -> bool {
    change.get("type").is_some_and(|kind| kind == "m2m")
}

/// The ID of each object in the entry. It is unknown for an old entry with a
/// name that no tag had at the takeover.
fn ids_in(change: &Map<String, Value>) -> Vec<Option<i64>> {
    let ids = change.get(IDS).and_then(Value::as_array);
    let ids = ids.into_iter().flatten();
    ids.map(Value::as_i64).collect()
}

/// Leaves the names that the reader can see, and the number of the others. A tag
/// has the name of today, because the reader never saw the older ones.
fn name_objects(change: &mut Map<String, Value>, tags: &BTreeMap<i64, String>) {
    let all = change.get("objects").and_then(Value::as_array);
    let all = all.map_or(0, Vec::len);
    let ids = ids_in(change).into_iter().flatten();
    let names: Vec<_> = ids.filter_map(|id| tags.get(&id)).take(all).collect();
    let hidden = all - names.len();
    let names = names.into_iter().map(|name| name.as_str().into()).collect();
    change.insert("objects".into(), Value::Array(names));
    if hidden > 0 {
        change.insert(HIDDEN.into(), hidden.into());
    }
}

/// The names of the tags that the reader can see, by their ID.
async fn visible_tags(
    connection: &mut Connection,
    reader: &Actor,
    ids: &BTreeSet<i64>,
) -> Result<BTreeMap<i64, String>, Error> {
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let ids: Vec<_> = ids.iter().copied().collect();
    let these = connection.system().id_in_set(Kind::Tag.column("id"), &ids);
    let names = reader
        .visible(Kind::Tag)
        .exprs(["id", "name"].map(|name| Kind::Tag.column(name)))
        .and_where(these)
        .take();
    let names: Vec<(i64, String)> = connection.fetch_all(&names).await?;
    Ok(names.into_iter().collect())
}
