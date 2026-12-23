//! The syntax of the configuration file.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

/// What the file says, in the order of its lines.
#[derive(Debug, Default)]
pub(crate) struct Content {
    pub assignments: Vec<Assignment>,
    /// The numbers of the lines that are neither a setting nor a comment.
    pub wrong_lines: Vec<usize>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Assignment {
    pub name: String,
    pub value: OsString,
}

/// Reads lines with `NAME=value`. The names and the values can have spaces
/// around them, and `export` can stand before the name.
///
/// - Without quotes, the value ends before a comment: a `#` after a space.
/// - With quotes, the value can have several lines. A backslash keeps a quote
///   or another backslash. With double quotes, `\n`, `\r` and `\t` also stand
///   for the control characters.
/// - `${NAME}` is replaced by a value from an earlier line or from
///   `variable`, and `${NAME:-text}` by the text when there is no such value.
///   This works with every kind of quotes.
///
/// A wrong line has no effect, and the next line counts again.
pub(crate) fn parse(bytes: &[u8], variable: impl Fn(&str) -> Option<OsString>) -> Content {
    let mut content = Content::default();
    let mut rest = Rest { bytes, line: 1 };
    loop {
        rest.skip(|byte| byte.is_ascii_whitespace());
        if rest.bytes.is_empty() {
            return content;
        }
        let start = Rest { ..rest };
        if rest.bytes[0] == b'#' {
            rest.skip_line();
        } else if let Some((name, value)) = rest.assignment() {
            let value = expand(&value, |name| {
                variable(name).or_else(|| {
                    let earlier = content.assignments.iter().rev();
                    let mut earlier = earlier.filter(|assignment| assignment.name == name);
                    earlier.next().map(|assignment| assignment.value.clone())
                })
            });
            content.assignments.push(Assignment { name, value });
        } else {
            content.wrong_lines.push(start.line);
            rest = start;
            rest.skip_line();
        }
    }
}

/// The part of the file that is not read yet.
struct Rest<'a> {
    bytes: &'a [u8],
    line: usize,
}

impl Rest<'_> {
    fn next(&mut self) -> Option<u8> {
        let (first, rest) = self.bytes.split_first()?;
        self.line += usize::from(*first == b'\n');
        self.bytes = rest;
        Some(*first)
    }

    /// Goes to the first byte that is different, and returns the ones before.
    fn skip(&mut self, same: impl Fn(u8) -> bool) -> Vec<u8> {
        let mut skipped = Vec::new();
        while self.bytes.first().is_some_and(|byte| same(*byte)) {
            skipped.extend(self.next());
        }
        skipped
    }

    fn skip_line(&mut self) -> Vec<u8> {
        self.skip(|byte| byte != b'\n')
    }

    fn skip_spaces(&mut self) -> bool {
        !self
            .skip(|byte| byte != b'\n' && byte.is_ascii_whitespace())
            .is_empty()
    }

    fn assignment(&mut self) -> Option<(String, Vec<u8>)> {
        let mut name = self.name();
        if name == b"export" && self.skip_spaces() && self.bytes.first() != Some(&b'=') {
            name = self.name();
        }
        self.skip_spaces();
        if name.is_empty() || self.bytes.first() != Some(&b'=') {
            return None;
        }
        self.next();
        let space = self.skip_spaces();
        let value = match self.bytes.first() {
            Some(quote @ (b'"' | b'\'')) => self.quoted(*quote)?,
            Some(b'#') if space => {
                self.skip_line();
                Vec::new()
            }
            _ => without_comment(self.skip_line()),
        };
        Some((String::from_utf8(name).ok()?, value))
    }

    fn name(&mut self) -> Vec<u8> {
        self.skip(|byte| !byte.is_ascii_whitespace() && !b"=#'\"".contains(&byte))
    }

    /// Reads up to the second quote and the end of the line after it.
    fn quoted(&mut self, quote: u8) -> Option<Vec<u8>> {
        self.next();
        let mut value = Vec::new();
        loop {
            match self.next()? {
                byte if byte == quote => break,
                b'\\' => match (self.next()?, quote) {
                    (byte @ (b'\\' | b'\''), _) | (byte @ b'"', b'"') => value.push(byte),
                    (b'n', b'"') => value.push(b'\n'),
                    (b'r', b'"') => value.push(b'\r'),
                    (b't', b'"') => value.push(b'\t'),
                    (byte, _) => value.extend([b'\\', byte]),
                },
                byte => value.push(byte),
            }
        }
        self.skip_spaces();
        match self.bytes.first() {
            None | Some(b'\n') => {}
            Some(b'#') => {
                self.skip_line();
            }
            Some(_) => return None,
        }
        Some(value)
    }
}

