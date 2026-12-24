use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{
    Alias, Expr, ExprTrait, Func, LockType, Order, Query, SelectStatement,
};
use depaper_database::{Connection, System, folded, sort_key};
use depaper_texts::Text as Message;
use serde_json::{Map, Value};

use super::custom_field::{self, Linked, OtherEnds, Values};
use super::parts::{self, TAGS};
use super::tags::Tags;
use super::{Document, DocumentDetails, Text};
use crate::history::UPDATE;
use crate::live::Event;
use crate::object::{Change, existing, lock, new_owner, repeated, to_change, written};
use crate::tree::Tree;
use crate::{
    Access, Action, Actor, Archive, Date, Error, Found, Kind, Opened, Problems, Reading, Right,
    SharingDetails, SharingInput, Tag, Written, history, now, search, sharing, tag,
};

/// A change of a document. A field with `None` keeps its value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentInput {
    pub title: Option<String>,
    /// The text of the version that the caller names, or of the newest one.
    pub content: Option<String>,
    pub created: Option<Date>,
    pub correspondent_id: Option<Option<i64>>,
    pub document_type_id: Option<Option<i64>>,
    pub storage_path_id: Option<Option<i64>>,
    pub archive_serial_number: Option<Option<i64>>,
    /// The complete new list. The result can differ, see `docs/documents.md`.
    pub tags: Option<Vec<i64>>,
    /// Whether the document loses all inbox tags that this change does not add.
    pub remove_inbox_tags: bool,
    /// Tags that the document loses, also ones that the actor cannot see. IDs
    /// that are not on the document mean nothing.
    pub remove_tags: Vec<i64>,
    /// The complete new list: the IDs of the fields, and their values in the
    /// form of the API.
    pub custom_fields: Option<Vec<(i64, Value)>>,
    /// The `modified_at` that the caller knows. If the document has another
    /// one, nothing changes, and the result is `Error::ChangedMeanwhile`.
    pub unchanged_since: Option<i64>,
}

impl Opened<'_, Document> {
    /// Changes the document, and returns it as the details ask for it. They
    /// also name the version whose text changes. The result always has the
    /// grants.
    pub async fn change(
        self,
        input: &DocumentInput,
        sharing: &SharingInput,
        (details, with_access): (DocumentDetails, bool),
    ) -> Result<Written<Document>, Error> {
        let id = self.current().object.id;
        let list = input.custom_fields.iter().flatten();
        let linked = Linked::in_values(list.map(|(field, value)| (*field, value)));
        let shown = (&details, with_access);
        repeated(|| self.try_to_change(id, (input, &linked), sharing, shown)).await
    }

    async fn try_to_change(
        &self,
        id: i64,
        input: (&DocumentInput, &Linked),
        sharing: &SharingInput,
        (details, with_access): (&DocumentDetails, bool),
    ) -> Result<Written<Document>, Error> {
        let mut transaction = self.archive.database().begin().await?;
        let mut change = self.archive.change(&mut transaction, self.actor);
        change_document(&mut change, id, details.version, input, sharing).await?;
        Event::documents_changed(change.connection, &[id]).await?;
        let reading = Reading {
            actor: self.actor,
            order: &[],
            sharing: SharingDetails {
                grants: true,
                access: with_access,
            },
            details: details.clone(),
        };
        let written = written(&mut transaction, &reading, id).await?;
        transaction.commit().await?;
        self.archive.ring();
        Ok(written)
    }
}

