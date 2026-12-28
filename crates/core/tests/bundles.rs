//! Bundles of documents behind a share link, on every database: who can use them, and
//! which files go. The packing is in `apps/depaper/tests/bundles.rs`, and the rules for
//! users and visitors are in `crates/http/tests/share_link_bundles.rs`.

mod common;
#[path = "common/files.rs"]
mod files;

use common::{NewDocument, NewFile, Test, TestDatabase, everything};
use depaper_core::{
    Actor, BundleInput, BundleStatus, DatePart, Filter, LinkState, LinkTime, LinkedFile, Object,
    Order, Selection, ShareLinkBundle, Trash, Visited,
};
use depaper_storage::Folder;
use files::{Files, OldDatabase};

const BUNDLES: &str = "depaper_share_link_bundles";
const NOTES: &str = "depaper_unfinished_bundle_files";
const FOLDER: Folder = Folder::ShareLinkBundles;

const SHARES: [&str; 5] = [
    "view_document",
    "view_user",
    "view_sharelinkbundle",
    "add_sharelinkbundle",
    "delete_sharelinkbundle",
];

async fn bundle(test: &Test, actor: &Actor, files: &[i64], days: Option<i64>) -> ShareLinkBundle {
    let input = BundleInput {
        files: files.to_vec(),
        linked: LinkedFile::Archive,
        days,
    };
    let made = test.archive.create_share_link_bundle(actor, &input).await;
    made.unwrap().object
}

/// The bundle has this ZIP file, as if the queue had packed it.
async fn pack(test: &Test, files: &Files, bundle: &ShareLinkBundle) -> String {
    let name = format!("{}.zip", bundle.slug);
    files.write(FOLDER, &name, "packed");
    let checksum = files.media.checksum(FOLDER, &name).unwrap().sha256;
    let id = bundle.id();
    test.sql(&format!(
        "UPDATE {BUNDLES} SET status = 'ready', size_bytes = 6, file_path = '{name}', file_checksum = '{checksum}' WHERE id = {id}"
    ))
    .await;
    name
}

async fn visit(test: &Test, bundle: &ShareLinkBundle) -> Visited {
    test.archive.visit_share_link(&bundle.slug).await.unwrap()
}

async fn list(
    test: &Test,
    reader: &Actor,
    filters: Vec<Filter<ShareLinkBundle>>,
    order: Vec<Order<ShareLinkBundle>>,
) -> Vec<ShareLinkBundle> {
    let selection = Selection {
        filters,
        order,
        details: true,
        ..everything()
    };
    let list = test.archive.list(reader, selection).await.unwrap();
    list.objects.into_iter().map(|found| found.object).collect()
}

fn ids(bundles: &[ShareLinkBundle]) -> Vec<i64> {
    bundles.iter().map(Object::id).collect()
}

async fn share(test: &Test, document: i64, user: i64) {
    test.sql(&format!(
        "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, \
         can_change, can_delete) VALUES ('document', {document}, {user}, true, false, false)"
    ))
    .await;
}

fn state(bundle: &ShareLinkBundle) -> LinkState {
    bundle.details.as_ref().unwrap().state
}

