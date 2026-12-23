//! The content of pages, forms and letters: a list of operations.

use std::ops::Range;

use crate::pdf::{Checked, Dictionary, Object, Parser, Token, is_space, write_object};

/// More operands than any operator has. A line of dashes has one, an array.
const MOST_OPERANDS: usize = 64;

/// The mode for text that nobody sees.
pub const INVISIBLE: i64 = 3;

#[derive(Debug)]
pub struct Operation<'a> {
    pub operator: &'a [u8],
    pub operands: Vec<Object>,
    /// The bytes of a picture that stands in the content itself, for the
    /// operator `BI`.
    pub picture: Option<&'a [u8]>,
    /// Where the operation stands in the content.
    pub place: Range<usize>,
}

/// Reads one operation after the other. An error means that the rest of the
/// content is not known.
pub struct Operations<'a>(Parser<'a>);

impl<'a> Operations<'a> {
    pub fn of(data: &'a [u8]) -> Self {
        Self(Parser::of_content(data))
    }

    pub fn next(&mut self) -> Checked<Option<Operation<'a>>> {
        let mut operands = Vec::new();
        let start = self.0.position();
        loop {
            match self.0.next_token()? {
                None if operands.is_empty() => return Ok(None),
                None => return Err("its content is cut off".into()),
                Some(Token::Object(operand)) => {
                    operands.push(operand);
                    if operands.len() > MOST_OPERANDS {
                        return Err("its content has an error".into());
                    }
                }
                Some(Token::Word(operator)) => {
                    let mut picture = None;
                    if operator == b"BI" {
                        let (entries, data) = self.picture()?;
                        operands.push(entries.into());
                        picture = Some(data);
                    }
                    return Ok(Some(Operation {
                        operator,
                        operands,
                        picture,
                        place: start..self.0.position(),
                    }));
                }
            }
        }
    }

    /// The entries of a picture, the word `ID`, its data and the word `EI`.
    fn picture(&mut self) -> Checked<(Dictionary, &'a [u8])> {
        let damaged = || String::from("a picture in its content is damaged");
        let mut entries = Dictionary::new();
        loop {
            match self.0.next_token()?.ok_or_else(damaged)? {
                Token::Object(Object::Name(key)) => match self.0.next_token()? {
                    Some(Token::Object(value)) => entries.set(key, value),
                    _ => return Err(damaged()),
                },
                Token::Word(b"ID") => break,
                _ => return Err(damaged()),
            }
        }
        // One space separates the word from the data.
        let start = self.0.position() + 1;
        let rest = self.0.rest().get(1..).ok_or_else(damaged)?;
        let least = plain_length(&entries).unwrap_or(0);
        let is_end = |at: usize| {
            let before = at.checked_sub(1).and_then(|at| rest.get(at));
            let is_free = |byte: Option<&u8>| byte.is_none_or(|byte| is_space(*byte));
            rest[at..].starts_with(b"EI") && is_free(before) && is_free(rest.get(at + 2))
        };
        // Without a compression the length is known, and the data can contain
        // the word itself.
        let mut places = least..rest.len();
        let end = places.find(|at| is_end(*at)).ok_or_else(damaged)?;
        self.0.skip_to(start + end + 2);
        let length = if least > 0 {
            least
        } else {
            end.saturating_sub(1)
        };
        Ok((entries, &rest[..length]))
    }
}

/// The number of bytes of a picture in the content that is not compressed.
fn plain_length(entries: &Dictionary) -> Option<usize> {
    let get = |short: &str, long: &str| entries.get(short).or_else(|| entries.get(long));
    if get("F", "Filter").is_some() {
        return None;
    }
    let number = |short, long| usize::try_from(get(short, long)?.as_integer()?).ok();
    let (width, height) = (number("W", "Width")?, number("H", "Height")?);
    let is_mask = get("IM", "ImageMask").and_then(Object::as_bool) == Some(true);
    let bits = if is_mask {
        1
    } else {
        let channels = match get("CS", "ColorSpace")? {
            Object::Name(name) => match name.as_slice() {
                b"G" | b"DeviceGray" => 1,
                b"RGB" | b"DeviceRGB" => 3,
                b"CMYK" | b"DeviceCMYK" => 4,
                _ => return None,
            },
            // A palette.
            _ => 1,
        };
        number("BPC", "BitsPerComponent")?.checked_mul(channels)?
    };
    width.checked_mul(bits)?.div_ceil(8).checked_mul(height)
}

