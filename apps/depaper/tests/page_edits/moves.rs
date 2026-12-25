//! Files that get new names while an operation works.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use depaper_core::{Document, DocumentInput, Merge, Moves, PageEdit, SharingInput, VersionMerge};
use depaper_core::{FileNames, Trigger};
use depaper_storage::MediaStore;
use tokio::task::JoinHandle;

use super::{World, pages, upright};
use crate::common::TestDatabase;
use crate::importer::Importer;
use crate::{on_every_system, with_engines};

/// An importer whose files are called like their documents.
async fn importer(database: TestDatabase) -> Importer {
    let mut importer = with_engines(Importer::new(database).await);
    importer.settings.names = FileNames {
        template: Some("{{ title }}".into()),
        removes_missing: false,
    };
    importer
}

fn follow(world: &World) -> JoinHandle<()> {
    let moves = Moves::new(world.working.imports.clone());
    tokio::spawn(async move { moves.run().await })
}

/// The change returns when the files have their names.
async fn rename(world: &World, id: i64, title: &str) {
    let test = world.test();
    let document = test.archive.open::<Document>(&test.system, id).await;
    let input = DocumentInput {
        title: Some(title.into()),
        ..Default::default()
    };
    let (document, sharing) = (document.unwrap(), SharingInput::default());
    let changed = document.change(&input, &sharing, Default::default());
    changed.await.unwrap();
    assert_eq!(world.importer.original(id).await.0, format!("{title}.pdf"));
}

async fn until(what: &str, mut is_there: impl AsyncFnMut() -> bool) {
    let start = Instant::now();
    while !is_there().await {
        assert!(start.elapsed() < Duration::from_secs(60), "{what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn lines(path: &Path) -> usize {
    fs::read_to_string(path).map_or(0, |text| text.lines().count())
}

on_every_system! {
    /// The old name of a file can belong to another document a moment later. So
    /// an operation must not take what it finds there.
    async fn an_operation_reads_a_file_again_that_has_moved(database: TestDatabase) {
        let mut importer = importer(database).await;
        let [called, go] = ["called", "go"].map(|name| importer.path(name));
        let script = format!(
            "case \"$*\" in *--rotate*|*--pages*)
                echo call >> '{}'
                while [ ! -e '{}' ]; do sleep 0.05; done
            esac
            exec '{}' \"$@\"",
            called.display(),
            go.display(),
            importer.programs.qpdf.display(),
        );
        importer.programs.qpdf = importer.program("slow-qpdf", &script);
        let world = World::of(importer).await;
        let worker = follow(&world);
        let one = world.upload("a.pdf", &["Boathouse"]).await;
        let two = world.upload("b.pdf", &["Storeroom"]).await;
        let merge = PageEdit::Merge(Merge::default());
        for (documents, edit, expected) in [
            (vec![one], PageEdit::Turn { degrees: 90 }, vec![("Boathouse".to_owned(), 90)]),
            (vec![two, one], merge, vec![("Storeroom".to_owned(), 0), ("Boathouse".to_owned(), 90)]),
        ] {
            let before = world.importer.records().await.len();
            let task = world.start(&world.actor, &documents, edit).await.unwrap();
            until("qpdf runs", async || lines(&called) == 1).await;
            // They change their names.
            rename(&world, one, "c").await;
            rename(&world, two, "a").await;
            rename(&world, one, "b").await;
            fs::write(&go, "").unwrap();
            let (_, new) = world.results(before, &task).await;
            assert_eq!(world.pages(new[0]).await, expected);
            assert_eq!(lines(&called), 2);
            for path in [&called, &go] {
                fs::remove_file(path).unwrap();
            }
            rename(&world, two, "c").await;
            rename(&world, one, "a").await;
            rename(&world, two, "b").await;
        }
        worker.abort();
        world.stop().await;
    }

    /// Whoever moves a file at this moment writes into a note that would belong to
    /// another document.
    async fn documents_are_joined_only_between_two_moves(database: TestDatabase) {
        let world = World::of(importer(database).await).await;
        let worker = follow(&world);
        let root = world.upload("a.pdf", &["Boathouse"]).await;
        let other = world.upload("b.pdf", &["Storeroom"]).await;
        let media = MediaStore::open(&world.importer.path("media")).unwrap();
        let lock = media.lock(Duration::from_secs(5)).unwrap();
        let versions = VersionMerge {
            documents: vec![root, other],
            root,
            label: None,
            trigger: Trigger::ApiUpload,
        };
        let task = world.working.imports.start_version_merge(&world.actor, &versions);
        let task = task.await.unwrap();
        until("the work begins", async || world.importer.record(&task).await.status == "started").await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(world.document(root).await.versions.len(), 1);
        drop(lock);
        assert_eq!(world.importer.end_of(&task).await.status, "success");
        assert_eq!(world.document(root).await.versions.len(), 2);
        // The files follow without another change.
        until("the version has its name", async || {
            let system = &world.test().system;
            let stored = world.test().archive.stored_version(system, root, Some(other)).await;
            stored.unwrap().shown_original() == "a_v2.pdf"
        }).await;
        let media = world.importer.path("media/documents/originals/a_v2.pdf");
        let content = fs::read(media).unwrap();
        assert_eq!(pages(world.importer.folder.path(), &content), upright(&["Storeroom"]));
        worker.abort();
        world.stop().await;
    }
}
