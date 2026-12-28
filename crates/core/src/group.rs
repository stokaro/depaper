use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, FromRow, folded, sort_key};
use depaper_texts::Text;

use crate::object::Change;
use crate::preferences::{self, Holder};
use crate::{
    Actor, Column, Editable, Error, Filter, Kind, Object, Order, Problems, Reading, TextMatch,
    right, workflow,
};

/// Users that have the same permissions, or that see the same objects.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Group {
    pub id: i64,
    pub name: String,
    /// The codes of the global permissions.
    #[sqlx(skip)]
    pub permissions: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupInput {
    pub name: Option<String>,
    pub permissions: Option<Vec<String>>,
}

impl Group {
    pub const BY_NAME: Order<Self> = Order::by("name_sort");

    pub fn with_name(name: TextMatch) -> Filter<Self> {
        Filter::text("name_fold", name)
    }
}

impl Object for Group {
    const KIND: Kind = Kind::Group;
    type Details = ();

    fn columns(_: &Actor) -> Vec<Column> {
        ["id", "name"]
            .map(|name| Column::stored(Self::KIND, name))
            .into()
    }

    fn id(&self) -> i64 {
        self.id
    }

    async fn complete(
        connection: &mut Connection,
        _: &Reading<'_, Self>,
        groups: &mut [Self],
    ) -> Result<(), Error> {
        let ids: Vec<_> = groups.iter().map(|group| group.id).collect();
        let codes = codes(connection, "depaper_group_permissions", "group_id", &ids).await?;
        for group in groups {
            group.permissions = codes
                .get(&group.id)
                .map(right::in_order)
                .unwrap_or_default();
        }
        Ok(())
    }
}

impl Editable for Group {
    const TAKEN: (&'static str, Text) = ("name", Text::GroupNameTaken);
    type Input = GroupInput;

    fn changed(old: Option<&Self>, input: GroupInput) -> Result<Self, Problems> {
        let mut problems = Problems::default();
        let name = input.name.or(old.map(|old| old.name.clone()));
        if name.is_none() {
            problems.add("name", Text::FieldRequired);
        }
        check_codes(&mut problems, "permissions", input.permissions.as_deref());
        let group = Self {
            id: old.map_or(0, |old| old.id),
            name: name.unwrap_or_default(),
            permissions: input
                .permissions
                .or(old.map(|old| old.permissions.clone()))
                .unwrap_or_default(),
        };
        problems.into_result(group)
    }

    fn values(&self) -> Vec<(&'static str, Expr)> {
        vec![
            ("name", self.name.as_str().into()),
            ("name_sort", sort_key(&self.name).into()),
            ("name_fold", folded(&self.name).into()),
        ]
    }

    /// Without this rule, a user who may change groups could give all
    /// permissions to a group of their own.
    async fn check(
        _: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> Result<(), Error> {
        let old = old.map_or(&[][..], |group| &group.permissions);
        let new = new.map_or(&[][..], |group| &group.permissions);
        require_added(actor, old, new)
    }

    async fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> Result<(), Error> {
        // A provider assigns groups by name. A rename could give the
        // editor every permission of a group they do not belong to.
        if change.provider_groups
            && !change.actor.is_superuser()
            && old.is_some_and(|group| group.name != self.name)
        {
            return Err(crate::access::not_allowed());
        }
        let table = ("depaper_group_permissions", "group_id");
        replace(change.connection, table, id, "code", &self.permissions).await
    }

    async fn before_deletion(&self, change: &mut Change<'_>) -> Result<(), Error> {
        preferences::forget(change.connection, Holder::Group, self.id).await?;
        workflow::before_deletion(change, Self::KIND, vec![self.id]).await
    }
}

/// Reports codes that the reference does not know.
pub(crate) fn check_codes(problems: &mut Problems, field: &'static str, codes: Option<&[String]>) {
    for code in right::unknown(codes.unwrap_or_default()) {
        let permission = code.to_string();
        problems.add(field, Text::MissingPermission { permission });
    }
}

/// An actor can give only permissions that the actor has.
pub(crate) fn require_added(actor: &Actor, old: &[String], new: &[String]) -> Result<(), Error> {
    match new
        .iter()
        .find(|code| !old.contains(code) && !actor.has_code(code))
    {
        Some(code) => {
            let permission = code.clone();
            Err(Error::Forbidden(Text::PermissionNotOwn { permission }))
        }
        None => Ok(()),
    }
}

/// The codes in a table of permissions, by the ID of the user or group.
pub(crate) async fn codes(
    connection: &mut Connection,
    table: &'static str,
    holder: &'static str,
    ids: &[i64],
) -> Result<BTreeMap<i64, BTreeSet<String>>, Error> {
    let of_holders = connection
        .system()
        .id_in_set(Expr::col(Alias::new(holder)), ids);
    let statement = Query::select()
        .columns([holder, "code"].map(Alias::new))
        .from(Alias::new(table))
        .and_where(of_holders)
        .take();
    let mut codes: BTreeMap<i64, BTreeSet<String>> = BTreeMap::new();
    for (holder, code) in connection.fetch_all::<(i64, String)>(&statement).await? {
        codes.entry(holder).or_default().insert(code);
    }
    Ok(codes)
}

/// Writes the complete list of values that belong to one user or group.
pub(crate) async fn replace<T: Clone + Ord + Into<Expr>>(
    connection: &mut Connection,
    (table, holder): (&'static str, &'static str),
    id: i64,
    column: &'static str,
    values: &[T],
) -> Result<(), Error> {
    let delete = Query::delete()
        .from_table(Alias::new(table))
        .and_where(Expr::col(Alias::new(holder)).eq(id))
        .take();
    connection.execute(&delete).await?;
    let different: BTreeSet<_> = values.iter().cloned().collect();
    if different.is_empty() {
        return Ok(());
    }
    let mut insert = Query::insert()
        .into_table(Alias::new(table))
        .columns([holder, column].map(Alias::new))
        .take();
    for value in different {
        insert.values_panic([id.into(), value.into()]);
    }
    connection.execute(&insert).await?;
    Ok(())
}
