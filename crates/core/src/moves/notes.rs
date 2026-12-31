//! Notes in the database about files that need another name.
//!
//! The transaction of a change writes a *mark*: somebody has to look at the
//! names of this document. Whoever does that writes a *note* with the old and
//! the new names before the first file gets one, and removes it at the end. So
//! after a stop at any moment, the next one knows whose files these are.
//!
//! The path in the database says how far a file is. As long as it is the old
//! one, the new name is an extra one, or the file has only the new name because
//! it cannot have both. As soon as it is the new one, the old name has to go.

use std::collections::{BTreeMap, BTreeSet};

use depaper_database::sea_query::{
    Alias, Expr, ExprTrait, OnConflict, Order, Query, SelectStatement,
};
use depaper_database::{Connection, Error, FromRow, escaped};
use depaper_storage::Folder;
use serde::{Deserialize, Serialize};

use super::FIELDS;
use crate::document::parts::FILES;
use crate::random::random_bytes;
use crate::{Change, FilePlace, Kind};

pub(crate) const TABLE: &str = "depaper_unfinished_moves";

/// A folder in the words of a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Part {
    Original,
    Archive,
}

impl Part {
    pub fn folder(self) -> Folder {
        match self {
            Self::Original => Folder::Originals,
            Self::Archive => Folder::ArchiveFiles,
        }
    }
}

/// A file with an old and a new name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NotedMove {
    pub version: i64,
    pub part: Part,
    pub from: String,
    pub to: String,
    /// The file with the old name: its number, its size and its time.
    pub identity: String,
    /// SHA-256 of its content. An archive file of an old installation can be
    /// without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,
    /// Whether the file had the new name before the note. Then only the
    /// database changes, and nobody takes this name away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub was_there: bool,
}

impl NotedMove {
    pub fn places(&self) -> [FilePlace; 2] {
        [&self.from, &self.to].map(|path| (self.part.folder(), path.clone()))
    }
}

/// The files of a document that are on their way.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Note {
    pub files: Vec<NotedMove>,
}

/// A name that has to stay for now: paperless-ngx still needs it, or perhaps it
/// belongs to another document too. The version has the same file under another
/// one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OldName {
    pub version: i64,
    pub part: Part,
    pub path: String,
    /// Only a hard link with this identity was left by competing moves.
    /// An independent file with the same content is not ours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

impl OldName {
    pub fn place(&self) -> FilePlace {
        (self.part.folder(), self.path.clone())
    }
}

/// What the table has about one document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Row {
    /// Without it, nobody has to look at the names.
    pub mark: Option<i64>,
    /// Whether the look has to wait for the end of the old data.
    pub waits: bool,
    pub note: Option<Note>,
    pub old_names: Vec<OldName>,
    /// Nobody can read the texts, so `note` and `old_names` are empty here. The
    /// table keeps them, and the files stay as they are.
    pub is_unreadable: bool,
}

impl Row {
    /// Whether nobody may begin a move of these files. A note that is still there
    /// after a look at it has files that nobody could move back.
    pub fn stops_moves(&self) -> bool {
        self.note.is_some() || self.is_unreadable
    }

    fn is_done(&self) -> bool {
        self.mark.is_none() && self.note.is_none() && self.old_names.is_empty()
    }
}

#[derive(FromRow)]
struct TextRow {
    document_id: i64,
    mark: Option<i64>,
    waits: bool,
    note: Option<String>,
    old_names: Option<String>,
}

/// A text that nobody can read stays in the table, and the log has it. The files
/// stay too.
fn read_text<T: for<'a> Deserialize<'a>>(document: i64, text: &str) -> Option<T> {
    let read = serde_json::from_str(text);
    if read.is_err() {
        tracing::error!(
            "cannot read the note about the names of the files of the document {document}, so they \
             stay as they are: {}",
            escaped(text)
        );
    }
    read.ok()
}

/// The number of a mark. It is never the same as the one of an earlier change.
pub(super) fn new_mark() -> Result<i64, crate::Error> {
    Ok(i64::from_be_bytes(random_bytes()?))
}

