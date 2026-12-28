//! The maintenance commands: scripts, cron jobs and notes call them by the
//! names of paperless-ngx.
//!
//! To add a command, write a type with [`Maintenance`], and put it into
//! [`COMMANDS`] in the place of its name. The rest is here: the program finds
//! the command, prints its help, refuses unknown options, reads the settings,
//! gives up root, checks the installation, prepares the database and turns an
//! error into the exit code 1. `image/Dockerfile` has the short names already.
//!
//! What a command must do itself:
//!
//! - It writes its progress with `tracing`, line by line, and accepts
//!   `--no-progress-bar` if the old command did. Without a terminal, no control
//!   character may appear.
//! - It can run while the server runs.
//! - It waits for its work with [`Work::unless_stopped`] where a signal may end
//!   it. Otherwise it goes on to its end.

use std::ffi::OsString;
use std::path::Path;
use std::pin::Pin;

use anyhow::bail;
use clap::{Arg, ArgMatches, Args};
use depaper_config::Settings;
use depaper_core::Archive;

use crate::administrator::{FromSettings, NewPassword, NewSuperuser};
use crate::consumption::Consumer;
use crate::conversion::ConvertUuids;
use crate::export::Exporter;
use crate::history::PruneHistory;
use crate::importer::Importer;
use crate::imports::Engines;
use crate::learning::LearnCommand;
use crate::mail::MailFetcher;
use crate::reader::{Archiver, Thumbnails};
use crate::renamer::RenamerCommand;
use crate::sanity::SanityChecker;
use crate::search::IndexCommand;

/// All commands with an own name. `check`, `migrate` and `old-database` are in
/// `main.rs`, because they do not work with the archive.
const COMMANDS: [Entry; 19] = [
    here::<NewPassword>(),
    here::<NewSuperuser>(),
    here::<FromSettings>(),
    here::<IndexCommand>(),
    here::<RenamerCommand>(),
    here::<ConvertUuids>(),
    here::<Archiver>(),
    here::<Consumer>(),
    here::<LearnCommand>(),
    here::<Exporter>(),
    here::<crate::fuzzy::Fuzzy>(),
    here::<Importer>(),
    missing("document_llmindex", 211),
    missing("document_retagger", 192),
    here::<SanityChecker>(),
    here::<Thumbnails>(),
    missing("invalidate_cachalot", 222),
    here::<MailFetcher>(),
    here::<PruneHistory>(),
];

/// A command with its options. The first line of its documentation is the help.
pub trait Maintenance: Args + 'static {
    const NAME: &'static str;

    /// Options with one dash and more than one letter, each with the long name that `clap`
    /// knows. For `clap`, `-cj` would be the two options `-c` and `-j`.
    const SHORT: &'static [(&'static str, &'static str)] = &[];

    /// A records-only restore expects to find media without records.
    fn restores_data_only(&self) -> bool {
        false
    }

    async fn run(self, work: Work<'_>) -> anyhow::Result<()>;
}

/// Is ready after a signal to stop.
pub type StopSignal = Pin<Box<dyn Future<Output = ()> + Send>>;

/// What a command works with. The checks of the installation have passed, and
/// the database is ready.
pub struct Work<'a> {
    pub settings: &'a Settings,
    pub archive: &'a Archive,
    /// For a command that works with the files. The checks have found them.
    pub engines: Option<Engines>,
    pub stop: StopSignal,
}

impl Work<'_> {
    /// Runs a part of the command that a signal may end. `left` says what the
    /// user finds then.
    pub async fn unless_stopped<T>(
        &mut self,
        part: impl Future<Output = anyhow::Result<T>>,
        left: &str,
    ) -> anyhow::Result<T> {
        tokio::select! {
            result = part => result,
            () = &mut self.stop => bail!("a signal ended the program, and {left}"),
        }
    }
}

struct Entry {
    name: &'static str,
    kind: Kind,
}

enum Kind {
    Here {
        define: fn(clap::Command) -> clap::Command,
        read: fn(&ArgMatches) -> Result<Box<dyn Run>, clap::Error>,
        short: &'static [(&'static str, &'static str)],
    },
    /// The number is the issue that brings the command.
    Missing(u16),
}

const fn here<T: Maintenance>() -> Entry {
    Entry {
        name: T::NAME,
        kind: Kind::Here {
            define: |command| T::augment_args(command),
            read: |matches| Ok(Box::new(T::from_arg_matches(matches)?)),
            short: T::SHORT,
        },
    }
}

const fn missing(name: &'static str, issue: u16) -> Entry {
    Entry {
        name,
        kind: Kind::Missing(issue),
    }
}

/// `Maintenance` for a list of different commands.
pub trait Run {
    fn restores_data_only(&self) -> bool;

