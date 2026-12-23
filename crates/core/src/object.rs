//! What all kinds of objects have in common: lists, single objects, new ones,
//! changes and deletions. `Object` describes one kind, and the functions of
//! `Archive` in this file apply the rules to it.

use std::marker::PhantomData;

use depaper_database::sea_query::{
    Alias, Condition, Expr, ExprTrait, LikeExpr, LockType, Order as Direction, Query,
    SelectStatement,
};
use depaper_database::{Connection, FromRow, Record, System, folded};

use crate::access::not_allowed;
use crate::sharing::{self, Sharing, SharingInput};
use crate::{Access, Action, Actor, Archive, Error, Kind, Problems, Right};

/// The longest text of a filter that can match a name.
const LONGEST_FILTER: usize = 1000;

/// How often a change runs again after a conflict with another one.
const REPETITIONS: usize = 5;

/// One kind of objects. `docs/api-resources.md` explains how to add one.
pub trait Object: Record + Sync + 'static {
    /// It names the table, the global permissions and the grants.
    const KIND: Kind;

    /// The field and the message when a name or another unique value is taken.
    const TAKEN: (&'static str, &'static str);

    /// What an actor can set. A field with `None` keeps its value, and in a new
    /// object it gets the default.
    type Input: Clone + Send + Sync;

    /// The columns of `Self`. The reader matters for computed ones: a count of
    /// documents contains only documents that the reader can see.
    fn columns(reader: &Actor) -> Vec<Column>;

    fn id(&self) -> i64;

    /// Applies the input to the old object, or makes a new one. The result has
    /// all rules for the values of one object behind it.
    fn changed(old: Option<&Self>, input: Self::Input) -> Result<Self, Problems>;

    /// What the row in the table contains, without the ID and the owner.
    fn values(&self) -> Vec<(&'static str, Expr)>;

    /// Fills in what is in other tables, for all objects of a page at once. The
    /// reader matters for other objects inside of this one.
    fn complete(
        connection: &mut Connection,
        reader: &Actor,
        objects: &mut [Self],
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (connection, reader, objects);
        async { Ok(()) }
    }

    /// Slow work on the input before the transaction of a change begins, for
    /// example the hash of a password.
    fn prepare(
        archive: &Archive,
        old: Option<&Self>,
        input: &mut Self::Input,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (archive, old, input);
        async { Ok(()) }
    }

    /// Rules of this kind for who may do what, beyond the common ones. A new
    /// object has no old state, and a deletion no new one.
    fn check(
        connection: &mut Connection,
        actor: &Actor,
        old: Option<&Self>,
        new: Option<&Self>,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (connection, actor, old, new);
        async { Ok(()) }
    }

    /// Writes what is in other tables, in the transaction of the change.
    fn save_parts(
        &self,
        connection: &mut Connection,
        id: i64,
        old: Option<&Self>,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (connection, id, old);
        async { Ok(()) }
    }

    /// Prepares the deletion, where a foreign key does not do it.
    fn before_deletion(
        &self,
        connection: &mut Connection,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = connection;
        async { Ok(()) }
    }
}

/// A value that a query reads, with the name of the field in `Object`.
pub struct Column {
    name: &'static str,
    value: Expr,
}

impl Column {
    /// A column of the table with the name of the field.
    pub(crate) fn stored(kind: Kind, name: &'static str) -> Self {
        Self::computed(name, kind.column(name))
    }

    pub(crate) fn computed(name: &'static str, value: Expr) -> Self {
        Self { name, value }
    }
}

/// An object with the rights for it. Objects of a kind without an owner have no
/// `sharing`.
#[derive(Clone, Debug)]
pub struct Found<T> {
    pub object: T,
    pub sharing: Option<Sharing>,
}

/// The result of a creation or a change.
#[derive(Clone, Debug)]
pub enum Written<T> {
    Shown(Found<T>),
    /// The ID, for an actor without the permission to view these objects.
    Hidden(i64),
}

impl<T> Written<T> {
    pub fn shown(self) -> Option<Found<T>> {
        match self {
            Self::Shown(found) => Some(found),
            Self::Hidden(_) => None,
        }
    }
}

/// A condition for a list. Only this crate can make one. A list adds it to the
/// rule for what the actor sees, so a filter never shows more.
pub struct Filter<T>(Rule, PhantomData<fn() -> T>);

