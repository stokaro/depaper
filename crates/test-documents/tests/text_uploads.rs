//! Test uploads use the logical name in the request only.

#[path = "../examples/text_uploads/generate.rs"]
mod generate;

use std::collections::BTreeSet;
use std::fs;

use serde_json::Value;
use sha2::{Digest, Sha256};

#[test]
fn the_samples_never_replace_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    let existing = dir.path().join("facts.json");
    fs::write(&existing, b"keep").unwrap();
    assert!(generate::write(dir.path()).is_err());
    assert_eq!(fs::read(existing).unwrap(), b"keep");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn names_for_upload_are_data_and_all_originals_are_different() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("texts");
    let count = generate::write(&folder).unwrap();
    let facts = fs::read(folder.join("facts.json")).unwrap();
    let rows: Vec<Value> = serde_json::from_slice(&facts).unwrap();
    assert_eq!(rows.len(), count);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), count + 1);
    let mut names = BTreeSet::new();
    let mut originals = BTreeSet::new();
    let mut languages = BTreeSet::new();
    let mut digest = Sha256::new();
    digest.update(&facts);
    for row in &rows {
        let name = row["file"].as_str().unwrap();
        assert!(
            name.bytes()
                .all(|c| c.is_ascii_lowercase() || c == b'.' || c == b'-')
        );
        assert!(names.insert(name));
        let content = fs::read(folder.join(name)).unwrap();
        assert!(originals.insert(Sha256::digest(&content)));
        assert_eq!(content.len(), row["bytes"]);
        digest.update(&content);
        if let Some(language) = row["language"].as_str() {
            assert!(row["date"].is_string());
            languages.insert(language);
        }
        let text = row["contains"].as_str().unwrap();
        match row["encoding"].as_str().unwrap() {
            "UTF-8" => assert!(std::str::from_utf8(&content).unwrap().contains(text)),
            "Windows-1252" => {
                assert!(std::str::from_utf8(&content).is_err());
                assert!(content.contains(&0xe9));
            }
            other => panic!("unexpected encoding {other}"),
        }
        if name == "large.txt" {
            assert!(content.len() >= 4 * 1024 * 1024);
        }
        if name == "nul.txt" {
            assert!(content.contains(&0));
        }
    }
    assert_eq!(
        languages,
        BTreeSet::from(["ar", "cs", "de", "en", "fr", "ja", "ru", "zh"])
    );
    let uploads: BTreeSet<_> = rows
        .iter()
        .map(|row| row["upload"].as_str().unwrap())
        .collect();
    assert_eq!(uploads.len(), count);
    for c in [' ', '/', '\\', '📄'] {
        assert!(uploads.iter().any(|name| name.contains(c)));
    }
    assert!(uploads.iter().any(|name| name.len() == 255));
    assert!(uploads.contains("April.txt") && uploads.contains("april.txt"));
    for name in [
        "legacy.txt",
        "legacy.csv",
        "large.txt",
        "nul.txt",
        "table.csv",
    ] {
        assert!(names.contains(name));
    }
    let sum: String = digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        sum,
        "5a630bbc1ca963fe2415f766fd23f7ca6a5734f7c87b6cbcc5c1f098f05c6c3c"
    );
}
