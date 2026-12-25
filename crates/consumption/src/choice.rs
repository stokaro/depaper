//! Which files of the folder are documents, by their names.

use std::ffi::OsStr;

use depaper_storage::is_removal_name;
use fancy_regex::Regex;

/// Files that systems and programs put into every folder.
const FILES: [&str; 4] = [".DS_Store", ".DS_STORE", "desktop.ini", "Thumbs.db"];

/// macOS writes such a file beside each document on a network share.
const COMPANION: &str = "._";

/// Folders of sync tools, storage servers and systems.
const FOLDERS: [&str; 7] = [
    ".stfolder",
    ".stversions",
    ".localized",
    "@eaDir",
    ".Spotlight-V100",
    ".Trashes",
    "__MACOSX",
];

#[derive(Clone, Debug)]
pub struct Choice {
    endings: Vec<&'static str>,
    patterns: Vec<Regex>,
    folders: Vec<String>,
    is_recursive: bool,
}

/// The expression and what is wrong with it.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("{pattern:?} is not a regular expression: {reason}")]
pub struct WrongPattern {
    pattern: String,
    reason: String,
}

/// Whether a file is a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict<'a> {
    Document,
    Something,
    /// This pattern needs too many steps for this name.
    Unclear(&'a str),
}

impl Choice {
    /// `endings` are the ones of the formats that Depaper reads, without a dot.
    pub fn new(
        endings: impl IntoIterator<Item = &'static str>,
        patterns: &[String],
        ignored_folders: &[String],
        is_recursive: bool,
    ) -> Result<Self, WrongPattern> {
        let patterns = patterns.iter().map(|pattern| {
            Regex::new(pattern).map_err(|error| WrongPattern {
                pattern: pattern.clone(),
                reason: error.to_string(),
            })
        });
        Ok(Self {
            endings: endings.into_iter().collect(),
            patterns: patterns.collect::<Result<_, _>>()?,
            folders: ignored_folders.to_vec(),
            is_recursive,
        })
    }

    /// `name` has no folder.
    pub(crate) fn of_file(&self, name: &OsStr) -> Verdict<'_> {
        if is_removal_name(name) {
            return Verdict::Something;
        }
        let name = name.to_string_lossy();
        if !self.has_ending(&name) || FILES.contains(&&*name) || name.starts_with(COMPANION) {
            return Verdict::Something;
        }
        for pattern in &self.patterns {
            match pattern.is_match(&name) {
                Ok(false) => {}
                Ok(true) => return Verdict::Something,
                Err(_) => return Verdict::Unclear(pattern.as_str()),
            }
        }
        Verdict::Document
    }

    fn has_ending(&self, name: &str) -> bool {
        let ending = name.rsplit_once('.').map(|(_, ending)| ending);
        ending.is_some_and(|ending| {
            let mut endings = self.endings.iter();
            endings.any(|own| ending.eq_ignore_ascii_case(own))
        })
    }

    /// Whether the watcher goes down to this folder. `below` is its path below the
    /// watched one.
    pub fn leads_to(&self, below: &std::path::Path) -> bool {
        below.iter().all(|folder| self.takes_folder(folder))
    }

    /// Whether a folder with this name is watched. `name` has no other folder.
    pub(crate) fn takes_folder(&self, name: &OsStr) -> bool {
        let is_ignored = |own: &str| name == own;
        self.is_recursive
            && !FOLDERS.into_iter().any(is_ignored)
            && !self.folders.iter().any(|own| is_ignored(own))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(patterns: &[&str], folders: &[&str]) -> Choice {
        let own = |texts: &[&str]| texts.iter().map(|text| (*text).into()).collect::<Vec<_>>();
        Choice::new(["pdf", "txt"], &own(patterns), &own(folders), true).unwrap()
    }

    #[test]
    fn the_ending_says_what_is_a_document() {
        let choice = choice(&[], &[]);
        for name in ["a.pdf", "A.PDF", ".hidden.pdf", "a.b.txt", ".pdf"] {
            assert_eq!(choice.of_file(name.as_ref()), Verdict::Document, "{name}");
        }
        for name in [
            "a.xyz",
            "noextension",
            "pdf",
            "a.pdf.part",
            "._a.pdf",
            "Thumbs.db",
            ".DS_Store",
            "desktop.ini",
            ".depaper_0f0f0f0f_7-10-5.000000000_a.pdf",
        ] {
            assert_eq!(choice.of_file(name.as_ref()), Verdict::Something, "{name}");
        }
    }

    #[test]
    fn a_pattern_fits_at_every_place_of_the_name() {
        let choice = choice(&["^skip", r"draft(?!ed)", r"(\d)\1\1"], &[]);
        for name in ["skip-me.pdf", "a draft.pdf", "x777.pdf"] {
            assert_eq!(choice.of_file(name.as_ref()), Verdict::Something, "{name}");
        }
        for name in ["ok.pdf", "noskip.pdf", "drafted.pdf", "Skip.pdf", "x77.pdf"] {
            assert_eq!(choice.of_file(name.as_ref()), Verdict::Document, "{name}");
        }
    }

    #[test]
    fn a_pattern_that_takes_too_long_decides_nothing() {
        let pattern = r"^(?=(a+)+$)\1x";
        let choice = choice(&[pattern], &[]);
        let name = format!("{}b.pdf", "a".repeat(40));
        assert_eq!(choice.of_file(name.as_ref()), Verdict::Unclear(pattern));
        assert_eq!(choice.of_file("b.pdf".as_ref()), Verdict::Document);
    }

    /// The guide for the migration has this table.
    #[test]
    fn some_patterns_mean_something_else_than_in_python() {
        for (pattern, name, fits) in [
            (r"\.pdf$", "a.pdf", true),
            (r"\.pdf$", "a.pdf\n", false),
            (r"\.pdf\Z", "a.pdf\n", true),
            (r"\.pdf\z", "a.pdf\n", false),
            (r"^[\[a]", "[.pdf", true),
            ("^[a&&b]", "a.pdf", false),
            ("^[a&b]", "a.pdf", true),
            (r"^\N{BULLET}", "•.pdf", false),
            (r"^\x41", "A.pdf", true),
        ] {
            let pattern = Regex::new(pattern).unwrap();
            assert_eq!(
                pattern.is_match(name).unwrap(),
                fits,
                "{pattern} on {name:?}"
            );
        }
        for pattern in ["[[a]", "(?a)a", r"\07"] {
            assert!(Regex::new(pattern).is_err(), "{pattern}");
        }
    }

    #[test]
    fn a_wrong_pattern_is_named() {
        let error = Choice::new(["pdf"], &["a".into(), "(b".into()], &[], false).unwrap_err();
        assert!(
            error.to_string().starts_with("\"(b\" is not a regular"),
            "{error}"
        );
    }

    #[test]
    fn some_folders_are_never_watched() {
        let all = choice(&[], &["private"]);
        for name in ["Bills", "private2", ".hidden", "Private"] {
            assert!(all.takes_folder(name.as_ref()), "{name}");
        }
        for name in ["private", "@eaDir", ".stversions", "__MACOSX"] {
            assert!(!all.takes_folder(name.as_ref()), "{name}");
        }
        let flat = Choice::new(["pdf"], &[], &[], false).unwrap();
        assert!(!flat.takes_folder("Bills".as_ref()));
    }
}
