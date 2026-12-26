//! Files that get new names while an operation works.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use depaper_core::{
    Document, DocumentInput, DocumentSelection, Error, FileNames, FilePassword, ImportTarget,
    ImportValues, Merge, Moves, PageEdit, PageRequest, SharingInput, SourceMode, Trash, Trigger,
    VersionMerge,
};
use depaper_storage::MediaStore;
use tokio::task::JoinHandle;

use super::{AS_DOCUMENT, AS_VERSION, World, choice, locked, pages, pdf, upright};
use crate::common::{TestDatabase, random_password};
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

/// qpdf that can wait before a call with one of these arguments. Returns the file
/// with a line for each such call, and the one that lets qpdf wait as long as it
/// is there.
fn make_slow(importer: &mut Importer, arguments: &str) -> [PathBuf; 2] {
    let [called, hold] = ["called", "hold"].map(|name| importer.path(name));
    let script = format!(
        "case \"$*\" in {arguments})
            echo call >> '{}'
            while [ -e '{}' ]; do sleep 0.05; done
        esac
        exec '{}' \"$@\"",
        called.display(),
        hold.display(),
        importer.programs.qpdf.display(),
    );
    importer.programs.qpdf = importer.program("slow-qpdf", &script);
    [called, hold]
}

/// What somebody deletes while qpdf works.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Deleted {
    /// It is in the trash, so its file keeps its name.
    VersionInTrash,
    Version,
    Document,
}

fn follow(world: &World) -> JoinHandle<()> {
    let moves = Moves::new(world.working.imports.clone());
    tokio::spawn(async move { moves.run().await })
}

