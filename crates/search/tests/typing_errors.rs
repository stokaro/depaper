//! Words with a small typing error.

mod common;

use std::time::Instant;

use common::{TestIndex, entry, index};
use depaper_search::{Entry, Language, Named, Search, Within};

fn tolerant(entries: impl IntoIterator<Item = Entry>) -> TestIndex {
    let mut index = index(Some(Language::English));
    index.is_tolerant = true;
    index.put(entries);
    index
}

fn archive() -> TestIndex {
    tolerant([
        entry(1, "Letter", "This invoice is from the water works"),
        entry(2, "Invoice", "Nothing else"),
        Entry {
            correspondent: Some(1),
            document_type: Some(1),
            tags: vec![1],
            ..entry(3, "Plants", "A zebra beside the quick brown fox")
        },
        Entry {
            notes: vec![("invoice of a zebra".into(), Some(1))],
            original_name: Some("zebra.txt".into()),
            ..entry(4, "Other", "東京都の報告書です")
        },
    ])
}

fn sorted(mut ids: Vec<i64>) -> Vec<i64> {
    ids.sort_unstable();
    ids
}

#[test]
fn one_change_is_allowed() {
    let index = archive();
    for (query, expected) in [
        // One letter less, more, different, and two swapped neighbors.
        ("zbra", &[3][..]),
        ("zebbra", &[3]),
        ("zebre", &[3]),
        ("xebra", &[3]),
        ("ezbra", &[3]),
        ("zerba", &[3]),
        ("zexxa", &[]),
        ("bzear", &[]),
        // The word can go on behind it.
        ("zeb", &[3]),
        ("zrb", &[3]),
        ("zebraaa", &[]),
        // The comparison uses the base form, and no field but the usual ones.
        ("invoces", &[1, 2, 3]),
        ("title:invoce", &[2]),
        ("content:invoce", &[1]),
        ("type:invoce", &[3]),
        ("correspondent:gaden", &[3]),
        ("tag:tex", &[3]),
        ("notes:zebre", &[]),
        ("notes:zebra", &[4]),
        ("original_filename:zebre", &[]),
        // Phrases, also with places between the words.
        ("\"quikc brown\"", &[3]),
        ("\"quick brwn\"", &[3]),
        ("\"brown quikc\"", &[]),
        ("\"quikc fox\"", &[]),
        ("\"quikc fxo\"~2", &[3]),
        ("correspondent:\"gardn clbu\"", &[3]),
        ("tag:\"tax 2052\"", &[3]),
        // Operators around a word.
        ("zebre fxo", &[3]),
        ("zebre OR title:invoce", &[2, 3]),
        ("fox REQUIRE zebre", &[3]),
        ("(zebre)^2", &[3]),
        // One letter alone, patterns and Asian letters are exact.
        ("z", &[]),
        ("xebra*", &[]),
        ("*ebre", &[]),
        ("東北", &[]),
        ("東京", &[4]),
    ] {
        assert_eq!(sorted(index.query(query)), expected, "{query}");
    }
}

#[test]
fn nothing_is_excluded_by_mistake() {
    let index = archive();
    assert_eq!(sorted(index.query("NOT invoce")), [1, 2, 3, 4]);
    assert_eq!(index.query("NOT invoice"), [4]);
    assert_eq!(sorted(index.query("zebre OR (NOT invoce)")), [1, 2, 3, 4]);
    assert_eq!(index.query("fox NOT zebre"), [3]);
    assert_eq!(index.query("fox NOT (zebre OR \"quick brwn\")"), [3]);
}

#[test]
fn without_the_setting_words_are_exact() {
    let mut index = archive();
    index.is_tolerant = false;
    for query in ["zebre", "zeb", "invoces", "\"quick brwn\"", "tag:tex"] {
        assert!(index.query(query).is_empty(), "{query}");
    }
}

#[test]
fn the_simple_search_stays_exact() {
    let index = archive();
    assert!(index.text("invoce").is_empty());
    assert!(index.simple("invoce", Within::Title).is_empty());
}

#[test]
fn exact_matches_come_first() {
    // Almost all documents have the word, so an exact match is worth little.
    let exact = (1..40).map(|id| entry(id, "Letter", "one invoice among many other words"));
    let near = [
        entry(40, "Letter", "invoces invoces invoces"),
        entry(41, "Invoces", ""),
    ];
    let index = tolerant(exact.chain(near));
    let found = index.query("invoice");
    assert_eq!(found.len(), 41);
    // A near miss in the title is better than others.
    assert_eq!(found[39..], [41, 40]);

    let hits = index.hits(&index.read("invoice").unwrap());
    assert!(hits[38].score > hits[39].score && hits[40].score > 0.0);
    // The other way round, these two are the exact ones.
    assert_eq!(index.query("invoces")[..2], [41, 40]);
}

