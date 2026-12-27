//! What is in the trash, and for whom.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query, SelectStatement};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;

use super::Trash;
use crate::access::{column, not_allowed};
use crate::document::parts::{self, FILES};
use crate::label::lock_these;
use crate::object::{Reading, read};
use crate::{
    Access, Action, Actor, Date, Document, DocumentDetails, Error, Found, Kind, List, Page,
    Problems, Right, SharingDetails, now,
};

/// The table of the documents, in all queries of this file.
const DOCUMENTS: &str = "depaper_documents";

/// The begin of 2022, the first year of paperless-ngx. Depaper is younger.
const FIRST_DELETION: i64 = 1_640_995_200_000_000;

/// A document, or a version that somebody deleted alone. While its document is
/// in the trash too, such a version is no entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, FromRow)]
pub(super) struct Entry {
    /// A version has the number of its file.
    pub id: i64,
    pub document_id: i64,
    created: Date,
    pub deleted_at: i64,
    /// Whether the actor may restore and remove it.
    pub is_allowed: bool,
}

impl Entry {
    pub fn is_version(&self) -> bool {
        self.id != self.document_id
    }
}

/// How the trash is sorted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrashOrder {
    /// The newest document first, by its date.
    #[default]
    Created,
    /// What somebody deleted first.
    FirstDeleted,
    LastDeleted,
}

/// Which part of the trash an actor wants.
#[derive(Clone, Debug)]
pub struct TrashSelection {
    pub order: TrashOrder,
    pub page: Page,
    /// At least 1.
    pub page_size: u64,
    /// Whether the result has the IDs of all pages.
    pub with_all_ids: bool,
    pub sharing: SharingDetails,
    pub details: DocumentDetails,
}

/// Which entries a query finds.
#[derive(Clone, Copy)]
enum Wanted<'a> {
    Ids(&'a [i64]),
    /// Those that the actor may restore, and perhaps only the ones that somebody
    /// deleted before this time.
    Own(Option<i64>),
}

/// The entries, in the order of their IDs. The two kinds have separate queries,
/// because each has an index of its own.
async fn find(
    connection: &mut Connection,
    actor: &Actor,
    wanted: Wanted<'_>,
) -> Result<Vec<Entry>, Error> {
    let system = connection.system();
    // Nobody can grant the use of the trash. The owner decides alone about the
    // end of a document, like about its sharing.
    let is_allowed = actor.condition(Access::Share, Kind::Document);
    let entry = |table: &'static str| {
        let mut entry = Query::select()
            .expr(column(table, "id"))
            .expr_as(
                match table {
                    FILES => column(FILES, "document_id"),
                    _ => column(DOCUMENTS, "id"),
                },
                Alias::new("document_id"),
            )
            .expr(column(DOCUMENTS, "created"))
            .expr(column(table, "deleted_at"))
            .expr_as(
                Expr::case(is_allowed.clone(), true).finally(false),
                Alias::new("is_allowed"),
            )
            .from(Alias::new(table))
            .and_where(column(table, "deleted_at").is_not_null())
            .take();
        match wanted {
            Wanted::Ids(ids) => entry.and_where(system.id_in_set(column(table, "id"), ids)),
            Wanted::Own(before) => {
                entry
                    .cond_where(is_allowed.clone())
                    .and_where_option(before.map(|before| {
                        let is_old = column(table, "deleted_at").lt(before);
                        is_old.and(has_wrong_time(table).not())
                    }))
            }
        };
        entry
    };
    let documents = entry(DOCUMENTS);
    let mut versions = entry(FILES);
    versions
        .inner_join(
            Alias::new(DOCUMENTS),
            column(DOCUMENTS, "id").equals((Alias::new(FILES), Alias::new("document_id"))),
        )
        .and_where(column(DOCUMENTS, "deleted_at").is_null());
    let mut entries: Vec<Entry> = connection.fetch_all(&documents).await?;
    entries.extend(connection.fetch_all::<Entry>(&versions).await?);
    entries.sort_unstable_by_key(|entry| entry.id);
    Ok(entries)
}

