//! The ZIP file of a bundle, from the order to the end of its task: overtaken orders,
//! files of an old installation, and a server that is killed again and again.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
#[path = "../../../crates/core/tests/common/files.rs"]
mod files;
mod importer;
mod killed;
#[path = "../../../crates/http/tests/common/zip.rs"]
mod zip;

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{NewDocument, NewFile, TestDatabase};
use depaper_core::{
    Actor, Archive, BundleInput, BundleStatus, LinkedFile, Object, PackedFile, ShareLinkBundle,
    Trash, Visited,
};
use depaper_database::Database;
use depaper_storage::{Folder, MediaStore};
use depaper_tasks::{Jobs, Limits};
use files::{Files, OldDatabase};
use importer::{Importer, PATIENCE, open, programs, settings};
use killed::{Server, read_database, server_settings, write_database};
use serde_json::json;
use tokio::time::sleep;
use zip::files_in_zip;

const NOTES: &str = "depaper_unfinished_bundle_files";

/// So large that a server can be killed while it packs the file.
const LARGE: u64 = 64 << 20;

/// Without the settings it is an empty test.
#[tokio::test(flavor = "multi_thread")]
async fn server_process() {
    let Some(server) = server_settings() else {
        return;
    };
    let folder = PathBuf::from(server["folder"].as_str().unwrap());
    let database = read_database(&server["database"]);
    let archive = Archive::new(Database::connect(&database).await.unwrap());
    let imports = open(
        archive.clone(),
        &folder,
        &programs(),
        &settings(),
        Duration::from_secs(60),
    );
    // As the start of the real server does it.
    let media = imports.media();
    media
        .lock(Duration::from_secs(10))
        .unwrap()
        .remove_leftovers();
    let limits = Limits {
        at_once: 1,
        time: Duration::from_secs(120),
        patience: PATIENCE,
    };
    let queue = imports.queue(limits, Jobs::default()).await.unwrap();
    Trash::new(archive.clone(), media.clone(), None, None)
        .finish()
        .await;
    archive.order_waiting_bundles().await.unwrap();
    queue.run(std::future::pending()).await;
}

struct World {
    importer: Importer,
    media: MediaStore,
    creator: Actor,
}

impl World {
    async fn new(raw: TestDatabase) -> Self {
        let importer = Importer::new(raw).await;
        let media = MediaStore::open(&importer.path("media")).unwrap();
        let rights = [
            "view_document",
            "view_sharelinkbundle",
            "add_sharelinkbundle",
        ];
        let (anna, _) = importer.test.user("anna", &rights).await;
        let creator = importer.test.actor(anna).await;
        Self {
            importer,
            media,
            creator,
        }
    }

    fn archive(&self) -> &Archive {
        &self.importer.test.archive
    }

