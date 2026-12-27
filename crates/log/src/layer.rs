//! Takes the messages of the program for the log files.

use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jiff::ZonedDateTime;
use tracing::span::{Attributes, Id};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;

use crate::Log;
use crate::files::{Change, Limits, Writer};
use crate::line::{self, TaskId, Words, is_task, is_wanted};

/// The start says only a few things before the files are open. More than this is a mistake,
/// and it must not fill the memory.
const MOST_EARLY: usize = 1000;

/// The log files of this process. A clone is the same.
#[derive(Clone)]
pub struct LogFiles(Arc<Shared>);

struct Shared {
    state: Mutex<State>,
    /// The time in the zone of the installation.
    now: fn() -> ZonedDateTime,
    /// Takes out what no message may show.
    hide: fn(&str) -> String,
}

enum State {
    /// Nobody has said yet where the files are. These lines wait for it.
    Early(Vec<(Log, String)>),
    Open(Box<Writer>),
    Off,
}

impl LogFiles {
    pub fn new(now: fn() -> ZonedDateTime, hide: fn(&str) -> String) -> Self {
        Self(Arc::new(Shared {
            state: Mutex::new(State::Early(Vec::new())),
            now,
            hide,
        }))
    }

    /// Writes from now on, and what the program has said already. After a failure, there are
    /// no log files.
    pub fn open(&self, folder: &Path, limits: Limits) -> io::Result<()> {
        let writer = Writer::open(folder, limits);
        let mut state = self.0.state();
        let old = std::mem::replace(&mut *state, State::Off);
        let mut writer = Box::new(writer?);
        if let State::Early(lines) = old {
            for (log, line) in lines {
                self.0.write(&mut writer, log, &line);
            }
        }
        *state = State::Open(writer);
        Ok(())
    }

    /// Forgets the lines that wait. This process writes no log files.
    pub fn close(&self) {
        *self.0.state() = State::Off;
    }

    /// The part that listens to the program.
    pub fn layer<S>(&self) -> impl Layer<S> + use<S>
    where
        S: Subscriber + for<'span> LookupSpan<'span>,
    {
        Listener(self.0.clone()).with_filter(filter_fn(is_wanted))
    }
}

impl Shared {
    /// A panic of another thread is no reason to say nothing more.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self, writer: &mut Writer, log: Log, line: &str) {
        let note = |missing| {
            let time = (self.now)().strftime("%Y-%m-%d %H:%M:%S,%3f").to_string();
            let what = match missing {
                1 => "1 message is".to_owned(),
                _ => format!("{missing} messages are"),
            };
            format!(
                "[{time}] [WARNING] [paperless.log] {what} missing here, because the file could \
                 not be written\n"
            )
        };
        // A message about the log cannot go through the log. It is not important enough to
        // stop anything if the console is full too.
        let _ = match writer.write(log, line, note) {
            Change::Nothing => Ok(()),
            Change::Broken(reason) => writeln!(
                io::stderr(),
                "error: the log file has a problem, and Depaper goes on without it: {reason}"
            ),
            Change::Works(missing) => writeln!(
                io::stderr(),
                "the log file {}.log works again, and {missing} messages are missing in it",
                log.name()
            ),
        };
    }
}

struct Listener(Arc<Shared>);

/// The short ID of the task in the memory of its span.
struct Task(String);

