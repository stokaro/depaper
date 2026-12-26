//! Opening the files of a version while they can get other names.
//!
//! A reader asks the database for a path and opens it a moment later. In
//! between, the file can get another name, and its old one can go to another
//! document, whose readers are other people. So an open file counts only if
//! Depaper knows it, or if the database still says the same afterward.

use std::fs::{File, Metadata};
use std::time::Duration;

use depaper_database::sea_query::{Alias, ExprTrait, Query};
use depaper_database::{FromRow, PathColumn};
use depaper_storage::{Error as StorageError, Folder, MediaStore};
use tokio::time::sleep;

use super::parts::FILES;
use super::stored::{FileCheck, Location, StoredVersion};
use crate::access::column;
use crate::import::blocking;
use crate::{Actor, Archive, Error, Kind, moves};

/// How often a reader looks at files that move again and again.
const ROUNDS: u32 = 20;

/// A file without a second name has none at its old place for this long.
const PAUSE: Duration = Duration::from_millis(10);

/// An open file of a version.
#[derive(Debug)]
pub struct OpenedFile {
    pub folder: Folder,
    /// Where it was, below the folder.
    pub path: String,
    pub file: File,
    pub metadata: Metadata,
    pub check: FileCheck,
}

/// Why nobody can open a file of a version.
#[derive(Debug)]
pub enum NotOpened {
    /// See [`Location::Lost`].
    Lost,
    Storage(StorageError),
    Archive(Error),
}

/// What the database says about the files of a version now.
#[derive(FromRow)]
struct Now {
    original_path: Option<String>,
    archive_path: Option<String>,
    archive_checksum: Option<String>,
    moved_at: Option<i64>,
    note: Option<String>,
}

impl Now {
    /// Whether the files have moved since somebody asked for this version, or whether
    /// there is another archive file.
    fn is_after(&self, version: &StoredVersion) -> bool {
        let names = [
            &self.original_path,
            &self.archive_path,
            &self.archive_checksum,
        ];
        names != version.names() || self.moved_at != version.moved_at()
    }
}

/// A file at a place, and whether it is the one that Depaper has seen before.
fn open(
    media: &MediaStore,
    version: &StoredVersion,
    folder: Folder,
    path: String,
) -> Result<(OpenedFile, bool), StorageError> {
    let file = media.open_file(folder, &path)?;
    let metadata = file.metadata().map_err(|source| StorageError::Io {
        path: media.folder(folder).join(&path),
        source,
    })?;
    let is_known = version.knows(folder, &metadata);
    let check = version.check(media, folder, &path, &metadata)?;
    let opened = OpenedFile {
        folder,
        path,
        file,
        metadata,
        check,
    };
    Ok((opened, is_known))
}

impl Archive {
    /// Opens the original or the archive file of a version. If the files have
    /// moved since somebody asked for the version, it has the present names
    /// afterward.
    ///
    /// The file can still be another one, see [`FileCheck::Other`].
    pub async fn open_version(
        &self,
        actor: &Actor,
        media: &MediaStore,
        version: &mut StoredVersion,
        folder: Folder,
    ) -> Result<OpenedFile, NotOpened> {
        let mut has_missed = false;
        let mut round = 0;
        loop {
            round += 1;
            let place = match folder {
                Folder::ArchiveFiles => version.archive().unwrap_or(Location::Lost),
                _ => version.original(),
            };
            let Location::At(folder, path) = place else {
                return Err(NotOpened::Lost);
            };
            let opened = {
                let (media, version, path) = (media.clone(), version.clone(), path.clone());
                blocking(move || open(&media, &version, folder, path)).await
            };
            let opened = match opened {
                Ok((opened, true)) => return Ok(opened),
                Ok((opened, false)) => Ok(opened),
                Err(error) => Err(error),
            };
            let now = self.names_now(version.id).await?;
            if now.is_after(version) && round < ROUNDS {
                *version = self.stored_again(actor, version).await?;
                has_missed = false;
                continue;
            }
            let error = match opened {
                // The name was its own the whole time.
                Ok(opened) => return Ok(opened),
                Err(error) => error,
            };
            let noted = now.note.as_deref().and_then(|note| {
                let is_this = (version.id, folder, &*path);
                moves::noted_move(version.document_id, note, is_this)
            });
            let Some(noted) = noted else {
                // A move can have ended without a trace since the first look.
                if has_missed || round >= ROUNDS {
                    return Err(NotOpened::Storage(error));
                }
                has_missed = true;
                continue;
            };
            let (media, can_be_changed) = (media.clone(), !version.has_notes());
            let moved = blocking(move || moves::open_moved(&media, &noted, can_be_changed));
            match moved.await {
                Ok(Some((path, file, metadata))) => {
                    // The name was its own only while this note was there.
                    let then = self.names_now(version.id).await?;
                    if then.note == now.note && !then.is_after(version) {
                        return Ok(OpenedFile {
                            folder,
                            path,
                            file,
                            metadata,
                            check: FileCheck::Known,
                        });
                    }
                    if round >= ROUNDS {
                        return Err(NotOpened::Storage(error));
                    }
                    has_missed = false;
                }
                _ if round >= ROUNDS => return Err(NotOpened::Storage(error)),
                _ => sleep(PAUSE).await,
            }
        }
    }

    /// Whether the files of this version can have other names since somebody
    /// asked for it. Whoever reads a file by its path asks this afterward.
    pub(crate) async fn has_moved(&self, version: &StoredVersion) -> Result<bool, Error> {
        Ok(self.names_now(version.id).await?.is_after(version))
    }

    async fn names_now(&self, version: i64) -> Result<Now, Error> {
        let (documents, notes) = (Kind::Document.place().table, "depaper_unfinished_moves");
        let [original, archive] = PathColumn::ALL.map(PathColumn::name);
        let now = Query::select()
            .exprs([original, archive, "archive_checksum"].map(|name| column(FILES, name)))
            .expr(column(documents, "moved_at"))
            .expr(column(notes, "note"))
            .from(Alias::new(FILES))
            .inner_join(
                Alias::new(documents),
                column(FILES, "document_id").equals((Alias::new(documents), Alias::new("id"))),
            )
            .left_join(
                Alias::new(notes),
                column(notes, "document_id").equals((Alias::new(documents), Alias::new("id"))),
            )
            .and_where(column(FILES, "id").eq(version))
            .take();
        let mut connection = self.database().connection().await?;
        let now = connection.fetch_optional(&now).await?;
        now.ok_or(Error::NotFound)
    }
}

impl From<Error> for NotOpened {
    fn from(error: Error) -> Self {
        Self::Archive(error)
    }
}
