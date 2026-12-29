use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Func, Query, SelectStatement};
use depaper_database::{Connection, System, folded, sort_key};
use depaper_texts::Text as Message;
use serde_json::{Map, Value};

use super::custom_field::{self, Linked, NewValues, Values};
use super::parts::{self, FILES, TAGS};
use super::tags::{TagInput, Tags};
use super::{Document, DocumentDetails, Text};
use crate::history::{NOTHING, UPDATE};
use crate::live::Event;
use crate::object::{
    Change, existing, lock, lock_rows, new_owner, one, repeated, to_change, visible, written,
};
use crate::tree::Tree;
use crate::workflow::run::start_later;
use crate::{
    Access, Action, Actor, Archive, Date, Error, Found, Kind, Opened, Problems, Reading, Right,
    SharingDetails, SharingInput, Tag, Written, history, label, moves, now, search, sharing,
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
    /// Only these tags may disappear, including tags below a removed one.
    pub expected_removed_tags: Option<BTreeSet<i64>>,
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
        let reading = Reading {
            actor: self.actor,
            order: &[],
            sharing: SharingDetails {
                grants: true,
                access: with_access,
            },
            details,
        };
        let change = || self.try_to_change(id, (input, &linked), sharing, &reading);
        let changed = repeated(change).await?;
        // The files follow the change, and this is a part of the answer.
        self.archive.follow_names(vec![id]).await;
        let Written::Shown(shown) = &changed else {
            return Ok(changed);
        };
        let known = shown.object.modified_at;
        // They can also move because of another change that came just before.
        let again = async {
            let mut connection = self.archive.database().connection().await?;
            if modified_at(&mut connection, id).await? == Some(known) {
                return Ok(None);
            }
            // A workflow or another editor can have made the document private while
            // the files moved. Only the original write may show it one last time.
            let rows = visible::<Document>(self.actor);
            let again = one(&mut connection, &reading, id, rows).await?;
            Ok::<_, Error>(Some(Written::Shown(again)))
        };
        // The change is final, so a problem is no error for the client: somebody
        // has moved the document to the trash, or the database is busy.
        let again = again.await.ok().flatten();
        Ok(again.unwrap_or(changed))
    }

    async fn try_to_change(
        &self,
        id: i64,
        input: (&DocumentInput, &Linked),
        sharing: &SharingInput,
        reading: &Reading<'_, Document>,
    ) -> Result<Written<Document>, Error> {
        let mut transaction = self.archive.database().begin().await?;
        let mut change = self.archive.change(&mut transaction, self.actor);
        let version = reading.details.version;
        change_document(&mut change, id, version, input, sharing, None).await?;
        // Also if nothing is different: somebody has saved the document.
        let this = these(change.connection.system(), &[id]);
        start_later(change.connection, this).await?;
        Event::documents_changed(change.connection, &[id]).await?;
        let written = written(&mut transaction, reading, id).await?;
        transaction.commit().await?;
        self.archive.ring();
        Ok(written)
    }
}

/// The time of the last change or move. A document that is gone has none.
pub(crate) async fn modified_at(
    connection: &mut Connection,
    id: i64,
) -> Result<Option<i64>, Error> {
    let time = Query::select()
        .column(Alias::new("modified_at"))
        .from(Alias::new(Kind::Document.place().table))
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .take();
    let time: Option<(i64,)> = connection.fetch_optional(&time).await?;
    Ok(time.map(|(time,)| time))
}

/// Changes a document like [`change_document`], in a transaction that has locked no other
/// document.
pub(crate) async fn change_whole(
    change: &mut Change<'_>,
    id: i64,
    input: &DocumentInput,
    sharing: &SharingInput,
) -> Result<(), Error> {
    let list = input.custom_fields.iter().flatten();
    let linked = Linked::in_values(list.map(|(field, value)| (*field, value)));
    change_document(change, id, None, (input, &linked), sharing, None).await
}

