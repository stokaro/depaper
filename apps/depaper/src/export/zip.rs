//! Write a complete folder export in private, then replace one ZIP in the target.

use std::io::{BufReader, BufWriter, Seek, Write};
use std::path::Path;

use anyhow::{Context, bail};
use depaper_archive::{Job, ZipMethod, pack_export};
use depaper_core::{Export, Exported, escaped};
use depaper_storage::{EXPORT_WORK, ExportFolder};
use jiff::Timestamp;

use super::{Exporter, Work};

pub(super) struct Zip {
    name: String,
    method: ZipMethod,
    level: Option<u8>,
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
        } = self;
        let target = ExportFolder::open(&export.target)?;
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
        let exported = prepared.publish().await?;
        if exported.missing > 0 || exported.problems > 0 {
            bail!("the export has problems. No ZIP was published. {left}");
        }

        let (path, file) = target.create()?;
        let job = Job::new();
        let cancel = job.cancel_handle();
        tracing::info!("writing the ZIP export to {destination}");
        let mut writing = tokio::task::spawn_blocking(move || {
            pack_export(
                private.path(),
                BufReader::new(list),
                file,
                method,
                level,
                job,
            )
        });
        let result = tokio::select! {
            result = &mut writing => result?,
            () = &mut work.stop => {
                cancel.cancel();
                let _ = writing.await;
                bail!("a signal stopped the ZIP export. {left}");
            }
        };
        let file = result.map_err(|code| anyhow::anyhow!(
            "cannot write {destination} ({code:?}). Check the free space in the target folder. {left}"
        ))?;
        file.sync_all()
            .context("cannot finish writing the ZIP export")?;
        let complete = target.seal(path, &file)?;
        drop(file);
        target.publish_zip(complete, &name)?;
        Ok(exported)
    }
}
