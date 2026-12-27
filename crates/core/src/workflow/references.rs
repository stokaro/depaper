use std::collections::{BTreeMap, BTreeSet};

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};

use super::input::{ReferenceField, ReferenceInput};
use crate::{Actor, Error, Kind, Problems};

/// The objects in the filters of a trigger, or those that an action assigns or removes.
/// The API has a field for each group of them.
///
/// These are only IDs. The reader can be somebody who does not see such an object. An
/// answer has its ID all the same: a client that sends the trigger back would remove a
/// filter that it does not know, and the workflow would act on more documents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct References(BTreeMap<String, Vec<i64>>);

impl References {
    /// The IDs in a field, in their order.
    pub fn all(&self, field: &str) -> Vec<i64> {
        self.0.get(field).cloned().unwrap_or_default()
    }

    /// The ID in a field that has one at most.
    pub fn one(&self, field: &str) -> Option<i64> {
        self.0.get(field)?.first().copied()
    }

    /// The same with the new IDs of some fields.
    pub(super) fn with(&self, input: ReferenceInput) -> Self {
        let mut all = self.0.clone();
        for (field, ids) in input {
            let ids: Vec<_> = BTreeSet::from_iter(ids).into_iter().collect();
            match ids.is_empty() {
                true => all.remove(field),
                false => all.insert(field.to_owned(), ids),
            };
        }
        Self(all)
    }

    /// An ID that is not here yet must be one of an object that the actor sees.
    pub(super) async fn check(
        &self,
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        fields: &[ReferenceField],
    ) -> Result<Problems, Error> {
        let mut problems = Problems::default();
        for (field, kind, _) in fields {
            let before = old.map(|old| old.all(field)).unwrap_or_default();
            let now = self.all(field);
            let missing = actor.check_references(connection, field, *kind, &before, &now);
            problems.extend(missing.await?);
        }
        Ok(problems)
    }

    /// Writes them for a trigger or an action, in place of the old ones.
    pub(super) async fn write(
        &self,
        connection: &mut Connection,
        (table, owner): (&'static str, &'static str),
        id: i64,
        fields: &[ReferenceField],
    ) -> Result<(), Error> {
        let delete = Query::delete()
            .from_table(Alias::new(table))
            .and_where(Expr::col(Alias::new(owner)).eq(id))
            .take();
        connection.execute(&delete).await?;
        let mut insert = Query::insert()
            .into_table(Alias::new(table))
            .columns([owner, "role", "object_kind", "object_id"].map(Alias::new))
            .take();
        let mut is_empty = true;
        for (field, kind, _) in fields {
            let Some(kind) = name_of(*kind) else {
                continue;
            };
            for object in self.all(field) {
                insert.values_panic([id.into(), (*field).into(), kind.into(), object.into()]);
                is_empty = false;
            }
        }
        if !is_empty {
            connection.execute(&insert).await?;
        }
        Ok(())
    }

    /// Reads them for several triggers or actions. `owner` is the column with the ID of
    /// the trigger or of the action.
    pub(super) async fn read(
        connection: &mut Connection,
        (table, owner): (&'static str, &'static str),
        ids: &[i64],
    ) -> Result<BTreeMap<i64, Self>, Error> {
        let of_these = connection
            .system()
            .id_in_set(Expr::col(Alias::new(owner)), ids);
        let rows = Query::select()
            .columns([owner, "role", "object_id"].map(Alias::new))
            .from(Alias::new(table))
            .and_where(of_these)
            .order_by(Alias::new("object_id"), Order::Asc)
            .take();
        let rows: Vec<(i64, String, i64)> = connection.fetch_all(&rows).await?;
        let mut references: BTreeMap<i64, Self> = BTreeMap::new();
        for (owner, field, object) in rows {
            let fields = &mut references.entry(owner).or_default().0;
            fields.entry(field).or_default().push(object);
        }
        Ok(references)
    }
}

/// The name of a kind in the tables with the references, if workflows can name it.
pub(super) fn name_of(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::CustomField => Some("custom_field"),
        Kind::Group => Some("group"),
        Kind::User => Some("user"),
        _ => kind.place().grants(),
    }
}
