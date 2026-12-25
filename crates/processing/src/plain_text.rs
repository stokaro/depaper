//! Plain text and CSV files. Their content is stored as it is.

use std::fs::File;
use std::io::{BufRead as _, BufReader, ErrorKind, Read};
use std::path::Path;

use crate::error::{FileError, Result};
use crate::processing::{MOST_TEXT, cannot_read};

pub fn read(file: &Path) -> Result<String> {
    let mut data = Vec::new();
    File::open(file)
        .and_then(|file| file.take(MOST_TEXT + 1).read_to_end(&mut data))
        .map_err(|error| cannot_read(&error))?;
    if data.len() as u64 > MOST_TEXT {
        return Err(FileError::TextTooLong { limit: MOST_TEXT }.into());
    }
    if data.is_empty() {
        return Err(FileError::Empty.into());
    }
    Ok(decode(&data))
}

/// Whether nothing in the whole file is for a program only. `file` uses the same
/// signs, but it looks only at the first megabytes.
pub fn is_text(file: &Path) -> Result<bool> {
    let mut file = File::open(file).map_err(|error| cannot_read(&error))?;
    let mut block = vec![0; 1 << 16];
    let mut is_start = true;
    loop {
        let size = match file.read(&mut block) {
            Ok(size) => size,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(cannot_read(&error)),
        };
        if size == 0 {
            return Ok(true);
        }
        let part = &block[..size];
        if std::mem::take(&mut is_start)
            && (part.starts_with(b"\xff\xfe") || part.starts_with(b"\xfe\xff"))
        {
            // Every second byte of UTF-16 can be 0.
            return Ok(true);
        }
        if !part.iter().all(|byte| is_of_text(*byte)) {
            return Ok(false);
        }
    }
}

/// Whether the file is Rich Text. `file` knows it only with the number of a
/// version behind the first word, which some programs do not write.
pub fn is_rich(file: &Path) -> Result<bool> {
    const START: &[u8] = br"{\rtf";
    let mut start = Vec::new();
    File::open(file)
        .and_then(|file| file.take(START.len() as u64).read_to_end(&mut start))
        .map_err(|error| cannot_read(&error))?;
    Ok(start == START)
}

/// Whether the file is one mail that names its sender. In a file with many mails, a line
/// with `From ` is before each of them.
pub fn is_mail(file: &Path) -> Result<bool> {
    const LONGEST_LINE: u64 = 1 << 20;
    let mut file = BufReader::new(File::open(file).map_err(|error| cannot_read(&error))?);
    let mut next = || {
        let mut line = Vec::new();
        let mut part = file.by_ref().take(LONGEST_LINE);
        let read = part.read_until(b'\n', &mut line);
        read.map_err(|error| cannot_read(&error)).map(|_| line)
    };
    let mut line = next()?;
    let is_mailbox = line.starts_with(b"From ");
    if is_mailbox {
        line = next()?;
    }
    let mut has_sender = false;
    while let Some(name) = name_of_line(&line) {
        has_sender |= name.eq_ignore_ascii_case(b"from");
        line = next()?;
    }
    if !is_mailbox {
        return Ok(has_sender);
    }
    let mut is_after_empty = false;
    while !line.is_empty() {
        let is_start = is_after_empty && line.starts_with(b"From ");
        is_after_empty = line.trim_ascii().is_empty();
        line = next()?;
        // A sentence can begin with this word too.
        if is_start && name_of_line(&line).is_some_and(|name| !name.is_empty()) {
            return Ok(false);
        }
    }
    Ok(has_sender)
}

/// The name in a line of a header. It is empty if the line goes on with the one before.
fn name_of_line(line: &[u8]) -> Option<&[u8]> {
    if line.starts_with(b" ") || line.starts_with(b"\t") {
        return Some(b"");
    }
    let end = line.iter().position(|sign| *sign == b':')?;
    // A space before the colon is an old form.
    let name = line.get(..end)?.trim_ascii_end();
    (!name.is_empty() && name.iter().all(u8::is_ascii_graphic)).then_some(name)
}

/// Bell, backspace, tab, the ends of lines and pages, and escape.
fn is_of_text(byte: u8) -> bool {
    matches!(byte, 0x07..=0x0d | 0x1b | 0x20..=0x7e | 0x80..)
}

/// UTF-16 with its mark, else UTF-8. What is not valid becomes U+FFFD. The mark
/// and NUL are not a part of the text.
pub fn decode(data: &[u8]) -> String {
    let utf_16 = |data: &[u8], unit: fn([u8; 2]) -> u16| {
        let (pairs, rest) = data.as_chunks::<2>();
        let units = pairs.iter().map(|pair| unit(*pair));
        let letters = char::decode_utf16(units);
        let mut text: String = letters
            .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
        if !rest.is_empty() {
            text.push(char::REPLACEMENT_CHARACTER);
        }
        text
    };
    let mut text = match data {
        [0xff, 0xfe, rest @ ..] => utf_16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf_16(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(data).into_owned(),
    };
    text.retain(|letter| letter != '\0');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf_16_and_utf_8_with_a_mark_have_the_right_letters() {
        let text = "Müller, 5 €\r\n";
        let little: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let big: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(decode(&[b"\xff\xfe".as_slice(), &little].concat()), text);
        assert_eq!(decode(&[b"\xfe\xff".as_slice(), &big].concat()), text);
        assert_eq!(
            decode(&["\u{feff}".as_bytes(), text.as_bytes()].concat()),
            text
        );
    }

    #[test]
    fn spaces_tabs_and_line_ends_stay() {
        assert_eq!(decode(b" a  b\tc\r\nd \n\n"), " a  b\tc\r\nd \n\n");
    }

    #[test]
    fn invalid_bytes_are_replaced_and_nul_is_removed() {
        assert_eq!(decode(b"M\xfcller\0;1"), "M\u{fffd}ller;1");
        // Half of a pair, and a byte that is left over.
        assert_eq!(decode(b"\xff\xfe\x00\xd8a\0b"), "\u{fffd}a\u{fffd}");
    }
}
