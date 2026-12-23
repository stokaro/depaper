//! Who may ask the search index at the same time.
//!
//! A search needs one core, and a hard one needs it for seconds. So a user can
//! have only a part of the turns, and the others get theirs at once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::timeout;

use crate::Error;

/// A page can start many searches at once, and waiting costs nothing. After this
/// time the client has probably given up.
const LONGEST: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub(super) struct Turns {
    all: Arc<Semaphore>,
    most_for_one: usize,
    /// Only the users who have or wait for a turn.
    users: Mutex<HashMap<Option<i64>, Weak<Semaphore>>>,
}

/// The right to use one core. It belongs to the work and not to the request,
/// because the work goes on when a client closes its connection.
#[derive(Debug)]
pub(super) struct Turn {
    _own: OwnedSemaphorePermit,
    _shared: OwnedSemaphorePermit,
}

impl Turns {
    pub fn new(cores: usize) -> Self {
        // With one turn, a single hard search would stop everybody.
        let turns = cores.max(2);
        Self {
            all: Arc::new(Semaphore::new(turns)),
            most_for_one: turns / 2,
            users: Mutex::default(),
        }
    }

    pub async fn take(&self, user: Option<i64>) -> Result<Turn, Error> {
        // Whoever waits for an own turn does not stand in the line of all.
        let own = self.of(user).acquire_owned();
        let turn = async {
            let own = own.await.ok()?;
            let shared = Arc::clone(&self.all).acquire_owned().await.ok()?;
            Some(Turn {
                _own: own,
                _shared: shared,
            })
        };
        timeout(LONGEST, turn)
            .await
            .ok()
            .flatten()
            .ok_or(Error::Crowded)
    }

    fn of(&self, user: Option<i64>) -> Arc<Semaphore> {
        let users = self.users.lock();
        let mut users = users.unwrap_or_else(PoisonError::into_inner);
        users.retain(|_, turns| turns.strong_count() > 0);
        if let Some(turns) = users.get(&user).and_then(Weak::upgrade) {
            return turns;
        }
        let turns = Arc::new(Semaphore::new(self.most_for_one));
        users.insert(user, Arc::downgrade(&turns));
        turns
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn one_user_leaves_turns_for_the_others() {
        let turns = Turns::new(4);
        let first = turns.take(Some(1)).await.unwrap();
        let _second = turns.take(Some(1)).await.unwrap();
        // The paused clock goes on only if nothing else can happen.
        assert!(matches!(turns.take(Some(1)).await, Err(Error::Crowded)));
        let _other = turns.take(Some(2)).await.unwrap();
        drop(first);
        turns.take(Some(1)).await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn a_server_with_one_core_has_a_turn_for_a_second_user() {
        let turns = Turns::new(1);
        let _hard = turns.take(Some(1)).await.unwrap();
        let other = turns.take(None).await.unwrap();
        assert!(matches!(turns.take(Some(3)).await, Err(Error::Crowded)));
        drop(other);
        turns.take(Some(3)).await.unwrap();
    }

    #[tokio::test]
    async fn users_without_a_turn_take_no_memory() {
        let turns = Turns::new(4);
        for user in 0..100 {
            turns.take(Some(user)).await.unwrap();
        }
        assert_eq!(turns.users.lock().unwrap().len(), 1);
    }
}
