//! The command that cleans the history up.

use clap::Args;
use depaper_core::Pruned;

use crate::commands::{Maintenance, Work};

/// Delete history entries whose object is gone. The server can run meanwhile
#[derive(Args)]
pub struct PruneHistory {
    /// Accepted for old scripts. There is no progress to show
    #[arg(long)]
    no_progress_bar: bool,
}

impl Maintenance for PruneHistory {
    const NAME: &'static str = "prune_audit_logs";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        let archive = work.archive;
        let prune = async { Ok(archive.prune_history().await?) };
        let left = "either all entries without an object are deleted or none";
        let pruned = work.unless_stopped(prune, left).await?;
        for Pruned { kind, object_id } in &pruned {
            tracing::info!(
                "an entry is gone, because its object does not exist: {kind} {object_id}"
            );
        }
        tracing::info!("deleted history entries: {}", pruned.len());
        Ok(())
    }
}