/// Says that the names of these documents have to be looked at. This belongs to
/// the transaction of the change. A mark that is there already gets a new
/// number, so that somebody who is just looking does not delete it.
///
/// It is one statement, because a change can have many thousand documents.
pub(crate) async fn mark(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<(), crate::Error> {
    if documents.is_empty() {
        return Ok(());
    }
    let id = || Kind::Document.column("id");
    let marks = Query::select()
        .expr(id())
        .exprs([Expr::val(new_mark()?), Expr::val(false)])
        .from(Alias::new(Kind::Document.place().table))
        .and_where(connection.system().id_in_set(id(), documents))
        .take();
    let again = OnConflict::column(Alias::new("document_id"))
        .update_columns(["mark", "waits"].map(Alias::new))
        .to_owned();
    let insert = Query::insert()
        .into_table(Alias::new(TABLE))
        .columns(["document_id", "mark", "waits"].map(Alias::new))
        .select_from(marks)
        .expect("three columns get three values")
        .on_conflict(again)
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

/// The same for one document. The result is the number of the mark, if the document had
/// none before.
pub(crate) async fn mark_first(
    connection: &mut Connection,
    document: i64,
) -> Result<Option<i64>, crate::Error> {
    let before = read(connection, &[document]).await?;
    mark(connection, &[document]).await?;
    if before.get(&document).is_some_and(|row| row.mark.is_some()) {
        return Ok(None);
    }
    let now = read(connection, &[document]).await?;
    Ok(now.get(&document).and_then(|row| row.mark))
}

/// The same for those of these documents whose names contain custom fields. The
/// query has their IDs in its only column.
pub(crate) async fn mark_for_fields(
    change: &mut Change<'_>,
    documents: SelectStatement,
) -> Result<(), crate::Error> {
    let has_path = Kind::StoragePath.column("path").like(format!("%{FIELDS}%"));
    let paths = Alias::new(Kind::StoragePath.place().table);
    let storage_path = Kind::Document.column("storage_path_id");
    let mut documents = Query::select()
        .expr(Kind::Document.column("id"))
        .from(Alias::new(Kind::Document.place().table))
        .left_join(
            paths.clone(),
            storage_path.clone().equals((paths, Alias::new("id"))),
        )
        .and_where(Kind::Document.column("id").in_subquery(documents))
        .take();
    documents.and_where(match change.has_fields_in_names {
        true => storage_path.is_null().or(has_path),
        false => has_path,
    });
    let documents: Vec<(i64,)> = change.connection.fetch_all(&documents).await?;
    let documents: Vec<_> = documents.into_iter().map(|(id,)| id).collect();
    mark(change.connection, &documents).await
}

/// Whether the files of a document do not have the names of its present state
/// yet.
pub(crate) fn is_open(document: Expr) -> Expr {
    let column = |name| crate::access::column(TABLE, name);
    let row = Query::select()
        .expr(Expr::val(1))
        .from(Alias::new(TABLE))
        .and_where(column("document_id").eq(document))
        .and_where(
            column("mark")
                .is_not_null()
                .or(column("note").is_not_null()),
        )
        .take();
    Expr::exists(row)
}

/// What is known about these documents. One without a row is not in the result.
/// Look at [`Row::is_unreadable`] before you take a row for an empty one.
pub(crate) async fn read(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<BTreeMap<i64, Row>, Error> {
    let id = Expr::col(Alias::new("document_id"));
    let rows = Query::select()
        .columns(["document_id", "mark", "waits", "note", "old_names"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(connection.system().id_in_set(id, documents))
        .take();
    let rows: Vec<TextRow> = connection.fetch_all(&rows).await?;
    let rows = rows.into_iter().map(|row| {
        let id = row.document_id;
        let note = row.note.map(|text| read_text(id, &text));
        let old_names = row.old_names.map(|text| read_text(id, &text));
        let is_unreadable = matches!(note, Some(None)) || matches!(old_names, Some(None));
        let (note, old_names) = match is_unreadable {
            true => (None, None),
            false => (note.flatten(), old_names.flatten()),
        };
        let row = Row {
            mark: row.mark,
            waits: row.waits,
            note,
            old_names: old_names.unwrap_or_default(),
            is_unreadable,
        };
        (id, row)
    });
    Ok(rows.collect())
}

/// Writes what is left to do for a document. Without anything, the row goes. One
/// that nobody can read stays as it is.
///
/// Read the row in the same transaction, after the lock of the document. Then no
/// new mark gets lost, and a removed document does not get a row again.
pub(crate) async fn write(
    connection: &mut Connection,
    document: i64,
    row: &Row,
) -> Result<(), Error> {
    if row.is_unreadable {
        return Ok(());
    }
    if row.is_done() {
        let delete = Query::delete()
            .from_table(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("document_id")).eq(document))
            .take();
        connection.execute(&delete).await?;
        return Ok(());
    }
    let to_json = |json: serde_json::Result<String>| json.expect("a note is JSON");
    let note = row.note.as_ref();
    let note = note.map(|note| to_json(serde_json::to_string(note)));
    let names = Some(&row.old_names).filter(|names| !names.is_empty());
    let names = names.map(|names| to_json(serde_json::to_string(names)));
    let columns = ["document_id", "mark", "waits", "note", "old_names"].map(Alias::new);
    let again = OnConflict::column(columns[0].clone())
        .update_columns(columns[1..].iter().cloned())
        .to_owned();
    let write = Query::insert()
        .into_table(Alias::new(TABLE))
        .columns(columns)
        .values_panic([
            document.into(),
            row.mark.into(),
            row.waits.into(),
            note.into(),
            names.into(),
        ])
        .on_conflict(again)
        .take();
    connection.execute(&write).await?;
    Ok(())
}

/// The move of this file, with its version, its folder and its old name, in the
/// text of a note.
pub(crate) fn noted_move(
    document: i64,
    note: &str,
    (version, folder, path): (i64, Folder, &str),
) -> Option<NotedMove> {
    let files = read_text::<Note>(document, note)?.files.into_iter();
    let mut files = files.filter(|file| (file.version, file.part.folder()) == (version, folder));
    files.find(|file| file.from == path)
}

/// All names of a file in the texts of the columns `note` and `old_names`.
pub(crate) fn all_names(
    document: i64,
    version: i64,
    folder: Folder,
    [note, old_names]: [Option<&str>; 2],
) -> Vec<String> {
    let note = note.and_then(|note| read_text::<Note>(document, note));
    let old_names = old_names.and_then(|names| read_text::<Vec<OldName>>(document, names));
    let moved = note.into_iter().flat_map(|note| note.files);
    let moved = moved.filter(|file| (file.version, file.part.folder()) == (version, folder));
    let old = old_names.into_iter().flatten();
    let old = old.filter(|old| (old.version, old.part.folder()) == (version, folder));
    moved
        .flat_map(|file| [file.from, file.to])
        .chain(old.map(|old| old.path))
        .collect()
}

/// The files in the text of a note, with both names of each.
fn on_their_way(document: i64, note: Option<String>) -> impl Iterator<Item = (i64, FilePlace)> {
    let note = note.and_then(|note| read_text::<Note>(document, &note));
    let files = note.into_iter().flat_map(|note| note.files);
    files.flat_map(|file| file.places().map(move |place| (file.version, place)))
}

/// The names that the files of this version can have at this moment, because they are on their
/// way.
///
/// A name that only stays for another program is not one of them: the server opens the file under
/// the name in the database, and a good copy at the old place does not help it.
pub(crate) async fn names_on_the_way(
    connection: &mut Connection,
    document: i64,
    version: i64,
) -> Result<Vec<FilePlace>, Error> {
    let note = Query::select()
        .column(Alias::new("note"))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("document_id")).eq(document))
        .take();
    let note: Option<(Option<String>,)> = connection.fetch_optional(&note).await?;
    let names = on_their_way(document, note.and_then(|(note,)| note));
    let names = names.filter(|(of, _)| *of == version);
    Ok(names.map(|(_, place)| place).collect())
}

/// Every name of a file that the notes have: those on their way, and those that have to stay for
/// now.
pub(crate) async fn all_places(connection: &mut Connection) -> Result<Vec<FilePlace>, Error> {
    let rows = Query::select()
        .columns(["document_id", "note", "old_names"].map(Alias::new))
        .from(Alias::new(TABLE))
        .take();
    let rows: Vec<(i64, Option<String>, Option<String>)> = connection.fetch_all(&rows).await?;
    let mut places = Vec::new();
    for (document, note, old_names) in rows {
        places.extend(on_their_way(document, note).map(|(_, place)| place));
        let old = old_names.and_then(|names| read_text::<Vec<OldName>>(document, &names));
        places.extend(old.into_iter().flatten().map(|old| old.place()));
    }
    Ok(places)
}

/// A name of a file that is not the one in the database: the file is on its way,
/// or the name has to stay for now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MoreName {
    pub version: i64,
    pub folder: Folder,
    pub path: String,
    pub link: Option<String>,
}

/// These versions go for good, and those of these documents that go completely.
/// The caller has locked the documents, and writes all their names into its own
/// note. So nobody moves the files anymore.
pub(crate) async fn give_up(
    connection: &mut Connection,
    documents: &[i64],
    versions: &[i64],
) -> Result<Vec<MoreName>, crate::Error> {
    let column = |name| Expr::col(Alias::new(name));
    let system = connection.system();
    let of_versions = Query::select()
        .column(Alias::new("document_id"))
        .from(Alias::new(FILES))
        .and_where(system.id_in_set(column("id"), versions))
        .take();
    let all: Vec<(i64,)> = connection.fetch_all(&of_versions).await?;
    let all: BTreeSet<_> = all.into_iter().map(|(id,)| id).collect();
    let all: Vec<_> = all.into_iter().collect();
    let mut names = Vec::new();
    for (document, mut row) in read(connection, &all).await? {
        let goes = |version: i64| versions.contains(&version);
        for file in row.note.iter().flat_map(|note| &note.files) {
            if goes(file.version) {
                names.extend(file.places().map(|(folder, path)| MoreName {
                    version: file.version,
                    folder,
                    path,
                    link: None,
                }));
            }
        }
        for old in row.old_names.iter().filter(|old| goes(old.version)) {
            let (folder, path) = old.place();
            names.push(MoreName {
                version: old.version,
                folder,
                path,
                link: old.link.clone(),
            });
        }
        if !documents.contains(&document) {
            if let Some(note) = &mut row.note {
                note.files.retain(|file| !goes(file.version));
            }
            row.note.take_if(|note| note.files.is_empty());
            row.old_names.retain(|old| !goes(old.version));
            write(connection, document, &row).await?;
        }
    }
    let delete = Query::delete()
        .from_table(Alias::new(TABLE))
        .and_where(system.id_in_set(column("document_id"), documents))
        .take();
    connection.execute(&delete).await?;
    Ok(names)
}

/// This version gets a new archive file. All names of the old one are the business
/// of the caller, who has locked the document and holds the lock of the media
/// folder. The original can still be on its way.
pub(crate) async fn give_up_archive(
    connection: &mut Connection,
    document: i64,
    version: i64,
) -> Result<Vec<MoreName>, crate::Error> {
    let mut rows = read(connection, &[document]).await?;
    let Some(row) = rows.get_mut(&document) else {
        return Ok(Vec::new());
    };
    let goes = |of: i64, part| of == version && part == Part::Archive;
    let mut names = Vec::new();
    if let Some(note) = &mut row.note {
        let files = note
            .files
            .extract_if(.., |file| goes(file.version, file.part));
        names.extend(files.flat_map(|file| [(file.from, None), (file.to, None)]));
    }
    row.note.take_if(|note| note.files.is_empty());
    let old = row
        .old_names
        .extract_if(.., |old| goes(old.version, old.part));
    names.extend(old.map(|old| (old.path, old.link)));
    if names.is_empty() {
        return Ok(Vec::new());
    }
    write(connection, document, row).await?;
    let names = names.into_iter().map(|(path, link)| MoreName {
        version,
        folder: Folder::ArchiveFiles,
        path,
        link,
    });
    Ok(names.collect())
}

/// These documents become versions of another one, and their files belong to it
/// now. So their notes do too, because a version has a file only once. The
/// caller has locked the documents, and holds the lock of the media folder.
/// Otherwise somebody could just move the files, and write into a row that is
/// gone.
pub(crate) async fn hand_over(
    connection: &mut Connection,
    documents: &[i64],
    to: i64,
) -> Result<(), crate::Error> {
    let all: Vec<_> = documents.iter().copied().chain([to]).collect();
    let mut rows = read(connection, &all).await?;
    // Its text belongs to one document, and nobody can give it to another one.
    let unreadable = rows.iter().find(|(_, row)| row.is_unreadable);
    if let Some((document, _)) = unreadable {
        return Err(crate::Error::UnreadableNote(*document));
    }
    let mut row = rows.remove(&to).unwrap_or_default();
    for other in rows.values_mut() {
        row.old_names.append(&mut other.old_names);
        if let Some(note) = other.note.take() {
            let files = &mut row.note.get_or_insert_default().files;
            files.extend(note.files);
        }
    }
    // The names say which version a file is, so they are others now.
    row.mark = Some(new_mark()?);
    row.waits = false;
    write(connection, to, &row).await?;
    let id = Expr::col(Alias::new("document_id"));
    let delete = Query::delete()
        .from_table(Alias::new(TABLE))
        .and_where(connection.system().id_in_set(id, documents))
        .take();
    connection.execute(&delete).await?;
    Ok(())
}

/// Which rows [`next`] finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Backlog {
    /// Files on their way that nobody moves anymore.
    Interrupted,
    /// Everything that can be done now.
    Open,
    /// What waits for the end of the old data, and names in doubt.
    Waiting,
}

