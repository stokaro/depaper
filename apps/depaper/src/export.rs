//! The command that writes the backup of an archive.

mod zip;

use std::cell::Cell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use clap::Args;
use depaper_core::{Export, ExportChoices, Exported, counted, escaped};
use depaper_storage::MediaStore;

use crate::commands::{Maintenance, Work};
use crate::{VERSION, own_folders};

/// How long the log waits at least before it says again how far the work is.
const PAUSE: Duration = Duration::from_secs(10);

/// Save documents and records in a folder or ZIP while the server runs
///
/// By default, the export includes originals, archive copies, thumbnails and
/// JSON records. It omits API tokens, task history and server settings. Save
/// the settings and secret key separately. Restore the export into an empty
/// Depaper archive. paperless-ngx cannot import it.
///
/// Use a new empty folder for each folder export. An interrupted update can mix
/// two backups. Keep a separate verified copy. In folder mode, -d deletes
/// unchanged files of earlier exports. A file with the name of an exported one
/// is replaced.
///
/// Protect the destination. Use --passphrase-file to protect stored credentials.
/// Documents, their text and password hashes remain readable.
/// Check for exit code 0 before using the export.
#[derive(Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "they are the options of the command"
)]
pub struct Exporter {
    /// A folder that exists
    target: PathBuf,
    /// Compare originals and archive files by their content, and not only by size and time
    #[arg(short, long)]
    compare_checksums: bool,
    /// Leave a JSON file as it is if nothing in it is new (also `-cj`)
    #[arg(long)]
    compare_json: bool,
    /// Delete the unchanged files of earlier folder exports. With --zip, delete only verified older ZIP exports
    #[arg(short, long)]
    delete: bool,
    /// Use the names and folders of the filename format
    #[arg(short = 'f', long)]
    use_filename_format: bool,
    /// Leave out the archive files (also `-na`)
    #[arg(long)]
    no_archive: bool,
    /// Leave out the thumbnails (also `-nt`)
    #[arg(long)]
    no_thumbnail: bool,
    /// Use one folder for each kind of file
    #[arg(short = 'p', long)]
    use_folder_prefix: bool,
    /// Write one JSON file for each document (also `-sm`)
    #[arg(long)]
    split_manifest: bool,
    /// Write one ZIP file instead of separate files
    #[arg(short, long)]
    zip: bool,
    /// The name of the ZIP file (also `-zn`)
    #[arg(long, value_name = "NAME")]
    zip_name: Option<String>,
    /// How the ZIP file is compressed (deflated, stored, bzip2 or lzma)
    #[arg(long, value_name = "METHOD")]
    zip_compression: Option<String>,
    /// Compression level (0 to 9 for deflated, 1 to 9 for bzip2)
    #[arg(long, value_name = "NUMBER", allow_negative_numbers = true)]
    zip_compression_level: Option<i32>,
    /// Write only the JSON files
    #[arg(long)]
    data_only: bool,
    /// Protect secrets only. Documents, text and password hashes remain readable.
    /// Other users may see this argument in the process list
    #[arg(long, value_name = "TEXT")]
    passphrase: Option<String>,
    /// Protect secrets with a passphrase from a private UTF-8 file
    #[arg(long, value_name = "FILE", conflicts_with = "passphrase")]
    passphrase_file: Option<PathBuf>,
    /// How many documents are read at once
    #[arg(long, value_name = "NUMBER", default_value_t = 500, value_parser = clap::value_parser!(u32).range(1..=100_000))]
    batch_size: u32,
    /// Do not show how many files are done
    #[arg(long)]
    no_progress_bar: bool,
}

impl Exporter {
    /// Refuses what this version cannot do. A backup must not be silently another one than the
    /// one that somebody wants.
    fn check(&self) -> anyhow::Result<()> {
        if self.zip && (self.compare_checksums || self.compare_json) {
            bail!("--zip works neither with --compare-checksums nor with --compare-json");
        }
        let has_compression =
            self.zip_compression.is_some() || self.zip_compression_level.is_some();
        if has_compression && !self.zip {
            bail!("--zip-compression and --zip-compression-level need --zip");
        }
        Ok(())
    }