on_every_system! {
    async fn an_unverified_snapshot_cannot_be_published_by_emptying_the_trash(test: TestDatabase) {
        let test = &Test::new(test).await;
        let files = Files::new();
        let (anna, _) = test.user("anna", &SHARES).await;
        let actor = test.actor(anna).await;
        let one = NewDocument::default().insert(&test.database).await;
        let two = NewDocument::default().insert(&test.database).await;
        files.give(&test.database, one, "one.pdf").await;
        files.give(&test.database, two, "two.pdf").await;
        let link = bundle(test, &actor, &[one, two], None).await;
        let name = pack(test, &files, &link).await;
        test.sql("DELETE FROM depaper_tasks").await;
        test.sql(&format!("UPDATE {BUNDLES} SET packing = 0, file_checksum = NULL")).await;
        test.archive.move_to_trash(&test.system, one).await.unwrap();
        files.trash(&test.archive).empty(&test.system, Some(&[one])).await.unwrap();
        test.archive.order_waiting_bundles().await.unwrap();
        test.wait_for(1, &format!("{BUNDLES} WHERE packing = 0 AND file_path IS NOT NULL")).await;
        test.wait_for(0, "depaper_tasks WHERE kind = 'build_share_link'").await;
        assert!(files.path(FOLDER, &name).exists());
        assert!(!matches!(visit(test, &link).await, Visited::Packed(_)));
    }

    async fn ready_files_remain_shared_when_the_creator_loses_access(test: TestDatabase) {
        let test = &Test::new(test).await;
        let files = Files::new();
        let (anna, _) = test.user("anna", &SHARES).await;
        let (berta, _) = test.user("berta", &SHARES).await;
        let actor = test.actor(anna).await;
        let of = |owner| NewDocument { owner, ..NewDocument::default() };
        let mut documents = Vec::new();
        for owner in [Some(anna), Some(berta), None] {
            documents.push(of(owner).insert(&test.database).await);
        }
        share(test, documents[1], anna).await;
        let [own, all] = [
            bundle(test, &actor, &documents[..1], None).await,
            bundle(test, &actor, &documents, None).await,
        ];
        assert_eq!(all.documents, documents);
        assert!(matches!(visit(test, &all).await, Visited::NotReady));
        for bundle in [&own, &all] {
            pack(test, &files, bundle).await;
            assert!(matches!(visit(test, bundle).await, Visited::Packed(_)));
        }
        assert_eq!(test.archive.stopped_share_links().await.unwrap(), (0, 0));

        test.sql("DELETE FROM depaper_object_user_grants").await;
        assert!(matches!(visit(test, &own).await, Visited::Packed(_)));
        assert!(matches!(visit(test, &all).await, Visited::Packed(_)));
        assert_eq!(test.archive.stopped_share_links().await.unwrap(), (0, 0));
        let shown = list(test, &test.system, vec![], vec![]).await;
        let states: Vec<_> = shown.iter().map(state).collect();
        assert_eq!(states, [LinkState::Works, LinkState::Works]);
        let creator = shown[1].details.as_ref().unwrap().creator.clone();
        assert_eq!(creator, Some((anna, "anna".into())));

        // Even a removed account leaves a ready file behind.
        test.sql(&format!("UPDATE {BUNDLES} SET owner_id = NULL")).await;
        assert!(matches!(visit(test, &own).await, Visited::Packed(_)));
        assert_eq!(test.archive.stopped_share_links().await.unwrap(), (0, 0));
    }

    async fn a_list_finds_bundles(test: TestDatabase) {
        let test = &Test::new(test).await;
        let (anna, _) = test.user("anna", &SHARES).await;
        let (berta, _) = test.user("berta", &SHARES).await;
        let [actor, other] = [test.actor(anna).await, test.actor(berta).await];
        let one = NewDocument::default().insert(&test.database).await;
        let two = NewDocument::default().insert(&test.database).await;
        let version = NewFile::default().insert_version(&test.database, two).await;
        let long = bundle(test, &actor, &[two, one], Some(30)).await.id();
        let endless = bundle(test, &actor, &[version], None).await.id();
        let short = bundle(test, &actor, &[one], Some(1)).await.id();
        let of_other = bundle(test, &other, &[one], None).await.id();
        test.sql(&format!("UPDATE {BUNDLES} SET status = 'failed' WHERE id = {short}")).await;

        let [by_creation, by_end, by_status] =
            [ShareLinkBundle::BY_CREATION, ShareLinkBundle::BY_END, ShareLinkBundle::BY_STATUS];
        for (order, expected) in [
            (vec![], [long, endless, short]),
            (vec![by_creation.descending()], [short, endless, long]),
            (vec![by_end], [short, long, endless]),
            (vec![by_status], [short, long, endless]),
        ] {
            assert_eq!(ids(&list(test, &actor, vec![], order).await), expected);
        }
        let at_creation = |part, value| {
            ShareLinkBundle::at_part(LinkTime::Creation, part, value, vec![])
        };
        for (filter, expected) in [
            (ShareLinkBundle::with_status(vec![BundleStatus::Failed]), vec![short]),
            (ShareLinkBundle::with_status(vec![BundleStatus::Ready]), vec![]),
            (ShareLinkBundle::with_documents(vec![one]), vec![long, short, of_other]),
            (ShareLinkBundle::with_documents(vec![version]), vec![endless]),
            (ShareLinkBundle::with_documents(vec![two, version]), vec![long, endless]),
            (ShareLinkBundle::at(LinkTime::End, 1..), vec![long, short]),
            (at_creation(DatePart::Month, 13), vec![]),
        ] {
            assert_eq!(ids(&list(test, &test.system, vec![filter], vec![]).await), expected);
        }
        let shown = list(test, &actor, vec![], vec![]).await;
        assert_eq!(shown[0].documents, [two, one]);
        assert_eq!(shown[1].documents, [version]);
        let states: Vec<_> = shown.iter().map(state).collect();
        assert_eq!(states, [LinkState::Waiting, LinkState::Waiting, LinkState::Failed]);
    }

    async fn a_zip_opened_before_a_rebuild_is_no_longer_shared(test: TestDatabase) {
        let test = &Test::new(test).await;
        let files = Files::new();
        let (anna, _) = test.user("anna", &SHARES).await;
        let actor = test.actor(anna).await;
        let document = NewDocument::default().insert(&test.database).await;
        let link = bundle(test, &actor, &[document], None).await;
        pack(test, &files, &link).await;
        let Visited::Packed(opened) = visit(test, &link).await else { panic!("no file") };
        assert!(opened.is_current(&visit(test, &link).await));
        test.archive.pack_share_link_bundle(&actor, link.id()).await.unwrap();
        assert!(!opened.is_current(&visit(test, &link).await));
        // Even a ZIP with identical content can be another packing.
        pack(test, &files, &link).await;
        assert!(!opened.is_current(&visit(test, &link).await));
    }

    async fn only_a_file_with_a_note_goes(test: TestDatabase) {
        let test = &Test::new(test).await;
        let files = Files::new();
        let trash = files.trash(&test.archive);
        let document = NewDocument::default().insert(&test.database).await;
        files.give(&test.database, document, "a.pdf").await;
        let (anna, _) = test.user("anna", &SHARES).await;
        let actor = test.actor(anna).await;
        let mut names = Vec::new();
        let mut bundles = Vec::new();
        for days in [None, None, Some(1), None] {
            let bundle = bundle(test, &actor, &[document], days).await;
            names.push(pack(test, &files, &bundle).await);
            bundles.push(bundle);
        }
        files.write(FOLDER, "other.zip", "of an administrator");
        let there = |name: &str| files.path(FOLDER, name).exists();

        let snapshot = files.media.begin_export().unwrap();
        test.archive.delete_share_link_bundle(&actor, bundles[0].id()).await.unwrap();
        test.archive.pack_share_link_bundle(&actor, bundles[1].id()).await.unwrap();
        test.sql(&format!("UPDATE {BUNDLES} SET expires_at = 1 WHERE expires_at IS NOT NULL")).await;
        assert!(matches!(visit(test, &bundles[2]).await, Visited::Expired));
        assert_eq!(test.archive.remove_expired_bundles().await.unwrap(), 1);
        for bundle in &bundles[..3] {
            assert!(!matches!(visit(test, bundle).await, Visited::Packed(_)));
        }
        // The export still has these files in its snapshot.
        trash.remove_bundle_files().await;
        for name in &names {
            assert!(there(name));
        }
        drop(snapshot);
        trash.finish().await;
        let found: Vec<_> = names.iter().map(|name| there(name)).collect();
        assert_eq!(found, [false, false, false, true]);
        assert!(there("other.zip"));
        test.wait_for(0, NOTES).await;
        assert!(matches!(visit(test, &bundles[3]).await, Visited::Packed(_)));
    }

    async fn a_file_of_the_old_installation_waits(test: TestDatabase) {
        let test = &Test::new(test).await;
        let files = Files::new();
        let document = NewDocument::default().insert(&test.database).await;
        files.give(&test.database, document, "a.pdf").await;
        test.sql("UPDATE depaper_installation SET takeover = 'finished'").await;
        let old = OldDatabase::default();
        let trash: Trash = files.trash_beside(&test.archive, old.question());
        let (anna, _) = test.user("anna", &SHARES).await;
        let actor = test.actor(anna).await;
        let [of_old, own] = [
            bundle(test, &actor, &[document], None).await,
            bundle(test, &actor, &[document], None).await,
        ];
        let names = [pack(test, &files, &of_old).await, pack(test, &files, &own).await];
        for bundle in [&of_old, &own] {
            test.archive.delete_share_link_bundle(&actor, bundle.id()).await.unwrap();
        }
        let there = || names.clone().map(|name| files.path(FOLDER, &name).exists());
        // Nobody can read the old database, so nobody knows what it needs.
        trash.remove_bundle_files().await;
        assert_eq!(there(), [true, true]);
        old.names(&[(FOLDER, &names[0])]);
        trash.remove_bundle_files().await;
        assert_eq!(there(), [true, false]);
        test.wait_for(1, NOTES).await;
        old.names(&[]);
        trash.remove_bundle_files().await;
        assert_eq!(there(), [false, false]);
        test.wait_for(0, NOTES).await;
    }

    async fn a_media_folder_that_is_away_keeps_the_notes(test: TestDatabase) {
        let test = &Test::new(test).await;
        let files = Files::new();
        let trash = files.trash(&test.archive);
        let document = NewDocument::default().insert(&test.database).await;
        // Only an import sets the number of the last document.
        test.sql("UPDATE depaper_installation SET last_document_id = 1").await;
        let (anna, _) = test.user("anna", &SHARES).await;
        let actor = test.actor(anna).await;
        let bundle = bundle(test, &actor, &[document], None).await;
        pack(test, &files, &bundle).await;
        std::fs::remove_file(files.path(FOLDER, &format!("{}.zip", bundle.slug))).unwrap();
        test.archive.delete_share_link_bundle(&actor, bundle.id()).await.unwrap();
        trash.remove_bundle_files().await;
        test.wait_for(1, NOTES).await;
        files.give(&test.database, document, "a.pdf").await;
        trash.remove_bundle_files().await;
        test.wait_for(0, NOTES).await;
    }
}
