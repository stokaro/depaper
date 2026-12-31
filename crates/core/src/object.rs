//! What all kinds of objects have in common: lists, single objects, new ones,
//! changes and deletions. `Object` and `Editable` describe one kind, and the
//! functions of `Archive` in this file apply the rules to it.

use std::collections::BTreeSet;
use std::marker::PhantomData;
use std::ops::{Bound, RangeBounds};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use depaper_database::sea_query::extension::mysql::{IndexHintScope, MySqlSelectStatementExt};
use depaper_database::sea_query::{
    Alias, CaseStatement, Condition, Expr, ExprTrait, Func, LikeExpr, LockType, NullOrdering,
    Order as Direction, Query, SelectStatement,
};
use depaper_database::{Connection, DatePart, FromRow, Record, System, folded};
use depaper_texts::Text;
use tokio::time::{Instant, sleep};

use crate::access::not_allowed;
use crate::random::random_bytes;
use crate::secret::Seal;
use crate::sharing::{self, Allowed, Sharing, SharingDetails, SharingInput};
use crate::tree::Tree;
use crate::{Access, Action, Actor, Archive, Error, Kind, Problems, Right, reasons, workflow};

/// So many quick filters together are slow.
const MANY_FILTERS: usize = 10;

/// A page with more documents is slow.
pub(crate) const LARGE_PAGE: u64 = 1000;

/// How often a change runs again after another one removed a row that it needs.
const REPETITIONS: usize = 5;

/// How long a change runs again after deadlocks with others. PostgreSQL notices
/// a deadlock only after a second.
const LONGEST_CONFLICT: Duration = Duration::from_secs(30);

/// The change waits for a random part of this time, and then for a part of twice
/// this time, until it reaches the longest one.
const FIRST_PAUSE: Duration = Duration::from_millis(20);
const LONGEST_PAUSE: Duration = Duration::from_secs(1);

/// From 1,000 IDs on, MariaDB makes a table of the list and can ignore the
/// index.
pub(crate) const LOCKS_AT_ONCE: usize = 500;

/// One kind of objects, and how to read them. `docs/api-resources.md` explains
/// how to add one.
pub trait Object: Record + Sync + 'static {
    /// It names the table, the global permissions and the grants.
    const KIND: Kind;

    /// Whether an object can be below another one of the same kind. The column
    /// `parent_id` has the upper one.
    const IS_TREE: bool = false;

    /// Which parts of an object a reader wants. It is `()` for a kind that is
    /// always read as a whole.
    type Details: Clone + Default + Send + Sync;

    /// The columns of `Self`. The reader matters for computed ones: a count of
    /// documents contains only documents that the reader can see.
    fn columns(reader: &Actor) -> Vec<Column>;

    /// More values for `Order`, which are not in `Self`. The reader matters
    /// here too: the order must not tell the name of a hidden object.
    fn order_values(reader: &Actor) -> Vec<Column> {
        let _ = reader;
        Vec::new()
    }

    /// The values for an order by the custom field with this ID, see [`Order::by_field`].
    /// Only documents have such fields. The reader matters: the order must not tell the
    /// names of choices to somebody who cannot see them.
    fn field_values(
        connection: &mut Connection,
        reader: &Actor,
        field: i64,
    ) -> impl Future<Output = Result<FieldValues, Error>> + Send {
        let _ = (connection, reader, field);
        async { Err(Error::NotFound) }
    }

    fn id(&self) -> i64;

    /// Fills in what is in other tables, for all objects of a page at once. The
    /// reader matters for other objects inside of this one.
    fn complete(
        connection: &mut Connection,
        reading: &Reading<'_, Self>,
        objects: &mut [Self],
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (connection, reading, objects);
        async { Ok(()) }
    }
}

