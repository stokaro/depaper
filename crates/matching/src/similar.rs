//! Rules for a similar text, for example one with mistakes of the OCR.
//!
//! The rule fits if some section of the text is similar to it by 90 percent. The section
//! has the length of the rule, and only at the ends of the text it can be shorter. The
//! measure is the number of characters that both have in the same order, twice, divided by
//! the length of both together.
//!
//! A comparison with each section takes a second for each rule and megabyte. So an index
//! says first where a section can be. The index has the places of each triple of
//! characters. A section with few mistakes has most triples of the rule, and all of them
//! nearly at the same distance.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use depaper_child::Stop;
use rustix::time::{ClockId, clock_gettime};

use crate::letters::{is_space, is_word};

/// The text without punctuation, in small letters if the case does not matter.
fn clean(text: &str, ignores_case: bool) -> String {
    let mut text = text.to_owned();
    text.retain(|character| is_word(character) || is_space(character));
    match ignores_case {
        true => text.to_lowercase(),
        false => text,
    }
}

/// Whether so many common characters are enough for these two lengths together.
fn is_enough(common: usize, lengths: usize) -> bool {
    20 * common >= 9 * lengths
}

/// How long the rules for similar texts may take together, in time of the processor. Letters
/// that come again and again in the rules and in a long text need much of it.
pub(crate) struct Patience<'a> {
    stop: &'a Stop,
    end: Duration,
    /// The end by the clock, if somebody waits.
    clock: Option<Instant>,
    /// How often nobody has looked at the clock.
    passed: u32,
}

impl<'a> Patience<'a> {
    /// The time counts from now, and only for this thread.
    pub fn new(time: Duration, clock: Option<Instant>, stop: &'a Stop) -> Self {
        let end = Self::used().saturating_add(time);
        Self {
            stop,
            end,
            clock,
            passed: 0,
        }
    }

    /// Reserve time for rules later in the list. The second pass still
    /// ends at the original deadline, including work spent in this pass.
    pub fn share(&self, time: Duration) -> Self {
        let mut part = Self::new(time, self.clock, self.stop);
        part.end = part.end.min(self.end);
        part
    }

    fn used() -> Duration {
        let time = clock_gettime(ClockId::ThreadCPUTime);
        Duration::try_from(time).unwrap_or_default()
    }

    /// It never becomes false again.
    pub fn is_over(&self) -> bool {
        self.stop.is_stopped()
            || Self::used() >= self.end
            || self.clock.is_some_and(|end| Instant::now() >= end)
    }

    /// The same for a step that needs less time than a look at the clock.
    fn ends_soon(&mut self) -> bool {
        self.passed = (self.passed + 1) % 4096;
        self.passed == 0 && self.is_over()
    }
}

#[derive(Debug)]
pub(crate) struct Similar {
    pattern: String,
    pub ignores_case: bool,
}

impl Similar {
    pub fn new(pattern: &str, ignores_case: bool) -> Self {
        Self {
            pattern: clean(pattern, ignores_case),
            ignores_case,
        }
    }
}

/// Counts the longest common subsequence of a rule with a section, character by
/// character. Each bit stands for one character of the rule.
struct Comparison {
    /// The places of each kind of character in the rule, `size` numbers for each kind.
    masks: Vec<u64>,
    size: usize,
    state: Vec<u64>,
}

impl Comparison {
    fn new(rule: &[u32], kinds: usize) -> Self {
        let size = rule.len().div_ceil(64);
        let mut masks = vec![0; kinds * size];
        for (place, kind) in rule.iter().enumerate() {
            masks[*kind as usize * size + place / 64] |= 1 << (place % 64);
        }
        Self {
            masks,
            size,
            state: vec![u64::MAX; size],
        }
    }

    fn start(&mut self) {
        self.state.fill(u64::MAX);
    }

    fn add(&mut self, kind: u32) {
        let masks = &self.masks[kind as usize * self.size..][..self.size];
        let mut carry = false;
        for (state, mask) in self.state.iter_mut().zip(masks) {
            let both = *state & mask;
            let (sum, first) = state.overflowing_add(both);
            let (sum, second) = sum.overflowing_add(u64::from(carry));
            carry = first || second;
            *state = sum | (*state - both);
        }
    }