/// What `without_hidden_text` found.
#[derive(Debug, PartialEq)]
pub struct Stripped {
    pub content: Vec<u8>,
    pub had_hidden_text: bool,
    /// For each drawing with its own content: whether its text is invisible
    /// unless it says something else.
    pub modes: Vec<(Vec<u8>, i64)>,
}

/// Removes the text that nobody sees, and keeps all other operations as they
/// are. `mode` is the one at the start of the content.
///
/// # Errors
///
/// The content has an error, or the place of visible text depends on the length
/// of an invisible one.
pub fn without_hidden_text(data: &[u8], mode: i64) -> Checked<Stripped> {
    let marks = useful_marks(data, mode)?;
    let mut result = Stripped {
        content: Vec::with_capacity(data.len()),
        had_hidden_text: false,
        modes: Vec::new(),
    };
    let mut operations = Operations::of(data);
    let mut mode = Mode::new(mode);
    let mut mark_number = 0;
    let mut open_marks = Vec::new();
    // Text that comes next would stand at another place.
    let mut is_moved = false;
    while let Some(operation) = operations.next()? {
        mode.follow(&operation);
        let is_hidden = mode.now == INVISIBLE;
        let mut keep = true;
        match operation.operator {
            b"BT" | b"Td" | b"TD" | b"Tm" | b"T*" => is_moved = false,
            b"Tj" | b"TJ" | b"'" | b"\"" if is_hidden => {
                result.had_hidden_text = true;
                is_moved = true;
                keep = false;
                begin_line(&mut result.content, &operation)?;
            }
            b"'" | b"\"" => is_moved = false,
            b"Tj" | b"TJ" if is_moved => {
                return Err("the place of its text depends on invisible text".into());
            }
            b"BDC" | b"BMC" => {
                keep = marks.get(mark_number) != Some(&false);
                mark_number += 1;
                open_marks.push(keep);
            }
            b"EMC" => keep = open_marks.pop().unwrap_or(true),
            b"Do" => {
                if let Some(Object::Name(name)) = operation.operands.first() {
                    result.modes.push((name.clone(), mode.now));
                }
            }
            _ => {}
        }
        if keep {
            result.content.extend(&data[operation.place]);
        }
    }
    Ok(result)
}

/// These operators also begin a new line and set distances. That stays.
fn begin_line(content: &mut Vec<u8>, operation: &Operation<'_>) -> Checked<()> {
    if operation.operator == b"\"" {
        let [words, letters, _] = operation.operands.as_slice() else {
            return Err("its content has an error".into());
        };
        for (value, operator) in [(words, " Tw"), (letters, " Tc")] {
            content.push(b'\n');
            write_object(content, value);
            content.extend(operator.as_bytes());
        }
    }
    if matches!(operation.operator, b"'" | b"\"") {
        content.extend(b"\nT*");
    }
    Ok(())
}

/// For each mark in its order: whether something visible is inside. A mark
/// can carry the text of the letters inside, and it goes with them.
fn useful_marks(data: &[u8], mode: i64) -> Checked<Vec<bool>> {
    let mut operations = Operations::of(data);
    let mut mode = Mode::new(mode);
    let mut marks: Vec<(bool, bool)> = Vec::new();
    let mut open = Vec::new();
    while let Some(operation) = operations.next()? {
        mode.follow(&operation);
        let is_text = matches!(operation.operator, b"Tj" | b"TJ" | b"'" | b"\"");
        match operation.operator {
            b"BDC" | b"BMC" => {
                open.push(marks.len());
                marks.push((false, false));
            }
            b"EMC" => {
                // What is visible in a mark is also visible in the one around.
                let inner = open.pop().map(|inner| marks[inner]);
                if let (Some((hidden, visible)), Some(outer)) = (inner, open.last()) {
                    marks[*outer].0 |= hidden;
                    marks[*outer].1 |= visible;
                }
            }
            _ => {
                if let Some(mark) = open.last() {
                    let is_hidden = is_text && mode.now == INVISIBLE;
                    marks[*mark].0 |= is_hidden;
                    marks[*mark].1 |= is_paint(operation.operator) && !is_hidden;
                }
            }
        }
    }
    let marks = marks.into_iter();
    Ok(marks.map(|(hidden, visible)| visible || !hidden).collect())
}