/// Changes a document in the transaction of the caller, with all rules. Whoever
/// changes several documents in one transaction must lock all of them before,
/// in the order of their IDs. The input comes with the links in its values.
pub(super) async fn change_document(
    change: &mut Change<'_>,
    id: i64,
    version: Option<i64>,
    (input, linked): (&DocumentInput, &Linked),
    sharing: &SharingInput,
) -> Result<(), Error> {
    let actor = change.actor;
    let list = input.custom_fields.as_deref();
    let fields = match list {
        Some(list) => {
            let new: Vec<_> = list.iter().map(|(field, _)| *field).collect();
            custom_field::hold(change.connection, &[id], &new, linked).await?
        }
        None => {
            lock::<Document>(change.connection, id).await?;
            BTreeMap::new()
        }
    };
    let Found {
        object: old,
        sharing: old_sharing,
    } = to_change::<Document>(change.connection, actor, id).await?;
    // The lock is there already, so nobody can change the document after this.
    if input
        .unchanged_since
        .is_some_and(|time| time != old.modified_at)
    {
        return Err(Error::ChangedMeanwhile);
    }
    let old_sharing = old_sharing.unwrap_or_default();
    let file = version.unwrap_or(old.current_file_id);
    if version.is_some() && old.version(file).is_none() {
        return Err(Error::NotFound);
    }
    let mut problems = problems(change.connection, actor, &old, input, sharing).await?;
    let mut custom_fields = Values::new();
    if let Some(list) = list {
        let connection = &mut *change.connection;
        let list = (list, linked);
        let read = custom_field::read_list(connection, actor, &old, list, &fields, &mut problems);
        custom_fields = read.await?;
    }
    problems.into_result(())?;
    custom_field::check_new_links(change.connection, actor, &old, &custom_fields).await?;
    let owner = new_owner::<Document>(change.connection, actor, id, &old_sharing, sharing).await?;

    let mut values = Columns::default();
    if let Some(title) = input.title.as_ref().filter(|title| **title != old.title) {
        values.set("title", &old.title, title);
        values.columns.extend([
            ("title", title.as_str().into()),
            ("title_fold", folded(title).into()),
            ("title_sort", sort_key(title).into()),
        ]);
    }
    if let Some(created) = input.created.filter(|created| *created != old.created) {
        values.set("created", &old.created, &created);
        values.columns.push(("created", created.into()));
    }
    let numbers = [
        (
            "correspondent",
            "correspondent_id",
            old.correspondent_id,
            input.correspondent_id,
        ),
        (
            "document_type",
            "document_type_id",
            old.document_type_id,
            input.document_type_id,
        ),
        (
            "storage_path",
            "storage_path_id",
            old.storage_path_id,
            input.storage_path_id,
        ),
        (
            "archive_serial_number",
            "archive_serial_number",
            old.archive_serial_number,
            input.archive_serial_number,
        ),
        ("owner", "owner_id", old_sharing.owner, owner),
    ];
    for (name, column, old, new) in numbers {
        if let Some(new) = new.filter(|new| *new != old) {
            let text = |id: Option<i64>| id.map_or_else(|| "None".into(), |id| id.to_string());
            values.set(name, &text(old), &text(new));
            values.columns.push((column, new.into()));
        }
    }
    // Everybody can see that somebody saved the document, also without a
    // difference.
    values.columns.push(("modified_at", now().into()));
    let update = Query::update()
        .table(Alias::new("depaper_documents"))
        .values(
            values
                .columns
                .into_iter()
                .map(|(name, value)| (Alias::new(name), value)),
        )
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .take();
    match change.connection.execute(&update).await {
        Err(error) if error.is_unique_violation() => {
            return Err(Problems::one("archive_serial_number", Message::SerialNumberTaken).into());
        }
        result => result?,
    };

    let mut text_changes = Map::new();
    if let Some(content) = &input.content {
        let mut texts = parts::texts(change.connection, Text::All, &[file]).await?;
        let old = texts.remove(&file);
        if old.as_ref() != Some(content) {
            write_text(change.connection, file, old.is_some(), content).await?;
            let change = [old.unwrap_or_default().into(), content.as_str().into()];
            text_changes.insert("content".into(), Value::Array(change.into()));
        }
    }
    if file == id {
        values.changes.append(&mut text_changes);
    }
    for (file, changes) in [(id, values.changes), (file, text_changes)] {
        if !changes.is_empty() {
            history::record(change, UPDATE, id, file, &changes.into()).await?;
        }
    }
    if input.tags.is_some() || input.remove_inbox_tags || !input.remove_tags.is_empty() {
        let mut unwanted = input.remove_tags.clone();
        unwanted.retain(|tag| old.tags.contains(tag));
        if input.remove_inbox_tags {
            unwanted.extend(inbox_tags(change.connection).await?);
        }
        let list = input.tags.as_deref();
        change_tags(change, &old, |tags| tags.after(list, &unwanted)).await?;
    }
    if list.is_some() {
        let (old, mut ends) = (&old.custom_fields, OtherEnds::default());
        custom_field::write(change, id, old, &custom_fields, &fields, &mut ends).await?;
        ends.finish(change).await?;
    }
    if let Some(grants) = &sharing.grants {
        sharing::write(change.connection, "document", id, grants).await?;
    }
    let this = Query::select().expr(Expr::val(id)).take();
    search::update_later(change.connection, this).await
}