fn without_comment(mut value: Vec<u8>) -> Vec<u8> {
    let comment = value
        .windows(2)
        .position(|pair| pair[0].is_ascii_whitespace() && pair[1] == b'#');
    value.truncate(comment.unwrap_or(value.len()));
    value.truncate(value.trim_ascii_end().len());
    value
}

fn expand(value: &[u8], variable: impl Fn(&str) -> Option<OsString>) -> OsString {
    let mut expanded = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.windows(2).position(|pair| pair == b"${") {
        let after = &rest[start + 2..];
        let Some(end) = after.iter().position(|byte| *byte == b'}') else {
            break;
        };
        expanded.extend(&rest[..start]);
        let inner = String::from_utf8_lossy(&after[..end]);
        let (name, default) = inner.split_once(":-").unwrap_or((&inner, ""));
        match variable(name).filter(|value| !value.is_empty()) {
            Some(value) => expanded.extend(value.as_bytes()),
            None => expanded.extend(default.as_bytes()),
        }
        rest = &after[end + 1..];
    }
    expanded.extend(rest);
    OsString::from_vec(expanded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<(String, String)> {
        let environment = |name: &str| (name == "USER_NAME").then(|| "anna".into());
        let content = parse(text.as_bytes(), environment);
        assert_eq!(content.wrong_lines, [] as [usize; 0]);
        let text = |value: OsString| value.into_string().unwrap();
        let assignments = content.assignments.into_iter();
        assignments
            .map(|assignment| (assignment.name, text(assignment.value)))
            .collect()
    }

    fn value(text: &str) -> String {
        let [(_, value)] = <[_; 1]>::try_from(read(&format!("NAME={text}\n"))).unwrap();
        value
    }

    #[test]
    fn a_file_has_one_setting_in_each_line() {
        let text = "# a comment\n\nA=1\r\n  B = two words \nexport C=3\n  # D=4\nexport=5\nA=6";
        let expected = [
            ("A", "1"),
            ("B", "two words"),
            ("C", "3"),
            ("export", "5"),
            ("A", "6"),
        ];
        assert_eq!(
            read(text),
            expected.map(|(name, value)| (name.into(), value.into()))
        );
    }

    #[test]
    fn a_value_without_quotes_ends_before_a_comment() {
        assert_eq!(value("one two # comment"), "one two");
        assert_eq!(value("a#b"), "a#b");
        assert_eq!(value("#b"), "#b");
        assert_eq!(value(" # comment"), "");
        assert_eq!(value(""), "");
        assert_eq!(value(r#"it's \n \"q\""#), r#"it's \n \"q\""#);
    }

    #[test]
    fn a_value_in_quotes_can_have_special_characters() {
        assert_eq!(value("\"a # b\" # comment"), "a # b");
        assert_eq!(value("'a # b' # comment"), "a # b");
        assert_eq!(value("\"line 1\nline 2\""), "line 1\nline 2");
        assert_eq!(
            value(r#""a\nb\tc \\ \" \' \$ \x""#),
            "a\nb\tc \\ \" ' \\$ \\x"
        );
        assert_eq!(value(r#"'a\nb \\ \' \"'"#), r#"a\nb \ ' \""#);
    }

    #[test]
    fn a_value_can_contain_another_variable() {
        assert_eq!(value("${USER_NAME} $USER_NAME"), "anna $USER_NAME");
        assert_eq!(value("'${USER_NAME}'"), "anna");
        assert_eq!(value("a${MISSING}b${MISSING:-c}${"), "abc${");
        let names = read("A=1\nB=${A}\nA=2\nC=\"${A}${USER_NAME}\"");
        assert_eq!(names[1].1, "1");
        assert_eq!(names[3].1, "2anna");
    }

    #[test]
    fn a_wrong_line_has_no_effect_and_is_counted() {
        let text = "A=1\nnot a setting\nB=\"open\nC='a'b\n\nD=4\n=5\n";
        let content = parse(text.as_bytes(), |_| None);
        let names: Vec<_> = content
            .assignments
            .iter()
            .map(|found| found.name.as_str())
            .collect();
        assert_eq!(names, ["A", "D"]);
        assert_eq!(content.wrong_lines, [2, 3, 4, 7]);
    }

    #[test]
    fn bytes_that_are_not_text_stay_as_they_are() {
        let content = parse(b"A=\xff\n", |_| None);
        assert_eq!(content.assignments[0].value.as_bytes(), b"\xff");
    }
}
