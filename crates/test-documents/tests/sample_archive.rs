//! The same originals and permissions go to both programs in a speed test.

#[path = "../examples/sample_archive/generate.rs"]
mod generate;

use std::collections::BTreeSet;
use std::fs;

use serde_json::Value;
use sha2::{Digest, Sha256};

#[test]
fn the_generator_refuses_an_existing_archive_or_an_unknown_size() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("archive");
    assert!(generate::write(&folder, 200).is_err());
    assert!(!folder.exists());
    fs::create_dir(&folder).unwrap();
    let existing = folder.join("manifest.json");
    fs::write(&existing, b"still here").unwrap();
    assert!(generate::write(&folder, 1000).is_err());
    assert_eq!(fs::read(existing).unwrap(), b"still here");
    assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
}

#[test]
fn every_document_has_a_unique_original_and_the_reader_sees_ten() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("archive");
    generate::write(&folder, 1000).unwrap();
    let manifest = fs::read(folder.join("manifest.json")).unwrap();
    let rows: Vec<Value> = serde_json::from_slice(&manifest).unwrap();
    let of = |model: &'static str| rows.iter().filter(move |r| r["model"] == model);
    assert_eq!(of("auth.user").count(), 2);
    let users = of("auth.user")
        .map(|u| {
            assert_eq!(u["fields"]["is_superuser"], false);
            assert!(u["fields"]["password"].as_str().unwrap().starts_with('!'));
            u["pk"].as_u64().unwrap()
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(users, BTreeSet::from([1, 2]));
    let tags: BTreeSet<_> = of("documents.tag")
        .map(|t| t["pk"].as_u64().unwrap())
        .collect();
    let mut originals = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for row in of("documents.document") {
        assert!(ids.insert(row["pk"].as_u64().unwrap()));
        let fields = &row["fields"];
        assert_eq!(fields["owner"], 1);
        let labels = fields["tags"].as_array().unwrap();
        assert_eq!(labels.len(), 3);
        assert!(labels.iter().all(|id| tags.contains(&id.as_u64().unwrap())));
        let file = |key: &str| fs::read(folder.join(row[key].as_str().unwrap())).unwrap();
        let text = file("__exported_file_name__");
        assert_eq!(text, fields["content"].as_str().unwrap().as_bytes());
        let hash: String = Sha256::digest(&text)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(fields["checksum"], hash);
        assert!(originals.insert(hash));
        let image = file("__exported_thumbnail_name__");
        assert_eq!(&image[8..12], b"WEBP");
    }
    assert_eq!(ids.len(), 1000);
    let mut shared = BTreeSet::new();
    for grant in of("guardian.userobjectpermission") {
        let fields = &grant["fields"];
        assert_eq!(fields["user"], 2);
        let id = fields["object_pk"]
            .as_str()
            .unwrap()
            .parse::<u64>()
            .unwrap();
        assert!(ids.contains(&id) && shared.insert(id));
        let permission = of("auth.permission")
            .find(|p| p["pk"] == fields["permission"])
            .unwrap();
        assert_eq!(permission["fields"]["codename"], "view_document");
        assert_eq!(permission["fields"]["content_type"], fields["content_type"]);
    }
    assert_eq!(shared.len(), 10);
}