#[test]
fn an_exact_phrase_comes_first() {
    let index = tolerant([
        entry(1, "Near", "the quikc brown fox and the quikc brown fox"),
        entry(
            2,
            "Exact",
            "a very long text about many things and the quick brown fox",
        ),
    ]);
    assert_eq!(index.query("\"quick brown\""), [2, 1]);
    assert_eq!(index.query("\"quikc brown\""), [1, 2]);
}

#[test]
fn a_document_with_all_words_comes_before_others() {
    let others = (10..60).map(|id| entry(id, "Other", "nothing to see here at all"));
    let bills = (60..90).map(|id| entry(id, "Bills", "invoice"));
    let long = format!("electricity invoice {}", "and many other words ".repeat(60));
    let index = tolerant(others.chain(bills).chain([
        entry(1, "Exact", &long),
        entry(2, "Near", "electricity electricity electricity invoces"),
    ]));
    for query in [
        "electricity invoice",
        "electricity AND invoice",
        "(electricity invoice)^0",
        "electricity REQUIRE invoice",
    ] {
        let hits = index.hits(&index.read(query).unwrap());
        assert_eq!(hits[0].id, 1, "{query}");
        assert!(hits[0].score > hits[1].score, "{query}: {hits:?}");
        assert!(hits[0].relation > hits[1].relation, "{query}: {hits:?}");
    }
}

/// Numbers that look like random ones.
struct Numbers(usize);

impl Numbers {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0 * 1_103_515_245 % 2_147_483_647;
        self.0 % end
    }

    fn text(&mut self, words: &[&str], count: usize) -> String {
        let words = (0..count).map(|_| words[self.below(words.len())]);
        words.collect::<Vec<_>>().join(" ")
    }
}

#[test]
fn no_near_document_comes_before_an_exact_one() {
    let words = [
        "water", "watre", "wate", "bill", "bil", "blil", "zebra", "zebre", "fox", "fax",
    ];
    let mut numbers = Numbers(7);
    let entries = (1..=200).map(|id| {
        let title = numbers.text(&words, 1);
        let count = 1 + numbers.below(12);
        entry(id, &title, &numbers.text(&words, count))
    });
    let mut index = tolerant(entries.collect::<Vec<_>>());
    let mut mixed = 0;
    for _ in 0..300 {
        let mut query = numbers.text(&words, 1);
        for _ in 0..1 + numbers.below(3) {
            let operators = [
                "",
                "AND",
                "OR",
                "ANDMAYBE",
                "REQUIRE",
                "NOT",
                "OR title:x OR",
            ];
            let operator = operators[numbers.below(operators.len())];
            let count = 1 + numbers.below(2);
            let next = numbers.text(&words, count);
            let boost = ["", "^0", "^5"][numbers.below(3)];
            query = format!("({query}) {operator} \"{next}\"{boost}");
        }
        index.is_tolerant = false;
        let exact = index.query(&query);
        index.is_tolerant = true;
        let hits = index.hits(&index.read(&query).unwrap());
        let (first, others) = hits.split_at(exact.len());
        assert!(first.iter().all(|hit| exact.contains(&hit.id)), "{query}");
        if let ([.., last], [next, ..]) = (first, others) {
            mixed += 1;
            assert!(last.score > next.score, "{query}");
            assert!(last.relation >= next.relation, "{query}");
        }
    }
    assert!(mixed > 100, "{mixed}");
}

/// Names of two letters: aa, ab and so on.
fn two_letters(number: usize) -> String {
    let letter = |number: usize| char::from(b"abcdefghijklmnopqrstuvwxyz"[number % 26]);
    format!("{}{}", letter(number / 26), letter(number))
}

