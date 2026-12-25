//! A new file gets a name that nothing else has.

mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::time::Duration;

use common::TestMedia;
use depaper_storage::{Error, Folder, Refusal};

const LIMIT: Duration = Duration::from_secs(20);

/// The free names from this number on.
fn free(media: &TestMedia, base: &str, from: u32, count: usize) -> Result<Vec<String>, Error> {
    let lock = media.store.lock(LIMIT).unwrap();
    let names = lock.free_names(Folder::Originals, base, ".pdf", from, count)?;
    Ok(names.into_iter().map(|(_, name)| name).collect())
}

fn put(media: &TestMedia, name: &str) {
    media.put(Folder::Originals, name, name.as_bytes());
}

#[test]
fn a_taken_name_gets_a_number() {
    let media = TestMedia::new();
    assert_eq!(free(&media, "2024/Rent", 0, 1).unwrap(), ["2024/Rent.pdf"]);
    assert!(!media.path(Folder::Originals, "2024").exists());
    put(&media, "2024/Rent.png");
    put(&media, "2024/Rent.pdf");
    put(&media, "2024/Rent_02.pdf");
    let names = ["2024/Rent_01.pdf", "2024/Rent_03.pdf", "2024/Rent_04.pdf"];
    assert_eq!(free(&media, "2024/Rent", 0, 3).unwrap(), names);
    assert_eq!(free(&media, "2024/Rent", 2, 1).unwrap(), names[1..2]);
    // A name that looks like one with a number is a name like all others.
    assert_eq!(
        free(&media, "2024/Rent_02", 0, 1).unwrap(),
        ["2024/Rent_02_01.pdf"]
    );
    for number in 1..100 {
        put(&media, &format!("2024/Rent_{number:02}.pdf"));
    }
    assert_eq!(
        free(&media, "2024/Rent", 0, 1).unwrap(),
        ["2024/Rent_100.pdf"]
    );
}

#[test]
fn a_folder_and_a_broken_link_take_a_name_too() {
    let media = TestMedia::new();
    let originals = media.path(Folder::Originals, "");
    fs::create_dir(originals.join("a.pdf")).unwrap();
    symlink("nowhere", originals.join("a_01.pdf")).unwrap();
    assert_eq!(free(&media, "a", 0, 1).unwrap(), ["a_02.pdf"]);
}

#[test]
fn a_name_in_another_unicode_form_is_taken() {
    let media = TestMedia::new();
    put(&media, "2024/Ma\u{308}rz.pdf");
    assert_eq!(
        free(&media, "2024/M\u{e4}rz", 0, 1).unwrap(),
        ["2024/M\u{e4}rz_01.pdf"]
    );
}

/// The names count as the file system counts them.
#[test]
fn the_case_matters_where_the_file_system_says_so() {
    let media = TestMedia::new();
    put(&media, "Rent.pdf");
    let ignores_case = media.path(Folder::Originals, "RENT.PDF").exists();
    let wanted = if ignores_case {
        "rent_01.pdf"
    } else {
        "rent.pdf"
    };
    assert_eq!(free(&media, "rent", 0, 1).unwrap(), [wanted]);
}

#[test]
fn a_folder_outside_or_a_file_in_place_of_a_folder_gives_no_name() {
    let media = TestMedia::new();
    let originals = media.path(Folder::Originals, "");
    let outside = tempfile::tempdir().unwrap();
    symlink(outside.path(), originals.join("link")).unwrap();
    put(&media, "file");
    for name in ["link/a", "link/deep/a"] {
        let refused = free(&media, name, 0, 1);
        assert!(
            matches!(
                &refused,
                Err(Error::NameRefused { reason: Refusal::SymbolicLink(path), .. })
                    if *path == originals.join("link")
            ),
            "{refused:?}"
        );
    }
    let refused = free(&media, "file/a", 0, 1);
    assert!(
        matches!(refused, Err(Error::NotAFolder { .. })),
        "{refused:?}"
    );
    let refused = free(&media, "../a", 0, 1);
    assert!(
        matches!(refused, Err(Error::NameRefused { .. })),
        "{refused:?}"
    );
    let refused = free(&media, &"a".repeat(300), 0, 1);
    assert!(
        matches!(refused, Err(Error::NameTooLong { .. })),
        "{refused:?}"
    );
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
}
