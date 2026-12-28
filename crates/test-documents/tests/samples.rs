//! The command and its facts describe the same files.

use std::{fs, path::Path};

use serde_json::Value;

#[path = "../src/samples.rs"]
mod samples;

#[test]
fn the_office_files_include_presentations_and_drawings() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let count = samples::office(folder).unwrap();
    let facts: Vec<Value> =
        serde_json::from_slice(&fs::read(folder.join("office.json")).unwrap()).unwrap();
    assert_eq!(count, 8);
    assert_eq!(facts.len(), count);
    assert_eq!(fs::read_dir(folder).unwrap().count(), count + 1);
    for name in [
        "letter.docx",
        "table.xlsx",
        "talk.pptx",
        "table.ods",
        "plan.odg",
        "talk.odp",
        "table.xls",
        "letter.rtf",
    ] {
        let row = facts.iter().find(|row| row["name"] == name).unwrap();
        assert_eq!(row["pages"], if name == "plan.odg" { 3 } else { 2 });
        assert_eq!(row["date"], "2013-12-23");
        assert!(!row["shown"].as_array().unwrap().is_empty());
        assert!(row["hidden"].is_array());
        let bytes = fs::read(folder.join(name)).unwrap();
        let start = match Path::new(name).extension().unwrap().to_str().unwrap() {
            "xls" => &b"\xd0\xcf\x11\xe0"[..],
            "rtf" => b"{\\rtf",
            _ => b"PK\x03\x04",
        };
        assert!(bytes.starts_with(start), "{name}");
    }
}

#[test]
fn the_media_type_of_an_open_document_is_plain_and_first() {
    use depaper_test_documents::{office::pack, open};
    for doc in [open::odp(), open::odg(), open::ods()] {
        let bytes = pack(&doc.parts);
        let (name, kind) = &doc.parts[0];
        assert_eq!(name, "mimetype");
        assert!(bytes[30..].starts_with(&[name.as_bytes(), kind].concat()));
    }
}
