//! The search index: where the server keeps it, and the command that builds it.

use std::path::PathBuf;

use anyhow::Context;
use clap::{Args, ValueEnum};
use depaper_config::Settings;
use depaper_core::{Archive, Rebuild, SMALLEST_MEMORY, SearchIndex, counted};

use crate::commands::{Maintenance, Work};

/// The folder in the data directory. The index of paperless-ngx is in another
/// one, and Depaper does not touch it.
const FOLDER: &str = "depaper-search";

const MEGABYTE: usize = 1 << 20;

/// Build the search index again. The server can run meanwhile
#[derive(Args)]
pub struct IndexCommand {
    action: Action,
    /// Build the index only if the start of the server would do it
    #[arg(long)]
    if_needed: bool,
    /// Accepted for old scripts. A new index is always empty at the beginning
    #[arg(long)]
    recreate: bool,
    /// The memory for new entries, in megabytes
    #[arg(long, value_name = "MEGABYTES", default_value_t = 512, value_parser = memory)]
    heap_size_mb: usize,
    /// Do not show how many documents are left
    #[arg(long)]
    no_progress_bar: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Action {
    /// Build a new index, and then replace the old one
    Reindex,
    /// Accepted for old scripts. The server does this work by itself
    Optimize,
}

pub fn folder(settings: &Settings) -> PathBuf {
    settings.directories.data.join(FOLDER)
}

pub fn index(settings: &Settings) -> SearchIndex {
    let time_zone = settings.time_zone.clone();
    SearchIndex::new(
        folder(settings),
        settings.search_language,
        time_zone,
        settings.search_threshold,
    )
}

/// Reads a number of megabytes that is enough.
fn memory(text: &str) -> Result<usize, String> {
    let smallest = SMALLEST_MEMORY.div_ceil(MEGABYTE);
    let number = text.parse().ok().filter(|number| *number >= smallest);
    number.ok_or_else(|| format!("it must be {smallest} or more"))
}

impl Maintenance for IndexCommand {
    const NAME: &'static str = "document_index";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        if let Action::Optimize = self.action {
            tracing::info!("there is nothing to do, because the server keeps the index in order");
            return Ok(());
        }
        let (archive, folder) = (work.archive, folder(work.settings));
        let build = async {
            let problem = || format!("cannot write the search index in {}", folder.display());
            self.build(archive).await.with_context(problem)
        };
        let left = "the old search index stays";
        work.unless_stopped(build, left).await
    }
}

impl IndexCommand {
    async fn build(&self, archive: &Archive) -> anyhow::Result<()> {
        let progress = |left: usize, all: usize| {
            if !self.no_progress_bar {
                tracing::info!("{left} of {all} documents are left");
            }
        };
        if self.if_needed {
            let Rebuild { documents, written } = archive.repair_search_index(progress).await?;
            let documents = counted(documents, "document");
            match written {
                0 => tracing::info!("the search index is current, with {documents}"),
                _ => tracing::info!(
                    "the search index is complete, with {documents}; entries that are new, \
                     changed or gone: {written}"
                ),
            }
            return Ok(());
        }
        let memory = self.heap_size_mb.saturating_mul(MEGABYTE);
        let Rebuild { documents, .. } = archive.rebuild_search_index(memory, progress).await?;
        let documents = counted(documents, "document");
        tracing::info!("the new search index is complete, with {documents}");
        Ok(())
    }
}
