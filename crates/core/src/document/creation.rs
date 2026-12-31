use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::Arc;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query, SelectStatement};
use depaper_database::{Connection, PathColumn, folded, sort_key};
use depaper_storage::Identity;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;

use super::CustomValue;
use super::change::{
    DocumentInput, NumberProblem, change_document, move_into_trash, problem_of_number, write_text,
};
use super::custom_field::{self, Definition, Linked, NewValues, Values, hold_fields, read_fields};
use crate::history::UPDATE;
use crate::label::lock_these;
use crate::object::{Change, existing};
use crate::tree::Tree;
use crate::workflow::run::{self, Event, Subject};
use crate::{
    Access, Actor, Date, Error, Grants, Kind, SharingInput, Tag, history, moves, now, search,
    sharing,
};

/// A document with its first file. The caller has stored the files already.
#[derive(Clone, Debug)]
pub(crate) struct NewDocument {
    /// From `last_document_id`, and no document or version had it before.
    pub id: i64,
    pub title: String,
    pub created: Date,
    pub correspondent_id: Option<i64>,
    pub document_type_id: Option<i64>,
    pub storage_path_id: Option<i64>,
    pub archive_serial_number: Option<i64>,
    pub tags: Vec<i64>,
    /// Values in the form of the API, by the ID of the field.
    pub custom_fields: Vec<(i64, Value)>,
    pub grants: Grants,
    pub file: NewFile,
    pub owner: NewOwner,
    /// The workflows that ran for it already. What they did is in the other values.
    pub runs: Vec<(i64, Event)>,
    pub deliveries: Vec<run::Prepared>,
    pub suggestions: Vec<crate::configuration::automation::Request>,
    pub trash_after_suggestions: Option<crate::configuration::automation::Trash>,
    /// Whether `tags` has the inbox tags. A workflow can have removed them, and then they
    /// must not come back.
    pub has_inbox_tags: bool,
    pub goes_to_trash: bool,
    /// See [`Outcome::unanswered`](run::Outcome::unanswered).
    pub unanswered: usize,
}

/// Who gets a new document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NewOwner {
    /// The user whose task creates it.
    #[default]
    OfTask,
    /// A workflow has decided it. Without a user, everybody can see the document.
    Chosen(Option<i64>),
}

impl NewOwner {
    pub fn or(self, of_task: Option<i64>) -> Option<i64> {
        match self {
            Self::OfTask => of_task,
            Self::Chosen(owner) => owner,
        }
    }
}

impl NewDocument {
    /// A copy without the text, which can be long.
    pub fn without_text(&mut self) -> Self {
        let text = std::mem::take(&mut self.file.text);
        let copy = self.clone();
        self.file.text = text;
        copy
    }

    /// Forgets everything since [`Self::without_text`].
    pub fn go_back_to(&mut self, before: &Self) {
        let text = std::mem::take(&mut self.file.text);
        *self = before.clone();
        self.file.text = text;
    }

    /// The document as the workflows see it, with the inbox tags.
    pub async fn subject(
        &self,
        connection: &mut Connection,
        owner: Option<i64>,
    ) -> Result<Subject, Error> {
        let mut tags = existing_of(connection, Kind::Tag, &self.tags).await?;
        if !self.has_inbox_tags {
            tags.extend(inbox_tags_for(connection, owner).await?);
        }
        let tree = Actor::system().visible(Kind::Tag);
        let tree = Tree::read(connection, tree, Kind::Tag).await?;
        let mut subject = Subject {
            correspondent: self.correspondent_id,
            document_type: self.document_type_id,
            storage_path: self.storage_path_id,
            fields: read_values(connection, &self.custom_fields).await?,
            owner,
            grants: self.grants.clone(),
            ..Subject::default()
        };
        subject.add_tags(&tree, &tags);
        Ok(subject)
    }

    /// Takes over what the workflows have made of [`Self::subject`].
    pub fn become_subject(&mut self, subject: Subject, owner: Option<i64>) {
        self.correspondent_id = subject.correspondent;
        self.document_type_id = subject.document_type;
        self.storage_path_id = subject.storage_path;
        self.tags = subject.tags;
        self.has_inbox_tags = true;
        self.custom_fields = in_api_form(subject.fields);
        self.grants = subject.grants;
        if subject.owner != owner {
            self.owner = NewOwner::Chosen(subject.owner);
        }
    }
}

