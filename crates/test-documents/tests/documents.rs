//! Checks of the documents themselves. Other tests rely on these facts.

use std::collections::{BTreeMap, BTreeSet};

use depaper_test_documents::{Document, create, names};
use sha2::{Digest, Sha256};

fn all() -> impl Iterator<Item = Document> {
    names().map(|name| create(name).expect("each name has a document"))
}

/// A test that finds an error in a document must find it again on another
/// machine. The list was written on macOS with an ARM processor, and CI runs on
/// Linux with an x86 processor.
#[test]
fn each_system_makes_the_same_bytes() {
    let made: String = all()
        .map(|document| {
            let sum = Sha256::digest(&document.content);
            let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
            format!("{sum}  {}\n", document.name)
        })
        .collect();
    let expected = include_str!("checksums.txt");
    assert!(
        made == expected,
        "The documents changed. If this was intended, replace tests/checksums.txt with:\n{made}"
    );
}

/// A new user has no scanner at hand, and no Rust to make a document. So the first steps
/// bring one along.
#[test]
fn the_scan_of_the_first_steps_is_one_of_these_documents() {
    let path = std::env::current_dir().unwrap();
    let path = path.join("../../screenshots/first-steps/scan.pdf");
    let made = create("scan-black-white.pdf").unwrap().content;
    assert!(
        std::fs::read(path).unwrap() == made,
        "copy scan-black-white.pdf to screenshots/first-steps/scan.pdf"
    );
}

#[test]
fn a_name_stands_for_one_document() {
    assert_eq!(names().collect::<BTreeSet<_>>().len(), names().count());
    assert!(create("no-such-document.pdf").is_none());
}

#[test]
fn every_document_has_the_listed_pages_and_each_word_is_inside_its_page() {
    let mut pages = catalog();
    for document in all() {
        assert_eq!(
            pages.remove(document.name),
            Some(document.pages.len()),
            "{}",
            document.name
        );
        assert!(!document.pages.is_empty(), "{}", document.name);
        for (number, page) in document.pages.iter().enumerate() {
            assert_eq!(page.words.is_empty(), page.language.is_none());
            for word in page.words.iter().chain(&page.wrong_words) {
                let inside = word.left >= 0.0
                    && word.top >= 0.0
                    && word.left < word.right
                    && word.top < word.bottom
                    && word.right <= page.width
                    && word.bottom <= page.height;
                assert!(inside, "{} page {}: {word:?}", document.name, number + 1);
            }
        }
    }
    assert!(pages.is_empty(), "unknown files {pages:?}");
}

#[test]
fn two_texts_differ_by_one_letter_in_length() {
    for (name, count) in [("text-50-letters.pdf", 50), ("text-51-letters.pdf", 51)] {
        let document = create(name).expect("the document exists");
        let words: Vec<_> = document.pages[0]
            .words
            .iter()
            .map(|word| word.text.as_str())
            .collect();
        assert_eq!(words.join(" ").chars().count(), count, "{name}");
    }
}

#[test]
fn wrong_words_are_not_on_the_page() {
    let document = create("scan-old-text.pdf").expect("the document exists");
    let page = &document.pages[0];
    assert!(!page.wrong_words.is_empty());
    for wrong in &page.wrong_words {
        let is_right = page.words.iter().any(|word| word.text == wrong.text);
        assert!(!is_right, "{wrong:?}");
    }
}

/// Adding a document also needs an expected import result and a printed date
/// (or a dash when the paper has no full date).
fn catalog() -> BTreeMap<&'static str, usize> {
    let rows = include_str!("../imports.md");
    let mut pages = BTreeMap::new();
    for row in rows.lines().filter(|line| line.starts_with("| `")) {
        let fields: Vec<_> = row.trim_matches('|').split('|').map(str::trim).collect();
        let [file, count, date, expected] = fields.as_slice() else {
            panic!("bad row {row}");
        };
        let name = file.trim_matches('`');
        assert!(
            pages.insert(name, count.parse().unwrap()).is_none(),
            "{name}"
        );
        if *date != "–" {
            let parts: Vec<_> = date.split('-').collect();
            assert_eq!(
                parts.iter().map(|s| s.len()).collect::<Vec<_>>(),
                [4, 2, 2],
                "{name}"
            );
            assert!(
                parts.iter().all(|s| s.bytes().all(|c| c.is_ascii_digit())),
                "{name}"
            );
        }
        assert!(matches!(*expected, "Import" | "Refuse"), "{name}");
    }
    pages
}
