//! What the program tells the user in its log.

use std::cell::RefCell;
use std::io::{self, Write};
use std::sync::Once;

use depaper_test_records::{Place, keep};
use tracing::{Level, Metadata};
use tracing_subscriber::filter::{LevelFilter, filter_fn};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{Layer, fmt};

thread_local! {
    static MESSAGES: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The messages for the user that this thread writes. Each test has its own
/// thread.
pub struct Log;

impl Log {
    #[allow(dead_code, reason = "not every test file needs it")]
    pub fn start() -> Self {
        Self::start_with(LevelFilter::INFO)
    }

    /// All tests of a program need the same level.
    pub fn start_with(level: LevelFilter) -> Self {
        Self::subscribe(level);
        MESSAGES.take();
        Self
    }

    /// Keeps the messages of the servers in this program if somebody searches them later,
    /// also when no test reads them.
    #[allow(dead_code, reason = "not every test file needs it")]
    pub fn record() {
        if depaper_test_records::is_on() {
            Self::subscribe(LevelFilter::INFO);
        }
    }

    fn subscribe(level: LevelFilter) {
        // One subscriber for all threads, because a message can stay switched
        // off after another thread wrote it without a subscriber.
        static START: Once = Once::new();
        START.call_once(|| {
            let for_tests = fmt::layer()
                .with_ansi(false)
                .without_time()
                .with_level(false)
                .with_target(false)
                .with_writer(|| Self)
                .with_filter(level);
            let kept = depaper_test_records::is_on().then(|| {
                let kept = fmt::layer().with_ansi(false).without_time();
                kept.with_writer(|| Kept)
                    .with_filter(filter_fn(is_in_log_files))
            });
            tracing_subscriber::registry()
                .with(for_tests)
                .with(kept)
                .init();
            // Another test can reach a message for the first time while the
            // subscriber starts. This call asks for all messages again.
            tracing::callsite::rebuild_interest_cache();
        });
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

/// The log files of a real server get these messages, see `depaper_log::is_wanted`.
fn is_in_log_files(metadata: &Metadata<'_>) -> bool {
    let module = metadata.module_path().unwrap_or_default();
    let most = match module.starts_with("depaper") {
        true => Level::DEBUG,
        false => Level::WARN,
    };
    *metadata.level() <= most
}

struct Kept;

impl Write for Kept {
    fn write(&mut self, message: &[u8]) -> io::Result<usize> {
        keep(Place::Messages, message);
        Ok(message.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
