//! The command that gives the files of all documents their names, for example
//! after a change of `PAPERLESS_FILENAME_FORMAT`.

use anyhow::Context;
use clap::Args;
use depaper_core::{Moves, Renamed, counted};

use crate::commands::{Maintenance, Work};
use crate::old_files;

/// Give the files of all documents the names that they should have now. The
/// server can run meanwhile
#[derive(Args)]
pub struct RenamerCommand {
    /// Do not show how many documents are done
    #[arg(long)]
    no_progress_bar: bool,
}

impl Maintenance for RenamerCommand {
    const NAME: &'static str = "document_renamer";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        let engines = work.engines.take().context("the checks found an error")?;
        let (archive, settings) = (work.archive.clone(), work.settings);
        let imports = engines.open(archive, settings, old_files(settings)).await?;
        let moves = Moves::new(imports);
        let show = |done: usize, all: usize| {
            if !self.no_progress_bar && done > 0 {
                tracing::info!("{done} of {all} documents are done");
            }
        };
        let rename = async { Ok(moves.rename_all(show).await?) };
        let left = "the other files keep their names until the next run";
        let renamed = work.unless_stopped(rename, left).await?;
        tracing::info!("{}", summary(renamed));
        Ok(())
    }
}

fn summary(renamed: Renamed) -> String {
    let Renamed {
        documents,
        moved,
        failed,
        waiting,
    } = renamed;
    let mut text = format!(
        "looked at {}; {moved} of them got new names for their files",
        counted(documents, "document")
    );
    if failed > 0 {
        text += &format!(", and {failed} keep the old ones for the reasons above");
    }
    if waiting > 0 {
        text += &format!(
            "; {waiting} have to wait until the data of paperless-ngx is gone, because this disk \
             cannot give a file two names"
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_result_names_only_what_has_happened() {
        let mut renamed = Renamed {
            documents: 1,
            ..Default::default()
        };
        let nothing = "looked at 1 document; 0 of them got new names for their files";
        assert_eq!(summary(renamed), nothing);
        renamed.failed = 2;
        assert!(summary(renamed).ends_with(", and 2 keep the old ones for the reasons above"));
        renamed.waiting = 3;
        assert!(summary(renamed).contains("; 3 have to wait"));
    }
}