/// The IDs of everything that the actor may remove, or of what somebody deleted
/// before a time.
pub(super) async fn all_of(
    connection: &mut Connection,
    actor: &Actor,
    before: Option<i64>,
) -> Result<Vec<i64>, Error> {
    let entries = find(connection, actor, Wanted::Own(before)).await?;
    Ok(entries.into_iter().map(|entry| entry.id).collect())
}

/// A computer without a battery for its clock can start in the year 1970. What
/// somebody deletes then looks very old as soon as the clock is right. Such an
/// entry has a deletion before its addition. Or both are older than each program
/// that can have written them.
fn has_wrong_time(table: &'static str) -> Expr {
    let deleted_at = || column(table, "deleted_at");
    // Otherwise the time of the addition is the wrong one.
    let was_added = column(table, "added_at").lte(now());
    let is_before = deleted_at().lt(column(table, "added_at")).and(was_added);
    deleted_at().lt(FIRST_DELETION).or(is_before)
}

/// The days of an entry with a wrong time begin now. Returns the number of such
/// documents and versions.
pub(super) async fn correct_times(connection: &mut Connection) -> Result<u64, Error> {
    let mut count = 0;
    for table in [DOCUMENTS, FILES] {
        let update = Query::update()
            .table(Alias::new(table))
            .value(Alias::new("deleted_at"), now())
            .and_where(column(table, "deleted_at").is_not_null())
            .and_where(has_wrong_time(table))
            .take();
        count += connection.execute(&update).await?;
    }
    Ok(count)
}

/// These entries, if all of them are in the trash and the actor may use them.
/// The error does not say which one is the problem, because the actor perhaps
/// does not know about it.
pub(super) async fn check(
    connection: &mut Connection,
    actor: &Actor,
    ids: &[i64],
) -> Result<Vec<Entry>, Error> {
    let entries = find(connection, actor, Wanted::Ids(ids)).await?;
    // An ID that is there twice is an error too, as in v3.6.3.
    if entries.len() != ids.len() {
        return Err(Problems::one("documents", Text::NotInTrash).into());
    }
    match entries.iter().all(|entry| entry.is_allowed) {
        true => Ok(entries),
        false => Err(not_allowed()),
    }
}

/// The requested entries that are still present. A missing entry is allowed;
/// an entry that belongs to somebody else still refuses the operation.
pub(super) async fn restorable(
    connection: &mut Connection,
    actor: &Actor,
    ids: &[i64],
) -> Result<Vec<Entry>, Error> {
    let entries = find(connection, actor, Wanted::Ids(ids)).await?;
    if entries.iter().any(|entry| !entry.is_allowed) {
        return Err(not_allowed());
    }
    Ok(entries)
}

/// Like [`check`]. Nobody else can change these documents until the end of the
/// transaction.
pub(super) async fn hold(
    connection: &mut Connection,
    actor: &Actor,
    ids: &[i64],
) -> Result<Vec<Entry>, Error> {
    let documents = documents_of(connection, ids).await?;
    lock_these(connection, &documents).await?;
    check(connection, actor, ids).await
}

/// The entries of these that are still there, that the actor may use, and that
/// somebody deleted before this time. The caller has locked their documents.
pub(super) async fn still_there(
    connection: &mut Connection,
    actor: &Actor,
    ids: &[i64],
    before: Option<i64>,
) -> Result<Vec<Entry>, Error> {
    let mut entries = find(connection, actor, Wanted::Ids(ids)).await?;
    entries
        .retain(|entry| entry.is_allowed && before.is_none_or(|before| entry.deleted_at < before));
    Ok(entries)
}

/// The documents that these files belong to, in the order of their IDs.
pub(super) async fn documents_of(
    connection: &mut Connection,
    files: &[i64],
) -> Result<Vec<i64>, Error> {
    let documents = Query::select()
        .distinct()
        .column(Alias::new("document_id"))
        .from(Alias::new(FILES))
        .and_where(
            connection
                .system()
                .id_in_set(Expr::col(Alias::new("id")), files),
        )
        .take();
    let documents: Vec<(i64,)> = connection.fetch_all(&documents).await?;
    let documents: BTreeSet<_> = documents.into_iter().map(|(id,)| id).collect();
    Ok(documents.into_iter().collect())
}

