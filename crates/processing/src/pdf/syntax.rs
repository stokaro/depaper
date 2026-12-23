//! The grammar of PDF, for objects and for the content of pages.
//!
//! The parser accepts only what the standard allows. Viewers go on after an
//! error, each in its own way, so a page with an error becomes a picture.

use super::{Checked, Dictionary, Object};

/// Objects can be nested without a limit, and each level needs a part of the
/// stack. Real files have about ten levels.
const DEEPEST: usize = 64;

#[derive(Debug, PartialEq)]
pub enum Token<'a> {
    Object(Object),
    /// An operator, or a word such as `obj`.
    Word(&'a [u8]),
}

pub struct Parser<'a> {
    data: &'a [u8],
    at: usize,
    /// References exist in the objects of a file and not in the content of a
    /// page.
    has_references: bool,
}

fn error() -> String {
    "its content has an error".into()
}

impl<'a> Parser<'a> {
    pub fn of_content(data: &'a [u8]) -> Self {
        Self {
            data,
            at: 0,
            has_references: false,
        }
    }

    pub fn of_file(data: &'a [u8]) -> Self {
        Self {
            data,
            at: 0,
            has_references: true,
        }
    }

    pub fn position(&self) -> usize {
        self.at
    }

    /// Goes to a later place, for data that does not follow the grammar.
    pub fn skip_to(&mut self, position: usize) {
        self.at = position.min(self.data.len());
    }

