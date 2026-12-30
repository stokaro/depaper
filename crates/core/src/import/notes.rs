//! Notes in the database about the files of imports.
//!
//! The media folder and the database are two systems, and the server can stop
//! between them. So an import writes down which files it is going to store
//! before it stores them. The transaction that creates the document changes the
//! note: from then on, the files belong to the document, and the source can go.
//! Whoever finds a note without a running import does what it says.
//!
//! An operation on pages can have files too, which wait for their imports. If
//! it ends without them, a note says that nobody needs these files.

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, FromRow, escaped};
use depaper_storage::{Error as StorageError, Folder, Identity, MediaLock, MediaStore};
use depaper_tasks::Status;
use serde_json::{Value, json};

use super::area::Area;
use super::place::{FolderFile, Place};
use crate::FilePlace;

const TABLE: &str = "depaper_unfinished_imports";

/// A file that an import stores.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OwnFile {
    pub folder: Folder,
    /// Below the folder.
    pub name: String,
    /// The import knows its file before the file has this name. paperless-ngx
    /// v3.6.3 gives the same numbers to other documents after a way back, so
    /// another file with this name can be an original there.
    pub identity: Identity,
}

pub(super) type StoredFiles = Vec<OwnFile>;

impl OwnFile {
    /// Whether the file with this name is this one. Nobody has it, or it is the
    /// file of somebody else: both are `false`.
    pub(crate) fn is_there(&self, media: &MediaStore) -> Result<bool, StorageError> {
        let file = match media.open_file(self.folder, &self.name) {
            Err(StorageError::Missing { .. }) => return Ok(false),
            file => file?,
        };
        let metadata = file.metadata().map_err(|source| StorageError::Io {
            path: self.path(media),
            source,
        })?;
        let is_ours = Identity::of(&metadata) == self.identity;
        if !is_ours {
            tracing::warn!(
                "{} is not the file that an interrupted import stored there, so it stays",
                self.path(media).display()
            );
        }
        Ok(is_ours)
    }

    /// A restore note records the digest too. An in-place edit can keep
    /// the inode, length and modification time of the prepared copy.
    pub fn delete_restored(
        &self,
        media: &MediaStore,
        lock: &MediaLock,
        known: &HashSet<FilePlace>,
        checksum: &str,
    ) -> Result<(), StorageError> {
        if known.contains(&self.place()) || !self.is_there(media)? {
            return Ok(());
        }
        if media.checksum(self.folder, &self.name)?.sha256 != checksum {
            tracing::warn!(
                "a file of an interrupted restore has changed, so it stays in the media folder"
            );
            return Ok(());
        }
        // Check the identity again after reading the file.
        self.delete(media, lock, known)
    }

    /// Deletes the file, and never another one with its name. `known` has the
    /// names that something else knows.
    pub fn delete(
        &self,
        media: &MediaStore,
        lock: &MediaLock,
        known: &HashSet<FilePlace>,
    ) -> Result<(), StorageError> {
        if !self.is_there(media)? {
            return Ok(());
        }
        if known.contains(&self.place()) {
            tracing::warn!(
                "{} is noted for an interrupted import, and something else knows its name, so it \
                 stays",
                self.path(media).display()
            );
            return Ok(());
        }
        lock.delete(self.folder, &self.name)?;
        tracing::debug!(self.name, "removed a file of an unfinished import");
        Ok(())
    }

    pub fn place(&self) -> FilePlace {
        (self.folder, self.name.clone())
    }

    fn path(&self, media: &MediaStore) -> PathBuf {
        media.folder(self.folder).join(&self.name)
    }
}

const FOLDERS: [(Folder, &str); 6] = [
    (Folder::Originals, "originals"),
    (Folder::ArchiveFiles, "archive"),
    (Folder::Thumbnails, "thumbnails"),
    (Folder::ShareLinkBundles, "share_link_bundles"),
    (Folder::ScanSources, "scan_sources"),
    (Folder::Logo, "logo"),
];