/// Keep the user's rights and history. Only values produced by the chosen
/// template may add a field that the user cannot pick from the field list.
pub(crate) async fn change_from_form(
    change: &mut Change<'_>,
    id: i64,
    input: &DocumentInput,
    recognized: &crate::OcrValues,
) -> Result<(), Error> {
    let list = input.custom_fields.iter().flatten();
    let linked = Linked::in_values(list.map(|(field, value)| (*field, value)));
    change_document(
        change,
        id,
        None,
        (input, &linked),
        &SharingInput::default(),
        Some(recognized),
    )
    .await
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
    recognized: Option<&crate::OcrValues>,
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
    if let Some(time) = input
        .unchanged_since
        .filter(|time| *time != old.modified_at)
        && !moves::is_only_moved(change.connection, id, time).await?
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
        let read = custom_field::read_list(
            connection,
            actor,
            &old,
            list,
            &fields,
            recognized,
            &mut problems,
        );
        custom_fields = read.await?;
    }
    problems.into_result(())?;
    let custom_fields = [NewValues {
        document: id,
        old: &old.custom_fields,
        new: custom_fields,
    }];
    custom_field::check_new_links(change.connection, actor, &custom_fields).await?;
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
            values.set(name, &id_in_words(old), &id_in_words(new));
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
            write_text(
                change.connection,
                file,
                old.is_some(),
                Cow::Borrowed(content),
            )
            .await?;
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
        let tags = TagInput::List(list, &unwanted);
        change_tags(change, &[&old], tags, input.expected_removed_tags.as_ref()).await?;
    }
    if list.is_some() {
        custom_field::write(change, &custom_fields, &fields).await?;
    }
    if let Some(grants) = &sharing.grants {
        sharing::write(change.connection, Kind::Document, id, grants).await?;
    }
    moves::mark(change.connection, &[id]).await?;
    let this = Query::select().expr(Expr::val(id)).take();
    search::update_later(change.connection, this).await
}

