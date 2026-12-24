//! Office files. The crate `depaper-office` does the work, and this part looks
//! whether all words arrived.

use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};
use std::path::Path;

use depaper_office::{Converted, Kind, Missing, Property, convert as read};
use serde::{Deserialize, Serialize};

use super::context::Context;
use super::document;
use super::properties::Property as FileProperty;
use super::viewer::Viewer;
use super::words::Text;
use crate::child::plain;
use crate::error::{Error, FileError, Result};
use crate::processing::{MOST_TEXT, cannot_read};

/// The limits for the list of what is missing: its lines, the names in a line,
/// the bytes of one name, and of all names together.
const MOST_LINES: usize = 50;
const MOST_NAMES: usize = 50;
const LONGEST_NAME: usize = 200;
const LONGEST_LIST: usize = 10_000;

/// All results but the PDF.
#[derive(Debug, Serialize, Deserialize)]
pub struct Contents {
    pub text: String,
    pub created: Option<String>,
    pub missing: Vec<Missing>,
}

/// Writes the PDF to `output`.
pub fn convert(
    viewer: &Viewer,
    context: &Context<'_>,
    input: &Path,
    output: &Path,
    kind: Kind,
) -> Result<Contents> {
    let converted = read(input, kind).map_err(|error| match error {
        depaper_office::Error::Io(error) => cannot_read(&error),
        depaper_office::Error::Password => FileError::OfficeNeedsPassword.into(),
        depaper_office::Error::TooOld => FileError::OfficeTooOld.into(),
        depaper_office::Error::Unreadable(reason) => {
            let reason = plain(&reason);
            Error::from(FileError::OfficeNotReadable { reason })
        }
    })?;
    let Converted {
        text,
        shown,
        source,
        pdf,
        mut missing,
    } = converted;
    if text.len() as u64 > MOST_TEXT {
        return Err(FileError::TextTooLong { limit: MOST_TEXT }.into());
    }
    std::fs::write(output, &pdf)?;
    drop(pdf);
    let facts = document::facts(viewer, context, output).map_err(|error| match error {
        // The PDF is from this process, and not from a user.
        Error::File(_) => FileError::Defect.into(),
        error => error,
    })?;
    let pages = facts.text();
    let text = compare(text, &shown, source.as_deref(), &pages, &mut missing)?;
    let mut properties = depaper_office::properties(input).into_iter();
    let created = properties.find(|property| property.key == "dcterms:created");
    Ok(Contents {
        text,
        created: created.map(|property| property.value),
        missing: limited(missing),
    })
}

/// What the file says about itself, in the form for the details of a stored
/// file. These formats have no namespaces that a client knows.
pub fn properties(input: &Path) -> Vec<FileProperty> {
    let list = depaper_office::properties(input).into_iter();
    list.map(|Property { key, value }| FileProperty {
        namespace: String::new(),
        prefix: String::new(),
        key,
        value,
    })
    .collect()
}

/// The list goes into the record of the import, and the names in it come from
/// the file.
fn limited(mut missing: Vec<Missing>) -> Vec<Missing> {
    let mut left = LONGEST_LIST;
    let mut cut = |text: &mut String| {
        *text = plain(text);
        text.truncate(text.floor_char_boundary(LONGEST_NAME.min(left)));
        left -= text.len();
    };
    // A library can say the same about each sheet, and the limit must not cut the
    // lines about lost words.
    let (hasher, mut known) = (RandomState::new(), HashSet::new());
    missing.retain(|part| known.insert(hasher.hash_one(part)));
    missing.sort_by_key(|part| matches!(part, Missing::Other { .. }));
    missing.truncate(MOST_LINES);
    for part in &mut missing {
        match part {
            Missing::Letters(names)
            | Missing::Pictures(names)
            | Missing::Words(names)
            | Missing::WordsOnlyInText(names)
            | Missing::WordsOnlyOnPages(names) => {
                names.names.truncate(MOST_NAMES);
                names.names.iter_mut().for_each(&mut cut);
                names.names.retain(|name| !name.is_empty());
            }
            Missing::Other { reason } => cut(reason),
            _ => {}
        }
    }
    missing
}

