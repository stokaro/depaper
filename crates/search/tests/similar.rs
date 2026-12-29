//! Similarity reuses the ordinary search's limits on IDs and readable names.

mod common;

use common::{entry, index};
use depaper_search::{Entry, Named, Names, Search};

#[test]
fn the_query_uses_only_readable_labels_and_only_the_five_search_fields() {
    let source = Entry {
        tags: vec![1, 5],
        correspondent: Some(1),
        document_type: Some(1),
        storage_path: Some(1),
        notes: vec![("doormat".into(), None)],
        ..entry(1, "Compass", "Shipment")
    };
    let mut archive = index(None);
    archive.put([
        source.clone(),
        entry(2, "Shipment", ""),
        entry(3, "", "Compass"),
        entry(4, "Doormat", "Private"),
        entry(5, "Garden", ""),
        entry(6, "", "Invoice"),
        entry(7, "", "Tax"),
        entry(8, "Hidden", ""),
        entry(9, "Compass", "Shipment"),
    ]);
    let visible = [2, 3, 4, 5, 6, 7, 8];
    let matches = |names: &Names| {
        let search = Search::from_sample(&source, names, None);
        let mut ids: Vec<_> = archive
            .among(&search, &visible)
            .iter()
            .map(|one| one.id)
            .collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(matches(&Names::default()), [2, 3]);
    assert_eq!(matches(&archive.names), [2, 3, 5, 6, 7]);
    let mut more = archive.names.clone();
    more.add(Named::Tag, [(5, "Hidden".into())]);
    assert_eq!(matches(&more), [2, 3, 5, 6, 7, 8]);
}

#[test]
fn shared_subject_words_in_the_text_outweigh_routine_words_in_a_title() {
    let mut archive = index(None);
    let source = entry(1, "", "payment receipt desk cedar");
    let search = Search::from_sample(&source, &Names::default(), None);
    archive.put([
        source,
        entry(2, "Payment receipt", "invoice"),
        entry(3, "Workshop order", "cedar desk"),
        entry(4, "April electricity", "payment receipt"),
        entry(5, "May electricity", "payment receipt"),
        entry(6, "June electricity", "payment receipt"),
    ]);
    let hits = archive.among(&search, &[2, 3, 4, 5, 6]);
    assert_eq!(hits[0].id, 3);
    assert!(hits.iter().any(|hit| hit.id == 2));
}

#[test]
fn with_many_distinctive_terms_a_common_word_alone_is_not_enough() {
    let subject = "birch walnut oak maple cedar pine cherry pear ash spruce apple elm beech";
    let source = entry(1, "", &format!("invoice {subject}"));
    let mut archive = index(None);
    let search = Search::from_sample(&source, &Names::default(), None);
    archive.put([source, entry(2, "", subject)]);
    archive.put((3..20).map(|id| entry(id, "", "invoice")));
    let allowed: Vec<_> = (2..20).collect();
    let found = archive.among(&search, &allowed);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, 2);
    archive.put((20..60).map(|id| entry(id, "", subject)));
    assert_eq!(archive.among(&search, &allowed), found);
}

#[test]
fn unrelated_words_in_a_private_document_cannot_change_the_order() {
    let mut archive = index(None);
    let source = entry(1, "", "plum copper");
    let search = Search::from_sample(&source, &Names::default(), None);
    archive.put([
        source,
        entry(2, "", "copper"),
        entry(3, "", "plum"),
        entry(4, "", "copper"),
    ]);
    let before = archive.among(&search, &[2, 3, 4]);
    assert_eq!(before[0].id, 3);
    archive.put((5..50).map(|id| entry(id, "", "plum")));
    assert_eq!(before, archive.among(&search, &[2, 3, 4]));
    let empty = Search::from_sample(&Entry::default(), &Names::default(), None);
    assert!(archive.among(&empty, &[2, 3, 4]).is_empty());
}
