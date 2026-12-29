//! What belongs to a document and is in tables of its own.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{
    Alias, Condition, Expr, ExprTrait, Func, Order, Query, SelectStatement,
};
use depaper_database::{Connection, FromRow};

use super::{Document, Text};
use crate::access::column;
use crate::{Access, Action, Actor, Archive, Date, Error, Kind, Reading, Right};

pub(crate) const FILES: &str = "depaper_document_files";
pub(crate) const TAGS: &str = "depaper_document_tags";
pub(crate) const NOTES: &str = "depaper_notes";
const USERS: &str = "depaper_users";
pub(crate) const VALUES: &str = "depaper_custom_field_values";
pub(crate) const FIELDS: &str = "depaper_custom_fields";

/// One file of a document: the first one, or a newer version of it.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Version {
    pub id: i64,
    pub document_id: i64,
    /// 0 for the first file.
    pub version_number: i32,
    pub version_label: Option<String>,
    pub added_at: i64,
    pub mime_type: String,
    /// SHA-256 of the original.
    pub checksum: String,
    pub page_count: Option<i32>,
    /// The name of the file at the upload.
    pub original_name: Option<String>,
    /// The place of the archive file, if there is one.
    pub archive_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: i64,
    pub content: String,
    /// `plain` or `markdown`
    pub format: String,
    pub created_at: i64,
    /// Nothing if the account is gone, or if the reader may not see it.
    pub author: Option<NoteAuthor>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteAuthor {
    pub id: i64,
    pub username: String,
    /// The first and the last name, for readers who may see users.
    pub names: Option<[String; 2]>,
}

/// A custom field of a document, perhaps without a value.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldValue {
    pub field_id: i64,
    pub value: Option<CustomValue>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CustomValue {
    /// A text, a link, an amount, or the ID of a choice.
    Text(String),
    Date(Date),
    Boolean(bool),
    Integer(i64),
    Number(f64),
    Documents(Vec<i64>),
}

/// Another document with the same first file.
#[derive(Clone, Debug, PartialEq, Eq, FromRow)]
pub struct Duplicate {
    pub id: i64,
    pub title: String,
    pub deleted_at: Option<i64>,
}

/// Fills in the other parts of these documents.
///
/// Each query sees what was saved until then, and somebody can add or delete a
/// version after the first one. So everything that depends on a version belongs to
/// the newest one of the list that is read here, and not to the one of the row.
pub(super) async fn complete(
    connection: &mut Connection,
    reading: &Reading<'_, Document>,
    documents: &mut [Document],
) -> Result<(), Error> {
    let ids: Vec<_> = documents.iter().map(|document| document.id).collect();
    let mut versions = versions(connection, &ids).await?;
    let mut tags = tags(connection, &ids).await?;
    let mut notes = notes(connection, reading.actor, &ids).await?;
    let mut fields = custom_fields(connection, &ids).await?;
    let names = correspondents(connection, reading.actor, documents).await?;
    let details = &reading.details;
    let mut copies = if details.duplicates && !ids.is_empty() {
        duplicates(connection, reading.actor, &ids).await?
    } else {
        BTreeMap::new()
    };
    let mut files = Vec::new();
    for document in &mut *documents {
        let id = document.id;
        let correspondent = document.correspondent_id;
        document.correspondent_name = correspondent.and_then(|id| names.get(&id).cloned());
        document.versions = versions.remove(&id).unwrap_or_default();
        document.tags = tags.remove(&id).unwrap_or_default();
        document.notes = notes.remove(&id).unwrap_or_default();
        document.custom_fields = fields.remove(&id).unwrap_or_default();
        // The first one is the newest. Without any, somebody has deleted the document
        // for good meanwhile.
        if let Some(newest) = document.versions.first() {
            document.current_file_id = newest.id;
        }
        let file = details.version.unwrap_or(document.current_file_id);
        let version = document.version(file);
        if details.version.is_some() && version.is_none() {
            return Err(Error::NotFound);
        }
        document.page_count = version.and_then(|version| version.page_count);
        files.push(file);
        if details.duplicates {
            document.duplicates = copies.remove(&id).unwrap_or_default();
        }
    }
    let mut texts = page_texts(connection, details.text, &files).await?;
    for (document, file) in documents.iter_mut().zip(files) {
        document.take_text(file, texts.remove(&file));
    }
    Ok(())
}

