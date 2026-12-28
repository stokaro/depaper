//! Whether the queue of this process does its work.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

/// The queue looks for tasks every two seconds. After this time without a look, it hangs or
/// has ended.
const LONGEST: Duration = Duration::from_secs(30);

/// Tells others how the queue is. A waiting task says nothing about that: with a thousand
/// new files, each one waits for hours. But every look starts all tasks that have a place, so
/// a queue whose last look was good has nothing left to start.
#[derive(Clone, Debug)]
pub struct Pulse(Arc<Mutex<Look>>);

#[derive(Clone, Copy, Debug)]
struct Look {
    time: Instant,
    result: QueueState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueState {
    Works,
    /// The database gives errors, so no task starts.
    Fails,
    /// Other processes may take the work of this one, so it starts nothing.
    LockLost,
    /// It has not looked for tasks for a long time.
    Silent,
}

impl Pulse {
    pub(crate) fn new() -> Self {
        let result = QueueState::Works;
        Self(Arc::new(Mutex::new(Look {
            time: Instant::now(),
            result,
        })))
    }

    pub(crate) fn beat(&self, result: QueueState) {
        let time = Instant::now();
        *self.lock() = Look { time, result };
    }

    pub fn state(&self) -> QueueState {
        self.state_at(Instant::now())
    }

    fn state_at(&self, now: Instant) -> QueueState {
        let Look { time, result } = *self.lock();
        match now.saturating_duration_since(time) < LONGEST {
            true => result,
            false => QueueState::Silent,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Look> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queue_that_does_not_come_around_is_silent() {
        let pulse = Pulse::new();
        assert_eq!(pulse.state(), QueueState::Works);
        pulse.beat(QueueState::Fails);
        assert_eq!(pulse.state(), QueueState::Fails);
        let later = Instant::now() + LONGEST;
        assert_eq!(pulse.state_at(later), QueueState::Silent);
        pulse.beat(QueueState::Works);
        assert_eq!(pulse.state(), QueueState::Works);
    }
}