    fn choices(&mut self) -> anyhow::Result<ExportChoices> {
        let passphrase = match self.passphrase.take() {
            Some(text) => Some(depaper_core::Secret::new(text)),
            None => self
                .passphrase_file
                .as_deref()
                .map(crate::passphrase::from_file)
                .transpose()?,
        };
        if passphrase.as_ref().is_some_and(|s| s.expose().is_empty()) {
            bail!("an empty passphrase cannot protect a backup");
        }
        Ok(ExportChoices {
            passphrase,
            compare_checksums: self.compare_checksums,
            compare_json: self.compare_json,
            delete: self.delete && !self.zip,
            use_filename_format: self.use_filename_format,
            no_archive: self.no_archive,
            no_thumbnail: self.no_thumbnail,
            use_folder_prefix: self.use_folder_prefix,
            split_manifest: self.split_manifest,
            data_only: self.data_only,
            batch_size: self.batch_size,
        })
    }
}

impl Maintenance for Exporter {
    const NAME: &'static str = "document_exporter";

    const SHORT: &'static [(&'static str, &'static str)] = &[
        ("-cj", "--compare-json"),
        ("-na", "--no-archive"),
        ("-nt", "--no-thumbnail"),
        ("-sm", "--split-manifest"),
        ("-zn", "--zip-name"),
    ];

    async fn run(mut self, mut work: Work<'_>) -> anyhow::Result<()> {
        self.check()?;
        let settings = work.settings;
        let zip = self
            .zip
            .then(|| zip::Zip::from_options(&self, settings))
            .transpose()?;
        own_folders::check_export(settings, &self.target, self.delete)?;
        if let Some(path) = &self.passphrase_file {
            crate::passphrase::outside(path, &self.target)?;
        }
        let target = std::path::absolute(&self.target).context("the folder has no name")?;
        let shown = escaped(target.display());
        let export = Export {
            database: settings.database.clone(),
            media: MediaStore::open(&settings.directories.media)?,
            target,
            choices: self.choices()?,
            version: VERSION,
        };
        let last = Cell::new(Instant::now());
        let show = |done: u64, all: u64| {
            if !self.no_progress_bar && last.get().elapsed() >= PAUSE {
                last.set(Instant::now());
                tracing::info!("{done} of {all} files are done");
            }
        };
        let left = format!("the last export in {shown} is as it was");
        let exported = if let Some(zip) = zip {
            zip.write(export, &mut work, &show, &left).await?
        } else {
            let archive = work.archive;
            let prepare = async { Ok(archive.export(export, &show).await?) };
            let prepared = work.unless_stopped(prepare, &left).await?;
            prepared.publish().await?
        };
        if exported.missing > 0 {
            bail!("the export in {shown} is not complete, for the reasons above");
        }
        tracing::info!("the export in {shown} is complete: {}", summary(exported));
        if exported.problems > 0 {
            let problems = counted(problems(exported), "problem");
            bail!("the export in {shown} is there, but somebody has to look at {problems} above");
        }
        Ok(())
    }
}

fn problems(exported: Exported) -> usize {
    usize::try_from(exported.problems).unwrap_or(usize::MAX)
}

fn summary(exported: Exported) -> String {
    let Exported {
        documents,
        copied,
        unchanged,
        deleted,
        ..
    } = exported;
    let counted = |count: u64, what| counted(usize::try_from(count).unwrap_or(usize::MAX), what);
    let mut text = format!(
        "{}, {} copied and {unchanged} unchanged",
        counted(documents, "document"),
        counted(copied, "file")
    );
    if deleted > 0 {
        text += &format!(", and {} deleted", counted(deleted, "old file"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_result_names_only_what_has_happened() {
        let mut exported = Exported {
            documents: 1,
            copied: 2,
            unchanged: 3,
            ..Exported::default()
        };
        let text = "1 document, 2 files copied and 3 unchanged";
        assert_eq!(summary(exported), text);
        exported.deleted = 1;
        assert_eq!(summary(exported), format!("{text}, and 1 old file deleted"));
    }
}