/// A filter about related objects needs the actor: it must not tell anything
/// about objects that the actor cannot see.
type Rule = Box<dyn Fn(&Actor, System) -> Condition + Send + Sync>;

impl<T: Object> Filter<T> {
    pub(crate) fn new(rule: impl Fn(&Actor, System) -> Condition + Send + Sync + 'static) -> Self {
        Self(Box::new(rule), PhantomData)
    }

    pub fn ids(ids: Vec<i64>) -> Self {
        Self::new(move |_, system| {
            Condition::all().add(system.id_in_set(T::KIND.column("id"), &ids))
        })
    }

    /// `column` must have the folded text, see `depaper_database::folded`.
    pub(crate) fn text(column: &'static str, text: TextMatch) -> Self {
        Self::new(move |_, _| Condition::all().add(text.condition(T::KIND.column(column))))
    }
}

/// How a filter compares a text. Upper and lower case are the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextMatch {
    Is(String),
    StartsWith(String),
    EndsWith(String),
    Contains(String),
}

impl TextMatch {
    pub(crate) fn condition(&self, column: Expr) -> Expr {
        let (Self::Is(text) | Self::StartsWith(text) | Self::EndsWith(text) | Self::Contains(text)) =
            self;
        // PostgreSQL cannot store the character 0, and refuses it in a query.
        // SQLite refuses very long patterns.
        if text.contains('\0') || text.chars().count() > LONGEST_FILTER {
            return Expr::val(1).eq(0);
        }
        let text = folded(text);
        if let Self::Is(_) = self {
            return column.eq(text);
        }
        let mut pattern = String::with_capacity(text.len() + 2);
        for character in text.chars() {
            if matches!(character, '%' | '_' | '!') {
                pattern.push('!');
            }
            pattern.push(character);
        }
        let pattern = match self {
            Self::StartsWith(_) => format!("{pattern}%"),
            Self::EndsWith(_) => format!("%{pattern}"),
            _ => format!("%{pattern}%"),
        };
        column.like(LikeExpr::new(pattern).escape('!'))
    }
}

/// What a list is sorted by. Objects with the same value follow their ID.
pub struct Order<T> {
    column: &'static str,
    is_descending: bool,
    kind: PhantomData<fn() -> T>,
}

impl<T> Clone for Order<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Order<T> {}

impl<T: Object> Order<T> {
    /// A column of the table, or a name from `Object::columns`.
    pub(crate) const fn by(column: &'static str) -> Self {
        Self {
            column,
            is_descending: false,
            kind: PhantomData,
        }
    }

    #[must_use]
    pub const fn descending(mut self) -> Self {
        self.is_descending = true;
        self
    }
}

/// Which part of a list an actor wants.
pub struct Selection<T> {
    pub filters: Vec<Filter<T>>,
    pub order: Vec<Order<T>>,
    pub page: Page,
    /// Objects on one page, at least 1.
    pub page_size: u64,
    /// Whether the result has the IDs of all pages.
    pub with_all_ids: bool,
    /// Whether the result has the grants of each object.
    pub with_grants: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Pages begin with 1.
    Number(u64),
    Last,
}

/// One page of a list.
pub struct List<T> {
    /// The number of objects on all pages.
    pub count: u64,
    pub page: u64,
    pub last_page: u64,
    pub all_ids: Option<Vec<i64>>,
    pub objects: Vec<Found<T>>,
}

#[derive(FromRow)]
struct Row<T: Record> {
    #[sqlx(flatten)]
    object: T,
    sharing_owner: Option<i64>,
    sharing_may_change: bool,
}

