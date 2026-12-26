//! What is left to do after a version was read again, apart from the files that
//! have to go.
//!
//! A thumbnail has one fixed name, so a new one takes the place of the old one.
//! It waits beside it until the transaction with the new text is there. Then it
//! gets its place, and after that the database knows it.

use std::sync::Arc;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, OnConflict, Query};
use depaper_storage::{
    Error as StorageError, Folder, Identity, MediaLock, new_thumbnail_name, thumbnail_name,
};

use super::Inner;
use super::notes::{self, NewThumbnail, Note};
use crate::document::parts::FILES;
use crate::document::stored::{IDENTITIES, without_lost};
use crate::import::blocking;
use crate::label::lock_these;
use crate::live::Event;
use crate::object::repeated;
use crate::{Error, moves, reasons};

/// Brings the thumbnail to its place, unless it is there already. Without a
/// result, nobody has it anymore.
fn place(lock: &MediaLock, id: i64, new: &NewThumbnail) -> Result<Option<Identity>, StorageError> {
    let media = lock.media();
    let find = |name: &str| match media.read_identity(Folder::Thumbnails, name) {
        Ok((found, content)) => {
            let is_new = found.as_str() == new.identity || content == new.checksum;
            Ok(is_new.then_some(found))
        }
        Err(StorageError::Missing { .. }) => Ok(None),
        Err(error) => Err(error),
    };
    if let Some(found) = find(&new_thumbnail_name(id))? {
        lock.replace_thumbnail(id)?;
        return Ok(Some(found));
    }
    find(&thumbnail_name(id))
}

impl Inner {
    /// Gives new thumbnails their places. The result has the notes that somebody
    /// can go on with.
    pub(super) async fn place_thumbnails(
        &self,
        lock: &Arc<MediaLock>,
        notes: Vec<Note>,
    ) -> Result<Vec<Note>, Error> {
        let mut ready = Vec::with_capacity(notes.len());
        for note in notes {
            let Some(new) = note.new_thumbnail() else {
                ready.push(note);
                continue;
            };
            let (version, placed) = (note.version, new.clone());
            let lock = Arc::clone(lock);
            let found = match blocking(move || place(&lock, version, &placed)).await {
                Ok(found) => found,
                Err(error) => {
                    tracing::error!(
                        "cannot put the new thumbnail of the version {version} into its place, so \
                         the old one stays for now, and the server tries it again: {}",
                        reasons(&error)
                    );
                    continue;
                }
            };
            if found.is_none() {
                self.check_mounted().await?;
                tracing::warn!(
                    "the new thumbnail of the version {version} is gone, so the old one stays; \
                     document_thumbnails makes it again"
                );
            }
            let noted = found.map(|identity| NewThumbnail {
                identity: identity.as_str().into(),
                ..new
            });
            let left = repeated(|| async {
                let mut transaction = self.archive.database().begin().await?;
                let left = end(&mut transaction, version, noted.as_ref()).await?;
                transaction.commit().await?;
                Ok::<_, Error>(left)
            });
            ready.extend(left.await?);
        }
        Ok(ready)
    }

    /// Somebody can remove the document at any moment, and does not need the lock of
    /// the media folder for it. The note of the removal has all files of this one, so it
    /// must not get lost.
    pub(super) async fn save_renewal(&self, note: &Note) -> Result<bool, Error> {
        repeated(|| async {
            let mut transaction = self.archive.database().begin().await?;
            let Some((document, _)) = version_row(&mut transaction, note.version).await? else {
                return Ok(false);
            };
            lock_these(&mut transaction, &[document]).await?;
            let there = notes::read(&mut transaction, Some(&[note.version])).await?;
            if !there.iter().any(|there| there.renewal.is_some()) {
                return Ok(false);
            }
            note.save(&mut transaction).await?;
            transaction.commit().await?;
            Ok::<_, Error>(true)
        })
        .await
    }

