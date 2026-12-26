//! How work in the background goes on after a failure.

use std::time::Duration;

use depaper_database::{Meaning, escaped};
use depaper_tasks::Running;
use tokio::time::sleep;

use crate::{Archive, Error};

/// How long a task waits after a failure of the database.
const PAUSE: Duration = Duration::from_secs(2);

const PAUSE_AFTER_CONFLICT: Duration = Duration::from_millis(20);

/// How often a step can lose its connection while the database answers others.
/// Then the step is probably the reason.
const CUTS: usize = 5;

/// How often it can lose its connection at all. A database that starts again
/// does this once or twice. One that falls down because of the step does it each
/// time.
const FALLS: usize = 20;

/// How often a step runs before the task gives up.
#[derive(Clone, Copy)]
pub(crate) struct Tries {
    /// After a failure of which nobody knows whether another try helps.
    pub refusals: usize,
    /// Because of another change at the same moment.
    pub conflicts: usize,
}

/// The failures of a step until now.
struct Failures {
    tries: Tries,
    refusals: usize,
    conflicts: usize,
    cuts: usize,
    falls: usize,
}

impl Failures {
    fn new(tries: Tries) -> Self {
        Self {
            tries,
            refusals: 0,
            conflicts: 0,
            cuts: 0,
            falls: 0,
        }
    }

    /// The pause before the next try, or nothing if there is none. `answers`
    /// says whether the database does its work for others.
    fn pause_after(&mut self, meaning: Meaning, answers: bool) -> Option<Duration> {
        let (has_next, pause) = match meaning {
            Meaning::Conflict => {
                self.conflicts += 1;
                (self.conflicts < self.tries.conflicts, PAUSE_AFTER_CONFLICT)
            }
            Meaning::Cut => {
                self.cuts += usize::from(answers);
                self.falls += 1;
                (self.cuts < CUTS && self.falls < FALLS, PAUSE)
            }
            Meaning::Away => (true, PAUSE),
            Meaning::TooLarge { .. } => (false, PAUSE),
            Meaning::Refusal => {
                self.refusals += 1;
                (self.refusals < self.tries.refusals, PAUSE)
            }
        };
        has_next.then_some(pause)
    }
}

/// Why a step of a task has no result.
pub(crate) enum GaveUp {
    /// The server stops, the time is over, or another server has the work now.
    Stopped,
    /// More tries do not help.
    Failed(Error),
}

/// Whoever waits for the database: a task of the queue, or a command.
pub(crate) trait Waits {
    /// Is ready when the work must end.
    fn stopped(&self) -> impl Future<Output = ()> + Send;

    /// For the log.
    fn task_id(&self) -> Option<&str>;
}

impl Waits for Running {
    fn stopped(&self) -> impl Future<Output = ()> + Send {
        Self::stopped(self)
    }

    fn task_id(&self) -> Option<&str> {
        Some(&self.task_id)
    }
}

/// Runs a step of a task until it has a result.
///
/// The queue does one task after the other. So a step that fails each time would
/// stop the work of everybody. Only a database that is away can last, because
/// nobody else can work then either. `work` is for the log.
pub(crate) async fn persist<T, F>(
    archive: &Archive,
    task: &impl Waits,
    work: &str,
    tries: Tries,
    step: impl Fn() -> F,
) -> Result<T, GaveUp>
where
    F: Future<Output = Result<T, Error>>,
{
    let mut failures = Failures::new(tries);
    let mut is_waiting = false;
    loop {
        let error = match step().await {
            Ok(value) => return Ok(value),
            Err(error) => error,
        };
        let meaning = error.meaning();
        let answers = meaning == Meaning::Cut && archive.ping().await.is_ok();
        let Some(pause) = failures.pause_after(meaning, answers) else {
            return Err(GaveUp::Failed(error));
        };
        if pause == PAUSE && !std::mem::replace(&mut is_waiting, true) {
            tracing::warn!(
                task = task.task_id(),
                work = %escaped(work),
                "a task waits for the database: {}",
                escaped(format!("{error:?}"))
            );
        }
        tokio::select! {
            () = task.stopped() => return Err(GaveUp::Stopped),
            () = sleep(pause) => {}
        }
    }
}

/// Whether an error that has just come concerns all documents and notes, so that
/// work on many of them has to stop.
pub(crate) async fn concerns_all(archive: &Archive, error: &Error) -> bool {
    error.concerns_all() && !is_lone_cut(archive, error).await
}

/// Something about a document can cut the connection each time. Then the database
/// is there, and only this document has the problem.
pub(crate) async fn is_lone_cut(archive: &Archive, error: &Error) -> bool {
    error.meaning() == Meaning::Cut && archive.ping().await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How often a step runs that has this failure each time, or nothing if it
    /// has no end.
    fn runs(meaning: Meaning, answers: bool) -> Option<usize> {
        let mut failures = Failures::new(Tries {
            refusals: 3,
            conflicts: 50,
        });
        (1..1000).find(|_| failures.pause_after(meaning, answers).is_none())
    }

    #[test]
    fn only_a_database_that_is_away_can_hold_a_task_for_ever() {
        let too_large = Meaning::TooLarge { bytes: 9, limit: 8 };
        for (meaning, answers, expected) in [
            (Meaning::Conflict, true, Some(50)),
            (Meaning::Cut, true, Some(CUTS)),
            (Meaning::Cut, false, Some(FALLS)),
            (Meaning::Away, false, None),
            (too_large, true, Some(1)),
            (Meaning::Refusal, true, Some(3)),
        ] {
            assert_eq!(runs(meaning, answers), expected, "{meaning:?}");
        }
    }
}