fn word(folder: Folder) -> Option<&'static str> {
    let mut folders = FOLDERS.iter();
    let (_, word) = folders.find(|(known, _)| *known == folder)?;
    Some(word)
}

fn folder_of(word: &Value) -> Option<Folder> {
    let word = word.as_str()?;
    let mut folders = FOLDERS.iter();
    let (folder, _) = folders.find(|(_, known)| *known == word)?;
    Some(*folder)
}

/// Files of an export whose documents are not in the database yet. The number of such a note is
/// below 0, because it belongs to no task. The transaction with the documents deletes it.
///
/// Only [`restore`](crate::restore) follows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExportNote {
    /// A database connection can go away while an import still runs.
    pub attempt: uuid::Uuid,
    pub export: PathBuf,
    pub zip_checksum: Option<String>,
    /// Each destination with its version, content checksum and source name.
    pub files: Vec<(OwnFile, Option<i64>, String, String)>,
    /// The files that the export does not have, although the version had them.
    pub left_out: Vec<(i64, Folder)>,
}

impl ExportNote {
    fn to_json(&self) -> Value {
        let files = self
            .files
            .iter()
            .filter_map(|(file, version, checksum, from)| {
                let word = word(file.folder)?;
                Some(json!([
                    word,
                    file.name,
                    file.identity.as_str(),
                    version,
                    checksum,
                    from
                ]))
            });
        let left_out = self.left_out.iter();
        let left_out = left_out.filter_map(|(id, folder)| Some(json!([id, word(*folder)?])));
        json!({
            "attempt": self.attempt.to_string(),
            "export": self.export.to_string_lossy(),
            "zip_checksum": self.zip_checksum,
            "files": files.collect::<Vec<_>>(),
            "left_out": left_out.collect::<Vec<_>>(),
        })
    }

    pub(crate) fn read(text: &str) -> Option<Self> {
        let note: Value = serde_json::from_str(text).ok()?;
        let files = note["files"].as_array()?.iter().map(|file| {
            let own = OwnFile {
                folder: folder_of(&file[0])?,
                name: file[1].as_str()?.into(),
                identity: Identity::from_text(file[2].as_str()?),
            };
            Some((
                own,
                file[3].as_i64(),
                file[4].as_str()?.to_owned(),
                file[5].as_str()?.to_owned(),
            ))
        });
        let left_out = note["left_out"].as_array()?.iter();
        let left_out = left_out.map(|one| Some((one[0].as_i64()?, folder_of(&one[1])?)));
        Some(Self {
            attempt: note["attempt"].as_str()?.parse().ok()?,
            export: note["export"].as_str()?.into(),
            zip_checksum: note["zip_checksum"].as_str().map(str::to_owned),
            files: files.collect::<Option<_>>()?,
            left_out: left_out.collect::<Option<_>>()?,
        })
    }

    pub async fn write(
        &self,
        connection: &mut Connection,
        number: i64,
    ) -> Result<(), depaper_database::Error> {
        debug_assert!(number < 0);
        // Never replace a note of a different process after losing the advisory lock.
        insert_note(connection, number, &self.to_json()).await
    }

    /// The numbers of all such notes.
    pub async fn numbers(connection: &mut Connection) -> Result<Vec<i64>, depaper_database::Error> {
        let numbers = Query::select()
            .column(Alias::new("task_id"))
            .from(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("task_id")).lt(0))
            .order_by(Alias::new("task_id"), Order::Desc)
            .take();
        let numbers: Vec<(i64,)> = connection.fetch_all(&numbers).await?;
        Ok(numbers.into_iter().map(|(number,)| number).collect())
    }

    /// Nothing if the note is gone or nobody can read it.
    pub async fn of(
        connection: &mut Connection,
        number: i64,
    ) -> Result<Option<Self>, depaper_database::Error> {
        let note = Query::select()
            .columns(["task_id", "note"].map(Alias::new))
            .from(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("task_id")).eq(number))
            .lock(depaper_database::sea_query::LockType::Update)
            .take();
        let row: Option<Row> = connection.fetch_optional(&note).await?;
        Ok(row.and_then(|row| Self::read(&row.note)))
    }
}

