//! Reads an export of paperless-ngx v3.6.3 or of Depaper.
//!
//! Its records become an old database again, in a temporary file, and the takeover reads that. So
//! there is one place that knows what each old value means.

mod backup;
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

pub use backup::{BackupProof, can_replace_backup};
pub use files::{ExportedFile, ExportedVersion, Named};
pub use fill::EXTRAS;
pub use mistake::Mistake;
pub use read::ExportedScan;
pub use read::ProtectFields;

use crate::check::OldDatabase;
use crate::portion::Writer;
use crate::{Error, copy};

/// Open a verified field only when its final row or destination path is needed.
pub type OpenField = dyn Fn(&str, i64, &str, &str) -> Result<String, Mistake> + Send + Sync;

pub(crate) enum Credentials {
    Plain,
    Mail,
    Protected(Box<OpenField>),
    Recovery,
}

impl Credentials {
    pub fn open(
        &self,
        model: &str,
        id: i64,
        name: &str,
        stored: String,
    ) -> Result<String, Mistake> {
        match self {
            Self::Protected(open) => open(model, id, name, &stored),
            _ => Ok(stored),
        }
    }

    pub fn is_protected(&self) -> bool {
        matches!(self, Self::Protected(_))
    }
}

/// The records of an export. They are complete, and each of them fits.
pub struct Records {
    snapshot: Snapshot,
    /// Whether Depaper has written them.
    is_own: bool,
    credentials: Credentials,
    last_document_id: i64,
    pub scans: Vec<ExportedScan>,
}

impl Records {
    /// Reads all manifests, and changes nothing else than the file `scratch`. This is a temporary
    /// database with everything in the records, also the passwords, so it belongs into a folder
    /// that only this user can read. The caller deletes it.
    ///
    /// Only files below the source directory can be part of the export.
    pub async fn read(source: ExportSource, scratch: PathBuf) -> Result<Self, Error> {
        Self::read_with(source, scratch, None).await
    }

    /// Like [Self::read]. For protected backups the callback verifies every protected field
    /// and puts the mail secrets in their final form before the first write to scratch.
    pub async fn read_with(
        source: ExportSource,
        scratch: PathBuf,
        protect: Option<&ProtectFields<'_>>,
    ) -> Result<Self, Error> {
        let credentials = if protect.is_some() {
            Credentials::Mail
        } else {
            Credentials::Plain
        };
        Self::stage(source, scratch, protect, credentials, None).await
    }

    /// For a protected Depaper backup. Check the original manifest and all of
    /// its split parts before making any change to the destination.
    pub async fn read_protected(
        source: ExportSource,
        scratch: PathBuf,
        protect: &ProtectFields<'_>,
        sum: &str,
        open: Box<OpenField>,
    ) -> Result<Self, Error> {
        Self::stage(
            source,
            scratch,
            Some(protect),
            Credentials::Protected(open),
            Some(sum),
        )
        .await
    }

    /// A separate operation for a lost passphrase. A reference backup only
    /// loses mail credentials. A Depaper archive also loses links and factors.
    pub async fn recover(
        source: ExportSource,
        scratch: PathBuf,
        discard: &ProtectFields<'_>,
        own: bool,
    ) -> Result<Self, Error> {
        let credentials = if own {
            Credentials::Recovery
        } else {
            Credentials::Plain
        };
        Self::stage(source, scratch, Some(discard), credentials, None).await
    }

    async fn stage(
        source: ExportSource,
        scratch: PathBuf,
        protect: Option<&ProtectFields<'_>>,
        credentials: Credentials,
        expected: Option<&str>,
    ) -> Result<Self, Error> {
        let recovering = matches!(credentials, Credentials::Recovery);
        let exported = read::read(source, scratch, protect, recovering).await?;
        let found = exported
            .installation
            .as_ref()
            .and_then(|own| own.manifest_sum.as_deref());
        let invalid = if recovering {
            found.is_none()
        } else {
            found != expected
        };
        if invalid {
            return Err(Mistake::Protected.into());
        }
        let mut snapshot = Snapshot::open(&exported.database).await?;
        let sql = "SELECT CAST(COALESCE(max(id), 0) AS INTEGER) FROM documents_document";
        let highest: Vec<(i64,)> = snapshot.all(sql.into()).await?;
        let highest = highest.first().map_or(0, |(id,)| *id);
        let installation = exported.installation;
        let given = installation
            .as_ref()
            .map_or(0, |installation| installation.last_document_id);
        let mut scans = Vec::new();
        let is_own = installation.is_some();
        if let Some(own) = installation
            && !own.scan_sources.is_empty()
        {
            scans = own.scan_sources;
            let ids: Vec<(i64,)> = snapshot
                .all("SELECT CAST(id AS BIGINT) FROM auth_user".into())
                .await?;
            let users: std::collections::HashSet<_> = ids.into_iter().map(|(id,)| id).collect();
            for scan in &mut scans {
                scan.sender_id = scan.sender_id.filter(|id| users.contains(id));
            }
        }
        Ok(Self {
            scans,
            snapshot,
            is_own,
            credentials,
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
        let mut files = files::others(&mut self.snapshot).await?;
        for file in &mut files {
            if file.folder == depaper_storage::Folder::ShareLinkBundles {
                file.to = self.credentials.open(
                    "documents.sharelinkbundle",
                    file.id,
                    "file_path",
                    std::mem::take(&mut file.to),
                )?;
            }
        }
        for (index, scan) in self.scans.iter().enumerate() {
            files.push(ExportedFile {
                id: i64::try_from(index + 1).expect("a scan has a record number"),
                folder: depaper_storage::Folder::ScanSources,
                from: format!("scan_sources/{}", scan.storage_id),
                to: scan.storage_id.clone(),
                checksum: Some(scan.checksum.clone()),
            });
        }
        Ok(files)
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
            &self.credentials,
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
