use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Cancels a call from another thread. All clones belong together.
#[derive(Clone, Debug, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ends the calls that got a clone of this value, with their processes.
    pub fn stop(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}
