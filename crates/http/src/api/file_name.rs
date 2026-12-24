//! The name of a file in a form with several parts.
//!
//! A client can send it in two ways: `filename="a.txt"`, and
//! `filename*=utf-8''st%C3%A4.txt` for names with other letters (RFC 8187).
//! `multer` reads only the first one.

use axum::http::header::CONTENT_DISPOSITION;
use multer::Field;

use super::Failure;
use crate::texts::Text;

/// The name that the client gave the file. A field without one is a text. The
/// extended form counts first, because it has the exact name.
pub(super) fn file_name(part: &Field<'_>) -> Result<Option<String>, Failure> {
    let header = part.headers().get(CONTENT_DISPOSITION);
    let extended = header.and_then(|header| extended(header.as_bytes()));
    match (extended, part.file_name()) {
        (Some(Some(name)), _) => Ok(Some(name)),
        (_, Some(name)) => Ok(Some(name.into())),
        (Some(None), None) => Err(Failure::bad_request(Text::FileNameNotReadable)),
        (None, None) => Ok(None),
    }
}

/// The value of `filename*`. The inner result is nothing if it is not correct.
fn extended(header: &[u8]) -> Option<Option<String>> {
    let (mut is_quoted, mut is_escaped) = (false, false);
    let mut parameters = header.split(|byte| {
        let ends = *byte == b';' && !is_quoted;
        if *byte == b'"' && !is_escaped {
            is_quoted = !is_quoted;
        }
        is_escaped = *byte == b'\\' && is_quoted && !is_escaped;
        ends
    });
    parameters.find_map(|parameter| {
        let (name, value) = parameter.split_at(parameter.iter().position(|b| *b == b'=')?);
        let is_it = name.trim_ascii().eq_ignore_ascii_case(b"filename*");
        is_it.then(|| decode(value[1..].trim_ascii()))
    })
}

/// Reads `utf-8'en'st%C3%A4.txt`. Between the quotes is the language.
fn decode(value: &[u8]) -> Option<String> {
    let mut parts = value.splitn(3, |byte| *byte == b'\'');
    let (charset, _, text) = (parts.next()?, parts.next()?, parts.next()?);
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.iter();
    while let Some(&byte) = rest.next() {
        bytes.push(match byte {
            b'%' => {
                let mut digit = || char::from(*rest.next()?).to_digit(16);
                u8::try_from(digit()? * 16 + digit()?).ok()?
            }
            _ => byte,
        });
    }
    if charset.eq_ignore_ascii_case(b"utf-8") {
        String::from_utf8(bytes).ok()
    } else if charset.eq_ignore_ascii_case(b"iso-8859-1") {
        // The numbers of these letters are the same in Unicode.
        Some(bytes.into_iter().map(char::from).collect())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extended_form_has_the_exact_name() {
        let name = |text: &str| Some(Some(text.to_owned()));
        for (header, expected) in [
            ("form-data; name=\"document\"", None),
            ("form-data; filename=\"a.txt\"", None),
            ("form-data; filename*=utf-8''st%C3%A4.txt", name("stä.txt")),
            (
                "form-data; FileName* = UTF-8'de'st%c3%a4.txt ",
                name("stä.txt"),
            ),
            (
                "form-data; filename*=ISO-8859-1''st%E4.txt; name=a",
                name("stä.txt"),
            ),
            ("filename*=utf-8''..%2F..%2Fa.txt", name("../../a.txt")),
            ("filename*=utf-8''it's.txt", name("it's.txt")),
            ("filename*=utf-8''", name("")),
            // This is the text of another parameter.
            ("name=\"a; filename*=utf-8''b\"; x=y", None),
            (
                "name=\"a\\\"; filename*=utf-8''b\"; filename*=utf-8''c",
                name("c"),
            ),
            // Wrong bytes, digits, character set and form.
            ("filename*=utf-8''st%E4.txt", Some(None)),
            ("filename*=utf-8''st%C.txt", Some(None)),
            ("filename*=utf-8''st%", Some(None)),
            ("filename*=koi8-r''st%C1.txt", Some(None)),
            ("filename*=a.txt", Some(None)),
        ] {
            assert_eq!(extended(header.as_bytes()), expected, "{header}");
        }
    }
}
