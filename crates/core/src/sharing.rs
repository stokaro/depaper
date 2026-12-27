//! The owner of an object, and the users and groups that it is shared with.

use std::collections::BTreeMap;

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Func, Order, Query};
use depaper_database::{Connection, FromRow};
use depaper_texts::Text;
use serde::{Deserialize, Deserializer, Serialize};

use crate::access::column;
use crate::object::LOCKS_AT_ONCE;
use crate::{Actor, Error, Kind, Problems};

/// What a reader learns about the rights for an object.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sharing {
    pub owner: Option<i64>,
    /// Whether the reader may change the object.
    pub may_change: bool,
    /// Only when the reader asked for them.
    pub grants: Option<Grants>,
    /// Only when the reader asked for it.
    pub access: Option<Allowed>,
}

/// Which parts of `Sharing` a reader wants, besides the ones that are always
/// there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SharingDetails {
    pub grants: bool,
    pub access: bool,
}

impl SharingDetails {
    pub const GRANTS: Self = Self {
        grants: true,
        access: false,
    };
}

/// What a reader may do with an object. Both the rights for the kind and the
/// ones for this object count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowed {
    /// False only for an actor who has just given the object away. The answer
    /// to that change is the last one that shows it.
    pub see: bool,
    pub change: bool,
    /// The deletion itself can still be refused because of an object that the
    /// actor cannot see. This must not tell that there is one.
    pub delete: bool,
    /// Give the object another owner, or share it.
    pub share: bool,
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
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SharingInput {
    /// In a new object, `None` makes the actor the owner.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "present")]
    pub owner: Option<Option<i64>>,
    pub grants: Option<GrantsInput>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GrantsInput {
    pub view: HoldersInput,
    pub change: HoldersInput,
}

/// Reads a field that is there. `null` in it takes the value away, and only a
/// missing field keeps it.
pub(crate) fn present<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<i64>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

/// The complete new list of holders, or `None` to keep the old one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoldersInput {
    pub users: Option<Vec<i64>>,
    pub groups: Option<Vec<i64>>,
}

/// What a change of many objects does with the owner and the grants that they
/// have already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharingWay {
    /// The new ones take their place. What the input leaves out stays.
    #[default]
    Replace,
    /// The new grants come to the old ones, and the owner is only for objects
    /// without one.
    Add,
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

/// Whether anybody besides the owner can see the object of a row.
pub(crate) fn is_shared(kind: Kind) -> Expr {
    let place = kind.place();
    let mut shared = Expr::val(1).eq(0);
    for table in [USERS, GROUPS] {
        let of_table = |name| Expr::col((Alias::new(table.name), Alias::new(name)));
        let grants = Query::select()
            .expr(Expr::val(1))
            .from(Alias::new(table.name))
            .and_where(of_table("object_kind").eq(place.grants().unwrap_or_default()))
            .and_where(of_table("object_id").equals((Alias::new(place.table), Alias::new("id"))))
            .and_where(of_table("can_view").eq(true))
            .take();
        shared = shared.or(Expr::exists(grants));
    }
    shared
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
        .columns(["object_id", "can_change"].map(Alias::new))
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

    /// Gives a holder the grant for each of these objects that has none for it.
    async fn add(
        self,
        connection: &mut Connection,
        kind: Kind,
        objects: &[i64],
        holder: i64,
        may_change: bool,
    ) -> Result<(), Error> {
        let place = kind.place();
        let name = place.grants().unwrap_or_default();
        let of_table = |name| column(self.name, name);
        let has_one = Query::select()
            .expr(Expr::val(1))
            .from(Alias::new(self.name))
            .and_where(of_table("object_kind").eq(name))
            .and_where(of_table("object_id").equals((Alias::new(place.table), Alias::new("id"))))
            .and_where(of_table(self.holder).eq(holder))
            .take();
        let rows = Query::select()
            .expr(Expr::val(name))
            .expr(kind.column("id"))
            .exprs([holder.into(), true.into(), may_change.into(), false.into()] as [Expr; 4])
            .from(Alias::new(place.table))
            .and_where(kind.column("id").is_in(objects.iter().copied()))
            .and_where(Expr::exists(has_one).not())
            .take();
        let columns = [
            "object_kind",
            "object_id",
            self.holder,
            "can_view",
            "can_change",
            "can_delete",
        ];
        let insert = Query::insert()
            .into_table(Alias::new(self.name))
            .columns(columns.map(Alias::new))
            .select_from(rows)
            .expect("the query has all columns")
            .take();
        connection.execute(&insert).await?;
        Ok(())
    }

    fn input(self, of: &HoldersInput) -> Option<&Vec<i64>> {
        match self.holder {
            "user_id" => of.users.as_ref(),
            _ => of.groups.as_ref(),
        }
    }
}