    pub fn rest(&self) -> &'a [u8] {
        &self.data[self.at..]
    }

    /// Nothing at the end of the data.
    pub fn next_token(&mut self) -> Checked<Option<Token<'a>>> {
        self.token(0)
    }

    fn token(&mut self, depth: usize) -> Checked<Option<Token<'a>>> {
        let Some(byte) = self.next_byte() else {
            return Ok(None);
        };
        let object = match byte {
            b'(' => Object::Text(self.text()?),
            b'/' => Object::Name(self.name()?),
            b'[' => Object::Array(self.items(b"]", depth)?),
            b'<' if self.data.get(self.at) == Some(&b'<') => {
                self.at += 1;
                self.dictionary(depth)?
            }
            b'<' => Object::Text(self.hexadecimal()?),
            b')' | b']' | b'>' | b'{' | b'}' => return Err(error()),
            _ => {
                self.at -= 1;
                match self.regular() {
                    b"true" => Object::Boolean(true),
                    b"false" => Object::Boolean(false),
                    b"null" => Object::Null,
                    word => match number(word) {
                        Some(number) => number,
                        None => return Ok(Some(Token::Word(word))),
                    },
                }
            }
        };
        Ok(Some(Token::Object(object)))
    }

    /// The objects before the end of an array or a dictionary.
    fn items(&mut self, end: &[u8], depth: usize) -> Checked<Vec<Object>> {
        if depth >= DEEPEST {
            return Err("its objects are nested too deeply".into());
        }
        let mut items = Vec::new();
        loop {
            let byte = self.next_byte().ok_or_else(error)?;
            self.at -= 1;
            if byte == end[0] {
                if !self.rest().starts_with(end) {
                    return Err(error());
                }
                self.at += end.len();
                return Ok(items);
            }
            match self.token(depth + 1)?.ok_or_else(error)? {
                Token::Object(object) => items.push(object),
                Token::Word(b"R") if self.has_references => {
                    let generation = items.pop().and_then(|number| number.as_integer());
                    let id = items.pop().and_then(|number| number.as_integer());
                    let id = id.and_then(|id| u32::try_from(id).ok());
                    items.push(match (id, generation) {
                        (Some(id), Some(0)) => Object::Reference(id),
                        _ => return Err(error()),
                    });
                }
                Token::Word(_) => return Err(error()),
            }
        }
    }

    fn dictionary(&mut self, depth: usize) -> Checked<Object> {
        let mut items = self.items(b">>", depth)?.into_iter();
        let mut entries = Dictionary::new();
        while let Some(key) = items.next() {
            let (Object::Name(key), Some(value)) = (key, items.next()) else {
                return Err(error());
            };
            entries.set(key, value);
        }
        Ok(entries.into())
    }

    /// The next byte that is not a space and not in a comment.
    fn next_byte(&mut self) -> Option<u8> {
        loop {
            let byte = *self.data.get(self.at)?;
            self.at += 1;
            match byte {
                _ if is_space(byte) => {}
                b'%' => {
                    while !matches!(self.data.get(self.at), None | Some(b'\n' | b'\r')) {
                        self.at += 1;
                    }
                }
                _ => return Some(byte),
            }
        }
    }

    fn regular(&mut self) -> &'a [u8] {
        let rest = self.rest();
        let ends = |byte: &u8| is_space(*byte) || b"()<>[]{}/%".contains(byte);
        let length = rest.iter().position(ends).unwrap_or(rest.len());
        self.at += length;
        &rest[..length]
    }

    fn name(&mut self) -> Checked<Vec<u8>> {
        let raw = self.regular();
        let mut name = Vec::with_capacity(raw.len());
        let mut bytes = raw.iter();
        while let Some(byte) = bytes.next() {
            name.push(match byte {
                b'#' => {
                    let mut digit = || bytes.next().copied().and_then(hexadecimal);
                    digit()
                        .zip(digit())
                        .ok_or_else(error)
                        .map(|(a, b)| a * 16 + b)?
                }
                _ => *byte,
            });
        }
        Ok(name)
    }

    fn text(&mut self) -> Checked<Vec<u8>> {
        let mut text = Vec::new();
        let mut depth = 1;
        loop {
            let byte = self.byte()?;
            match byte {
                b'(' => depth += 1,
                b')' if depth == 1 => return Ok(text),
                b')' => depth -= 1,
                b'\\' => {
                    text.extend(self.escaped()?);
                    continue;
                }
                // Each kind of line end stands for the same sign.
                b'\r' => {
                    if self.data.get(self.at) == Some(&b'\n') {
                        self.at += 1;
                    }
                    text.push(b'\n');
                    continue;
                }
                _ => {}
            }
            text.push(byte);
        }
    }

    fn escaped(&mut self) -> Checked<Option<u8>> {
        Ok(Some(match self.byte()? {
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'b' => b'\x08',
            b'f' => b'\x0c',
            first @ b'0'..=b'7' => {
                let mut value = u32::from(first - b'0');
                for _ in 0..2 {
                    match self.data.get(self.at) {
                        Some(digit @ b'0'..=b'7') => value = value * 8 + u32::from(digit - b'0'),
                        _ => break,
                    }
                    self.at += 1;
                }
                // The standard says that a too large value loses its high bit.
                value as u8
            }
            b'\r' => {
                if self.data.get(self.at) == Some(&b'\n') {
                    self.at += 1;
                }
                return Ok(None);
            }
            b'\n' => return Ok(None),
            other => other,
        }))
    }

    fn hexadecimal(&mut self) -> Checked<Vec<u8>> {
        let mut text = Vec::new();
        let mut half = None;
        loop {
            let byte = self.byte()?;
            match (byte, half) {
                (b'>', None) => return Ok(text),
                (b'>', Some(first)) => {
                    text.push(first * 16);
                    return Ok(text);
                }
                (byte, _) if is_space(byte) => {}
                (byte, None) => half = Some(hexadecimal(byte).ok_or_else(error)?),
                (byte, Some(first)) => {
                    text.push(first * 16 + hexadecimal(byte).ok_or_else(error)?);
                    half = None;
                }
            }
        }
    }

    fn byte(&mut self) -> Checked<u8> {
        let byte = *self.data.get(self.at).ok_or_else(error)?;
        self.at += 1;
        Ok(byte)
    }
}