    fn common(&self) -> usize {
        self.state
            .iter()
            .map(|part| part.count_zeros() as usize)
            .sum()
    }

    fn with(&mut self, section: &[u32]) -> usize {
        self.start();
        for kind in section {
            self.add(*kind);
        }
        self.common()
    }
}

/// A text that many rules are compared with.
#[derive(Debug)]
pub(crate) struct Index {
    /// The number of each character that the text has.
    kinds: HashMap<char, u32>,
    text: Vec<u32>,
    triples: HashMap<[u32; 3], u32>,
    /// Where the places of each triple begin in `places`.
    begins: Vec<u32>,
    places: Vec<u32>,
    /// How many triples of a rule point to each part of the text. It is empty between two
    /// rules, and stays only for its memory.
    parts: Vec<u16>,
}

impl Index {
    pub fn new(text: &str, ignores_case: bool) -> Self {
        let mut kinds = HashMap::new();
        let mut number = |character| {
            let next = u32::try_from(kinds.len()).unwrap_or(u32::MAX);
            *kinds.entry(character).or_insert(next)
        };
        let text: Vec<_> = clean(text, ignores_case).chars().map(&mut number).collect();
        let mut triples = HashMap::new();
        let mut begins = vec![0];
        let mut numbers = Vec::with_capacity(text.len());
        for triple in text.array_windows::<3>() {
            let next = u32::try_from(triples.len()).unwrap_or(u32::MAX);
            let number = *triples.entry(*triple).or_insert(next);
            if number == next {
                begins.push(0);
            }
            begins[number as usize + 1] += 1;
            numbers.push(number);
        }
        for triple in 1..begins.len() {
            begins[triple] += begins[triple - 1];
        }
        let mut next = begins.clone();
        let mut places = vec![0; numbers.len()];
        for (place, triple) in (0..).zip(numbers) {
            let next = &mut next[triple as usize];
            places[*next as usize] = place;
            *next += 1;
        }
        Self {
            kinds,
            text,
            triples,
            begins,
            places,
            parts: Vec::new(),
        }
    }

    /// Without an answer, the time was over before.
    pub fn has(&mut self, rule: &Similar, patience: &mut Patience) -> Option<bool> {
        // All characters that the text does not have are the same one.
        let unknown = u32::try_from(self.kinds.len()).unwrap_or(u32::MAX);
        let kind = |character| self.kinds.get(&character).copied().unwrap_or(unknown);
        let rule: Vec<_> = rule.pattern.chars().map(kind).collect();
        if rule.is_empty() || self.text.is_empty() {
            return Some(false);
        }
        let kinds = self.kinds.len() + 1;
        // The shorter one of the two is compared with the sections of the longer one.
        if rule.len() > self.text.len() {
            let mut short = Comparison::new(&self.text, kinds);
            let is_similar = has_at_ends(&rule, &self.text, kinds)
                || rule
                    .windows(self.text.len())
                    .any(|section| is_enough(short.with(section), 2 * section.len()));
            return Some(is_similar);
        }
        match has_at_ends(&self.text, &rule, kinds) {
            true => Some(true),
            false => self.has_inside(&rule, kinds, patience),
        }
    }

    fn has_inside(&mut self, rule: &[u32], kinds: usize, patience: &mut Patience) -> Option<bool> {
        let length = rule.len();
        // So many characters of the rule can be missing in the section, and as many others
        // can be there.
        let mistakes = length - (9 * length).div_ceil(10);
        if mistakes == 0 && length < 3 {
            let is_there = self.text.windows(length).any(|section| section == rule);
            return Some(is_there);
        }
        let mut comparison = Comparison::new(rule, kinds);
        let last = self.text.len() - length;
        for (from, to) in self.candidates(rule, mistakes, patience)? {
            for start in from..=to.min(last) {
                if patience.ends_soon() {
                    return None;
                }
                let common = comparison.with(&self.text[start..start + length]);
                if is_enough(common, 2 * length) {
                    return Some(true);
                }
            }
        }
        Some(false)
    }

