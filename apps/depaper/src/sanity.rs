//! The check of the stored files: as a command, and as a regular job of the server.

use std::cell::Cell;
use std::io::{self, Write};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use clap::Args;
use depaper_config::Settings;
use depaper_core::{Archive, Sanity, SanityCounts, SanityReport, Trigger, counted, reasons};
use depaper_storage::MediaStore;
use depaper_tasks::{Failure, Outcome, Running};
use tokio::task::spawn_blocking;

use crate::commands::{Maintenance, Work};
use crate::old_files;

/// How often the log says how far the command is.
const SHOW: Duration = Duration::from_secs(30);

/// Compare the files of all documents with the database, and look for files that belong
/// to nothing. It changes nothing, and the server can run meanwhile
#[derive(Args)]
pub struct SanityChecker {
    /// Do not show how many documents are done
    #[arg(long)]
    no_progress_bar: bool,

    /// End with the exit code 1 if a document has an error. Without this option, the exit code
    /// only says whether the check was possible
    #[arg(long)]
    fail_on_errors: bool,
}

/// The check for this installation.
pub fn sanity(settings: &Settings, archive: &Archive, media: &MediaStore) -> Sanity {
    Sanity::new(archive.clone(), media.clone(), Some(old_files(settings)))
        .without_folder(settings.directories.trash.clone())
        .with_logo(settings.app_logo.clone())
}

impl Maintenance for SanityChecker {
    const NAME: &'static str = "document_sanity_checker";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        let root = work.settings.directories.media.clone();
        let media = spawn_blocking(move || MediaStore::find(&root)).await??;
        let sanity = sanity(work.settings, work.archive, &media);
        let shown_at = Cell::new(Instant::now());
        let show = |done: usize, all: usize| {
            if !self.no_progress_bar && shown_at.get().elapsed() >= SHOW {
                shown_at.set(Instant::now());
                tracing::info!("{done} of {all} documents and versions are done");
            }
        };
        let check = async { Ok(sanity.check(show).await?) };
        let left = "nothing is known about the rest of the files";
        let report = work.unless_stopped(check, left).await?;
        let written = io::stdout().write_all(table(&report).as_bytes());
        written.context("cannot write the report")?;
        if self.fail_on_errors && report.counts().with_errors > 0 {
            bail!("some documents have errors, see the table");
        }
        Ok(())
    }
}

/// A title can have signs that a terminal obeys.
fn in_one_line(title: &str) -> String {
    let signs = title.chars().map(|c| match c.is_control() {
        true => c.escape_default().to_string(),
        false => c.to_string(),
    });
    signs.collect()
}

/// The level, the document and the problem in columns, and then the numbers.
fn table(report: &SanityReport) -> String {
    let mut rows = Vec::new();
    for document in &report.documents {
        let name = format!("#{} {}", document.id, in_one_line(&document.title));
        rows.extend(
            document
                .lines()
                .map(|(level, text)| (level.name(), name.clone(), text)),
        );
    }
    let others = report.others.iter();
    rows.extend(others.map(|other| ("warning", "(global)".into(), other.to_string())));
    let mut text = String::new();
    if !rows.is_empty() {
        rows.insert(0, ("Level", "Document".into(), "Problem".into()));
        // A long title pushes only its own problem to the right.
        let width = |name: &String| name.chars().count().min(40);
        let widest = rows.iter().map(|(_, name, _)| width(name)).max();
        let widest = widest.unwrap_or_default();
        for (level, name, problem) in rows {
            text += &format!("{level:11}  {name:widest$}  {problem}\n");
        }
        text += "\n";
    }
    match report.is_clean() {
        true => {
            let checked = counted(report.checked, "document");
            text += &format!("No problems found. {checked} checked.\n");
        }
        false => text += &format!("{}.\n", report.counts()),
    }
    text
}

/// Checks everything, and writes the problems into the log. A run of the schedule fails if there
/// is an error, so that an administrator sees it in the list of tasks. Somebody who has started
/// the check looks at its result, so it succeeds then. Both records have the numbers.
pub async fn run_as_task(sanity: Sanity, task: Running) -> Result<Outcome, Failure> {
    let report = tokio::select! {
        report = sanity.check(|_, _| {}) => report,
        // The queue writes why.
        () = task.stopped() => return Err(Failure::new("Stopped", "The check was stopped.")),
    };
    let report = report.map_err(|error| {
        tracing::error!("cannot check the files: {}", reasons(&error));
        Failure::new(
            "SanityCheckError",
            "Depaper cannot check the files. Its log has the reason.",
        )
    })?;
    report.tell_log();
    let counts = report.counts();
    if task.trigger_source == Trigger::Scheduled && counts.with_errors > 0 {
        let message = format!("{counts}. The log names each problem.");
        return Err(fields(counts).into_iter().fold(
            Failure::new("SanityCheckFailed", message),
            |failure, (name, count)| failure.with(name, count),
        ));
    }
    let outcome = Outcome::default();
    Ok(fields(counts)
        .into_iter()
        .fold(outcome, |outcome, (name, count)| outcome.with(name, count)))
}

/// The numbers for the record of a task.
fn fields(counts: SanityCounts) -> [(&'static str, usize); 5] {
    [
        ("documents_checked", counts.checked),
        ("documents_with_errors", counts.with_errors),
        ("documents_with_warnings", counts.with_warnings),
        ("documents_with_information", counts.with_information),
        ("global_warnings", counts.global_warnings),
    ]
}
