//! Notes how far a request is with its work in the database.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

tokio::task_local! {
    static NOTES: Arc<Notes>;
}

#[derive(Debug, Default)]
struct Notes {
    have_changes_begun: AtomicBool,
    /// Not a change that its transaction can still undo.
    is_a_change_final: AtomicBool,
    has_had_connection: AtomicBool,
}

/// Tells whether the work that it watches has begun to change something.
///
/// Before that, a caller can drop the work at every moment, also while it waits
/// for a connection or a lock. After that, the work has to come to its end:
/// nobody knows the result of a commit that was dropped, and several changes can
/// belong together.
#[derive(Debug, Default)]
pub struct Changes(Arc<Notes>);

impl Changes {
    /// Work that runs in another task does not count.
    pub fn watch<F: Future>(&self, work: F) -> impl Future<Output = F::Output> + use<F> {
        NOTES.scope(Arc::clone(&self.0), work)
    }

    pub fn have_begun(&self) -> bool {
        self.0.have_changes_begun.load(Ordering::Relaxed)
    }

    /// The current work changes something from here on. Every statement that
    /// changes the database says this itself. Say it before a change of
    /// something else that nobody would clean up.
    pub fn begin() {
        Self::start();
        Self::finish();
    }

    /// A change that a transaction can still undo.
    pub(crate) fn start() {
        // Most work is not watched.
        let _ = NOTES.try_with(|notes| notes.have_changes_begun.store(true, Ordering::Relaxed));
    }

    pub(crate) fn finish() {
        // A transaction that only reads has a commit too.
        let _ = NOTES.try_with(|notes| {
            let have_begun = notes.have_changes_begun.load(Ordering::Relaxed);
            notes
                .is_a_change_final
                .fetch_or(have_begun, Ordering::Relaxed);
        });
    }

    /// Whether the current work can have changed something for good. Then an
    /// error does not mean that nothing has changed.
    pub fn are_final() -> bool {
        let are_final = NOTES.try_with(|notes| notes.is_a_change_final.load(Ordering::Relaxed));
        are_final.unwrap_or(false)
    }
}

/// Who gets the next free connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Rank {
    /// Work that nobody watches: imports, regular jobs and the health check.
    /// There is only a little of it at the same time. When a request starts work
    /// that goes on without it, watch that work too, so that a visitor cannot
    /// fill this rank.
    Server,
    /// A change that has its turn to write. All other changes wait for these
    /// few.
    Writer,
    /// A request that has had a connection before. When these go first, only a
    /// few requests are on their way, and the others wait before they begin.
    Begun,
    New,
}

impl Rank {
    pub const ALL: [Self; 4] = [Self::Server, Self::Writer, Self::Begun, Self::New];

    /// The rank of the current work for its next connection.
    pub fn of_this_work() -> Self {
        let has_begun = NOTES.try_with(|notes| notes.has_had_connection.load(Ordering::Relaxed));
        match has_begun {
            Err(_) => Self::Server,
            Ok(true) => Self::Begun,
            Ok(false) => Self::New,
        }
    }

    /// From now on, the current work belongs to those that have begun.
    pub fn rise() {
        let _ = NOTES.try_with(|notes| notes.has_had_connection.store(true, Ordering::Relaxed));
    }
}

/// The current request does not wait behind the new ones. This is for the few
/// that must work while a server has too much to do: they send a password or a
/// code. Everybody can send requests to such an address, so call it as late as
/// possible, after the limit for the attempts.
pub fn go_first() {
    Rank::rise();
}
