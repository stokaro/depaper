//! Reads an export of paperless-ngx v3.6.3 or of Depaper.
//!
//! Its records become an old database again, in a temporary file, and the takeover reads that. So
//! there is one place that knows what each old value means.

mod files;
mod fill;
mod layout;
mod mistake;
mod read;
mod record;
mod value;

use depaper_storage::ExportSource;
use std::path::PathBuf;

use depaper_database::{Database, Snapshot, Transaction};

pub use files::{ExportedFile, ExportedVersion, Named};
pub use fill::EXTRAS;
pub use mistake::Mistake;

use crate::check::OldDatabase;
use crate::portion::Writer;
use crate::{Error, copy};

/// The records of an export. They are complete, and each of them fits.
pub struct Records {
    snapshot: Snapshot,
    /// Whether Depaper has written them.
    is_own: bool,
    last_document_id: i64,
}

impl Records {
    /// Reads all manifests, and changes nothing else than the file `scratch`. This is a temporary
    /// database with everything in the records, also the passwords, so it belongs into a folder
    /// that only this user can read. The caller deletes it.
    ///
    /// Only files below the source directory can be part of the export.
    pub async fn read(source: ExportSource, scratch: PathBuf) -> Result<Self, Error> {
        let exported = read::read(source, scratch).await?;
        let mut snapshot = Snapshot::open(&exported.database).await?;
        let sql = "SELECT CAST(COALESCE(max(id), 0) AS INTEGER) FROM documents_document";
        let highest: Vec<(i64,)> = snapshot.all(sql.into()).await?;
        let highest = highest.first().map_or(0, |(id,)| *id);
        let installation = exported.installation;
        let given = installation.map_or(0, |installation| installation.last_document_id);
        Ok(Self {
            snapshot,
            is_own: installation.is_some(),
            last_document_id: highest.max(given),
        })
    }

    /// The next documents and versions after a number, at most `count`.
    pub async fn versions(
        &mut self,
        after: i64,
        count: usize,
    ) -> Result<Vec<ExportedVersion>, Error> {
        files::versions(&mut self.snapshot, after, count).await
    }

    /// Only these bundles need verification in the import transaction.
    pub async fn bundle_ids(&mut self) -> Result<Vec<i64>, Error> {
        let sql = "SELECT CAST(id AS BIGINT) FROM documents_sharelinkbundle ORDER BY id";
        let ids: Vec<(i64,)> = self.snapshot.all(sql.into()).await?;
        Ok(ids.into_iter().map(|(id,)| id).collect())
    }

    /// The files that belong to no document.
    pub async fn other_files(&mut self) -> Result<Vec<ExportedFile>, Error> {
        files::others(&mut self.snapshot).await
    }

    /// Writes the records into the database, all of them or none. A record with the number of an
    /// existing one takes its place, and all others stay. Only a data-only import may
    /// replace existing documents.
    ///
    /// `finish` is the last work in the same transaction. If it fails, nothing has changed.
    pub async fn write<E: From<Error>>(
        mut self,
        database: &Database,
        data_only: bool,
        finish: impl AsyncFnOnce(&mut Transaction) -> Result<(), E>,
    ) -> Result<(), E> {
        let mut writer = Writer::together(database, &mut self.snapshot, data_only).await?;
        copy::copy(
            OldDatabase::of_export(self.snapshot, self.is_own),
            &mut writer,
        )
        .await?;
        let mut transaction = writer.settle().await?;
        let raised = transaction.raise_document_counter(self.last_document_id);
        raised.await.map_err(Error::from)?;
        finish(&mut transaction).await?;
        Ok(transaction.commit().await.map_err(Error::from)?)
    }
}

#[cfg(test)]
mod tests;
