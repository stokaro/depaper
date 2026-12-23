//! The owner of an object, and the users and groups that it is shared with.

use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, JoinType, Order, Query};
use depaper_database::{Connection, FromRow};

use crate::{Actor, Error, Kind, Problems};

/// What a reader learns about the rights for an object.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sharing {
    pub owner: Option<i64>,
    /// Whether the reader may change the object.
    pub may_change: bool,
    /// Only when the reader asked for them.
    pub grants: Option<Grants>,
}

/// Who may see and change an object, besides its owner. The IDs are in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grants {
    pub view: Holders,
    pub change: Holders,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holders {
    pub users: Vec<i64>,
    pub groups: Vec<i64>,
}

/// A change of the owner and the grants. `None` keeps the value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharingInput {
    /// In a new object, `None` makes the actor the owner.
    pub owner: Option<Option<i64>>,
    pub grants: Option<GrantsInput>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GrantsInput {
    pub view: HoldersInput,
    pub change: HoldersInput,
}

/// The complete new list of holders, or `None` to keep the old one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HoldersInput {
    pub users: Option<Vec<i64>>,
    pub groups: Option<Vec<i64>>,
}

/// The two tables of grants have the same form.
#[derive(Clone, Copy)]
struct Table {
    name: &'static str,
    holder: &'static str,
    /// The kind of the holders.
    accounts: Kind,
}

const USERS: Table = Table {
    name: "depaper_object_user_grants",
    holder: "user_id",
    accounts: Kind::User,
};

const GROUPS: Table = Table {
    name: "depaper_object_group_grants",
    holder: "group_id",
    accounts: Kind::Group,
};

#[derive(FromRow)]
struct Grant {
    object_id: i64,
    holder: i64,
    can_change: bool,
    can_delete: bool,
}

/// The grants of several objects, by the ID of the object.
pub(crate) async fn read(
    connection: &mut Connection,
    kind: &'static str,
    ids: &[i64],
) -> Result<BTreeMap<i64, Grants>, Error> {
    let mut grants: BTreeMap<i64, Grants> = ids.iter().map(|id| (*id, Grants::default())).collect();
    for table in [USERS, GROUPS] {
        for grant in rows(connection, table, kind, ids).await? {
            let Some(grants) = grants.get_mut(&grant.object_id) else {
                continue;
            };
            table.holders(&mut grants.view).push(grant.holder);
            if grant.can_change {
                table.holders(&mut grants.change).push(grant.holder);
            }
        }
    }
    Ok(grants)
}

/// The grants that have an effect. A right without the right to see comes from
/// an old installation, and nobody can use it.
async fn rows(
    connection: &mut Connection,
    table: Table,
    kind: &'static str,
    ids: &[i64],
) -> Result<Vec<Grant>, Error> {
    let object = Expr::col(Alias::new("object_id"));
    let statement = Query::select()
        .columns(["object_id", "can_change", "can_delete"].map(Alias::new))
        .expr_as(Expr::col(Alias::new(table.holder)), Alias::new("holder"))
        .from(Alias::new(table.name))
        .and_where(Expr::col(Alias::new("object_kind")).eq(kind))
        .and_where(connection.system().id_in_set(object, ids))
        .and_where(Expr::col(Alias::new("can_view")).eq(true))
        .order_by(Alias::new(table.holder), Order::Asc)
        .take();
    Ok(connection.fetch_all(&statement).await?)
}

impl Table {
    fn holders(self, of: &mut Holders) -> &mut Vec<i64> {
        match self.holder {
            "user_id" => &mut of.users,
            _ => &mut of.groups,
        }
    }

    fn input(self, of: &HoldersInput) -> Option<&Vec<i64>> {
        match self.holder {
            "user_id" => of.users.as_ref(),
            _ => of.groups.as_ref(),
        }
    }
}

/// Finds the users and groups in the input that do not exist, and IDs that
/// occur twice.
pub(crate) async fn check(
    connection: &mut Connection,
    input: &SharingInput,
) -> Result<Problems, Error> {
    // Everybody can share with accounts that they cannot see. The interface
    // shows such an account by its ID.
    let system = Actor::system();
    let owner = input.owner.flatten();
    let mut problems = system
        .check_references(connection, "owner", Kind::User, &[], owner.as_slice())
        .await?;
    let Some(grants) = &input.grants else {
        return Ok(problems);
    };
    let field = "set_permissions";
    for table in [USERS, GROUPS] {
        for holders in [&grants.view, &grants.change] {
            let Some(ids) = table.input(holders) else {
                continue;
            };
            let mut different = ids.clone();
            different.sort_unstable();
            different.dedup();
            if different.len() < ids.len() {
                let what = table.accounts.in_words();
                let message = format!("The ID of a {what} occurs more than once in a list.");
                problems.add(field, message);
            }
            let missing =
                system.check_references(connection, field, table.accounts, &[], &different);
            problems.extend(missing.await?);
        }
    }
    Ok(problems)
}

