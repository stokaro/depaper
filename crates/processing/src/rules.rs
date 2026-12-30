//! The decisions: which text a document gets, and whether it gets an archive
//! file. They depend only on the facts of a file and on the settings.

use depaper_office::Missing;
use serde::{Deserialize, Serialize};

use crate::job::UNKNOWN;
use crate::settings::{ArchiveFiles, Mode, Settings};

/// What a PDF says about itself. Nothing is changed or recognized for it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    /// The own text of each page. It can come from an earlier recognition.
    /// Empty if nobody can open the file without a password.
    pub pages: Vec<String>,
    /// The mark of a PDF with a structure for screen readers.
    pub is_tagged: bool,
    pub is_signed: bool,
    pub protection: Protection,
    /// What a person should know about the text.
    pub warnings: Vec<String>,
    /// What a person should know about a damaged file.
    pub damage: Vec<String>,
    /// What a person has to know, because it is lost.
    pub missing: Vec<Missing>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Protection {
    #[default]
    None,
    /// Everybody can open the file, but it does not allow all uses.
    Restricted,
    /// It opens only with a password.
    Password,
}

/// More letters than this make a text usable.
const FEW_LETTERS: usize = 50;

impl Facts {
    /// The own text of all pages, as it is stored.
    pub fn text(&self) -> String {
        join(&self.pages)
    }

    /// Whether the PDF has enough text of its own. The answer holds for the
    /// whole file and not for a single page.
    pub fn has_usable_text(&self) -> bool {
        let text = self.text();
        let letters = text.chars().filter(|letter| *letter != UNKNOWN).count();
        letters > FEW_LETTERS || (self.is_tagged && letters > 0)
    }

    /// Whether the file is stored with its own text and nothing else: nobody
    /// can open it, or it has a signature.
    fn is_sealed(&self, settings: &Settings) -> bool {
        self.protection == Protection::Password || (self.is_signed && !settings.ignore_signatures)
    }
}

/// How the conversion gets the text of the pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reading {
    /// Pages without text stay without text.
    Own,
    /// Text recognition reads the pages without text.
    Missing,
    /// It reads all pages. Invisible text is replaced, visible text stays.
    Redo,
    /// It reads all pages, and each page becomes a picture.
    Force,
}

/// The work that remains after a look at the facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Nothing if the facts already have all that is needed.
    pub conversion: Option<Reading>,
    pub archive: bool,
}

pub fn plan_pdf(facts: &Facts, settings: &Settings) -> Plan {
    const NOTHING: Plan = Plan {
        conversion: None,
        archive: false,
    };
    if facts.is_sealed(settings) {
        return NOTHING;
    }
    let is_usable = facts.has_usable_text();
    let archive = match settings.archive_files {
        // A copy without the protection would ignore the wish of the author.
        // To read the file is allowed.
        _ if facts.protection == Protection::Restricted => false,
        ArchiveFiles::Auto => !is_usable,
        ArchiveFiles::Always => true,
        ArchiveFiles::Never => false,
    };
    let reading = match settings.mode {
        Mode::Off => Reading::Own,
        Mode::Redo => Reading::Redo,
        Mode::Force => Reading::Force,
        Mode::Auto if is_usable => Reading::Missing,
        // A few letters, for example a stamp, do not count. The text comes
        // from the recognition alone, and it reads these letters too.
        Mode::Auto if facts.pages.iter().any(|page| !clean(page).is_empty()) => Reading::Force,
        Mode::Auto => Reading::Missing,
    };
    let needs_recognition = match settings.mode {
        Mode::Off => false,
        Mode::Auto => !is_usable,
        Mode::Redo | Mode::Force => !settings.skip_usable_pdfs || !is_usable,
    };
    Plan {
        conversion: (archive || needs_recognition).then_some(reading),
        archive,
    }
}

/// The service produces an archive copy. A PDF must already qualify for
/// that copy. A supported picture always gets one with remote OCR.
pub(crate) fn allows_remote(
    media_type: &str,
    settings: &Settings,
    facts: impl FnOnce() -> crate::Result<Facts>,
) -> crate::Result<bool> {
    match media_type {
        crate::media_type::PDF if settings.archive_files != ArchiveFiles::Never => {
            let facts = facts()?;
            Ok(!facts.is_signed && plan_pdf(&facts, settings).archive)
        }
        "image/png" | "image/jpeg" | "image/tiff" | "image/bmp" | "image/gif" | "image/webp" => {
            Ok(true)
        }
        _ => Ok(false),
    }
}

pub fn plan_picture(settings: &Settings) -> Plan {
    let archive = settings.archive_files != ArchiveFiles::Never;
    let reading = match settings.mode {
        Mode::Off => Reading::Own,
        _ => Reading::Missing,
    };
    Plan {
        conversion: (archive || reading != Reading::Own).then_some(reading),
        archive,
    }
}

