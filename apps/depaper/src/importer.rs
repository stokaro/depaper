//! The command that reads an export of paperless-ngx or of Depaper into this archive.

mod own;
pub(crate) use own::check_previous;
mod protected;

use std::cell::Cell;
use std::collections::HashSet;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use clap::Args;
use depaper_archive::{Job, unpack_export};
use depaper_core::{Restore, Restored, RestoredFile, RestoredFiles, counted};
use depaper_database::{Transaction, escaped};
use depaper_storage::{
    Error as StorageError, ExportSource, Folder, Identity, MediaStore, StoredFile, free_space,
};
use depaper_takeover::{ExportedFile, ExportedVersion, Named, Records};
use serde::Deserialize;

use crate::commands::{Maintenance, StopSignal, Work};
use crate::{Preparation, old_files};

/// How long the log waits at least before it says again how far the work is.
const PAUSE: Duration = Duration::from_secs(10);

/// The version whose exports this program knows. The major number decides whether it tries
/// another one.
const REFERENCE: &str = "3.6.3";

/// A file with a few lines. The export can come from a stranger.
const LARGEST_METADATA: u64 = 64 << 20;

/// Read an export of paperless-ngx v3.6.3 or of Depaper into an empty archive
///
/// The archive gets all documents and all data of the export, with the same numbers. If
/// something is wrong with the export, nothing changes. The server can run meanwhile. The users
/// have the passwords of the export then.
#[derive(Args)]
pub struct Importer {
    #[arg(skip)]
    staged: Option<Staged>,
    /// The folder or ZIP file with the export
    source: PathBuf,
    /// Import only the data. The media folder has the files already
    #[arg(long)]
    data_only: bool,
    /// Unlock protected fields. Other users may see this in the process list
    #[arg(long, value_name = "TEXT")]
    passphrase: Option<String>,
    /// Read the passphrase from a private UTF-8 file. One final line break is optional
    #[arg(long, value_name = "FILE", conflicts_with = "passphrase")]
    passphrase_file: Option<PathBuf>,
    /// Recover a trusted backup after losing the passphrase. Omit protected values
    /// and disable mail rules. For Depaper backups also omit public links and
    /// disable workflows and accounts whose second factor cannot be restored
    #[arg(long,conflicts_with_all=["passphrase","passphrase_file","data_only"])]
    skip_secrets: bool,
    /// How many documents are read at once
    #[arg(long, value_name = "NUMBER", default_value_t = 500, value_parser = clap::value_parser!(u32).range(1..=100_000))]
    batch_size: u32,
    /// Do not show how many documents are done
    #[arg(long)]
    no_progress_bar: bool,
}

/// The records are checked once. Keep their snapshot and any extracted files
/// together through target preparation and the import transaction.
struct Staged {
    shown: String,
    source: ExportSource,
    export: PathBuf,
    zip_checksum: Option<String>,
    metadata: Metadata,
    records: Records,
    _scratch: depaper_processing::PrivateFolder,
}

/// `metadata.json`, or `version.json` in old exports.
#[derive(Debug, Default, Deserialize)]
struct Metadata {
    version: Option<String>,
    depaper: Option<OwnMetadata>,
    #[serde(rename = "__crypto__", default, deserialize_with = "present")]
    crypto: Option<serde_json::Value>,
}

// An explicit null is damaged metadata. Only an absent field means a plain export.
fn present<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<serde_json::Value>, D::Error> {
    serde_json::Value::deserialize(input).map(Some)
}

/// What Depaper adds.
#[derive(Debug, Deserialize)]
struct OwnMetadata {
    format: i64,
    #[serde(default)]
    damaged: Vec<Damaged>,
}

/// A file whose content was not the one of the database when Depaper exported it.
#[derive(Debug, Deserialize)]
struct Damaged {
    name: String,
    sha256: String,
}