/// Names the words that are not everywhere. The result is the text for the
/// document. It comes from the pages if the file has none of its own.
fn compare(
    text: String,
    shown: &str,
    source: Option<&str>,
    pages: &str,
    missing: &mut Vec<Missing>,
) -> std::result::Result<String, FileError> {
    let drawn = Text::new(pages);
    let text = if Text::new(&text).is_empty() {
        pages.to_owned()
    } else {
        text
    };
    let own = Text::new(&text);
    let source = Text::new(source.unwrap_or_default());
    let nowhere = source.lost_in(&[&own, &drawn], |_| true);
    let is_number = own.numbers();
    let only_drawn = drawn.lost_in(&[&own], |word| !is_number(word));
    if is_lost(own.count() as u64, only_drawn.count, nowhere.count) {
        let words = only_drawn.count + nowhere.count;
        return Err(FileError::OfficeTextLost { words });
    }
    let not_drawn = Text::new(shown).lost_in(&[&drawn], |_| true);
    let parts = [
        Missing::Words(nowhere),
        Missing::WordsOnlyInText(not_drawn),
        Missing::WordsOnlyOnPages(only_drawn),
    ];
    let has_words = |part: &Missing| {
        let (Missing::Words(names)
        | Missing::WordsOnlyInText(names)
        | Missing::WordsOnlyOnPages(names)) = part
        else {
            return false;
        };
        names.count > 0
    };
    missing.extend(parts.into_iter().filter(has_words));
    Ok(text)
}

/// Whether nearly nothing of the text arrived. `docs/decisions/office-files.md`
/// has the measurement for these numbers.
fn is_lost(own: u64, only_drawn: u64, nowhere: u64) -> bool {
    const FEW: u64 = 100;
    let lost = only_drawn + nowhere;
    let all = own + lost;
    lost >= FEW && (own * 10 < all || nowhere * 2 > all)
}

#[cfg(test)]
mod tests {
    use depaper_office::Names;

    use super::*;

    #[test]
    fn the_server_gets_no_endless_list_of_missing_parts() {
        let words = |length: usize| {
            Missing::Words(Names {
                count: 5_000,
                names: vec!["\u{e4}".repeat(length); 5_000],
            })
        };
        let missing = limited(vec![words(5), words(1_000), words(1), words(2)]);
        let names: Vec<_> = missing
            .iter()
            .map(|part| match part {
                Missing::Words(names) => names,
                other => panic!("{other:?}"),
            })
            .collect();
        assert!(names.iter().all(|names| names.count == 5_000));
        assert_eq!(names[0].names, vec!["\u{e4}".repeat(5); MOST_NAMES]);
        assert_eq!(names[1].names[0].len(), LONGEST_NAME);
        let bytes = names.iter().flat_map(|names| &names.names).map(String::len);
        assert!(bytes.sum::<usize>() <= LONGEST_LIST);
    }

    #[test]
    fn many_sentences_of_a_library_hide_nothing_else() {
        let line = |number| Missing::Other {
            reason: format!("a\n{number}"),
        };
        let mut missing = vec![line(7); 5_000];
        missing.push(Missing::Comments);
        let short = limited(missing.clone());
        assert_eq!((short.len(), &short[0]), (2, &Missing::Comments));
        missing.extend((0..5_000).map(line));
        missing.push(Missing::DeletedText);
        let lines = limited(missing);
        assert_eq!(lines[..2], [Missing::Comments, Missing::DeletedText]);
        assert_eq!(lines.len(), MOST_LINES);
    }

    #[test]
    fn a_file_without_text_gets_the_text_of_its_pages() {
        let mut missing = Vec::new();
        let text = compare(" ".into(), "", None, "Drawn words", &mut missing);
        assert_eq!((text.unwrap().as_str(), missing.len()), ("Drawn words", 0));
    }

    #[test]
    fn each_lost_word_has_its_place() {
        let mut missing = Vec::new();
        let text = compare(
            "Both only-text hidden".into(),
            "Both only-text",
            Some("both only-text hidden nowhere"),
            "Both drawn",
            &mut missing,
        );
        assert_eq!(text.unwrap(), "Both only-text hidden");
        let names = |names: &[&str]| Names {
            count: names.len() as u64,
            names: names.iter().map(|name| (*name).to_owned()).collect(),
        };
        assert_eq!(
            missing,
            [
                Missing::Words(names(&["nowhere"])),
                Missing::WordsOnlyInText(names(&["only", "text"])),
                Missing::WordsOnlyOnPages(names(&["drawn"])),
            ]
        );
    }

    #[test]
    fn a_file_whose_text_is_lost_is_refused() {
        let words = |start: &str, count: usize| -> String {
            (0..count)
                .map(|number| format!("{start}{number} "))
                .collect()
        };
        let compare = |own: usize, source: usize, drawn: usize| {
            let source = words("own", own) + &words("nowhere", source);
            let pages = words("own", own) + &words("drawn", drawn);
            compare(
                words("own", own),
                "",
                Some(&source),
                &pages,
                &mut Vec::new(),
            )
        };
        let lost = |words| Err(FileError::OfficeTextLost { words });
        assert_eq!(compare(5, 0, 150), lost(150));
        assert_eq!(compare(90, 100, 0), lost(100));
        // A short letter with a drawing, and a long one with a few losses.
        for (own, source, drawn) in [(1, 0, 99), (50, 0, 150), (1000, 500, 300)] {
            assert!(
                compare(own, source, drawn).is_ok(),
                "{own} {source} {drawn}"
            );
        }
    }
}
