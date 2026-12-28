//! Make each paper recognizable even after a stack is split.

use depaper_test_documents::barcodes::samples;
use sha2::{Digest, Sha256};

#[test]
fn the_separator_and_label_pages_keep_their_positions() {
    let stacks = samples();
    let mut digest = Sha256::new();
    digest.update(serde_json::to_vec_pretty(&stacks).unwrap());
    for stack in &stacks {
        if stack.name == "scanner.tiff" {
            assert!(stack.content.starts_with(b"II*\0"));
        } else {
            assert!(stack.content.starts_with(b"%PDF-"));
        }
        digest.update(&stack.content);
    }
    let codes = |name| {
        let stack = stacks.iter().find(|stack| stack.name == name).unwrap();
        stack
            .pages
            .iter()
            .map(|page| {
                page.codes
                    .iter()
                    .map(|code| code.value)
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        codes("stack.pdf"),
        ["", "PATCHT", "", "PATCHT", "PATCHT", ""]
    );
    assert_eq!(codes("keep.pdf"), ["PATCHT", "", "PATCHT", ""]);
    assert_eq!(codes("lower.pdf"), ["", "patcht", ""]);
    assert_eq!(codes("scanner.tiff"), ["", "PATCHT", ""]);
    assert_eq!(codes("labels.pdf"), ["ASN00123,TAG:invoice", "TAG:meter"]);
    assert_eq!(codes("stock.pdf"), ["ASN00124"]);
    assert_eq!(codes("card.pdf"), ["PATCHT"]);
    let sum: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        sum,
        "2222db927b0f5e2615c399881f8fe8c7f6a78cd74d3ac38311fff178277a9f2e"
    );
}
