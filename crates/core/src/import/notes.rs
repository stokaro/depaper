//! Notes in the database about the files of imports.
//!
//! The media folder and the database are two systems, and the server can stop
//! between them. So an import writes down which files it is going to store
//! before it stores them. The transaction that creates the document changes the
//! note: from then on, the files belong to the document, and the source can go.
//! Whoever finds a note without a running import does what it says.

use std::io;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_database::{Connection, FromRow, escaped};
use depaper_storage::{Folder, MediaLock, MediaStore};
use depaper_tasks::Status;
use serde_json::{Value, json};

use super::area::Area;
use super::place::{Identity, Place};

const TABLE: &str = "depaper_unfinished_imports";

/// The files that an import stores, below their folders.
pub(super) type StoredFiles = Vec<(Folder, String)>;

const FOLDERS: [(Folder, &str); 3] = [
    (Folder::Originals, "originals"),
    (Folder::ArchiveFiles, "archive"),
    (Folder::Thumbnails, "thumbnails"),
];

/// What is left to do for one attempt of an import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Note {
    pub source: Place,
    /// Which file was at the place of the source.
    pub identity: Identity,
    /// Nobody needs the source any more.
    pub delete_source: bool,
    /// Files without a document.
    pub files: StoredFiles,
}

#[derive(FromRow)]
struct Row {
    task_id: i64,
    note: String,
}

impl Note {
    pub fn new(source: Place, identity: Identity) -> Self {
        Self {
            source,
            identity,
            delete_source: false,
            files: Vec::new(),
        }
    }

    fn to_json(&self) -> Value {
        let files = self.files.iter().filter_map(|(folder, name)| {
            let (_, word) = FOLDERS.iter().find(|(known, _)| known == folder)?;
            Some(json!([word, name]))
        });
        json!({
            "source": self.source.to_json(),
            "identity": self.identity.as_str(),
            "delete_source": self.delete_source,
            "files": files.collect::<Vec<_>>(),
        })
    }

    fn read(text: &str) -> Option<Self> {
        let note: Value = serde_json::from_str(text).ok()?;
        let files = note["files"].as_array()?.iter().map(|file| {
            let word = file[0].as_str()?;
            let (folder, _) = FOLDERS.iter().find(|(_, known)| *known == word)?;
            Some((*folder, file[1].as_str()?.to_owned()))
        });
        Some(Self {
            source: Place::from_json(&note["source"])?,
            identity: Identity::from_text(note["identity"].as_str()?),
            delete_source: note["delete_source"].as_bool()?,
            files: files.collect::<Option<_>>()?,
        })
    }

    /// Replaces the note of an attempt.
    pub async fn write(
        &self,
        connection: &mut Connection,
        task: i64,
    ) -> Result<(), depaper_database::Error> {
        delete(connection, task).await?;
        let insert = Query::insert()
            .into_table(Alias::new(TABLE))
            .columns(["task_id", "note"].map(Alias::new))
            .values_panic([task.into(), self.to_json().to_string().into()])
            .take();
        connection.execute(&insert).await?;
        Ok(())
    }

    /// Does what the note says. The result is whether everything is done.
    ///
    /// The files go only while their source is there. Without it, one of them
    /// can be the last copy: the database is perhaps an old backup, and does
    /// not know the document yet.
    pub fn follow(&self, media: &MediaStore, lock: &MediaLock, area: &Area) -> bool {
        let place = self.source.path(area);
        let place = escaped(place.display());
        let has_source = match self.source.is_there(area, &self.identity) {
            Ok(has_source) => has_source,
            Err(error) => {
                tracing::warn!("cannot look for {place} after its import: {error}");
                return false;
            }
        };
        let mut is_done = true;
        for (folder, name) in &self.files {
            if !has_source {
                if media.open_file(*folder, name).is_ok() {
                    tracing::warn!(
                        "{} belongs to no document, and its source {place} is gone, so Depaper \
                         keeps it; import it again if you miss the document",
                        media.folder(*folder).join(name).display()
                    );
                }
                continue;
            }
            match lock.delete(*folder, name) {
                Ok(()) => tracing::debug!(name, "removed a file of an unfinished import"),
                Err(depaper_storage::Error::Missing { .. }) => {}
                Err(error) => {
                    tracing::warn!("cannot remove a file of an unfinished import: {error}");
                    is_done = false;
                }
            }
        }
        if !self.delete_source || !is_done {
            return is_done;
        }
        match self.source.delete(area, &self.identity) {
            Ok(()) => true,
            Err(error) => {
                tracing::error!("cannot delete {place} after its import: {error}");
                // Nobody can delete a file in a folder without the right to
                // write, however often it tries.
                error.kind() == io::ErrorKind::PermissionDenied
            }
        }
    }
}

