//! The regular job that removes the sessions that are over. The server does not
//! accept such a session in any case, so a job that is late does no harm.

use std::time::Duration;

use depaper_config::{Cron, Schedule, TimeZone};
use depaper_core::Archive;
use jiff::Timestamp;

/// The clock of a computer can jump, for example after a sleep, so the job
/// looks at it again after this time.
const LONGEST_SLEEP: Duration = Duration::from_secs(60);

/// Runs at once and then at each time of the schedule. A server that is off
/// every night cleans up at its start.
pub async fn clean_up(archive: Archive, schedule: Schedule, zone: TimeZone) {
    let Schedule::At(cron) = schedule else {
        return;
    };
    loop {
        match archive.remove_expired_sessions().await {
            Ok(0) => {}
            Ok(count) => tracing::info!(count, "removed the sessions that are over"),
            // The next run removes them too.
            Err(error) => tracing::warn!(%error, "cannot remove the sessions that are over"),
        }
        let Some(next) = next(&cron, &zone, Timestamp::now()) else {
            tracing::warn!("PAPERLESS_SESSION_CLEANUP_TASK_CRON names a day that never comes");
            return;
        };
        while let Some(rest) = time_until(next, Timestamp::now()) {
            tokio::time::sleep(rest.min(LONGEST_SLEEP)).await;
        }
    }
}

fn next(cron: &Cron, zone: &TimeZone, now: Timestamp) -> Option<Timestamp> {
    let next = cron.next_after(&now.to_zoned_datetime(zone.clone()))?;
    Some(next.timestamp())
}

fn time_until(time: Timestamp, now: Timestamp) -> Option<Duration> {
    let rest = Duration::try_from(time.duration_since(now)).ok()?;
    (!rest.is_zero()).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_job_waits_for_the_time_of_the_schedule() {
        let [now, later]: [Timestamp; 2] =
            ["2026-05-01T01:30:00Z", "2026-05-01T03:00:00Z"].map(|time| time.parse().unwrap());
        assert_eq!(time_until(later, now), Some(Duration::from_secs(5400)));
        assert_eq!(time_until(now, now), None);
        assert_eq!(time_until(now, later), None);
    }
}
