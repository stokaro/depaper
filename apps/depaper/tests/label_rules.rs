//! New documents get the labels whose rules fit their text.
//!
//! `crates/matching` has the tests for the rules themselves.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;
#[path = "../../../crates/core/tests/common/log.rs"]
mod log;

use std::time::Duration;

use common::{Test, TestDatabase, grants, holders, input, named};
use depaper_core::{
    Actor, Correspondent, Document, DocumentType, FileNames, ImportTarget, ImportValues,
    LabelInput, MatchAlgorithm, Moves, SharingInput, StoragePath, StoragePathInput, Tag, TagInput,
};
use depaper_database::System;
use importer::{Importer, Working};
use log::Log;
use tracing_subscriber::filter::LevelFilter;

const LETTER: &str = "Example Company\nInvoice INV-2026-77 for the electricity in May\n";
const USER: [&str; 2] = ["add_document", "view_document"];

fn rule(name: &str, algorithm: MatchAlgorithm, pattern: &str) -> LabelInput {
    LabelInput {
        match_text: Some(pattern.into()),
        match_algorithm: Some(algorithm),
        ..named(name)
    }
}

/// A rule that fits the letter.
fn fits(name: &str) -> LabelInput {
    rule(name, MatchAlgorithm::AnyWord, "electricity")
}

fn tag(label: LabelInput) -> TagInput {
    TagInput {
        label,
        ..Default::default()
    }
}

fn path(label: LabelInput, path: &str) -> StoragePathInput {
    StoragePathInput {
        label,
        path: Some(path.into()),
    }
}

async fn import(
    importer: &Importer,
    working: &Working,
    text: &str,
    values: ImportValues,
) -> Document {
    let system = Actor::system();
    let task = working
        .upload(&system, "a.txt", text.as_bytes(), values)
        .await
        .unwrap();
    let record = importer.end_of(&task).await;
    assert_eq!(record.status, "success", "{record:?}");
    let id = record.result["document_id"].as_i64().unwrap();
    importer.document(&system, id).await
}

/// The names of the tags, in the order of the alphabet.
async fn tags(test: &Test, document: &Document) -> Vec<String> {
    let mut names = Vec::new();
    for id in &document.tags {
        let found = test
            .archive
            .get::<Tag>(&test.system, *id, Default::default())
            .await;
        names.push(found.unwrap().object.label.name);
    }
    names.sort();
    names
}