pub(super) async fn delete(
    connection: &mut Connection,
    task: i64,
) -> Result<(), depaper_database::Error> {
    let delete = Query::delete()
        .from_table(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("task_id")).eq(task))
        .take();
    connection.execute(&delete).await?;
    Ok(())
}

/// The note of one attempt.
pub(super) async fn of_task(
    connection: &mut Connection,
    task: i64,
) -> Result<Option<Note>, depaper_database::Error> {
    let note = Query::select()
        .columns(["task_id", "note"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("task_id")).eq(task))
        .take();
    let row: Option<Row> = connection.fetch_optional(&note).await?;
    Ok(row.and_then(|row| Note::read(&row.note)))
}

/// The notes that no running import needs, with the number of their task.
pub(super) async fn of_ended(
    connection: &mut Connection,
) -> Result<Vec<(i64, Note)>, depaper_database::Error> {
    let running = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("status")).eq(Status::Started.name()))
        .take();
    let notes = Query::select()
        .columns(["task_id", "note"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("task_id")).not_in_subquery(running))
        .take();
    let rows: Vec<Row> = connection.fetch_all(&notes).await?;
    let notes = rows.into_iter().filter_map(|Row { task_id, note }| {
        let read = Note::read(&note);
        if read.is_none() {
            tracing::warn!(
                "cannot read the note about the unfinished import {task_id}: {}",
                escaped(&note)
            );
        }
        Some((task_id, read?))
    });
    Ok(notes.collect())
}

/// The names in the storage area that a note mentions.
pub(super) async fn sources(
    connection: &mut Connection,
) -> Result<Vec<Place>, depaper_database::Error> {
    let notes = Query::select()
        .columns(["task_id", "note"].map(Alias::new))
        .from(Alias::new(TABLE))
        .take();
    let rows: Vec<Row> = connection.fetch_all(&notes).await?;
    let notes = rows.iter().filter_map(|row| Note::read(&row.note));
    Ok(notes.map(|note| note.source).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_survives_the_database() {
        let note = Note {
            source: Place::Area("0f".into()),
            identity: Identity::from_text("1-2-3.4"),
            delete_source: true,
            files: vec![
                (Folder::Originals, "0000012.pdf".to_owned()),
                (Folder::ArchiveFiles, "0000012.pdf".to_owned()),
                (Folder::Thumbnails, "0000012.webp".to_owned()),
            ],
        };
        assert_eq!(Note::read(&note.to_json().to_string()), Some(note));
        assert_eq!(Note::read("{}"), None);
    }

    /// Follows a note about the file `12.pdf`, and returns whether the source
    /// and the stored file are still there.
    fn follow(source: Option<&str>, is_other: bool, delete_source: bool) -> (bool, bool) {
        let folder = tempfile::tempdir().unwrap();
        let media = MediaStore::open(folder.path()).unwrap();
        let area = Area::open(folder.path()).unwrap();
        let lock = media.lock(std::time::Duration::ZERO).unwrap();
        let stored = lock.store(Folder::Originals, "12.pdf", &mut &b"text"[..], None);
        stored.unwrap();
        let path = folder.path().join("letter.pdf");
        std::fs::write(&path, "text").unwrap();
        let identity = Identity::of(&std::fs::symlink_metadata(&path).unwrap());
        if source.is_none() || is_other {
            std::fs::remove_file(&path).unwrap();
        }
        if is_other {
            std::fs::write(&path, "another text").unwrap();
        }
        let note = Note {
            source: Place::Outside(path.clone()),
            identity,
            delete_source,
            files: vec![(Folder::Originals, "12.pdf".into())],
        };
        assert!(note.follow(&media, &lock, &area));
        assert!(note.follow(&media, &lock, &area));
        let stored = media.open_file(Folder::Originals, "12.pdf");
        (path.exists(), stored.is_ok())
    }

    #[test]
    fn a_file_without_a_document_goes_only_while_its_source_is_there() {
        assert_eq!(follow(Some("the same"), false, false), (true, false));
        assert_eq!(follow(Some("the same"), false, true), (false, false));
        assert_eq!(follow(None, false, true), (false, true));
        assert_eq!(follow(Some("another"), true, true), (true, true));
    }
}
