//! Apply a label mapping in the isolated expression worker.

use fancy_regex::{Captures, RegexBuilder};

use super::Translation;
use crate::expression::{MappingError, SIZE, has_turkish};

/// A larger name will not fit in a tag, even with four bytes per character.
/// Check after each group so a repeated reference cannot exhaust the worker.
const BYTES: usize = 4 * 128;

pub(in crate::expression) fn map_first(
    text: &str,
    pairs: &[(String, String)],
) -> Result<Option<String>, MappingError> {
    for (pattern, replacement) in pairs {
        let mut rule = super::read(pattern, true, has_turkish(text)).map_err(|_| MappingError)?;
        // A replacement can refer to any group, even in a simple expression.
        rule.has_references = true;
        let expression = RegexBuilder::new(&format!(r"\A(?:{})", rule.exact()))
            .delegate_size_limit(SIZE)
            .build()
            .map_err(|_| MappingError)?;
        if let Some(groups) = expression.captures(text).map_err(|_| MappingError)? {
            if replacement.is_empty() {
                return Ok(Some(text.to_owned()));
            }
            return expand(&rule, &groups, replacement).map(Some);
        }
    }
    Ok(None)
}

/// Numbered and named references in a replacement use the syntax of Python.
fn expand(
    rule: &Translation<'_>,
    groups: &Captures<'_>,
    replacement: &str,
) -> Result<String, MappingError> {
    let mut chars = replacement.chars().peekable();
    let mut name = String::new();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            name.push(ch);
        } else {
            let group = match chars.next().ok_or(MappingError)? {
                '\\' => {
                    name.push('\\');
                    if name.len() > BYTES {
                        return Err(MappingError);
                    }
                    continue;
                }
                'g' if chars.next() == Some('<') => {
                    let mut group = String::new();
                    loop {
                        match chars.next().ok_or(MappingError)? {
                            '>' => break,
                            c => group.push(c),
                        }
                    }
                    group
                }
                digit @ '1'..='9' => {
                    let mut group = digit.to_string();
                    if let Some(second) = chars.next_if(char::is_ascii_digit) {
                        group.push(second);
                    }
                    group
                }
                _ => return Err(MappingError),
            };
            let index = if group == "0" {
                0
            } else {
                rule.number_of(&group).map_err(|_| MappingError)? as usize
            };
            if let Some(value) = groups.get(index) {
                name.push_str(value.as_str());
            }
        }
        if name.len() > BYTES {
            return Err(MappingError);
        }
    }
    Ok(name)
}
