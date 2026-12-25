//! Whether the media folder has the files of this archive.
//!
//! A volume that is not mounted looks like an empty folder. An import would
//! store its files there, and they would be gone when the volume is back. The
//! takeover of an old database has the same rule.

use std::path::PathBuf;

use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_storage::{Error as StorageError, Folder, MediaStore, default_name, extension};

use crate::{Archive, Error};

/// How many files are looked for at first. One that is there is enough.
const NEWEST: u64 = 5;

/// How many follow in each step when none of the newest is there.
const STEP: u64 = 1000;

impl Archive {
    /// Refuses a media folder without any original of this archive. It changes
    /// nothing in the folder.
    pub async fn check_media(&self, media: &MediaStore) -> Result<(), Error> {
        match self.missing_media(media).await? {
            Some(path) => Err(Error::MediaMissing { path }),
            None => Ok(()),
        }
    }

    /// What should be in the folder, if nothing is there. A look into the folder
    /// can take long, so no connection is held meanwhile.
    pub(crate) async fn missing_media(&self, media: &MediaStore) -> Result<Option<PathBuf>, Error> {
        let database = self.database();
        let last = Query::select()
            .column(Alias::new("last_document_id"))
            .from(Alias::new("depaper_installation"))
            .take();
        let (last,): (i64,) = database.connection().await?.fetch_one(&last).await?;
        if last == 0 {
            return Ok(None);
        }
        let folder = media.folder(Folder::Originals);
        let is_there = |path: PathBuf| crate::import::blocking(move || path.is_dir());
        if !is_there(folder.clone()).await {
            return Ok(Some(folder));
        }
        let id = || Expr::col(Alias::new("id"));
        let (mut below, mut newest) = (None, None);
        loop {
            let limit = below.map_or(NEWEST, |_| STEP);
            let mut files = Query::select()
                .columns(["id", "mime_type", "original_path"].map(Alias::new))
                .from(Alias::new("depaper_document_files"))
                .and_where(Expr::col(Alias::new("deleted_at")).is_null())
                .order_by(Alias::new("id"), Order::Desc)
                .limit(limit)
                .take();
            if let Some(below) = below {
                files.and_where(id().lt(below));
            }
            let files: Vec<(i64, String, Option<String>)> =
                database.connection().await?.fetch_all(&files).await?;
            let Some((lowest, ..)) = files.last() else {
                return Ok(newest);
            };
            let names = files.iter().map(|(id, media_type, path)| match path {
                Some(path) => path.clone(),
                None => default_name(*id, &extension(media_type, false)),
            });
            let names: Vec<_> = names.collect();
            let path = folder.join(&names[0]);
            let media = media.clone();
            let has_one = crate::import::blocking(move || {
                let is_missing = |name: &String| {
                    let file = media.open_file(Folder::Originals, name);
                    matches!(file, Err(StorageError::Missing { .. }))
                };
                !names.iter().all(is_missing)
            });
            if has_one.await {
                if let Some(newest) = newest {
                    tracing::warn!(
                        "the newest documents have no originals, for example {}; older ones are \
                         there, so perhaps the media folder is older than the database",
                        newest.display()
                    );
                }
                return Ok(None);
            }
            below = Some(*lowest);
            newest.get_or_insert(path);
        }
    }
}
