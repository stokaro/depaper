//! Pictures of fax machines with the compression group 3, after the standard
//! ITU-T T.4. The tables of the codes come from the crate `fax`.
//!
//! A line of a fax can be damaged on the way through the telephone network. The
//! standard has marks between the lines, so that the next one is good again.

use std::cell::Cell;
use std::convert::Infallible;
use std::io::{self, Read};
use std::rc::Rc;

use fax::maps::{Mode, black, mode, white};
use fax::{BitReader, Color};

/// So many zeros and a one are the mark between two lines. More zeros can stand
/// before it, and no code begins with so many.
const MARK: usize = 11;

/// How the lines follow each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lines {
    /// A mark is before each line. With `is_two_dimensional`, a bit after it
    /// says whether the line depends on the one above.
    Marked { is_two_dimensional: bool },
    /// Each line begins at a multiple of so many bits, without a mark.
    Aligned(usize),
}

/// How many lines could not be read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Damage {
    /// The line above stands in their place.
    pub spoiled: u32,
    /// The data ended before them. They are white.
    pub missing: u32,
}

/// Reads as the pixels of the lines. A black pixel is a bit with the value 1.
pub struct Fax<'a> {
    bits: Bits<'a>,
    lines: Lines,
    width: u32,
    left: u32,
    /// Where the color changes in the last good line, first to black.
    line: Vec<u32>,
    has_line: bool,
    is_over: bool,
    /// After a spoiled line, only one that does not depend on it is good.
    waits: bool,
    row: Vec<u8>,
    read: usize,
    damage: Rc<Cell<Damage>>,
}

enum Problem {
    Spoiled,
    End,
}

impl<'a> Fax<'a> {
    /// `is_reversed` says that the first pixel is in the lowest bit of a byte.
    pub fn new(
        data: &'a [u8],
        is_reversed: bool,
        lines: Lines,
        (width, height): (u32, u32),
        damage: Rc<Cell<Damage>>,
    ) -> Self {
        Self {
            bits: Bits {
                data,
                is_reversed,
                at: 0,
            },
            lines,
            width,
            left: height,
            line: Vec::new(),
            has_line: false,
            is_over: false,
            waits: false,
            row: Vec::new(),
            read: 0,
            damage,
        }
    }

    fn next_row(&mut self) {
        let mut damage = self.damage.get();
        if !self.is_over {
            match self.next_line() {
                Ok(line) => {
                    self.line = line;
                    self.has_line = true;
                }
                Err(Problem::Spoiled) => damage.spoiled += 1,
                Err(Problem::End) => {
                    self.is_over = true;
                    self.line.clear();
                }
            }
        }
        if self.is_over {
            damage.missing += 1;
        }
        self.damage.set(damage);
        self.row.clear();
        self.row.resize(self.width.div_ceil(8) as usize, 0);
        self.read = 0;
        for black in self.line.chunks(2) {
            blacken(
                &mut self.row,
                black[0],
                *black.get(1).unwrap_or(&self.width),
            );
        }
    }

    fn next_line(&mut self) -> Result<Vec<u32>, Problem> {
        let is_two_dimensional = match self.lines {
            Lines::Aligned(bits) => {
                self.bits.at = self.bits.at.next_multiple_of(bits);
                None
            }
            Lines::Marked { is_two_dimensional } => {
                let mut marks = 0;
                let mut depends = false;
                while let Some(line) = self.bits.mark() {
                    self.bits.at = line;
                    if is_two_dimensional {
                        depends = self.bits.take(1) == 0;
                    }
                    marks += 1;
                }
                // Several marks without a line between them are the end.
                if marks > 1 && self.has_line {
                    return Err(Problem::End);
                }
                Some(depends)
            }
        };
        // Every line has a one. Zeros can fill the end of the data.
        if self.bits.next_one(self.bits.at).is_none() {
            return Err(Problem::End);
        }
        let start = self.bits.at;
        let depends = is_two_dimensional == Some(true);
        let line = if !depends {
            self.line_alone()
        } else if self.waits {
            None
        } else {
            self.line_after_another()
        };
        self.waits = line.is_none();
        line.ok_or_else(|| match self.lines {
            Lines::Marked { .. } => {
                self.bits.at = self.bits.next_mark(start);
                Problem::Spoiled
            }
            // Nothing says where the next line is.
            Lines::Aligned(_) => Problem::End,
        })
    }