/// The names of the correspondents that the reader can see, by their ID.
async fn correspondents(
    connection: &mut Connection,
    reader: &Actor,
    documents: &[Document],
) -> Result<BTreeMap<i64, String>, Error> {
    let ids: BTreeSet<_> = documents
        .iter()
        .filter_map(|document| document.correspondent_id)
        .collect();
    let of_these = connection.system().id_in_set(
        Kind::Correspondent.column("id"),
        &ids.into_iter().collect::<Vec<_>>(),
    );
    let names = reader
        .visible(Kind::Correspondent)
        .exprs(["id", "name"].map(|name| Kind::Correspondent.column(name)))
        .and_where(of_these)
        .take();
    let names: Vec<(i64, String)> = connection.fetch_all(&names).await?;
    Ok(names.into_iter().collect())
}

/// The versions that somebody has deleted without their document. The others of
/// these are missing in the result.
pub(crate) async fn versions_in_trash(
    connection: &mut Connection,
    versions: &[i64],
) -> Result<Vec<Version>, Error> {
    let these = connection.system().id_in_set(column(FILES, "id"), versions);
    let files = version_rows()
        .and_where(these)
        .and_where(column(FILES, "deleted_at").is_not_null())
        .take();
    Ok(connection.fetch_all(&files).await?)
}

/// A version that is not in the trash. Its document can be there.
pub(super) async fn one_version(
    connection: &mut Connection,
    version: i64,
) -> Result<Option<Version>, Error> {
    let file = version_rows()
        .and_where(column(FILES, "id").eq(version))
        .and_where(column(FILES, "deleted_at").is_null())
        .take();
    Ok(connection.fetch_optional(&file).await?)
}

/// Whether a file is not in the trash, for a question about certain documents.
///
/// The comparison looks superfluous. But without it, SQLite takes the index of
/// `deleted_at`, and reads all files of the archive for one document.
pub(crate) fn is_kept() -> Expr {
    column(FILES, "deleted_at").is_null().eq(true)
}