/// The values of custom fields, without the fields that are gone. A value that does not fit
/// any more is none.
pub(crate) async fn read_values(
    connection: &mut Connection,
    values: &[(i64, Value)],
) -> Result<Vec<(i64, Option<CustomValue>)>, Error> {
    let ids: Vec<_> = values.iter().map(|(id, _)| *id).collect();
    let fields = read_fields(connection, &ids).await?;
    let values = values.iter().filter_map(|(id, value)| {
        let value = fields.get(id)?.read(value).unwrap_or_default();
        Some((*id, value))
    });
    Ok(values.collect())
}

/// The opposite of [`read_values`].
pub(crate) fn in_api_form(values: Vec<(i64, Option<CustomValue>)>) -> Vec<(i64, Value)> {
    let values = values.into_iter();
    let values = values.map(|(id, value)| (id, value.map_or(Value::Null, |value| value.json())));
    values.collect()
}

#[derive(Clone, Debug)]
pub(crate) struct NewFile {
    /// The place of the original, unless it is the usual one for its number.
    pub path: Option<String>,
    pub mime_type: String,
    pub checksum: String,
    pub original_name: String,
    pub page_count: Option<i32>,
    /// For a mail: which pages its rule wants, see [`mail_layout`](crate::import::mail_layout).
    pub mail_layout: Option<i32>,
    pub archive: Option<ArchiveCopy>,
    /// After a way back, they show whether paperless-ngx has put other files
    /// there.
    pub notes: FileNotes,
    pub barcodes: Vec<depaper_processing::PageCode>,
    pub text: String,
    /// Only during the final transaction, after workflows and file naming.
    pub saved_text: Option<(Arc<File>, usize)>,
}

impl NewFile {
    /// Every retry reads the same bytes from the same open file. It has no
    /// name, and a short read must fail the transaction.
    pub async fn content(&self) -> Result<Cow<'_, str>, depaper_processing::Error> {
        let Some((file, length)) = self.saved_text.clone() else {
            return Ok(Cow::Borrowed(&self.text));
        };
        let text = crate::import::blocking(move || {
            let mut bytes = vec![0; length];
            file.read_exact_at(&mut bytes, 0)?;
            String::from_utf8(bytes).map_err(|_| std::io::Error::other("invalid temporary text"))
        })
        .await?;
        Ok(Cow::Owned(text))
    }
}

/// What tells whether the files are still the right ones, beside the checksums
/// that a document has.
#[derive(Clone, Debug, Default)]
pub(crate) struct FileNotes {
    pub original: Option<Identity>,
    pub archive: Option<Identity>,
    pub thumbnail: Option<Identity>,
    pub thumbnail_checksum: Option<String>,
}

/// The archive file, which has a name of its own in the database.
#[derive(Clone, Debug)]
pub(crate) struct ArchiveCopy {
    pub path: String,
    pub checksum: String,
}

