//! From the text of a template to the name of a file. Nothing here looks at the
//! folders on the disk.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::template::characters::is_space;
use crate::template::placeholder::{PLACEHOLDER, without_marks};

/// The longest value in bytes, which is also the limit of most file systems for
/// one name.
const VALUE: usize = 255;

/// The longest name with its folders, in characters.
const NAME: usize = 1024;

/// Windows gives these names to devices, with every extension.
const RESERVED: [&str; 7] = ["CON", "PRN", "AUX", "NUL", "CLOCK$", "COM", "LPT"];

fn is_reserved(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    RESERVED.iter().any(|reserved| {
        let rest = name.strip_prefix(reserved);
        rest.is_some_and(|rest| match *reserved {
            "COM" | "LPT" => rest.len() == 1 && rest.starts_with(|c: char| c.is_ascii_digit()),
            _ => rest.is_empty(),
        })
    })
}

/// Makes a value fit for a file name: a title such as `a/b` is no folder.
pub fn clean(value: &str) -> Cow<'_, str> {
    if matches!(value, "." | "..") {
        return value.into();
    }
    let is_bad = |c: char| "/\\:*?\"<>|".contains(c) || c.is_ascii_control();
    let mut text: Cow<str> = match value.contains(is_bad) {
        true => value.replace(is_bad, "-").into(),
        false => value.into(),
    };
    let kept = text.trim_end_matches([' ', '.']).len();
    if kept < text.len() {
        text.to_mut().truncate(kept);
    }
    let first = text.find('.').unwrap_or(text.len());
    if is_reserved(&text[..first]) {
        text.to_mut().insert(first, '_');
    }
    if text.len() > VALUE {
        let end = text.floor_char_boundary(VALUE);
        text.to_mut().truncate(end);
    }
    text
}

/// Why a text gives no name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
pub enum Refusal {
    #[error("the name is empty")]
    Empty,
    #[error("the name leaves the folder of the documents")]
    Outside,
    #[error("the name is too long")]
    Long,
    #[error("the name has a character that no file name can have")]
    ZeroByte,
}

/// The name without an extension, relative to the folder of the documents.
pub(crate) fn relative(text: &str, removes_missing: bool) -> Result<String, Refusal> {
    let text: String = text.nfc().filter(|c| !matches!(c, '\n' | '\r')).collect();
    let text = without_marks(&handled(&trimmed(&text), removes_missing)).into_owned();
    if text.contains('\0') {
        return Err(Refusal::ZeroByte);
    }
    let mut folders = Vec::new();
    for folder in text.split('/') {
        match folder {
            "" | "." => {}
            ".." => return Err(Refusal::Outside),
            _ => folders.push(folder),
        }
    }
    match folders.is_empty() {
        true => Err(Refusal::Empty),
        false => Ok(folders.join("/")),
    }
}

/// No spaces around `/`, and no spaces and `/` at both ends.
fn trimmed(text: &str) -> String {
    let folders: Vec<_> = text
        .split('/')
        .map(|folder| folder.trim_matches(is_space))
        .collect();
    folders.join("/").trim_matches('/').to_owned()
}

/// Takes the placeholder out, or writes `none` in its place.
fn handled(text: &str, removes_missing: bool) -> String {
    if !removes_missing {
        return text.replace(PLACEHOLDER, "none");
    }
    let folders = text.split('/').filter(|folder| *folder != PLACEHOLDER);
    let folders: Vec<_> = folders
        .map(|folder| {
            let with_space = format!(" {PLACEHOLDER}");
            folder.replace(&with_space, "").replace(PLACEHOLDER, "")
        })
        .collect();
    folders.join("/")
}

