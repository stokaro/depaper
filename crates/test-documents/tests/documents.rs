//! Checks of the documents themselves. Other tests rely on these facts.

use std::collections::BTreeSet;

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

#[test]
fn a_name_stands_for_one_document() {
    assert_eq!(names().collect::<BTreeSet<_>>().len(), names().count());
    assert!(create("no-such-document.pdf").is_none());
}

#[test]
fn each_word_is_inside_its_page() {
    for document in all() {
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