impl Archive {
    /// The objects that the actor can see. A page that does not exist is an
    /// error, except the first one of an empty list.
    pub async fn list<T: Object>(
        &self,
        actor: &Actor,
        selection: Selection<T>,
    ) -> Result<List<T>, Error> {
        actor.require(Right::To(Action::View, T::KIND))?;
        let mut connection = self.database().connection().await?;
        let mut all = visible::<T>(actor);
        for filter in &selection.filters {
            all.cond_where((filter.0)(actor, connection.system()));
        }
        let count = Query::select()
            .expr_as(Expr::col(Alias::new("id")).count(), Alias::new("count"))
            .from_subquery(
                all.clone().expr(T::KIND.column("id")).take(),
                Alias::new("found"),
            )
            .take();
        let (count,): (i64,) = connection.fetch_one(&count).await?;
        let count = count.unsigned_abs();
        let last_page = Ord::max(count.div_ceil(selection.page_size), 1);
        let page = match selection.page {
            Page::Last => last_page,
            Page::Number(page) if (1..=last_page).contains(&page) => page,
            Page::Number(_) => return Err(Error::NotFound),
        };

        let columns = T::columns(actor);
        let mut sorted: Vec<&str> = Vec::new();
        for order in &selection.order {
            // The first one decides. Each one more costs time for nothing.
            if sorted.contains(&order.column) {
                continue;
            }
            sorted.push(order.column);
            let computed = columns.iter().find(|column| column.name == order.column);
            let value = match computed {
                Some(column) => column.value.clone(),
                None => T::KIND.column(order.column),
            };
            let direction = match order.is_descending {
                true => Direction::Desc,
                false => Direction::Asc,
            };
            all.order_by_expr(value, direction);
        }
        all.order_by_expr(T::KIND.column("id"), Direction::Asc);

        let all_ids = match selection.with_all_ids {
            true => {
                let ids = all.clone().expr(T::KIND.column("id")).take();
                let ids: Vec<(i64,)> = connection.fetch_all(&ids).await?;
                Some(ids.into_iter().map(|(id,)| id).collect())
            }
            false => None,
        };
        let mut rows = all;
        rows.limit(selection.page_size)
            .offset((page - 1) * selection.page_size);
        let objects = read(&mut connection, actor, rows, columns, selection.with_grants).await?;
        Ok(List {
            count,
            page,
            last_page,
            all_ids,
            objects,
        })
    }

    pub async fn get<T: Object>(
        &self,
        actor: &Actor,
        id: i64,
        with_grants: bool,
    ) -> Result<Found<T>, Error> {
        actor.require(Right::To(Action::View, T::KIND))?;
        let mut connection = self.database().connection().await?;
        one(&mut connection, actor, id, visible::<T>(actor), with_grants).await
    }

    pub async fn create<T: Object>(
        &self,
        actor: &Actor,
        mut input: T::Input,
        sharing: SharingInput,
    ) -> Result<Written<T>, Error> {
        actor.require(Right::To(Action::Add, T::KIND))?;
        T::prepare(self, None, &mut input).await?;
        repeated(|| self.try_to_create(actor, input.clone(), &sharing)).await
    }

    async fn try_to_create<T: Object>(
        &self,
        actor: &Actor,
        input: T::Input,
        sharing: &SharingInput,
    ) -> Result<Written<T>, Error> {
        let mut transaction = self.database().begin().await?;
        let new = checked::<T>(&mut transaction, None, input, sharing).await?;
        T::check(&mut transaction, actor, None, Some(&new)).await?;
        let mut values = new.values();
        if T::KIND.has_owner() {
            let owner = sharing.owner.unwrap_or(actor.user_id());
            values.push(("owner_id", owner.into()));
        }
        let (columns, values): (Vec<_>, Vec<_>) = values.into_iter().unzip();
        let insert = Query::insert()
            .into_table(Alias::new(T::KIND.place().table))
            .columns(columns.into_iter().map(Alias::new))
            .values_panic(values)
            .take();
        let id = transaction.insert(&insert).await.map_err(taken::<T>)?;
        new.save_parts(&mut transaction, id, None).await?;
        if let (Some(kind), Some(grants)) = (T::KIND.place().grants(), &sharing.grants) {
            sharing::write(&mut transaction, kind, id, grants).await?;
        }
        let written = written(&mut transaction, actor, id, false).await?;
        transaction.commit().await?;
        Ok(written)
    }

