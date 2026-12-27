//! What a check has found.

use std::fmt;
use std::path::PathBuf;

use depaper_database::{counted, escaped};

pub use super::versions::Part;

/// How many problems go into the log. On a broken disk there can be one for each document, and
/// they would push everything else out of it.
const MOST_IN_LOG: usize = 1000;
/// A photo has no text, and some archives have thousands of them.
const MOST_NOTES_IN_LOG: usize = 100;

/// The worst one is the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Error,
    Warning,
    Information,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Information => "information",
        }
    }
}

/// Something that is wrong with a document or one of its versions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Missing {
        part: Part,
        path: PathBuf,
    },
    /// Depaper has noted before that the right file is not at its place. Another one can be
    /// there.
    Lost {
        part: Part,
        path: PathBuf,
    },
    Unreadable {
        part: Part,
        /// It has the path.
        reason: String,
    },
    Changed {
        part: Part,
        path: PathBuf,
        stored: String,
        found: String,
    },
    ArchiveWithoutChecksum,
    ChecksumWithoutArchive,
    NoText,
}

impl Problem {
    pub fn level(&self) -> Level {
        match self {
            Self::NoText => Level::Information,
            _ => Level::Error,
        }
    }
}

/// A sentence for the log and for a table. Texts of others are in quotes.
impl fmt::Display for Problem {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing { part, path } => {
                write!(
                    out,
                    "{} is missing: {}",
                    part.name(),
                    escaped(path.display())
                )
            }
            Self::Lost { part, path } => write!(
                out,
                "{} is missing, and it was not there before either: {}",
                part.name(),
                escaped(path.display())
            ),
            Self::Unreadable { part, reason } => {
                write!(out, "{} cannot be read: {}", part.name(), escaped(reason))
            }
            Self::Changed {
                part,
                path,
                stored,
                found,
            } => write!(
                out,
                "{} is damaged or was changed: its checksum is {found}, and the database has \
                 {stored}: {}",
                part.name(),
                escaped(path.display())
            ),
            Self::ArchiveWithoutChecksum => {
                out.write_str("the database has an archive file without a checksum")
            }
            Self::ChecksumWithoutArchive => out
                .write_str("the database has the checksum of an archive file, and no archive file"),
            Self::NoText => {
                out.write_str("there is no text, so a search finds only the other fields")
            }
        }
    }
}

/// Something that belongs to no document. Each one is a warning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OtherProblem {
    /// A file that belongs to nothing.
    Stray(PathBuf),
    /// The same in the folder of the bundles of share links. The name of such a file is the public
    /// address of the link, so only its start is here.
    StrayBundle { folder: PathBuf, start: String },
    /// The text has the path.
    ClosedFolder(String),
    /// These can belong to paperless-ngx, and nobody can ask its database.
    NobodyKnows { files: usize, reason: String },
}

