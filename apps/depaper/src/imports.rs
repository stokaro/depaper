//! How the server gets ready for new documents.

use std::path::Path;

use anyhow::Context;
use depaper_core::{
    Archive, FileNames, ImportSettings, Imports, InterruptedRestores, OldFiles, PrintedDates,
    escaped, reasons,
};
use depaper_dates::{DateSearch, Rules};
use depaper_file_names::{Error as TemplateError, Runner};
use depaper_processing::{MissingProgram, Processing, Programs, Stop, remove_leftovers};
use depaper_storage::{LOCK_LIMIT, MediaStore};
use depaper_tasks::{Limits, Patience};
use tokio::task::spawn_blocking;

use crate::checks::{Findings, Folders};
use crate::{languages, own_folders, processing};

/// The programs that read documents, and their settings.
pub struct Engines {
    processing: Processing,
    settings: ImportSettings,
}

/// What the system does not take away from the process that reads the file of a stranger.
/// Imports work without it. No program needs what is in the `closed` folders.
fn unprotected(processing: &Processing, closed: &[&Path]) -> Vec<String> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let rights = match processing.rights_left(closed) {
        Ok(rights) => rights,
        // Each import would fail with this reason.
        Err(error) => return vec![format!("documents cannot be read safely: {error}")],
    };
    let mut left = Vec::new();
    match (rights.files, rights.network) {
        (false, false) => {}
        (false, true) => left.push(
            "open connections, because the kernel does not know seccomp filters, or the \
             container does not allow them"
                .to_owned(),
        ),
        (true, false) => left.push(
            "read other files of this user, because Landlock is missing or turned off in the \
             kernel, or the container does not allow it"
                .to_owned(),
        ),
        (true, true) => left.push(
            "open connections and read other files of this user, because the kernel or the \
             container does not allow Landlock and seccomp filters"
                .to_owned(),
        ),
    }
    if !rights.files && !rights.folders.is_empty() {
        left.push(format!(
            "read all files in {:?}, because programs or their data are at the same place. Move \
             the documents and the data of Depaper to another folder",
            rights.folders
        ));
    }
    let left = left.into_iter().map(|left| {
        format!(
            "documents are imported, but with less protection: a fault in a library that reads \
             them could {left}"
        )
    });
    left.collect()
}

/// Checks what the import of documents needs. The result is nothing if no
/// document could be read with these settings.
pub fn check(
    settings: &depaper_config::Settings,
    is_container: bool,
    folders: Folders<'_>,
    findings: &mut Findings,
) -> Option<Engines> {
    let (thumbnails, warning) = processing::thumbnails(settings);
    findings.warnings.extend(warning);
    let programs = Programs::find();
    // Texts need no program but one, and the documents are still there to read.
    // An import that needs a missing program fails with the reason.
    for MissingProgram { path, loss, .. } in programs.missing() {
        let warning = format!("{} is not installed, so {loss}", path.display());
        findings.warnings.push(warning);
    }
    if !is_container && !settings.ocr.added_languages.is_empty() {
        let warning = "PAPERLESS_OCR_LANGUAGES has an effect only in the container; install the \
                       languages of Tesseract here in the way of your system";
        findings.warnings.push(warning.into());
    }
    let has_recognition = programs.tesseract.is_file();
    let (reading, arguments, warnings) = findings.keep(processing::settings(settings))?;
    findings.warnings.extend(warnings);
    tracing::debug!(?reading, ?arguments, "the settings for reading documents");
    let names = file_names(settings, &programs.own, findings);
    let mut processing = Processing::new(programs, processing::limits(settings));
    let added = languages::folder(settings);
    if is_container && added.is_dir() {
        let result = processing.add_languages(Path::new(languages::OF_IMAGE), &added);
        let problem = || format!("cannot use the languages in {added:?}");
        findings.keep(result.with_context(problem));
    }
    let closed = [&*settings.directories.data, &*settings.directories.media];
    findings.warnings.extend(unprotected(&processing, &closed));
    if has_recognition {
        let languages = arguments.apply(&reading).languages;
        match processing.missing_languages(&languages, &Stop::default()) {
            Ok(mut missing) => {
                if matches!(folders, Folders::PreparedLater { .. }) {
                    missing.retain(|code| !languages::comes_later(settings, code));
                }
                if !missing.is_empty() {
                    let error = explain_missing(&missing, is_container);
                    findings.errors.push(error);
                }
            }
            Err(error) => {
                let warning = format!("the text recognition does not work: {error}");
                findings.warnings.push(warning);
            }
        }
    }
    Some(Engines {
        processing,
        settings: ImportSettings {
            scripts: scripts(settings, findings),
            processing: reading,
            remote_ocr: settings.remote_ocr.clone(),
            allows_internal_model_servers: settings.allows_internal_model_servers,
            arguments,
            time_zone: settings.time_zone.clone(),
            deletes_duplicates: settings.import.deletes_duplicates,
            largest_upload: settings.import.largest_upload,
            thumbnails,
            takes_office_files: settings.import.takes_office_files,
            mail_layout: processing::mail_layout(settings.import.mail_layout),
            printed_dates: printed_dates(&settings.dates),
            names,
            expression_time: settings.import.expression_time,
            apart: own_folders::apart(settings),
            old_files: None,
        },
    })
}