/// Creates a document in the transaction of the caller, with all rules. An
/// object that the values name can be gone since the check of the values. The
/// document is more important than this value, so the value is left out, and
/// the log has a warning.
///
/// The history gets several entries, as in an installation of the reference:
/// one for the creation, and more for what the document got beyond its file.
///
/// Nothing happens if there is a problem with the archive serial number. Only
/// this check needs `reader`, who gets to know the reason.
pub(crate) async fn create_document(
    change: &mut Change<'_>,
    new: &NewDocument,
    owner: Option<i64>,
    reader: &Actor,
) -> Result<Result<(), NumberProblem>, Error> {
    if let Some(number) = new.archive_serial_number
        && let Some(problem) = problem_of_number(change.connection, reader, number).await?
    {
        return Ok(Err(problem));
    }
    let mut references = [
        ("correspondent", Kind::Correspondent, new.correspondent_id),
        ("document_type", Kind::DocumentType, new.document_type_id),
        ("storage_path", Kind::StoragePath, new.storage_path_id),
    ];
    for (_, kind, id) in &mut references {
        let found = existing_of(change.connection, *kind, id.as_slice()).await?;
        *id = found.first().copied();
    }
    let added_at = now();
    insert_rows(
        change.connection,
        new,
        owner,
        &references.map(|(.., id)| id),
        added_at,
    )
    .await?;

    let file = &new.file;
    let creation = [
        ("id", new.id.to_string()),
        ("title", new.title.clone()),
        ("created", new.created.to_string()),
        ("added", time_in_words(added_at)),
        ("checksum", file.checksum.clone()),
        ("mime_type", file.mime_type.clone()),
        ("original_filename", file.original_name.clone()),
        ("page_count", in_words(file.page_count.map(Into::into))),
    ];
    if change.keeps_history {
        let content = file.content().await.map_err(Error::Processing)?;
        history::creation(change, new.id, &creation, content).await?;
    }

    add_tags(change, new.id, &new.tags).await?;
    let fields: Vec<_> = new.custom_fields.iter().map(|(id, _)| *id).collect();
    let fields = hold_fields(change.connection, &fields).await?;
    let fields = custom_fields(change.connection, new, &fields).await?;
    let values = NewValues {
        document: new.id,
        old: &[],
        new: fields,
    };
    custom_field::write(change, &[values], &BTreeMap::new()).await?;
    let mut values = references.map(|(name, _, id)| (name, id)).to_vec();
    values.push(("archive_serial_number", new.archive_serial_number));
    values.push(("owner", owner));
    let values = values.into_iter().filter(|(_, value)| value.is_some());
    let values = from_nothing(values.map(|(name, value)| (name, in_words(value))));
    if values.as_object().is_some_and(|values| !values.is_empty()) {
        history::record(change, UPDATE, new.id, new.id, &values).await?;
    }
    if !new.has_inbox_tags {
        let inbox = inbox_tags_for(change.connection, owner).await?;
        add_tags(change, new.id, &inbox).await?;
    }
    if new.grants != Grants::default() {
        sharing::copy(change.connection, Kind::Document, new.id, &new.grants).await?;
    }

    // The files got their names before this transaction. Since then, a label can
    // be gone, and a storage path can have another template.
    moves::mark(change.connection, &[new.id]).await?;
    let this = Query::select().expr(Expr::val(new.id)).take();
    search::update_later(change.connection, this).await?;
    run::store(change.connection, new.id, &new.runs).await?;
    let queued = run::enqueue(change, Some(new.id), &new.deliveries).await?;
    let trash = new.goes_to_trash && queued;
    let pending = crate::configuration::automation::enqueue(
        change.connection,
        new.id,
        &new.suggestions,
        new.trash_after_suggestions.as_ref().filter(|_| trash),
    )
    .await?;
    if trash && !pending {
        move_into_trash(change.connection, &[new.id]).await?;
    }
    Ok(Ok(()))
}

async fn insert_rows(
    connection: &mut Connection,
    new: &NewDocument,
    owner: Option<i64>,
    [correspondent, document_type, storage_path]: &[Option<i64>; 3],
    added_at: i64,
) -> Result<(), Error> {
    let document: [(&str, Expr); 14] = [
        ("id", new.id.into()),
        ("title", new.title.as_str().into()),
        ("title_fold", folded(&new.title).into()),
        ("title_sort", sort_key(&new.title).into()),
        ("created", new.created.into()),
        ("added_at", added_at.into()),
        ("modified_at", added_at.into()),
        ("correspondent_id", (*correspondent).into()),
        ("document_type_id", (*document_type).into()),
        ("storage_path_id", (*storage_path).into()),
        ("owner_id", owner.into()),
        ("archive_serial_number", new.archive_serial_number.into()),
        ("current_file_id", new.id.into()),
        ("last_version_number", 0.into()),
    ];
    insert(connection, "depaper_documents", document).await?;
    insert_file(connection, (new.id, new.id, 0), None, &new.file, added_at).await
}

