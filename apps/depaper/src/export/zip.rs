//! Write a complete folder export in private, then replace one ZIP in the target.

use std::io::{BufReader, BufWriter, Seek, Write};
use std::path::Path;

use anyhow::{Context, bail};
use depaper_archive::{Job, ZipMethod, pack_export, verify_export};
use depaper_core::{Export, Exported, escaped};
use depaper_storage::{EXPORT_WORK, ExportFolder};
use jiff::Timestamp;

use super::{Exporter, Work};

pub(super) struct Zip {
    name: String,
    method: ZipMethod,
    level: Option<u8>,
    delete: bool,
}

impl Zip {
    pub fn from_options(
        options: &Exporter,
        settings: &depaper_config::Settings,
    ) -> anyhow::Result<Self> {
        let method = match options.zip_compression.as_deref().unwrap_or("deflated") {
            "deflated" => ZipMethod::Deflate,
            "bzip2" => ZipMethod::Bzip2,
            "stored" => ZipMethod::Stored,
            "lzma" => ZipMethod::Lzma,
            "zstd" => bail!(
                "the ZIP writer cannot use zstd yet. No files changed. See https://github.com/stokaro/depaper/issues/534"
            ),
            _ => bail!("--zip-compression takes stored, deflated, bzip2 or lzma"),
        };
        let level = match (method, options.zip_compression_level) {
            (_, None) => None,
            (ZipMethod::Deflate, Some(n @ 0..=9)) | (ZipMethod::Bzip2, Some(n @ 1..=9)) => {
                Some(u8::try_from(n)?)
            }
            _ => bail!("--zip-compression-level needs deflated with 0 to 9 or bzip2 with 1 to 9"),
        };
        let mut name = options.zip_name.clone().unwrap_or_else(|| {
            let date = Timestamp::now()
                .to_zoned_datetime(settings.time_zone.clone())
                .date();
            format!("export-{date}")
        });
        if matches!(name.trim(), "" | "." | ".." | ".zip")
            || name.contains(['/', '\\'])
            || name.contains(char::is_control)
        {
            bail!("--zip-name needs one file name without a path");
        }
        if !Path::new(&name)
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
        {
            name.push_str(".zip");
        }
        Ok(Self {
            name,
            method,
            level,
            delete: options.delete,
        })
    }

    pub async fn write(
        self,
        mut export: Export,
        work: &mut Work<'_>,
        show: &dyn Fn(u64, u64),
        left: &str,
    ) -> anyhow::Result<Exported> {
        let Self {
            name,
            method,
            level,
            delete,
        } = self;
        let target = ExportFolder::open(&export.target)?;
        depaper_core::tell_leftovers(&target);
        if target.unfinished_folder() {
            bail!("finish the interrupted folder export first or use another folder");
        }
        // A ZIP replaces one file at the end. Nothing in the target needs
        // repair after an earlier failure, so remove the work folder on exit.
        target.mark_as_export();
        if target.look("manifest.json")?.is_some() {
            bail!("use a separate folder for ZIP backups to protect the folder export");
        }
        let destination = escaped(target.path().join(&name).display());
        target.look(&name)?;
        let private = tempfile::tempdir_in(target.path().join(EXPORT_WORK))
            .context("cannot make a private folder for the ZIP export")?;
        export.target = private.path().to_owned();
        let data_only = export.choices.data_only;
        let phrase = export.choices.passphrase.clone();
        let destination_key = work
            .settings
            .secret_key()
            .ok()
            .map(|key| depaper_core::Secret::new(key.expose().to_owned()));
        let archive = work.archive;
        // A long export can have millions of names. Keep them on disk.
        let (_, list) = target.create()?;
        let mut list = BufWriter::new(list);
        let prepare = async {
            Ok(archive
                .export_with_names(export, show, &mut |name| {
                    list.write_all(name.as_bytes())?;
                    list.write_all(&[0])
                })
                .await?)
        };
        let prepared = work.unless_stopped(prepare, left).await?;
        let mut list = list
            .into_inner()
            .context("cannot finish the list of ZIP files")?;
        list.rewind()?;
        let mut exported = prepared.publish().await?;
        if exported.missing > 0 || exported.problems > 0 {
            bail!("the export has problems. No ZIP was published. {left}");
        }

        let (path, file) = target.create()?;
        let job = Job::new();
        let cancel = job.cancel_handle();
        tracing::info!("writing the ZIP export to {destination}");
        let mut writing = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
            let mut names = BufReader::new(list);
            let file = pack_export(private.path(), &mut names, file, method, level, job.clone())
                .map_err(|code| {
                    anyhow::anyhow!("cannot write {destination} ({code:?}). Check the free space in the target folder")
                })?;
            file.sync_all()
                .context("cannot finish writing the ZIP export")?;
            names.rewind()?;
            let plan = target.plan_zip(&name, delete, |source| {
                !job.is_canceled()
                    && depaper_takeover::can_replace_backup(
                        source,
                        private.path(),
                        &job,
                        data_only,
                        |settings| {
                            crate::importer::check_previous(
                                settings,
                                phrase.as_ref()?,
                                destination_key.as_ref().map(depaper_core::Secret::expose),
                            )
                        },
                    )
            })?;
            let complete = target.stage_zip(path, file)?;
            verify_export(&complete.reader(), private.path(), names, job)
                .map_err(|code| anyhow::anyhow!("cannot verify {destination} ({code:?})"))?;
            Ok((target, complete, plan))
        });
        let (target, complete, plan) = tokio::select! {
            biased;
            () = &mut work.stop => {
                cancel.cancel();
                let _ = writing.await;
                bail!("a signal stopped the ZIP export. {left}");
            }
            result = &mut writing => result??,
        };
        let cleaned = target.publish_zip(complete, plan)?;
        exported.deleted = cleaned.files;
        for problem in cleaned.problems {
            tracing::warn!(
                "the new ZIP was published but an old file was kept: {}",
                depaper_core::reasons(&problem)
            );
        }
        Ok(exported)
    }
}
