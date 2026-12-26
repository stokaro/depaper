//! The pictures that another page could have too.

use std::collections::HashMap;
use std::hash::Hash;

/// How many bytes the known pictures have at most.
const MOST_BYTES: usize = 16 << 20;

/// `krilla` stores the same bytes once, also when they come again much later. So this
/// saves only the time to make them again, and it can forget.
pub struct Known<K, V> {
    pictures: HashMap<K, V>,
    bytes: usize,
}

impl<K, V> Default for Known<K, V> {
    fn default() -> Self {
        Self {
            pictures: HashMap::new(),
            bytes: 0,
        }
    }
}

impl<K: Eq + Hash, V: Clone> Known<K, V> {
    pub fn get(&self, key: &K) -> Option<V> {
        self.pictures.get(key).cloned()
    }

    pub fn add(&mut self, key: K, picture: V, bytes: usize) {
        self.bytes += bytes;
        if self.bytes > MOST_BYTES {
            self.pictures.clear();
            self.bytes = bytes;
        }
        self.pictures.insert(key, picture);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_forgets_before_it_has_too_much() {
        let mut known = Known::default();
        for key in 0..4 {
            known.add(key, key, MOST_BYTES / 4);
        }
        assert_eq!((known.get(&0), known.get(&3)), (Some(0), Some(3)));
        known.add(4, 4, 1);
        assert_eq!((known.get(&0), known.get(&4)), (None, Some(4)));
        // One that is too large alone is kept until the next one comes.
        known.add(5, 5, 2 * MOST_BYTES);
        assert_eq!((known.get(&4), known.get(&5)), (None, Some(5)));
    }
}
