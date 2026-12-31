//! Whole words for the beginning that somebody types.

mod common;

use common::{TestIndex, entry, in_a_minute, index};
use depaper_search::{Entry, Language, Named, Names};

fn complete(index: &TestIndex, text: &str, most: usize, among: &[i64]) -> Vec<String> {
    let stamps = index.index.stamps().unwrap().into_iter();
    let among = stamps.filter(|(id, _)| among.contains(id)).collect();
    let words = index
        .index
        .complete(text, &among, &index.names, most, in_a_minute());
    words.unwrap()
}

fn archive() -> TestIndex {
    let mut index = index(Some(Language::English));
    index.put([
        Entry {
            correspondent: Some(1),
            tags: vec![1],
            ..entry(
                1,
                "Invoices of the café",
                "The tax and the total. Tax-free INVOICE",
            )
        },
        Entry {
            correspondent: Some(2),
            tags: vec![1, 2],
            ..entry(2, "Letter", "the invoice, the inventory")
        },
        entry(3, "請求書 Invoice", "A thing with naïve théâtre"),
    ]);
    index
}

#[test]
fn whole_words_come_in_the_order_of_their_documents() {
    let index = archive();
    let all = [1, 2, 3];
    for (text, expected) in [
        ("inv", &["invoice", "inventory", "invoices"][..]),
        ("INVO", &["invoice", "invoices"]),
        ("caf", &["cafe"]),
        ("CAFÉ", &["cafe"]),
        ("naï", &["naive"]),
        ("請", &["請求書"]),
        ("t", &["tax", "the", "theatre", "thing", "total"]),
        ("x", &[]),
        ("", &[]),
        // The index has only single words.
        ("tax free", &[]),
        ("tax-fr", &[]),
        ("free", &["free"]),
        ("(tax", &[]),
    ] {
        assert_eq!(complete(&index, text, 10, &all), expected, "{text}");
    }
    assert_eq!(complete(&index, "t", 2, &all), ["tax", "the"]);
}

/// The labels are Garden Club, Water Works, and the tags Tax 2025 and Urgent letters.
#[test]
fn names_of_labels_count_like_words_of_their_documents() {
    let mut index = archive();
    let all = [1, 2, 3];
    assert_eq!(complete(&index, "gar", 10, &all), ["garden"]);
    assert_eq!(complete(&index, "20", 10, &all), ["2025"]);
    // Two documents have the tag, and one of them has the word too.
    assert_eq!(complete(&index, "ta", 10, &all), ["tax"]);
    assert_eq!(complete(&index, "t", 1, &all), ["tax"]);
    assert_eq!(complete(&index, "let", 10, &all), ["letter", "letters"]);
    // Nobody has this label here.
    assert!(complete(&index, "gar", 10, &[2, 3]).is_empty());
    index.names = Names::default();
    assert!(complete(&index, "gar", 10, &all).is_empty());
    assert_eq!(complete(&index, "t", 1, &all), ["the"]);
    index.names.add(Named::StoragePath, [(1, "Garage".into())]);
    assert!(complete(&index, "gar", 10, &all).is_empty());
}

/// Neither the words nor their order may tell anything about the other documents.
#[test]
fn only_the_allowed_documents_count() {
    let mut index = index(None);
    index.put((1..=20).map(|id| match id {
        1 => entry(id, "", "apple apricot"),
        2 => entry(id, "", "apple avocado"),
        // Hidden from the user of this test.
        _ => entry(id, "", "avocado apricot artichoke"),
    }));
    let allowed = complete(&index, "a", 10, &[1, 2]);
    assert_eq!(allowed, ["apple", "apricot", "avocado"]);
    let mut alone = common::index(None);
    alone.put([entry(1, "", "apple apricot"), entry(2, "", "apple avocado")]);
    assert_eq!(complete(&alone, "a", 10, &[1, 2]), allowed);
    assert!(complete(&index, "a", 10, &[]).is_empty());
}

// One live entry can prove an answer only if there can be no other word.
#[test]
fn a_single_completion_names_the_entry_to_check() {
    let mut index = index(None);
    let candidate = |index: &TestIndex| {
        index
            .index
            .single_completion("CAF", &index.names, in_a_minute())
            .unwrap()
    };
    index.put([Entry {
        stamp: 78,
        modified: 39,
        ..entry(7, "", "Café")
    }]);
    let word = candidate(&index).unwrap();
    assert_eq!(word.word, "cafe");
    assert_eq!(
        (word.document, word.state.stamp, word.state.modified),
        (7, 78, 39)
    );
    index.put([entry(9, "", "café")]);
    assert_eq!(candidate(&index).unwrap().word, "cafe");
    index
        .names
        .add(Named::Tag, [(3, "At the cafeteria".into())]);
    assert!(candidate(&index).is_none());
    index.names = Names::default();
    index.put([entry(10, "", "cafeteria")]);
    assert!(candidate(&index).is_none());
}

#[test]
fn a_single_completion_never_uses_a_removed_entry() {
    let mut index = index(None);
    index.put([entry(1, "", "former"), entry(2, "", "current")]);
    index.writer.remove(1);
    index.writer.commit().unwrap();
    assert!(
        index
            .index
            .single_completion("form", &index.names, in_a_minute())
            .unwrap()
            .is_none()
    );
}

#[test]
fn an_old_text_of_a_document_does_not_count() {
    let mut index = index(None);
    index.put([entry(1, "", "old words"), entry(2, "", "other words")]);
    index.put([entry(1, "", "new words")]);
    assert!(complete(&index, "old", 10, &[1, 2]).is_empty());
    assert_eq!(complete(&index, "ne", 10, &[1, 2]), ["new"]);
    index.writer.remove(2);
    index.writer.commit().unwrap();
    assert!(complete(&index, "oth", 10, &[1, 2]).is_empty());
}