/// The text of a document from the texts of its pages, as it is stored. Each
/// page with a text begins on a new line.
pub fn join(pages: &[String]) -> String {
    let pages = pages.iter().map(|page| clean(page));
    let pages: Vec<_> = pages.filter(|page| !page.is_empty()).collect();
    pages.join("\n")
}

/// Makes one space of several spaces and tabs, and removes spaces at the start
/// of a line, white space at both ends, and NUL. Line breaks stay.
fn clean(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut has_space = false;
    for letter in text.trim().chars() {
        match letter {
            ' ' | '\t' => has_space = true,
            '\0' => {}
            _ => {
                if has_space && !result.ends_with('\n') {
                    result.push(' ');
                }
                has_space = false;
                result.push(letter);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(pages: &[&str]) -> Facts {
        Facts {
            pages: pages.iter().map(|page| (*page).to_owned()).collect(),
            ..Facts::default()
        }
    }

    fn plan(facts: &Facts, mode: Mode, archive_files: ArchiveFiles) -> (Option<Reading>, bool) {
        let settings = Settings {
            mode,
            archive_files,
            ..Settings::default()
        };
        let plan = plan_pdf(facts, &settings);
        (plan.conversion, plan.archive)
    }

    #[test]
    fn spaces_are_reduced_and_line_breaks_stay() {
        assert_eq!(clean("  a \t b\n\n   c \n\0d  "), "a b\n\nc \nd");
        assert_eq!(clean(" \n\t "), "");
    }

    #[test]
    fn a_page_without_text_leaves_no_empty_line() {
        let pages = ["", " a\n\nb \n", " \n", "c", ""].map(String::from);
        assert_eq!(join(&pages), "a\n\nb\nc");
    }

    #[test]
    fn fifty_letters_are_not_enough() {
        let letters = "x".repeat(51);
        assert!(facts(&[&letters]).has_usable_text());
        assert!(!facts(&[&letters[1..]]).has_usable_text());
        assert!(!facts(&[&format!("  {}   ", &letters[1..])]).has_usable_text());
    }

    #[test]
    fn the_mark_of_a_tagged_file_counts_only_with_text() {
        let tagged = |pages| Facts {
            is_tagged: true,
            ..facts(pages)
        };
        assert!(tagged(&["x"]).has_usable_text());
        assert!(!tagged(&[" "]).has_usable_text());
    }

    #[test]
    fn a_digital_pdf_is_only_read_unless_the_settings_ask_for_more() {
        use ArchiveFiles::{Always, Auto, Never};
        let digital = facts(&[&"text ".repeat(20), ""]);
        for (mode, archive_files, expected) in [
            (Mode::Auto, Auto, (None, false)),
            (Mode::Auto, Always, (Some(Reading::Missing), true)),
            (Mode::Auto, Never, (None, false)),
            (Mode::Off, Auto, (None, false)),
            (Mode::Off, Always, (Some(Reading::Own), true)),
            (Mode::Redo, Auto, (Some(Reading::Redo), false)),
            (Mode::Force, Never, (Some(Reading::Force), false)),
            (Mode::Force, Always, (Some(Reading::Force), true)),
        ] {
            assert_eq!(
                plan(&digital, mode, archive_files),
                expected,
                "{mode:?} {archive_files:?}"
            );
        }
    }

    #[test]
    fn extra_options_apply_only_when_the_pdf_needs_a_conversion() {
        let digital = facts(&[&"text ".repeat(20)]);
        let scan = facts(&[""]);
        for (option, reading) in [("force_ocr", Reading::Force), ("redo_ocr", Reading::Redo)] {
            let (options, warnings) =
                crate::UserArguments::read(&format!(r#"{{"{option}":true}}"#));
            assert!(warnings.is_empty());
            let mut settings = options.apply(&Settings::default());
            assert_eq!(plan_pdf(&digital, &settings).conversion, None);
            assert_eq!(plan_pdf(&scan, &settings).conversion, Some(reading));
            settings.archive_files = ArchiveFiles::Always;
            assert_eq!(plan_pdf(&digital, &settings).conversion, Some(reading));
        }
    }

    #[test]
    fn remote_ocr_reads_only_the_supported_pictures_without_checking_a_pdf() {
        let settings = Settings {
            mode: Mode::Off,
            archive_files: ArchiveFiles::Never,
            ..Settings::default()
        };
        for kind in [
            "image/png",
            "image/jpeg",
            "image/tiff",
            "image/bmp",
            "image/gif",
            "image/webp",
        ] {
            assert!(
                allows_remote(kind, &settings, || panic!("not a PDF")).unwrap(),
                "{kind}"
            );
        }
        for kind in [
            "image/heic",
            "image/heif",
            "image/svg+xml",
            "message/rfc822",
            "text/plain",
            "application/msword",
            "application/octet-stream",
        ] {
            assert!(
                !allows_remote(kind, &settings, || panic!("not a PDF")).unwrap(),
                "{kind}"
            );
        }
    }

    #[test]
    fn remote_ocr_only_gets_a_pdf_that_needs_an_archive_copy() {
        use ArchiveFiles::{Always, Auto, Never};
        let scan = facts(&[""]);
        let digital = facts(&[&"text ".repeat(20)]);
        for mode in [Mode::Auto, Mode::Redo, Mode::Force, Mode::Off] {
            let accepts = |pdf: &Facts, archive_files| {
                let settings = Settings {
                    mode,
                    archive_files,
                    // A local conversion option cannot authorize sending a signed original.
                    ignore_signatures: true,
                    ..Settings::default()
                };
                allows_remote("application/pdf", &settings, || Ok(pdf.clone())).unwrap()
            };
            assert!(accepts(&scan, Auto));
            assert!(!accepts(&digital, Auto));
            assert!(accepts(&digital, Always));
            assert!(!accepts(&scan, Never));
            for protection in [Protection::Restricted, Protection::Password] {
                assert!(!accepts(
                    &Facts {
                        protection,
                        ..scan.clone()
                    },
                    Always
                ));
            }
            assert!(!accepts(
                &Facts {
                    is_signed: true,
                    ..scan.clone()
                },
                Always
            ));
        }
        let never = Settings {
            archive_files: Never,
            ..Settings::default()
        };
        assert!(!allows_remote("application/pdf", &never, || panic!("no copy wanted")).unwrap());
        let read = allows_remote("application/pdf", &Settings::default(), || {
            Err(crate::Error::Canceled)
        });
        assert!(matches!(read, Err(crate::Error::Canceled)));
    }

    #[test]
    fn a_scan_gets_text_and_an_archive_file() {
        use ArchiveFiles::{Always, Auto, Never};
        let scan = facts(&["", " "]);
        for (mode, archive_files, expected) in [
            (Mode::Auto, Auto, (Some(Reading::Missing), true)),
            (Mode::Auto, Never, (Some(Reading::Missing), false)),
            (Mode::Off, Auto, (Some(Reading::Own), true)),
            (Mode::Off, Never, (None, false)),
            (Mode::Redo, Auto, (Some(Reading::Redo), true)),
            (Mode::Force, Always, (Some(Reading::Force), true)),
        ] {
            assert_eq!(
                plan(&scan, mode, archive_files),
                expected,
                "{mode:?} {archive_files:?}"
            );
        }
    }

    #[test]
    fn a_few_letters_are_replaced_by_the_recognition() {
        let stamp = facts(&["Page 1", ""]);
        let (reading, _) = plan(&stamp, Mode::Auto, ArchiveFiles::Auto);
        assert_eq!(reading, Some(Reading::Force));
    }

    #[test]
    fn signed_files_and_those_with_a_password_are_never_converted() {
        for change in [
            |facts: &mut Facts| facts.is_signed = true,
            |facts: &mut Facts| facts.protection = Protection::Password,
        ] {
            let mut facts = facts(&[""]);
            change(&mut facts);
            let made = plan(&facts, Mode::Force, ArchiveFiles::Always);
            assert_eq!(made, (None, false), "{facts:?}");
        }
        let signed = Facts {
            is_signed: true,
            ..facts(&[""])
        };
        let settings = Settings {
            ignore_signatures: true,
            ..Settings::default()
        };
        assert!(plan_pdf(&signed, &settings).archive);
    }

    #[test]
    fn a_file_that_everybody_can_open_is_read_and_gets_no_archive_file() {
        let restricted = |pages| Facts {
            protection: Protection::Restricted,
            ..facts(pages)
        };
        let always = |facts, mode| plan(&facts, mode, ArchiveFiles::Always);
        let scan = restricted(&[""]);
        assert_eq!(
            always(scan.clone(), Mode::Auto),
            (Some(Reading::Missing), false)
        );
        assert_eq!(always(scan, Mode::Off), (None, false));
        let digital = restricted(&[&"text ".repeat(20)]);
        assert_eq!(always(digital, Mode::Auto), (None, false));
    }

    #[test]
    fn a_picture_has_no_text_of_its_own() {
        let plan = |mode, archive_files| {
            plan_picture(&Settings {
                mode,
                archive_files,
                ..Settings::default()
            })
        };
        let off = plan(Mode::Off, ArchiveFiles::Never);
        assert_eq!((off.conversion, off.archive), (None, false));
        let off = plan(Mode::Off, ArchiveFiles::Auto);
        assert_eq!((off.conversion, off.archive), (Some(Reading::Own), true));
        let never = plan(Mode::Auto, ArchiveFiles::Never);
        assert_eq!(
            (never.conversion, never.archive),
            (Some(Reading::Missing), false)
        );
    }
}