    fn write(&self, folder: Folder, name: &str, content: &str) {
        let path = self.media.folder(folder).join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    async fn document(&self, title: &str) -> i64 {
        let document = NewDocument {
            file: NewFile {
                mime_type: "text/plain".into(),
                has_archive_file: false,
                ..NewFile::default()
            },
            ..NewDocument::titled(title)
        };
        let id = document.insert(&self.importer.test.database).await;
        self.write(Folder::Originals, &format!("{id:07}.txt"), title);
        id
    }

    async fn bundle(&self, files: &[i64]) -> ShareLinkBundle {
        let input = BundleInput {
            files: files.to_vec(),
            linked: LinkedFile::Archive,
            days: None,
        };
        let made = self
            .archive()
            .create_share_link_bundle(&self.creator, &input)
            .await;
        made.unwrap().object
    }

    async fn now(&self, bundle: &ShareLinkBundle) -> ShareLinkBundle {
        let found = self
            .archive()
            .get::<ShareLinkBundle>(&self.creator, bundle.id(), false)
            .await;
        found.unwrap().object
    }

    async fn end(&self, bundle: &ShareLinkBundle) -> ShareLinkBundle {
        let start = Instant::now();
        loop {
            let now = self.now(bundle).await;
            if matches!(now.status, BundleStatus::Ready | BundleStatus::Failed) {
                return now;
            }
            assert!(start.elapsed() < Duration::from_mins(3), "{now:?}");
            sleep(Duration::from_millis(50)).await;
        }
    }

    async fn file(&self, bundle: &ShareLinkBundle) -> PackedFile {
        match self.archive().visit_share_link(&bundle.slug).await.unwrap() {
            Visited::Packed(file) => file,
            other => panic!("there is no file: {other:?}"),
        }
    }

    /// The names and the contents of the files that a visitor gets.
    async fn packed(&self, bundle: &ShareLinkBundle) -> Vec<(String, String)> {
        let path = self.file(bundle).await.path;
        let path = self.media.folder(Folder::ShareLinkBundles).join(path);
        files_in_zip(&fs::read(path).unwrap()).into_iter().collect()
    }

    fn zip_files(&self) -> Vec<String> {
        names(&self.media.folder(Folder::ShareLinkBundles))
    }

    fn trash(&self) -> Trash {
        let old_files = self.importer.settings.old_files.clone();
        Trash::new(self.archive().clone(), self.media.clone(), None, old_files)
    }
}

fn names(folder: &Path) -> Vec<String> {
    let Ok(files) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.filter(|name| name != ".depaper-archive").collect();
    names.sort();
    names
}

on_every_system! {
    async fn the_last_order_wins(raw: TestDatabase) {
        let world = World::new(raw).await;
        let [one, two] = [world.document("One").await, world.document("Two").await];
        let [three, four] = [world.document("Three").await, world.document("Four").await];
        let bundle = world.bundle(&[one, two, three, four]).await;
        // Two permanent removals overtake the original order before the queue starts.
        let system = &world.importer.test.system;
        for document in [three, four] {
            world.archive().move_to_trash(system, document).await.unwrap();
            world.trash().empty(system, Some(&[document])).await.unwrap();
        }
        let working = world.importer.start().await;
        let ready = world.end(&bundle).await;
        assert_eq!(ready.status, BundleStatus::Ready, "{ready:?}");
        world.importer.test.wait_for(3, "depaper_tasks WHERE status = 'success'").await;
        let names: Vec<_> = world.packed(&bundle).await.into_iter().map(|(_, content)| content).collect();
        assert_eq!(names, ["One", "Two"]);
        assert_eq!(world.zip_files(), [format!("{}.zip", bundle.slug)]);
        world.importer.test.wait_for(0, NOTES).await;
        working.stop().await;
    }

    async fn a_bundle_without_a_task_gets_one(raw: TestDatabase) {
        let world = World::new(raw).await;
        let one = world.document("One").await;
        let mut bundles = Vec::new();
        for _ in 0..4 {
            bundles.push(world.bundle(&[one]).await);
        }
        // An old installation has bundles, and no task goes on with them.
        let test = &world.importer.test;
        test.sql(
            "DELETE FROM depaper_tasks WHERE id <> \
             (SELECT id FROM (SELECT MIN(id) AS id FROM depaper_tasks) AS first)"
        ).await;
        for (bundle, status) in bundles[1..].iter().zip(["pending", "processing", "failed"]) {
            test.sql(&format!(
                "UPDATE depaper_share_link_bundles SET status = '{status}' WHERE id = {}", bundle.id()
            )).await;
        }
        for expected in [3, 3] {
            world.archive().order_waiting_bundles().await.unwrap();
            test.wait_for(expected, "depaper_tasks").await;
        }
        let working = world.importer.start().await;
        for bundle in &bundles[..3] {
            assert_eq!(world.end(bundle).await.status, BundleStatus::Ready);
        }
        assert_eq!(world.now(&bundles[3]).await.status, BundleStatus::Failed);
        working.stop().await;
    }

    async fn a_file_of_the_old_installation_keeps_its_name(raw: TestDatabase) {
        let mut world = World::new(raw).await;
        let one = NewDocument::default().insert(&world.importer.test.database).await;
        let files = Files::with_media(&world.importer.path("media"));
        files.give(&world.importer.test.database, one, "a.pdf").await;
        let old = OldDatabase::default();
        world.importer.settings.old_files = Some(old.question());
        let of_old = world.bundle(&[one]).await;
        // The imported bundle has no Depaper task.
        world.importer.test.sql("DELETE FROM depaper_tasks").await;
        let own = world.bundle(&[one]).await;
        let name = format!("{}.zip", of_old.slug);
        world.write(Folder::ShareLinkBundles, &name, "old");
        let test = &world.importer.test;
        test.sql(&format!(
            "UPDATE depaper_share_link_bundles SET status = 'ready', file_path = '{name}', \
             size_bytes = 3, packing = 0, file_checksum = 'cba06b5736faf67e54b07b561eae94395e774c517a7d910a54369e1263ccfbd4' WHERE id = {}", of_old.id()
        )).await;
        test.sql("UPDATE depaper_installation SET takeover = 'finished'").await;
        old.names(&[(Folder::ShareLinkBundles, &name)]);
        assert_eq!(world.file(&of_old).await.path, name);

        world.archive().pack_share_link_bundle(&world.creator, of_old.id()).await.unwrap();
        let working = world.importer.start().await;
        for bundle in [&of_old, &own] {
            let ready = world.end(bundle).await;
            assert_eq!(ready.status, BundleStatus::Ready, "{ready:?}");
        }
        let new = world.file(&of_old).await.path;
        assert_eq!(new, format!("{}_01.zip", of_old.slug));
        let of_own = world.file(&own).await.path;
        assert_eq!(of_own, format!("{}.zip", own.slug));
        let mut all = vec![name.clone(), new.clone(), of_own.clone()];
        all.sort();
        test.wait_for(2, "depaper_tasks WHERE status = 'success'").await;
        assert_eq!(world.zip_files(), all);
        // A verified original still belongs to the old installation.
        test.wait_for(0, NOTES).await;
        old.names(&[]);
        world.trash().finish().await;
        assert_eq!(world.zip_files(), all);
        let path = world.media.folder(Folder::ShareLinkBundles).join(name);
        assert_eq!(fs::read(path).unwrap(), b"old");
        working.stop().await;
    }

    async fn a_killed_server_leaves_one_file(raw: TestDatabase) {
        let database = write_database(&raw.settings);
        let world = World::new(raw).await;
        let large = world.document("Large").await;
        let path = world.media.folder(Folder::Originals).join(format!("{large:07}.txt"));
        File::options().write(true).open(&path).unwrap().set_len(LARGE).unwrap();
        let bundle = world.bundle(&[large]).await;
        let test = &world.importer.test;
        let settings = json!({
            "folder": world.importer.folder.path(),
            "database": database,
        });
        let folder = world.media.folder(Folder::ShareLinkBundles);
        for _ in 0..2 {
            let mut server = Server::start(&settings);
            let start = Instant::now();
            while names(&folder).is_empty() {
                assert!(start.elapsed() < Duration::from_mins(2), "nobody packs the file");
                sleep(Duration::from_millis(5)).await;
            }
            assert!(matches!(
                world.archive().visit_share_link(&bundle.slug).await.unwrap(),
                Visited::NotReady
            ));
            server.kill();
        }
        let _server = Server::start(&settings);
        let ready = world.end(&bundle).await;
        assert_eq!(ready.status, BundleStatus::Ready, "{ready:?}");
        let file = world.file(&bundle).await;
        assert_eq!(world.zip_files(), [&*file.path]);
        let size = fs::metadata(folder.join(&file.path)).unwrap().len();
        assert_eq!(file.size, Some(size));
        let content = &world.packed(&bundle).await[0].1;
        assert_eq!(content.len() as u64, LARGE);
        test.wait_for(0, NOTES).await;
        world.trash().finish().await;
        assert_eq!(world.zip_files().len(), 1);
    }
}