/// Finds the users and groups in the input that do not exist, and IDs that
/// occur twice. The names are the ones of the owner and of the grants in the
/// request.
pub(crate) async fn check(
    connection: &mut Connection,
    input: &SharingInput,
    [of_owner, field]: [&'static str; 2],
) -> Result<Problems, Error> {
    // Everybody can share with accounts that they cannot see. The interface
    // shows such an account by its ID.
    let system = Actor::system();
    let owner = input.owner.flatten();
    let mut problems = system
        .check_references(connection, of_owner, Kind::User, &[], owner.as_slice())
        .await?;
    let Some(grants) = &input.grants else {
        return Ok(problems);
    };
    for table in [USERS, GROUPS] {
        for holders in [&grants.view, &grants.change] {
            let Some(ids) = table.input(holders) else {
                continue;
            };
            let mut different = ids.clone();
            different.sort_unstable();
            different.dedup();
            if different.len() < ids.len() {
                let kind = table.accounts.code();
                problems.add(field, Text::RepeatedId { kind });
            }
            let missing =
                system.check_references(connection, field, table.accounts, &[], &different);
            problems.extend(missing.await?);
        }
    }
    Ok(problems)
}

/// Replaces the parts of the grants of one object that the input contains.
pub(crate) async fn write(
    connection: &mut Connection,
    kind: Kind,
    object: i64,
    input: &GrantsInput,
) -> Result<(), Error> {
    write_all(connection, kind, &[object], input, SharingWay::Replace).await
}

/// The same for many objects. The caller has locked them.
pub(crate) async fn write_all(
    connection: &mut Connection,
    kind: Kind,
    objects: &[i64],
    input: &GrantsInput,
    way: SharingWay,
) -> Result<(), Error> {
    let Some(name) = kind.place().grants() else {
        return Ok(());
    };
    for table in [USERS, GROUPS] {
        let (view, change) = (table.input(&input.view), table.input(&input.change));
        if view.is_none() && change.is_none() {
            continue;
        }
        let none = Vec::new();
        let (seers, changers) = (view.unwrap_or(&none), change.unwrap_or(&none));
        for objects in objects.chunks(LOCKS_AT_ONCE) {
            let of_objects = |name: &str| {
                Condition::all()
                    .add(Expr::col(Alias::new("object_kind")).eq(name))
                    .add(Expr::col(Alias::new("object_id")).is_in(objects.iter().copied()))
            };
            let holder = || Expr::col(Alias::new(table.holder));
            let can = |name| Expr::col(Alias::new(name));
            // Nobody can use a right without the right to see. It must not come
            // back to life with the new one.
            let mut gone = Condition::any().add(can("can_view").eq(false));
            if way == SharingWay::Replace && view.is_some() {
                gone = gone.add(holder().is_not_in(seers.iter().copied()));
            }
            let delete = Query::delete()
                .from_table(Alias::new(table.name))
                .cond_where(of_objects(name))
                .cond_where(gone)
                .take();
            connection.execute(&delete).await?;
            if way == SharingWay::Replace && change.is_some() {
                let update = Query::update()
                    .table(Alias::new(table.name))
                    .value(Alias::new("can_change"), false)
                    .cond_where(of_objects(name))
                    .and_where(can("can_change").eq(true))
                    .and_where(holder().is_not_in(changers.iter().copied()))
                    .take();
                connection.execute(&update).await?;
            }
            if !changers.is_empty() {
                let update = Query::update()
                    .table(Alias::new(table.name))
                    .value(Alias::new("can_change"), true)
                    .cond_where(of_objects(name))
                    .and_where(can("can_change").eq(false))
                    .and_where(holder().is_in(changers.iter().copied()))
                    .take();
                connection.execute(&update).await?;
            }
            // Whoever may change an object can see it.
            let mut holders = [seers.as_slice(), changers].concat();
            holders.sort_unstable();
            holders.dedup();
            for holder in holders {
                let may_change = changers.contains(&holder);
                table
                    .add(connection, kind, objects, holder, may_change)
                    .await?;
            }
        }
    }
    Ok(())
}

/// Gives a new object the grants of another one. A user or a group that is gone
/// is left out.
pub(crate) async fn copy(
    connection: &mut Connection,
    kind: Kind,
    object: i64,
    grants: &Grants,
) -> Result<(), Error> {
    let mut grants = grants.clone();
    keep_known(connection, &mut grants).await?;
    write(connection, kind, object, &replaced_by(&grants)).await
}

/// The input that gives an object exactly these grants.
pub(crate) fn replaced_by(grants: &Grants) -> GrantsInput {
    let input = |holders: &Holders| HoldersInput {
        users: Some(holders.users.clone()),
        groups: Some(holders.groups.clone()),
    };
    GrantsInput {
        view: input(&grants.view),
        change: input(&grants.change),
    }
}

/// An action of a workflow can name a user or a group that is gone. Nobody can delete a user
/// who owns something, so this happens only in a short moment, or in a database with a
/// mistake. The object stays with the owner from `before` then. Without an owner, everybody
/// could see it.
pub(crate) async fn keep_existing(
    connection: &mut Connection,
    owner: &mut Option<i64>,
    before: Option<i64>,
    grants: &mut Grants,
) -> Result<(), Error> {
    if let Some(user) = *owner
        && !is_user(connection, user).await?
    {
        tracing::warn!("a workflow gives a document to the user {user}, who is gone");
        *owner = before;
    }
    keep_known(connection, grants).await
}

pub(crate) async fn is_user(connection: &mut Connection, id: i64) -> Result<bool, Error> {
    let user = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(Kind::User.place().table))
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .take();
    let user: Option<(i64,)> = connection.fetch_optional(&user).await?;
    Ok(user.is_some())
}

