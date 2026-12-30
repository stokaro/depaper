//! The regular jobs of the server. A new one is one more line in [`jobs`], with
//! the setting for its schedule.

use depaper_config::Settings;
use depaper_core::{Archive, Imports, Sanity, ScheduledRuns, TaskKind, Trash, reasons};
use depaper_database::counted;
use depaper_tasks::{Failure, Jobs, Outcome, Schedule};
use jiff::Timestamp;

use crate::{learning, sanity};

pub fn jobs(settings: &Settings, imports: &Imports, trash: &Trash, sanity: Sanity) -> Jobs {
    let archive = imports.archive();
    let scheduled = ScheduledRuns::new(imports.clone());
    let sessions = archive.clone();
    let (planner, learner) = (archive.clone(), archive.clone());
    let (daily, index) = (archive.clone(), archive.clone());
    let (bundles, files) = (archive.clone(), trash.clone());
    let (trash, days) = (trash.clone(), settings.trash_delay);
    Jobs::new(settings.time_zone.clone())
        .with_silent(
            "session_cleanup",
            settings.sign_in.session_cleanup,
            move || clean_sessions(sessions.clone()),
        )
        .with_silent(
            "share_link_bundle_cleanup",
            settings.bundle_schedule,
            move || clean_bundles(bundles.clone(), files.clone()),
        )
        .with(TaskKind::EmptyTrash, settings.trash_schedule, move |_| {
            empty_trash(trash.clone(), days)
        })
        // It has no task, so thousands of documents in one night hold up no import.
        .with_silent("check_workflows", settings.workflow_schedule, move || {
            run_workflows(scheduled.clone())
        })
        // The schedule only looks, and adds a task if there is something to learn.
        .with_silent("train_classifier", settings.automatic.schedule, move || {
            learning::plan(planner.clone())
        })
        .with(TaskKind::TrainClassifier, Schedule::Disabled, move |task| {
            learning::learn(learner.clone(), task)
        })
        .with_silent("daily_llm_index", settings.embedding_schedule, move || {
            let daily = daily.clone();
            async move {
                if let Err(error) = daily
                    .plan_embeddings(depaper_tasks::Trigger::Scheduled)
                    .await
                {
                    tracing::warn!("{}", crate::search::index_problem(error));
                }
            }
        })
        .with(TaskKind::LlmIndex, Schedule::Disabled, move |task| {
            update_passages(index.clone(), task)
        })
        .with(
            TaskKind::SanityCheck,
            settings.sanity_schedule,
            move |task| sanity::run_as_task(sanity.clone(), task),
        )
}

async fn update_passages(
    archive: Archive,
    task: depaper_tasks::Running,
) -> Result<Outcome, Failure> {
    tokio::select! {
        result = archive.index_embeddings(depaper_core::IndexAction::Update) => match result {
            Ok(count) => Ok(Outcome::default().with("updated_count", count.unwrap_or_default())),
            Err(error) => Err(Failure::new("IndexError", crate::search::index_problem(error))),
        },
        () = task.stopped() => Err(Failure::new("Stopped", "The model index update was stopped.")),
    }
}

/// Says how many documents the next run removes for good. After an update, or
/// with a clock that is wrong, this can be a surprise.
pub async fn announce_removal(settings: &Settings, trash: &Trash) {
    let Schedule::At(cron) = settings.trash_schedule else {
        return;
    };
    let zone = &settings.time_zone;
    let now = Timestamp::now().to_zoned_datetime(zone.clone());
    let Some(next) = cron.next_after(&now) else {
        return;
    };
    let count = trash.count_old(settings.trash_delay, next.as_microsecond());
    match count.await {
        Ok(0) => {}
        Ok(count) => tracing::info!(
            "the schedule removes {} from the trash for good, on {} at the latest; \
             PAPERLESS_EMPTY_TRASH_TASK_CRON=disable stops it",
            counted(count, "document"),
            next.to_zoned_datetime(zone.clone())
                .strftime("%Y-%m-%d at %H:%M")
        ),
        Err(error) => tracing::warn!("cannot look into the trash: {}", reasons(&error)),
    }
}

/// Removes what has been in the trash for too long. The administrator sees the
/// number in the list of tasks.
async fn empty_trash(trash: Trash, days: i64) -> Result<Outcome, Failure> {
    match trash.empty_old(days).await {
        Ok(count) => Ok(Outcome::default().with("deleted_count", count)),
        Err(error) => {
            tracing::error!("cannot empty the trash: {}", reasons(&error));
            Err(Failure::new(
                "TrashError",
                "Depaper cannot empty the trash. Its log has the reason.",
            ))
        }
    }
}

/// The links have ended already, so this only frees the disk.
async fn clean_bundles(archive: Archive, trash: Trash) {
    match archive.remove_expired_bundles().await {
        Ok(0) => {}
        Ok(count) => tracing::info!(count, "removed the bundles whose share links have ended"),
        // The next run removes them too.
        Err(error) => tracing::warn!("cannot remove old bundles: {}", reasons(&error)),
    }
    // Also those that an earlier run has left.
    trash.remove_bundle_files().await;
}

/// The next check goes on with what this one has not done.
async fn run_workflows(scheduled: ScheduledRuns) {
    if let Err(error) = scheduled.check().await {
        tracing::error!(
            "cannot run the workflows on their schedule: {}",
            reasons(&error)
        );
    }
}

/// The server does not accept a session that is over in any case, so a run that
/// is late does no harm.
async fn clean_sessions(archive: Archive) {
    match archive.remove_expired_sessions().await {
        Ok(0) => {}
        Ok(count) => tracing::info!(count, "removed the sessions that are over"),
        // The next run removes them too.
        Err(error) => tracing::warn!(%error, "cannot remove the sessions that are over"),
    }
}