/// A phrase looks at a limited number of words. If the ones of hidden documents
/// counted, a user could test whether such a document has a word.
#[test]
fn a_phrase_tells_nothing_about_hidden_documents() {
    let own: Vec<_> = (0..511)
        .map(|number| format!("kvartz{number:03}"))
        .collect();
    let numbers: Vec<_> = (0..600)
        .map(|number| format!("inv{}", two_letters(number)))
        .collect();
    let numbers = numbers.join(" ");
    for (hidden, is_apart) in [
        ("nothing here", false),
        ("a letter about kvartz", false),
        ("a letter about kvatz", true),
        (&*numbers, false),
        (&*numbers, true),
    ] {
        let mut index = tolerant([
            entry(1, "Own", &own.join(" ")),
            entry(2, "Marker", "kvartz999x marker"),
            entry(3, "Mine", "the invoicing number"),
        ]);
        if is_apart {
            // In a part of the index of its own.
            index.put([entry(9, "Hidden", hidden)]);
        } else {
            index = tolerant([
                entry(1, "Own", &own.join(" ")),
                entry(2, "Marker", "kvartz999x marker"),
                entry(3, "Mine", "the invoicing number"),
                entry(9, "Hidden", hidden),
            ]);
        }
        for (query, expected) in [("\"kvartz marker\"", 2), ("\"inv number\"", 3)] {
            let hits = index.among(&index.read(query).unwrap(), &[1, 2, 3]);
            let ids: Vec<_> = hits.iter().map(|hit| hit.id).collect();
            assert_eq!(ids, [expected], "{query} {is_apart} {}", &hidden[..12]);
        }
    }
}

/// Scores and relations too are the same as in an index without all documents
/// that the user cannot see, and without what somebody changed or deleted.
#[test]
fn other_documents_change_no_number() {
    let near = |number: usize| format!("kvartz{}", two_letters(number));
    let visible: Vec<_> = (0..620)
        .map(|number| {
            let id = i64::try_from(number).unwrap() + 1;
            let many = "kvartz marker ".repeat(usize::from(number % 90 == 0));
            let text = format!("{many}{} marker letter{}", near(number), number % 7);
            entry(id, &near(number * 7 % 676), &text)
        })
        .collect();
    let seen: Vec<_> = visible.iter().map(|entry| entry.id).collect();
    let alone = tolerant(visible.iter().cloned());

    let mut among_others = tolerant([]);
    for (number, part) in (0..).zip(visible.chunks(70)) {
        // An older state of these documents, with words that are gone now.
        among_others.put(
            part.iter()
                .map(|one| entry(one.id, "kvartz", "kvatz marker letters")),
        );
        among_others.put(part.iter().cloned());
        let hidden = |id: i64| Entry {
            tags: vec![1],
            ..entry(
                1000 + 100 * number + id,
                "kvartz marker",
                "kvartz kvart marker lette",
            )
        };
        among_others.put((0..40).map(hidden));
        for id in 0..20 {
            among_others.writer.remove(1000 + 100 * number + id);
        }
        among_others.writer.commit().unwrap();
        among_others.writer.tidy().unwrap();
    }
    for query in [
        "kvartz",
        "kvarzt",
        "\"kvartz marker\"",
        "\"kvarzt markre\"~3",
        "kvartz OR lettre1",
        "kvartz lettre1 ANDMAYBE marker",
        "title:\"kvartz\" OR \"markr lettre1\"",
        "(kvartz markre) NOT letter2",
        "kvartz tag:tax",
    ] {
        let search = alone.read(query).unwrap();
        let expected = alone.among(&search, &seen);
        let found = among_others.among(&search, &seen);
        assert_eq!(found, expected, "{query}");
        assert_eq!(found.is_empty(), query.contains("tag:"), "{query}");
    }
}

/// How the documents are spread over the files of the index depends on all of
/// them, so it must not count either.
#[test]
fn the_limit_of_a_phrase_is_for_the_whole_index() {
    let near = |number: usize| format!("kvartz{}", two_letters(number));
    let texts = (0..620).map(|number| {
        let id = i64::try_from(number).unwrap() + 1;
        entry(id, "", &format!("{} marker", near(number)))
    });
    let texts: Vec<_> = texts.collect();
    let query = "\"kvartz marker\"";
    // Without word forms, because they would make some of the words shorter.
    let tolerant = || {
        let mut index = index(None);
        index.is_tolerant = true;
        index
    };
    let mut together = tolerant();
    together.put(texts.iter().cloned());
    let found = sorted(together.query(query));
    // The nearest ones are the shortest, and the first ones in the alphabet.
    assert_eq!(found, (1..=512).collect::<Vec<_>>());
    let mut apart = tolerant();
    for part in texts.rchunks(100) {
        apart.put(part.iter().cloned());
    }
    assert_eq!(sorted(apart.query(query)), found);
}