/// Resolve only local choices. A migrated path by itself must not even
/// cause an executable or environment lookup.
fn scripts(
    settings: &depaper_config::Settings,
    findings: &mut Findings,
) -> Option<depaper_core::ImportScripts> {
    use rustix::fs::{Access, AtFlags, CWD, accessat};
    let scripts = &settings.scripts;
    if !scripts.enabled || (scripts.before.is_none() && scripts.after.is_none()) {
        return None;
    }
    let dirs = &settings.directories;
    let check = |path: &Path| {
        let path = path
            .canonicalize()
            .map_err(|_| "the file cannot be found")?;
        let folders = [&dirs.consumption, &dirs.data, &dirs.media, &dirs.scratch];
        if folders
            .into_iter()
            .chain(&dirs.trash)
            .any(|root| path.starts_with(root))
        {
            return Err("the program must be outside the document, data and scratch folders");
        }
        if !path.is_file() || accessat(CWD, &path, Access::EXEC_OK, AtFlags::EACCESS).is_err() {
            return Err("the file is not executable by the server");
        }
        Ok(path)
    };
    let mut resolve = |name: &str, path: Option<&Path>| {
        let result = check(path?);
        if let Err(reason) = result {
            findings.warnings.push(format!(
                "{name}: {reason}. Imports will report this failure."
            ));
        }
        Some(result)
    };
    let before = resolve("PAPERLESS_PRE_CONSUME_SCRIPT", scripts.before.as_deref());
    let after = resolve("PAPERLESS_POST_CONSUME_SCRIPT", scripts.after.as_deref());
    let mut environment = Vec::new();
    for key in ["PATH", "TZ"]
        .into_iter()
        .chain(scripts.variables.iter().map(String::as_str))
    {
        let upper = key.to_ascii_uppercase();
        let reserved = [
            "PAPERLESS_",
            "DEPAPER_",
            "DJANGO_",
            "DOCUMENT_",
            "LD_",
            "DYLD_",
        ];
        let secrets = ["PASSWORD", "PASSWD", "SECRET", "TOKEN", "CREDENTIAL", "KEY"];
        if key.is_empty()
            || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || reserved.iter().any(|prefix| upper.starts_with(prefix))
            || secrets.iter().any(|word| upper.contains(word))
            || matches!(upper.as_str(), "TASK_ID" | "BASH_ENV" | "ENV" | "TMPDIR")
        {
            findings.warnings.push("DEPAPER_CONSUME_SCRIPT_ENV includes an invalid or reserved variable. It will be omitted.".into());
            continue;
        }
        if let Some(value) = std::env::var_os(key) {
            environment.push((key.to_owned(), value));
        }
    }
    if let Some(url) = &settings.proxy.url {
        environment.push((
            "PAPERLESS_URL".into(),
            url.as_str().trim_end_matches('/').into(),
        ));
    }
    Some(depaper_core::ImportScripts {
        before,
        after,
        environment,
        scratch: dirs.scratch.clone(),
        base: settings.proxy.base_path.as_str().to_owned(),
    })
}

