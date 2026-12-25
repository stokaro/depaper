//! The order in which work gets a connection.
//!
//! The pool of `sqlx` has one line, and a request needs several connections one
//! after the other. Under load, it would go to the end of the line each time,
//! behind requests that have only just come. So a request that has begun goes
//! before a new one, and the work of the server itself goes before both.
//!
//! No rank can keep a lower one waiting for ever. After three places for higher
//! ranks, the next one goes to a lower rank where somebody waits. So a crowd in
//! one rank, for example of strangers who send passwords, never shuts out the
//! others.
//!
//! Requests cannot have all connections. They could all wait for one lock, and
//! then the health check would call the server broken. So one connection is only
//! for the server itself.
//!
//! A transaction that waits for a lock inside of the database keeps its
//! connection. SQLite has one writer at a time, so soon all connections of the
//! pool would wait there, and nobody could read. So the writers have a line of
//! their own, and wait there before they take a connection.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::oneshot::{Receiver, Sender, channel};
use tokio::time::timeout;

use crate::changes::Rank;
use crate::{Changes, Error};

/// How long a request waits that has changed something already. Nobody could
/// tell its client what is done and what is not.
const LONGEST_AFTER_CHANGE: Duration = Duration::from_secs(60);

/// How many places go to higher ranks while a lower one waits.
const MOST_BEFORE_LOWER: u32 = 3;

/// A number of places, and the work that waits for them.
#[derive(Clone, Debug)]
pub(crate) struct Line(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    /// What a place is, in the error.
    name: &'static str,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// The places that nobody uses.
    free: usize,
    /// How many places requests use, and the most that they can have.
    of_requests: usize,
    most_of_requests: usize,
    waiting: [Waiting; Rank::ALL.len()],
}

/// The line of one rank.
#[derive(Debug, Default)]
struct Waiting {
    work: VecDeque<Sender<Place>>,
    /// How many places went to higher ranks since this one had its last turn,
    /// without the time when nobody waited here.
    passed: u32,
}

/// The right to use a connection, or to write. The next work gets it when it is
/// dropped.
#[derive(Debug)]
pub(crate) struct Place {
    line: Line,
    is_of_request: bool,
}

impl Line {
    /// Some of the places are only for the server itself.
    pub fn new(places: u32, of_server: u32, name: &'static str) -> Self {
        Self(Arc::new(Shared {
            name,
            state: Mutex::new(State {
                free: places as usize,
                most_of_requests: (places - of_server) as usize,
                ..State::default()
            }),
        }))
    }

    /// Waits for a place. After the limit, the error is `Error::NoTurn`.
    pub async fn place(&self, rank: Rank, limit: Duration) -> Result<Place, Error> {
        let turn = {
            let mut state = self.lock();
            // Then nobody waits who could have it.
            if state.has_place_for(rank) {
                return Ok(state.take(self, rank));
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
        let mut state = self.lock();
        state.remove_gone();
        Err(Error::NoTurn {
            needed: self.0.name,
            limit,
            waiting: state.waiting.iter().map(|rank| rank.work.len()).sum(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        let state = self.0.state.lock();
        state.unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let next = {
            let mut state = self.line.lock();
            state.free += 1;
            state.of_requests -= usize::from(self.is_of_request);
            let next = state.next();
            next.map(|(rank, work)| (work, state.take(&self.line, rank)))
        };
        if let Some((work, place)) = next {
            // If this work has just gone, the new place is dropped here, and the
            // one after it gets the turn.
            let _ = work.send(place);
        }
    }
}

impl State {
    fn wait(&mut self, rank: Rank) -> Receiver<Place> {
        let (sender, receiver) = channel();
        self.waiting[rank as usize].work.push_back(sender);
        receiver
    }

    fn has_place_for(&self, rank: Rank) -> bool {
        self.free > 0 && (rank == Rank::Server || self.of_requests < self.most_of_requests)
    }

    fn take(&mut self, line: &Line, rank: Rank) -> Place {
        let is_of_request = rank != Rank::Server;
        self.free -= 1;
        self.of_requests += usize::from(is_of_request);
        Place {
            line: line.clone(),
            is_of_request,
        }
    }

    /// The work that gets a free place, if somebody waits who can have it.
    fn next(&mut self) -> Option<(Rank, Sender<Place>)> {
        self.remove_gone();
        // The highest rank, or a lower one that has waited for too long.
        let mut next: Option<(Rank, u32)> = None;
        for rank in Rank::ALL {
            let waiting = &self.waiting[rank as usize];
            let is_due = waiting.passed >= MOST_BEFORE_LOWER;
            let is_next = next.is_none_or(|(_, passed)| is_due && waiting.passed > passed);
            if !waiting.work.is_empty() && self.has_place_for(rank) && is_next {
                next = Some((rank, waiting.passed));
            }
        }
        let (rank, _) = next?;
        for lower in &mut self.waiting[rank as usize + 1..] {
            lower.passed += u32::from(!lower.work.is_empty());
        }
        let waiting = &mut self.waiting[rank as usize];
        waiting.passed = 0;
        Some((rank, waiting.work.pop_front()?))
    }

    /// Removes the work that does not wait any more.
    fn remove_gone(&mut self) {
        for waiting in &mut self.waiting {
            waiting.work.retain(|sender| !sender.is_closed());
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
        Line::new(1, 0, "a test")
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

    /// Otherwise a crowd of requests that go first would shut out all others.
    #[test]
    fn no_rank_shuts_out_a_lower_one() {
        use Rank::{Begun, New, Server, Writer};
        for ranks in [
            &[Server, Writer][..],
            &[Server, New],
            &[Writer, Begun],
            &[Begun, New],
            &[Server, Begun, New],
            &Rank::ALL,
        ] {
            let mut state = State {
                free: 1,
                most_of_requests: 1,
                ..State::default()
            };
            let mut receivers = Vec::new();
            let mut turns = Vec::new();
            for _ in 0..100 {
                // There is always somebody in each rank.
                receivers.extend(ranks.iter().map(|&rank| state.wait(rank)));
                turns.push(state.next().unwrap().0);
            }
            let most = MOST_BEFORE_LOWER as usize + ranks.len() - 2;
            for &rank in ranks {
                let longest = turns.split(|&turn| turn == rank).map(<[_]>::len).max();
                assert!(longest.unwrap() <= most, "{rank:?} in {turns:?}");
            }
            let of_first = turns.iter().filter(|&&turn| turn == ranks[0]).count();
            assert!(of_first >= 50, "{turns:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn requests_leave_a_place_for_the_server() {
        let line = Line::new(4, 1, "a test");
        let of_request = || line.place(Rank::New, LIMIT);
        let _places = [
            of_request().await.unwrap(),
            of_request().await.unwrap(),
            of_request().await.unwrap(),
        ];
        of_request().await.unwrap_err();
        let of_server = line.place(Rank::Server, LIMIT).await.unwrap();
        let (waiting, late) = tokio::join!(of_request(), async {
            yield_now().await;
            // The request that waits does not get this place either.
            drop(of_server);
            line.place(Rank::Server, LIMIT).await
        });
        waiting.unwrap_err();
        late.unwrap();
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
            assert!(matches!(error, Error::NoTurn { .. }), "{error:?}");
            assert_eq!(start.elapsed().as_secs(), expected.as_secs());
        }
    }
}