fn is_paint(operator: &[u8]) -> bool {
    const PAINT: [&[u8]; 16] = [
        b"Tj", b"TJ", b"'", b"\"", b"Do", b"sh", b"BI", b"S", b"s", b"f", b"F", b"f*", b"B", b"B*",
        b"b", b"b*",
    ];
    PAINT.contains(&operator)
}

/// The way in which letters are painted.
struct Mode {
    now: i64,
    saved: Vec<i64>,
}

impl Mode {
    fn new(now: i64) -> Self {
        Self {
            now,
            saved: Vec::new(),
        }
    }

    fn follow(&mut self, operation: &Operation<'_>) {
        match operation.operator {
            b"q" => self.saved.push(self.now),
            b"Q" => self.now = self.saved.pop().unwrap_or(self.now),
            b"Tr" => {
                let mode = operation.operands.first().and_then(Object::as_integer);
                self.now = mode.unwrap_or(0);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stripped(content: &str) -> Checked<String> {
        let result = without_hidden_text(content.as_bytes(), 0)?;
        Ok(String::from_utf8(result.content).unwrap())
    }

    #[test]
    fn a_picture_in_the_content_can_contain_its_own_end() {
        let data = b"q BI /W 4 /H 2 /BPC 8 /CS /G ID  EI EI \xff\nEI Q";
        let mut operations = Operations::of(data);
        assert_eq!(operations.next().unwrap().unwrap().operator, b"q");
        let picture = operations.next().unwrap().unwrap();
        assert_eq!(picture.picture, Some(&b" EI EI \xff"[..]));
        assert_eq!(operations.next().unwrap().unwrap().operator, b"Q");
        assert!(operations.next().unwrap().is_none());

        let data = b"BI /W 9 /H 9 /IM true /F /CCF ID abc\nEI S";
        let mut operations = Operations::of(data);
        let picture = operations.next().unwrap().unwrap();
        assert_eq!(picture.picture, Some(&b"abc"[..]));
        assert_eq!(operations.next().unwrap().unwrap().operator, b"S");
    }

    #[test]
    fn an_error_in_the_content_is_not_skipped() {
        for content in ["1 0 0 rg (", "BI /W 1 ID x", "1 2", "[1 2 S", "BI /W 1 ID"] {
            let mut operations = Operations::of(content.as_bytes());
            let result = std::iter::from_fn(|| operations.next().transpose());
            assert!(result.collect::<Checked<Vec<_>>>().is_err(), "{content}");
        }
    }

    #[test]
    fn hidden_text_goes_and_visible_text_stays() {
        assert_eq!(
            stripped("BT 3 Tr (a) Tj 0 Tr 1 0 Td (b) Tj ET").unwrap(),
            "BT 3 Tr 0 Tr 1 0 Td (b) Tj ET"
        );
        // The mode comes back with the graphics state.
        assert_eq!(
            stripped("q 3 Tr BT (a) Tj ET Q BT (b) Tj ET").unwrap(),
            "q 3 Tr BT ET Q BT (b) Tj ET"
        );
        assert_eq!(
            stripped("BT 3 Tr (a) ' 1 2 (b) \" ET").unwrap(),
            "BT 3 Tr\nT*\n1 Tw\n2 Tc\nT* ET"
        );
        assert!(stripped("BT 3 Tr (a) Tj 0 Tr (b) Tj ET").is_err());
    }

    #[test]
    fn a_mark_goes_with_the_hidden_text_inside() {
        assert_eq!(
            stripped("/Span <</ActualText (x)>> BDC BT 3 Tr (a) Tj ET EMC /P BMC S EMC").unwrap(),
            " BT 3 Tr ET /P BMC S EMC"
        );
        let both = "/P BMC BT 3 Tr (a) Tj ET S EMC";
        assert_eq!(stripped(both).unwrap(), "/P BMC BT 3 Tr ET S EMC");
        let empty = "/P BMC EMC";
        assert_eq!(stripped(empty).unwrap(), empty);
    }
}
