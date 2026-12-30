//! These larger cases stay out of the default set of engine tests.

use depaper_test_documents::{Document, PageKind, names, page_samples};
use sha2::{Digest, Sha256};

fn check(document: &Document, expected: &str) {
    assert!(!names().any(|name| name == document.name));
    assert!(document.content.starts_with(b"%PDF-"));
    let hash: String = Sha256::digest(&document.content)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(hash, expected);
}

#[test]
fn the_number_on_every_page_identifies_its_place_in_the_register() {
    let report = page_samples::register();
    assert_eq!(report.pages.len(), 300);
    for (index, page) in report.pages.iter().enumerate() {
        assert_eq!(page.kind, PageKind::Text);
        let label = format!("Room-{:03}", index + 1);
        assert!(page.words.iter().any(|word| word.text == label));
    }
    check(
        &report,
        "b05188b268173fb78aea85d7964e72ec2cc936b178da14529c0c221b4776bdb7",
    );
}

#[test]
fn the_four_scans_differ_only_in_resolution() {
    let slips = page_samples::slips();
    assert_eq!(slips.pages.len(), 4);
    for page in &slips.pages {
        assert_eq!(page.kind, PageKind::Picture);
        assert_eq!(page.words, slips.pages[0].words);
        assert!(page.words.iter().any(|word| word.text == "48213"));
        assert_eq!((page.width, page.height), (360.0, 216.0));
    }
    let pdf = String::from_utf8_lossy(&slips.content);
    for (width, height) in [(500, 300), (1000, 600), (1500, 900), (3000, 1800)] {
        assert_eq!(pdf.matches(&format!("/Width {width}\n")).count(), 1);
        assert_eq!(pdf.matches(&format!("/Height {height}\n")).count(), 1);
    }
    check(
        &slips,
        "1ff437b5b15f4ab9516daede8f15367faf31bb98b627e26c0e8276ea46bb0d15",
    );
}

#[test]
fn the_import_trial_has_one_text_page_and_ten_distinct_scans() {
    let [letter, scans] = page_samples::import_pdfs();
    assert_eq!(letter.pages.len(), 1);
    assert_eq!(letter.pages[0].kind, PageKind::Text);
    assert!(
        letter.pages[0]
            .words
            .iter()
            .any(|word| word.text == "Orchard")
    );
    assert_eq!(scans.pages.len(), 10);
    for (index, page) in scans.pages.iter().enumerate() {
        assert_eq!(page.kind, PageKind::Picture);
        let room = (48230 + index).to_string();
        assert!(page.words.iter().any(|word| word.text == room));
    }
    check(
        &letter,
        "45f10253ad664790646d0b86677dc6863ddb325c98c5d619a01f377f18a97912",
    );
    check(
        &scans,
        "ae054fb61615f05221eb4d7ab41fffc39830f5ef5d60628c7a802f614d78a692",
    );
}