    /// The lengths of white and black pieces in turn.
    fn line_alone(&mut self) -> Option<Vec<u32>> {
        let is_marked = matches!(self.lines, Lines::Marked { .. });
        let mut line = Line::default();
        while line.end < self.width {
            // Some programs leave out the white end of a line.
            if is_marked && self.bits.look(MARK) == 0 {
                break;
            }
            let length = self.length(line.color())?;
            line.change(line.end.checked_add(length)?, self.width)?;
        }
        Some(line.changes)
    }

    /// The differences to the line above.
    fn line_after_another(&mut self) -> Option<Vec<u32>> {
        let mut line = Line::default();
        while line.end < self.width {
            // The first change above that is to the right and goes to the other
            // color, and the one after it.
            let mut above = match line.has_begun {
                true => self.line.partition_point(|change| *change <= line.end),
                false => 0,
            };
            above += usize::from(above % 2 != line.changes.len() % 2);
            let change = |index| *self.line.get(index).unwrap_or(&self.width);
            match mode::decode(&mut self.bits)? {
                Mode::Pass => {
                    line.end = change(above + 1);
                    line.has_begun = true;
                }
                Mode::Vertical(distance) => {
                    let place = change(above).checked_add_signed(distance.into())?;
                    line.change(place, self.width)?;
                }
                Mode::Horizontal => {
                    for _ in 0..2 {
                        let length = self.length(line.color())?;
                        line.change(line.end.checked_add(length)?, self.width)?;
                    }
                }
                Mode::Extension | Mode::EOF => return None,
            }
        }
        Some(line.changes)
    }

    fn length(&mut self, color: Color) -> Option<u32> {
        let mut sum = 0_u32;
        loop {
            let part = match color {
                Color::White => white::decode(&mut self.bits)?,
                Color::Black => black::decode(&mut self.bits)?,
            };
            sum = sum.checked_add(part.into())?;
            if sum > self.width {
                return None;
            }
            if part < 64 {
                return Some(sum);
            }
        }
    }
}

impl Read for Fax<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.read == self.row.len() {
            if self.left == 0 {
                return Ok(0);
            }
            self.left -= 1;
            self.next_row();
        }
        let count = (&self.row[self.read..]).read(buffer)?;
        self.read += count;
        Ok(count)
    }
}

/// A line while it is read.
#[derive(Default)]
struct Line {
    changes: Vec<u32>,
    end: u32,
    has_begun: bool,
}

impl Line {
    fn color(&self) -> Color {
        if self.changes.len().is_multiple_of(2) {
            Color::White
        } else {
            Color::Black
        }
    }

    fn change(&mut self, place: u32, width: u32) -> Option<()> {
        if place < self.end || place > width {
            return None;
        }
        // A piece without a length joins its neighbors.
        if self.changes.last() == Some(&place) {
            self.changes.pop();
        } else {
            self.changes.push(place);
        }
        self.end = place;
        self.has_begun = true;
        Some(())
    }
}

fn blacken(row: &mut [u8], start: u32, end: u32) {
    let (first, last) = (start as usize / 8, end as usize / 8);
    let (head, tail) = (0xff_u8 >> (start % 8), !(0xff_u8 >> (end % 8)));
    if first == last {
        if let Some(byte) = row.get_mut(first) {
            *byte |= head & tail;
        }
        return;
    }
    row[first] |= head;
    row[first + 1..last].fill(0xff);
    if let Some(byte) = row.get_mut(last) {
        *byte |= tail;
    }
}

/// After the end of the data, all bits are 0.
struct Bits<'a> {
    data: &'a [u8],
    is_reversed: bool,
    at: usize,
}

