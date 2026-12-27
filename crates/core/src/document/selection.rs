//! Several documents that an actor names for one operation, and what they have
//! in common.

use std::collections::BTreeMap;
use std::time::Duration;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, SelectStatement};
use depaper_texts::Text;

use super::Document;
use super::filter::Related;
use crate::object::{self, Filter, are_slow, existing, filtered, ids, visible};
use crate::{Action, Actor, Archive, Error, Kind, Problems, Right};

/// The documents for one operation. A document in the trash is never one of
/// them.
#[derive(Clone)]
pub enum DocumentSelection {
    /// Exactly these ones. A missing one is an error, and one that the actor
    /// cannot see is the same error.
    Ids(Vec<i64>),
    /// All documents that the actor can see and that pass the filters.
    Matching {
        filters: Vec<Filter<Document>>,
        excluded: Vec<i64>,
        /// How many documents the user has seen in the selection.
        expected_count: Option<i64>,
    },
}

/// How many documents of a selection have each object, by the ID of the object.
/// All objects are there that the reader can see, also with 0 documents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentCounts {
    pub correspondents: BTreeMap<i64, i64>,
    pub tags: BTreeMap<i64, i64>,
    pub document_types: BTreeMap<i64, i64>,
    pub storage_paths: BTreeMap<i64, i64>,
    pub custom_fields: BTreeMap<i64, i64>,
}

impl DocumentSelection {
    fn filters(&self) -> &[Filter<Document>] {
        match self {
            Self::Ids(_) => &[],
            Self::Matching { filters, .. } => filters,
        }
    }

    /// Whether a filter can take long in a large archive.
    pub fn is_slow(&self) -> bool {
        are_slow(self.filters())
    }

    /// The numbers of the selected documents. It is an error if the user has seen
    /// another number of them.
    pub(crate) async fn ids(
        &self,
        connection: &mut Connection,
        actor: &Actor,
    ) -> Result<Vec<i64>, Error> {
        let rows = self.rows(connection, actor).await?;
        let ids = ids::<Document>(connection, rows).await?;
        if let Self::Matching {
            expected_count: Some(expected),
            ..
        } = *self
        {
            let found = ids.len().cast_signed() as i64;
            if expected != found {
                return Err(Error::OtherCount { expected, found });
            }
        }
        Ok(ids)
    }

    /// The rows of the selected documents, without any columns yet.
    pub(crate) async fn rows(
        &self,
        connection: &mut Connection,
        actor: &Actor,
    ) -> Result<SelectStatement, Error> {
        let system = connection.system();
        let is_one_of = |ids: &[i64]| system.id_in_set(Kind::Document.column("id"), ids);
        match self {
            Self::Ids(ids) => {
                check(connection, actor, ids).await?;
                Ok(visible::<Document>(actor).and_where(is_one_of(ids)).take())
            }
            Self::Matching {
                filters, excluded, ..
            } => {
                let mut rows = filtered(connection, actor, filters).await?;
                if !excluded.is_empty() {
                    rows.and_where(is_one_of(excluded).not());
                }
                Ok(rows)
            }
        }
    }
}

/// Nobody learns here that a document exists which they cannot see.
async fn check(connection: &mut Connection, actor: &Actor, ids: &[i64]) -> Result<(), Error> {
    let seen = count_of(connection, visible::<Document>(actor), ids).await?;
    match seen == ids.len() {
        true => Ok(()),
        false => Err(Problems::one("documents", Text::DocumentsNotUnique).into()),
    }
}

/// How many of the rows are one of these documents.
async fn count_of(
    connection: &mut Connection,
    mut rows: SelectStatement,
    ids: &[i64],
) -> Result<usize, Error> {
    let mut different = ids.to_vec();
    different.sort_unstable();
    different.dedup();
    let is_one_of = connection
        .system()
        .id_in_set(Kind::Document.column("id"), &different);
    let rows = rows
        .expr_as(Kind::Document.column("id").count(), Alias::new("count"))
        .and_where(is_one_of);
    let (count,): (i64,) = connection.fetch_one(rows).await?;
    Ok(usize::try_from(count).unwrap_or(0))
}