/// Writes everything about one file of a document. The place is its ID, the ID
/// of its document, and the number of the version, which is 0 for the first
/// file.
pub(super) async fn insert_file(
    connection: &mut Connection,
    (id, document, number): (i64, i64, i32),
    label: Option<&str>,
    file: &NewFile,
    added_at: i64,
) -> Result<(), Error> {
    let archive = file.archive.as_ref();
    let row: [(&str, Expr); 13] = [
        ("id", id.into()),
        ("document_id", document.into()),
        ("version_number", number.into()),
        ("version_label", label.into()),
        ("added_at", added_at.into()),
        ("mime_type", file.mime_type.as_str().into()),
        ("checksum", file.checksum.as_str().into()),
        ("page_count", file.page_count.into()),
        ("mail_layout", file.mail_layout.into()),
        ("original_name", file.original_name.as_str().into()),
        ("original_name_fold", folded(&file.original_name).into()),
        (
            "archive_checksum",
            archive.map(|copy| copy.checksum.as_str()).into(),
        ),
        ("has_own_thumbnail", true.into()),
    ];
    let archive_path = archive.map(|copy| copy.path.as_str());
    let paths = [
        PathColumn::Original.values(file.path.as_deref()),
        PathColumn::Archive.values(archive_path),
    ];
    let paths = paths.into_iter().flatten();
    let paths = paths.map(|(column, value)| (column, value.into()));
    insert(
        connection,
        "depaper_document_files",
        row.into_iter().chain(paths),
    )
    .await?;
    let notes = &file.notes;
    let text = |identity: &Option<Identity>| identity.as_ref().map(|i| i.as_str().to_owned());
    let identities: [(&str, Expr); 5] = [
        ("file_id", id.into()),
        ("original", text(&notes.original).into()),
        ("archive", text(&notes.archive).into()),
        ("thumbnail", text(&notes.thumbnail).into()),
        (
            "thumbnail_checksum",
            notes.thumbnail_checksum.clone().into(),
        ),
    ];
    insert(connection, "depaper_file_identities", identities).await?;
    write_barcodes(connection, id, &file.barcodes).await?;
    let text = file.content().await.map_err(Error::Processing)?;
    write_text(connection, id, false, text).await
}

/// The caller holds the file in the same transaction as its text.
pub(super) async fn write_barcodes(
    connection: &mut Connection,
    file: i64,
    codes: &[depaper_processing::PageCode],
) -> Result<(), Error> {
    for (position, code) in (0_i32..).zip(codes) {
        let row = [
            ("file_id", file.into()),
            ("position", position.into()),
            ("page", code.page.into()),
            ("value", code.value.as_str().into()),
            ("format", code.format.as_str().into()),
        ];
        insert(connection, "depaper_document_barcodes", row).await?;
    }
    Ok(())
}

async fn insert(
    connection: &mut Connection,
    table: &'static str,
    values: impl IntoIterator<Item = (&'static str, Expr)>,
) -> Result<(), Error> {
    let (columns, values): (Vec<_>, Vec<_>) = values.into_iter().unzip();
    let insert = Query::insert()
        .into_table(Alias::new(table))
        .columns(columns.into_iter().map(Alias::new))
        .values_panic(values)
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

/// The values that a document has at once, as a change from no value.
fn from_nothing<'a>(values: impl IntoIterator<Item = (&'a str, String)>) -> Value {
    let values = values.into_iter();
    let values = values.map(|(name, value)| (name.to_owned(), json!(["None", value])));
    Value::Object(values.collect::<Map<_, _>>())
}

fn in_words(number: Option<i64>) -> String {
    number.map_or_else(|| "None".into(), |number| number.to_string())
}

/// A time as the entries of an old installation have it.
fn time_in_words(time: i64) -> String {
    let nanoseconds = i128::from(time) * 1000;
    let Ok(time) = OffsetDateTime::from_unix_timestamp_nanos(nanoseconds) else {
        return "None".into();
    };
    let (hour, minute, second, micro) = time.time().as_hms_micro();
    let date = time.date();
    format!("{date} {hour:02}:{minute:02}:{second:02}.{micro:06}+00:00")
}

/// The objects of these that are still there, in the order of the list.
async fn existing_of(
    connection: &mut Connection,
    kind: Kind,
    ids: &[i64],
) -> Result<Vec<i64>, Error> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let these = connection.system().id_in_set(kind.column("id"), ids);
    let found = Actor::system()
        .visible(kind)
        .expr(kind.column("id"))
        .and_where(these)
        .take();
    let found = id_set(connection, &found).await?;
    for id in ids.iter().filter(|id| !found.contains(id)) {
        let kind = kind.in_words();
        tracing::warn!("the {kind} {id} is gone, so the new document does not get it");
    }
    let found = ids.iter().copied().filter(|id| found.contains(id));
    Ok(found.collect())
}