impl Bits<'_> {
    fn byte(&self, index: usize) -> u8 {
        let byte = self.data.get(index).copied().unwrap_or(0);
        if self.is_reversed {
            byte.reverse_bits()
        } else {
            byte
        }
    }

    /// The next bits, at most 16.
    fn look(&self, count: usize) -> u32 {
        let first = self.at / 8;
        let bytes = [first, first + 1, first + 2].map(|index| self.byte(index));
        let bits = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], 0]) << (self.at % 8);
        bits >> (32 - count)
    }

    fn take(&mut self, count: usize) -> u32 {
        let bits = self.look(count);
        self.at += count;
        bits
    }

    /// The place after a mark that begins here.
    fn mark(&self) -> Option<usize> {
        let one = self.next_one(self.at)?;
        (one - self.at >= MARK).then_some(one + 1)
    }

    fn next_one(&self, from: usize) -> Option<usize> {
        let mut index = from / 8;
        let mut byte = self.byte(index) & (0xff >> (from % 8));
        while byte == 0 {
            index += 1;
            if index >= self.data.len() {
                return None;
            }
            byte = self.byte(index);
        }
        (index < self.data.len()).then(|| index * 8 + byte.leading_zeros() as usize)
    }

    /// Where the zeros of the next mark begin, or the end.
    fn next_mark(&self, mut from: usize) -> usize {
        while let Some(one) = self.next_one(from) {
            if one - from >= MARK {
                return from;
            }
            from = one + 1;
        }
        self.data.len() * 8
    }
}

