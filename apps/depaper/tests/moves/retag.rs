//! Run the maintenance operation without a server to rename files for it.

use depaper_core::{Kind, MatchAlgorithm, Retag};

use super::*;

fn rule(name: &str, text: &str) -> LabelInput {
    LabelInput {
        match_text: Some(text.into()),
        match_algorithm: Some(MatchAlgorithm::AnyWord),
        ..named(name)
    }
}

async fn tag(world: &World, name: &str, text: &str, parent: Option<i64>, inbox: bool) -> i64 {
    world
        .test
        .create::<Tag>(TagInput {
            label: if text.is_empty() {
                named(name)
            } else {
                rule(name, text)
            },
            parent_id: Some(parent),
            is_inbox_tag: Some(inbox),
            ..Default::default()
        })
        .await
        .object
        .label
        .id
}

async fn document(world: &World, id: i64) -> Document {
    let test = &world.test;
    test.archive
        .get::<Document>(&test.system, id, false)
        .await
        .unwrap()
        .object
}

#[tokio::test]
async fn retagging_checks_the_inbox_again_after_reading_a_batch() {
    let world = World::without_worker(sqlite().await, "{{ title }}", None).await;
    let inbox = tag(&world, "Inbox", "", None, true).await;
    tag(&world, "Letters", "letter", None, false).await;
    let input = NewDocument {
        tags: vec![inbox],
        ..Default::default()
    };
    let first = world.insert(&input, "first.pdf").await;
    let second = world.insert(&input, "second.pdf").await;
    // Simulate another user filing the second letter during the first change.
    world.test.sql(&format!(
        "CREATE TRIGGER file_letter AFTER INSERT ON depaper_document_tags WHEN NEW.document_id={first}
         BEGIN DELETE FROM depaper_document_tags WHERE document_id={second}; END"
    )).await;
    let options = Retag {
        kinds: vec![Kind::Tag],
        inbox_only: true,
        ..Default::default()
    };
    let mut ids = Vec::new();
    let seen = world
        .moves
        .retag(&options, |row| ids.push(row.id))
        .await
        .unwrap();
    assert_eq!(ids, [first]);
    assert_eq!(seen.checked, 1);
    assert!(document(&world, second).await.tags.is_empty());
}

#[tokio::test]
async fn retagging_applies_good_rules_despite_an_invalid_old_expression() {
    let world = World::without_worker(sqlite().await, "{{ title }}", None).await;
    let normal = tag(&world, "Letter", "letter", None, false).await;
    let broken = tag(&world, "Earlier", "ibis", None, false).await;
    world
        .test
        .sql(&format!(
            "UPDATE depaper_tags SET match_algorithm=4, match_text='[' WHERE id={broken}"
        ))
        .await;
    let input = NewDocument {
        tags: vec![broken],
        ..Default::default()
    };
    let id = world.insert(&input, "first.pdf").await;
    let options = Retag {
        kinds: vec![Kind::Tag],
        overwrite: true,
        ..Default::default()
    };
    let report = world.moves.retag(&options, |_| ()).await.unwrap();
    assert!(
        report
            .messages
            .iter()
            .any(|s| s.contains("could not check") && s.contains("Earlier"))
    );
    assert_eq!(document(&world, id).await.tags, [normal, broken]);
}

#[tokio::test]
async fn retagging_does_not_clear_automatic_labels_without_a_model() {
    let world = World::without_worker(sqlite().await, "{{ title }}", None).await;
    let learned = |name| LabelInput {
        match_algorithm: Some(MatchAlgorithm::Automatic),
        ..named(name)
    };
    let who = world
        .test
        .create::<Correspondent>(learned("Bank"))
        .await
        .object
        .label
        .id;
    let label = world
        .test
        .create::<Tag>(TagInput {
            label: learned("Saved"),
            ..Default::default()
        })
        .await
        .object
        .label
        .id;
    let input = NewDocument {
        correspondent: Some(who),
        tags: vec![label],
        ..Default::default()
    };
    let id = world.insert(&input, "old.pdf").await;
    let before = document(&world, id).await;
    let mut changes = vec![];
    for suggest in [true, false] {
        let options = Retag {
            kinds: vec![Kind::Tag, Kind::Correspondent],
            suggest,
            overwrite: true,
            ..Default::default()
        };
        world
            .moves
            .retag(&options, |row| changes.push(row))
            .await
            .unwrap();
    }
    assert!(changes.is_empty(), "{changes:?}");
    assert_eq!(document(&world, id).await, before);
}

