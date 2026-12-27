//! The automatic matching: what it may use, and the command that learns from the documents.

use std::cell::Cell;
use std::time::{Duration, Instant};

use anyhow::Context;
use clap::Args;
use depaper_config::Settings;
use depaper_core::{
    Archive, AutomaticMatching, Error, Trained, Training, Trigger, counted, reasons,
};
use depaper_tasks::{Failure, Outcome, Running};

use crate::commands::{Maintenance, Work};

/// The limits for the memory of a training. It may have a quarter of what is there, because
/// a scan can be read at the same moment. 100,000 documents need 340 MB.
const MOST_MEMORY: u64 = 768 << 20;
const LEAST_MEMORY: u64 = 128 << 20;

/// How often the command says what is left.
const SAY_EVERY: Duration = Duration::from_secs(5);

pub fn matching(settings: &Settings) -> AutomaticMatching {
    let all = depaper_child::memory();
    let memory = all.map_or(MOST_MEMORY, |all| {
        (all / 4).clamp(LEAST_MEMORY, MOST_MEMORY)
    });
    let automatic = &settings.automatic;
    let program = std::env::current_exe().unwrap_or_else(|_| "depaper".into());
    AutomaticMatching::new(
        automatic.folder.clone(),
        automatic.limit,
        settings.search_language,
        program,
        memory,
    )
}

/// Learn from the documents which labels new ones need. The server does this by itself, at
/// the times of PAPERLESS_TRAIN_TASK_CRON
#[derive(Args)]
pub struct LearnCommand {}

impl Maintenance for LearnCommand {
    const NAME: &'static str = "document_create_classifier";

    async fn run(self, mut work: Work<'_>) -> anyhow::Result<()> {
        let start = Instant::now();
        let last = Cell::new(None);
        let say = |training| {
            let is_reading = matches!(training, Training::Documents { .. });
            if let Some((was_reading, time)) = last.get()
                && was_reading == is_reading
                && Instant::duration_since(&Instant::now(), time) < SAY_EVERY
            {
                return;
            }
            last.set(Some((is_reading, Instant::now())));
            match training {
                Training::Documents { left, all } => {
                    tracing::info!("reading the documents: {left} of {all} are left");
                }
                Training::Labels { left, all } => {
                    tracing::info!("learning the labels: {left} of {all} are left");
                }
            }
        };
        let archive = work.archive;
        let learn = async {
            let trained = archive.learn_labels(say).await;
            trained.context("nothing was learned, and nothing has changed")
        };
        let left = "nothing was learned, and nothing has changed";
        let trained = work.unless_stopped(learn, left).await?;
        let time = start.elapsed().as_secs_f32();
        tracing::info!("{}, in {time:.1} seconds", in_words(trained));
        Ok(())
    }
}

fn in_words(trained: Trained) -> String {
    match trained {
        Trained::NoLabels { had_model } => {
            let model = match had_model {
                true => ", so the old model is gone",
                false => "",
            };
            format!("nothing to learn: no label uses the automatic matching{model}")
        }
        Trained::Unchanged => "nothing to learn: nothing has changed since the last time".into(),
        Trained::Learned {
            models,
            documents,
            labels,
        } => {
            let learned = format!(
                "learned {} from {}",
                counted(labels, "label"),
                counted(documents, "document")
            );
            match models {
                1 => learned,
                _ => format!(
                    "learned for {models} groups of users who see the same, and {learned} for \
                     the largest"
                ),
            }
        }
    }
}

/// The regular look of the server. The next one tries it again after an error.
pub async fn plan(archive: Archive) {
    if let Err(error) = archive.plan_training(Trigger::Scheduled).await {
        tracing::warn!(
            "cannot look whether there is something to learn from the documents: {}",
            reasons(&error)
        );
    }
}

/// The work of a task.
pub async fn learn(archive: Archive, task: Running) -> Result<Outcome, Failure> {
    let trained = tokio::select! {
        trained = archive.learn_labels(|_| {}) => trained,
        // The queue writes the reason.
        () = task.stopped() => return Err(Failure::new("Stopped", "The training was stopped.")),
    };
    match trained {
        Ok(trained) => {
            let words = in_words(trained);
            match trained {
                Trained::Learned { .. } => tracing::info!("{words}"),
                _ => tracing::debug!("{words}"),
            }
            Ok(Outcome::default())
        }
        Err(error @ Error::NothingToLearn) => {
            Err(Failure::new("NothingToLearn", sentence(&error.to_string())))
        }
        Err(error) => {
            tracing::error!("the last model stays, if there is one: {}", reasons(&error));
            Err(Failure::new(
                "TrainingError",
                "Depaper cannot learn from the documents. Its log has the reason.",
            ))
        }
    }
}

/// An error as a sentence for users.
fn sentence(error: &str) -> String {
    let mut letters = error.chars();
    let first = letters.next().map(|first| first.to_ascii_uppercase());
    first.into_iter().chain(letters).chain(['.']).collect()
}