/// Replaces the parts of the grants that the input contains.
pub(crate) async fn write(
    connection: &mut Connection,
    kind: &'static str,
    object: i64,
    input: &GrantsInput,
) -> Result<(), Error> {
    for table in [USERS, GROUPS] {
        let (view, change) = (table.input(&input.view), table.input(&input.change));
        if view.is_none() && change.is_none() {
            continue;
        }
        // The rights of each holder who can see the object: to change it and
        // to delete it.
        let mut holders: BTreeMap<i64, (bool, bool)> = BTreeMap::new();
        for old in rows(connection, table, kind, &[object]).await? {
            holders.insert(old.holder, (old.can_change, old.can_delete));
        }
        if let Some(view) = view {
            holders.retain(|holder, _| view.contains(holder));
            for holder in view {
                holders.entry(*holder).or_default();
            }
        }
        if let Some(change) = change {
            for (may_change, _) in holders.values_mut() {
                *may_change = false;
            }
            for holder in change {
                holders.entry(*holder).or_default().0 = true;
            }
        }
        let delete = Query::delete()
            .from_table(Alias::new(table.name))
            .and_where(Expr::col(Alias::new("object_kind")).eq(kind))
            .and_where(Expr::col(Alias::new("object_id")).eq(object))
            .take();
        connection.execute(&delete).await?;
        for (holder, (may_change, may_delete)) in holders {
            let insert = Query::insert()
                .into_table(Alias::new(table.name))
                .columns(
                    [
                        "object_kind",
                        "object_id",
                        table.holder,
                        "can_view",
                        "can_change",
                        "can_delete",
                    ]
                    .map(Alias::new),
                )
                .values_panic([
                    kind.into(),
                    object.into(),
                    holder.into(),
                    true.into(),
                    may_change.into(),
                    may_delete.into(),
                ])
                .take();
            connection.execute(&insert).await?;
        }
    }
    Ok(())
}

/// Removes everything that is left of the rights of a deleted object.
pub(crate) async fn remove(
    connection: &mut Connection,
    kind: &'static str,
    object: i64,
) -> Result<(), Error> {
    for table in [USERS, GROUPS] {
        let delete = Query::delete()
            .from_table(Alias::new(table.name))
            .and_where(Expr::col(Alias::new("object_kind")).eq(kind))
            .and_where(Expr::col(Alias::new("object_id")).eq(object))
            .take();
        connection.execute(&delete).await?;
    }
    Ok(())
}

/// Takes all objects of a user away before the deletion of the user. They stay
/// and have no owner.
pub(crate) async fn disown(connection: &mut Connection, user: i64) -> Result<(), Error> {
    let mut clashes = Vec::new();
    for kind in Kind::WITH_OWNER {
        let place = kind.place();
        if place.unique_names {
            let (mine, open) = (Alias::new("mine"), Alias::new("open"));
            let name = Alias::new("name");
            let clash = Query::select()
                .column((mine.clone(), name.clone()))
                .from_as(Alias::new(place.table), mine.clone())
                .join_as(
                    JoinType::InnerJoin,
                    Alias::new(place.table),
                    open.clone(),
                    Expr::col((open.clone(), name.clone())).equals((mine.clone(), name.clone())),
                )
                .and_where(Expr::col((mine, Alias::new("owner_id"))).eq(user))
                .and_where(Expr::col((open.clone(), Alias::new("owner_id"))).is_null())
                .order_by((open, Alias::new("id")), Order::Asc)
                .take();
            let names: Vec<(String,)> = connection.fetch_all(&clash).await?;
            let names = names.into_iter();
            clashes.extend(names.map(|(name,)| format!("{} \"{name}\"", kind.in_words())));
        }
    }
    if !clashes.is_empty() {
        let message = format!(
            "The objects of this user stay, without an owner. But there are already others \
             without an owner that have the same names: {}. Rename one of each two first.",
            clashes.join(", ")
        );
        return Err(Problems::one("error", message).into());
    }
    for kind in Kind::WITH_OWNER {
        let place = kind.place();
        let update = Query::update()
            .table(Alias::new(place.table))
            .value(Alias::new("owner_id"), Option::<i64>::None)
            .and_where(Expr::col(Alias::new("owner_id")).eq(user))
            .take();
        connection.execute(&update).await?;
    }
    Ok(())
}
