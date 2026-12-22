//! Reads a content stream to its end, without a guess at the first error.
//!
//! A parser that stops at an error, or that skips it, loses what stands
//! behind it. Viewers go on. So a page with an error becomes a picture.

type Checked<T> = std::result::Result<T, String>;

/// The number of operations in the content, if all of it can be read.
pub fn operations(data: &[u8]) -> Checked<usize> {
    let mut reader = Reader { data, at: 0 };
    let mut count = 0;
    let mut open = Vec::new();
    while let Some(byte) = reader.next_byte() {
        match byte {
            b'(' => reader.text()?,
            b'/' => _ = reader.regular(),
            b'[' => open.push(b'['),
            b']' => close(&mut open, b'[')?,
            b'<' if reader.data.get(reader.at) == Some(&b'<') => {
                reader.at += 1;
                open.push(b'<');
            }
            b'<' => reader.hexadecimal()?,
            b'>' if reader.data.get(reader.at) == Some(&b'>') => {
                reader.at += 1;
                close(&mut open, b'<')?;
            }
            b')' | b'{' | b'}' | b'>' => return Err(error()),
            _ => {
                reader.at -= 1;
                match reader.regular() {
                    b"true" | b"false" | b"null" => {}
                    b"BI" => return Err("it uses the operator BI".into()),
                    word if is_number(word) => {}
                    word if open.is_empty() && is_operator(word) => count += 1,
                    _ => return Err(error()),
                }
            }
        }
    }
    if open.is_empty() {
        Ok(count)
    } else {
        Err(error())
    }
}

fn error() -> String {
    "its content has an error".into()
}

fn close(open: &mut Vec<u8>, kind: u8) -> Checked<()> {
    if open.pop() == Some(kind) {
        Ok(())
    } else {
        Err(error())
    }
}

fn is_operator(word: &[u8]) -> bool {
    word.iter()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'*' | b'\'' | b'"'))
}

fn is_number(word: &[u8]) -> bool {
    let digits = word.strip_prefix(b"-").or(word.strip_prefix(b"+"));
    let digits = digits.unwrap_or(word);
    digits.iter().any(u8::is_ascii_digit)
        && digits.iter().filter(|byte| **byte == b'.').count() <= 1
        && digits
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b'.')
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    /// The next byte that is not a space and not in a comment.
    fn next_byte(&mut self) -> Option<u8> {
        loop {
            let byte = *self.data.get(self.at)?;
            self.at += 1;
            match byte {
                b'\0' | b'\t' | b'\n' | b'\x0c' | b'\r' | b' ' => {}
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
        let start = self.at;
        let ends = |byte: &u8| b"\0\t\n\x0c\r ()<>[]{}/%".contains(byte);
        while self.data.get(self.at).is_some_and(|byte| !ends(byte)) {
            self.at += 1;
        }
        &self.data[start..self.at]
    }

    fn text(&mut self) -> Checked<()> {
        let mut depth = 1;
        while depth > 0 {
            let byte = *self.data.get(self.at).ok_or_else(error)?;
            self.at += 1;
            match byte {
                b'\\' => self.at += 1,
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
        }
        Ok(())
    }

    fn hexadecimal(&mut self) -> Checked<()> {
        loop {
            match self.next_byte().ok_or_else(error)? {
                b'>' => return Ok(()),
                byte if byte.is_ascii_hexdigit() => {}
                _ => return Err(error()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::operations;

    #[test]
    fn a_complete_content_is_read_to_its_end() {
        let content =
            b"q 1 0 0 1 -.5 +7. cm % comment ( \nBT /F 9 Tf [(a\\)(b)) -20 <00ff>] TJ T* ET\n\
            /Span <</ActualText (x) /A [1 null]>> BDC EMC (it) ' Q";
        assert_eq!(operations(content), Ok(11));
        assert_eq!(operations(b""), Ok(0));
    }

    #[test]
    fn an_error_is_not_skipped() {
        for content in [
            &b"q \x80\x81 ] >> ) Q"[..],
            b"1.2.3 0 0 rg",
            b"--5 w",
            b"12-5 w",
            b"<< /A >> foo ]",
            b"BT (open string Tj ET",
            b"[1 2 re",
            b"<0g> Tj",
        ] {
            let text = String::from_utf8_lossy(content);
            assert!(operations(content).is_err(), "{text}");
        }
    }
}
