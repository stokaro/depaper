//! Who knows a name in the media folder.
//!
//! # The rule
//!
//! A name is taken as long as anything knows it, whether or not its file is
//! there. These know names:
//!
//! - a document or one of its versions, also in the trash
//! - the note about an import that is not finished
//! - the note about files that get another name, with the old one and the new one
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
//! # Names that are almost the same
//!
//! `Rent.txt` and `rent.txt` are two files on one disk, and one file on another
//! one. An administrator can move the media folder between them. So two names
//! are the same if [`folded_path`] is the same, for each of the four that know
//! names.
//!
//! Only the folder itself can say something else, under the lock and just before
//! the work, see [`MediaLock::tells_apart`]. Its list must have the other name,
//! and the wanted name must be in it too, or an open of it must find nothing.
//! Everything else is a doubt, and then the two are one name: the other file is
//! missing, or the folder cannot be read. So the name is not given again, and
//! the file is not deleted. Whoever has a note about it keeps the note, because
//! the other file can come back a moment later, or go too.
//!
//! # The lock
//!
//! Ask with [`Question::holders`], and do the work under the same lock of the
//! media folder. A name gets a new holder only under this lock: an import writes
//! its note before it lets the lock go. Without the lock, the answer is old
//! before anybody can use it.

use std::collections::HashMap;
use std::sync::Arc;

use depaper_database::sea_query::{
    Alias, Condition, Expr, ExprTrait, Query, SelectStatement, UnionType,
};
use depaper_database::{Connection, Database, PathColumn, folded_path, path_key};
use depaper_storage::{Folder, MediaLock, default_name, extension, thumbnail_name};

use super::parts::FILES;
use crate::import::{self, blocking};
use crate::{Error, FilePlace, OldFiles, moves, trash};

/// Something that knows a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holder {
    /// A version of a document, also in the trash. Its file can be missing.
    Version(i64),
    /// The note of an import, with the number of its task.
    Import(i64),
    /// The files of this document are on their way to another name.
    Move(i64),
    /// The note about a removed version.
    Removal(i64),
    OldDatabase,
}

/// Who asks. The own note is not in the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asker {
    /// This restore checked the next names against all its own earlier
    /// notes. Another attempt can have reused their numbers in the meantime.
    Restoring { attempt: uuid::Uuid, first: i64 },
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
    /// Who knows these names, except for the asker. A holder can have the name in
    /// another form, for example with other capital letters.
    ///
    /// Do not call it in a transaction. A name can move while this function asks:
    /// an import gives its names to its document, and a removal gives those of a
    /// document and of its move to a note. So it asks in this order: imports,
    /// moves, documents, removals. The other way round, a name on its way looks
    /// free. Moves themselves work only under the lock that the caller has. In a
    /// transaction, a database can show the same moment for all questions, and
    /// that moment can be before the lock.
    ///
    /// It takes its own connection, and gives it back before it asks the old
    /// database or looks into the folder. Both can take long.
    ///
    /// # Errors
    ///
    /// [`Error::OldFilesUnknown`] if nobody can ask the old database.
    pub async fn holders(
        &self,
        database: &Database,
        places: &[FilePlace],
    ) -> Result<Vec<(Holder, FilePlace)>, Error> {
        let found = self.holders_by_name(database, places).await?;
        let found = found.into_iter().map(|(holder, place, _)| (holder, place));
        Ok(found.collect())
    }

    /// The same, with the form of the name that the holder has. If it is another
    /// one, nobody can say whether both are one file.
    pub async fn holders_by_name(
        &self,
        database: &Database,
        places: &[FilePlace],
    ) -> Result<Vec<(Holder, FilePlace, String)>, Error> {
        self.holders_beside(database, places, None).await
    }

    /// The same, if the caller knows the names of the files on their way already.
    /// They stay the same as long as it has the lock, and one that a removal
    /// takes over meanwhile only looks used for longer.
    pub(super) async fn holders_beside(
        &self,
        database: &Database,
        places: &[FilePlace],
        moves: Option<&[(i64, FilePlace)]>,
    ) -> Result<Vec<(Holder, FilePlace, String)>, Error> {
        let mut found = in_database(database, places, self.asker, moves, self.old).await?;
        if found.iter().any(|(_, place, path)| place.1 != *path) {
            let lock = Arc::clone(self.lock);
            found = blocking(move || {
                let is_apart = |(folder, name): &FilePlace, path: &String| {
                    name != path && lock.tells_apart(*folder, name, path).unwrap_or(false)
                };
                found.retain(|(_, place, path)| !is_apart(place, path));
                found
            })
            .await;
        }
        Ok(found)
    }
}

