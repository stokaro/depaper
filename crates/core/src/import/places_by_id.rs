use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::Actor;

/// Some places for each user or each document. A user with many requests waits
/// for their own ones, and not everybody else.
#[derive(Debug)]
pub struct PlacesById {
    count: usize,
    places: Mutex<HashMap<i64, Arc<Semaphore>>>,
}

impl PlacesById {
    pub fn new(count: usize) -> Self {
        Self {
            count,
            places: Mutex::default(),
        }
    }

    /// Waits for a place of this user. The system needs none.
    pub async fn enter_as(&self, actor: &Actor) -> Option<OwnedSemaphorePermit> {
        self.enter(actor.user_id()?).await
    }

    pub async fn enter(&self, id: i64) -> Option<OwnedSemaphorePermit> {
        // Nobody closes it.
        self.of(id).acquire_owned().await.ok()
    }

    /// Nothing if there is no place now.
    pub fn try_enter(&self, id: i64) -> Option<OwnedSemaphorePermit> {
        self.of(id).try_acquire_owned().ok()
    }

    fn of(&self, id: i64) -> Arc<Semaphore> {
        let mut places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
        // Who has a place or waits for one has a reference too.
        places.retain(|_, place| Arc::strong_count(place) > 1);
        let new = || Arc::new(Semaphore::new(self.count));
        Arc::clone(places.entry(id).or_insert_with(new))
    }
}
