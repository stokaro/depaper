//! What the learner sees of a text: which words it has, and how much each one says.

use depaper_search::{Language, for_each_word};

/// Each word gets one of these numbers. Two words can share one, and with a million of them
/// that does no harm. So no word is in the memory or in the model.
pub(crate) const BITS: u32 = 20;
pub(crate) const FEATURES: usize = 1 << BITS;

/// The same number on every computer and in every version, because the model has it.
fn number(word: &str) -> u32 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in word.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash ^= hash >> 29;
    u32::try_from(hash.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (64 - BITS)).unwrap_or(0)
}

/// The words at the beginning of a text by their numbers, and how often each one is there.
pub(crate) fn count_words(
    text: &str,
    characters: usize,
    language: Option<Language>,
) -> Vec<(u32, u32)> {
    let end = text.char_indices().nth(characters);
    let beginning = &text[..end.map_or(text.len(), |(end, _)| end)];
    let mut numbers = Vec::new();
    for_each_word(language, beginning, |word| {
        // Single letters are mostly errors of the text recognition.
        if word.chars().nth(1).is_some() {
            numbers.push(number(word));
        }
    });
    numbers.sort_unstable();
    let mut counts: Vec<(u32, u32)> = Vec::new();
    for number in numbers {
        match counts.last_mut() {
            Some((last, count)) if *last == number => *count += 1,
            _ => counts.push((number, 1)),
        }
    }
    counts
}

/// How much each word of a text says. Rare words say more than frequent ones, and the second
/// time, a word says less than the first. Only the words that say most are kept, and every
/// text has the length 1.
#[expect(clippy::cast_precision_loss, reason = "a text has few words")]
pub(crate) fn weigh(
    counts: impl IntoIterator<Item = (u32, u32)>,
    rarity: impl Fn(u32) -> f32,
    most: usize,
) -> Vec<(u32, f32)> {
    let weights = counts.into_iter().map(|(word, count)| {
        let weight = (1.0 + (count as f32).ln()) * rarity(word);
        (word, weight)
    });
    let mut words: Vec<_> = weights.filter(|(_, weight)| *weight > 0.0).collect();
    if words.len() > most {
        let by_weight = |a: &(u32, f32), b: &(u32, f32)| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0));
        words.select_nth_unstable_by(most, by_weight);
        words.truncate(most);
        words.sort_unstable_by_key(|(word, _)| *word);
    }
    let length = words.iter().map(|(_, weight)| weight * weight).sum::<f32>();
    let length = length.sqrt();
    for (_, weight) in &mut words {
        *weight /= length;
    }
    words
}