    /// Finds an object that the actor wants to change, and checks that this is
    /// allowed. So a caller can answer that before it looks at the input.
    pub async fn open<'a, T: Object>(
        &'a self,
        actor: &'a Actor,
        id: i64,
    ) -> Result<Opened<'a, T>, Error> {
        let mut connection = self.database().connection().await?;
        let old = to_change::<T>(&mut connection, actor, id).await?;
        Ok(Opened {
            archive: self,
            actor,
            old,
        })
    }

    pub async fn delete<T: Object>(&self, actor: &Actor, id: i64) -> Result<(), Error> {
        actor.require(Right::To(Action::Delete, T::KIND))?;
        repeated(|| self.try_to_delete::<T>(actor, id)).await
    }

    async fn try_to_delete<T: Object>(&self, actor: &Actor, id: i64) -> Result<(), Error> {
        let mut transaction = self.database().begin().await?;
        lock::<T>(&mut transaction, id).await?;
        let found: Found<T> = one(&mut transaction, actor, id, visible::<T>(actor), false).await?;
        let mut deletable = existing::<T>();
        deletable.cond_where(actor.condition(Access::Delete, T::KIND));
        require_one::<T>(&mut transaction, deletable, id).await?;
        T::check(&mut transaction, actor, Some(&found.object), None).await?;
        found.object.before_deletion(&mut transaction).await?;
        let place = T::KIND.place();
        if let Some(kind) = place.grants() {
            sharing::remove(&mut transaction, kind, id).await?;
        }
        let delete = Query::delete()
            .from_table(Alias::new(place.table))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        transaction.execute(&delete).await?;
        Ok(transaction.commit().await?)
    }
}

/// An object that the actor may change.
pub struct Opened<'a, T> {
    archive: &'a Archive,
    actor: &'a Actor,
    old: Found<T>,
}

impl<T: Object> Opened<'_, T> {
    pub fn current(&self) -> &Found<T> {
        &self.old
    }

    /// Writes the change. The object can be different from `current` now, so
    /// all checks happen again.
    pub async fn save(
        self,
        mut input: T::Input,
        sharing: SharingInput,
        with_grants: bool,
    ) -> Result<Written<T>, Error> {
        T::prepare(self.archive, Some(&self.old.object), &mut input).await?;
        repeated(|| self.try_to_save(input.clone(), &sharing, with_grants)).await
    }

    async fn try_to_save(
        &self,
        input: T::Input,
        sharing: &SharingInput,
        with_grants: bool,
    ) -> Result<Written<T>, Error> {
        let (actor, id) = (self.actor, self.old.object.id());
        let mut transaction = self.archive.database().begin().await?;
        lock::<T>(&mut transaction, id).await?;
        let old = to_change::<T>(&mut transaction, actor, id).await?;
        let new = checked::<T>(&mut transaction, Some(&old.object), input, sharing).await?;

        let mut values = new.values();
        if let Some(old) = &old.sharing {
            let owner = sharing.owner.filter(|owner| *owner != old.owner);
            if owner.is_some() || sharing.grants.is_some() {
                let mut own = existing::<T>();
                own.cond_where(actor.condition(Access::Share, T::KIND));
                require_one::<T>(&mut transaction, own, id).await?;
            }
            if let Some(owner) = owner {
                values.push(("owner_id", owner.into()));
            }
        }
        T::check(&mut transaction, actor, Some(&old.object), Some(&new)).await?;
        let update = Query::update()
            .table(Alias::new(T::KIND.place().table))
            .values(
                values
                    .into_iter()
                    .map(|(name, value)| (Alias::new(name), value)),
            )
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        transaction.execute(&update).await.map_err(taken::<T>)?;
        new.save_parts(&mut transaction, id, Some(&old.object))
            .await?;
        if let (Some(kind), Some(grants)) = (T::KIND.place().grants(), &sharing.grants) {
            sharing::write(&mut transaction, kind, id, grants).await?;
        }
        let written = written(&mut transaction, actor, id, with_grants).await?;
        transaction.commit().await?;
        Ok(written)
    }
}

/// Does a change again when another one at the same time stopped it. The second
/// time, the change sees the result of the other one.
async fn repeated<T, F>(change: impl Fn() -> F) -> Result<T, Error>
where
    F: Future<Output = Result<T, Error>>,
{
    for _ in 0..REPETITIONS {
        match change().await {
            Err(Error::Database(error)) if error.is_conflict() => {
                tracing::debug!(%error, "a change runs again after a conflict with another one");
            }
            result => return result,
        }
    }
    change().await
}

/// The rows that exist, without any columns yet.
fn existing<T: Object>() -> SelectStatement {
    const {
        let has_rule = T::KIND.has_rule();
        assert!(has_rule, "write the rule of this kind in access.rs first");
    }
    Query::select()
        .from(Alias::new(T::KIND.place().table))
        .cond_where(T::KIND.exists())
        .take()
}

/// The rows that the actor can see.
fn visible<T: Object>(actor: &Actor) -> SelectStatement {
    existing::<T>()
        .cond_where(actor.condition(Access::See, T::KIND))
        .take()
}

