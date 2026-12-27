//! The log on the standard error output, and the log files.

use std::fmt;
use std::io::{self, IsTerminal, Write};
use std::sync::{LazyLock, OnceLock};

use depaper_config::{Hidden, LogSettings, TimeZone};
use depaper_log::{Limits, LogFiles};
use jiff::Timestamp;
use tracing::{Level, Metadata};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// What no message may show. It is known when the settings are loaded.
static HIDDEN: OnceLock<Hidden> = OnceLock::new();

/// The zone of the installation. It is known when the settings are loaded.
static ZONE: OnceLock<TimeZone> = OnceLock::new();

static FILES: LazyLock<LogFiles> = LazyLock::new(|| {
    let now = || Timestamp::now().to_zoned_datetime(zone());
    LogFiles::new(now, hidden)
});

/// The log files get their place later, from [`open_files`]. Without it, call
/// [`without_files`].
pub fn start(debug: bool) {
    let most = if debug { Level::DEBUG } else { Level::INFO };
    let is_shown = move |metadata: &Metadata<'_>| {
        metadata.is_event() && *metadata.level() <= most && depaper_log::is_wanted(metadata)
    };
    let console = tracing_subscriber::fmt::layer()
        .with_timer(Clock)
        .with_writer(|| Log)
        .with_ansi(io::stderr().is_terminal())
        .with_filter(filter_fn(is_shown));
    let log = tracing_subscriber::registry().with(console);
    log.with(FILES.layer()).init();
}

/// Writes the log files from now on, with everything that the log has already. Without
/// them, the program works as well.
pub fn open_files(settings: &LogSettings) {
    let limits = Limits {
        size: settings.size,
        older_files: settings.older_files,
    };
    let folder = &settings.folder;
    if let Err(error) = FILES.open(folder, limits) {
        tracing::warn!("{}", no_files(folder, &error));
    }
}

/// What is wrong with the folder for the log files. This stops nothing.
pub fn no_files(folder: &std::path::Path, error: &io::Error) -> String {
    format!(
        "Depaper cannot write log files in the folder {folder:?}: {error}; the log is only on the \
         standard error output, and the web interface does not show it; give the folder and the \
         files in it to the user of Depaper, or correct PAPERLESS_LOGGING_DIR"
    )
}

/// This program writes no log files.
pub fn without_files() {
    FILES.close();
}

/// Hides the content of secret files in every message from now on.
pub fn hide(hidden: Hidden) {
    let _ = HIDDEN.set(hidden);
}

/// Writes the time of every message from now on in this zone.
pub fn use_zone(zone: TimeZone) {
    let _ = ZONE.set(zone);
}

fn zone() -> TimeZone {
    ZONE.get().cloned().unwrap_or(TimeZone::UTC)
}

fn hidden(text: &str) -> String {
    match HIDDEN.get() {
        Some(hidden) => hidden.hide(text).into_owned(),
        None => text.to_owned(),
    }
}

struct Clock;

impl FormatTime for Clock {
    fn format_time(&self, line: &mut Writer<'_>) -> fmt::Result {
        let now = Timestamp::now();
        let offset = zone().to_offset(now);
        // The API writes `Z` for UTC too.
        match offset.is_zero() {
            true => write!(line, "{now:.6}"),
            false => write!(line, "{:.6}", now.display_with_offset(offset)),
        }
    }
}

struct Log;

impl Write for Log {
    /// `tracing_subscriber` writes each message with one call. If the output is on a full
    /// disk, the message is lost and the program goes on.
    fn write(&mut self, message: &[u8]) -> io::Result<usize> {
        let text = hidden(&String::from_utf8_lossy(message));
        let _ = io::stderr().write_all(text.as_bytes());
        Ok(message.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = io::stderr().flush();
        Ok(())
    }
}
