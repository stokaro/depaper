//! The ZIP files that no bundle has anymore. `crate::bundle` writes a note about each
//! of them, and here the files go.
//!
//! A name in a note is the random address of its link, so nobody else ever gets it.
//! A file without a note stays, whatever it is. No line of the log has a name.

use std::collections::BTreeSet;

use depaper_database::counted;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use depaper_storage::{Error as StorageError, Folder, LOCK_LIMIT, MediaStore};
use tokio::time::timeout;

use super::{LONGEST_WAIT, OldFiles, Trash};
use crate::bundle::UNFINISHED;
use crate::document::holders::old_data;
use crate::import::blocking;
use crate::{Archive, Error, reasons};

impl Trash {
    /// Removes the ZIP files that no bundle has anymore. A request waits only for a
    /// moment, and the work goes on without it.
    pub async fn remove_bundle_files(&self) {
        let trash = self.clone();
        let work = tokio::spawn(async move {
            let inner = &trash.0;
            remove_bundle_files(&inner.archive, &inner.media, inner.old_files.as_ref()).await;
        });
        if timeout(LONGEST_WAIT, work).await.is_err() {
            tracing::info!("the files of removed bundles go as soon as the media folder is free");
        }
    }
}

/// Removes the ZIP files that have a note. Those that have to stay for now keep their
/// notes.
pub(crate) async fn remove_bundle_files(
    archive: &Archive,
    media: &MediaStore,
    old_files: Option<&OldFiles>,
) {
    if let Err(error) = follow(archive, media, old_files).await {
        let reason = match &error {
            Error::Storage(error) => error.without_path(),
            error => reasons(error),
        };
        tracing::error!(
            "the ZIP files of removed bundles stay for now, and the server tries it again at its \
             next start and when it removes old bundles: {reason}"
        );
    }
}

async fn noted(archive: &Archive) -> Result<Vec<(String, String)>, Error> {
    let notes = Query::select()
        .columns([Alias::new("path"), Alias::new("file_checksum")])
        .from(Alias::new(UNFINISHED))
        .take();
    let mut connection = archive.database().connection().await?;
    Ok(connection.fetch_all(&notes).await?)
}

async fn follow(
    archive: &Archive,
    media: &MediaStore,
    old_files: Option<&OldFiles>,
) -> Result<(), Error> {
    if noted(archive).await?.is_empty() {
        return Ok(());
    }
    let lock = {
        let media = media.clone();
        blocking(move || media.lock(LOCK_LIMIT)).await?
    };
    // An export can still need a file from its snapshot. The lock keeps a
    // new snapshot from starting until we have removed these files.
    let files = media.clone();
    if blocking(move || files.is_exported()).await? {
        return Ok(());
    }
    // Whoever gives a name to a new file has the lock from the note to its end. So
    // these notes are about files that are really of no use.
    let mut paths = noted(archive).await?;
    let mut connection = archive.database().connection().await?;
    let has_old_data = connection.fetch_optional::<(i32,)>(&old_data()).await?;
    drop(connection);
    if has_old_data.is_some() {
        let unknown = |reason: String| Error::OldFilesUnknown(reason);
        let old_files =
            old_files.ok_or_else(|| unknown("this program has not looked for it".into()))?;
        let places = paths.iter().map(|(path, _)| path.clone());
        let places = places
            .map(|path| (Folder::ShareLinkBundles, path))
            .collect();
        let named = old_files.named(places).await.map_err(unknown)?;
        let named: BTreeSet<_> = named.into_iter().map(|(_, path)| path).collect();
        let count = paths.len();
        paths.retain(|(path, _)| !named.contains(path));
        let waiting = count - paths.len();
        if waiting > 0 {
            tracing::info!(
                "{} of removed bundles wait, because the old database still names them; nobody \
                 gets them anymore",
                counted(waiting, "ZIP file")
            );
        }
    }
    let (lock, gone, is_missing) = blocking(move || {
        let (mut gone, mut is_missing) = (Vec::new(), false);
        let folder = Folder::ShareLinkBundles;
        for (path, checksum) in paths {
            let removed = lock
                .media()
                .read_identity(folder, &path)
                .and_then(|(id, found)| {
                    if lock.media().identity(folder, &path) != Some(id) {
                        return Err(lock.media().changed(folder, &path));
                    }
                    if found != checksum {
                        // This is somebody else's file. Forget the old note.
                        tracing::warn!("another file has replaced a removed ZIP and stays on disk");
                        return Ok(());
                    }
                    lock.delete(folder, &path)
                });
            match removed {
                Ok(()) => gone.push(path),
                // An earlier run has removed it, or the packing ended before it was there.
                Err(StorageError::Missing { .. }) => {
                    is_missing = true;
                    gone.push(path);
                }
                Err(error) => tracing::error!(
                    "cannot delete the ZIP file of a removed bundle, and the server tries it \
                     again: {}",
                    error.without_path()
                ),
            }
        }
        (lock, gone, is_missing)
    })
    .await;
    if is_missing {
        // A volume that is not mounted looks as if all files were gone.
        archive.check_media(media).await?;
    }
    if !gone.is_empty() {
        let mut transaction = archive.database().begin().await?;
        for path in gone {
            let done = Query::delete()
                .from_table(Alias::new(UNFINISHED))
                .and_where(Expr::col(Alias::new("path")).eq(path))
                .take();
            transaction.execute(&done).await?;
        }
        transaction.commit().await?;
    }
    drop(lock);
    Ok(())
}