/// Leaves out the users and groups that are gone.
async fn keep_known(connection: &mut Connection, grants: &mut Grants) -> Result<(), Error> {
    for table in [USERS, GROUPS] {
        let view = table.holders(&mut grants.view);
        let change = table.holders(&mut grants.change);
        let holders = [view.as_slice(), change].concat();
        if holders.is_empty() {
            continue;
        }
        let id = || table.accounts.column("id");
        let rows = Query::select()
            .expr(id())
            .from(Alias::new(table.accounts.place().table))
            .and_where(connection.system().id_in_set(id(), &holders))
            .cond_where(table.accounts.exists())
            .take();
        let known: Vec<(i64,)> = connection.fetch_all(&rows).await?;
        for holders in [view, change] {
            holders.retain(|holder| known.contains(&(*holder,)));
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
    remove_all(connection, kind, &[object]).await
}

/// The same for several objects of one kind.
pub(crate) async fn remove_all(
    connection: &mut Connection,
    kind: &'static str,
    objects: &[i64],
) -> Result<(), Error> {
    for table in [USERS, GROUPS] {
        for objects in objects.chunks(LOCKS_AT_ONCE) {
            let delete = Query::delete()
                .from_table(Alias::new(table.name))
                .and_where(Expr::col(Alias::new("object_kind")).eq(kind))
                .and_where(Expr::col(Alias::new("object_id")).is_in(objects.iter().copied()))
                .take();
            connection.execute(&delete).await?;
        }
    }
    Ok(())
}

/// Refuses to delete a user who has objects. Without an owner, everybody with
/// the global permission could see them. What the server recorded for this user
/// gets another owner for the same reason.
pub(crate) async fn before_deletion_of_user(
    connection: &mut Connection,
    user: i64,
) -> Result<(), Error> {
    let of_user = || Expr::col(Alias::new("owner_id")).eq(user);
    let superuser = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_users"))
        .and_where(Expr::col(Alias::new("is_superuser")).eq(true))
        .and_where(Expr::col(Alias::new("is_active")).eq(true))
        .and_where(Expr::col(Alias::new("id")).ne(user))
        .order_by(Alias::new("id"), Order::Asc)
        .limit(1)
        .take();
    let superuser: Option<(i64,)> = connection.fetch_optional(&superuser).await?;

    let mut objects = Vec::new();
    // Without a superuser, nobody can get the tasks.
    let tasks = superuser.is_none().then_some(Kind::Task);
    // Nobody else can have a share link. It stops without its creator, and shows
    // nothing to other users.
    let kinds = Kind::with_owner().filter(|kind| !kind.needs_creator());
    for kind in kinds.chain(tasks) {
        let count = Query::select()
            .expr(Expr::col(Alias::new("id")).count())
            .from(Alias::new(kind.place().table))
            .and_where(of_user())
            .take();
        let (count,): (i64,) = connection.fetch_one(&count).await?;
        if count > 0 {
            let kind = kind.code();
            objects.push(Text::OwnedObjects { kind, count });
        }
    }
    if !objects.is_empty() {
        return Err(Problems::one("error", Text::UserHasObjects { objects }).into());
    }

    // Without the user, the action would give the next documents to nobody. Whoever turns a
    // workflow on again does not see that either.
    let workflows = Query::select()
        .expr(Func::count_distinct(Expr::col(Alias::new("action_id"))))
        .from(Alias::new("depaper_workflow_action_objects"))
        .and_where(Expr::col(Alias::new("role")).eq("assign_owner"))
        .and_where(Expr::col(Alias::new("object_id")).eq(user))
        .take();
    let (count,): (i64,) = connection.fetch_one(&workflows).await?;
    if count > 0 {
        return Err(Problems::one("error", Text::UserGetsDocuments { count }).into());
    }

    if let Some((superuser,)) = superuser {
        let tasks = Query::update()
            .table(Alias::new(Kind::Task.place().table))
            .value(Alias::new("owner_id"), superuser)
            .and_where(of_user())
            .take();
        connection.execute(&tasks).await?;
    }
    // The record of a mail belongs to the owner of its rule.
    let mail = Kind::ProcessedMail;
    let of_rule = Query::select()
        .expr(Kind::MailRule.column("owner_id"))
        .from(Alias::new(Kind::MailRule.place().table))
        .and_where(Kind::MailRule.column("id").eq(mail.column("rule_id")))
        .take();
    let mails = Query::update()
        .table(Alias::new(mail.place().table))
        .value(Alias::new("owner_id"), of_rule)
        .and_where(of_user())
        .take();
    connection.execute(&mails).await?;
    Ok(())
}
