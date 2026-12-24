//! The regular jobs of the server. A new one is one more line in [`jobs`], with
//! the setting for its schedule.

use depaper_config::Settings;
use depaper_core::Archive;
use depaper_tasks::Jobs;

pub fn jobs(settings: &Settings, archive: &Archive) -> Jobs {
    let sessions = archive.clone();
    Jobs::new(settings.time_zone.clone()).with_silent(
        "session_cleanup",
        settings.sign_in.session_cleanup,
        move || clean_sessions(sessions.clone()),
    )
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