    /// The first characters of all sections that can be similar enough, from one place to
    /// another. They follow each other and do not overlap.
    ///
    /// An interrupted rule must leave the counters empty for the next one.
    fn candidates(
        &mut self,
        rule: &[u32],
        mistakes: usize,
        patience: &mut Patience,
    ) -> Option<Vec<(usize, usize)>> {
        let places_of = |triple: &[u32; 3]| match self.triples.get(triple) {
            Some(number) => {
                let number = *number as usize;
                self.begins[number] as usize..self.begins[number + 1] as usize
            }
            None => 0..0,
        };
        let mut triples: Vec<_> = rule.array_windows().map(places_of).enumerate().collect();
        // A missing character takes three triples away, and one more in between takes two.
        // The rest is there. A few of the rare triples tell as much as all of them.
        let lost = 5 * mistakes;
        triples.sort_by_key(|(_, places)| places.len());
        triples.truncate(lost + 6);
        let least = u16::try_from(triples.len() - lost).unwrap_or(u16::MAX);

        // The place of a triple says where the section begins, but the mistakes can move it.
        // So each one counts for two parts of the text, and one of the parts has all of them.
        let size = (2 * mistakes + 1).next_power_of_two();
        let first_part = |offset: usize, place: u32| (place as usize + rule.len() - offset) / size;
        self.parts
            .resize((self.text.len() + rule.len()) / size + 2, 0);
        let mut found = Vec::new();
        for (offset, places) in &triples {
            if patience.is_over() {
                self.parts.clear();
                return None;
            }
            for place in &self.places[places.clone()] {
                if patience.ends_soon() {
                    self.parts.clear();
                    return None;
                }
                let part = first_part(*offset, *place);
                for part in [part, part + 1] {
                    let count = &mut self.parts[part];
                    *count = count.saturating_add(1);
                    if *count == least {
                        found.push(part);
                    }
                }
            }
        }
        for (offset, places) in &triples {
            for place in &self.places[places.clone()] {
                let part = first_part(*offset, *place);
                if patience.ends_soon() {
                    self.parts.clear();
                    return None;
                }
                self.parts[part..=part + 1].fill(0);
            }
        }

        found.sort_unstable();
        let mut candidates: Vec<(usize, usize)> = Vec::with_capacity(found.len());
        for part in found {
            let from = (part.saturating_sub(1) * size).saturating_sub(rule.len() + mistakes);
            let to = ((part + 1) * size + mistakes).saturating_sub(rule.len());
            let from = candidates
                .last()
                .map_or(from, |(_, last)| from.max(last + 1));
            if from <= to {
                candidates.push((from, to));
            }
        }
        Some(candidates)
    }
}