async fn id_set(
    connection: &mut Connection,
    query: &SelectStatement,
) -> Result<BTreeSet<i64>, Error> {
    let ids: Vec<(i64,)> = connection.fetch_all(query).await?;
    Ok(ids.into_iter().map(|(id,)| id).collect())
}

/// Whose view decides which labels a new document gets by itself: the one of its owner.
/// A document without an owner can get all of them, and one of an account that is turned
/// off gets none.
pub(crate) async fn viewer_of_new(
    connection: &mut Connection,
    owner: Option<i64>,
) -> Result<Option<Actor>, Error> {
    match owner {
        None => Ok(Some(Actor::system())),
        Some(owner) => Actor::of_user(connection, owner).await,
    }
}

/// The inbox tags that the owner of the document can see. A document without an
/// owner gets all of them.
pub(super) async fn inbox_tags_for(
    connection: &mut Connection,
    owner: Option<i64>,
) -> Result<Vec<i64>, Error> {
    let Some(actor) = viewer_of_new(connection, owner).await? else {
        return Ok(Vec::new());
    };
    // Without the permission to view tags, the owner still gets the tag on the
    // document, as with the reference. Only the rights for the tag count.
    let tags = existing::<Tag>()
        .cond_where(actor.condition(Access::See, Kind::Tag))
        .expr(Kind::Tag.column("id"))
        .and_where(Kind::Tag.column("is_inbox_tag").eq(true))
        .take();
    Ok(id_set(connection, &tags).await?.into_iter().collect())
}

/// Adds tags with the ones above them, by the rules for a change.
async fn add_tags(change: &mut Change<'_>, document: i64, wanted: &[i64]) -> Result<(), Error> {
    let current = Query::select()
        .column(Alias::new("tag_id"))
        .from(Alias::new("depaper_document_tags"))
        .and_where(Expr::col(Alias::new("document_id")).eq(document))
        .take();
    let current = id_set(change.connection, &current).await?;
    loop {
        let wanted = existing_of(change.connection, Kind::Tag, wanted).await?;
        if wanted.iter().all(|tag| current.contains(tag)) {
            return Ok(());
        }
        let input = DocumentInput {
            tags: Some(current.iter().copied().chain(wanted).collect()),
            ..Default::default()
        };
        let (input, sharing) = ((&input, &Linked::default()), SharingInput::default());
        match change_document(change, document, None, input, &sharing, None).await {
            // A tag is gone since the last line. Nothing is written yet.
            Err(Error::Invalid(_)) => {}
            result => return result,
        }
    }
}

/// The fields of the new document. What is gone since the upload is left out.
async fn custom_fields<'a>(
    connection: &mut Connection,
    new: &NewDocument,
    known: &'a BTreeMap<i64, Definition>,
) -> Result<Values<'a, 'static>, Error> {
    // All other ends of the links, in the order of their IDs.
    let values = new.custom_fields.iter();
    let linked = Linked::in_values(values.map(|(field, value)| (*field, value)));
    let linked: Vec<_> = linked.by(known).into_iter().collect();
    lock_these(connection, &linked).await?;
    let mut fields = Values::new();
    for (id, value) in &new.custom_fields {
        let Some(field) = known.get(id) else {
            tracing::warn!("the custom field {id} is gone, so the new document does not get it");
            continue;
        };
        let value = field.read(value).unwrap_or_else(|problem| {
            tracing::warn!("a new document gets a custom field without its value: {problem}");
            None
        });
        let value = match value {
            Some(CustomValue::Documents(linked)) => {
                let linked = existing_of(connection, Kind::Document, &linked).await?;
                Some(CustomValue::Documents(linked))
            }
            value => value,
        };
        // The last value counts.
        fields.retain(|(other, _)| other.id != *id);
        fields.push((field, value.map(Cow::Owned)));
    }
    Ok(fields)
}
