use std::time::Duration;

use depaper_database::{Database, Error, Presence};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, sleep_until};
use uuid::Uuid;

use crate::error::chain;

/// How often a process says that it is there.
const KEEP: Duration = Duration::from_secs(2);

/// Holds the lock of this process, and knows since when it could be lost.
pub(crate) struct Keeper {
    pub process: Uuid,
    held_at: watch::Receiver<Instant>,
    work: JoinHandle<()>,
}

impl Keeper {
    pub async fn start(database: &Database) -> Result<Self, Error> {
        let start = Instant::now();
        let mut presence = Presence::announce(database).await?;
        let process = presence.id();
        let (held, held_at) = watch::channel(start);
        // Nothing in this task waits for other work of the database.
        let work = tokio::spawn(async move {
            let mut is_failing = false;
            loop {
                sleep(KEEP).await;
                let start = Instant::now();
                match presence.keep().await {
                    Ok(()) => {
                        held.send_replace(start);
                        is_failing = false;
                    }
                    Err(error) => {
                        if !std::mem::replace(&mut is_failing, true) {
                            tracing::warn!(
                                "the connection that shows other servers this one is lost: {}",
                                chain(&error)
                            );
                        }
                    }
                }
            }
        });
        Ok(Self {
            process,
            held_at,
            work,
        })
    }

    pub fn watch(&self) -> Held {
        Held(self.held_at.clone())
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.work.abort();
    }
}

/// The last time when the lock was there for sure.
#[derive(Clone)]
pub(crate) struct Held(watch::Receiver<Instant>);

impl Held {
    pub fn is_lost(&self, limit: Duration) -> bool {
        self.0.borrow().elapsed() >= limit
    }

    /// Is ready when nobody knows for this time whether the lock is there.
    pub async fn lost(mut self, limit: Duration) {
        loop {
            let end = *self.0.borrow_and_update() + limit;
            tokio::select! {
                () = sleep_until(end) => return,
                Ok(()) = self.0.changed() => {}
            }
        }
    }
}