/// The new values of columns, and the entry of the history about them.
#[derive(Default)]
struct Columns {
    columns: Vec<(&'static str, Expr)>,
    changes: Map<String, Value>,
}

impl Columns {
    fn set(&mut self, name: &str, old: &impl ToString, new: &impl ToString) {
        let change = [old.to_string().into(), new.to_string().into()];
        self.changes
            .insert(name.into(), Value::Array(change.into()));
    }
}

/// Why no other document can get an archive serial number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumberProblem {
    OutOfRange,
    Taken,
    /// The document with the number is in the trash.
    TakenInTrash,
}

impl From<NumberProblem> for Message {
    fn from(problem: NumberProblem) -> Self {
        match problem {
            NumberProblem::OutOfRange => Self::SerialNumberRange {
                last: Document::LARGEST_SERIAL_NUMBER,
            },
            NumberProblem::Taken => Self::SerialNumberTaken,
            NumberProblem::TakenInTrash => Self::SerialNumberInTrash,
        }
    }
}

/// All problems of an input at once.
async fn problems(
    connection: &mut Connection,
    actor: &Actor,
    old: &Document,
    input: &DocumentInput,
    sharing: &SharingInput,
) -> Result<Problems, Error> {
    let mut problems = sharing::check(connection, sharing).await?;
    let title = input.title.as_deref().unwrap_or_default();
    if title.chars().count() > Document::LONGEST_TITLE {
        let characters = Document::LONGEST_TITLE;
        problems.add("title", Message::TitleTooLong { characters });
    }
    let references = [
        (
            "correspondent",
            Kind::Correspondent,
            old.correspondent_id,
            input.correspondent_id,
        ),
        (
            "document_type",
            Kind::DocumentType,
            old.document_type_id,
            input.document_type_id,
        ),
        (
            "storage_path",
            Kind::StoragePath,
            old.storage_path_id,
            input.storage_path_id,
        ),
    ];
    for (field, kind, old, new) in references {
        let new = new.flatten();
        let found = actor.check_references(connection, field, kind, old.as_slice(), new.as_slice());
        problems.extend(found.await?);
    }
    let tags = input.tags.as_deref().unwrap_or_default();
    let found = actor.check_references(connection, "tags", Kind::Tag, &old.tags, tags);
    problems.extend(found.await?);
    let number = input.archive_serial_number.flatten();
    if let Some(number) = number.filter(|number| Some(*number) != old.archive_serial_number)
        && let Some(problem) = problem_of_number(connection, actor, number).await?
    {
        problems.add("archive_serial_number", problem.into());
    }
    Ok(problems)
}

/// Looks for a reason against this archive serial number. It tells where the
/// document with the number is only if the actor can see that one.
pub(crate) async fn problem_of_number(
    connection: &mut Connection,
    actor: &Actor,
    number: i64,
) -> Result<Option<NumberProblem>, Error> {
    if !(0..=Document::LARGEST_SERIAL_NUMBER).contains(&number) {
        return Ok(Some(NumberProblem::OutOfRange));
    }
    let mut holder = Query::select()
        .column(Alias::new("deleted_at"))
        .from(Alias::new("depaper_documents"))
        .and_where(Expr::col(Alias::new("archive_serial_number")).eq(number))
        .take();
    let found: Option<(Option<i64>,)> = connection.fetch_optional(&holder).await?;
    let Some((deleted_at,)) = found else {
        return Ok(None);
    };
    holder.cond_where(actor.condition(Access::See, Kind::Document));
    let is_known = actor.may(Right::To(Action::View, Kind::Document))
        && connection
            .fetch_optional::<(Option<i64>,)>(&holder)
            .await?
            .is_some();
    Ok(Some(match deleted_at.is_some() && is_known {
        false => NumberProblem::Taken,
        true => NumberProblem::TakenInTrash,
    }))
}