impl Archive {
    /// The number of selected documents. The database gives up after the limit,
    /// and the error is `TooSlow`.
    pub async fn count_documents(
        &self,
        actor: &Actor,
        selection: &DocumentSelection,
        limit: Duration,
    ) -> Result<u64, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let (actor, selection) = (actor.clone(), selection.clone());
        self.read_within(limit, selection.is_slow(), |mut connection| async move {
            let rows = selection.rows(&mut connection, &actor).await?;
            object::count::<Document>(&mut connection, rows).await
        })
        .await
    }

    /// The numbers of the documents that the actor wants to have as files, in
    /// their order. As for the files of one document, a hidden one is
    /// `Forbidden`.
    pub async fn documents_for_download(
        &self,
        actor: &Actor,
        selection: &DocumentSelection,
    ) -> Result<Vec<i64>, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let (actor, selection) = (actor.clone(), selection.clone());
        self.read(selection.is_slow(), |mut connection| async move {
            if let DocumentSelection::Ids(ids) = &selection {
                let all = count_of(&mut connection, existing::<Document>(), ids).await?;
                let seen = count_of(&mut connection, visible::<Document>(&actor), ids).await?;
                if seen < all && all == ids.len() {
                    return Err(Error::Forbidden(Text::DocumentHidden));
                }
            }
            let mut ids = selection.ids(&mut connection, &actor).await?;
            ids.sort_unstable();
            Ok(ids)
        })
        .await
    }

    /// Counts the documents of a selection for each tag, correspondent, type,
    /// storage path and custom field.
    pub async fn count_selection(
        &self,
        actor: &Actor,
        selection: &DocumentSelection,
    ) -> Result<DocumentCounts, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let (actor, selection) = (actor.clone(), selection.clone());
        self.read(selection.is_slow(), |mut connection| async move {
            count_all(&mut connection, &actor, &selection).await
        })
        .await
    }
}

async fn count_all(
    connection: &mut Connection,
    actor: &Actor,
    selection: &DocumentSelection,
) -> Result<DocumentCounts, Error> {
    let mut rows = selection.rows(connection, actor).await?;
    if !selection.filters().is_empty() {
        // Some filters read the text of all documents. Here they do it once,
        // and not for each kind.
        let ids = ids::<Document>(connection, rows).await?;
        let is_selected = connection
            .system()
            .id_in_set(Kind::Document.column("id"), &ids);
        rows = existing::<Document>().and_where(is_selected).take();
    }
    let mut counts = DocumentCounts::default();
    for (related, counts) in [
        (Related::Correspondent, &mut counts.correspondents),
        (Related::Tag, &mut counts.tags),
        (Related::DocumentType, &mut counts.document_types),
        (Related::StoragePath, &mut counts.storage_paths),
        (Related::CustomField, &mut counts.custom_fields),
    ] {
        *counts = count(connection, actor, &rows, related).await?;
    }
    Ok(counts)
}

async fn count(
    connection: &mut Connection,
    reader: &Actor,
    documents: &SelectStatement,
    related: Related,
) -> Result<BTreeMap<i64, i64>, Error> {
    let kind = related.kind();
    let objects = reader
        .visible(kind)
        .expr(kind.column("id"))
        .order_by_expr(kind.column("id"), Order::Asc)
        .take();
    let objects: Vec<(i64,)> = connection.fetch_all(&objects).await?;
    let mut counts: BTreeMap<_, _> = objects.into_iter().map(|(id,)| (id, 0)).collect();
    if counts.is_empty() {
        return Ok(counts);
    }
    let used = related
        .of(documents.clone())
        .expr_as(related.id(), Alias::new("id"))
        .expr_as(Expr::cust("COUNT(*)"), Alias::new("count"))
        .add_group_by([related.id()])
        .take();
    for (id, count) in connection.fetch_all::<(i64, i64)>(&used).await? {
        // A document can have a tag that the reader cannot see.
        counts.entry(id).and_modify(|known| *known = count);
    }
    Ok(counts)
}