pub fn is_space(byte: u8) -> bool {
    matches!(byte, b'\0' | b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
}

fn hexadecimal(byte: u8) -> Option<u8> {
    char::from(byte).to_digit(16).map(|digit| digit as u8)
}

fn number(word: &[u8]) -> Option<Object> {
    let (is_negative, digits) = match word {
        [b'-', digits @ ..] => (true, digits),
        [b'+', digits @ ..] => (false, digits),
        digits => (false, digits),
    };
    let points = digits.iter().filter(|byte| **byte == b'.').count();
    let others = digits.iter().filter(|byte| **byte != b'.');
    if points > 1 || digits.len() == points || !others.clone().all(u8::is_ascii_digit) {
        return None;
    }
    // The word has only ASCII signs, so both steps work.
    let text = std::str::from_utf8(word).ok()?;
    if points == 0 {
        let largest = if is_negative { i64::MIN } else { i64::MAX };
        return Some(Object::Integer(text.parse().unwrap_or(largest)));
    }
    text.parse().ok().map(Object::Real)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(data: &[u8]) -> Checked<Vec<Token<'_>>> {
        let mut parser = Parser::of_content(data);
        let mut tokens = Vec::new();
        while let Some(token) = parser.next_token()? {
            tokens.push(token);
        }
        Ok(tokens)
    }

    fn object(data: &[u8]) -> Checked<Object> {
        match Parser::of_file(data).next_token()? {
            Some(Token::Object(object)) => Ok(object),
            _ => Err("no object".into()),
        }
    }

    #[test]
    fn numbers_have_the_values_of_the_standard() {
        for (text, value) in [
            ("-.5", Object::Real(-0.5)),
            ("+7.", Object::Real(7.0)),
            ("4", Object::Integer(4)),
            ("-0", Object::Integer(0)),
            ("99999999999999999999", Object::Integer(i64::MAX)),
            ("-99999999999999999999", Object::Integer(i64::MIN)),
        ] {
            assert_eq!(object(text.as_bytes()), Ok(value), "{text}");
        }
    }

    #[test]
    fn texts_and_names_lose_their_escapes() {
        let text = |data: &[u8]| object(data).unwrap();
        let expected = Object::Text(b"a(b)\\\n\x07\x53x".to_vec());
        assert_eq!(text(b"(a(b)\\\\\\n\\7\\123\\\r\nx)"), expected);
        assert_eq!(text(b"(\r\n\\q)"), Object::Text(b"\nq".to_vec()));
        assert_eq!(text(b"<48 6\n5 7>"), Object::Text(b"Hep".to_vec()));
        assert_eq!(text(b"/A#20B"), Object::Name(b"A B".to_vec()));
        assert_eq!(text(b"/"), Object::Name(Vec::new()));
    }

    #[test]
    fn references_exist_only_in_files() {
        let list = object(b"[1 2 0 R <</A 3 0 R>>]").unwrap();
        let inner = Dictionary::new().with("A", Object::Reference(3));
        let expected = vec![1.into(), Object::Reference(2), inner.into()];
        assert_eq!(list, Object::Array(expected));
        assert!(all(b"[1 0 R]").is_err());
    }

    #[test]
    fn a_complete_content_is_read_to_its_end() {
        let content = b"q 1 0 0 1 -.5 +7. cm % comment ( \nBT /F 9 Tf [(a\\)(b)) -20 <00ff>] TJ T*\
            ET\n/Span <</ActualText (x) /A [1 null]>> BDC EMC (it) ' Q";
        let words = all(content).unwrap();
        let is_word = |token: &&Token| matches!(token, Token::Word(_));
        assert_eq!(words.iter().filter(is_word).count(), 10);
    }

    #[test]
    fn an_error_is_not_skipped() {
        for content in [
            &b"q ] Q"[..],
            b">> Q",
            b") Q",
            b"<< /A >>",
            b"<< 1 2 >>",
            b"[1 2 re",
            b"[1 re]",
            b"<< /A 1 > >",
            b"(open text Tj ET",
            b"<0g> Tj",
            b"<00",
            b"/A#g0 gs",
            b"{ }",
        ] {
            let text = String::from_utf8_lossy(content);
            assert!(all(content).is_err(), "{text}");
        }
        // These are words, and no operator has such a name.
        for word in ["1.2.3", "--5", "12-5", ".", "-", "1e5"] {
            let expected = vec![Token::Word(word.as_bytes())];
            assert_eq!(all(word.as_bytes()), Ok(expected), "{word}");
        }
    }

    #[test]
    fn deep_nesting_is_an_error_and_not_the_end_of_the_program() {
        let deep = b"[".repeat(1_000_000);
        assert!(object(&deep).unwrap_err().contains("nested"));
        let deep = b"<</A".repeat(1_000_000);
        assert!(object(&deep).unwrap_err().contains("nested"));
    }
}