/// Whether the beginning or the end of the longer text is similar to the shorter one, with
/// a section that is shorter still.
fn has_at_ends(long: &[u32], short: &[u32], kinds: usize) -> bool {
    let has = |short: &[u32], section: &mut dyn Iterator<Item = u32>| {
        let mut comparison = Comparison::new(short, kinds);
        section.zip(1..short.len()).any(|(kind, length)| {
            comparison.add(kind);
            is_enough(comparison.common(), short.len() + length)
        })
    };
    let backwards: Vec<_> = short.iter().rev().copied().collect();
    has(short, &mut long.iter().copied()) || has(&backwards, &mut long.iter().rev().copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(text: &str, rule: &Similar) -> bool {
        let stop = Stop::new();
        let mut patience = Patience::new(Duration::from_hours(1), None, &stop);
        let found = Index::new(text, rule.ignores_case).has(rule, &mut patience);
        found.unwrap()
    }

    fn is_similar(text: &str, pattern: &str) -> bool {
        has(text, &Similar::new(pattern, true))
    }

    /// Without the index, and with the simple way to count.
    fn is_similar_by_hand(text: &str, pattern: &str) -> bool {
        let [text, pattern] = [text, pattern].map(|text| clean(text, true).chars().collect());
        let (long, short): (Vec<char>, Vec<char>) = match text {
            text if Vec::len(&text) < Vec::len(&pattern) => (pattern, text),
            text => (text, pattern),
        };
        let common = |section: &[char]| {
            let mut row = vec![0; short.len() + 1];
            for character in section {
                let mut before = 0;
                for place in 1..=short.len() {
                    let above = row[place];
                    row[place] = match short[place - 1] == *character {
                        true => before + 1,
                        false => above.max(row[place - 1]),
                    };
                    before = above;
                }
            }
            row[short.len()]
        };
        let is_enough = |section: &[char]| {
            let lengths = section.len() + short.len();
            section.len() + short.len() > 0 && 200 * common(section) >= 90 * lengths
        };
        let ends = 1..short.len();
        !short.is_empty()
            && (long.windows(short.len()).any(is_enough)
                || ends.clone().any(|length| is_enough(&long[..length]))
                || ends
                    .clone()
                    .any(|length| is_enough(&long[long.len() - length..])))
    }

    #[test]
    fn a_similar_text_has_ninety_percent_in_common() {
        let text = "Paid on Monday. Springf eld, Miss.\nThe half-part of it";
        for (pattern, expected) in [
            ("Springfield, Miss.", true),
            ("Springfield, Mich.", false),
            ("halfpart", true),
            ("half-part", true),
            ("half part", false),
            ("SPRINGFIELD MISS", true),
            // Shorter texts have no room for a mistake.
            ("Mondey", false),
            ("Monday", true),
            // The first letter is missing at the beginning, and the last one at the end.
            ("xPaid on M", true),
            ("rt of itx", true),
            ("...", false),
            ("", false),
        ] {
            assert_eq!(is_similar(text, pattern), expected, "{pattern}");
            assert_eq!(is_similar_by_hand(text, pattern), expected, "{pattern}");
        }
        let long = "Dear customer, thank you for the payment of the last invoice";
        assert!(is_similar("Thank you for the payment", long));
        assert!(!is_similar("Thank you for that payments", long));
        assert!(!is_similar("", "text"));
        let exact = Similar::new("Monday", false);
        assert!(has(text, &exact));
        assert!(!has(text, &Similar::new("monday", false)));
    }

    #[test]
    fn a_search_ends_when_its_time_is_over() {
        let text = "abcabacbcacb".repeat(20_000);
        let rule = Similar::new(&"abccbabacabbcacbab".repeat(10), true);
        let mut index = Index::new(&text, true);
        let stop = Stop::new();
        let start = std::time::Instant::now();
        let mut patience = Patience::new(Duration::from_millis(50), None, &stop);
        assert_eq!(index.has(&rule, &mut patience), None);
        assert!(patience.is_over());
        // The computer can be busy, and only the time of the processor counts.
        assert!(start.elapsed() < Duration::from_secs(20));
        let present = Similar::new("abcabacbcacb", true);
        let mut again = Patience::new(Duration::from_hours(1), None, &stop);
        assert_eq!(index.has(&present, &mut again), Some(true));
        stop.stop();
        let mut patience = Patience::new(Duration::from_hours(1), None, &stop);
        assert_eq!(Index::new(&text, true).has(&rule, &mut patience), None);
    }

    #[test]
    fn the_index_loses_nothing() {
        // The same numbers in each run, and no two texts alike.
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut below = |limit: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % limit as u64).unwrap()
        };
        let (mut similar, mut others) = (0, 0);
        for round in 0..400 {
            // Few letters give many places that are nearly right.
            let letters = &"etaoinsr hldu"[..3 + round % 11];
            let letters: Vec<_> = letters.chars().collect();
            let text: Vec<_> = (0..below(600))
                .map(|_| letters[below(letters.len())])
                .collect();
            let length = 1 + below(130);
            let start = below(text.len().saturating_sub(length) + 1);
            let end = (start + length).min(text.len());
            let mut pattern = text[start..end].to_vec();
            for _ in 0..below(pattern.len() / 6 + 2) {
                let place = below(pattern.len() + 1);
                match below(3) {
                    0 => pattern.insert(place, 'x'),
                    1 if place < pattern.len() => pattern[place] = letters[below(letters.len())],
                    _ if place < pattern.len() => drop(pattern.remove(place)),
                    _ => {}
                }
            }
            let [text, pattern] = [text, pattern].map(|text| text.into_iter().collect::<String>());
            let expected = is_similar_by_hand(&text, &pattern);
            assert_eq!(
                is_similar(&text, &pattern),
                expected,
                "{pattern:?} in {text:?}"
            );
            match expected {
                true => similar += 1,
                false => others += 1,
            }
        }
        assert!(similar > 50 && others > 50, "{similar} {others}");
    }
}