impl Trash {
    /// The entries that the actor may restore. A document that somebody else has
    /// shared is not among them.
    pub async fn list(
        &self,
        actor: &Actor,
        selection: TrashSelection,
    ) -> Result<List<Document>, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let actor = actor.clone();
        // A page with the texts of many documents is large.
        let is_slow = selection.page_size > crate::object::LARGE_PAGE;
        let archive = &self.0.archive;
        archive
            .read(is_slow, |mut connection| async move {
                list(&mut connection, &actor, selection).await
            })
            .await
    }
}

async fn list(
    connection: &mut Connection,
    actor: &Actor,
    selection: TrashSelection,
) -> Result<List<Document>, Error> {
    let mut entries = find(connection, actor, Wanted::Own(None)).await?;
    match selection.order {
        TrashOrder::Created => entries.sort_by(|one, other| {
            let key = |entry: &Entry| (entry.created, entry.id);
            key(other).cmp(&key(one))
        }),
        TrashOrder::FirstDeleted => entries.sort_by_key(|entry| entry.deleted_at),
        TrashOrder::LastDeleted => {
            entries.sort_by_key(|entry| std::cmp::Reverse(entry.deleted_at));
        }
    }
    let count = entries.len() as u64;
    let (page, last_page) = selection.page.of(count, selection.page_size)?;
    let all_ids = selection.with_all_ids;
    let all_ids = all_ids.then(|| entries.iter().map(|entry| entry.id).collect());
    let first = (page - 1).saturating_mul(selection.page_size);
    let shown = entries
        .into_iter()
        .skip(usize::try_from(first).unwrap_or(usize::MAX))
        .take(usize::try_from(selection.page_size).unwrap_or(usize::MAX));
    let shown: Vec<_> = shown.collect();
    Ok(List {
        count,
        page,
        last_page,
        all_ids,
        count_with_descendants: None,
        objects: read_entries(connection, actor, &selection, &shown).await?,
    })
}

/// Reads the entries of a page, in their order. One that is gone meanwhile is
/// missing.
async fn read_entries(
    connection: &mut Connection,
    actor: &Actor,
    selection: &TrashSelection,
    entries: &[Entry],
) -> Result<Vec<Found<Document>>, Error> {
    let mut found = BTreeMap::new();
    for are_versions in [false, true] {
        let entries = entries
            .iter()
            .filter(|entry| entry.is_version() == are_versions);
        let entries: Vec<_> = entries.collect();
        if entries.is_empty() {
            continue;
        }
        let documents: Vec<_> = entries.iter().map(|entry| entry.document_id).collect();
        let details = match are_versions {
            true => DocumentDetails::default(),
            false => selection.details.clone(),
        };
        let reading = Reading {
            actor,
            order: &[],
            sharing: selection.sharing,
            details,
        };
        let of_entries = rows(connection, &documents);
        let documents = read::<Document>(connection, &reading, of_entries).await?;
        let documents = documents.into_iter().map(|found| (found.object.id, found));
        let documents: BTreeMap<_, _> = documents.collect();
        if !are_versions {
            found.extend(documents);
            continue;
        }
        let ids: Vec<_> = entries.iter().map(|entry| entry.id).collect();
        let versions = parts::versions_in_trash(connection, &ids).await?;
        let mut texts = parts::texts(connection, selection.details.text, &ids).await?;
        for version in versions {
            let Some(main) = documents.get(&version.document_id) else {
                continue;
            };
            let id = version.id;
            let entry = entries.iter().find(|entry| entry.id == id);
            let Some(entry) = entry else { continue };
            let content = texts.remove(&id);
            let object = main
                .object
                .deleted_version(version, entry.deleted_at, content);
            let sharing = main.sharing.clone();
            found.insert(id, Found { object, sharing });
        }
    }
    let found = entries.iter().filter_map(|entry| found.remove(&entry.id));
    Ok(found.collect())
}

fn rows(connection: &Connection, documents: &[i64]) -> SelectStatement {
    let these = connection
        .system()
        .id_in_set(Kind::Document.column("id"), documents);
    Query::select()
        .from(Alias::new(DOCUMENTS))
        .and_where(these)
        .take()
}