fn printed_dates(settings: &depaper_config::Dates) -> PrintedDates {
    let rules = Rules {
        ignored: settings.ignored.clone(),
    };
    let in_text = DateSearch::new(settings.order, settings.languages.clone(), rules);
    let order = settings.order_in_file_names;
    PrintedDates {
        in_file_name: order.map(|order| in_text.with_order(order)),
        in_text,
        suggested: settings.suggested,
    }
}

/// A mistake in the template is no reason to stay down: the documents are there
/// to read, and new ones get their default names.
fn file_names(
    settings: &depaper_config::Settings,
    own: &Path,
    findings: &mut Findings,
) -> FileNames {
    const NAME: &str = "PAPERLESS_FILENAME_FORMAT";
    let template = settings.file_name_format.as_deref().map(|format| {
        let template = depaper_file_names::modern(format);
        if template != format {
            findings.warnings.push(format!(
                "{NAME} has the old form with single braces; write {NAME}={}",
                escaped(&template)
            ));
        }
        let what = match Runner::new(own.into()).try_out(&template) {
            Ok(()) => None,
            Err(problem @ TemplateError::Process(_)) => Some((problem, "cannot be tested")),
            Err(problem) => Some((
                problem,
                "has a mistake, so new files get their default names",
            )),
        };
        if let Some((problem, what)) = what {
            let warning = format!("{NAME} {what}: {}", escaped(problem));
            findings.warnings.push(warning);
        }
        template.into_owned()
    });
    FileNames {
        template,
        removes_missing: settings.file_names_remove_missing,
    }
}

fn explain_missing(missing: &[String], is_container: bool) -> String {
    let names = missing.join(", ");
    let advice = match is_container {
        true => languages::advice(missing),
        false => "install it".into(),
    };
    format!(
        "PAPERLESS_OCR_LANGUAGE needs data for Tesseract that is not installed: {names}; {advice}, \
         or take the language out of PAPERLESS_OCR_LANGUAGE"
    )
}

impl Engines {
    /// Opens the folders, and removes what an interrupted process left there.
    pub async fn imports(
        self,
        archive: Archive,
        settings: &depaper_config::Settings,
        old_files: OldFiles,
    ) -> anyhow::Result<Imports> {
        let scratch = settings.directories.scratch.clone();
        let imports = self
            .open(archive.clone(), settings, old_files.clone())
            .await?;
        let media = imports.media().clone();
        let restores = InterruptedRestores::new(&archive, media.clone(), old_files);
        tokio::spawn(async move {
            if let Err(error) = restores.remove().await {
                tracing::warn!(
                    "cannot remove the files of an interrupted import of an export now: {}",
                    reasons(&error)
                );
            }
        });
        spawn_blocking(move || remove_unfinished_files(&media));
        spawn_blocking(move || remove_unfinished_work(&scratch));
        Ok(imports)
    }

    /// For a command that reads many documents. Together they use so many processors.
    pub fn work_on(&mut self, documents: usize) {
        self.processing.set_at_once(documents);
    }

    /// Opens the folders, for a command that can run beside the server.
    pub async fn open(
        self,
        archive: Archive,
        settings: &depaper_config::Settings,
        old_files: OldFiles,
    ) -> anyhow::Result<Imports> {
        let root = settings.directories.media.clone();
        let media = spawn_blocking(move || MediaStore::find(&root)).await??;
        archive.check_media(&media).await?;
        let root = settings.directories.media.clone();
        let media = spawn_blocking(move || open_media(&root)).await??;
        let data = &settings.directories.data;
        let Self {
            processing,
            mut settings,
        } = self;
        settings.old_files = Some(old_files);
        Ok(Imports::new(archive, media, data, processing, settings)?)
    }
}

fn open_media(root: &Path) -> anyhow::Result<MediaStore> {
    let media = MediaStore::open(root)?;
    for error in media.mark() {
        tracing::warn!(
            "cannot mark a folder of the documents, so do not name it as the consumption folder of \
             another server: {error}"
        );
    }
    Ok(media)
}

/// The queue counts ordinary jobs separately from jobs with dedicated places.
pub fn limits(settings: &depaper_config::Settings) -> Limits {
    Limits {
        at_once: settings.task_workers,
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