/// The change waits for the new names of the files, but on a busy computer not long enough.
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
    let name = format!("{title}.pdf");
    until(&name, async || world.importer.original(id).await.0 == name).await;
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
        let [called, hold] = make_slow(&mut importer, "*--rotate*|*--pages*");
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
            fs::write(&hold, "").unwrap();
            let task = world.start(&world.actor, &documents, edit).await.unwrap();
            until("qpdf runs", async || lines(&called) == 1).await;
            // They change their names.
            rename(&world, one, "c").await;
            rename(&world, two, "a").await;
            rename(&world, one, "b").await;
            fs::remove_file(&hold).unwrap();
            let (_, new) = world.results(before, &task).await;
            assert_eq!(world.pages(new[0]).await, expected);
            assert_eq!(lines(&called), 2);
            fs::remove_file(&called).unwrap();
            rename(&world, two, "c").await;
            rename(&world, one, "a").await;
            rename(&world, two, "b").await;
        }
        worker.abort();
        world.stop().await;
    }

    /// The name of a deleted file is free for the next document, and whoever asked
    /// for the operation can perhaps not see that one.
    async fn an_operation_ends_without_a_result_after_a_deletion(database: TestDatabase) {
        let mut importer = importer(database).await;
        let calls = "*--rotate*|*--pages*|*--decrypt*|*@-*";
        let [called, hold] = make_slow(&mut importer, calls);
        let password = random_password();
        let world = World::of(importer).await;
        let worker = follow(&world);
        let test = world.test();
        let media = MediaStore::open(&world.importer.path("media")).unwrap();
        let trash = Trash::new(test.archive.clone(), media, None, None);
        let (owner, _) = test.user("ben", &[]).await;
        let secret = ImportValues { owner_id: Some(owner), ..Default::default() };
        let words = pdf(&["Allotment"], false);
        let secret = world.working.upload(&test.system, "secret.pdf", &words, secret).await;
        let secret = world.number_of(&secret.unwrap()).await;
        let other = world.upload("b.pdf", &["Storeroom"]).await;

        let open = pdf(&["Boathouse"], false);
        let locked = locked(&world.importer, "Boathouse", &password);
        let choose = |output| PageEdit::Choose { results: vec![vec![choice(1, 90)]], output };
        let password = FilePassword(password);
        let edits = [
            ("turn", &open, PageEdit::Turn { degrees: 90 }),
            ("version", &open, choose(AS_VERSION)),
            ("copy", &open, choose(AS_DOCUMENT)),
            ("password", &locked, PageEdit::RemovePassword { password, output: AS_VERSION }),
            ("merge", &open, PageEdit::Merge(Merge::default())),
        ];
        for deleted in [Deleted::VersionInTrash, Deleted::Version, Deleted::Document] {
            for (name_of_edit, content, edit) in &edits {
                let case = format!("{deleted:?}, {name_of_edit}");
                let document = world.upload_with("a.pdf", content, ImportValues::default()).await;
                let (file, name) = match deleted {
                    Deleted::Document => (document, "a"),
                    Deleted::VersionInTrash | Deleted::Version => {
                        let target = ImportTarget::Version { document, label: None };
                        let task = world.working.upload(&world.actor, "v.pdf", content, target);
                        (world.number_of(&task.await.unwrap()).await, "a_v2")
                    }
                };
                until(&case, async || {
                    world.importer.original(file).await.0 == format!("{name}.pdf")
                }).await;
                let (files, mode) = match edit {
                    PageEdit::Merge(_) => (vec![other, file], SourceMode::ExplicitSelection),
                    _ => (vec![document], SourceMode::LatestVersion),
                };
                let selection = DocumentSelection::Ids(files);
                let request = PageRequest {
                    edit: edit.clone(),
                    mode,
                    trigger: Trigger::ApiUpload,
                };
                let before = world.importer.records().await.len();
                // The imports can have called it too.
                let _ = fs::remove_file(&called);
                fs::write(&hold, "").unwrap();
                let imports = &world.working.imports;
                let operation = imports.start_page_edit(&world.actor, &selection, &request);
                let deletion = async {
                    until(&case, async || lines(&called) == 1).await;
                    let archive = &test.archive;
                    match deleted {
                        Deleted::Document => {
                            archive.move_to_trash(&world.actor, document).await.unwrap();
                        }
                        Deleted::VersionInTrash | Deleted::Version => {
                            let version = archive.move_version_to_trash(&world.actor, document, file);
                            assert_eq!(version.await.unwrap(), document);
                        }
                    }
                    if deleted != Deleted::VersionInTrash {
                        trash.empty(&world.actor, None).await.unwrap();
                        rename(&world, secret, name).await;
                    }
                    fs::remove_file(&hold).unwrap();
                };
                let (started, ()) = tokio::join!(operation, deletion);
                let records = match started {
                    // This one works during the request.
                    Err(Error::Invalid(_)) if deleted != Deleted::VersionInTrash => before,
                    started => {
                        let record = world.importer.end_of(&started.unwrap()).await;
                        assert_eq!(record.status, "failure", "{case}: {record:?}");
                        let message = record.message();
                        assert!(message.starts_with("Nothing was changed. "), "{case}: {message}");
                        let reasons = [" is gone", "they are gone", "does not exist"];
                        let has_reason = reasons.iter().any(|reason| message.contains(reason));
                        assert!(has_reason, "{case}: {message}");
                        before + 1
                    }
                };
                let is_request = matches!(edit, PageEdit::RemovePassword { .. });
                assert_eq!(records == before, is_request && deleted != Deleted::VersionInTrash);
                // No import has begun, so nobody has a new file.
                assert_eq!(world.importer.records().await.len(), records, "{case}");
                assert_eq!(world.importer.files("data"), [""; 0], "{case}");
                assert_eq!(lines(&called), 1, "{case}");
                assert_eq!(world.pages(secret).await, upright(&["Allotment"]));
                rename(&world, secret, "secret").await;
                if deleted != Deleted::Document {
                    assert_eq!(world.document(document).await.versions.len(), 1);
                    test.archive.move_to_trash(&world.actor, document).await.unwrap();
                }
                trash.empty(&world.actor, None).await.unwrap();
            }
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
        // An import still needs the lock for its note after its record says that it
        // has ended. The queue would not begin the next task then, and a test that
        // waits on this thread would stop the import while it has the lock.
        assert!(world.importer.is_tidy().await);
        let media = MediaStore::open(&world.importer.path("media")).unwrap();
        let lock = tokio::task::spawn_blocking(move || media.lock(Duration::from_secs(30)));
        let lock = lock.await.unwrap().unwrap();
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