async fn versions(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<BTreeMap<i64, Vec<Version>>, Error> {
    let of_documents = connection
        .system()
        .id_in_set(column(FILES, "document_id"), documents);
    let files = version_rows()
        .and_where(of_documents)
        // A version that is in the trash alone. The first file is never there
        // without its document.
        .and_where(is_kept())
        .order_by_expr(column(FILES, "version_number"), Order::Desc)
        .take();
    let mut versions: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for version in connection.fetch_all::<Version>(&files).await? {
        versions
            .entry(version.document_id)
            .or_default()
            .push(version);
    }
    Ok(versions)
}

fn version_rows() -> SelectStatement {
    Query::select()
        .columns(
            [
                "id",
                "document_id",
                "version_number",
                "version_label",
                "added_at",
                "mime_type",
                "checksum",
                "page_count",
                "original_name",
                "archive_path",
            ]
            .map(Alias::new),
        )
        .from(Alias::new(FILES))
        .take()
}

/// The tags of several documents, by the ID of the document.
pub(crate) async fn tags(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<BTreeMap<i64, Vec<i64>>, Error> {
    let of_documents = connection
        .system()
        .id_in_set(Expr::col(Alias::new("document_id")), documents);
    let rows = Query::select()
        .columns(["document_id", "tag_id"].map(Alias::new))
        .from(Alias::new(TAGS))
        .and_where(of_documents)
        .order_by(Alias::new("tag_id"), Order::Asc)
        .take();
    let mut tags: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (document, tag) in connection.fetch_all::<(i64, i64)>(&rows).await? {
        tags.entry(document).or_default().push(tag);
    }
    Ok(tags)
}

#[derive(FromRow)]
struct NoteRow {
    id: i64,
    document_id: i64,
    content: String,
    format: String,
    created_at: i64,
    author_id: Option<i64>,
    username: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
}

/// The notes of these documents that belong to no single version.
async fn notes(
    connection: &mut Connection,
    reader: &Actor,
    documents: &[i64],
) -> Result<BTreeMap<i64, Vec<Note>>, Error> {
    let of_documents = connection
        .system()
        .id_in_set(column(NOTES, "document_id"), documents);
    let is_common = column(NOTES, "file_id").is_null();
    notes_with(connection, reader, of_documents.and(is_common)).await
}

/// The notes with this condition, by the ID of their document, the oldest first.
/// It is empty for a reader who may not see notes.
pub(super) async fn notes_with(
    connection: &mut Connection,
    reader: &Actor,
    condition: Expr,
) -> Result<BTreeMap<i64, Vec<Note>>, Error> {
    let mut notes: BTreeMap<_, Vec<_>> = BTreeMap::new();
    if !reader.may(Right::To(Action::View, Kind::Note)) {
        return Ok(notes);
    }
    let rows = Query::select()
        .exprs(
            [
                "id",
                "document_id",
                "content",
                "format",
                "created_at",
                "author_id",
            ]
            .map(|name| column(NOTES, name)),
        )
        .exprs(["username", "first_name", "last_name"].map(|name| column(USERS, name)))
        .from(Alias::new(NOTES))
        .left_join(
            Alias::new(USERS),
            column(USERS, "id").equals((Alias::new(NOTES), Alias::new("author_id"))),
        )
        .and_where(condition)
        .order_by_expr(column(NOTES, "created_at"), Order::Asc)
        .order_by_expr(column(NOTES, "id"), Order::Asc)
        .take();
    let sees_users = reader.may(Right::To(Action::View, Kind::User));
    for row in connection.fetch_all::<NoteRow>(&rows).await? {
        let author = row.author_id.zip(row.username);
        let author = author.filter(|(id, _)| sees_users || reader.user_id() == Some(*id));
        let author = author.map(|(id, username)| NoteAuthor {
            id,
            username,
            names: sees_users
                .then(|| [row.first_name, row.last_name].map(Option::unwrap_or_default)),
        });
        notes.entry(row.document_id).or_default().push(Note {
            id: row.id,
            content: row.content,
            format: row.format,
            created_at: row.created_at,
            author,
        });
    }
    Ok(notes)
}

#[derive(FromRow)]
struct ValueRow {
    document_id: i64,
    field_id: i64,
    data_type: String,
    is_empty: bool,
    text_value: Option<String>,
    number_value: Option<f64>,
    date_value: Option<Date>,
    boolean_value: Option<bool>,
}

pub(crate) async fn custom_fields(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<BTreeMap<i64, Vec<FieldValue>>, Error> {
    let of_documents = connection
        .system()
        .id_in_set(column(VALUES, "document_id"), documents);
    let rows = Query::select()
        .exprs(
            [
                "document_id",
                "field_id",
                "is_empty",
                "text_value",
                "number_value",
                "date_value",
                "boolean_value",
            ]
            .map(|name| column(VALUES, name)),
        )
        .expr(column(FIELDS, "data_type"))
        .from(Alias::new(VALUES))
        .inner_join(
            Alias::new(FIELDS),
            column(FIELDS, "id").equals((Alias::new(VALUES), Alias::new("field_id"))),
        )
        .and_where(of_documents)
        .order_by_expr(column(VALUES, "added_at"), Order::Asc)
        .order_by_expr(column(VALUES, "field_id"), Order::Asc)
        .take();
    let rows: Vec<ValueRow> = connection.fetch_all(&rows).await?;
    let mut links = match rows.iter().any(|row| row.data_type == "documentlink") {
        true => links(connection, documents).await?,
        false => BTreeMap::new(),
    };
    let mut fields: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for row in rows {
        let place = (row.document_id, row.field_id);
        let value = match &*row.data_type {
            _ if row.is_empty => None,
            "date" => row.date_value.map(CustomValue::Date),
            "boolean" => row.boolean_value.map(CustomValue::Boolean),
            #[expect(clippy::cast_possible_truncation, reason = "the type has 32 bits")]
            "integer" => row
                .number_value
                .map(|number| CustomValue::Integer(number as i64)),
            "float" => row.number_value.map(CustomValue::Number),
            "documentlink" => Some(CustomValue::Documents(
                links.remove(&place).unwrap_or_default(),
            )),
            _ => row.text_value.map(CustomValue::Text),
        };
        fields.entry(row.document_id).or_default().push(FieldValue {
            field_id: row.field_id,
            value,
        });
    }
    Ok(fields)
}

/// The linked documents, by the ID of the document and of the field.
async fn links(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<BTreeMap<(i64, i64), Vec<i64>>, Error> {
    let of_documents = connection
        .system()
        .id_in_set(Expr::col(Alias::new("document_id")), documents);
    let rows = Query::select()
        .columns(["document_id", "field_id", "linked_document_id"].map(Alias::new))
        .from(Alias::new("depaper_document_links"))
        .and_where(of_documents)
        .order_by(Alias::new("position"), Order::Asc)
        .take();
    let mut links: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (document, field, linked) in connection.fetch_all::<(i64, i64, i64)>(&rows).await? {
        links.entry((document, field)).or_default().push(linked);
    }
    Ok(links)
}

/// The texts of files, by the ID of the file.
pub(crate) async fn texts(
    connection: &mut Connection,
    text: Text,
    files: &[i64],
) -> Result<BTreeMap<i64, String>, Error> {
    let content = Expr::col(Alias::new("content"));
    let content = match text {
        Text::None => return Ok(BTreeMap::new()),
        Text::Beginning(length) => {
            let part = Func::cust(Alias::new("SUBSTR"));
            let length = i32::try_from(length).unwrap_or(i32::MAX);
            part.args([content, 1.into(), length.into()]).into()
        }
        Text::All | Text::Page => content,
    };
    let of_files = connection
        .system()
        .id_in_set(Expr::col(Alias::new("file_id")), files);
    let texts = Query::select()
        .column(Alias::new("file_id"))
        .expr_as(content, Alias::new("content"))
        .from(Alias::new("depaper_document_texts"))
        .and_where(of_files)
        .take();
    let texts: Vec<(i64, String)> = connection.fetch_all(&texts).await?;
    Ok(texts.into_iter().collect())
}

/// For a page, load up to eight MiB of text with the other columns. Use the
/// actual number of rows, even if the caller asked for a much larger page.
/// NULL marks a text to read separately. A missing row still means no text.
pub(crate) async fn page_texts(
    connection: &mut Connection,
    text: Text,
    files: &[i64],
) -> Result<BTreeMap<i64, Option<String>>, Error> {
    if text != Text::Page {
        let read = texts(connection, text, files).await?;
        return Ok(read
            .into_iter()
            .map(|(id, text)| (id, Some(text)))
            .collect());
    }
    let share = (8 << 20) / files.len().max(1);
    let limit = share.min(128 << 10) as i64;
    let content = Expr::col(Alias::new("content"));
    let size = Func::cust(Alias::new("OCTET_LENGTH")).arg(content.clone());
    let short = Expr::case(Expr::from(size).lte(limit), content);
    let of_files = connection
        .system()
        .id_in_set(Expr::col(Alias::new("file_id")), files);
    let query = Query::select()
        .column(Alias::new("file_id"))
        .expr_as(short, Alias::new("content"))
        .from(Alias::new("depaper_document_texts"))
        .and_where(of_files)
        .take();
    let rows: Vec<(i64, Option<String>)> = connection.fetch_all(&query).await?;
    Ok(rows.into_iter().collect())
}

impl Document {
    pub(crate) fn take_text(&mut self, file: i64, text: Option<Option<String>>) {
        if let Some(text) = text {
            match text {
                None => self.deferred_text = Some(file),
                Some(content) => self.content = content,
            }
        }
    }
}

impl Archive {
    /// One complete text for a page that already has the file IDs. The client
    /// might have paused. Refresh the account and check grants with the text.
    /// Release the connection before sending it.
    pub async fn page_text(&self, actor: &Actor, file: i64) -> Result<String, Error> {
        let user = actor.user_id().ok_or(Error::NotFound)?;
        self.read(true, move |mut connection| async move {
            let actor = Actor::of_user(&mut connection, user)
                .await?
                .ok_or(Error::NotFound)?;
            actor.require(Right::To(Action::View, Kind::Document))?;
            const TEXTS: &str = "depaper_document_texts";
            let documents = Kind::Document.place().table;
            let active = Condition::all()
                .add(column(documents, "deleted_at").is_null())
                .add(column(FILES, "deleted_at").is_null())
                .add(actor.condition(Access::See, Kind::Document));
            // A grant on the document never gives access to a deleted version.
            let visible = Condition::any()
                .add(active)
                .add(actor.condition(Access::Share, Kind::Document));
            let query = Query::select()
                .expr(column(TEXTS, "content"))
                .from(Alias::new(TEXTS))
                .inner_join(
                    Alias::new(FILES),
                    column(TEXTS, "file_id").equals((FILES, "id")),
                )
                .inner_join(
                    Alias::new(documents),
                    column(FILES, "document_id").equals((documents, "id")),
                )
                .and_where(column(TEXTS, "file_id").eq(file))
                .cond_where(visible)
                .take();
            let text: Option<(String,)> = connection.fetch_optional(&query).await?;
            text.map(|(content,)| content).ok_or(Error::NotFound)
        })
        .await
    }

    /// The ID of the document that a file belongs to. The first file has the ID
    /// of its document. It also works for files and documents in the trash.
    pub async fn document_of_file(&self, actor: &Actor, file: i64) -> Result<i64, Error> {
        actor.require(Right::To(Action::View, Kind::Document))?;
        let mut connection = self.database().connection().await?;
        let document = Query::select()
            .column(Alias::new("document_id"))
            .from(Alias::new(FILES))
            .and_where(Expr::col(Alias::new("id")).eq(file))
            .take();
        let document: Option<(i64,)> = connection.fetch_optional(&document).await?;
        let (document,) = document.ok_or(Error::NotFound)?;
        let seen = Query::select()
            .expr(Kind::Document.column("id"))
            .from(Alias::new(Kind::Document.place().table))
            .and_where(Kind::Document.column("id").eq(document))
            .cond_where(actor.condition(Access::See, Kind::Document))
            .take();
        match connection.fetch_optional::<(i64,)>(&seen).await? {
            Some((id,)) => Ok(id),
            None => Err(Error::Forbidden(depaper_texts::Text::DocumentHidden)),
        }
    }
}

/// The condition for the documents that the reader finds somewhere: among the
/// others, or in their own trash. Nobody sees the documents of others in the
/// trash, also not one that its owner had shared.
pub(crate) fn can_be_found(reader: &Actor) -> Condition {
    let deleted_at = || Kind::Document.column("deleted_at");
    let with = |state, access| {
        let allowed = reader.condition(access, Kind::Document);
        Condition::all().add(state).add(allowed)
    };
    Condition::any()
        .add(with(deleted_at().is_null(), Access::See))
        .add(with(deleted_at().is_not_null(), Access::Share))
}

/// Also documents in the trash, because the import refuses their files too.
async fn duplicates(
    connection: &mut Connection,
    reader: &Actor,
    ids: &[i64],
) -> Result<BTreeMap<i64, Vec<Duplicate>>, Error> {
    #[derive(FromRow)]
    struct Pair {
        source_id: i64,
        #[sqlx(flatten)]
        copy: Duplicate,
    }
    const SOURCE: &str = "source_file";
    let documents = Kind::Document.place().table;
    let duplicates = Query::select()
        .exprs(["id", "title", "deleted_at"].map(|name| Kind::Document.column(name)))
        .expr_as(column(SOURCE, "id"), Alias::new("source_id"))
        .from(Alias::new(documents))
        .inner_join(
            Alias::new(FILES),
            column(FILES, "id").equals((Alias::new(documents), Alias::new("id"))),
        )
        .join_as(
            depaper_database::sea_query::JoinType::InnerJoin,
            Alias::new(FILES),
            Alias::new(SOURCE),
            column(FILES, "checksum").equals((Alias::new(SOURCE), Alias::new("checksum"))),
        )
        .and_where(connection.system().id_in_set(column(SOURCE, "id"), ids))
        .and_where(
            Kind::Document
                .column("id")
                .not_equals((Alias::new(SOURCE), Alias::new("id"))),
        )
        .cond_where(can_be_found(reader))
        .order_by_expr(Kind::Document.column("created"), Order::Desc)
        .order_by_expr(Kind::Document.column("id"), Order::Asc)
        .take();
    let mut by_document = BTreeMap::<i64, Vec<Duplicate>>::new();
    for pair in connection.fetch_all::<Pair>(&duplicates).await? {
        by_document
            .entry(pair.source_id)
            .or_default()
            .push(pair.copy);
    }
    Ok(by_document)
}