/// The documents with something left to do and their marks, in the order of
/// their numbers.
pub(crate) async fn next(
    connection: &mut Connection,
    backlog: Backlog,
    after: i64,
    count: u64,
) -> Result<Vec<(i64, Option<i64>)>, Error> {
    let column = |name| Expr::col(Alias::new(name));
    let has_note = column("note").is_not_null();
    let is_marked = column("mark").is_not_null();
    let waits = column("waits");
    let is_wanted = match backlog {
        Backlog::Interrupted => has_note,
        Backlog::Open => has_note.or(is_marked.and(waits.eq(false))),
        Backlog::Waiting => waits.eq(true).or(column("old_names").is_not_null()),
    };
    let documents = Query::select()
        .columns(["document_id", "mark"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(column("document_id").gt(after))
        .and_where(is_wanted)
        .order_by(Alias::new("document_id"), Order::Asc)
        .limit(count)
        .take();
    connection.fetch_all(&documents).await
}

/// Somebody can look at these documents again, because the old data is gone.
pub(super) async fn end_waiting(
    connection: &mut Connection,
    documents: &[i64],
) -> Result<(), Error> {
    let id = Expr::col(Alias::new("document_id"));
    let update = Query::update()
        .table(Alias::new(TABLE))
        .value(Alias::new("waits"), false)
        .and_where(connection.system().id_in_set(id, documents))
        .take();
    connection.execute(&update).await?;
    Ok(())
}

/// The names of all files that are on their way, with the number of their
/// document.
///
/// The names that stay for now are not among them, because there can be as many
/// as documents. Nobody else gets one of them, because the folder has it. If
/// somebody takes the file away, the name can go to another document, and then
/// that file is not touched.
pub(crate) async fn noted_places(
    connection: &mut Connection,
) -> Result<Vec<(i64, FilePlace)>, Error> {
    let notes = Query::select()
        .columns(["document_id", "note"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("note")).is_not_null())
        .take();
    let notes: Vec<(i64, String)> = connection.fetch_all(&notes).await?;
    let places = notes.into_iter().flat_map(|(document, text)| {
        let note: Note = read_text(document, &text).unwrap_or_default();
        let files = note.files.into_iter().flat_map(|file| file.places());
        files.map(move |place| (document, place))
    });
    Ok(places.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_survives_the_database() {
        let file = NotedMove {
            version: 12,
            part: Part::Archive,
            from: "0000012.pdf".into(),
            to: "2024/Rent.pdf".into(),
            identity: "1-2-3.4".into(),
            checksum: None,
            was_there: false,
        };
        let note = Note { files: vec![file] };
        let text = serde_json::to_string(&note).unwrap();
        assert_eq!(read_text::<Note>(12, &text), Some(note));
        assert_eq!(read_text::<Note>(12, "{"), None);
        let names = vec![OldName {
            version: 12,
            part: Part::Original,
            path: "0000012.pdf".into(),
            link: None,
        }];
        let text = serde_json::to_string(&names).unwrap();
        assert_eq!(read_text::<Vec<OldName>>(12, &text), Some(names));
    }
}