on_every_system! {
    async fn retagging_uses_the_current_version_and_the_owners_labels(database: TestDatabase) {
        let world = World::without_worker(database, "{{ title }}", None).await;
        let test = &world.test;
        let (owner, _) = test.user("anna", &["view_tag"]).await;
        let (other, _) = test.user("paul", &["view_tag"]).await;
        let first = tag(&world, "First page", "pelican", None, false).await;
        let last = tag(&world, "Last page", "egret", None, false).await;
        let hidden = tag(&world, "Private", "egret", None, false).await;
        let previous = tag(&world, "Earlier", "ibis", None, false).await;
        test.sql(&format!("UPDATE depaper_tags SET owner_id={other} WHERE id IN ({hidden}, {previous})")).await;
        let letter = NewDocument {
            owner: Some(owner), tags: vec![previous],
            file: NewFile { text: "pelican".into(), ..Default::default() },
            ..Default::default()
        };
        let id = world.insert(&letter, "old.pdf").await;
        let file = NewFile { text: "egret".into(), ..Default::default() };
        let version = file.insert_version(&test.database, id).await;
        world.files.give(&test.database, version, "new.pdf").await;
        let options = Retag { kinds: vec![Kind::Tag], overwrite: true, ..Default::default() };
        let mut rows = vec![];
        world.moves.retag(&options, |row| rows.push(row)).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].added, [(Kind::Tag, "Last page".to_string())]);
        assert!(rows[0].removed.is_empty());
        let after = document(&world, id).await;
        assert_eq!(after.tags, [last, previous]);
        assert!(!after.tags.contains(&first));
    }

    async fn retagging_previews_then_moves_only_the_selected_document(database: TestDatabase) {
        let world = World::without_worker(database, "{{ title }}", None).await;
        let test = &world.test;
        let inbox = tag(&world, "Inbox", "eagle", None, true).await;
        let manual = tag(&world, "Manual", "", None, false).await;
        // A disabled rule can still have its old pattern after a takeover.
        test.sql(&format!("UPDATE depaper_tags SET match_algorithm=0, match_text='eagle' WHERE id={manual}")).await;
        let old = tag(&world, "Old", "giraffe", None, false).await;
        let parent = tag(&world, "Parent", "eagle", None, false).await;
        let kid = tag(&world, "Kid", "quokka", Some(parent), false).await;
        test.create::<Correspondent>(rule("Zebra", "zebra")).await;
        let first = test.create::<Correspondent>(rule("Bank", "wombat")).await.object.label.id;
        let path = test.create::<StoragePath>(StoragePathInput {
            label: rule("Animals", "quokka"),
            path: Some("Animals/{{ title }}".into()),
        }).await.object.label.id;
        let mut letter = NewDocument::default();
        letter.file.text = "quokka wombat zebra".into();
        let other = world.insert(&letter, "other.pdf").await;
        letter.tags = vec![inbox, manual, old];
        let id = world.insert(&letter, "before.pdf").await;
        let before = document(&world, id).await;
        let mut choice = Retag {
            kinds: vec![Kind::Correspondent, Kind::Tag, Kind::StoragePath, Kind::DocumentType],
            inbox_only: true, suggest: true, ..Default::default()
        };
        let mut changes = vec![];
        let preview = world.moves.retag(&choice, |row| changes.push(row)).await.unwrap();
        assert_eq!(preview.checked, 1);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].id, id);
        assert!(changes[0].added.iter().any(|(_, name)| name == "Kid"));
        assert!(changes[0].added.iter().any(|(_, name)| name == "Animals"));
        assert!(changes[0].removed.is_empty());
        assert_eq!(document(&world, id).await, before);
        assert_eq!(world.paths(id).await.0, "before.pdf");
        choice.suggest = false;
        let mut applied = Vec::new();
        world.moves.retag(&choice, |row| applied.push(row)).await.unwrap();
        assert_eq!(changes, applied);
        let after = document(&world, id).await;
        assert_eq!(after.tags, [inbox, manual, old, parent, kid]);
        assert_eq!(after.storage_path_id, Some(path));
        assert_eq!(after.correspondent_id, None);
        assert_eq!(world.right(id).await, both("Animals/Letter"));
        assert_eq!(world.open().await, 0);
        assert!(count(&world, "depaper_search_stamps").await > 0);
        assert!(count(&world, "depaper_live_events").await > 0);
        assert_eq!(world.paths(other).await.0, "other.pdf");

        choice.use_first = true;
        choice.kinds = vec![Kind::Correspondent];
        world.moves.retag(&choice, |_| ()).await.unwrap();
        assert_eq!(document(&world, id).await.correspondent_id, Some(first));
        choice.kinds = vec![Kind::Tag];
        choice.overwrite = true;
        let mut actual = Vec::new();
        world.moves.retag(&choice, |row| actual.push(row)).await.unwrap();
        assert_eq!(actual[0].removed, [(Kind::Tag, "Old".to_string())]);
        assert!(actual[0].added.is_empty());
        assert_eq!(document(&world, id).await.tags, [inbox, manual, parent, kid]);
        assert_eq!(world.moves.retag(&choice, |_| panic!("no further change")).await.unwrap().checked, 1);
        choice.id_range = Some((other, other));
        assert_eq!(world.moves.retag(&choice, |_| panic!("outside the range")).await.unwrap().checked, 0);
        choice.id_range = Some((id, id));
        choice.kinds = vec![Kind::Correspondent];
        test.sql("UPDATE depaper_correspondents SET match_text='koala'").await;
        world.moves.retag(&choice, |_| ()).await.unwrap();
        assert_eq!(document(&world, id).await.correspondent_id, None);
    }
}