#[test]
fn a_weak_match_has_a_relation_to_the_best_one() {
    let others = (10..60).map(|id| entry(id, "Other", "nothing to see"));
    let index = tolerant(others.chain([
        entry(1, "Lantern", "a lantern and another lantern"),
        entry(
            2,
            "Letter",
            "a long letter about many things and one lantern",
        ),
        entry(3, "Lantren", "nothing"),
    ]));
    let hits = index.hits(&index.read("lantern").unwrap());
    let relations: Vec<_> = hits.iter().map(|hit| (hit.id, hit.relation)).collect();
    let [(1, best), (2, weak), (3, near)] = relations[..] else {
        panic!("{relations:?}");
    };
    assert_eq!(best, 1.0);
    assert!(weak > 0.3 && weak < 0.5, "{weak}");
    assert!(near > 0.2 && near < weak, "{near}");
    // Alone, a near miss is the best that there is.
    let hits = index.hits(&index.read("lantrn").unwrap());
    assert!(hits.iter().all(|hit| hit.relation > 0.95), "{hits:?}");
    // The simple search has only a few different scores.
    let hits = index.hits(&Search::of_words("lantern", Within::TitleAndContent));
    assert!(hits.len() == 2 && hits[1].relation > 0.6, "{hits:?}");
}

#[test]
fn a_name_and_a_text_have_the_same_rule() {
    // All words of up to four letters out of three.
    let mut words = vec![String::new()];
    for start in 0..40 {
        for letter in ['a', 'b', 'ü'] {
            words.push(format!("{}{letter}", words[start]));
        }
    }
    let mut index = index(None);
    index.is_tolerant = true;
    let names = (0..).zip(words.iter().cloned());
    index
        .names
        .add(Named::Tag, names.map(|(id, name)| (id + 100, name)));
    let entries = (0..).zip(&words).map(|(id, word)| Entry {
        tags: vec![id + 100],
        ..entry(id, "", word)
    });
    index.put(entries);
    for word in &words[1..] {
        let of_text = sorted(index.query(&format!("content:{word}")));
        let of_names = sorted(index.query(&format!("tag:{word}")));
        assert_eq!(of_text, of_names, "{word}");
        assert!(!of_text.is_empty(), "{word}");
    }

    // The same for phrases, with a text of a few words for each document.
    let mut number = 7_usize;
    let mut text = |count: usize| {
        let words = (0..count).map(|_| {
            number = number * 1_103_515_245 % 2_147_483_647;
            &*words[1 + number % (words.len() - 1)]
        });
        words.collect::<Vec<_>>().join(" ")
    };
    let texts: Vec<_> = (1000..1100).map(|id| (id, text(6))).collect();
    index.names.add(Named::Tag, texts.iter().cloned());
    let entries = texts.iter().map(|(id, text)| Entry {
        tags: vec![*id],
        ..entry(*id, "", text)
    });
    index.put(entries);
    let mut found = 0;
    for count in [2, 3].repeat(60) {
        let phrase = text(count);
        for reach in 1..4 {
            let of_text = sorted(index.query(&format!("content:\"{phrase}\"~{reach}")));
            let of_names = sorted(index.query(&format!("tag:\"{phrase}\"~{reach}")));
            assert_eq!(of_text, of_names, "{phrase} {reach}");
            found += of_text.len();
        }
    }
    assert!(found > 100, "{found}");
}

#[test]
fn a_passage_shows_what_was_found() {
    let index = archive();
    let passage = |query: &str, text: &str| {
        let search = index.read(query).unwrap();
        let passages = search.passages(common::in_a_minute()).unwrap();
        (passages.of_content(text), passages.of_notes(text))
    };
    let (content, notes) = passage("zebre", "A zebra and a horse");
    assert_eq!(content, "A <b>zebra</b> and a horse");
    // Notes are not tolerant, so they are no reason either.
    assert_eq!(notes, "");
    let (content, _) = passage("\"quikc brown\"", "The quick brown fox");
    assert_eq!(content, "The <b>quick</b> <b>brown</b> fox");
    // Beside the right word, others would only distract.
    let (content, _) = passage("the", "He took them to the theater");
    assert_eq!(content, "He took them to <b>the</b> theater");
}

#[test]
fn many_near_words_need_little_time() {
    // Each word of the query is near to thousands of words in the index.
    let letters: Vec<_> = ('a'..='z').collect();
    let mut words = letters.iter().flat_map(|one| {
        let letters = &letters;
        letters.iter().flat_map(move |two| {
            letters
                .iter()
                .map(move |three| format!("{one}{two}{three}{one}{three}{two} "))
        })
    });
    let entries = (1..=100).map(|id| {
        let text: String = words.by_ref().take(175).collect();
        entry(id, "Words", &format!("{text} the quick brown fox"))
    });
    let index = tolerant(entries.collect::<Vec<_>>());
    let start = Instant::now();
    assert_eq!(index.query("\"th quick\"").len(), 100);
    assert_eq!(index.query("\"quick brwon\"").len(), 100);
    let words = "ab ".repeat(1300);
    index.query(&words);
    index.query(&format!("\"{words}\""));
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}