/// A kind of objects with the usual ways to create, change and delete them.
pub trait Editable: Object {
    /// The field and the message when a name or another unique value is taken.
    const TAKEN: (&'static str, Text);

    /// The same for the change of an object.
    const TAKEN_BY_CHANGE: (&'static str, Text) = Self::TAKEN;

    /// What an actor can set. A field with `None` keeps its value, and in a new
    /// object it gets the default.
    type Input: Clone + Send + Sync;

    /// Applies the input to the old object, or makes a new one. The result has
    /// all rules for the values of one object behind it.
    fn changed(old: Option<&Self>, input: Self::Input) -> Result<Self, Problems>;

    /// What the row in the table contains, without the ID and the owner.
    fn values(&self) -> Vec<(&'static str, Expr)>;

    /// Slow work on the input before the transaction of a change begins, for
    /// example the hash of a password.
    fn prepare(
        archive: &Archive,
        actor: &Actor,
        old: Option<&Self>,
        input: &mut Self::Input,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (archive, actor, old, input);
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

    /// Locks the documents that the change or the deletion of an object writes
    /// too, before anything locks the object. A change has the old object and
    /// the input. The reason is in [`label::hold_documents`]. A saved view holds
    /// custom fields here, for the same reason.
    ///
    /// [`label::hold_documents`]: crate::label::hold_documents
    fn hold_documents(
        connection: &mut Connection,
        id: i64,
        change: Option<(&Self, &Self::Input)>,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (connection, id, change);
        async { Ok(()) }
    }

    /// Writes what is in other tables, in the transaction of the change.
    fn save_parts(
        &self,
        change: &mut Change<'_>,
        id: i64,
        old: Option<&Self>,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        let _ = (change, id, old);
        async { Ok(()) }
    }

    /// Tells the log about a change of an object, after it is written.
    fn tell(_: &Actor, _old: &Self, _new: &Self) {}

    /// Prepares the deletion, where a foreign key does not do it.
    fn before_deletion(
        &self,
        change: &mut Change<'_>,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        workflow::before_deletion(change, Self::KIND, vec![self.id()])
    }
}

/// Who reads objects, and what the result contains.
pub struct Reading<'a, T: Object> {
    pub actor: &'a Actor,
    /// The order of the list. Objects inside of others follow it too.
    pub order: &'a [Order<T>],
    pub sharing: SharingDetails,
    pub details: T::Details,
}

/// A change of the archive: its transaction, and who makes it.
pub struct Change<'a> {
    pub(crate) connection: &'a mut Connection,
    pub(crate) actor: &'a Actor,
    pub(crate) keeps_history: bool,
    pub(crate) seal: Option<&'a Seal>,
    /// Whether a custom field can change the names of the files of a document
    /// without a storage path.
    pub(crate) has_fields_in_names: bool,
    pub(crate) provider_groups: bool,
}

impl<'a> Change<'a> {
    /// The key for the secrets of an account. A command can lack it.
    pub(crate) fn seal(&self) -> Result<&'a Seal, Error> {
        self.seal.ok_or(Error::NoSecretKey)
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
pub struct Filter<T> {
    rule: Rule,
    is_slow: bool,
    kind: PhantomData<fn() -> T>,
}

/// A filter about related objects needs the actor: it must not tell anything
/// about objects that the actor cannot see.
type Rule = Arc<dyn for<'a> Fn(&'a Actor, &'a mut Connection) -> Conditions<'a> + Send + Sync>;

type Conditions<'a> = Pin<Box<dyn Future<Output = Result<Condition, Error>> + Send + 'a>>;

impl<T> Clone for Filter<T> {
    fn clone(&self) -> Self {
        Self {
            rule: Arc::clone(&self.rule),
            ..*self
        }
    }
}

impl<T: Object> Filter<T> {
    pub(crate) fn new(rule: impl Fn(&Actor, System) -> Condition + Send + Sync + 'static) -> Self {
        Self::reading(move |actor, connection| {
            let condition = rule(actor, connection.system());
            Box::pin(async { Ok(condition) })
        })
    }

    /// A filter that has to read something before it knows its condition.
    pub(crate) fn reading(
        rule: impl for<'a> Fn(&'a Actor, &'a mut Connection) -> Conditions<'a> + Send + Sync + 'static,
    ) -> Self {
        Self {
            rule: Arc::new(rule),
            is_slow: false,
            kind: PhantomData,
        }
    }

    /// Marks a filter that can need seconds in a large archive, for example
    /// because it reads the texts of all documents.
    #[must_use]
    pub(crate) fn slow(self) -> Self {
        Self {
            is_slow: true,
            ..self
        }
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

    /// For a column without a folded one beside it. SQLite does not know upper
    /// and lower case outside of ASCII, so there other letters are found only as
    /// they are.
    pub(crate) fn stored_text(column: &'static str, text: TextMatch) -> Self {
        Self::new(move |_, _| text.stored_condition(&T::KIND.column(column)))
    }

    /// By a column with microseconds since 1970.
    pub(crate) fn time(column: &'static str, range: impl RangeBounds<i64>) -> Self {
        let range = bounds(&range);
        Self::new(move |_, _| within(&T::KIND.column(column), &range))
    }

    /// By the month or the day of such a point in time, in every year. The
    /// offsets say which date it is in the time zone of the server.
    pub(crate) fn part_of_time(
        column: &'static str,
        part: DatePart,
        value: i64,
        offsets: Offsets,
    ) -> Self {
        Self::new(move |_, system| {
            let time = T::KIND.column(column);
            let offset = local_offset(&time, &offsets);
            let date = system.date_of(time.add(offset));
            Condition::all().add(system.date_part(part, date).eq(value))
        })
    }
}

/// The difference of a time zone to UTC in seconds, and from which microsecond
/// since 1970 on. The newest one is the first, and the last one also counts for
/// all times before it.
pub type Offsets = Vec<(i64, i32)>;

pub(crate) fn within<V: Into<Expr> + Copy>(
    column: &Expr,
    range: &(Bound<V>, Bound<V>),
) -> Condition {
    let column = || column.clone();
    let start = match range.0 {
        Bound::Included(value) => Some(column().gte(value)),
        Bound::Excluded(value) => Some(column().gt(value)),
        Bound::Unbounded => None,
    };
    let end = match range.1 {
        Bound::Included(value) => Some(column().lte(value)),
        Bound::Excluded(value) => Some(column().lt(value)),
        Bound::Unbounded => None,
    };
    Condition::all().add_option(start).add_option(end)
}

pub(crate) fn bounds<V: Copy>(range: &impl RangeBounds<V>) -> (Bound<V>, Bound<V>) {
    (range.start_bound().cloned(), range.end_bound().cloned())
}

/// The microseconds from UTC to the local time at this point in time.
///
/// All numbers are `i64`. PostgreSQL keeps the types of the first query with
/// the same text, and refuses a later one with other types.
fn local_offset(time: &Expr, offsets: &[(i64, i32)]) -> Expr {
    let micros = |seconds: i32| Expr::val(i64::from(seconds) * 1_000_000);
    let Some((&(_, last), newer)) = offsets.split_last() else {
        return micros(0);
    };
    if newer.is_empty() {
        return micros(last);
    }
    let cases = newer
        .iter()
        .fold(CaseStatement::new(), |cases, &(since, offset)| {
            cases.case(time.clone().gte(since), micros(offset))
        });
    cases.finally(micros(last)).into()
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
    /// The longest text in characters. A longer one finds nothing.
    pub const LONGEST: usize = 1000;

    pub(crate) fn is_too_long(text: &str) -> bool {
        text.chars().count() > Self::LONGEST
    }

    fn text(&self) -> &str {
        let (Self::Is(text) | Self::StartsWith(text) | Self::EndsWith(text) | Self::Contains(text)) =
            self;
        text
    }

    pub(crate) fn condition(&self, column: Expr) -> Expr {
        self.compared(column, folded(self.text()))
    }

    fn stored_condition(&self, column: &Expr) -> Condition {
        let lower: Expr = Func::lower(column.clone()).into();
        Condition::any()
            .add(self.condition(lower))
            .add(self.compared(column.clone(), self.text().into()))
    }

    fn compared(&self, column: Expr, text: String) -> Expr {
        // PostgreSQL cannot store the character 0, and refuses it in a query.
        // SQLite refuses very long patterns.
        if text.contains('\0') || Self::is_too_long(self.text()) {
            return Expr::val(1).eq(0);
        }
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

/// The most custom fields in one order. Each one more is a search for each document.
const MOST_FIELDS: usize = 3;

/// What an order by a custom field needs.
pub struct FieldValues {
    /// The value. An object without one is after the others in both directions.
    pub(crate) value: Expr,
    /// Whether the object has the field. Among the objects without a value, the ones with
    /// the field are first.
    pub(crate) has_field: Expr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OrderedBy {
    Column(&'static str),
    Field(i64),
}

/// What a list is sorted by. Objects with the same value follow their ID.
pub struct Order<T> {
    by: OrderedBy,
    is_optional: bool,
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
    /// A column of the table, or a name from `Object::columns` or
    /// `Object::order_values`.
    pub(crate) const fn by(column: &'static str) -> Self {
        Self {
            by: OrderedBy::Column(column),
            is_optional: false,
            is_descending: false,
            kind: PhantomData,
        }
    }

    /// The value of a custom field. The list is an error if no such field exists.
    pub(crate) const fn by_field(id: i64) -> Self {
        Self {
            by: OrderedBy::Field(id),
            is_optional: true,
            is_descending: false,
            kind: PhantomData,
        }
    }

    /// A value that an object can lack. Objects without it are the last ones in
    /// both directions, on every database.
    pub(crate) const fn by_optional(column: &'static str) -> Self {
        Self {
            is_optional: true,
            ..Self::by(column)
        }
    }

    #[must_use]
    pub const fn descending(mut self) -> Self {
        self.is_descending = true;
        self
    }
}

/// Which part of a list an actor wants.
pub struct Selection<T: Object> {
    pub filters: Vec<Filter<T>>,
    pub order: Vec<Order<T>>,
    pub page: Page,
    /// Objects on one page, at least 1.
    pub page_size: u64,
    /// Whether the result has the IDs of all pages.
    pub with_all_ids: bool,
    /// In a tree, only the found objects without another found one above them.
    /// The others are below these, so no object is there twice.
    pub is_top: bool,
    pub sharing: SharingDetails,
    pub details: T::Details,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Pages begin with 1.
    Number(u64),
    Last,
}

impl Page {
    /// The number of this page and of the last one.
    pub(crate) fn of(self, count: u64, page_size: u64) -> Result<(u64, u64), Error> {
        let last = Ord::max(count.div_ceil(page_size), 1);
        match self {
            Self::Last => Ok((last, last)),
            Self::Number(page) if (1..=last).contains(&page) => Ok((page, last)),
            Self::Number(_) => Err(Error::NotFound),
        }
    }
}

/// One page of a list.
pub struct List<T> {
    /// The number of objects on all pages.
    pub count: u64,
    pub page: u64,
    pub last_page: u64,
    /// In a tree, these are also the objects below the found ones.
    pub all_ids: Option<Vec<i64>>,
    /// Only for a tree: the number of found objects and of all visible ones
    /// below them, each counted once.
    pub count_with_descendants: Option<u64>,
    pub objects: Vec<Found<T>>,
}

#[derive(FromRow)]
struct Row<T: Record> {
    #[sqlx(flatten)]
    object: T,
    sharing_owner: Option<i64>,
    sharing_may_change: bool,
    sharing_see: bool,
    sharing_change: bool,
    sharing_delete: bool,
    sharing_share: bool,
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
        let actor = actor.clone();
        self.read(selection.is_slow(), |mut connection| async move {
            list(&mut connection, &actor, selection).await
        })
        .await
    }

    pub async fn get<T: Object>(
        &self,
        actor: &Actor,
        id: i64,
        with_grants: bool,
    ) -> Result<Found<T>, Error> {
        let sharing = SharingDetails {
            grants: with_grants,
            access: false,
        };
        self.get_details(actor, id, sharing, Default::default())
            .await
    }

    /// Like `get`, with the parts of the object that the actor wants.
    pub async fn get_details<T: Object>(
        &self,
        actor: &Actor,
        id: i64,
        sharing: SharingDetails,
        details: T::Details,
    ) -> Result<Found<T>, Error> {
        actor.require(Right::To(Action::View, T::KIND))?;
        let mut connection = self.database().connection().await?;
        let reading = Reading {
            actor,
            order: &[],
            sharing,
            details,
        };
        one(&mut connection, &reading, id, visible::<T>(actor)).await
    }

    pub async fn create<T: Editable>(
        &self,
        actor: &Actor,
        mut input: T::Input,
        sharing: SharingInput,
    ) -> Result<Written<T>, Error> {
        actor.require(Right::To(Action::Add, T::KIND))?;
        T::prepare(self, actor, None, &mut input).await?;
        repeated(|| self.try_to_create(actor, input.clone(), &sharing)).await
    }

    async fn try_to_create<T: Editable>(
        &self,
        actor: &Actor,
        input: T::Input,
        sharing: &SharingInput,
    ) -> Result<Written<T>, Error> {
        let mut transaction = self.database().begin().await?;
        let id = self
            .insert_prepared::<T>(&mut transaction, actor, input, sharing)
            .await?;
        let written = written(&mut transaction, &plain(actor), id).await?;
        transaction.commit().await?;
        Ok(written)
    }

    /// Insert a prepared object in the caller's transaction. Automatic
    /// suggestions must roll back new labels together with the document.
    pub(crate) async fn insert_prepared<T: Editable>(
        &self,
        transaction: &mut Connection,
        actor: &Actor,
        input: T::Input,
        sharing: &SharingInput,
    ) -> Result<i64, Error> {
        actor.require(Right::To(Action::Add, T::KIND))?;
        if T::IS_TREE {
            lock_all::<T>(transaction).await?;
        }
        let new = checked::<T>(transaction, None, input, sharing).await?;
        T::check(transaction, actor, None, Some(&new)).await?;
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
        let mut change = self.change(transaction, actor);
        new.save_parts(&mut change, id, None).await?;
        if let Some(grants) = &sharing.grants {
            sharing::write(transaction, T::KIND, id, grants).await?;
        }
        Ok(id)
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

    pub async fn delete<T: Editable>(&self, actor: &Actor, id: i64) -> Result<(), Error> {
        actor.require(Right::To(Action::Delete, T::KIND))?;
        repeated(|| self.try_to_delete::<T>(actor, id)).await
    }

    async fn try_to_delete<T: Editable>(&self, actor: &Actor, id: i64) -> Result<(), Error> {
        let mut transaction = self.database().begin().await?;
        // A request that is refused must not hold the documents of others. It
        // would also take longer than one for an object that does not exist, and
        // so tell that there is a hidden one.
        to_delete::<T>(&mut transaction, actor, id).await?;
        T::hold_documents(&mut transaction, id, None).await?;
        lock::<T>(&mut transaction, id).await?;
        let found = to_delete::<T>(&mut transaction, actor, id).await?;
        let mut change = self.change(&mut transaction, actor);
        found.object.before_deletion(&mut change).await?;
        let place = T::KIND.place();
        if let Some(kind) = place.grants() {
            sharing::remove(&mut transaction, kind, id).await?;
        }
        let delete = Query::delete()
            .from_table(Alias::new(place.table))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        transaction.execute(&delete).await?;
        transaction.commit().await?;
        // Documents lose their labels and the values of custom fields.
        self.ring();
        self.follow_names_later();
        Ok(())
    }
}

/// An object that the actor may change.
pub struct Opened<'a, T> {
    pub(crate) archive: &'a Archive,
    pub(crate) actor: &'a Actor,
    old: Found<T>,
}

impl<T: Object> Opened<'_, T> {
    pub fn current(&self) -> &Found<T> {
        &self.old
    }
}

impl<T: Editable> Opened<'_, T> {
    /// Writes the change. The object can be different from `current` now, so
    /// all checks happen again.
    pub async fn save(
        self,
        input: T::Input,
        sharing: SharingInput,
        shown: SharingDetails,
    ) -> Result<Written<T>, Error> {
        self.save_if(input, sharing, shown, false, |_| Ok(())).await
    }

    /// Checks the current values before writing, while the object is locked.
    pub async fn save_if(
        self,
        mut input: T::Input,
        sharing: SharingInput,
        shown: SharingDetails,
        checks_grants: bool,
        check: impl Fn(&Found<T>) -> Result<(), Error> + Sync,
    ) -> Result<Written<T>, Error> {
        T::prepare(self.archive, self.actor, Some(&self.old.object), &mut input).await?;
        repeated(|| self.try_to_save(input.clone(), &sharing, shown, checks_grants, &check)).await
    }

    async fn try_to_save(
        &self,
        input: T::Input,
        sharing: &SharingInput,
        shown: SharingDetails,
        checks_grants: bool,
        check: &(impl Fn(&Found<T>) -> Result<(), Error> + Sync),
    ) -> Result<Written<T>, Error> {
        let mut transaction = self.archive.database().begin().await?;
        let write = self.write(
            &mut transaction,
            input,
            sharing,
            shown,
            checks_grants,
            check,
        );
        let (change, written) = write.await?;
        transaction.commit().await?;
        self.announce(&change);
        Ok(written)
    }

    /// After a commit: tells the rest of the server and the log about the change.
    pub(crate) fn announce(&self, (old, new): &(T, T)) {
        T::tell(self.actor, old, new);
        // A tag or a custom field can change documents.
        self.archive.ring();
        self.archive.follow_names_later();
    }

    /// Writes the change into a transaction of the caller. The result has the object before and
    /// after it.
    pub(crate) async fn write(
        &self,
        connection: &mut Connection,
        input: T::Input,
        sharing: &SharingInput,
        shown: SharingDetails,
        checks_grants: bool,
        check: &(impl Fn(&Found<T>) -> Result<(), Error> + Sync),
    ) -> Result<((T, T), Written<T>), Error> {
        let (actor, id) = (self.actor, self.old.object.id());
        let writes = Some((&self.old.object, &input));
        T::hold_documents(connection, id, writes).await?;
        lock::<T>(connection, id).await?;
        let mut old = to_change::<T>(connection, actor, id).await?;
        if checks_grants {
            require_access::<T>(connection, actor, Access::Share, id).await?;
            if let Some(kind) = T::KIND.place().grants()
                && let Some(sharing) = &mut old.sharing
            {
                sharing.grants = sharing::read(connection, kind, &[id]).await?.remove(&id);
            }
        }
        check(&old)?;
        let new = checked::<T>(connection, Some(&old.object), input, sharing).await?;

        let mut values = new.values();
        if let Some(old) = &old.sharing {
            let owner = new_owner::<T>(connection, actor, id, old, sharing).await?;
            if let Some(owner) = owner {
                values.push(("owner_id", owner.into()));
            }
        }
        T::check(connection, actor, Some(&old.object), Some(&new)).await?;
        let update = Query::update()
            .table(Alias::new(T::KIND.place().table))
            .values(
                values
                    .into_iter()
                    .map(|(name, value)| (Alias::new(name), value)),
            )
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .take();
        let updated = connection.execute(&update).await;
        updated.map_err(|error| taken_name(error, T::TAKEN_BY_CHANGE))?;
        let mut change = self.archive.change(connection, actor);
        new.save_parts(&mut change, id, Some(&old.object)).await?;
        if let Some(grants) = &sharing.grants {
            sharing::write(connection, T::KIND, id, grants).await?;
        }
        let reading = Reading {
            sharing: shown,
            ..plain(actor)
        };
        let written = written(connection, &reading, id).await?;
        Ok(((old.object, new), written))
    }
}

/// Does a change again when another one at the same time stopped it. The second
/// time, the change sees the result of the other one.
pub(crate) async fn repeated<T, F>(change: impl Fn() -> F) -> Result<T, Error>
where
    F: Future<Output = Result<T, Error>>,
{
    let start = Instant::now();
    let mut longest_pause = FIRST_PAUSE;
    let mut missing = 0;
    loop {
        let error = match change().await {
            Err(Error::Database(error)) if error.is_conflict() => error,
            result => return result,
        };
        // Otherwise a row is gone that this change needs. The next time, it sees
        // that. If it does not, more time does not help.
        let is_over = match error.trouble() {
            Some(_) => start.elapsed() >= LONGEST_CONFLICT,
            None => missing >= REPETITIONS,
        };
        missing += usize::from(error.trouble().is_none());
        if is_over {
            tracing::warn!(
                "a change gave up after conflicts with others: {}",
                reasons(&error)
            );
            return Err(error.into());
        }
        tracing::debug!(%error, "a change runs again after a conflict with another one");
        // With the same pause, the same changes would meet again.
        let part = f64::from(u16::from_ne_bytes(random_bytes()?)) / f64::from(u16::MAX);
        sleep(longest_pause.mul_f64(part)).await;
        longest_pause = (longest_pause * 2).min(LONGEST_PAUSE);
    }
}

/// The rows that exist, without any columns yet.
pub(crate) fn existing<T: Object>() -> SelectStatement {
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
pub(crate) fn visible<T: Object>(actor: &Actor) -> SelectStatement {
    existing::<T>()
        .cond_where(actor.condition(Access::See, T::KIND))
        .take()
}

async fn list<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    selection: Selection<T>,
) -> Result<List<T>, Error> {
    // SQLite counts the whole archive here. Read the granted IDs once per
    // query instead of checking both grant tables for every document. A
    // filter can narrow the list to a single row, so keep its point lookups.
    let mut all = if T::KIND == Kind::Document
        && selection.filters.is_empty()
        && connection.system() == System::Sqlite
    {
        existing::<T>()
            .cond_where(actor.document_list_condition())
            .take()
    } else {
        filtered(connection, actor, &selection.filters).await?
    };
    if T::IS_TREE && selection.is_top {
        let mut ids = ids::<T>(connection, all).await?;
        let found: BTreeSet<_> = ids.iter().copied().collect();
        // Only visible objects count. Otherwise one below a hidden object would
        // be nowhere.
        let tree = Tree::read(connection, visible::<T>(actor), T::KIND).await?;
        ids.retain(|id| {
            tree.ancestors(*id)
                .iter()
                .all(|above| !found.contains(above))
        });
        let on_top = connection.system().id_in_set(T::KIND.column("id"), &ids);
        all = visible::<T>(actor).and_where(on_top).take();
    }
    let count = count::<T>(connection, all.clone()).await?;
    let (page, last_page) = selection.page.of(count, selection.page_size)?;

    let mut count_with_descendants = None;
    // The order of some lists is expensive, so nothing sorts without need.
    let mut to_sort = all.clone();
    let mut found = None;
    if T::IS_TREE {
        let mut ids = ids::<T>(connection, all.clone()).await?;
        let tree = Tree::read(connection, visible::<T>(actor), T::KIND).await?;
        tree.add_descendants(&mut ids);
        count_with_descendants = Some(ids.len() as u64);
        to_sort = visible::<T>(actor);
        found = Some(ids.into_iter().collect::<BTreeSet<_>>());
    }
    let mut all_ids = None;
    if selection.with_all_ids {
        sort::<T>(connection, &mut to_sort, actor, &selection.order).await?;
        let mut ids = ids::<T>(connection, to_sort).await?;
        ids.retain(|id| found.as_ref().is_none_or(|found| found.contains(id)));
        all_ids = Some(ids);
    }
    sort::<T>(connection, &mut all, actor, &selection.order).await?;
    let mut rows = all;
    rows.limit(selection.page_size)
        .offset((page - 1) * selection.page_size);
    let reading = Reading {
        actor,
        order: &selection.order,
        sharing: selection.sharing,
        details: selection.details.clone(),
    };
    let objects = read(connection, &reading, rows).await?;
    Ok(List {
        count,
        page,
        last_page,
        all_ids,
        count_with_descendants,
        objects,
    })
}

impl<T: Object> Selection<T> {
    /// Whether the list needs a place among the slow reads.
    pub(crate) fn is_slow(&self) -> bool {
        let is_large = T::KIND == Kind::Document && self.page_size > LARGE_PAGE;
        // It reads a value for each document, and not only for the ones of the page.
        let has_field = |order: &Order<T>| matches!(order.by, OrderedBy::Field(_));
        is_large || self.order.iter().any(has_field) || are_slow(&self.filters)
    }
}

pub(crate) fn are_slow<T>(filters: &[Filter<T>]) -> bool {
    filters.len() > MANY_FILTERS || filters.iter().any(|filter| filter.is_slow)
}

/// The rows that the actor can see and that pass all filters.
pub(crate) async fn filtered<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    filters: &[Filter<T>],
) -> Result<SelectStatement, Error> {
    let mut rows = visible::<T>(actor);
    for filter in filters {
        rows.cond_where((filter.rule)(actor, connection).await?);
    }
    Ok(rows)
}

/// The number of the rows, which have no columns yet.
pub(crate) async fn count<T: Object>(
    connection: &mut Connection,
    mut rows: SelectStatement,
) -> Result<u64, Error> {
    let count = Query::select()
        .expr_as(Expr::col(Alias::new("id")).count(), Alias::new("count"))
        .from_subquery(rows.expr(T::KIND.column("id")).take(), Alias::new("found"))
        .take();
    let (count,): (i64,) = connection.fetch_one(&count).await?;
    Ok(count.unsigned_abs())
}

/// An object without the parts that a reader has to ask for.
pub(crate) fn plain<T: Object>(actor: &Actor) -> Reading<'_, T> {
    Reading {
        actor,
        order: &[],
        sharing: SharingDetails::default(),
        details: Default::default(),
    }
}

/// The object after a creation or a change. An actor who gave it to somebody
/// else sees it for the last time here.
pub(crate) async fn written<T: Object>(
    connection: &mut Connection,
    reading: &Reading<'_, T>,
    id: i64,
) -> Result<Written<T>, Error> {
    if !reading.actor.may(Right::To(Action::View, T::KIND)) {
        return Ok(Written::Hidden(id));
    }
    let found = one(connection, reading, id, existing::<T>()).await?;
    Ok(Written::Shown(found))
}

/// Sorts the rows. Objects with the same values follow their ID.
pub(crate) async fn sort<T: Object>(
    connection: &mut Connection,
    rows: &mut SelectStatement,
    actor: &Actor,
    order: &[Order<T>],
) -> Result<(), Error> {
    let mut columns = T::columns(actor);
    columns.extend(T::order_values(actor));
    let mut sorted = Vec::new();
    for order in order {
        // The first one decides. Each one more costs time for nothing.
        if sorted.contains(&order.by) {
            continue;
        }
        sorted.push(order.by);
        let (value, has_field) = match order.by {
            OrderedBy::Column(name) => {
                let computed = columns.iter().find(|column| column.name == name);
                let value = computed.map(|column| column.value.clone());
                (value.unwrap_or_else(|| T::KIND.column(name)), None)
            }
            OrderedBy::Field(field) => {
                let fields = sorted.iter().filter(|by| matches!(by, OrderedBy::Field(_)));
                if fields.count() > MOST_FIELDS {
                    let fields = MOST_FIELDS;
                    return Err(Problems::one("ordering", Text::TooManyFields { fields }).into());
                }
                let values = T::field_values(connection, actor, field).await?;
                (values.value, Some(values.has_field))
            }
        };
        let direction = match order.is_descending {
            true => Direction::Desc,
            false => Direction::Asc,
        };
        match order.is_optional {
            true => rows.order_by_expr_with_nulls(value, direction, NullOrdering::Last),
            false => rows.order_by_expr(value, direction),
        };
        if let Some(has_field) = has_field {
            rows.order_by_expr(has_field, Direction::Desc);
        }
    }
    if !sorted.contains(&OrderedBy::Column("id")) {
        rows.order_by_expr(T::KIND.column("id"), Direction::Asc);
    }
    Ok(())
}

pub(crate) async fn ids<T: Object>(
    connection: &mut Connection,
    mut rows: SelectStatement,
) -> Result<Vec<i64>, Error> {
    let ids: Vec<(i64,)> = connection
        .fetch_all(rows.expr(T::KIND.column("id")))
        .await?;
    Ok(ids.into_iter().map(|(id,)| id).collect())
}

pub(crate) async fn read<T: Object>(
    connection: &mut Connection,
    reading: &Reading<'_, T>,
    rows: SelectStatement,
) -> Result<Vec<Found<T>>, Error> {
    let found = read_rows(connection, reading, rows).await?;
    let (mut objects, sharing): (Vec<T>, Vec<_>) = found
        .into_iter()
        .map(|found| (found.object, found.sharing))
        .unzip();
    T::complete(connection, reading, &mut objects).await?;
    let found = objects.into_iter().zip(sharing);
    let found = found.map(|(object, sharing)| Found { object, sharing });
    Ok(found.collect())
}

/// The objects without the parts that `Object::complete` adds.
pub(crate) async fn read_rows<T: Object>(
    connection: &mut Connection,
    reading: &Reading<'_, T>,
    mut rows: SelectStatement,
) -> Result<Vec<Found<T>>, Error> {
    let actor = reading.actor;
    for Column { name, value } in T::columns(actor) {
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
    for (access, name) in [
        (Access::See, "sharing_see"),
        (Access::Change, "sharing_change"),
        (Access::Delete, "sharing_delete"),
        (Access::Share, "sharing_share"),
    ] {
        let is_allowed: Expr = match reading.sharing.access && actor.may_ever(access, T::KIND) {
            true => Expr::case(actor.condition(access, T::KIND), true)
                .finally(false)
                .into(),
            false => Expr::val(false),
        };
        rows.expr_as(is_allowed, Alias::new(name));
    }
    let rows: Vec<Row<T>> = connection.fetch_all(&rows).await?;
    let mut all_grants = match grants {
        Some(kind) if reading.sharing.grants => {
            let ids: Vec<_> = rows.iter().map(|row| row.object.id()).collect();
            sharing::read(connection, kind, &ids).await?
        }
        _ => Default::default(),
    };
    let held = match reading.sharing.access {
        // Only what the reader sees counts here. Otherwise a list would tell
        // where a hidden object is. A deletion can still be refused for one.
        true => held::<T>(connection, actor, visible::<T>(actor)).await?,
        false => BTreeSet::new(),
    };
    let found = rows.into_iter().map(|row| Found {
        sharing: grants.map(|_| Sharing {
            owner: row.sharing_owner,
            may_change: row.sharing_may_change,
            grants: all_grants.remove(&row.object.id()),
            access: reading.sharing.access.then_some(Allowed {
                see: row.sharing_see,
                change: row.sharing_change,
                delete: row.sharing_delete && !held.contains(&row.object.id()),
                share: row.sharing_share,
            }),
        }),
        object: row.object,
    });
    Ok(found.collect())
}

/// The objects of these rows with another one below them that the actor cannot
/// delete. Whoever deletes an object of a tree deletes the whole branch, so
/// these ones stay.
pub(crate) async fn held<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    rows: SelectStatement,
) -> Result<BTreeSet<i64>, Error> {
    if !T::IS_TREE || actor.limited_user().is_none() {
        return Ok(BTreeSet::new());
    }
    let tree = Tree::read(connection, rows.clone(), T::KIND).await?;
    let mut of_others = rows;
    of_others.cond_where(actor.condition(Access::Delete, T::KIND).not());
    let of_others = ids::<T>(connection, of_others).await?;
    let held = of_others.into_iter().flat_map(|id| tree.ancestors(id));
    Ok(held.collect())
}

/// One object of the rows, or the error for a missing one.
pub(crate) async fn one<T: Object>(
    connection: &mut Connection,
    reading: &Reading<'_, T>,
    id: i64,
    mut rows: SelectStatement,
) -> Result<Found<T>, Error> {
    rows.and_where(T::KIND.column("id").eq(id));
    let found = read(connection, reading, rows).await?;
    found.into_iter().next().ok_or(Error::NotFound)
}

pub(crate) async fn to_change<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    id: i64,
) -> Result<Found<T>, Error> {
    actor.require(Right::To(Action::Change, T::KIND))?;
    let found: Found<T> = one(connection, &plain(actor), id, visible::<T>(actor)).await?;
    match &found.sharing {
        Some(sharing) if !sharing.may_change => Err(not_allowed()),
        _ => Ok(found),
    }
}

/// Like [`to_change`], for a deletion, with the rules of the kind.
async fn to_delete<T: Editable>(
    connection: &mut Connection,
    actor: &Actor,
    id: i64,
) -> Result<Found<T>, Error> {
    let found: Found<T> = one(connection, &plain(actor), id, visible::<T>(actor)).await?;
    require_access::<T>(connection, actor, Access::Delete, id).await?;
    T::check(connection, actor, Some(&found.object), None).await?;
    Ok(found)
}

/// Makes two changes of one object wait for each other. A change of a tree
/// waits for every other one, because it depends on the objects above and
/// below. SQLite has one writer at a time already.
pub(crate) async fn lock<T: Object>(connection: &mut Connection, id: i64) -> Result<(), Error> {
    if T::IS_TREE {
        return lock_all::<T>(connection).await;
    }
    let lock = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(T::KIND.place().table))
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .lock(LockType::Update)
        .take();
    connection.fetch_optional::<(i64,)>(&lock).await?;
    Ok(())
}

/// Reads the rows with these IDs, and keeps everybody from changing them until
/// the end of the transaction. `rows` has the table and the columns. An ID
/// without a row is no error.
///
/// The locks follow the order of the IDs, see [`lock_all`]. Without the name of
/// the index, MariaDB can read the whole table to find a few rows, and then it
/// locks all of them and waits for the locks of others.
pub(crate) async fn lock_rows<R: Record>(
    connection: &mut Connection,
    rows: &SelectStatement,
    ids: &[i64],
) -> Result<Vec<R>, Error> {
    let ids: Vec<_> = BTreeSet::from_iter(ids).into_iter().copied().collect();
    let id = || Alias::new("id");
    let mut found = Vec::with_capacity(ids.len());
    for ids in ids.chunks(LOCKS_AT_ONCE) {
        let lock = rows
            .clone()
            .force_index(Alias::new("PRIMARY"), IndexHintScope::All)
            .and_where(Expr::col(id()).is_in(ids.iter().copied()))
            .order_by(id(), Direction::Asc)
            .lock(LockType::Update)
            .take();
        found.extend(connection.fetch_all(&lock).await?);
    }
    Ok(found)
}

/// All locks follow the order of the IDs, so two changes never wait for each
/// other at the same time.
pub(crate) async fn lock_all<T: Object>(connection: &mut Connection) -> Result<(), Error> {
    let lock = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(T::KIND.place().table))
        .order_by(Alias::new("id"), Direction::Asc)
        .lock(LockType::Update)
        .take();
    connection.fetch_all::<(i64,)>(&lock).await?;
    Ok(())
}