impl<S> Layer<S> for Listener
where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        if !is_task(attributes.metadata()) {
            return;
        }
        let mut found = TaskId::default();
        attributes.record(&mut found);
        if let (Some(span), TaskId(Some(id))) = (context.span(id), found) {
            span.extensions_mut().replace(Task(id));
        }
    }

    fn on_event(&self, event: &Event<'_>, context: Context<'_, S>) {
        let shared = &self.0;
        if matches!(*shared.state(), State::Off) {
            return;
        }
        let mut spans = context.event_scope(event).into_iter().flatten();
        let task = spans.find_map(|span| {
            let extensions = span.extensions();
            extensions.get::<Task>().map(|Task(id)| id.clone())
        });
        let mut words = Words::default();
        event.record(&mut words);
        let words = (shared.hide)(&words.joined());
        let words = line::text(&words, line::is_sign_in(event.metadata()));
        let (log, prefix) = line::prefix(&(shared.now)(), event.metadata(), task.as_deref());
        let line = prefix + &words;
        match &mut *shared.state() {
            State::Early(lines) if lines.len() < MOST_EARLY => lines.push((log, line)),
            State::Open(writer) => shared.write(writer, log, &line),
            State::Early(_) | State::Off => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use jiff::civil::date;
    use jiff::tz::TimeZone;
    use tracing_subscriber::layer::SubscriberExt;

    use super::*;

    const LIMITS: Limits = Limits {
        size: 0,
        older_files: 0,
    };

    fn files() -> LogFiles {
        let now = || {
            let time = date(2026, 12, 22).at(17, 50, 12, 201_900_000);
            time.to_zoned_datetime(TimeZone::UTC).unwrap()
        };
        LogFiles::new(now, |text| text.replace("s3cret", "[hidden]"))
    }

    /// The content of the three files after the work.
    fn logged(work: impl FnOnce()) -> [String; 3] {
        let folder = tempfile::tempdir().unwrap();
        let files = files();
        let subscriber = tracing_subscriber::registry().with(files.layer());
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!("before the files are open");
            files.open(folder.path(), LIMITS).unwrap();
            work();
        });
        Log::ALL.map(|log| fs::read_to_string(log.path(folder.path())).unwrap_or_default())
    }

    #[test]
    fn a_line_has_the_form_that_other_programs_know() {
        let [application, mail, tasks] = logged(|| {
            tracing::warn!(document = 5, file = "a b", "the s3cret text of {}", 7);
            tracing::info!(target: "paperless.auth", "Login failed from `::1`");
            tracing::info!("Login failed from `::2`");
            let task = tracing::info_span!("task", id = "1f0c2d3e-0000");
            task.in_scope(|| {
                tracing::error!(target: "paperless.consumer", "inside");
                let inner = tracing::info_span!("another");
                inner.in_scope(|| tracing::debug!(target: "paperless.tasks", "deeper"));
            });
            tracing::info!(target: "paperless.mail", "outside again");
        });
        let time = "[2026-12-22 17:50:12,201]";
        let expected = [
            "[INFO] [paperless.log] before the files are open",
            "[WARNING] [paperless.log] the [hidden] text of 7 document=5 file=\"a b\"",
            "[INFO] [paperless.auth] Login failed from `::1`",
            "[INFO] [paperless.log] Login failed from '::2'",
            "[ERROR] [paperless.consumer] [1f0c2d3e] inside",
        ];
        let expected = expected.map(|line| format!("{time} {line}\n")).concat();
        assert_eq!(application, expected);
        assert_eq!(
            mail,
            format!("{time} [INFO] [paperless.mail] outside again\n")
        );
        let deeper = "[DEBUG] [paperless.tasks] [1f0c2d3e] deeper";
        assert_eq!(tasks, format!("{time} {deeper}\n"));
    }

    /// The macros take the module from the place in the code, so this has its own events.
    #[test]
    fn a_library_is_quiet_by_itself() {
        use tracing::Level;
        use tracing::callsite::{Callsite, Identifier};
        use tracing::field::FieldSet;
        use tracing::metadata::{Kind, Metadata};
        use tracing::subscriber::Interest;

        struct Place;
        impl Callsite for Place {
            fn set_interest(&self, _: Interest) {}
            fn metadata(&self) -> &Metadata<'_> {
                unimplemented!()
            }
        }
        static PLACE: Place = Place;
        let wanted = |module, target, level| {
            let fields = FieldSet::new(&[], Identifier(&PLACE));
            let kind = Kind::EVENT;
            is_wanted(&Metadata::new(
                "event", target, level, None, None, module, fields, kind,
            ))
        };
        let from = |module, level| wanted(Some(module), "x", level);
        assert!(from("depaper_core::import", Level::DEBUG));
        assert!(from("depaper", Level::DEBUG));
        assert!(!from("depaper", Level::TRACE));
        assert!(from("sqlx::query", Level::WARN));
        assert!(!from("sqlx::query", Level::INFO));
        assert!(!from("depaperish", Level::INFO));
        // The repository has a copy of this one. It writes the statements.
        assert!(!from("sqlx_core::logger", Level::DEBUG));
        // A library can give a message any other name, but not another crate.
        assert!(!wanted(Some("other"), "depaper_core", Level::INFO));
        assert!(!wanted(None, "depaper_core", Level::INFO));
    }

    #[test]
    fn without_a_folder_there_are_no_files() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("file"), "").unwrap();
        let files = files();
        let subscriber = tracing_subscriber::registry().with(files.layer());
        tracing::subscriber::with_default(subscriber, || {
            files.open(&folder.path().join("file"), LIMITS).unwrap_err();
            tracing::info!("nobody reads this");
        });
        assert!(matches!(*files.0.state(), State::Off));
    }
}