/// The ID of another object in the history.
pub(super) fn id_in_words(id: Option<i64>) -> String {
    id.map_or_else(|| NOTHING.into(), |id| id.to_string())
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
    let mut problems = sharing::check(connection, sharing, ["owner", "set_permissions"]).await?;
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

/// Writes the text of a file and its length. No other code writes a text.
pub(super) async fn write_text(
    connection: &mut Connection,
    file: i64,
    exists: bool,
    content: Cow<'_, str>,
) -> Result<(), Error> {
    let count = i64::try_from(content.chars().count()).unwrap_or(i64::MAX);
    let length = Query::update()
        .table(Alias::new(FILES))
        .value(Alias::new("character_count"), count)
        .and_where(Expr::col(Alias::new("id")).eq(file))
        .take();
    connection.execute(&length).await?;
    let table = Alias::new("depaper_document_texts");
    let columns = ["content", "content_fold"].map(Alias::new);
    // Both statements belong to the same transaction. Keep a single write
    // for ordinary texts. For books, bind only one large column at a time.
    let separate = content.len() > 1 << 20;
    let search = if separate {
        String::new()
    } else {
        folded(&content)
    };
    let values: [Expr; 2] = [content.as_ref().into(), search.into()];
    if exists {
        let update = Query::update()
            .table(table)
            .values(columns.into_iter().zip(values))
            .and_where(Expr::col(Alias::new("file_id")).eq(file))
            .take();
        connection.execute_owned(update).await?;
    } else {
        let [content, folded] = values;
        let insert = Query::insert()
            .into_table(table)
            .columns(["file_id", "content", "content_fold"].map(Alias::new))
            .values_panic([file.into(), content, folded])
            .take();
        connection.execute_owned(insert).await?;
    }
    if separate {
        // SQLite's lower agrees with our folding for ASCII only.
        let search: Expr = if connection.system() == System::Sqlite && content.is_ascii() {
            Func::lower(Expr::col(Alias::new("content"))).into()
        } else {
            let search = folded(&content);
            // Keep the MariaDB packet check of the combined write.
            connection
                .check_write_size(content.len() + search.len() + 64)
                .await?;
            search.into()
        };
        drop(content);
        let update = Query::update()
            .table(Alias::new("depaper_document_texts"))
            .value(Alias::new("content_fold"), search)
            .and_where(Expr::col(Alias::new("file_id")).eq(file))
            .take();
        connection.execute_owned(update).await?;
    }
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
/// hear of it. Somebody looks at the names of their files after the commit. The
/// query has their IDs in its only column.
pub(crate) async fn touch(
    connection: &mut Connection,
    documents: SelectStatement,
) -> Result<(), Error> {
    let ids: Vec<(i64,)> = connection.fetch_all(&documents).await?;
    let ids: Vec<_> = ids.into_iter().map(|(id,)| id).collect();
    let id = Expr::col(Alias::new("id"));
    let update = Query::update()
        .table(Alias::new(Kind::Document.place().table))
        .value(Alias::new("modified_at"), now())
        .and_where(connection.system().id_in_set(id, &ids))
        .take();
    connection.execute(&update).await?;
    moves::mark(connection, &ids).await?;
    Ok(Event::documents_changed(connection, &ids).await?)
}

/// The caller has locked the documents and checked the rights.
pub(crate) async fn move_into_trash(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<(), Error> {
    let id = Expr::col(Alias::new("id"));
    let update = Query::update()
        .table(Alias::new(Kind::Document.place().table))
        .value(Alias::new("deleted_at"), now())
        .and_where(connection.system().id_in_set(id, documents))
        .take();
    connection.execute(&update).await?;
    let these = these(connection.system(), documents);
    search::update_later(connection, these).await?;
    let ids = documents.to_vec();
    Ok(Event::DocumentsDeleted { ids }.write(connection).await?)
}

/// How many rows of the table between documents and tags one statement writes.
const TAGS_AT_ONCE: usize = 5000;

/// Gives each of these documents the tags that the input says. It returns the
/// documents that have other tags now.
pub(super) async fn change_tags(
    change: &mut Change<'_>,
    documents: &[&Document],
    input: TagInput<'_>,
    expected_removed: Option<&BTreeSet<i64>>,
) -> Result<BTreeSet<i64>, Error> {
    let connection = &mut *change.connection;
    let all: BTreeSet<_> = documents
        .iter()
        .flat_map(|document| &document.tags)
        .collect();
    let all: Vec<_> = all.into_iter().copied().collect();
    let of_documents = connection.system().id_in_set(Kind::Tag.column("id"), &all);
    let seen = change
        .actor
        .visible(Kind::Tag)
        .expr(Kind::Tag.column("id"))
        .and_where(of_documents)
        .take();
    let seen: Vec<(i64,)> = connection.fetch_all(&seen).await?;
    let seen: BTreeSet<_> = seen.into_iter().map(|(id,)| id).collect();

    let changes: Vec<TagChange> = loop {
        let tree = Tree::read(connection, existing::<Tag>(), Kind::Tag).await?;
        // Another change can move a tag at the same time. Then this runs again.
        let rule = input.in_tree(&tree);
        let changes = documents.iter().map(|document| {
            let current: BTreeSet<_> = document.tags.iter().copied().collect();
            let tags = Tags {
                tree: &tree,
                hidden: current.difference(&seen).copied().collect(),
                current,
            };
            let new = rule.after(&tags);
            TagChange {
                document: document.id,
                added: new.difference(&tags.current).copied().collect(),
                removed: tags.current.difference(&new).copied().collect(),
            }
        });
        let changes: Vec<_> = changes.collect();
        let added: BTreeSet<_> = changes.iter().flat_map(|change| &change.added).collect();
        let added: Vec<_> = added.into_iter().copied().collect();
        // The tags that stay need no hold. Whoever moves or deletes one of them
        // locks all documents that have it, and so waits for this change.
        if hold_places(connection, &tree, &added).await? {
            break changes;
        }
    };

    let mut losers: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for TagChange {
        document, removed, ..
    } in &changes
    {
        for tag in removed {
            losers.entry(*tag).or_default().push(*document);
        }
    }
    // The documents are locked and the tree has been checked. A queued
    // task may now see a different tree than the request that started it.
    if let Some(expected) = expected_removed
        && losers.keys().any(|id| !expected.contains(id))
    {
        return Err(Error::ChangedMeanwhile);
    }
    for (tag, documents) in &losers {
        let of_these = connection
            .system()
            .id_in_set(Expr::col(Alias::new("document_id")), documents);
        let delete = Query::delete()
            .from_table(Alias::new(TAGS))
            .and_where(Expr::col(Alias::new("tag_id")).eq(*tag))
            .and_where(of_these)
            .take();
        connection.execute(&delete).await?;
    }
    let new_rows = changes.iter();
    let new_rows = new_rows.flat_map(
        |TagChange {
             document, added, ..
         }| { added.iter().map(|tag| (*document, *tag)) },
    );
    let new_rows: Vec<_> = new_rows.collect();
    for rows in new_rows.chunks(TAGS_AT_ONCE) {
        let mut insert = Query::insert()
            .into_table(Alias::new(TAGS))
            .columns(["document_id", "tag_id"].map(Alias::new))
            .take();
        for (document, tag) in rows {
            insert.values_panic([(*document).into(), (*tag).into()]);
        }
        connection.execute(&insert).await?;
    }
    record_tags(change, &changes).await?;
    let changed = changes.iter().filter(|change| change.is_one());
    Ok(changed.map(|change| change.document).collect())
}

/// The tags that a document gets and loses.
struct TagChange {
    document: i64,
    added: Vec<i64>,
    removed: Vec<i64>,
}

impl TagChange {
    fn is_one(&self) -> bool {
        !self.added.is_empty() || !self.removed.is_empty()
    }

    /// The new tags and the lost ones.
    fn both(&self) -> [(bool, &[i64]); 2] {
        [(true, &self.added), (false, &self.removed)]
    }
}

async fn record_tags(change: &mut Change<'_>, changes: &[TagChange]) -> Result<(), Error> {
    let named: BTreeSet<_> = changes
        .iter()
        .flat_map(TagChange::both)
        .flat_map(|(_, tags)| tags)
        .copied()
        .collect();
    let named: Vec<_> = named.into_iter().collect();
    // They follow their names, and so do the tags of an entry.
    let labels = label::read(change.connection, Kind::Tag, &named).await?;
    let mut known = BTreeMap::new();
    let mut entries = Vec::new();
    for change in changes {
        for both in change.both() {
            let (are_new, tags) = both;
            if tags.is_empty() {
                continue;
            }
            // Most documents have the same change.
            known.entry(both).or_insert_with(|| {
                let of_this: BTreeSet<_> = tags.iter().collect();
                let labels = labels.iter().filter(|label| of_this.contains(&label.id));
                history::tags(are_new, &labels.collect::<Vec<_>>())
            });
            entries.push((change.document, both));
        }
    }
    let mut history = history::Entries::default();
    for (document, tags) in entries {
        let entry = history::Entry {
            action: UPDATE,
            document,
            changes: known[&tags].clone(),
        };
        history.add(change, entry).await?;
    }
    history.finish(change).await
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
    let rows = Query::select()
        .columns(["id", "parent_id"].map(Alias::new))
        .from(Alias::new("depaper_tags"))
        .take();
    let held: Vec<(i64, Option<i64>)> = lock_rows(connection, &rows, tags).await?;
    Ok(held
        .iter()
        .all(|(tag, parent)| tree.parent(*tag) == *parent))
}

impl Archive {
    /// Move the later documents of matching pairs to the trash only if
    /// both sides of every pair are still current. Never remove the whole set.
    pub async fn trash_compared(
        &self,
        actor: &Actor,
        compared: &BTreeMap<i64, (i64, &str)>,
        remove: &BTreeSet<i64>,
    ) -> Result<bool, Error> {
        if remove.is_empty()
            || remove.len() >= compared.len()
            || !remove.iter().all(|id| compared.contains_key(id))
        {
            return Ok(false);
        }
        let ids: Vec<_> = compared.keys().copied().collect();
        let remove: Vec<_> = remove.iter().copied().collect();
        let mut transaction = self.database().begin().await?;
        let rows = Query::select()
            .columns(["id", "modified_at", "current_file_id"].map(Alias::new))
            .from(Alias::new(Kind::Document.place().table))
            .and_where(Expr::col(Alias::new("deleted_at")).is_null())
            .take();
        let now: Vec<(i64, i64, i64)> = lock_rows(&mut transaction, &rows, &ids).await?;
        if now.len() != compared.len() {
            return Ok(false);
        }
        actor
            .require_all(&mut transaction, Access::See, Kind::Document, &ids)
            .await?;
        // A new recognition can change the text without changing modified_at.
        for batch in now.chunks(16) {
            let files: Vec<_> = batch.iter().map(|row| row.2).collect();
            let texts = parts::texts(&mut transaction, Text::All, &files).await?;
            for &(id, modified, file) in batch {
                let Some(content) = texts.get(&file) else {
                    return Ok(false);
                };
                if compared.get(&id) != Some(&(modified, content.as_str())) {
                    return Ok(false);
                }
            }
        }
        actor
            .require_all(&mut transaction, Access::Delete, Kind::Document, &remove)
            .await?;
        move_into_trash(&mut transaction, &remove).await?;
        transaction.commit().await?;
        self.ring();
        Ok(true)
    }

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
            move_into_trash(&mut transaction, &[id]).await?;
            Ok(transaction.commit().await?)
        })
        .await?;
        self.ring();
        Ok(())
    }
}