impl Archive {
    /// The archive serial number for the next paper original: the highest one in
    /// use plus one, or 1. It covers the documents of all users, and the trash.
    /// Otherwise the number could be taken already.
    ///
    /// Nobody holds the number. If two users get the same one, the second save
    /// is refused, and so is a number above the highest possible one.
    pub async fn next_serial_number(&self, actor: &Actor) -> Result<i64, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let highest = Query::select()
            .expr(Func::max(Expr::col(Alias::new("archive_serial_number"))))
            .from(Alias::new("depaper_documents"))
            .take();
        let mut connection = self.database().connection().await?;
        let (highest,): (Option<i64>,) = connection.fetch_one(&highest).await?;
        Ok(highest.unwrap_or(0) + 1)
    }
}

pub(super) async fn write_text(
    connection: &mut Connection,
    file: i64,
    exists: bool,
    content: &str,
) -> Result<(), Error> {
    let table = Alias::new("depaper_document_texts");
    let columns = ["content", "content_fold"].map(Alias::new);
    let values: [Expr; 2] = [content.into(), folded(content).into()];
    if exists {
        let update = Query::update()
            .table(table)
            .values(columns.into_iter().zip(values))
            .and_where(Expr::col(Alias::new("file_id")).eq(file))
            .take();
        connection.execute(&update).await?;
        return Ok(());
    }
    let [content, folded] = values;
    let insert = Query::insert()
        .into_table(table)
        .columns(["file_id", "content", "content_fold"].map(Alias::new))
        .values_panic([file.into(), content, folded])
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

/// A query for documents, with their IDs in its only column.
pub(crate) fn these(system: System, documents: &[i64]) -> SelectStatement {
    Query::select()
        .expr(Kind::Document.column("id"))
        .from(Alias::new(Kind::Document.place().table))
        .and_where(system.id_in_set(Kind::Document.column("id"), documents))
        .take()
}

/// Everybody can see that these documents changed now, and the open browsers
/// hear of it. The query has their IDs in its only column.
pub(crate) async fn touch(
    connection: &mut Connection,
    documents: SelectStatement,
) -> Result<(), Error> {
    let ids: Vec<(i64,)> = connection.fetch_all(&documents).await?;
    let update = Query::update()
        .table(Alias::new(Kind::Document.place().table))
        .value(Alias::new("modified_at"), now())
        .and_where(Expr::col(Alias::new("id")).in_subquery(documents))
        .take();
    connection.execute(&update).await?;
    let ids: Vec<_> = ids.into_iter().map(|(id,)| id).collect();
    Ok(Event::documents_changed(connection, &ids).await?)
}

/// Gives a document the tags that a rule says. The rule can run again when
/// another change moves a tag at the same time.
pub(super) async fn change_tags(
    change: &mut Change<'_>,
    old: &Document,
    rule: impl Fn(&Tags) -> BTreeSet<i64>,
) -> Result<(), Error> {
    let connection = &mut *change.connection;
    let of_document = connection
        .system()
        .id_in_set(Kind::Tag.column("id"), &old.tags);
    let seen = change
        .actor
        .visible(Kind::Tag)
        .expr(Kind::Tag.column("id"))
        .and_where(of_document)
        .take();
    let seen: Vec<(i64,)> = connection.fetch_all(&seen).await?;
    let seen: BTreeSet<_> = seen.into_iter().map(|(id,)| id).collect();
    let current: BTreeSet<_> = old.tags.iter().copied().collect();
    let hidden = current.difference(&seen).copied().collect();
    let mut tags = Tags {
        tree: Tree::default(),
        current,
        hidden,
    };
    let (added, removed): (Vec<_>, Vec<_>) = loop {
        tags.tree = Tree::read(connection, existing::<Tag>(), Kind::Tag).await?;
        let new = rule(&tags);
        let added: Vec<_> = new.difference(&tags.current).copied().collect();
        // The tags that stay need no hold. Whoever moves or deletes one of them
        // locks all documents that have it, and so waits for this change.
        if hold_places(connection, &tags.tree, &added).await? {
            let removed = tags.current.difference(&new).copied();
            break (added, removed.collect());
        }
    };

    if !removed.is_empty() {
        let these = connection
            .system()
            .id_in_set(Expr::col(Alias::new("tag_id")), &removed);
        let delete = Query::delete()
            .from_table(Alias::new(TAGS))
            .and_where(Expr::col(Alias::new("document_id")).eq(old.id))
            .and_where(these)
            .take();
        connection.execute(&delete).await?;
    }
    if !added.is_empty() {
        let mut insert = Query::insert()
            .into_table(Alias::new(TAGS))
            .columns(["document_id", "tag_id"].map(Alias::new))
            .take();
        for tag in &added {
            insert.values_panic([old.id.into(), (*tag).into()]);
        }
        connection.execute(&insert).await?;
    }
    for (are_new, tags) in [(true, added), (false, removed)] {
        if tags.is_empty() {
            continue;
        }
        let tags = tag::labels(change.connection, &tags).await?;
        let names: Vec<_> = tags.iter().map(|tag| &*tag.name).collect();
        let changes = history::tags(are_new, &names);
        history::record(change, UPDATE, old.id, old.id, &changes).await?;
    }
    Ok(())
}

async fn inbox_tags(connection: &mut Connection) -> Result<Vec<i64>, Error> {
    let tags = existing::<Tag>()
        .expr(Kind::Tag.column("id"))
        .and_where(Kind::Tag.column("is_inbox_tag").eq(true))
        .take();
    let tags: Vec<(i64,)> = connection.fetch_all(&tags).await?;
    Ok(tags.into_iter().map(|(id,)| id).collect())
}

/// Keeps everybody from moving or deleting these tags until the end of the
/// transaction. The result is whether they still are where the tree has them.
/// A tag that is gone is an error later, when the document gets it.
async fn hold_places(
    connection: &mut Connection,
    tree: &Tree,
    tags: &[i64],
) -> Result<bool, Error> {
    if tags.is_empty() {
        return Ok(true);
    }
    let these = connection
        .system()
        .id_in_set(Expr::col(Alias::new("id")), tags);
    let lock = Query::select()
        .columns(["id", "parent_id"].map(Alias::new))
        .from(Alias::new("depaper_tags"))
        .and_where(these)
        .order_by(Alias::new("id"), Order::Asc)
        .lock(LockType::Update)
        .take();
    let held: Vec<(i64, Option<i64>)> = connection.fetch_all(&lock).await?;
    Ok(held
        .iter()
        .all(|(tag, parent)| tree.parent(*tag) == *parent))
}

impl Archive {
    /// Moves a document with all its versions to the trash. Nothing else of it
    /// changes.
    pub async fn move_to_trash(&self, actor: &Actor, id: i64) -> Result<(), Error> {
        repeated(|| async {
            let mut transaction = self.database().begin().await?;
            lock::<Document>(&mut transaction, id).await?;
            let access = Access::Delete;
            actor
                .require_all(&mut transaction, access, Kind::Document, &[id])
                .await?;
            let update = Query::update()
                .table(Alias::new("depaper_documents"))
                .value(Alias::new("deleted_at"), now())
                .and_where(Expr::col(Alias::new("id")).eq(id))
                .take();
            transaction.execute(&update).await?;
            let this = Query::select().expr(Expr::val(id)).take();
            search::update_later(&mut transaction, this).await?;
            let deleted = Event::DocumentsDeleted { ids: vec![id] };
            deleted.write(&mut transaction).await?;
            Ok(transaction.commit().await?)
        })
        .await?;
        self.ring();
        Ok(())
    }
}
