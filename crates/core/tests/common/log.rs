//! What the program tells the user in its log.

use std::cell::RefCell;
use std::io::{self, Write};
use std::sync::Once;

thread_local! {
    static MESSAGES: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The messages for the user that this thread writes. Each test has its own
/// thread.
pub struct Log;

impl Log {
    pub fn start() -> Self {
        // One subscriber for all threads, because a message can stay switched
        // off after another thread wrote it without a subscriber.
        static START: Once = Once::new();
        START.call_once(|| {
            tracing_subscriber::fmt()
                .without_time()
                .with_level(false)
                .with_target(false)
                .with_writer(|| Self)
                .init();
        });
        MESSAGES.take();
        Self
    }

    pub fn lines(&self, text: &str) -> Vec<String> {
        let log = String::from_utf8(MESSAGES.with_borrow(Clone::clone)).unwrap();
        let lines = log.lines().filter(|line| line.contains(text));
        lines.map(str::to_owned).collect()
    }
}

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        MESSAGES.with_borrow_mut(|messages| messages.write(bytes))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
