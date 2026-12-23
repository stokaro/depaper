//! One limit for all child processes that run at the same time.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::Stop;

/// How often a waiting call looks whether it was canceled.
const LOOK: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub struct Gate {
    limit: usize,
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    used: usize,
    /// The first one is served first, so that a call which needs many places
    /// is not overtaken for ever by calls that need one.
    waiting: VecDeque<u64>,
    next: u64,
}

/// The call was canceled while it waited.
#[derive(Debug, PartialEq, Eq)]
pub struct Canceled;

/// Gives the places back at its end.
#[derive(Debug)]
pub struct Places<'a> {
    gate: &'a Gate,
    count: usize,
}

impl Places<'_> {
    /// How many places the call got. It can be fewer than it asked for.
    pub fn count(&self) -> usize {
        self.count
    }
}

impl Gate {
    pub fn new(limit: usize) -> Self {
        Self {
            limit: limit.max(1),
            state: Mutex::default(),
            changed: Condvar::new(),
        }
    }

    /// Waits for places. A call that asks for more than there are gets all.
    /// The time in the queue does not count for the time limit of the call.
    pub fn enter(&self, count: usize, stop: &Stop) -> Result<Places<'_>, Canceled> {
        let count = count.clamp(1, self.limit);
        let mut state = self.state();
        let number = state.next;
        state.next += 1;
        state.waiting.push_back(number);
        loop {
            if state.waiting.front() == Some(&number) && state.used + count <= self.limit {
                state.waiting.pop_front();
                state.used += count;
                drop(state);
                // The next call can need fewer places.
                self.changed.notify_all();
                return Ok(Places { gate: self, count });
            }
            if stop.is_stopped() {
                break;
            }
            let waited = self.changed.wait_timeout(state, LOOK);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        state.waiting.retain(|other| *other != number);
        drop(state);
        self.changed.notify_all();
        Err(Canceled)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Places<'_> {
    fn drop(&mut self) {
        self.gate.state().used -= self.count;
        self.gate.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn no_more_calls_run_than_the_limit_allows() {
        let gate = Gate::new(3);
        let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        std::thread::scope(|scope| {
            for count in [1, 2, 1, 3, 2, 1, 9, 1] {
                let (gate, running, most) = (&gate, &running, &most);
                scope.spawn(move || {
                    let places = gate.enter(count, &Stop::new()).unwrap();
                    let now = running.fetch_add(places.count, Ordering::SeqCst) + places.count;
                    most.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(5));
                    running.fetch_sub(places.count, Ordering::SeqCst);
                });
            }
        });
        assert_eq!(most.load(Ordering::SeqCst), 3);
        assert_eq!(gate.state().used, 0);
    }

    #[test]
    fn a_call_that_waits_can_be_canceled_and_does_not_block_the_next_one() {
        let gate = Gate::new(1);
        let stop = Stop::new();
        let first = gate.enter(1, &Stop::new()).unwrap();
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| gate.enter(1, &stop).err());
            stop.stop();
            assert_eq!(waiting.join().unwrap(), Some(Canceled));
        });
        drop(first);
        assert!(gate.enter(1, &Stop::new()).is_ok());
    }
}
