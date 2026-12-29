//! Apply matching rules to the current text of existing documents.

use anyhow::Context;
use clap::{ArgAction, Args};
use depaper_core::{Kind, Moves, Retag, Retagged, counted, escaped};

use crate::commands::{Maintenance, Work};
use crate::old_files;

/// Reconsider labels on stored documents. Use --suggest to preview the changes
#[derive(Args)]
pub struct Retagger {
    /// Set correspondents
    #[arg(short, long)]
    correspondent: bool,
    /// Add matching tags and their parents
    #[arg(short = 'T', long)]
    tags: bool,
    /// Set document types
    #[arg(short = 't', long = "document_type")]
    document_type: bool,
    /// Set storage paths
    #[arg(short, long = "storage_path")]
    storage_path: bool,
    /// Only consider documents with an inbox tag
    #[arg(short, long)]
    inbox_only: bool,
    /// Include both ends of this range of document IDs
    #[arg(long, num_args = 2, value_names = ["FIRST", "LAST"], action = ArgAction::Set)]
    id_range: Vec<i64>,
    /// Choose the first name when several match a single field
    #[arg(long)]
    use_first: bool,
    /// Replace existing values and remove labels that no longer match
    #[arg(short = 'f', long)]
    overwrite: bool,
    /// List changes without saving them
    #[arg(long)]
    suggest: bool,
    /// Link to documents in the preview
    #[arg(long, value_name = "URL")]
    base_url: Option<String>,
    /// Suppress progress messages
    #[arg(long)]
    no_progress_bar: bool,
}

impl Maintenance for Retagger {
    const NAME: &'static str = "document_retagger";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        let options = [
            (self.correspondent, Kind::Correspondent, "Correspondents"),
            (self.document_type, Kind::DocumentType, "Document types"),
            (self.tags, Kind::Tag, "Tags"),
            (self.storage_path, Kind::StoragePath, "Storage paths"),
        ];
        let kinds: Vec<_> = options.iter().filter(|o| o.0).map(|o| o.1).collect();
        if kinds.is_empty() {
            println!("Choose at least one of -c, -T, -t and -s. Nothing changed.");
            return Ok(());
        }
        let choice = Retag {
            kinds,
            id_range: match self.id_range.as_slice() {
                &[first, last] => Some((first, last)),
                _ => None,
            },
            inbox_only: self.inbox_only,
            suggest: self.suggest,
            overwrite: self.overwrite,
            use_first: self.use_first,
        };
        let engines = work.engines.take();
        let settings = work.settings;
        let archive = work.archive;
        let mut totals = [0_usize; 4];
        let mut removed = [0_usize; 4];
        let mut changed = 0;
        let show = |row: Retagged| {
            if self.suggest && changed == 0 {
                println!("Document | Label | Add | Remove");
            }
            changed += 1;
            if !self.no_progress_bar && changed % 100 == 0 {
                tracing::info!("found changes for {changed} documents");
            }
            let document = match &self.base_url {
                Some(base) if self.suggest => escaped(format!(
                    "{}/documents/{}",
                    base.trim_end_matches('/'),
                    row.id
                )),
                _ => row.id.to_string(),
            };
            for (index, (_, kind, name)) in options.iter().enumerate() {
                let values = |labels: &[(Kind, String)], count: &mut usize| {
                    let mut shown = vec![];
                    for (field, label) in labels {
                        if field == kind {
                            *count += 1;
                            if self.suggest {
                                shown.push(escaped(label));
                            }
                        }
                    }
                    shown.join(", ")
                };
                let add = values(&row.added, &mut totals[index]);
                let remove = values(&row.removed, &mut removed[index]);
                if !add.is_empty() || !remove.is_empty() {
                    println!("{document} | {name} | {add} | {remove}");
                }
            }
        };
        let run = async {
            if self.suggest {
                let program = std::env::current_exe()?;
                return Ok(choice
                    .preview(archive, &program, settings.import.expression_time, show)
                    .await?);
            }
            let engines = engines.context("the checks found an error")?;
            let imports = engines
                .open(archive.clone(), settings, old_files(settings))
                .await?;
            Ok(Moves::new(imports).retag(&choice, show).await?)
        };
        let report = work
            .unless_stopped(run, "the remaining documents were skipped")
            .await?;
        if self.suggest && changed == 0 {
            println!("Nothing would change.");
        }
        let action = if self.suggest {
            "would change"
        } else {
            "changed"
        };
        println!(
            "Checked {}. {changed} {action}.",
            counted(report.checked, "document")
        );
        for (i, (enabled, kind, name)) in options.iter().enumerate() {
            if *enabled {
                let verb = if *kind == Kind::Tag { "add" } else { "set" };
                println!("{name} | {verb} {} | remove {}", totals[i], removed[i]);
            }
        }
        for message in report.messages {
            println!("{message}");
        }
        if report.omitted > 0 {
            println!("Omitted {}.", counted(report.omitted, "matching message"));
        }
        Ok(())
    }
}
