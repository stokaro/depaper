//! The order in which work gets a connection.
//!
//! The pool of `sqlx` has one line, and a request needs several connections one
//! after the other. Under load, it would go to the end of the line each time,
//! behind requests that have only just come. So a request that has begun goes
//! before a new one, and the work of the server itself goes before both.
//!
//! A transaction that waits for a lock inside of the database keeps its
//! connection. SQLite has one writer at a time, so soon all connections of the
//! pool would wait there, and nobody could read. So the writers have a line of
//! their own, and wait there before they take a connection.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::oneshot::{Receiver, Sender, channel};
use tokio::time::timeout;

use crate::changes::Rank;
use crate::{Changes, Error};

/// How long a request waits that has changed something already. Nobody could
/// tell its client what is done and what is not.
const LONGEST_AFTER_CHANGE: Duration = Duration::from_secs(60);

/// The log has one line in this time about work that waited in vain.
const PAUSE_IN_LOG: Duration = Duration::from_secs(60);

/// A number of places, and the work that waits for them.
#[derive(Clone, Debug)]
pub(crate) struct Line(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    /// What the places are for, in the log.
    purpose: &'static str,
    state: Mutex<State>,
}

#[derive(Debug)]
struct State {
    /// The places that nobody uses. Work waits only if there are none.
    free: usize,
    /// One line for each rank.
    waiting: [VecDeque<Sender<Place>>; Rank::ALL.len()],
    last_note: Option<Instant>,
}

/// The right to use a connection, or to write. The next work gets it when it is
/// dropped.
#[derive(Debug)]
pub(crate) struct Place(Line);

impl Line {
    pub fn new(places: u32, purpose: &'static str) -> Self {
        Self(Arc::new(Shared {
            purpose,
            state: Mutex::new(State {
                free: places as usize,
                waiting: Default::default(),
                last_note: None,
            }),
        }))
    }

    /// Waits for a place. After the limit, the error is `is_busy`.
    pub async fn place(&self, rank: Rank, limit: Duration) -> Result<Place, Error> {
        let turn = {
            let mut state = self.lock();
            if state.free > 0 {
                state.free -= 1;
                return Ok(Place(self.clone()));
            }
            state.wait(rank)
        };
        let limit = match Changes::are_final() {
            true => limit.max(LONGEST_AFTER_CHANGE),
            false => limit,
        };
        if let Ok(Ok(place)) = timeout(limit, turn).await {
            return Ok(place);
        }
        self.note(limit);
        Err(sqlx::Error::PoolTimedOut.into())
    }

    fn note(&self, limit: Duration) {
        let mut state = self.lock();
        state.remove_gone();
        if state
            .last_note
            .is_some_and(|last| last.elapsed() < PAUSE_IN_LOG)
        {
            return;
        }
        state.last_note = Some(Instant::now());
        let waiting: usize = state.waiting.iter().map(VecDeque::len).sum();
        drop(state);
        tracing::warn!(
            waiting,
            "the database has too much to do: something waited {limit:?} in vain for {}",
            self.0.purpose
        );
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        let state = self.0.state.lock();
        state.unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let next = {
            let mut state = self.0.lock();
            let next = state.next();
            if next.is_none() {
                state.free += 1;
            }
            next
        };
        if let Some(next) = next {
            // If this work has just gone, the new place is dropped here, and the
            // one after it gets the turn.
            let _ = next.send(Place(self.0.clone()));
        }
    }
}

impl State {
    fn wait(&mut self, rank: Rank) -> Receiver<Place> {
        let (sender, receiver) = channel();
        self.waiting[rank as usize].push_back(sender);
        receiver
    }

    fn next(&mut self) -> Option<Sender<Place>> {
        self.remove_gone();
        self.waiting.iter_mut().find_map(VecDeque::pop_front)
    }

    /// Removes the work that does not wait any more.
    fn remove_gone(&mut self) {
        for waiting in &mut self.waiting {
            waiting.retain(|sender| !sender.is_closed());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tokio::task::yield_now;

    use super::*;

    const LIMIT: Duration = Duration::from_secs(10);

    fn line() -> Line {
        Line::new(1, "a test")
    }

    /// Work that waits for the line and then tells its name.
    async fn wait(line: Line, name: &'static str, done: Arc<Mutex<Vec<&'static str>>>) {
        let _place = line.place(Rank::of_this_work(), LIMIT).await.unwrap();
        done.lock().unwrap().push(name);
    }

    #[tokio::test(start_paused = true)]
    async fn a_request_that_has_begun_goes_before_new_ones() {
        let (line, done) = (line(), Arc::default());
        let first = line.place(Rank::of_this_work(), LIMIT).await.unwrap();
        let wait = |name| wait(line.clone(), name, Arc::clone(&done));
        let begun = |name| {
            let work = wait(name);
            async move {
                Rank::rise();
                work.await;
            }
        };
        let changes = Changes::default();
        let mut tasks = vec![
            tokio::spawn(changes.watch(wait("new 1"))),
            tokio::spawn(Changes::default().watch(wait("new 2"))),
            tokio::spawn(Changes::default().watch(begun("begun"))),
        ];
        yield_now().await;
        tasks.push(tokio::spawn(wait("import")));
        yield_now().await;
        drop(first);
        for task in tasks {
            task.await.unwrap();
        }
        assert_eq!(*done.lock().unwrap(), ["import", "begun", "new 1", "new 2"]);
    }

    #[tokio::test(start_paused = true)]
    async fn work_that_is_gone_does_not_keep_the_place() {
        let line = line();
        let first = line.place(Rank::of_this_work(), LIMIT).await.unwrap();
        let gone = tokio::spawn({
            let line = line.clone();
            async move { line.place(Rank::of_this_work(), LIMIT).await.map(drop) }
        });
        yield_now().await;
        gone.abort();
        gone.await.unwrap_err();
        drop(first);
        let _place = line.place(Rank::New, Duration::ZERO).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn only_work_that_has_changed_nothing_gives_up_soon() {
        let line = line();
        let _first = line.place(Rank::of_this_work(), LIMIT).await.unwrap();
        for (has_changed, expected) in [(false, LIMIT), (true, LONGEST_AFTER_CHANGE)] {
            let start = tokio::time::Instant::now();
            let work = async {
                if has_changed {
                    Changes::begin();
                }
                line.place(Rank::of_this_work(), LIMIT).await
            };
            let error = Changes::default().watch(work).await.unwrap_err();
            assert!(error.is_busy(), "{error:?}");
            assert_eq!(start.elapsed().as_secs(), expected.as_secs());
        }
    }
}
