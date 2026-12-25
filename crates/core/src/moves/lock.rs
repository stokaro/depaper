//! The lock of the media folder for many moves in a row.

use std::ops::Deref;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use depaper_storage::{LOCK_LIMIT, LOCK_RETRY, MediaLock};

use super::trouble::Trouble;
use super::{Inner, TURN};
use crate::import::blocking;

/// Others look for the lock every [`LOCK_RETRY`]. If somebody takes it again at
/// once, they find it only by luck. In this time, each of them looks once.
const GAP: Duration = LOCK_RETRY.saturating_add(Duration::from_millis(25));

/// How long this process has had the lock since others could get it.
#[derive(Default)]
pub(super) struct Use {
    held: Duration,
    released: Option<Instant>,
}

impl Use {
    /// How long to wait before the lock is taken again. Short moves, such as
    /// those of single changes, do not wait each time.
    fn pause(&mut self, now: Instant) -> Duration {
        let free = self.released.map(|time| now.duration_since(time));
        let left = free.map_or(Duration::ZERO, |free| GAP.saturating_sub(free));
        if left.is_zero() {
            self.held = Duration::ZERO;
        }
        if self.held < TURN / 2 {
            return Duration::ZERO;
        }
        self.held = Duration::ZERO;
        left
    }

    fn end(&mut self, held: Duration, now: Instant) {
        self.held += held;
        self.released = Some(now);
    }
}

/// The lock, and the time since when this process has it.
pub(super) struct Held<'a> {
    lock: Arc<MediaLock>,
    since: Instant,
    used: &'a Mutex<Use>,
}

impl Deref for Held<'_> {
    type Target = Arc<MediaLock>;

    fn deref(&self) -> &Self::Target {
        &self.lock
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
        used.end(self.since.elapsed(), Instant::now());
    }
}

impl Inner {
    /// Without the lock, nobody can move a file, whatever the reason is.
    pub(super) async fn lock(&self) -> Result<Held<'_>, Trouble> {
        let pause = {
            let mut used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
            used.pause(Instant::now())
        };
        if !pause.is_zero() {
            tokio::time::sleep(pause).await;
        }
        let media = self.imports.media().clone();
        let lock = blocking(move || media.lock(LOCK_LIMIT)).await;
        let lock = lock.map_err(|error| Trouble {
            error: error.into(),
            concerns_all: true,
        })?;
        Ok(Held {
            lock: Arc::new(lock),
            since: Instant::now(),
            used: &self.used,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn others_get_the_lock_after_each_turn() {
        let (start, mut used) = (Instant::now(), Use::default());
        assert_eq!(used.pause(start), Duration::ZERO);
        used.end(TURN, start);
        assert_eq!(used.pause(start), GAP);
        assert!(GAP > LOCK_RETRY);
        // The rest of a gap is enough, and a long one was enough already.
        used.end(TURN, start);
        let part = Duration::from_millis(25);
        assert_eq!(used.pause(start + part), GAP - part);
        used.end(TURN, start);
        assert_eq!(used.pause(start + GAP), Duration::ZERO);
    }

    #[test]
    fn short_moves_wait_only_now_and_then() {
        let (now, mut used) = (Instant::now(), Use::default());
        let pauses = (0..100).filter(|_| {
            let pause = used.pause(now);
            used.end(TURN / 20, now);
            !pause.is_zero()
        });
        assert_eq!(pauses.count(), 9);
    }
}
