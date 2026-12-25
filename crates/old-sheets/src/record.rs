//! The list of records that a file of Excel is made of ([MS-XLS] 2.1.4), and the
//! forms of texts in it.

const CONTINUE: u16 = 0x003c;

/// One record. A record has at most 8,224 bytes, and the rest of a longer one
/// stands in the records behind it.
#[derive(Clone, Copy)]
pub struct Record<'a> {
    pub kind: u16,
    pub body: &'a [u8],
    /// The records with the rest, with their heads.
    rest: &'a [u8],
}

impl<'a> Record<'a> {
    pub fn fields(&self) -> Fields<'a> {
        Fields(self.body)
    }

    /// The body and each part of the rest.
    pub fn parts(&self) -> impl Iterator<Item = &'a [u8]> {
        let mut rest = self.rest;
        std::iter::once(self.body).chain(std::iter::from_fn(move || {
            let (_, body, behind) = split(rest)?;
            rest = behind;
            Some(body)
        }))
    }
}

pub struct Records<'a>(&'a [u8]);

impl<'a> Records<'a> {
    pub fn new(content: &'a [u8]) -> Self {
        Self(content)
    }
}

impl<'a> Iterator for Records<'a> {
    type Item = Record<'a>;

    fn next(&mut self) -> Option<Record<'a>> {
        let (kind, body, behind) = split(self.0)?;
        let mut end = behind;
        while let Some((CONTINUE, _, next)) = split(end) {
            end = next;
        }
        self.0 = end;
        let rest = &behind[..behind.len() - end.len()];
        Some(Record { kind, body, rest })
    }
}

/// The kind of the first record, its body, and what comes behind it.
pub fn split(content: &[u8]) -> Option<(u16, &[u8], &[u8])> {
    let mut fields = Fields(content);
    let kind = fields.u16()?;
    let length = fields.u16()?;
    let body = fields.take(length.into())?;
    Some((kind, body, fields.0))
}

/// Reads numbers from the front.
#[derive(Clone, Copy)]
pub struct Fields<'a>(pub &'a [u8]);

impl<'a> Fields<'a> {
    pub fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(taken)
    }

    fn array<const LENGTH: usize>(&mut self) -> Option<[u8; LENGTH]> {
        let (taken, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*taken)
    }

    pub fn u8(&mut self) -> Option<u8> {
        self.array().map(u8::from_le_bytes)
    }

    pub fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn i32(&mut self) -> Option<i32> {
        self.array().map(i32::from_le_bytes)
    }

    pub fn f64(&mut self) -> Option<f64> {
        self.array().map(f64::from_le_bytes)
    }

    /// Several numbers of 16 bits.
    pub fn u16s<const COUNT: usize>(&mut self) -> Option<[u16; COUNT]> {
        let mut numbers = [0; COUNT];
        for number in &mut numbers {
            *number = self.u16()?;
        }
        Some(numbers)
    }

    /// A text with a number of 8 bits for its length (`ShortXLUnicodeString`).
    pub fn short_text(&mut self) -> Option<String> {
        let length = self.u8()?.into();
        self.letters(length)
    }

    /// A text with a number of 16 bits for its length (`XLUnicodeString`).
    pub fn text(&mut self) -> Option<String> {
        let length = self.u16()?.into();
        self.letters(length)
    }

    fn letters(&mut self, length: usize) -> Option<String> {
        let is_wide = self.u8()? & 1 != 0;
        let bytes = self.take(if is_wide { length * 2 } else { length })?;
        Some(String::from_utf16_lossy(&units(bytes, is_wide)))
    }
}

/// The letters of a text that goes over several records. The first byte of each
/// part says how it stores its letters. Parts behind the text stay.
pub fn long_text<'a>(parts: &mut impl Iterator<Item = &'a [u8]>, length: usize) -> String {
    let mut letters = Vec::new();
    while letters.len() < length
        && let Some(part) = parts.next()
    {
        if let Some((form, bytes)) = part.split_first() {
            letters.extend(units(bytes, form & 1 != 0));
        }
    }
    letters.truncate(length);
    String::from_utf16_lossy(&letters)
}

/// A narrow letter is the lower half of a wide one.
fn units(bytes: &[u8], is_wide: bool) -> Vec<u16> {
    if is_wide {
        let pairs = bytes.as_chunks::<2>().0.iter();
        pairs.map(|pair| u16::from_le_bytes(*pair)).collect()
    } else {
        bytes.iter().map(|byte| u16::from(*byte)).collect()
    }
}

/// Letters of 16 bits up to the first zero.
pub fn wide_text(bytes: &[u8]) -> String {
    let mut letters = units(bytes, true);
    if let Some(end) = letters.iter().position(|letter| *letter == 0) {
        letters.truncate(end);
    }
    String::from_utf16_lossy(&letters)
}