    fn run<'a>(
        self: Box<Self>,
        work: Work<'a>,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<()>> + 'a>>;
}

impl<T: Maintenance> Run for T {
    fn restores_data_only(&self) -> bool {
        Maintenance::restores_data_only(self)
    }

    fn run<'a>(
        self: Box<Self>,
        work: Work<'a>,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<()>> + 'a>> {
        Box::pin(Maintenance::run(*self, work))
    }
}

/// What the user has chosen.
pub enum Chosen {
    Here(Box<dyn Run>),
    /// What the user of a command has to know that Depaper does not have yet.
    Missing(String),
}

/// The arguments with `depaper` in the front, however somebody has called the
/// program. In the image, the names of the commands are links to it, and so is
/// `python3`: scripts for an installation without a container call
/// `python3 manage.py <command>`.
pub fn words(all: impl IntoIterator<Item = OsString>) -> Result<Vec<OsString>, &'static str> {
    let mut all = all.into_iter();
    let program = all.next().unwrap_or_default();
    let name = Path::new(&program).file_name();
    let name = name.and_then(|name| name.to_str()).unwrap_or_default();
    let mut words = vec!["depaper".into()];
    if name == "python3" {
        let is_ours = all
            .next()
            .is_some_and(|file| Path::new(&file).ends_with("manage.py"));
        if !is_ours {
            return Err(
                "this image has no Python, so nothing was done; the name python3 works only for \
                 the commands of Depaper, as in \"python3 manage.py document_index reindex\"",
            );
        }
    } else if COMMANDS.iter().any(|entry| entry.name == name) {
        words.push(name.into());
    }
    words.extend(all);
    use_long_names(&mut words);
    Ok(words)
}

/// See [`Maintenance::SHORT`].
fn use_long_names(words: &mut [OsString]) {
    let Some(entry) = COMMANDS
        .iter()
        .find(|entry| words.get(1).is_some_and(|name| name == entry.name))
    else {
        return;
    };
    let Kind::Here { short, .. } = entry.kind else {
        return;
    };
    // What follows two dashes is no option.
    for word in words.iter_mut().skip(2).take_while(|word| *word != "--") {
        if let Some((_, long)) = short.iter().find(|(short, _)| word == short) {
            *word = long.into();
        }
    }
}

/// Adds the commands to those that `main.rs` defines.
pub fn define(program: clap::Command) -> clap::Command {
    program.subcommands(COMMANDS.iter().map(Entry::define))
}

/// Finds the command that `define` has added under this name.
pub fn find(name: &str, matches: &ArgMatches) -> Option<Result<Chosen, clap::Error>> {
    let entry = COMMANDS.iter().find(|entry| entry.name == name)?;
    Some(match entry.kind {
        Kind::Here { read, .. } => read(matches).map(Chosen::Here),
        Kind::Missing(issue) => Ok(Chosen::Missing(format!(
            "Depaper has no command {name} yet, and nothing was done; {}",
            about_issue(issue)
        ))),
    })
}

fn about_issue(number: u16) -> String {
    format!("https://github.com/stokaro/depaper/issues/{number} is about it")
}

impl Entry {
    fn define(&self) -> clap::Command {
        let command = clap::Command::new(self.name);
        match self.kind {
            Kind::Here { define, .. } => define(command),
            // The options are not known, so the message about the command comes
            // before one about them.
            Kind::Missing(issue) => command
                .about(format!(
                    "Depaper does not have this command yet; {}",
                    about_issue(issue)
                ))
                .hide(true)
                .arg(
                    Arg::new("options")
                        .num_args(0..)
                        .trailing_var_arg(true)
                        .allow_hyphen_values(true)
                        .hide(true),
                ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_has_several_names() {
        let words = |text: &str| {
            let words = words(text.split(' ').map(OsString::from));
            words.map(|words| words.join(" ".as_ref()).into_string().unwrap())
        };
        for (called, expected) in [
            ("/usr/local/bin/depaper serve", "depaper serve"),
            (
                "document_index reindex --if-needed",
                "depaper document_index reindex --if-needed",
            ),
            (
                "python3 manage.py document_index reindex",
                "depaper document_index reindex",
            ),
            ("/usr/bin/python3 /a/manage.py check", "depaper check"),
            ("target/debug/depaper-new check", "depaper check"),
            (
                "document_exporter -c -cj -zn -- -na",
                "depaper document_exporter -c --compare-json --zip-name -- -na",
            ),
            ("depaper document_index -cj", "depaper document_index -cj"),
        ] {
            assert_eq!(words(called).unwrap(), expected);
        }
        for other in ["python3", "python3 -c pass", "python3 my-manage.py"] {
            assert!(words(other).unwrap_err().contains("no Python"), "{other}");
        }
    }
}
