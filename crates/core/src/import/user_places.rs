use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::Actor;

/// Some places for each user. A user with many requests waits for their own
/// ones, and not everybody else.
pub(super) struct UserPlaces {
    count: usize,
    users: Mutex<HashMap<i64, Arc<Semaphore>>>,
}

impl UserPlaces {
    pub(super) fn new(count: usize) -> Self {
        Self {
            count,
            users: Mutex::default(),
        }
    }

    /// Waits for a place. The system needs none.
    pub(super) async fn enter(&self, actor: &Actor) -> Option<OwnedSemaphorePermit> {
        let user = actor.user_id()?;
        let places = {
            let mut users = self.users.lock().unwrap_or_else(PoisonError::into_inner);
            let new = || Arc::new(Semaphore::new(self.count));
            Arc::clone(users.entry(user).or_insert_with(new))
        };
        // Nobody closes it.
        places.acquire_owned().await.ok()
    }
}
