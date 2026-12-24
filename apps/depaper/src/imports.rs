//! How the server gets ready for new documents.

use std::path::Path;

use anyhow::bail;
use depaper_core::{Archive, ImportSettings, Imports};
use depaper_processing::{Processing, Programs, Stop, remove_leftovers};
use depaper_storage::{LOCK_LIMIT, MediaStore};
use depaper_tasks::{Limits, Patience};
use tokio::task::spawn_blocking;

use crate::processing;

/// The programs that read documents, and their settings.
pub struct Engines {
    processing: Processing,
    settings: ImportSettings,
}

/// Checks what can be checked before the database is touched. The texts of
/// warnings go to the log.
///
/// # Errors
///
/// No document could be read with these settings.
pub fn check(settings: &depaper_config::Settings, is_container: bool) -> anyhow::Result<Engines> {
    let (reading, warnings) = processing::settings(settings)?;
    let (thumbnails, warning) = processing::thumbnails(settings);
    for warning in warnings.into_iter().chain(warning) {
        tracing::warn!("{warning}");
    }
    tracing::debug!(?reading, "the settings for reading documents");
    let processing = Processing::new(Programs::find(), processing::limits(settings));
    match processing.missing_languages(&reading.languages, &Stop::default()) {
        Ok(missing) if missing.is_empty() => {}
        Ok(missing) => bail!(explain_missing(&missing, is_container)),
        // Texts need no text recognition, and the documents are still there to
        // read. The import of a scan fails with the same message.
        Err(error) => tracing::warn!("the text recognition does not work: {error}"),
    }
    Ok(Engines {
        processing,
        settings: ImportSettings {
            processing: reading,
            time_zone: settings.time_zone.clone(),
            deletes_duplicates: settings.import.deletes_duplicates,
            largest_upload: settings.import.largest_upload,
            thumbnails,
        },
    })
}

fn explain_missing(languages: &[String], is_container: bool) -> String {
    let names = languages.join(", ");
    if !is_container {
        return format!(
            "PAPERLESS_OCR_LANGUAGE needs data for Tesseract that is not installed: {names}; \
             install it, or take the language out of the setting"
        );
    }
    let files: Vec<_> = languages
        .iter()
        .map(|language| format!("{language}.traineddata"))
        .collect();
    format!(
        "PAPERLESS_OCR_LANGUAGE needs data for Tesseract that is not in this image: {names}. \
         PAPERLESS_OCR_LANGUAGES installs no languages yet, see \
         https://github.com/stokaro/depaper/issues/70. Until then, get {} from \
         https://github.com/tesseract-ocr/tessdata_fast and mount it into \
         /usr/share/tesseract-ocr/5/tessdata, or take the language out of PAPERLESS_OCR_LANGUAGE",
        files.join(" and ")
    )
}

impl Engines {
    /// Opens the folders, and removes what an interrupted process left there.
    pub async fn imports(
        self,
        archive: Archive,
        settings: &depaper_config::Settings,
    ) -> anyhow::Result<Imports> {
        let root = settings.directories.media.clone();
        let media = spawn_blocking(move || MediaStore::find(&root)).await??;
        archive.check_media(&media).await?;
        let root = settings.directories.media.clone();
        let media = spawn_blocking(move || MediaStore::open(&root)).await??;
        let for_tidying = media.clone();
        spawn_blocking(move || remove_unfinished_files(&for_tidying));
        let scratch = settings.directories.scratch.clone();
        spawn_blocking(move || remove_unfinished_work(&scratch));
        let data = &settings.directories.data;
        let Self {
            processing,
            settings,
        } = self;
        Ok(Imports::new(archive, media, data, processing, settings)?)
    }
}

/// One document at a time, until PAPERLESS_TASK_WORKERS works (#182).
pub fn limits(settings: &depaper_config::Settings) -> Limits {
    Limits {
        at_once: 1,
        time: settings.import.time.unwrap_or(processing::NO_LIMIT),
        patience: Patience::default(),
    }
}

/// The private folders of a server that was killed have parts of documents.
fn remove_unfinished_work(folder: &Path) {
    match remove_leftovers(folder) {
        Ok(0) => {}
        Ok(1) => tracing::info!("removed 1 temporary folder of an interrupted process"),
        Ok(count) => {
            tracing::info!("removed {count} temporary folders of interrupted processes");
        }
        Err(error) => tracing::warn!("cannot look for old temporary folders: {error}"),
    }
}

/// This can take a while in a large archive, so requests do not wait for it.
fn remove_unfinished_files(media: &MediaStore) {
    let leftovers = match media.lock(LOCK_LIMIT) {
        Ok(lock) => lock.remove_leftovers(),
        Err(error) => {
            tracing::warn!("cannot look for unfinished files: {error}");
            return;
        }
    };
    match leftovers.removed {
        0 => {}
        1 => tracing::info!("removed 1 unfinished file of an interrupted process"),
        count => tracing::info!("removed {count} unfinished files of interrupted processes"),
    }
    for error in leftovers.skipped {
        tracing::warn!("cannot look for unfinished files in one place: {error}");
    }
}