/// Which of these names anything knows, each with the form that the holder has. This needs no
/// lock, so the answer can be old, see `sanity/strays.rs`. Do not give a name or delete a file
/// because of it.
pub(crate) async fn names_in_database(
    database: &Database,
    places: &[FilePlace],
    old: OldNames<'_>,
) -> Result<Vec<(FilePlace, String)>, Error> {
    let found = in_database(database, places, Asker::Nobody, None, old).await?;
    let names = found.into_iter().map(|(_, place, name)| (place, name));
    Ok(names.collect())
}

/// Asks everything that knows names, in the order of [`Question::holders`]. A name can have
/// several holders.
async fn in_database(
    database: &Database,
    places: &[FilePlace],
    asker: Asker,
    moves: Option<&[(i64, FilePlace)]>,
    old: OldNames<'_>,
) -> Result<Vec<(Holder, FilePlace, String)>, Error> {
    if places.is_empty() {
        return Ok(Vec::new());
    }
    let mut wanted: HashMap<_, Vec<_>> = HashMap::new();
    for place in places {
        let key = (place.0, folded_path(&place.1));
        wanted.entry(key).or_default().push(place);
    }
    let mut found = Vec::new();
    let mut add = |holder: Holder, (folder, path): FilePlace| {
        let these = wanted.get(&(folder, folded_path(&path)));
        for place in these.into_iter().flatten() {
            found.push((holder, (*place).clone(), path.clone()));
        }
    };
    let mut connection = database.connection().await?;
    let checked = match asker {
        Asker::Restoring { attempt, first } => Some((attempt, first)),
        _ => None,
    };
    for (task, place) in import::noted_places(&mut connection, checked).await? {
        if asker != Asker::Import(task) {
            add(Holder::Import(task), place);
        }
    }
    let read = match moves {
        Some(_) => Vec::new(),
        None => moves::noted_places(&mut connection).await?,
    };
    for (document, place) in moves.unwrap_or(&read) {
        add(Holder::Move(*document), place.clone());
    }
    for (version, place) in versions_with(&mut connection, places).await? {
        add(Holder::Version(version), place);
    }
    if asker != Asker::Removal {
        for (version, place) in trash::noted_places(&mut connection).await? {
            add(Holder::Removal(version), place);
        }
    }
    let old = match old {
        OldNames::Ask(question) => {
            let has_old_data = connection.fetch_optional::<(i32,)>(&old_data()).await?;
            has_old_data.map(|_| question)
        }
        OldNames::Impossible => None,
    };
    drop(connection);
    if let Some(question) = old {
        let unknown = |reason: String| Error::OldFilesUnknown(reason);
        let question =
            question.ok_or_else(|| unknown("this program has not looked for it".into()))?;
        for place in question.named(places.to_vec()).await.map_err(unknown)? {
            add(Holder::OldDatabase, place);
        }
    }
    Ok(found)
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
    let keys = |folder| {
        let paths = places.iter().filter(move |(of, _)| *of == folder);
        paths.map(|(_, path)| path_key(path)).collect::<Vec<_>>()
    };
    // A version without a stored path has the default name, with its number, and
    // so does every thumbnail.
    let numbered = places
        .iter()
        .filter(|(folder, _)| *folder != Folder::ArchiveFiles);
    let numbers = numbered.filter_map(|(_, path)| path.split('.').next()?.parse().ok());
    let [original, archive] = PathColumn::ALL;
    let sets = [
        ("id", numbers.collect::<Vec<i64>>()),
        (original.key(), keys(Folder::Originals)),
        (archive.key(), keys(Folder::ArchiveFiles)),
    ];
    let mut conditions = vec![column(original.key()).is_null()];
    for (name, set) in sets.into_iter().filter(|(_, set)| !set.is_empty()) {
        conditions.push(connection.system().id_in_set(column(name), &set));
    }
    // One question for each condition: with `OR`, a database can read the whole
    // table.
    let columns = [
        "id",
        "mime_type",
        original.name(),
        archive.name(),
        "has_own_thumbnail",
    ];
    let mut rows = conditions.into_iter().map(|condition| {
        Query::select()
            .columns(columns.map(Alias::new))
            .from(Alias::new(FILES))
            .and_where(condition)
            .take()
    });
    let mut all = rows.next().expect("there is always the first condition");
    for more in rows {
        all.union(UnionType::All, more);
    }
    let rows: Vec<Row> = connection.fetch_all(&all).await?;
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
