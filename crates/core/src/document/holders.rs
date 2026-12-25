//! Who knows a name in the media folder.
//!
//! # The rule
//!
//! A name is taken as long as anything knows it, whether or not its file is
//! there. These know names:
//!
//! - a document or one of its versions, also in the trash
//! - the note about an import that is not finished
//! - the note about a removal that is not finished
//! - the old database, as long as there is one
//!
//! Everybody who works with the files of documents follows two rules:
//!
//! 1. Whoever gives a file a name takes one that nothing knows.
//! 2. Whoever deletes a file because of a note asks who else knows its name. If
//!    somebody does, the file stays.
//!
//! A template can give the same name again, so a name comes back after its
//! document is gone, and an old note can still have it. The file itself does not
//! show whose it is. Somebody can import the same content again, and a file
//! system gives the number of a removed file to a new one.
//!
//! # The lock
//!
//! Ask with [`Question::holders`], and do the work under the same lock of the
//! media folder. A name gets a new holder only under this lock: an import writes
//! its note before it lets the lock go. Without the lock, the answer is old
//! before anybody can use it.

use std::collections::HashMap;
use std::sync::Arc;

use depaper_database::sea_query::{Alias, Condition, Expr, ExprTrait, Query, SelectStatement};
use depaper_database::{Connection, folded};
use depaper_storage::{Folder, MediaLock, default_name, extension, thumbnail_name};

use super::parts::FILES;
use crate::{Error, FilePlace, OldFiles, import, trash};

/// Something that knows a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holder {
    /// A version of a document, also in the trash. Its file can be missing.
    Version(i64),
    /// The note of an import, with the number of its task.
    Import(i64),
    /// The note about a removed version.
    Removal(i64),
    OldDatabase,
}

/// Who asks. The own note is not in the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asker {
    /// The import of this task, which nobody else works on.
    Import(i64),
    /// Whoever removes the files of removed versions. The answer has none of
    /// the notes about removals: they all want the file gone, so none of them
    /// is a reason to keep it.
    Removal,
    /// Somebody who has no note, or no right to it anymore.
    Nobody,
}

/// How to ask the old database, if there is one.
#[derive(Clone, Copy, Debug)]
pub(crate) enum OldNames<'a> {
    /// `None` means that this program has no way to ask it. That is an error in
    /// an installation that has seen an old database.
    Ask(Option<&'a OldFiles>),
    /// It cannot have these names, because they contain a new number.
    Impossible,
}

/// A question about names, with the lock of the media folder.
#[derive(Clone, Copy)]
pub(crate) struct Question<'a> {
    pub lock: &'a Arc<MediaLock>,
    pub asker: Asker,
    pub old: OldNames<'a>,
}

impl Question<'_> {
    /// Who knows these names, except for the asker. Two names that differ only
    /// in their case count as the same in the notes, because some disks have
    /// only one file for both.
    ///
    /// Do not call it in a transaction. A name can move while this function asks:
    /// an import gives its names to its document, and a removal gives those of a
    /// document to a note. So it asks in this order: imports, documents,
    /// removals. The other way round, a name on its way looks free. In a
    /// transaction, a database can show the same moment for all questions, and
    /// that moment can be before the lock.
    ///
    /// # Errors
    ///
    /// [`Error::OldFilesUnknown`] if nobody can ask the old database.
    pub async fn holders(
        &self,
        connection: &mut Connection,
        places: &[FilePlace],
    ) -> Result<Vec<(Holder, FilePlace)>, Error> {
        if places.is_empty() {
            return Ok(Vec::new());
        }
        let mut wanted: HashMap<_, Vec<_>> = HashMap::new();
        for place in places {
            let key = (place.0, folded(&place.1));
            wanted.entry(key).or_default().push(place);
        }
        let mut found = Vec::new();
        let mut add = |holder: Holder, (folder, path): FilePlace| {
            let these = wanted.get(&(folder, folded(&path)));
            let these = these.into_iter().flatten();
            found.extend(these.map(|place| (holder, (*place).clone())));
        };
        for (task, place) in import::noted_places(connection).await? {
            if self.asker != Asker::Import(task) {
                add(Holder::Import(task), place);
            }
        }
        for (version, place) in versions_with(connection, places).await? {
            add(Holder::Version(version), place);
        }
        if self.asker != Asker::Removal {
            for (version, place) in trash::noted_places(connection).await? {
                add(Holder::Removal(version), place);
            }
        }
        if let OldNames::Ask(question) = self.old {
            let has_old_data = connection.fetch_optional::<(i32,)>(&old_data()).await?;
            if has_old_data.is_some() {
                let unknown = |reason: String| Error::OldFilesUnknown(reason);
                let question =
                    question.ok_or_else(|| unknown("this program has not looked for it".into()))?;
                let named = question.named(places.to_vec()).await.map_err(unknown)?;
                found.extend(named.into_iter().map(|place| (Holder::OldDatabase, place)));
            }
        }
        Ok(found)
    }
}

/// The number, the type, the paths of the original and of the archive file, and
/// whether the thumbnail is one of Depaper.
type Row = (i64, String, Option<String>, Option<String>, bool);

/// The versions that can have one of these places, each with all its places.
async fn versions_with(
    connection: &mut Connection,
    places: &[FilePlace],
) -> Result<Vec<(i64, FilePlace)>, Error> {
    let column = |name| Expr::col(Alias::new(name));
    let paths = |folder| {
        let paths = places.iter().filter(move |(of, _)| *of == folder);
        paths.map(|(_, path)| path.clone()).collect::<Vec<_>>()
    };
    // A version without a stored path has the default name, with its number, and
    // so does every thumbnail.
    let numbered = places
        .iter()
        .filter(|(folder, _)| *folder != Folder::ArchiveFiles);
    let numbers = numbered.filter_map(|(_, path)| path.split('.').next()?.parse().ok());
    let numbers: Vec<i64> = numbers.collect();
    let numbers = connection.system().id_in_set(column("id"), &numbers);
    let columns = [
        "id",
        "mime_type",
        "original_path",
        "archive_path",
        "has_own_thumbnail",
    ];
    let rows = Query::select()
        .columns(columns.map(Alias::new))
        .from(Alias::new(FILES))
        .and_where(
            column("original_path")
                .is_in(paths(Folder::Originals))
                .or(column("archive_path").is_in(paths(Folder::ArchiveFiles)))
                .or(numbers),
        )
        .take();
    let rows: Vec<Row> = connection.fetch_all(&rows).await?;
    let places =
        rows.into_iter()
            .flat_map(|(id, mime_type, original, archive, has_own_thumbnail)| {
                let default = || default_name(id, &extension(&mime_type, false));
                let thumbnails = match has_own_thumbnail {
                    true => Folder::Thumbnails,
                    false => Folder::OldThumbnails,
                };
                [
                    Some((Folder::Originals, original.unwrap_or_else(default))),
                    archive.map(|path| (Folder::ArchiveFiles, path)),
                    Some((thumbnails, thumbnail_name(id))),
                ]
                .map(|place| place.map(|place| (id, place)))
            });
    Ok(places.flatten().collect())
}

/// Finds a row if this installation has taken an old database over, or began
/// beside one. The start writes the second column as soon as it sees one.
pub(crate) fn old_data() -> SelectStatement {
    Query::select()
        .expr(Expr::val(1))
        .from(Alias::new("depaper_installation"))
        .cond_where(
            Condition::any()
                .add(Expr::col(Alias::new("takeover")).is_in(["finished", "declined"]))
                .add(Expr::col(Alias::new("old_installation_seen")).is_not_null()),
        )
        .take()
}
