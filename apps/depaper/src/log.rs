//! The log on the standard error output.

use std::io::{self, IsTerminal, Write};
use std::sync::OnceLock;

use depaper_config::Hidden;
use tracing::Level;

/// What no message may show. It is known when the settings are loaded.
static HIDDEN: OnceLock<Hidden> = OnceLock::new();

pub fn start(debug: bool) {
    let level = if debug { Level::DEBUG } else { Level::INFO };
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(|| Log)
        .with_ansi(io::stderr().is_terminal())
        .init();
}

/// Hides the content of secret files in every message from now on.
pub fn hide(hidden: Hidden) {
    let _ = HIDDEN.set(hidden);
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