/// Whether the complete name is short enough for the database and for the file
/// systems.
///
/// # Errors
///
/// If it is not.
pub fn check_length(name: &str) -> Result<(), Refusal> {
    let is_short = name.chars().count() <= NAME;
    match is_short && name.split('/').all(|part| part.len() <= VALUE) {
        true => Ok(()),
        false => Err(Refusal::Long),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_no_folder() {
        for (value, cleaned) in [
            ("First: a/b \"doc\"", "First- a-b -doc-"),
            ("This is it.", "This is it"),
            ("日本語/テスト", "日本語-テスト"),
            ("emoji 😀", "emoji 😀"),
            ("aux.b.c", "aux_.b.c"),
            ("con", "con_"),
            ("CON.txt", "CON_.txt"),
            ("clock$", "clock$_"),
            ("COM0", "COM0_"),
            ("lpt9.x", "lpt9_.x"),
            ("com", "com"),
            ("com10", "com10"),
            ("COM\u{b9}", "COM\u{b9}"),
            ("console", "console"),
            (
                "a\\b*c?d<e>f|g\0h\u{1f}i\u{7f}j\nk",
                "a-b-c-d-e-f-g-h-i-j-k",
            ),
            ("a\u{80}b", "a\u{80}b"),
            ("x. . ", "x"),
            (" x", " x"),
            (". .", ""),
            ("...", ""),
            (".", "."),
            ("..", ".."),
            ("con. ", "con_"),
            ("", ""),
        ] {
            assert_eq!(clean(value), cleaned, "{value:?}");
        }
    }

    #[test]
    fn a_value_has_255_bytes_and_whole_characters() {
        assert_eq!(clean(&"a".repeat(300)).len(), 255);
        assert_eq!(clean(&"ä".repeat(300)), "ä".repeat(127));
        assert_eq!(clean(&"😀".repeat(300)), "😀".repeat(63));
        assert_eq!(clean(&format!("con.{}", "a".repeat(300))).len(), 255);
    }

    /// Observed with paperless-ngx v3.6.3 and the test of storage paths.
    #[test]
    fn a_text_becomes_a_relative_name() {
        for (text, name) in [
            ("/abs/x", "abs/x"),
            ("a/./b//x", "a/b/x"),
            (" a / b ", "a/b"),
            ("./x", "x"),
            ("x/.", "x"),
            ("//a//", "a"),
            ("a / / b", "a/b"),
            ("a/\u{a0}/b", "a/b"),
            ("\u{3000}a\u{3000}/\u{3000}b", "a/b"),
            ("\u{1c}a\u{1f}", "a"),
            ("\u{200b}a", "\u{200b}a"),
            ("a\u{2029}b", "a\u{2029}b"),
            ("a\nb", "ab"),
            ("a\r\r\nb", "ab"),
            ("a \n b", "a  b"),
            ("a/\n./b", "a/b"),
            ("\n a\n/\nb ", "a/b"),
            ("a\tb", "a\tb"),
            ("a:b*c?\"<>|\\d", "a:b*c?\"<>|\\d"),
            ("con", "con"),
            ("a./b", "a./b"),
            ("x. ", "x."),
            (".hidden/.x", ".hidden/.x"),
            ("a/..b/c..", "a/..b/c.."),
            ("...", "..."),
            ("~/x", "~/x"),
            ("e\u{301}/\u{212b}", "é/Å"),
            ("\u{fb01}", "\u{fb01}"),
        ] {
            assert_eq!(relative(text, false).as_deref(), Ok(name), "{text:?}");
        }
        for text in ["", " ", "/", ".", "./.", "\n", " / "] {
            assert_eq!(relative(text, false), Err(Refusal::Empty), "{text:?}");
        }
        for text in ["..", "../x", "a/../x", "a/ .. /x", "x/..", "a/.\n./b"] {
            assert_eq!(relative(text, false), Err(Refusal::Outside), "{text:?}");
        }
        assert_eq!(relative("a\0", false), Err(Refusal::ZeroByte));
    }

    /// Observed with both values of `PAPERLESS_FILENAME_FORMAT_REMOVE_NONE`.
    #[test]
    fn a_missing_value_is_named_or_removed() {
        for (text, named, removed) in [
            ("2024/-none-/Rent", "2024/none/Rent", "2024/Rent"),
            ("Rent -none-", "Rent none", "Rent"),
            ("-none--Rent", "none-Rent", "-Rent"),
            ("-none- -none- x", "none none x", " x"),
            ("-none- /x", "none/x", "x"),
            ("a/ -none- /b", "a/none/b", "a/b"),
            ("a-none-b", "anoneb", "ab"),
            ("a -none- b", "a none b", "a b"),
            ("a  -none-  b", "a  none  b", "a   b"),
            ("x-none-/y", "xnone/y", "x/y"),
            ("a/-none--none-/b", "a/nonenone/b", "a/b"),
            ("a/-none- -none-/b", "a/none none/b", "a/b"),
            ("(-none-)/x", "(none)/x", "()/x"),
            ("-NONE-", "-NONE-", "-NONE-"),
            ("a\t-none-b", "a\tnoneb", "a\tb"),
            (".-none-/x", ".none/x", "x"),
        ] {
            assert_eq!(relative(text, false).as_deref(), Ok(named), "{text:?}");
            assert_eq!(relative(text, true).as_deref(), Ok(removed), "{text:?}");
        }
        for text in ["-none-", "-none-/-none-", "-none--none-", "\u{a0}-none-"] {
            assert_eq!(relative(text, true), Err(Refusal::Empty), "{text:?}");
        }
        for text in [".-none-.-none-/x", "-none-/../x"] {
            assert_eq!(relative(text, true), Err(Refusal::Outside), "{text:?}");
        }
    }

    #[test]
    fn a_name_has_a_limit_in_characters_and_each_part_one_in_bytes() {
        let part = "ä".repeat(127);
        assert_eq!(check_length(&part), Ok(()));
        assert_eq!(check_length(&(part.clone() + "ä")), Err(Refusal::Long));
        let name = format!("{part}/").repeat(8);
        assert_eq!(name.chars().count(), 1024);
        assert_eq!(check_length(&name), Ok(()));
        assert_eq!(check_length(&(name + "a")), Err(Refusal::Long));
    }
}