    /// Gives the new archive file the name of the old one, if that one is gone.
    pub(super) async fn name_archive_file(
        &self,
        lock: &Arc<MediaLock>,
        mut note: Note,
    ) -> Result<(), Error> {
        let version = note.version;
        let Some(renewal) = &mut note.renewal else {
            return Ok(());
        };
        let is_there = |name: &str| {
            let place = (Folder::ArchiveFiles, name.to_owned());
            note.files.iter().any(|file| file.place() == place)
        };
        let returned = renewal.archive.take_if(|archive| !is_there(&archive.name));
        let Some(returned) = returned else {
            return Ok(());
        };
        let mut connection = self.archive.database().connection().await?;
        let document = version_row(&mut connection, version).await?;
        drop(connection);
        let has_name = match (&self.moves, document) {
            (Some(moves), Some((document, _))) => {
                let this = (document, version);
                moves.return_name(lock, this, &returned).await?
            }
            _ => false,
        };
        if !has_name {
            self.look_at_names(version).await?;
        }
        self.save_renewal(&note).await?;
        Ok(())
    }

    /// Perhaps the archive file of a version can get a better name now.
    pub(super) async fn look_at_names(&self, version: i64) -> Result<(), Error> {
        let mut transaction = self.archive.database().begin().await?;
        let Some((document, _)) = version_row(&mut transaction, version).await? else {
            return Ok(());
        };
        moves::mark(&mut transaction, &[document]).await?;
        transaction.commit().await?;
        self.archive.follow_names_of(document);
        Ok(())
    }
}

/// The database has the new thumbnail from now on. Somebody can have removed the
/// document meanwhile, and its note is another one then.
async fn end(
    connection: &mut Connection,
    version: i64,
    new: Option<&NewThumbnail>,
) -> Result<Option<Note>, Error> {
    let Some((document, _)) = version_row(connection, version).await? else {
        return Ok(notes::read(connection, Some(&[version])).await?.pop());
    };
    lock_these(connection, &[document]).await?;
    let row = version_row(connection, version).await?;
    let note = notes::read(connection, Some(&[version])).await?.pop();
    let (Some((_, lost)), Some(mut note)) = (row, note) else {
        return Ok(None);
    };
    let Some(renewal) = &mut note.renewal else {
        return Ok(Some(note));
    };
    renewal.thumbnail = None;
    if let Some(new) = new {
        let columns = ["file_id", "thumbnail", "thumbnail_checksum"].map(Alias::new);
        let again = OnConflict::column(columns[0].clone())
            .update_columns(columns[1..].iter().cloned())
            .to_owned();
        let known = Query::insert()
            .into_table(Alias::new(IDENTITIES))
            .columns(columns)
            .values_panic([
                version.into(),
                new.identity.as_str().into(),
                new.checksum.as_str().into(),
            ])
            .on_conflict(again)
            .take();
        connection.execute(&known).await?;
        let lost = lost.as_deref();
        let update = Query::update()
            .table(Alias::new(FILES))
            .value(Alias::new("has_own_thumbnail"), true)
            .value(
                Alias::new("lost_files"),
                without_lost(lost, Folder::Thumbnails),
            )
            .and_where(Expr::col(Alias::new("id")).eq(version))
            .take();
        connection.execute(&update).await?;
    }
    note.save(connection).await?;
    // Whoever shows the document asks for the thumbnail again.
    Event::documents_changed(connection, &[document]).await?;
    Ok(Some(note))
}

/// The document of a version, and its lost files.
async fn version_row(
    connection: &mut Connection,
    version: i64,
) -> Result<Option<(i64, Option<String>)>, Error> {
    let row = Query::select()
        .columns(["document_id", "lost_files"].map(Alias::new))
        .from(Alias::new(FILES))
        .and_where(Expr::col(Alias::new("id")).eq(version))
        .take();
    Ok(connection.fetch_optional(&row).await?)
}
