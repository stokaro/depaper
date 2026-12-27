//! The texts of all documents as numbers, in little memory.

use crate::words::FEATURES;

/// The largest weight in 12 bits.
const LARGEST: f32 = 4095.0;

/// 20 bits for a number, such as a word or a document, and 12 for its weight.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Packed(u32);

impl Packed {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a weight is between 0 and 1"
    )]
    fn new(number: u32, weight: f32) -> Self {
        Self(number << 12 | (weight.clamp(0.0, 1.0) * LARGEST).round() as u32)
    }

    /// The first form, before the weight is known.
    pub fn counted(number: u32, count: u32) -> Self {
        Self(number << 12 | count.min(0xfff))
    }

    /// The number and the count of the first form.
    pub fn count(self) -> (u32, u32) {
        (self.0 >> 12, self.0 & 0xfff)
    }

    pub fn number(self) -> usize {
        (self.0 >> 12) as usize
    }

    #[expect(clippy::cast_precision_loss, reason = "it has 12 bits")]
    pub fn weight(self) -> f32 {
        (self.0 & 0xfff) as f32 / LARGEST
    }
}

/// More documents do not fit into 20 bits.
pub(crate) const MOST_DOCUMENTS: usize = 1 << 20;

fn place(place: usize) -> u32 {
    u32::try_from(place).unwrap_or(u32::MAX)
}

/// Rows of packed numbers, all in one piece.
#[derive(Debug)]
pub(crate) struct Rows {
    begins: Vec<u32>,
    all: Vec<Packed>,
    /// So many rows have their second form, and the first form of the next one begins here.
    rewritten: usize,
    next: u32,
}

impl Rows {
    pub fn new() -> Self {
        Self {
            begins: vec![0],
            all: Vec::new(),
            rewritten: 0,
            next: 0,
        }
    }

    pub fn push(&mut self, row: impl ExactSizeIterator<Item = Packed>) {
        // Usually a vector takes twice its size when it is full. This is the largest one.
        if self.all.capacity() - self.all.len() < row.len() {
            self.all.reserve_exact(self.all.len() / 8 + row.len());
        }
        self.all.extend(row);
        self.begins.push(place(self.all.len()));
    }

    /// Gives the next row its second form, which is not longer, at the place of the first
    /// one. So no memory is needed for both. The result is false if all rows have it.
    pub fn rewrite(&mut self, form: impl FnOnce(&[Packed]) -> Vec<(u32, f32)>) -> bool {
        let number = self.rewritten;
        if number == self.len() {
            return false;
        }
        let begin = self.begins[number] as usize;
        let end = self.begins[number + 1];
        let mut row = form(&self.all[self.next as usize..end as usize]);
        row.truncate((end - self.next) as usize);
        for (packed, (number, weight)) in self.all[begin..].iter_mut().zip(&row) {
            *packed = Packed::new(*number, *weight);
        }
        self.begins[number + 1] = place(begin + row.len());
        self.rewritten += 1;
        self.next = end;
        if self.rewritten == self.len() {
            self.all.truncate(begin + row.len());
            self.all.shrink_to_fit();
        }
        true
    }

    pub fn len(&self) -> usize {
        self.begins.len() - 1
    }

    pub fn row(&self, number: usize) -> &[Packed] {
        &self.all[self.begins[number] as usize..self.begins[number + 1] as usize]
    }

    /// The same numbers the other way round: for each word, the documents that have it.
    pub fn turned(&self) -> Self {
        let mut begins = vec![0; FEATURES + 1];
        for packed in &self.all {
            begins[packed.number() + 1] += 1;
        }
        for place in 1..begins.len() {
            begins[place] += begins[place - 1];
        }
        let mut next = begins.clone();
        let mut all = vec![Packed::default(); self.all.len()];
        for (number, row) in (0..).zip(0..self.len()) {
            for packed in self.row(row) {
                let next = &mut next[packed.number()];
                all[*next as usize] = Packed(number << 12 | packed.0 & 0xfff);
                *next += 1;
            }
        }
        Self {
            begins,
            all,
            rewritten: 0,
            next: 0,
        }
    }
}