impl BitReader for Bits<'_> {
    type Error = Infallible;

    fn peek(&self, bits: u8) -> Option<u16> {
        // At most 16 bits.
        Some(self.look(bits.into()) as u16)
    }

    fn consume(&mut self, bits: u8) -> Result<(), Infallible> {
        self.at += usize::from(bits);
        Ok(())
    }

    fn bits_to_byte_boundary(&self) -> u8 {
        (self.at.next_multiple_of(8) - self.at) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: u32 = 200;
    const MARKED: Lines = Lines::Marked {
        is_two_dimensional: false,
    };

    /// The bits of a code are easier to read as text.
    #[derive(Default)]
    struct Text(String);

    impl Text {
        fn mark(&mut self) -> &mut Self {
            self.0 += "000000000001";
            self
        }

        /// White and black pieces in turn, each shorter than 64 pixels.
        fn pieces(&mut self, lengths: &[u16]) -> &mut Self {
            for (index, length) in lengths.iter().enumerate() {
                let code = match index % 2 {
                    0 => white::encode(*length),
                    _ => black::encode(*length),
                };
                let code = code.unwrap();
                let width = usize::from(code.len);
                self.0 += &format!("{:0width$b}", code.data);
            }
            self
        }

        fn align(&mut self, bits: usize) -> &mut Self {
            let end = self.0.len().next_multiple_of(bits);
            self.0 += &"0".repeat(end - self.0.len());
            self
        }

        fn bytes(&mut self) -> Vec<u8> {
            self.align(8);
            let bytes = self.0.as_bytes().chunks(8);
            let byte = |bits: &[u8]| u8::from_str_radix(str::from_utf8(bits).unwrap(), 2).unwrap();
            bytes.map(byte).collect()
        }
    }

    /// The places of the black pieces in each line.
    fn read(data: &[u8], lines: Lines, height: u32) -> (Vec<Vec<(usize, usize)>>, Damage) {
        let damage = Rc::default();
        let mut fax = Fax::new(data, false, lines, (WIDTH, height), Rc::clone(&damage));
        let mut pixels = Vec::new();
        fax.read_to_end(&mut pixels).unwrap();
        let row = WIDTH.div_ceil(8) as usize;
        assert_eq!(pixels.len(), row * height as usize);
        let is_black = |row: &[u8], x: usize| row[x / 8] & (0x80 >> (x % 8)) != 0;
        let pieces = |row: &[u8]| {
            let black = (0..WIDTH as usize).filter(|x| is_black(row, *x));
            let mut pieces: Vec<(usize, usize)> = Vec::new();
            for x in black {
                match pieces.last_mut() {
                    Some(last) if last.1 == x => last.1 += 1,
                    _ => pieces.push((x, x + 1)),
                }
            }
            pieces
        };
        (pixels.chunks(row).map(pieces).collect(), damage.get())
    }

    const FIRST: [u16; 9] = [20, 30, 50, 10, 40, 5, 30, 14, 1];
    const SECOND: [u16; 8] = [0, 60, 60, 0, 3, 60, 10, 7];

    fn both() -> Vec<Vec<(usize, usize)>> {
        let first = vec![(20, 50), (100, 110), (150, 155), (185, 199)];
        // The piece without a length is not there.
        vec![first, vec![(0, 60), (123, 183), (193, 200)]]
    }

    #[test]
    fn lines_can_stand_with_and_without_marks() {
        let good = |text: &mut Text, lines| {
            assert_eq!(read(&text.bytes(), lines, 2), (both(), Damage::default()));
        };
        let mut text = Text::default();
        good(text.mark().pieces(&FIRST).mark().pieces(&SECOND), MARKED);
        // Without the first mark, and without any.
        let mut text = Text::default();
        good(text.pieces(&FIRST).mark().pieces(&SECOND), MARKED);
        let mut text = Text::default();
        good(text.pieces(&FIRST).pieces(&SECOND), MARKED);
        // More zeros before a mark.
        let mut text = Text::default();
        text.mark().pieces(&FIRST).0 += &"0".repeat(77);
        good(text.mark().pieces(&SECOND), MARKED);
        for bits in [8, 16] {
            let mut text = Text::default();
            text.pieces(&FIRST).align(bits).pieces(&SECOND);
            good(&mut text, Lines::Aligned(bits));
        }
    }

    #[test]
    fn a_line_can_leave_out_its_white_end() {
        let mut text = Text::default();
        text.mark().pieces(&[20, 30]).mark().pieces(&SECOND);
        let (lines, damage) = read(&text.bytes(), MARKED, 2);
        assert_eq!(lines, [vec![(20, 50)], both().remove(1)]);
        assert_eq!(damage, Damage::default());
    }

    #[test]
    fn a_spoiled_line_looks_like_the_one_above() {
        let mut text = Text::default();
        text.mark().pieces(&FIRST).mark().pieces(&[20, 31]);
        text.0 += "0000000011";
        // Too long for the picture.
        text.mark().pieces(&[60, 60, 60, 60]);
        text.mark().pieces(&SECOND);
        let (lines, damage) = read(&text.bytes(), MARKED, 4);
        let [first, second] = <[_; 2]>::try_from(both()).unwrap();
        assert_eq!(lines, [first.clone(), first.clone(), first, second]);
        assert_eq!((damage.spoiled, damage.missing), (2, 0));
    }

    /// The first line after a spoiled one that stands alone is good again.
    #[test]
    fn lines_that_depend_on_a_spoiled_one_are_not_used() {
        let two = Lines::Marked {
            is_two_dimensional: true,
        };
        // The changes are at the same places as above.
        let same = "1".repeat(2 * both()[0].len() + 1);
        let mut text = Text::default();
        text.mark().0 += "1";
        text.pieces(&FIRST).mark().0 += "0";
        text.0 += &same;
        let (lines, damage) = read(&text.bytes(), two, 2);
        assert_eq!(lines, [both().remove(0), both().remove(0)]);
        assert_eq!(damage, Damage::default());

        text.mark().0 += "10000000011";
        text.mark().0 += "0";
        text.0 += &same;
        text.mark().0 += "1";
        text.pieces(&SECOND);
        let (lines, damage) = read(&text.bytes(), two, 5);
        assert_eq!(lines[4], both()[1]);
        assert_eq!((damage.spoiled, damage.missing), (2, 0));
    }

    #[test]
    fn missing_lines_are_white() {
        let mut text = Text::default();
        text.mark().pieces(&FIRST);
        let empty = || vec![Vec::new(); 2];
        let (lines, damage) = read(&text.bytes(), MARKED, 3);
        assert_eq!(lines, [both()[..1].to_vec(), empty()].concat());
        assert_eq!((damage.spoiled, damage.missing), (0, 2));
        // Six marks say the same. What follows is not a part of the picture.
        (0..6).for_each(|_| {
            text.mark();
        });
        text.pieces(&SECOND);
        let (lines, damage) = read(&text.bytes(), MARKED, 3);
        assert_eq!(lines, [both()[..1].to_vec(), empty()].concat());
        assert_eq!((damage.spoiled, damage.missing), (0, 2));
    }

    /// Each of these could keep a careless decoder busy for minutes.
    #[test]
    fn long_streams_without_lines_end_soon() {
        let start = std::time::Instant::now();
        let zeros = vec![0; 4 << 20];
        let marks = [0, 0x10, 0x01].repeat(1 << 20);
        let ones = vec![0xff; 4 << 20];
        let two = Lines::Marked {
            is_two_dimensional: true,
        };
        for data in [&zeros, &marks, &ones] {
            for lines in [MARKED, two, Lines::Aligned(8)] {
                let damage = Rc::default();
                let mut fax = Fax::new(data, false, lines, (WIDTH, 100_000), Rc::clone(&damage));
                let size = io::copy(&mut fax, &mut io::sink()).unwrap();
                assert_eq!(size, 100_000 * 25);
            }
        }
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    }
}