/// What is left to do for one attempt of an import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Note {
    pub source: Place,
    /// Which file was at the place of the source.
    pub identity: Identity,
    /// Nobody needs the source any more. This deletes only the copy of an upload. A file
    /// in the folder of a user goes another way, see
    /// [`removals`](super::removals).
    pub delete_source: bool,
    /// Files without a document.
    pub files: StoredFiles,
}

/// What is left to do after the end of a task.
pub(super) enum Left {
    Import(Note),
    /// The names of files in the storage area that nobody needs.
    Files(Vec<String>),
}

impl Left {
    fn read(text: &str) -> Option<Self> {
        if let Some(note) = Note::read(text) {
            return Some(Self::Import(note));
        }
        let note: Value = serde_json::from_str(text).ok()?;
        let names = note[UNNEEDED].as_array()?.iter();
        let names = names.map(|name| Some(name.as_str()?.to_owned()));
        Some(Self::Files(names.collect::<Option<_>>()?))
    }
}

const UNNEEDED: &str = "unneeded";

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
        let files = self.files.iter().filter_map(|file| {
            let word = word(file.folder)?;
            Some(json!([word, file.name, file.identity.as_str()]))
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
            Some(OwnFile {
                folder: folder_of(&file[0])?,
                name: file[1].as_str()?.into(),
                identity: Identity::from_text(file[2].as_str()?),
            })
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
        write(connection, task, &self.to_json()).await
    }

    /// Whether somebody has to look into the folder of a user before
    /// [`Self::follow`].
    pub fn asks_folder(&self) -> Option<&FolderFile> {
        match &self.source {
            Place::Folder(file) if !self.delete_source && !self.files.is_empty() => Some(file),
            _ => None,
        }
    }

    /// Does what the note says, and returns whether nothing is left to do.
    ///
    /// The files go only while their source is there. Without it, one of them
    /// can be the last copy: the database is perhaps an old backup, and does
    /// not know the document yet. `has_source` is the answer for
    /// [`Self::asks_folder`], if somebody knows it. Such a folder can be a share
    /// that hangs, so nobody looks there while others wait for the lock.
    ///
    /// The archive has the content of a superfluous file, so its folder does not
    /// matter.
    ///
    /// `known` has the names that something else knows, see
    /// [`holders`](crate::document::holders).
    pub fn follow(
        &self,
        media: &MediaStore,
        lock: &MediaLock,
        area: &Area,
        known: &HashSet<FilePlace>,
        has_source: Option<bool>,
    ) -> bool {
        let place = self.source.path(area);
        let place = escaped(place.display());
        let has_source = match &self.source {
            // No other file can have this name.
            Place::Area(name) => match area.open_file(name) {
                Ok(_) => true,
                Err(error) if error.kind() == io::ErrorKind::NotFound => false,
                Err(error) => {
                    tracing::warn!("cannot look for {place} after its import: {error}");
                    return false;
                }
            },
            Place::Folder(_) => match (self.asks_folder(), has_source) {
                (None, _) => true,
                (_, Some(has_source)) => has_source,
                (_, None) => return false,
            },
        };
        let mut is_done = true;
        for file in &self.files {
            if !has_source {
                if file.is_there(media).unwrap_or_default() {
                    tracing::warn!(
                        "{} belongs to no document, and its source {place} is gone, so Depaper \
                         keeps it; import it again if you miss the document",
                        file.path(media).display()
                    );
                }
                continue;
            }
            if let Err(error) = file.delete(media, lock, known) {
                tracing::warn!("cannot remove a file of an unfinished import: {error}");
                is_done = false;
            }
        }
        let Place::Area(name) = &self.source else {
            return is_done;
        };
        if !self.delete_source || !is_done {
            return is_done;
        }
        match area.delete(name) {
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

/// Notes that nobody needs these files in the storage area anymore. Call it in
/// the transaction that ends their task.
pub(crate) async fn write_unneeded(
    connection: &mut Connection,
    task: i64,
    names: &[String],
) -> Result<(), depaper_database::Error> {
    write(connection, task, &json!({ UNNEEDED: names })).await
}

async fn write(
    connection: &mut Connection,
    task: i64,
    note: &Value,
) -> Result<(), depaper_database::Error> {
    delete(connection, task).await?;
    insert_note(connection, task, note).await
}

async fn insert_note(
    connection: &mut Connection,
    task: i64,
    note: &Value,
) -> Result<(), depaper_database::Error> {
    let insert = Query::insert()
        .into_table(Alias::new(TABLE))
        .columns(["task_id", "note"].map(Alias::new))
        .values_panic([task.into(), note.to_string().into()])
        .take();
    connection.execute(&insert).await?;
    Ok(())
}

pub(crate) async fn delete(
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

/// The notes that no running task needs, with the number of their task.
pub(super) async fn of_ended(
    connection: &mut Connection,
) -> Result<Vec<(i64, Left)>, depaper_database::Error> {
    // A source yields its worker until all children have ended. It still
    // needs the identity of the input to finish the import.
    let sources = Query::select()
        .column(Alias::new("task_id"))
        .from(Alias::new("depaper_scan_sources"))
        .take();
    let running = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_tasks"))
        .and_where(
            Expr::col(Alias::new("status"))
                .eq(Status::Started.name())
                .or(Expr::col(Alias::new("status"))
                    .eq(Status::Pending.name())
                    .and(Expr::col(Alias::new("id")).in_subquery(sources))),
        )
        .take();
    let notes = Query::select()
        .columns(["task_id", "note"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("task_id")).not_in_subquery(running))
        // The others belong to the import of an export.
        .and_where(Expr::col(Alias::new("task_id")).gte(0))
        .take();
    let rows: Vec<Row> = connection.fetch_all(&notes).await?;
    let notes = rows.into_iter().filter_map(|Row { task_id, note }| {
        let read = Left::read(&note);
        if read.is_none() {
            tracing::warn!(
                "cannot read the note about the unfinished task {task_id}: {}",
                escaped(&note)
            );
        }
        Some((task_id, read?))
    });
    Ok(notes.collect())
}

/// The files in all notes, with the number of their task. Nobody follows a note
/// that nobody can read, so it holds no name.
pub(crate) async fn noted_places(
    connection: &mut Connection,
    already_checked: Option<(uuid::Uuid, i64)>,
) -> Result<Vec<(i64, FilePlace)>, depaper_database::Error> {
    let mut notes = Query::select()
        .columns(["task_id", "note"].map(Alias::new))
        .from(Alias::new(TABLE))
        .take();
    // Restore notes are inserted once. A process can lose its database
    // lock, so the numbers alone cannot identify its notes. The prefix
    // comes from ExportNote::to_json. An unfamiliar spelling still goes
    // through the normal reader. Other callers always read every note.
    if let Some((attempt, first)) = already_checked {
        let task = || Expr::col(Alias::new("task_id"));
        let prefix = format!(r#"{{"attempt":"{attempt}",%"#);
        notes.and_where(
            task()
                .lt(first)
                .or(task().gte(0))
                .or(Expr::col(Alias::new("note")).not_like(prefix)),
        );
    }
    let rows: Vec<Row> = connection.fetch_all(&notes).await?;
    let places = rows.iter().flat_map(|row| {
        let files = match Note::read(&row.note) {
            Some(note) => note.files,
            None => ExportNote::read(&row.note).map_or_else(Vec::new, |note| {
                let files = note.files.into_iter();
                files.map(|(file, ..)| file).collect()
            }),
        };
        files.into_iter().map(|file| (row.task_id, file.place()))
    });
    Ok(places.collect())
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
    use super::super::place::FolderFile;
    use super::*;

    #[test]
    fn a_note_survives_the_database() {
        let note = Note {
            source: Place::Area("0f".into()),
            identity: Identity::from_text("1-2-3.4"),
            delete_source: true,
            files: [
                (Folder::Originals, "0000012.pdf"),
                (Folder::ArchiveFiles, "0000012.pdf"),
                (Folder::Thumbnails, "0000012.webp"),
            ]
            .map(|(folder, name)| OwnFile {
                folder,
                name: name.into(),
                identity: Identity::from_text("4-5-6.7"),
            })
            .into(),
        };
        assert_eq!(Note::read(&note.to_json().to_string()), Some(note));
        assert_eq!(Note::read("{}"), None);
    }

    #[tokio::test]
    async fn a_restore_reads_other_attempts_and_ordinary_imports() {
        use depaper_database::{Database, DatabaseSettings};
        use sqlx::sqlite::SqliteConnectOptions;
        use sqlx::{ConnectOptions, Connection as _};

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("notes.sqlite3");
        let options = SqliteConnectOptions::new().filename(&path);
        let mut empty = options.create_if_missing(true).connect().await.unwrap();
        let table = include_str!(
            "../../../database/layout/sqlite/0000000005_add_unfinished_imports.up.sql"
        );
        sqlx::raw_sql(table).execute(&mut empty).await.unwrap();
        empty.close().await.unwrap();
        let database = Database::connect(&DatabaseSettings::sqlite(path))
            .await
            .unwrap();
        let mut connection = database.writer().await.unwrap();
        let file = |name: &str| OwnFile {
            folder: Folder::Originals,
            name: name.into(),
            identity: Identity::from_text("4-5-6.7"),
        };
        let own = uuid::Uuid::new_v4();
        let other = uuid::Uuid::new_v4();
        for (number, attempt, name) in [
            (-1, own, "first.txt"),
            (-2, other, "second.txt"),
            (-3, own, "third.txt"),
        ] {
            ExportNote {
                attempt,
                export: "/backup".into(),
                zip_checksum: None,
                files: vec![(file(name), Some(-number), "ab".into(), name.into())],
                left_out: Vec::new(),
            }
            .write(&mut connection, number)
            .await
            .unwrap();
        }
        let mut task = Note::new(Place::Area("0f".into()), Identity::from_text("2-3-4.5"));
        task.files.push(file("ordinary.txt"));
        task.write(&mut connection, 4).await.unwrap();

        let numbers = |places: Vec<(i64, FilePlace)>| {
            let mut ids: Vec<_> = places.into_iter().map(|(id, _)| id).collect();
            ids.sort_unstable();
            ids
        };
        let read = noted_places(&mut connection, None).await.unwrap();
        assert_eq!(numbers(read), [-3, -2, -1, 4]);
        let remaining = noted_places(&mut connection, Some((own, -3)))
            .await
            .unwrap();
        assert_eq!(numbers(remaining), [-2, 4]);
        let shorter = noted_places(&mut connection, Some((own, -1)))
            .await
            .unwrap();
        assert_eq!(numbers(shorter), [-3, -2, 4]);
    }

    #[test]
    fn a_note_about_an_export_survives_the_database() {
        let file = |folder, name: &str| OwnFile {
            folder,
            name: name.into(),
            identity: Identity::from_text("4-5-6.7"),
        };
        let note = ExportNote {
            attempt: uuid::Uuid::new_v4(),
            export: "/backup/2026".into(),
            zip_checksum: None,
            files: vec![
                (
                    file(Folder::Originals, "2024/a.pdf"),
                    Some(7),
                    "ab".into(),
                    "a.pdf".into(),
                ),
                (
                    file(Folder::Logo, "logo.png"),
                    None,
                    "cd".into(),
                    "logo.png".into(),
                ),
            ],
            left_out: vec![(7, Folder::ArchiveFiles)],
        };
        let text = note.to_json().to_string();
        assert_eq!(ExportNote::read(&text), Some(note));
        // The server takes it for no note of a task.
        assert_eq!(Note::read(&text), None);
    }

    /// Where the source of a note was, and whether it is there now.
    #[derive(Clone, Copy)]
    enum Source {
        Area(bool),
        /// In the folder of a user. Perhaps nobody knows whether it is there.
        Folder(Option<bool>),
    }

    /// Follows a note about the file `12.pdf`. The result says whether nothing is
    /// left to do, and whether the source and the stored file are still there.
    /// `is_replaced` puts the file of another program at the place of the stored one.
    fn follow(
        source: Source,
        delete_source: bool,
        is_replaced: bool,
        known: &[&str],
    ) -> (bool, bool, bool) {
        let folder = tempfile::tempdir().unwrap();
        let media = MediaStore::open(folder.path()).unwrap();
        let area = Area::open(folder.path()).unwrap();
        let lock = media.lock(std::time::Duration::ZERO).unwrap();
        let text = || &b"text"[..];
        let prepared = lock.prepare(Folder::Originals, "12.pdf", &mut text(), None);
        let prepared = prepared.unwrap();
        let own = OwnFile {
            folder: Folder::Originals,
            name: "12.pdf".into(),
            identity: Identity::of(&prepared.metadata().unwrap()),
        };
        if is_replaced {
            // The same content, because the user sends the same file there.
            std::fs::write(own.path(&media), text()).unwrap();
        } else {
            prepared.keep(&lock).unwrap();
        }
        let identity = Identity::from_text("1-2-3.4");
        let (place, is_there, has_source) = match source {
            Source::Area(is_there) => (Place::Area("0f".into()), is_there, None),
            Source::Folder(is_there) => {
                let file = FolderFile {
                    folder: folder.path().into(),
                    name: "letter.pdf".into(),
                    identity: identity.clone(),
                };
                (Place::Folder(file), true, is_there)
            }
        };
        let path = place.path(&area);
        if is_there {
            std::fs::write(&path, "text").unwrap();
        }
        let note = Note {
            source: place,
            identity,
            delete_source,
            files: vec![own],
        };
        let known = known.iter().map(|name| (Folder::Originals, (*name).into()));
        let known = known.collect();
        let is_done = note.follow(&media, &lock, &area, &known, has_source);
        // Nothing changes when a server has stopped before it deleted the note.
        if is_done && !matches!(source, Source::Area(_)) {
            assert!(note.follow(&media, &lock, &area, &known, has_source));
        }
        let stored = media.open_file(Folder::Originals, "12.pdf");
        (is_done, path.exists(), stored.is_ok())
    }

    #[test]
    fn a_file_without_a_document_goes_only_while_its_source_is_there() {
        let follow = |source, delete| follow(source, delete, false, &[]);
        assert_eq!(follow(Source::Area(true), false), (true, true, false));
        assert_eq!(follow(Source::Area(true), true), (true, false, false));
        assert_eq!(follow(Source::Area(false), true), (true, false, true));
        let folder = |is_there| Source::Folder(Some(is_there));
        assert_eq!(follow(folder(true), false), (true, true, false));
        assert_eq!(follow(folder(false), false), (true, true, true));
        // The share does not answer.
        assert_eq!(follow(Source::Folder(None), false), (false, true, true));
    }

    /// Another worker deletes such a file, see [`removals`](super::super::removals).
    #[test]
    fn a_note_deletes_nothing_in_the_folder_of_a_user() {
        for is_there in [None, Some(true), Some(false)] {
            let followed = follow(Source::Folder(is_there), true, false, &[]);
            assert_eq!(followed, (true, true, false));
        }
    }

    #[test]
    fn the_file_of_another_program_with_the_same_name_stays() {
        let follow = |source, delete| follow(source, delete, true, &[]);
        assert_eq!(follow(Source::Area(true), false), (true, true, true));
        assert_eq!(follow(Source::Area(true), true), (true, false, true));
        assert_eq!(follow(Source::Area(false), true), (true, false, true));
    }

    /// The number of a file, its size and its time can come again.
    #[test]
    fn a_file_with_a_name_that_something_else_knows_stays() {
        let follow = |known| follow(Source::Area(true), true, false, known);
        assert_eq!(follow(&["12.pdf"]), (true, false, true));
        assert_eq!(follow(&["13.pdf"]), (true, false, false));
    }
}
