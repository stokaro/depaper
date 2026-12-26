//! The pictures that wait until they are compressed.
//!
//! `krilla` compresses a picture on another thread of `rayon`, and the picture
//! has all its points in the memory until then. Drawing a slide is faster than
//! compressing it, so more and more of them would wait.

use rayon::{ThreadPoolBuilder, Yield};

/// How many bytes can wait before drawing goes on.
const MOST_BYTES: usize = 64 << 20;

/// Works only in [`Queue::run`].
pub struct Queue {
    waiting: usize,
    most: usize,
}

impl Queue {
    /// Two of them draw as fast as eight, because a single picture is compressed on
    /// one thread, and each thread can hold another picture.
    pub const THREADS: usize = 4;

    /// Everything that `krilla` does in `work` stays on the threads of this queue.
    pub fn run<T: Send>(work: impl FnOnce(Self) -> T + Send) -> T {
        Self::with_limit(MOST_BYTES, work)
    }

    fn with_limit<T: Send>(most: usize, work: impl FnOnce(Self) -> T + Send) -> T {
        let queue = Self { waiting: 0, most };
        match ThreadPoolBuilder::new().num_threads(threads()).build() {
            Ok(threads) => threads.install(|| work(queue)),
            // The threads of the process do the work then.
            Err(_) => work(queue),
        }
    }

    /// Call it after `krilla` got a picture with so many bytes.
    pub fn add(&mut self, bytes: usize) {
        self.waiting += bytes;
        if self.waiting > self.most {
            finish();
            self.waiting = 0;
        }
    }

    /// The most bytes that can wait at this moment. Some of them can be done already.
    pub fn waiting(&self) -> usize {
        self.waiting
    }
}

fn threads() -> usize {
    let there = std::thread::available_parallelism().map_or(1, usize::from);
    there.min(Queue::THREADS)
}

/// Returns when nothing waits and nothing runs any more.
fn finish() {
    while rayon::yield_now() == Some(Yield::Executed) {}
    // Each other thread can still have one that it took. It gets to this call
    // only after that.
    rayon::broadcast(|_| ());
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    #[test]
    fn only_a_few_pictures_wait() {
        let waiting = Arc::new(AtomicUsize::new(0));
        let most = Queue::with_limit(1000, |mut queue| {
            let mut most = 0;
            for _ in 0..200 {
                waiting.fetch_add(1, Ordering::SeqCst);
                let done = waiting.clone();
                rayon::spawn(move || {
                    std::thread::sleep(Duration::from_millis(2));
                    done.fetch_sub(1, Ordering::SeqCst);
                });
                queue.add(100);
                most = most.max(waiting.load(Ordering::SeqCst));
            }
            most
        });
        assert!(most <= 10, "{most} pictures waited");
    }
}
