//! The command that reads an export of paperless-ngx or of Depaper into this archive.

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

use crate::commands::{Maintenance, Work};
use crate::old_files;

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
    /// The folder or ZIP file with the export
    source: PathBuf,
    /// Import only the data. The media folder has the files already
    #[arg(long)]
    data_only: bool,
    /// The passphrase of an encrypted export. Depaper cannot do this yet
    #[arg(long, value_name = "TEXT")]
    passphrase: Option<String>,
    /// How many documents are read at once
    #[arg(long, value_name = "NUMBER", default_value_t = 500, value_parser = clap::value_parser!(u32).range(1..=100_000))]
    batch_size: u32,
    /// Do not show how many documents are done
    #[arg(long)]
    no_progress_bar: bool,
}

/// `metadata.json`, or `version.json` in old exports.
#[derive(Debug, Default, Deserialize)]
struct Metadata {
    version: Option<String>,
    depaper: Option<OwnMetadata>,
    #[serde(rename = "__crypto__")]
    crypto: Option<serde_json::Value>,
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

impl Maintenance for Importer {
    const NAME: &'static str = "document_importer";

    fn restores_data_only(&self) -> bool {
        self.data_only
    }

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        let folder = std::path::absolute(&self.source).context("the export has no name")?;
        let shown = escaped(folder.display()).to_string();
        let settings = work.settings;
        // Records and extracted files can contain passwords and private documents.
        // Keep both in the same private directory until all copying has stopped.
        let scratch = &settings.directories.scratch;
        let scratch = depaper_processing::PrivateFolder::create(scratch)
            .with_context(|| format!("cannot write into {}", escaped(scratch.display())))?;
        let (folder, export, zip_checksum) = self
            .source_folder(folder, &shown, scratch.path(), &mut work)
            .await?;
        let source = ExportSource::new(&folder);
        let metadata = metadata(&source)?;
        check(&metadata)?;
        let restore = Restore::new(
            work.archive,
            MediaStore::open(&settings.directories.media)?,
            old_files(settings),
            source.clone(),
            export,
            zip_checksum,
        );
        if !self.data_only && restore.has_documents().await? {
            bail!(
                "this archive has documents, and an import would mix them with those of the \
                 export; use an empty archive, and nothing was imported"
            );
        }
        tracing::info!("reading the records of the export in {shown}");
        let read = async { Ok(Records::read(source, scratch.path().join("records")).await?) };
        let records = work.unless_stopped(read, "nothing was imported").await?;
        let import = async |restored: &mut Restored| {
            let files = self.files(&restore, restored, records, &metadata);
            let (mut records, summary) = work.unless_stopped(files, "nothing was imported").await?;
            // This goes on to its end after a signal. Nobody could say otherwise whether it is
            // done.
            tracing::info!("writing the records into the database");
            let bundles = records.bundle_ids().await?;
            let finish = async |transaction: &mut Transaction| {
                restore.finish(restored, transaction, &bundles).await?;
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
        work: &mut Work<'_>,
    ) -> anyhow::Result<(PathBuf, PathBuf, Option<String>)> {
        if self.passphrase.is_some() {
            bail!(
                "Depaper cannot read an encrypted export yet, and nothing was imported; \
                 https://github.com/stokaro/depaper/issues/213 is about it"
            );
        }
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
            () = &mut work.stop => {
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
        Folder::Logo => "the logo".into(),
    };
    let known = damaged.iter().find(|(name, _)| *name == file.from);
    RestoredFile {
        what,
        checksum: match known {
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
    if metadata.crypto.is_some() {
        bail!(
            "the export is encrypted, and Depaper cannot read that yet, so nothing was imported; \
             https://github.com/stokaro/depaper/issues/213 is about it"
        );
    }
    if let Some(own) = &metadata.depaper {
        for damaged in &own.damaged {
            tracing::warn!(
                "{} was damaged already when Depaper exported it",
                escaped(&damaged.name)
            );
        }
        if own.format != 1 {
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