impl Importer {
    /// Only a checked backup can account for copies from an earlier attempt.
    pub async fn stage(
        &mut self,
        settings: &depaper_config::Settings,
        stop: &mut StopSignal,
    ) -> anyhow::Result<Preparation> {
        let folder = std::path::absolute(&self.source).context("the export has no name")?;
        let shown = escaped(folder.display()).to_string();
        // Records and extracted files can contain passwords and private documents.
        // Keep both in the same private directory until all copying has stopped.
        let scratch = &settings.directories.scratch;
        let scratch = depaper_processing::PrivateFolder::create(scratch)
            .with_context(|| format!("cannot write into {}", escaped(scratch.display())))?;
        let (folder, export, zip_checksum) = self
            .source_folder(folder, &shown, scratch.path(), stop)
            .await?;
        let source = ExportSource::new(&folder);
        let metadata = metadata(&source)?;
        check(&metadata)?;
        tracing::info!("reading the records of the export in {shown}");
        let read = protected::read(
            settings,
            source.clone(),
            scratch.path().join("records"),
            &metadata,
            self.passphrase.take(),
            self.passphrase_file.as_deref(),
            self.skip_secrets,
        );
        let records = tokio::select! {
            result = read => result?,
            () = stop => bail!("a signal stopped the reading and nothing was imported"),
        };
        let preparation = if self.data_only {
            Preparation::RecordsOnly
        } else {
            Preparation::Restore(export.clone())
        };
        self.staged = Some(Staged {
            shown,
            source,
            export,
            zip_checksum,
            metadata,
            records,
            _scratch: scratch,
        });
        Ok(preparation)
    }
}

impl Maintenance for Importer {
    const NAME: &'static str = "document_importer";

    fn importer(&mut self) -> Option<&mut Self> {
        Some(self)
    }

    async fn run(mut self, mut work: Work<'_>) -> anyhow::Result<()> {
        let settings = work.settings;
        let Staged {
            shown,
            source,
            export,
            zip_checksum,
            metadata,
            records,
            _scratch,
        } = self
            .staged
            .take()
            .expect("the export was read before database preparation");
        let restore = Restore::new(
            work.archive,
            MediaStore::open(&settings.directories.media)?,
            old_files(settings),
            source,
            export,
            zip_checksum,
        );
        if !self.data_only && restore.has_documents().await? {
            bail!(
                "this archive has documents, and an import would mix them with those of the \
                 export; use an empty archive, and nothing was imported"
            );
        }
        let import = async |restored: &mut Restored| {
            let files = self.files(&restore, restored, records, &metadata);
            let (mut records, summary) = work.unless_stopped(files, "nothing was imported").await?;
            // This goes on to its end after a signal. Nobody could say otherwise whether it is
            // done.
            tracing::info!("writing the records into the database");
            let bundles = records.bundle_ids().await?;
            let scans = std::mem::take(&mut records.scans);
            let finish = async |transaction: &mut Transaction| {
                restore.finish(restored, transaction, &bundles).await?;
                restore_scans(transaction, &scans).await?;
                if !self.data_only {
                    depaper_takeover::verify_restored_bundles(
                        transaction,
                        &bundles,
                        &settings.directories.media,
                        &settings.directories.data,
                    )
                    .await?;
                }
                Ok::<_, anyhow::Error>(())
            };
            records
                .write(restore.database(), self.data_only, finish)
                .await?;
            Ok::<_, anyhow::Error>(Summary {
                files: restored.files,
                without_thumbnail: summary.without_thumbnail + restored.without_thumbnail,
                ..summary
            })
        };
        let Some(summary) = restore.alone(import).await? else {
            bail!("another import of an export runs at the moment");
        };
        summary.show(&shown);
        Ok(())
    }
}

