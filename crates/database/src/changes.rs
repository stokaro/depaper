//! Notes whether some work has begun to change the database.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

tokio::task_local! {
    static HAVE_BEGUN: Arc<AtomicBool>;
}

/// Tells whether the work that it watches has begun to change something.
///
/// Before that, a caller can drop the work at every moment, also while it waits
/// for a connection or a lock. After that, the work has to come to its end:
/// nobody knows the result of a commit that was dropped, and several changes can
/// belong together.
#[derive(Debug, Default)]
pub struct Changes(Arc<AtomicBool>);

impl Changes {
    /// Work that runs in another task does not count.
    pub fn watch<F: Future>(&self, work: F) -> impl Future<Output = F::Output> + use<F> {
        HAVE_BEGUN.scope(Arc::clone(&self.0), work)
    }

    pub fn have_begun(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// The current work changes something from here on. Every statement that
    /// changes the database says this itself. Say it before a change of
    /// something else that nobody would clean up.
    pub fn begin() {
        // Most work is not watched.
        let _ = HAVE_BEGUN.try_with(|have_begun| have_begun.store(true, Ordering::Relaxed));
    }
}
