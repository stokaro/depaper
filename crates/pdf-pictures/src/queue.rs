//! The pictures that wait until they are compressed.
//!
//! `krilla` compresses a picture on another thread of `rayon`, and the picture
//! has all its points in the memory until then. Drawing a slide is faster than
//! compressing it, so more and more of them would wait.

use rayon::{ThreadPoolBuilder, Yield};

/// How many bytes can wait before drawing goes on.
const MOST_BYTES: usize = 64 << 20;

/// How many pictures can wait. This limits the stack.
///
/// `krilla` has two tasks for each picture, and the second one waits for the first. A
/// thread that waits takes other tasks until none is left. These can wait too, so they
/// lie on top of each other on its stack, one for each picture. The thread that draws
/// takes the newest task first, so all that wait can end up on its stack. When
/// [`finish`] returns, its stack is empty again.
///
/// 64 pictures need about 120 KB of the 2 MB that a thread has, also in a debug build.
const MOST_PICTURES: usize = 64;

/// Works only in [`Queue::run`].
pub struct Queue {
    waiting: usize,
    pictures: usize,
    most: usize,
}

impl Queue {
    /// One of them draws, and the other one compresses.
    ///
    /// The second one takes the oldest task first, so a picture is always ready before
    /// the task that waits for it. With a third thread, that would not be so: tasks could
    /// lie on the stack of a thread when [`finish`] returns, and more could follow. Only a
    /// file with many large pictures that are no photos takes longer because of that.
    const THREADS: usize = 2;

    /// Everything that `krilla` does in `work` stays on the threads of this queue.
    pub fn run<T: Send>(work: impl FnOnce(Self) -> T + Send) -> T {
        Self::with_limit(MOST_BYTES, work)
    }

    fn with_limit<T: Send>(most: usize, work: impl FnOnce(Self) -> T + Send) -> T {
        let queue = Self {
            waiting: 0,
            pictures: 0,
            most,
        };
        match ThreadPoolBuilder::new().num_threads(threads()).build() {
            Ok(threads) => threads.install(|| work(queue)),
            // The threads of the process do the work then.
            Err(_) => work(queue),
        }
    }

    /// Call it after `krilla` got a picture with so many bytes.
    pub fn add(&mut self, bytes: usize) {
        self.waiting += bytes;
        self.pictures += 1;
        if self.waiting > self.most || self.pictures == MOST_PICTURES {
            finish();
            self.waiting = 0;
            self.pictures = 0;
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
    // The other thread can still have one that it took. It gets to this call only after
    // that.
    rayon::broadcast(|_| ());
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::hash::{Hash, Hasher};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use krilla::Document;
    use krilla::geom::Size;
    use krilla::image::{BitsPerComponent, CustomImage, Image, ImageColorspace};

    use super::*;

    thread_local! {
        /// The highest place on the stack of this thread that a picture has seen.
        static TOP: Cell<usize> = const { Cell::new(0) };
    }

    /// Says how deep the stack is when `krilla` compresses it.
    #[derive(Clone)]
    struct Tiny {
        points: [u8; 12],
        deepest: Arc<AtomicUsize>,
    }

    impl Hash for Tiny {
        fn hash<H: Hasher>(&self, state: &mut H) {
            self.points.hash(state);
        }
    }

    impl CustomImage for Tiny {
        fn color_channel(&self) -> &[u8] {
            let here = 0_u8;
            let here = std::ptr::from_ref(&here).addr();
            TOP.set(TOP.get().max(here));
            let depth = TOP.get() - here;
            self.deepest.fetch_max(depth, Ordering::Relaxed);
            &self.points
        }

        fn alpha_channel(&self) -> Option<&[u8]> {
            None
        }

        fn bits_per_component(&self) -> BitsPerComponent {
            BitsPerComponent::Eight
        }

        fn size(&self) -> (u32, u32) {
            (2, 2)
        }

        fn icc_profile(&self) -> Option<&[u8]> {
            None
        }

        fn color_space(&self) -> ImageColorspace {
            ImageColorspace::Rgb
        }
    }

    /// Without a limit for their number, this ends with a full stack.
    #[test]
    fn many_small_pictures_do_not_fill_the_stack() {
        let deepest = Arc::new(AtomicUsize::new(0));
        let file = Queue::run(|mut queue| {
            let mut file = Document::new();
            let mut page = file.start_page();
            let mut surface = page.surface();
            for number in 0..40_000_u32 {
                let mut points = [0; 12];
                points[..4].copy_from_slice(&number.to_le_bytes());
                let deepest = deepest.clone();
                let picture = Image::from_custom(Tiny { points, deepest }, false).unwrap();
                queue.add(points.len());
                surface.draw_image(picture, Size::from_wh(1.0, 1.0).unwrap());
            }
            surface.finish();
            page.finish();
            file.finish().unwrap()
        });
        assert!(file.len() > 40_000 * 100);
        let deepest = deepest.load(Ordering::Relaxed);
        assert!(deepest < 200_000, "{deepest} bytes");
    }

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