impl Importer {
    async fn source_folder(
        &self,
        folder: PathBuf,
        shown: &str,
        scratch: &Path,
        stop: &mut StopSignal,
    ) -> anyhow::Result<(PathBuf, PathBuf, Option<String>)> {
        let found = std::fs::metadata(&folder);
        let found = found.with_context(|| format!("cannot find the export {shown}"))?;
        if found.is_dir() {
            let manifest = folder.join("manifest.json");
            return Ok((folder, manifest, None));
        }
        if !found.is_file() {
            bail!("{shown} must be a folder or a ZIP file");
        }
        let free = free_space(scratch)?;
        let job = Job::new();
        let cancel = job.cancel_handle();
        let destination = scratch.join("export");
        let target = destination.clone();
        let source = folder.clone();
        tracing::info!("unpacking the export in {shown}");
        let mut task =
            tokio::task::spawn_blocking(move || unpack_export(&source, &target, free, job));
        let result = tokio::select! {
            result = &mut task => result?,
            () = stop => {
                cancel.cancel();
                // The worker must stop writing before the private directory goes away.
                let _ = task.await;
                bail!("a signal stopped the unpacking and nothing was imported");
            }
        };
        if let Err(code) = result {
            bail!(
                "cannot unpack the ZIP export ({code:?}). Check the file and free space in the scratch directory. Nothing was imported."
            );
        }
        // A later cleanup must recognize a rotated ZIP even at the same path.
        let zip = folder.clone();
        let fingerprint = tokio::task::spawn_blocking(move || {
            let mut file = std::fs::File::open(zip)?;
            if Identity::of(&file.metadata()?) != Identity::of(&found) {
                bail!("the backup changed while it was being unpacked");
            }
            let sum = StoredFile::copy_from(&mut file, &mut std::io::sink())?;
            if Identity::of(&file.metadata()?) != Identity::of(&found) {
                bail!("the backup changed while it was being read");
            }
            Ok::<_, anyhow::Error>(sum.sha256)
        })
        .await??;
        Ok((destination, folder, Some(fingerprint)))
    }

    /// Copies all files to their places, and gives the records back.
    async fn files(
        &self,
        restore: &Restore,
        restored: &mut Restored,
        mut records: Records,
        metadata: &Metadata,
    ) -> anyhow::Result<(Records, Summary)> {
        let mut summary = Summary::default();
        if !self.data_only {
            // First a look at all files, so that a missing one does not cost hours.
            let size = self
                .each(restore, &mut records, metadata, &mut summary, None)
                .await?;
            restore.check_space(size)?;
            summary = Summary::default();
            self.each(
                restore,
                &mut records,
                metadata,
                &mut summary,
                Some(restored),
            )
            .await?;
        }
        Ok((records, summary))
    }