on_every_system! {
    async fn a_new_document_gets_what_fits(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = FileNames {
            template: Some("{{ correspondent }}/{{ title }}".into()),
            removes_missing: false,
        };
        let test = &importer.test;
        let working = importer.start().await;
        // The first one by name wins, and not the first one that was there.
        let mut banks = Vec::new();
        for name in ["Zebra Power", "Example Power", "example gas"] {
            banks.push(test.create::<Correspondent>(fits(name)).await.object.label.id);
        }
        let other = rule("A", MatchAlgorithm::AnyWord, "water");
        test.create::<Correspondent>(other).await;
        let invoice = rule("Invoice", MatchAlgorithm::RegularExpression, r"\binv-\d{4}(?=-)");
        let invoice = test.create::<DocumentType>(invoice).await.object.label.id;
        let shelf = path(rule("Shelf", MatchAlgorithm::ExactText, "for the electricity"), "{{ title }}/{{ document_type }}");
        let year = test.tag("Year", None).await;
        let month = TagInput {
            parent_id: Some(Some(year)),
            ..tag(rule("May", MatchAlgorithm::AllWords, "may invoice"))
        };
        test.create::<Tag>(month).await;
        for (name, algorithm, pattern) in [
            ("Company", MatchAlgorithm::SimilarText, "Exmple Company"),
            ("Winter", MatchAlgorithm::AllWords, "electricity january"),
            ("Never", MatchAlgorithm::None, "electricity"),
            ("Later", MatchAlgorithm::Automatic, "electricity"),
            ("Empty", MatchAlgorithm::AnyWord, ""),
        ] {
            test.create::<Tag>(tag(rule(name, algorithm, pattern))).await;
        }

        let values = || ImportValues { title: Some("Power".into()), ..Default::default() };
        let document = import(&importer, &working, LETTER, values()).await;
        assert_eq!(document.correspondent_id, Some(banks[2]));
        assert_eq!(document.document_type_id, Some(invoice));
        assert_eq!(tags(test, &document).await, ["Company", "May", "Year"]);
        // The files had the right name at once.
        assert_eq!(importer.original(document.id).await.0, "example gas/Power.txt");

        // What the sender has chosen stays, and the path of a rule counts for the name.
        let shelf = test.create::<StoragePath>(shelf).await.object.label.id;
        let chosen = ImportValues { correspondent_id: Some(banks[0]), tags: vec![year], ..values() };
        let document = import(&importer, &working, &format!("{LETTER}2"), chosen).await;
        assert_eq!(document.correspondent_id, Some(banks[0]));
        assert_eq!(document.storage_path_id, Some(shelf));
        assert_eq!(tags(test, &document).await, ["Company", "May", "Year"]);
        assert_eq!(importer.original(document.id).await.0, "Power/Invoice.txt");

        // A new version changes no label.
        test.create::<Tag>(tag(rule("Second", MatchAlgorithm::AnyWord, "second"))).await;
        let target = ImportTarget::Version { document: document.id, label: None };
        let system = Actor::system();
        let task = working.upload(&system, "b.txt", b"the second text", target);
        let record = importer.end_of(&task.await.unwrap()).await;
        assert_eq!(record.status, "success", "{record:?}");
        let after = importer.document(&system, document.id).await;
        assert_eq!((after.tags.len(), after.versions.len()), (3, 2));
        Moves::new(working.imports.clone()).rename_all(|_, _| ()).await.unwrap();
        working.stop().await;
    }

    async fn only_what_the_owner_may_see_counts(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (ada, _) = test.user("ada", &USER).await;
        let (ben, _) = test.user("ben", &USER).await;
        let working = importer.start().await;
        let of = |owner: i64, shared_with: &[i64]| SharingInput {
            owner: Some(Some(owner)),
            grants: Some(input(&grants(holders(shared_with, &[]), Default::default()))),
        };
        for (name, sharing) in [
            ("of ada", of(ada, &[])),
            ("shared", of(ada, &[ben])),
            ("of ben", of(ben, &[])),
            ("of nobody", SharingInput { owner: Some(None), grants: None }),
        ] {
            let created = test.archive.create::<Tag>(&test.system, tag(fits(name)), sharing);
            created.await.unwrap();
        }
        let hidden = test.archive.create::<Correspondent>(&test.system, fits("A"), of(ada, &[]));
        hidden.await.unwrap();
        for (number, owner, expected) in [
            (1, Some(ben), &["of ben", "of nobody", "shared"][..]),
            (2, Some(ada), &["of ada", "of nobody", "shared"]),
            (3, None, &["of ada", "of ben", "of nobody", "shared"]),
        ] {
            let values = ImportValues { owner_id: owner, ..Default::default() };
            let document = import(&importer, &working, &format!("{LETTER}{number}"), values).await;
            assert_eq!(tags(test, &document).await, expected, "{owner:?}");
            assert_eq!(document.correspondent_id.is_some(), owner != Some(ben), "{owner:?}");
        }
        working.stop().await;
    }

    async fn a_bad_expression_does_not_stop_an_import(database: TestDatabase) {
        let log = Log::start_with(LevelFilter::DEBUG);
        let mut importer = Importer::new(database).await;
        importer.settings.expression_time = Duration::from_secs(1);
        let test = &importer.test;
        let working = importer.start().await;
        let slow = r"((a+)+)\2$";
        test.create::<Tag>(tag(rule("Slow", MatchAlgorithm::RegularExpression, slow))).await;
        test.create::<Tag>(tag(rule("Good", MatchAlgorithm::RegularExpression, "a{60}!"))).await;
        test.create::<Tag>(tag(rule("Old", MatchAlgorithm::RegularExpression, "x"))).await;
        // Nobody can save this today, but an old installation can have it.
        test.sql("UPDATE depaper_tags SET match_text = '(foo){e<=1}' WHERE name = 'Old'").await;
        // It refers to a group that is still open, and that is a fault for the engine.
        test.create::<Tag>(tag(rule("Open", MatchAlgorithm::RegularExpression, "x"))).await;
        let open = r"UPDATE depaper_tags SET match_text = '(((\2)|)a){2}' WHERE name = 'Open'";
        let open = match test.database.system() {
            System::MariaDb => open.replace('\\', r"\\"),
            _ => open.into(),
        };
        test.sql(&open).await;
        for number in 1..=5 {
            let good = rule(&format!("Good {number}"), MatchAlgorithm::RegularExpression, "a(?=!)");
            test.create::<Tag>(tag(good)).await;
        }

        let text = "a".repeat(60) + "!";
        let document = import(&importer, &working, &text, ImportValues::default()).await;
        let good = ["Good", "Good 1", "Good 2", "Good 3", "Good 4", "Good 5"];
        assert_eq!(tags(test, &document).await, good);
        for (words, count) in [
            ("the tag \"Good\" fits: the expression \"a{60}!\" finds something", 1),
            ("the rule of the tag \"Slow\" finds nothing in this document", 1),
            ("the rule of the tag \"Old\" finds nothing, because its expression", 1),
            ("\"{e<=1}\" is not supported", 1),
            ("the rule of the tag \"Open\" finds nothing, because its expression", 1),
            ("the group \"2\" is still open", 1),
            ("not tried", 0),
        ] {
            assert_eq!(log.lines(words).len(), count, "{words}: {:?}", log.lines(""));
        }
        working.stop().await;
    }
}
