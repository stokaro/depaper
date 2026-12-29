//! The labels with the automatic matching.

use std::collections::BTreeMap;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Condition, ExprTrait, Order, Query};
use depaper_learning::{Group, Label};

use super::view::{Eyes, is_there};
use super::{AUTOMATIC, KINDS};
use crate::{Error, Kind};

pub(super) struct Known {
    pub label: Label,
    pub name: String,
    folded: String,
    owner: Option<i64>,
}

pub(super) fn kind(group: Group) -> Kind {
    let mut kinds = KINDS.into_iter();
    let found = kinds.find(|(known, _)| *known == group);
    found.expect("all groups are there").1
}

pub(super) fn kinds() -> impl Iterator<Item = Kind> {
    KINDS.into_iter().map(|(_, kind)| kind)
}

/// The labels with the automatic matching that a view sees, in their order.
pub(super) async fn known(connection: &mut Connection, eyes: &Eyes) -> Result<Vec<Known>, Error> {
    let mut known = Vec::new();
    for (group, kind) in KINDS {
        let labels = Query::select()
            .exprs(["id", "name", "name_fold", "owner_id"].map(|name| kind.column(name)))
            .from(Alias::new(kind.place().table))
            .cond_where(kind.exists())
            .cond_where(eyes.condition(kind))
            .and_where(kind.column("match_algorithm").eq(AUTOMATIC))
            .order_by_expr(kind.column("id"), Order::Asc)
            .take();
        let labels: Vec<(i64, String, String, Option<i64>)> = connection.fetch_all(&labels).await?;
        known.extend(labels.into_iter().map(|(id, name, folded, owner)| Known {
            label: Label { group, id },
            name,
            folded,
            owner,
        }));
    }
    Ok(known)
}

/// Whether anybody uses the automatic matching.
pub(super) async fn is_used(connection: &mut Connection) -> Result<bool, Error> {
    used_for(connection, Kind::ALL).await
}

pub(super) async fn used_for(
    connection: &mut Connection,
    selected: &[Kind],
) -> Result<bool, Error> {
    for kind in kinds().filter(|kind| selected.contains(kind)) {
        let is_automatic = kind.column("match_algorithm").eq(AUTOMATIC);
        if is_there(connection, kind, Condition::all().add(is_automatic)).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Two people can have a label each for the same company. Somebody who sees both files the
/// same letters there, so a model learns them as one. The result has the first label of the
/// same name for each one. Where the view must not know the names, each one stays alone.
pub(super) fn first_of_name(known: &[Known], eyes: &Eyes) -> BTreeMap<Label, Label> {
    let mut first = BTreeMap::new();
    let first = known.iter().map(|one| {
        let first = match eyes.knows_names(kind(one.label.group)) {
            true => *first
                .entry((one.label.group, &*one.folded))
                .or_insert(one.label),
            false => one.label,
        };
        (one.label, first)
    });
    first.collect()
}

/// The label that a user gets for each one that a model has: the own one of the same name, if
/// there is one.
pub(super) fn choices<'a>(known: &'a [Known], eyes: &Eyes) -> BTreeMap<Label, &'a Known> {
    let mut own = BTreeMap::new();
    for one in known.iter().filter(|one| one.owner.is_some()) {
        if one.owner == eyes.user() && eyes.knows_names(kind(one.label.group)) {
            own.entry((one.label.group, &*one.folded)).or_insert(one);
        }
    }
    let choice = |one: &'a Known| {
        let own = own.get(&(one.label.group, &*one.folded));
        (one.label, *own.unwrap_or(&one))
    };
    known.iter().map(choice).collect()
}