/// Checks a right for one object that the actor can see.
pub(crate) async fn require_access<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    access: Access,
    id: i64,
) -> Result<(), Error> {
    let mut rows = existing::<T>();
    rows.cond_where(actor.condition(access, T::KIND))
        .expr(T::KIND.column("id"))
        .and_where(T::KIND.column("id").eq(id));
    match connection.fetch_optional::<(i64,)>(&rows).await? {
        Some(_) => Ok(()),
        None => Err(not_allowed()),
    }
}

/// The owner that an object gets, if it is another one. It is an error if the
/// actor may not give the object away or share it, and wants to.
pub(crate) async fn new_owner<T: Object>(
    connection: &mut Connection,
    actor: &Actor,
    id: i64,
    old: &Sharing,
    input: &SharingInput,
) -> Result<Option<Option<i64>>, Error> {
    let owner = input.owner.filter(|owner| *owner != old.owner);
    if owner.is_some() || input.grants.is_some() {
        require_access::<T>(connection, actor, Access::Share, id).await?;
    }
    Ok(owner)
}

/// All problems of an input at once.
async fn checked<T: Editable>(
    connection: &mut Connection,
    old: Option<&T>,
    input: T::Input,
    sharing: &SharingInput,
) -> Result<T, Error> {
    let mut problems = match T::KIND.has_owner() {
        true => sharing::check(connection, sharing, ["owner", "set_permissions"]).await?,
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

/// The answer to a value that another object has.
pub(crate) fn taken<T: Editable>(error: depaper_database::Error) -> Error {
    taken_name(error, T::TAKEN)
}

fn taken_name(error: depaper_database::Error, (field, message): (&'static str, Text)) -> Error {
    match error.is_unique_violation() {
        true => Problems::one(field, message).into(),
        false => error.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::error::Error as StdError;
    use std::fmt;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use depaper_database::sea_query::PostgresQueryBuilder;
    use sqlx::error::{DatabaseError, ErrorKind};

    use super::*;
    use crate::{Changes, Document, Trouble};

    #[test]
    fn an_order_by_a_custom_field_waits_for_a_place() {
        let is_slow = |order| {
            let selection = Selection::<Document> {
                filters: Vec::new(),
                order,
                page: Page::Number(1),
                page_size: 25,
                with_all_ids: false,
                is_top: false,
                sharing: SharingDetails::default(),
                details: Default::default(),
            };
            selection.is_slow()
        };
        assert!(!is_slow(vec![Document::BY_TITLE]));
        assert!(is_slow(vec![Document::BY_TITLE, Document::by_field(1)]));
    }

    /// An answer of PostgreSQL with this code.
    #[derive(Debug)]
    struct Answer(&'static str);

    impl fmt::Display for Answer {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str(self.0)
        }
    }

    impl StdError for Answer {}

    impl DatabaseError for Answer {
        fn message(&self) -> &str {
            self.0
        }

        fn code(&self) -> Option<Cow<'_, str>> {
            Some(self.0.into())
        }

        fn kind(&self) -> ErrorKind {
            match self.0 {
                "23503" => ErrorKind::ForeignKeyViolation,
                _ => ErrorKind::Other,
            }
        }

        fn as_error(&self) -> &(dyn StdError + Send + Sync + 'static) {
            self
        }

        fn as_error_mut(&mut self) -> &mut (dyn StdError + Send + Sync + 'static) {
            self
        }

        fn into_error(self: Box<Self>) -> Box<dyn StdError + Send + Sync + 'static> {
            self
        }
    }

    fn answer(code: &'static str) -> Error {
        let error = sqlx::Error::Database(Box::new(Answer(code)));
        depaper_database::Error::from(error).into()
    }

    /// A connection to PostgreSQL uses a statement again by its text, with the
    /// types of the first use.
    #[test]
    fn the_same_text_of_a_query_has_values_of_the_same_types() {
        let query = |offsets| {
            let offset = local_offset(&Expr::val(5_i64), offsets);
            let (text, values) = Query::select().expr(offset).build(PostgresQueryBuilder);
            let types: Vec<_> = values.iter().map(std::mem::discriminant).collect();
            (text, types)
        };
        assert_eq!(query(&[]), query(&[(0, 3600)]));
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_waits_until_a_deadlock_is_over() {
        let start = Instant::now();
        let change = async || match start.elapsed() < Duration::from_secs(20) {
            true => Err(answer("40P01")),
            false => Ok("done"),
        };
        assert_eq!(repeated(change).await.unwrap(), "done");
        assert!(start.elapsed() < Duration::from_secs(22));
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_that_gets_no_turn_ends_as_busy() {
        let start = Instant::now();
        let error = repeated(async || Err::<(), _>(answer("40P01"))).await;
        assert_eq!(error.unwrap_err().trouble(), Some(Trouble::Crowd));
        let seconds = start.elapsed().as_secs();
        assert!((30..32).contains(&seconds), "{seconds}");
    }

    /// A client sends the request again after this answer.
    #[tokio::test]
    async fn a_client_hears_of_trouble_only_when_nothing_has_changed() {
        let work = async {
            assert_eq!(answer("55P03").trouble(), Some(Trouble::Lock));
            Changes::begin();
            assert_eq!(answer("55P03").trouble(), None);
        };
        Changes::default().watch(work).await;
    }

    /// Such an error can also be a defect, and then more time does not help.
    #[tokio::test(start_paused = true)]
    async fn a_row_that_stays_away_is_not_a_busy_database() {
        let (start, count) = (Instant::now(), AtomicUsize::new(0));
        let error = repeated(async || {
            count.fetch_add(1, Ordering::Relaxed);
            Err::<(), _>(answer("23503"))
        });
        assert_eq!(error.await.unwrap_err().trouble(), None);
        assert_eq!(count.into_inner(), REPETITIONS + 1);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