    /// Looks at all files of the export, or stores them. The result is their size, if this only
    /// looks.
    async fn each(
        &self,
        restore: &Restore,
        records: &mut Records,
        metadata: &Metadata,
        summary: &mut Summary,
        mut restored: Option<&mut Restored>,
    ) -> anyhow::Result<u64> {
        let mut size = 0;
        let damaged: HashSet<_> = metadata
            .depaper
            .iter()
            .flat_map(|own| &own.damaged)
            .map(|damaged| (damaged.name.as_str(), damaged.sha256.as_str()))
            .collect();
        let last = Cell::new(Instant::now());
        let mut after = 0;
        loop {
            let versions = records.versions(after, self.batch_size as usize).await?;
            let Some(end) = versions.last() else { break };
            after = end.id;
            summary.versions += versions.len();
            let files: Vec<_> = versions
                .into_iter()
                .map(|version| files_of(version, &damaged, summary))
                .collect();
            match &mut restored {
                None => size += restore.check(&files).await?,
                Some(restored) => restore.store(restored, &files).await?,
            }
            if restored.is_some() && !self.no_progress_bar && last.get().elapsed() >= PAUSE {
                last.set(Instant::now());
                tracing::info!(
                    "the files of {} are there",
                    counted(summary.versions, "version")
                );
            }
        }
        let others = records.other_files().await?;
        let others: Vec<_> = others
            .into_iter()
            .map(|file| RestoredFiles {
                files: vec![restored_file(file, &damaged)],
                ..RestoredFiles::default()
            })
            .collect();
        match restored {
            None => size += restore.check(&others).await?,
            Some(restored) => restore.store(restored, &others).await?,
        }
        Ok(size)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Summary {
    /// The documents and their later versions.
    versions: usize,
    files: usize,
    without_archive: usize,
    without_thumbnail: usize,
}

impl Summary {
    fn show(&self, export: &str) {
        tracing::info!(
            "the export in {export} is in this archive: {} with {}",
            counted(self.versions, "version"),
            counted(self.files, "file")
        );
        for (count, what, command) in [
            (
                self.without_archive,
                "archive files",
                "document_archiver --overwrite",
            ),
            (self.without_thumbnail, "thumbnails", "document_thumbnails"),
        ] {
            if count > 0 {
                tracing::warn!(
                    "the export has no {what} for {}; `{command}` makes them again",
                    counted(count, "version")
                );
            }
        }
        tracing::info!(
            "sign in with the passwords of the export; the server makes the search index again \
             by itself"
        );
    }
}

fn files_of(
    version: ExportedVersion,
    damaged: &HashSet<(&str, &str)>,
    summary: &mut Summary,
) -> RestoredFiles {
    let mut files = vec![restored_file(version.original, damaged)];
    let mut left_out = Vec::new();
    for (named, folder, count) in [
        (
            version.archive,
            Folder::ArchiveFiles,
            &mut summary.without_archive,
        ),
        (
            version.thumbnail,
            Folder::Thumbnails,
            &mut summary.without_thumbnail,
        ),
    ] {
        match named {
            Named::Here(file) => files.push(restored_file(file, damaged)),
            Named::Nothing => {}
            Named::LeftOut => {
                *count += 1;
                left_out.push(folder);
            }
        }
    }
    RestoredFiles {
        version: Some(version.id),
        files,
        left_out,
    }
}

fn restored_file(file: ExportedFile, damaged: &HashSet<(&str, &str)>) -> RestoredFile {
    let id = file.id;
    let what = match file.folder {
        Folder::Originals => format!("the original of document {id}"),
        Folder::ArchiveFiles => format!("the archive file of document {id}"),
        Folder::Thumbnails | Folder::OldThumbnails => format!("the thumbnail of document {id}"),
        Folder::ShareLinkBundles => format!("the file of the share link bundle {id}"),
        Folder::ScanSources => format!("the original scan of task {id}"),
        Folder::Logo => "the logo".into(),
    };
    let known = damaged.iter().find(|(name, _)| *name == file.from);
    RestoredFile {
        what,
        checksum: match known {
            _ if file.folder == Folder::ScanSources => file.checksum,
            // The export says what the content is, although it is not the right one.
            Some((_, sha256)) => Some((*sha256).to_owned()),
            None => file.checksum,
        },
        from: file.from,
        folder: file.folder,
        to: file.to,
    }
}

/// Exports from before v2 have another file with the version.
fn metadata(source: &ExportSource) -> anyhow::Result<Metadata> {
    for name in ["metadata.json", "version.json"] {
        let file = match source.open(name) {
            Err(StorageError::Missing { .. }) => continue,
            opened => opened?.file,
        };
        let mut text = Vec::new();
        file.take(LARGEST_METADATA).read_to_end(&mut text)?;
        return serde_json::from_slice(&text)
            .with_context(|| format!("{name} of the export is damaged, and nothing was imported"));
    }
    Ok(Metadata::default())
}

fn check(metadata: &Metadata) -> anyhow::Result<()> {
    if let Some(own) = &metadata.depaper
        && (own.format == 3) != metadata.crypto.is_some()
    {
        bail!("inconsistent passphrase settings for this Depaper format, and nothing was imported");
    }
    if let Some(own) = &metadata.depaper {
        for damaged in &own.damaged {
            tracing::warn!(
                "{} was damaged already when Depaper exported it",
                escaped(&damaged.name)
            );
        }
        if !(1..=3).contains(&own.format) {
            bail!(
                "a newer version of Depaper has written this export; import it with that one, and \
                 nothing was imported"
            );
        }
        return Ok(());
    }
    let Some(version) = &metadata.version else {
        tracing::warn!(
            "the export does not say which version has written it; Depaper imports it only if \
             each record fits"
        );
        return Ok(());
    };
    let major = version.split('.').next();
    if major != REFERENCE.split('.').next() {
        bail!(
            "paperless-ngx {} has written this export, and Depaper reads only those of version 3; \
             upgrade the old installation to v{REFERENCE} first, and export it again",
            escaped(version)
        );
    }
    if version != REFERENCE {
        tracing::warn!(
            "paperless-ngx {} has written this export, and Depaper knows v{REFERENCE}; it imports \
             the export only if each record fits",
            escaped(version)
        );
    }
    Ok(())
}
/// Restore a terminal record for each original. Never enqueue historical
/// imports, even if an export was taken in the middle of a split.
async fn restore_scans(
    transaction: &mut Transaction,
    scans: &[depaper_takeover::ExportedScan],
) -> anyhow::Result<()> {
    use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
    use depaper_tasks::{Kind, NewTask, Trigger};
    use serde_json::json;

    for scan in scans {
        let known = Query::select()
            .column(Alias::new("checksum"))
            .from(Alias::new("depaper_scan_sources"))
            .and_where(Expr::col(Alias::new("storage_id")).eq(&scan.storage_id))
            .take();
        if let Some((sum,)) = transaction.fetch_optional::<(String,)>(&known).await? {
            if sum != scan.checksum {
                bail!("the archive has another original scan under this ID")
            }
            continue;
        }
        let trigger =
            Trigger::from_name(&scan.trigger_source).context("unknown source of a scan")?;
        let task = NewTask {
            kind: Kind::ConsumeFile,
            trigger,
            owner: scan.sender_id,
            input: serde_json::Map::from_iter([("filename".into(), scan.filename.clone().into())]),
            private_input: None,
        };
        let row = depaper_tasks::add(transaction, &task).await?;
        let (status, reason) = if scan.complete {
            // The export records successful retention, including inputs
            // skipped by a workflow. It does not say a document was made.
            ("success", "The original was saved before the export.")
        } else {
            (
                "failure",
                "The scan was incomplete at export. Download the original to try again.",
            )
        };
        let mut result = json!({"reason":reason,"scan_original":true,"parts":scan.parts});
        if !scan.complete {
            result["error_type"] = "ScanIncomplete".into();
            result["error_message"] = format!("{}: {reason}", scan.filename).into();
        }
        let update = Query::update()
            .table(Alias::new("depaper_tasks"))
            .value(Alias::new("status"), status)
            .value(Alias::new("is_acknowledged"), scan.complete)
            .value(Alias::new("created_at"), scan.created_at)
            .value(
                Alias::new("finished_at"),
                scan.finished_at
                    .unwrap_or_else(|| jiff::Timestamp::now().as_microsecond()),
            )
            .value(Alias::new("result"), result.to_string())
            .value(Alias::new("message_fold"), depaper_database::folded(reason))
            .and_where(Expr::col(Alias::new("id")).eq(row.id))
            .take();
        transaction.execute(&update).await?;
        let insert = Query::insert()
            .into_table(Alias::new("depaper_scan_sources"))
            .columns(["task_id", "sender_id", "storage_id", "checksum", "parts"].map(Alias::new))
            .values_panic([
                row.id.into(),
                scan.sender_id.into(),
                scan.storage_id.clone().into(),
                scan.checksum.clone().into(),
                scan.parts.into(),
            ])
            .take();
        transaction.execute(&insert).await?;
    }
    Ok(())
}