impl fmt::Display for OtherProblem {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stray(path) => write!(
                out,
                "this file belongs to nothing: {}",
                escaped(path.display())
            ),
            Self::StrayBundle { folder, start } => write!(
                out,
                "a file in {} belongs to no share link, and its name begins with {}; the whole \
                 name could be the address of a link",
                escaped(folder.display()),
                escaped(start)
            ),
            Self::ClosedFolder(reason) => write!(
                out,
                "Depaper cannot look into a folder, so it does not know the files there: {}",
                escaped(reason)
            ),
            Self::NobodyKnows { files, reason } => write!(
                out,
                "Depaper does not use {}, and cannot ask the database of paperless-ngx for them: \
                 {}",
                counted(files, "file"),
                escaped(reason)
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DamagedDocument {
    pub id: i64,
    pub title: String,
    /// With the number of the version, if it is not the first one.
    pub problems: Vec<(Option<i64>, Problem)>,
}

impl DamagedDocument {
    fn has(&self, level: Level) -> bool {
        self.problems
            .iter()
            .any(|(_, problem)| problem.level() == level)
    }

    fn worst(&self) -> Option<Level> {
        self.problems
            .iter()
            .map(|(_, problem)| problem.level())
            .min()
    }

    /// Each problem with its level and with the version that has it.
    pub fn lines(&self) -> impl Iterator<Item = (Level, String)> {
        self.problems.iter().map(|(version, problem)| {
            let text = match version {
                Some(version) => format!("version {version}: {problem}"),
                None => problem.to_string(),
            };
            (problem.level(), text)
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SanityReport {
    /// All documents that the check has looked at, also those in the trash.
    pub checked: usize,
    /// Those with errors come first.
    pub documents: Vec<DamagedDocument>,
    pub others: Vec<OtherProblem>,
}

/// How many documents have something of a level, and not how many problems there are. A document
/// with an error and an information counts in both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SanityCounts {
    pub checked: usize,
    pub with_errors: usize,
    pub with_warnings: usize,
    pub with_information: usize,
    /// The warnings that are about no document.
    pub global_warnings: usize,
}

impl fmt::Display for SanityCounts {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let with = |count: usize, what: &str| {
            let verb = if count == 1 { "has" } else { "have" };
            format!("{} {verb} {what}", counted(count, "document"))
        };
        write!(
            out,
            "{}, {}, {}, and there {} {}; {} checked",
            with(self.with_errors, "errors"),
            with(self.with_warnings, "warnings"),
            with(self.with_information, "information"),
            if self.global_warnings == 1 {
                "is"
            } else {
                "are"
            },
            counted(self.global_warnings, "global warning"),
            counted(self.checked, "document"),
        )
    }
}

impl SanityReport {
    pub(super) fn sort(&mut self) {
        self.documents
            .retain(|document| !document.problems.is_empty());
        self.documents
            .sort_by_key(|document| (document.worst(), document.id));
        self.others.sort_by_key(ToString::to_string);
    }

    pub fn counts(&self) -> SanityCounts {
        let with = |level| {
            let documents = self.documents.iter();
            documents.filter(|document| document.has(level)).count()
        };
        SanityCounts {
            checked: self.checked,
            with_errors: with(Level::Error),
            with_warnings: with(Level::Warning),
            with_information: with(Level::Information),
            global_warnings: self.others.len(),
        }
    }

    pub fn is_clean(&self) -> bool {
        self.documents.is_empty() && self.others.is_empty()
    }

    /// Writes the problems into the log: a line for each document with its title, and one for each
    /// of its problems. The last line has the numbers.
    pub fn tell_log(&self) {
        let (mut left, mut notes_left, mut all, mut told) = (MOST_IN_LOG, MOST_NOTES_IN_LOG, 0, 0);
        let mut has_place = |level| {
            let left = match level {
                Level::Information => &mut notes_left,
                _ => &mut left,
            };
            let has_place = *left > 0;
            *left = left.saturating_sub(1);
            all += 1;
            told += usize::from(has_place);
            has_place
        };
        for document in &self.documents {
            let lines = document.lines().filter(|(level, _)| has_place(*level));
            let lines: Vec<_> = lines.collect();
            let (id, title) = (document.id, escaped(&document.title));
            match lines.iter().map(|(level, _)| *level).min() {
                None => continue,
                Some(Level::Information) => {
                    tracing::info!(document = id, %title, "the check has a note about a document");
                }
                Some(_) => tracing::warn!(document = id, %title, "the check found a problem"),
            }
            for (level, text) in lines {
                match level {
                    Level::Error => tracing::error!(document = id, "{text}"),
                    Level::Warning => tracing::warn!(document = id, "{text}"),
                    Level::Information => tracing::info!(document = id, "{text}"),
                }
            }
        }
        for other in &self.others {
            if has_place(Level::Warning) {
                tracing::warn!("{other}");
            }
        }
        if told < all {
            tracing::warn!(
                "the log has {told} of {all} problems; `document_sanity_checker` shows all"
            );
        }
        match self.is_clean() {
            true => tracing::info!(
                "the check of the files found no problem in {}",
                counted(self.checked, "document")
            ),
            false => match self.counts() {
                counts
                    if counts.with_errors + counts.with_warnings + counts.global_warnings == 0 =>
                {
                    tracing::info!("the check of the files: {counts}");
                }
                counts => tracing::warn!("the check of the files: {counts}"),
            },
        }
    }
}
