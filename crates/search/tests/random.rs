//! Random texts and queries. The same seed makes the same ones each time.

mod common;

use std::collections::BTreeSet;
use std::time::Instant;

use common::{entry, in_a_minute, index};
use depaper_search::{Hit, Language, Search, Within};

/// The numbers of the generator xorshift64.
struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % end as u64).unwrap()
    }

    fn one_of<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.below(values.len())]
    }
}

const PIECES: [&str; 74] = [
    "garden",
    "Müller",
    "請求書",
    "ม้",
    "İ",
    "ß",
    "ﬃ",
    "\u{301}",
    "\u{200b}",
    "\u{0}",
    "7",
    "12.5",
    "1e9",
    "99999999999999999999",
    "-1",
    " ",
    " ",
    " ",
    "  ",
    "\t",
    "\n",
    "\"",
    "'",
    "`",
    "(",
    ")",
    "((",
    "))",
    "[",
    "]",
    "{",
    "}",
    " to ",
    " TO ",
    "to",
    ":",
    "::",
    ",",
    ";",
    ".",
    "..",
    "*",
    "**",
    "?",
    "~",
    "~2",
    "~0",
    "^",
    "^2",
    "^-1",
    "^1e30",
    "^NaN",
    "+",
    "-",
    "!",
    "&&",
    "||",
    " AND ",
    " OR ",
    " NOT ",
    " ANDNOT ",
    " ANDMAYBE ",
    " REQUIRE ",
    "title:",
    "created:",
    "added:",
    "page_count:",
    "checksum:",
    "tag:",
    "notes:",
    "today",
    "last year",
    "2025-02-30",
    "\\",
];

#[test]
fn no_text_breaks_the_search() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let mut index = index(Some(Language::German));
    let text = |random: &mut Random, length: usize| -> String {
        (0..random.below(length))
            .map(|_| random.one_of(&PIECES))
            .collect()
    };
    let entries: Vec<_> = (1..=60)
        .map(|id| entry(id, &text(&mut random, 5), &text(&mut random, 200)))
        .collect();
    index.put(entries.iter().cloned());
    let start = Instant::now();
    let (mut found, mut refused) = (0, 0);
    for _ in 0..1200 {
        let query = text(&mut random, 14);
        index.is_tolerant = false;
        let exact = index.read(&query).map(|search| index.hits(&search));
        index.is_tolerant = true;
        match index.read(&query) {
            Ok(search) => {
                let hits = index.hits(&search);
                // The tolerance for typing errors only adds documents.
                let ids: BTreeSet<_> = hits.iter().map(|hit| hit.id).collect();
                let has_all = |exact: Vec<_>| exact.iter().all(|hit: &Hit| ids.contains(&hit.id));
                assert!(exact.is_ok_and(has_all), "{query}");
                assert!(
                    hits.iter()
                        .all(|hit| hit.score.is_finite() && hit.score >= 0.0),
                    "{query}"
                );
                let content = &entries[random.below(entries.len())].content;
                let passage = search.passages(in_a_minute()).unwrap().of_content(content);
                assert_eq!(
                    passage.matches("<b>").count(),
                    passage.matches("</b>").count()
                );
                found += usize::from(!hits.is_empty());
            }
            Err(problems) => {
                assert!(!problems.is_empty());
                refused += 1;
            }
        }
        let simple = Search::of_words(&query, Within::TitleAndContent);
        for hit in index.hits(&simple) {
            let entry = &entries[usize::try_from(hit.id).unwrap() - 1];
            simple
                .passages(in_a_minute())
                .unwrap()
                .of_content(&entry.content);
        }
    }
    assert!(
        found > 150 && refused > 30,
        "{found} found, {refused} refused"
    );
    assert!(start.elapsed().as_secs() < 120, "{:?}", start.elapsed());
}

#[test]
fn a_long_query_is_not_slow() {
    let mut index = index(Some(Language::English));
    index.put((1..=30).map(|id| entry(id, "title", "some words (in) a text")));
    let start = Instant::now();
    for piece in [
        "(", ")", "a ", "a* ", "*a*", "\"a ", "NOT ", "a OR ", "title:", "[", "a:b", "?", "a^2 ",
    ] {
        let query: String = piece.chars().cycle().take(4096).collect();
        if let Ok(search) = index.read(&query) {
            index.hits(&search);
        }
        index.text(&query);
    }
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

/// Compares the search with a slow and simple one.
#[test]
fn operators_do_what_they_say() {
    const WORDS: [&str; 6] = ["ant", "bee", "cat", "dog", "eel", "fox"];
    let mut random = Random(42);
    let texts: Vec<Vec<&str>> = (0..50)
        .map(|_| {
            (0..random.below(6))
                .map(|_| random.one_of(&WORDS))
                .collect()
        })
        .collect();
    let mut index = index(None);
    index.put(
        (1..)
            .zip(&texts)
            .map(|(id, words)| entry(id, "", &words.join(" "))),
    );
    for _ in 0..800 {
        let (query, expected) = tree(&mut random, &texts, 3);
        let found: BTreeSet<_> = index.query(&query).into_iter().collect();
        assert_eq!(found, expected, "{query}");
    }
}

/// A query, and the IDs of the documents that it must find.
fn tree(random: &mut Random, texts: &[Vec<&'static str>], depth: usize) -> (String, BTreeSet<i64>) {
    const WORDS: [&str; 6] = ["ant", "bee", "cat", "dog", "eel", "fox"];
    let which = |test: &dyn Fn(&[&str]) -> bool| -> BTreeSet<i64> {
        (1..)
            .zip(texts)
            .filter(|(_, words)| test(words))
            .map(|(id, _)| id)
            .collect()
    };
    if depth == 0 || random.below(4) == 0 {
        let (one, other) = (random.one_of(&WORDS), random.one_of(&WORDS));
        return match random.below(4) {
            0 => {
                let found = which(&|words| words.windows(2).any(|pair| pair == [one, other]));
                (format!("\"{one} {other}\""), found)
            }
            1 => {
                let end = &one[1..];
                (
                    format!("*{end}"),
                    which(&|words| words.iter().any(|word| word.ends_with(end))),
                )
            }
            _ => (one.into(), which(&|words| words.contains(&one))),
        };
    }
    let (one, of_one) = tree(random, texts, depth - 1);
    let (other, of_other) = tree(random, texts, depth - 1);
    match random.below(6) {
        0 => (format!("({one} AND {other})"), &of_one & &of_other),
        1 => (format!("({one} {other})"), &of_one & &of_other),
        2 => (format!("({one} OR {other})"), &of_one | &of_other),
        3 => (format!("({one} ANDNOT {other})"), &of_one - &of_other),
        4 => (format!("({one} ANDMAYBE {other})"), of_one),
        _ => (format!("({one} AND NOT {other})"), &of_one - &of_other),
    }
}
