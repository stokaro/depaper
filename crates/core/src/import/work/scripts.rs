//! Administrator scripts run outside the child processes that read documents.
//! Even the path for the source leads to a copy. A program that edits both
//! files cannot change the input or the stored bytes of an older version.

mod post;

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use depaper_processing::{Identified, Stop};
use depaper_storage::SourceFolder;
use depaper_tasks::Running;

use super::{End, ImportStep, Imports, Opened, blocking, failed};
use crate::ImportScripts;

const BEFORE: &str = "PAPERLESS_PRE_CONSUME_SCRIPT";

pub(super) struct Unedited {
    pub file: Arc<Opened>,
    pub key: String,
}

struct Job<'a> {
    setting: &'static str,
    path: &'a Path,
    scripts: &'a ImportScripts,
    task: &'a str,
    folder: &'a Path,
}

impl Job<'_> {
    fn run(&self, values: Vec<(&str, OsString)>, stop: &Stop) -> Result<(), String> {
        let Job {
            setting,
            path,
            scripts,
            task,
            folder,
        } = *self;
        let mut variables: Vec<_> = scripts
            .environment
            .iter()
            .map(|(key, value)| (key.as_str(), value.clone()))
            .collect();
        variables.push(("TASK_ID", task.into()));
        variables.extend(values);
        let done = depaper_child::run_script(path, folder, &variables, stop)
            .map_err(|error| error.to_string())?;
        // A script can print the entire document. Give the operator a record
        // of both streams without putting their contents into the server log.
        let out = String::from_utf8_lossy(&done.output);
        for (i, _) in out.lines().take(100).enumerate() {
            tracing::info!(task, setting, line = i + 1, "import script wrote to stdout");
        }
        for (i, _) in done.messages.lines().take(100).enumerate() {
            tracing::warn!(task, setting, line = i + 1, "import script wrote to stderr");
        }
        tracing::info!(task, setting, code = done.code, "import script ended");
        if done.code == 0 {
            Ok(())
        } else {
            Err(format!("exit code {}", done.code))
        }
    }
}

impl Imports {
    pub(super) async fn before_script(
        &self,
        task: &Running,
        name: &str,
        file: Arc<Opened>,
        identified: &Identified,
        stop: &Stop,
    ) -> Result<Arc<Opened>, End> {
        let Some(scripts) = &self.0.settings.scripts else {
            return Ok(file);
        };
        let Some(path) = &scripts.before else {
            return Ok(file);
        };
        let path = path.clone().map_err(|reason| {
            failed(
                name,
                ImportStep::PreConsumeScriptNotFound,
                format!("{BEFORE}: {reason}"),
            )
        })?;
        let scripts = scripts.clone();
        let imports = self.clone();
        let id = task.task_id.clone();
        let leaf = crate::import::values::clean_name(name);
        let cancel = stop.clone();
        let attempted = blocking(move || {
            let folder =
                depaper_processing::PrivateFolder::create(&scripts.scratch).map_err(cannot_copy)?;
            let job = Job {
                setting: BEFORE,
                path: &path,
                scripts: &scripts,
                task: &id,
                folder: folder.path(),
            };
            imports.edit_copy(&job, &leaf, file, &cancel)
        })
        .await;
        if stop.is_stopped() {
            return Err(End::Stopped);
        }
        let problem = |reason: String| {
            failed(
                name,
                ImportStep::PreConsumeScriptError,
                format!("{BEFORE}: {reason}"),
            )
        };
        let edited = attempted.map_err(problem)?;
        if edited.unedited.is_some() {
            let actual = self.identify(name, &edited, stop).await?;
            if actual != *identified {
                return Err(problem("the script changed the file format".into()));
            }
        }
        Ok(edited)
    }

    fn edit_copy(
        &self,
        job: &Job<'_>,
        leaf: &str,
        file: Arc<Opened>,
        stop: &Stop,
    ) -> Result<Arc<Opened>, String> {
        let copy = |name: &str| -> io::Result<PathBuf> {
            let directory = job.folder.join(name);
            fs::create_dir(&directory)?;
            let path = directory.join(leaf);
            copy_checked(File::open(&file.path)?, &path, &file.checksum, stop)?;
            Ok(path)
        };
        let source = copy("source").map_err(cannot_copy)?;
        let working = copy("working").map_err(cannot_copy)?;
        let folder = SourceFolder::open(job.folder, Path::new("working")).map_err(cannot_copy)?;
        let values = vec![
            ("DOCUMENT_SOURCE_PATH", source.into_os_string()),
            ("DOCUMENT_WORKING_PATH", working.into_os_string()),
        ];
        job.run(values, stop)?;
        let mut edited = folder.open_file(leaf.as_ref()).map_err(cannot_copy)?;
        let info = edited.metadata().map_err(cannot_copy)?;
        if info.nlink() != 1 || info.len() == 0 {
            return Err("the working file must be a nonempty regular file with one name".into());
        }
        let limit = self
            .0
            .settings
            .largest_upload
            .unwrap_or(u64::MAX)
            .max(fs::metadata(&file.path).map_err(cannot_copy)?.len());
        let mut saved = self.0.area.create().map_err(cannot_copy)?;
        saved
            .fill(&mut (&mut edited).take(limit.saturating_add(1)), || {
                stop.is_stopped()
            })
            .map_err(cannot_copy)?;
        if saved.size() != info.len() || saved.size() > limit {
            return Err("the working file changed or exceeds the size limit".into());
        }
        let checksum = saved.checksum();
        if checksum == file.checksum {
            return Ok(file);
        }
        Ok(Arc::new(Opened {
            place: file.place.clone(),
            identity: file.identity.clone(),
            modified: file.modified,
            checksum,
            path: saved.path().to_owned(),
            _copy: Some(saved),
            unedited: Some(Unedited {
                file,
                key: job.task.to_owned(),
            }),
        }))
    }
}

fn cannot_copy(error: io::Error) -> String {
    format!("cannot prepare or read the working file ({})", error.kind())
}

/// Copy into the script's private folder and check exactly what we copied.
/// A rename during a move cannot supply another document's bytes.
fn copy_checked(mut input: File, path: &Path, expected: &str, stop: &Stop) -> io::Result<()> {
    let mut output = File::create_new(path)?;
    let mut sum = crate::import::area::Sum::new();
    let mut buffer = [0; 65536];
    while !stop.is_stopped() {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            return if sum.checksum() == expected {
                Ok(())
            } else {
                Err(io::Error::other("the file changed before the script ran"))
            };
        }
        let bytes = &buffer[..read];
        sum.add(bytes);
        io::Write::write_all(&mut output, bytes)?;
    }
    Err(io::ErrorKind::Interrupted.into())
}
