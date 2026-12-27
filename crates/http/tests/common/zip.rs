//! What is in a ZIP file. It is no part of `common`, because tests of other crates use
//! that one, and they have no ZIP files.

use std::collections::BTreeMap;
use std::fs;

use arcforge_sdk::{Archive as ZipFile, ExtractOptions, Job, OpenOptions};

/// The files of a ZIP file. It must be complete, and each checksum must be right.
pub fn files_in_zip(content: &[u8]) -> BTreeMap<String, String> {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.zip");
    fs::write(&file, content).unwrap();
    let job = Job::new();
    let archive = ZipFile::open(&file, &OpenOptions::default(), &job).unwrap();
    let target = folder.path().join("content");
    let summary = archive.extract(&target, &ExtractOptions::default(), &job);
    assert!(summary.unwrap().verified);
    let read = |path: &str| fs::read_to_string(target.join(path)).unwrap();
    let entries = archive.entries().iter();
    entries
        .map(|entry| (entry.path.clone(), read(&entry.path)))
        .collect()
}
