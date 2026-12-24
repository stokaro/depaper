//! A set of documents, by their position in the index.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Bits(Vec<u64>);

impl Bits {
    pub fn new(size: usize) -> Self {
        Self(vec![0; size.div_ceil(64)])
    }

    pub fn insert(&mut self, position: usize) {
        self.0[position / 64] |= 1 << (position % 64);
    }

    pub fn contains(&self, position: usize) -> bool {
        self.0[position / 64] & (1 << (position % 64)) != 0
    }

    pub fn len(&self) -> usize {
        self.0.iter().map(|word| word.count_ones() as usize).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|word| *word == 0)
    }

    pub fn keep(&mut self, others: &Self) {
        for (word, other) in self.0.iter_mut().zip(&others.0) {
            *word &= other;
        }
    }

    pub fn add(&mut self, others: &Self) {
        for (word, other) in self.0.iter_mut().zip(&others.0) {
            *word |= other;
        }
    }

    pub fn remove(&mut self, others: &Self) {
        for (word, other) in self.0.iter_mut().zip(&others.0) {
            *word &= !other;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = usize> {
        self.between(0, 64 * self.0.len())
    }

    /// The positions from `start` up to the one before `end`.
    pub fn between(&self, start: usize, end: usize) -> impl Iterator<Item = usize> {
        let words = self.0.iter().enumerate().skip(start / 64);
        let positions = words.flat_map(|(position, word)| {
            let mut rest = *word;
            std::iter::from_fn(move || {
                let bit = (rest != 0).then(|| rest.trailing_zeros() as usize)?;
                rest &= rest - 1;
                Some(position * 64 + bit)
            })
        });
        let positions = positions.skip_while(move |position| *position < start);
        positions.take_while(move |position| *position < end)
    }
}

#[cfg(test)]
mod tests {
    use super::Bits;

    #[test]
    fn sets_combine() {
        let set = |positions: &[usize]| {
            let mut bits = Bits::new(130);
            positions.iter().for_each(|position| bits.insert(*position));
            bits
        };
        let one = set(&[0, 63, 64, 129]);
        assert_eq!(one.iter().collect::<Vec<_>>(), [0, 63, 64, 129]);
        assert_eq!(
            (one.len(), one.contains(64), one.contains(65)),
            (4, true, false)
        );
        let between = |start, end| one.between(start, end).collect::<Vec<_>>();
        assert_eq!(between(63, 129), [63, 64]);
        assert!(between(1, 63).is_empty());
        assert_eq!(between(65, 130), [129]);
        let other = set(&[1, 64]);
        let mut both = one.clone();
        both.keep(&other);
        assert_eq!(both, set(&[64]));
        both.add(&other);
        assert_eq!(both, other);
        both.remove(&other);
        assert!(both.is_empty());
    }
}