async fn read<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    mut rows: SelectStatement,
    columns: Vec<Column>,
    with_grants: bool,
) -> Result<Vec<Found<T>>, Error> {
    for Column { name, value } in columns {
        rows.expr_as(value, Alias::new(name));
    }
    let grants = T::KIND.place().grants();
    let owner = match grants {
        Some(_) => T::KIND.column("owner_id"),
        None => Expr::val(Option::<i64>::None),
    };
    let may_change = Expr::case(actor.condition(Access::Change, T::KIND), true).finally(false);
    rows.expr_as(owner, Alias::new("sharing_owner"))
        .expr_as(may_change, Alias::new("sharing_may_change"));
    let rows: Vec<Row<T>> = connection.fetch_all(&rows).await?;
    let (mut objects, sharing): (Vec<T>, Vec<_>) = rows
        .into_iter()
        .map(|row| (row.object, (row.sharing_owner, row.sharing_may_change)))
        .unzip();
    T::complete(connection, actor, &mut objects).await?;
    let Some(kind) = grants else {
        let found = objects.into_iter().map(|object| Found {
            object,
            sharing: None,
        });
        return Ok(found.collect());
    };
    let mut grants = match with_grants {
        true => {
            let ids: Vec<_> = objects.iter().map(T::id).collect();
            sharing::read(connection, kind, &ids).await?
        }
        false => Default::default(),
    };
    let found = objects.into_iter().zip(sharing).map(|(object, rights)| {
        let (owner, may_change) = rights;
        Found {
            sharing: Some(Sharing {
                owner,
                may_change,
                grants: grants.remove(&object.id()),
            }),
            object,
        }
    });
    Ok(found.collect())
}

/// One object of the rows, or the error for a missing one.
async fn one<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    id: i64,
    mut rows: SelectStatement,
    with_grants: bool,
) -> Result<Found<T>, Error> {
    rows.and_where(T::KIND.column("id").eq(id));
    let found = read(connection, actor, rows, T::columns(actor), with_grants).await?;
    found.into_iter().next().ok_or(Error::NotFound)
}

/// The object after a creation or a change. An actor who gave it to somebody
/// else sees it for the last time here.
async fn written<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    id: i64,
    with_grants: bool,
) -> Result<Written<T>, Error> {
    if !actor.may(Right::To(Action::View, T::KIND)) {
        return Ok(Written::Hidden(id));
    }
    let found = one(connection, actor, id, existing::<T>(), with_grants).await?;
    Ok(Written::Shown(found))
}

async fn to_change<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    id: i64,
) -> Result<Found<T>, Error> {
    actor.require(Right::To(Action::Change, T::KIND))?;
    let found: Found<T> = one(connection, actor, id, visible::<T>(actor), false).await?;
    match &found.sharing {
        Some(sharing) if !sharing.may_change => Err(not_allowed()),
        _ => Ok(found),
    }
}

/// Makes two changes of one object wait for each other. SQLite has one writer
/// at a time already.
async fn lock<T: Object>(connection: &mut Connection, id: i64) -> Result<(), Error> {
    let lock = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(T::KIND.place().table))
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .lock(LockType::Update)
        .take();
    connection.fetch_optional::<(i64,)>(&lock).await?;
    Ok(())
}

async fn require_one<T: Object>(
    connection: &mut Connection,
    mut rows: SelectStatement,
    id: i64,
) -> Result<(), Error> {
    rows.expr(T::KIND.column("id"))
        .and_where(T::KIND.column("id").eq(id));
    match connection.fetch_optional::<(i64,)>(&rows).await? {
        Some(_) => Ok(()),
        None => Err(not_allowed()),
    }
}

/// All problems of an input at once.
async fn checked<T: Object>(
    connection: &mut Connection,
    old: Option<&T>,
    input: T::Input,
    sharing: &SharingInput,
) -> Result<T, Error> {
    let mut problems = match T::KIND.has_owner() {
        true => sharing::check(connection, sharing).await?,
        false => Problems::default(),
    };
    match T::changed(old, input) {
        Ok(new) => Ok(problems.into_result(new)?),
        Err(others) => {
            problems.extend(others);
            Err(problems.into())
        }
    }
}

fn taken<T: Object>(error: depaper_database::Error) -> Error {
    match error.is_unique_violation() {
        true => Problems::one(T::TAKEN.0, T::TAKEN.1).into(),
        false => error.into(),
    }
}
