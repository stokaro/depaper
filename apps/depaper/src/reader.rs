//! The commands that read stored documents again, for example after a change of the
//! settings for OCR.

use std::cell::Cell;
use std::num::NonZero;
use std::pin::pin;
use std::time::{Duration, Instant};

use anyhow::{Context, bail, ensure};
use clap::Args;
use depaper_core::{Moves, ReadCounts, Renewals, Unread, WhatAgain, counted};
use depaper_processing::Stop;

use crate::commands::{Maintenance, Work};
use crate::old_files;

/// How often the log says how far a command is.
const SHOW: Duration = Duration::from_secs(30);

/// Make archive files for the documents that have none, and read their texts again.
/// The server can run meanwhile
#[derive(Args)]
pub struct Archiver {
    /// Also read documents that have an archive file, and replace it
    #[arg(short = 'f', long)]
    overwrite: bool,

    /// Only read the document with this ID
    #[arg(short, long, value_name = "ID")]
    document: Option<i64>,

    #[command(flatten)]
    many: Many,
}

/// Draw the thumbnails of all documents again. The server can run meanwhile
#[derive(Args)]
pub struct Thumbnails {
    /// Only draw the thumbnail of the document with this ID
    #[arg(short, long, value_name = "ID")]
    document: Option<i64>,

    #[command(flatten)]
    many: Many,
}

#[derive(Args)]
struct Many {
    /// How many documents are read at the same time. Together they use as many
    /// processors. Without it, a quarter of the processors is used, so the server has
    /// the others
    #[arg(long, value_name = "COUNT", allow_negative_numbers = true)]
    processes: Option<i64>,

    /// Do not show how many documents are done
    #[arg(long)]
    no_progress_bar: bool,
}

impl Maintenance for Archiver {
    const NAME: &'static str = "document_archiver";

    async fn run(self, work: Work<'_>) -> anyhow::Result<()> {
        let wanted = Unread {
            document: self.document,
            without_archive: !self.overwrite,
        };
        self.many.read(work, wanted, WhatAgain::Everything).await
    }
}

impl Maintenance for Thumbnails {
    const NAME: &'static str = "document_thumbnails";

    async fn run(self, work: Work<'_>) -> anyhow::Result<()> {
        let wanted = Unread {
            document: self.document,
            without_archive: false,
        };
        self.many.read(work, wanted, WhatAgain::Thumbnail).await
    }
}

impl Many {
    fn processes(&self) -> anyhow::Result<usize> {
        let Some(processes) = self.processes else {
            let all = std::thread::available_parallelism().map_or(1, NonZero::get);
            return Ok((all / 4).max(1));
        };
        ensure!(processes > 0, "--processes needs a number from 1");
        Ok(usize::try_from(processes)?)
    }

    async fn read(self, work: Work<'_>, wanted: Unread, what: WhatAgain) -> anyhow::Result<()> {
        let processes = self.processes()?;
        let Work {
            settings,
            archive,
            engines,
            stop: mut signal,
        } = work;
        let mut engines = engines.context("the checks found an error")?;
        engines.work_on(processes);
        let imports = engines.open(archive.clone(), settings, old_files(settings));
        let imports = imports.await?;
        // A new archive file has a number behind its name for a moment. As in the
        // server, somebody has to give it the right name.
        let moves = Moves::new(imports.clone());
        let mover = tokio::spawn(async move { moves.run().await });
        let renewals = Renewals::new(imports);
        renewals.finish().await;
        let documents = renewals.unread(wanted).await?;
        let all = documents.len();
        let shown_at = Cell::new(Instant::now());
        let show = |done: usize| {
            if !self.no_progress_bar && shown_at.get().elapsed() >= SHOW {
                shown_at.set(Instant::now());
                tracing::info!("{done} of {all} documents are done");
            }
        };
        let stop = Stop::new();
        let mut reading = pin!(renewals.read_all(documents, what, processes, &stop, show));
        let counts = tokio::select! {
            counts = &mut reading => counts,
            // Whoever is storing its files comes to an end first.
            () = &mut signal => {
                stop.stop();
                reading.await
            }
        };
        mover.abort();
        let counts = counts?;
        let text = summary(counts, what);
        if counts.is_stopped {
            bail!("a signal ended the program: {text}, and the others stay as they were");
        }
        tracing::info!("{text}");
        Ok(())
    }
}

fn summary(counts: ReadCounts, what: WhatAgain) -> String {
    let (one, end) = match what {
        WhatAgain::Everything => ("document", "read again"),
        WhatAgain::Thumbnail => ("thumbnail", "drawn again"),
    };
    let verb = if counts.done == 1 { "was" } else { "were" };
    let mut text = format!("{} {verb} {end}", counted(counts.done, one));
    if counts.failed > 0 {
        text += &format!(
            ", and {} stay as they were for the reasons above",
            counts.failed
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_leaves_processors_for_the_server() {
        let many = |processes| Many {
            processes,
            no_progress_bar: false,
        };
        let usual = many(None).processes().unwrap();
        let all = std::thread::available_parallelism().map_or(1, NonZero::get);
        assert!(usual == 1 || usual * 4 <= all, "{usual} of {all}");
        assert_eq!(many(Some(3)).processes().unwrap(), 3);
        for wrong in [0, -1] {
            assert!(many(Some(wrong)).processes().is_err());
        }
    }

    #[test]
    fn the_result_names_only_what_has_happened() {
        let mut counts = ReadCounts {
            done: 1,
            ..Default::default()
        };
        let of_documents = |counts| summary(counts, WhatAgain::Everything);
        assert_eq!(of_documents(counts), "1 document was read again");
        let of_thumbnails = summary(counts, WhatAgain::Thumbnail);
        assert_eq!(of_thumbnails, "1 thumbnail was drawn again");
        (counts.done, counts.failed) = (0, 2);
        let text = "0 documents were read again, and 2 stay as they were for the reasons above";
        assert_eq!(of_documents(counts), text);
    }
}
