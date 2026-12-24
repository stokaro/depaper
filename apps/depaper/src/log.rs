//! The log on the standard error output.

use std::fmt;
use std::io::{self, IsTerminal, Write};
use std::sync::OnceLock;

use depaper_config::{Hidden, TimeZone};
use jiff::Timestamp;
use tracing::Level;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;

/// What no message may show. It is known when the settings are loaded.
static HIDDEN: OnceLock<Hidden> = OnceLock::new();

/// The zone of the installation. It is known when the settings are loaded.
static ZONE: OnceLock<TimeZone> = OnceLock::new();

pub fn start(debug: bool) {
    let level = if debug { Level::DEBUG } else { Level::INFO };
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_timer(Clock)
        .with_writer(|| Log)
        .with_ansi(io::stderr().is_terminal())
        .init();
}

/// Hides the content of secret files in every message from now on.
pub fn hide(hidden: Hidden) {
    let _ = HIDDEN.set(hidden);
}

/// Writes the time of every message from now on in this zone.
pub fn use_zone(zone: TimeZone) {
    let _ = ZONE.set(zone);
}

struct Clock;

impl FormatTime for Clock {
    fn format_time(&self, line: &mut Writer<'_>) -> fmt::Result {
        let now = Timestamp::now();
        let zone = ZONE.get().cloned().unwrap_or(TimeZone::UTC);
        let offset = zone.to_offset(now);
        // The API writes `Z` for UTC too.
        match offset.is_zero() {
            true => write!(line, "{now:.6}"),
            false => write!(line, "{:.6}", now.display_with_offset(offset)),
        }
    }
}

struct Log;

impl Write for Log {
    /// `tracing_subscriber` writes each message with one call.
    fn write(&mut self, message: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(message);
        let text = HIDDEN.get().map_or(text.clone(), |hidden| {
            hidden.hide(&text).into_owned().into()
        });
        io::stderr().write_all(text.as_bytes())?;
        Ok(message.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        io::stderr().flush()
    }
}
