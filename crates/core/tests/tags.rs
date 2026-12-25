//! Tags, their tree, and what a change of the tree means for documents.

mod common;
#[path = "common/many.rs"]
mod many;

use std::time::Duration;

use common::{NewDocument, Test, TestDatabase, everything, named, owned_by};
use depaper_core::{
    Actor, Archive, BulkInput, Document, DocumentInput, Error, Found, Order, Page, Selection,
    SharingDetails, SharingInput, Tag, TagInput,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use serde_json::json;

const TAGS: [&str; 4] = ["view_tag", "add_tag", "change_tag", "delete_tag"];

fn below(parent: Option<i64>) -> TagInput {
    TagInput {
        parent_id: Some(parent),
        ..Default::default()
    }
}

async fn move_tag(archive: &Archive, tag: i64, parent: Option<i64>) -> Result<(), Error> {
    let system = Actor::system();
    let opened = archive.open::<Tag>(&system, tag).await?;
    let sharing = SharingInput::default();
    opened
        .save(below(parent), sharing, Default::default())
        .await
        .map(drop)
}

async fn tags_of(test: &Test, document: i64) -> Vec<i64> {
    let found = test.archive.get::<Document>(&test.system, document, false);
    found.await.unwrap().object.tags
}

async fn put_tags(test: &Test, document: i64, tags: &[i64]) -> Result<Vec<i64>, Error> {
    let input = DocumentInput {
        tags: Some(tags.into()),
        ..Default::default()
    };
    let opened = test
        .archive
        .open::<Document>(&test.system, document)
        .await?;
    let sharing = SharingInput::default();
    let found = opened.change(&input, &sharing, Default::default()).await?;
    Ok(found.shown().unwrap().object.tags)
}

/// The IDs of a tag and of everything below it, as an answer has them.
fn ids(tag: &Found<Tag>) -> Vec<i64> {
    let below = tag.object.children.iter().flat_map(ids);
    std::iter::once(tag.object.label.id).chain(below).collect()
}

fn is_wrong<T>(result: &Result<T, Error>, field: &str) -> bool {
    let Err(Error::Invalid(problems)) = result else {
        return false;
    };
    problems.to_string().starts_with(&format!("{field}:"))
}

on_every_system! {
    /// A folder and a barcode have only the name of a tag.
    async fn a_name_finds_or_makes_a_tag(database: TestDatabase) {
        let test = Test::new(database).await;
        let (user, _) = test.user("ada", &TAGS).await;
        let find = async |name: &str| test.archive.tag_named(&test.system, name).await;
        let bills = test.tag("Bills", None).await;
        let own = test.tag("Straße", None).await;
        test.sql(&format!("UPDATE depaper_tags SET owner_id = {user} WHERE id = {own}")).await;
        assert_eq!(find("bills").await.unwrap(), bills);
        assert_eq!(find("STRASSE").await.unwrap(), own);
        let shared = test.tag("strasse", None).await;
        assert_eq!(find("Straße").await.unwrap(), shared);

        let made = find("Rent").await.unwrap();
        assert_eq!(find("rent").await.unwrap(), made);
        let rent = test.archive.get::<Tag>(&test.system, made, false).await.unwrap().object;
        assert_eq!((&*rent.label.name, rent.parent_id), ("Rent", None));
        assert_eq!(test.owners("depaper_tags").await.iter().filter(|owner| owner.is_none()).count(), 3);
        assert!(is_wrong(&find(&"x".repeat(129)).await, "name"));

        // Several watchers can meet a new folder at the same moment.
        let (first, second, third) = tokio::join!(find("New"), find("New"), find("New"));
        let first = first.unwrap();
        assert_eq!((second.unwrap(), third.unwrap()), (first, first));
    }

    async fn a_tree_has_five_levels_and_no_circle(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut chain: Vec<i64> = Vec::new();
        for name in ["one", "two", "three", "four", "five"] {
            chain.push(test.tag(name, chain.last().copied()).await);
        }
        let input = TagInput { label: named("six"), ..below(Some(chain[4])) };
        let six = test.archive.create::<Tag>(&test.system, input, owned_by(None)).await;
        assert!(is_wrong(&six, "parent"));
        let root = test.archive.get::<Tag>(&test.system, chain[0], false).await.unwrap();
        assert_eq!(ids(&root), chain);

        for (tag, parent) in [
            (chain[0], chain[0]),
            (chain[0], chain[4]),
            (chain[1], chain[2]),
            (chain[0], 999),
        ] {
            let moved = move_tag(&test.archive, tag, Some(parent)).await;
            assert!(is_wrong(&moved, "parent"), "{tag} below {parent}: {moved:?}");
        }
        // Three levels fit below the second level, and not below the third.
        let top = test.tag("a", None).await;
        let middle = test.tag("b", Some(top)).await;
        let low = test.tag("c", Some(middle)).await;
        assert!(is_wrong(&move_tag(&test.archive, top, Some(chain[2])).await, "parent"));
        move_tag(&test.archive, top, Some(chain[1])).await.unwrap();
        let root = test.archive.get::<Tag>(&test.system, chain[0], false).await.unwrap();
        assert_eq!(ids(&root), [chain[0], chain[1], top, middle, low, chain[2], chain[3], chain[4]]);
    }

    async fn a_list_shows_each_tag_and_its_branch(test: TestDatabase) {
        let test = Test::new(test).await;
        let root = test.tag("root", None).await;
        let (b, a) = (test.tag("b", Some(root)).await, test.tag("A", Some(root)).await);
        let low = test.tag("low", Some(b)).await;
        let other = test.tag("other", None).await;

        let list = async |filters, order: Vec<Order<Tag>>, page_size| {
            let selection = Selection {
                filters,
                order,
                page: Page::Number(1),
                page_size,
                with_all_ids: true,
                is_top: false,
                sharing: SharingDetails::GRANTS,
                details: (),
            };
            test.archive.list(&test.system, selection).await.unwrap()
        };
        let all = list(vec![], vec![Tag::BY_NAME], 100).await;
        assert_eq!((all.count, all.count_with_descendants), (5, Some(5)));
        let branches: Vec<_> = all.objects.iter().map(ids).collect();
        assert_eq!(branches, [vec![a], vec![b, low], vec![low], vec![other], vec![root, a, b, low]]);
        let below = &all.objects[4].object.children[1].object.children[0];
        assert!(below.sharing.as_ref().unwrap().grants.is_some(), "{below:?}");

        let backwards = list(vec![Tag::is_root(true)], vec![Tag::BY_NAME.descending()], 1).await;
        assert_eq!(ids(&backwards.objects[0]), [root, b, low, a]);
        assert_eq!((backwards.count, backwards.count_with_descendants), (2, Some(5)));
        assert_eq!(backwards.all_ids.unwrap(), [root, other, low, b, a]);
        let below = list(vec![Tag::is_root(false)], vec![Tag::BY_NAME], 100).await;
        assert_eq!((below.count, below.count_with_descendants), (3, Some(3)));
    }

    async fn a_branch_with_a_tag_of_somebody_else_cannot_be_deleted(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &TAGS).await;
        let (bert, _) = test.user("bert", &TAGS).await;
        let bert = test.actor(bert).await;
        let create = async |name: &str, parent, owner| {
            let input = TagInput { label: named(name), ..below(parent) };
            let tag = test.archive.create::<Tag>(&test.system, input, owned_by(owner)).await;
            tag.unwrap().shown().unwrap().object.label.id
        };
        let parent = create("parent", None, bert.user_id()).await;
        let child = create("child", Some(parent), Some(anna)).await;
        let document = NewDocument { tags: vec![parent, child], ..Default::default() };
        let document = document.insert(&test.database).await;

        let seen = test.archive.get::<Tag>(&bert, parent, false).await.unwrap();
        assert_eq!(ids(&seen), [parent]);
        let own = create("own", None, bert.user_id()).await;
        let middle = create("middle", Some(own), bert.user_id()).await;
        let shared = create("shared", Some(middle), Some(anna)).await;
        let above = create("above", None, bert.user_id()).await;
        let hidden = create("hidden", Some(above), Some(anna)).await;
        let below_hidden = create("below hidden", Some(hidden), Some(anna)).await;
        let free = create("free", None, bert.user_id()).await;
        create("free child", Some(free), bert.user_id()).await;
        for tag in [shared, below_hidden] {
            test.sql(&format!(
                "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, \
                 can_view, can_change, can_delete) VALUES ('tag', {tag}, {}, true, false, false)",
                bert.user_id().unwrap()
            )).await;
        }
        let list = test.archive.list(&bert, everything::<Tag>()).await.unwrap();
        let may_delete = |id| {
            let mut tags = list.objects.iter();
            let tag = tags.find(|tag| tag.object.label.id == id).unwrap();
            tag.sharing.as_ref().unwrap().access.unwrap().delete
        };
        // A tag that Bert sees is in the way, on each level.
        for tag in [own, middle, shared] {
            assert!(!may_delete(tag), "{tag}");
        }
        // Nothing may tell Bert that there is a hidden tag, until a deletion is refused.
        for tag in [parent, above, free] {
            assert!(may_delete(tag), "{tag}");
        }
        for tag in [own, parent, above] {
            let refused = test.archive.delete::<Tag>(&bert, tag).await.unwrap_err();
            assert!(refused.to_string().contains("other users"), "{refused}");
        }
        test.archive.delete::<Tag>(&bert, free).await.unwrap();
        for tag in [own, above] {
            test.archive.delete::<Tag>(&test.system, tag).await.unwrap();
        }
        assert_eq!(tags_of(&test, document).await, [parent, child]);

        test.sql(&format!(
            "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, \
             can_change, can_delete) VALUES ('tag', {child}, {anna}, true, true, false)"
        )).await;
        test.search_updates().await;
        test.archive.delete::<Tag>(&test.system, parent).await.unwrap();
        let left = test.archive.list(&test.system, everything::<Tag>()).await.unwrap();
        assert_eq!(left.count, 0);
        assert!(tags_of(&test, document).await.is_empty());
        assert_eq!(test.search_updates().await, [document]);
        let entries = test.history(document).await;
        assert_eq!(entries.len(), 2);
        for (entry, name) in entries.iter().zip(["parent", "child"]) {
            let tags = json!({ "type": "m2m", "operation": "delete", "objects": [name] });
            assert_eq!(entry.changes()["tags"], tags);
        }
    }

    async fn hidden_tags_and_documents_do_not_show(test: TestDatabase) {
        let test = Test::new(test).await;
        let rights = [&TAGS[..], &["view_document"]].concat();
        let (anna, _) = test.user("anna", &rights).await;
        let (bert, _) = test.user("bert", &rights).await;
        let as_bert = test.actor(bert).await;
        let create = async |name: &str, parent, owner| {
            let input = TagInput { label: named(name), ..below(parent) };
            let tag = test.archive.create::<Tag>(&test.system, input, owned_by(owner)).await;
            tag.unwrap().shown().unwrap().object.label.id
        };
        let hidden = create("hidden", None, Some(anna)).await;
        let seen = create("seen", Some(hidden), Some(bert)).await;
        let child = create("child", Some(seen), Some(anna)).await;
        let below_child = create("below", Some(child), Some(bert)).await;
        for owner in [Some(anna), Some(bert)] {
            let tags = vec![hidden, seen];
            let document = NewDocument { owner, tags, ..Default::default() };
            document.insert(&test.database).await;
        }

        let mut selection = everything::<Tag>();
        selection.order = vec![Tag::BY_NAME];
        let list = test.archive.list(&as_bert, selection).await.unwrap();
        let branches: Vec<_> = list.objects.iter().map(ids).collect();
        assert_eq!(branches, [vec![below_child], vec![seen]]);
        assert_eq!((list.count, list.count_with_descendants), (2, Some(2)));
        assert_eq!(list.all_ids.unwrap(), [below_child, seen]);
        assert_eq!(list.objects[1].object.document_count, 1);

        // A new hidden parent is like a missing one. The old one stays, because
        // a client sends back what it got.
        let save = async |tag, input| {
            let opened = test.archive.open::<Tag>(&as_bert, tag).await?;
            opened.save(input, SharingInput::default(), Default::default()).await
        };
        let message = async |parent: i64| {
            let refused = save(below_child, below(Some(parent))).await.unwrap_err();
            refused.to_string().replace(&parent.to_string(), "?")
        };
        assert_eq!(message(hidden).await, message(999).await);
        let same = TagInput { label: named("new name"), ..below(Some(hidden)) };
        let same = save(seen, same).await.unwrap().shown().unwrap().object;
        assert_eq!((same.label.name.as_str(), same.parent_id), ("new name", Some(hidden)));
        assert!(same.children.is_empty());
    }

    async fn a_new_parent_comes_to_the_documents(test: TestDatabase) {
        let test = Test::new(test).await;
        let p = test.tag("P", None).await;
        let q = test.tag("Q", Some(p)).await;
        let x = test.tag("X", None).await;
        let with = async |tags: &[i64]| {
            let document = NewDocument { tags: tags.into(), ..Default::default() };
            document.insert(&test.database).await
        };
        let (one, two, other) = (with(&[x]).await, with(&[p, x]).await, with(&[p]).await);
        let trashed = with(&[x]).await;
        test.archive.move_to_trash(&test.system, trashed).await.unwrap();
        test.search_updates().await;
        let modified_at = async |document| {
            let document = test.archive.get::<Document>(&test.system, document, false).await;
            document.unwrap().object.modified_at
        };
        let before = (modified_at(one).await, modified_at(other).await);

        move_tag(&test.archive, x, Some(q)).await.unwrap();
        assert!(modified_at(one).await > before.0);
        assert_eq!(modified_at(other).await, before.1);
        for document in [one, two] {
            assert_eq!(tags_of(&test, document).await, [p, q, x]);
        }
        assert_eq!(tags_of(&test, other).await, [p]);
        assert_eq!(test.search_updates().await, [one, two, trashed]);
        let entries = test.history(two).await;
        assert_eq!(entries.len(), 1);
        let tags = json!({ "type": "m2m", "operation": "add", "objects": ["Q"] });
        assert_eq!(entries[0].changes(), json!({ "tags": tags }));
        assert_eq!(test.history(one).await.len(), 2);

        move_tag(&test.archive, x, None).await.unwrap();
        assert_eq!(tags_of(&test, one).await, [p, q, x]);
        // The search reads the names and the tree of the tags when it needs them.
        test.change::<Tag>(q, TagInput { label: named("new"), ..Default::default() }).await;
        assert!(test.search_updates().await.is_empty());
    }

    /// The table in #97.
    async fn the_tags_of_a_branch_come_and_go_together(test: TestDatabase) {
        let test = Test::new(test).await;
        let p = test.tag("P", None).await;
        let q = test.tag("Q", Some(p)).await;
        let s = test.tag("S", Some(q)).await;
        let x = test.tag("X", None).await;
        let document = NewDocument::default().insert(&test.database).await;
        let other = NewDocument::default().insert(&test.database).await;
        for (list, expected) in [
            (&[s][..], &[p, q, s][..]),
            (&[s, x], &[x]),
            (&[q, s, x], &[p, q, s, x]),
            (&[], &[]),
        ] {
            put_tags(&test, document, list).await.unwrap();
            assert_eq!(tags_of(&test, document).await, expected, "{list:?}");
        }

        put_tags(&test, document, &[x]).await.unwrap();
        let administrator = &many::administrator(&test).await;
        let both = [document, other];
        for (remove_tags, add_tags, expected) in [
            (vec![], vec![s], [&[p, q, s, x][..], &[p, q, s][..]]),
            (vec![q], vec![], [&[p, x], &[p]]),
            (vec![p], vec![s], [&[p, q, s, x], &[p, q, s]]),
            (vec![p, x], vec![], [&[], &[]]),
        ] {
            test.search_updates().await;
            let input = BulkInput { remove_tags, add_tags, ..Default::default() };
            let changed = many::change_documents(&test, administrator, &both, &input).await;
            changed.unwrap().unwrap();
            for (document, expected) in both.iter().zip(expected) {
                assert_eq!(tags_of(&test, *document).await, expected, "{input:?}");
            }
            assert_eq!(test.search_updates().await, both);
        }
        // The history has only what changed.
        let entries = test.history(other).await;
        assert_eq!(entries.last().unwrap().changes(), json!({ "tags": {
            "type": "m2m", "operation": "delete", "objects": ["P", "Q", "S"],
        } }));
    }

    async fn two_moves_at_the_same_moment_make_no_circle(test: TestDatabase) {
        let test = Test::new(test).await;
        let (a, b) = (test.tag("a", None).await, test.tag("b", None).await);
        for _ in 0..10 {
            let (one, other) = tokio::join!(
                move_tag(&test.archive, a, Some(b)),
                move_tag(&test.archive, b, Some(a)),
            );
            assert_ne!(one.is_ok(), other.is_ok(), "{one:?} {other:?}");
            assert!(is_wrong(&one, "parent") || is_wrong(&other, "parent"));
            move_tag(&test.archive, a, None).await.unwrap();
            move_tag(&test.archive, b, None).await.unwrap();
        }
    }

    async fn a_document_gets_a_tag_while_the_tag_moves_or_goes_away(test: TestDatabase) {
        let test = Test::new(test).await;
        let p = test.tag("P", None).await;
        let document = NewDocument::default().insert(&test.database).await;
        for round in 0..10 {
            let x = test.tag(&format!("X {round}"), None).await;
            let only = [x];
            let (moved, tagged) = tokio::join!(
                move_tag(&test.archive, x, Some(p)),
                put_tags(&test, document, &only),
            );
            moved.unwrap();
            tagged.unwrap();
            assert_eq!(tags_of(&test, document).await, [p, x]);

            put_tags(&test, document, &[]).await.unwrap();
            let (deleted, tagged) = tokio::join!(
                test.archive.delete::<Tag>(&test.system, x),
                put_tags(&test, document, &only),
            );
            deleted.unwrap();
            assert!(tagged.is_ok() || is_wrong(&tagged, "tags"), "{tagged:?}");
            assert!(!tags_of(&test, document).await.contains(&x));
            put_tags(&test, document, &[]).await.unwrap();
        }
    }

    async fn the_history_knows_the_tags_after_changes_at_the_same_moment(test: TestDatabase) {
        let test = Test::new(test).await;
        let p = test.tag("P", None).await;
        for round in 0..20 {
            let x = test.tag(&format!("X {round}"), None).await;
            let document = NewDocument { tags: vec![x], ..Default::default() };
            let document = document.insert(&test.database).await;
            let (changed, other) = tokio::join!(put_tags(&test, document, &[]), async {
                match round % 2 {
                    0 => move_tag(&test.archive, x, Some(p)).await,
                    _ => test.archive.delete::<Tag>(&test.system, x).await,
                }
            });
            changed.unwrap();
            other.unwrap();
            assert!(tags_of(&test, document).await.is_empty());
            // Each tag comes and goes in turns. X was there at the beginning.
            let mut tags = vec![format!("X {round}")];
            for entry in test.history(document).await {
                let change = &entry.changes()["tags"];
                for name in change["objects"].as_array().unwrap() {
                    let name = name.as_str().unwrap();
                    let is_added = change["operation"] == "add";
                    assert_ne!(tags.iter().any(|tag| tag == name), is_added, "{round}: {change}");
                    match is_added {
                        true => tags.push(name.into()),
                        false => tags.retain(|tag| tag != name),
                    }
                }
            }
            assert!(tags.is_empty(), "{round}: {tags:?}");
        }
    }
}

/// When a list has nearly all rows of a table, MariaDB prefers to read the
/// whole table.
async fn a_document_gets_tags_while_another_tag_is_locked(system: System) {
    let test = Test::new(TestDatabase::create(system).await).await;
    let document = NewDocument::default().insert(&test.database).await;
    let mut tags = Vec::new();
    for number in 0..20 {
        tags.push(test.tag(&format!("tag {number}"), None).await);
    }
    let locked = tags.remove(7);
    let lock = Query::update()
        .table(Alias::new("depaper_tags"))
        .value(Alias::new("name"), "locked")
        .and_where(Expr::col(Alias::new("id")).eq(locked))
        .take();
    let mut other = test.database.begin().await.unwrap();
    assert_eq!(other.execute(&lock).await.unwrap(), 1);
    let change = put_tags(&test, document, &tags);
    let put = tokio::time::timeout(Duration::from_secs(20), change).await;
    let put = put.expect("the change waits for a tag that it does not need");
    assert_eq!(put.unwrap(), tags);
    drop(other);
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_document_gets_tags_while_another_tag_is_locked_with_postgres() {
    a_document_gets_tags_while_another_tag_is_locked(System::Postgres).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_document_gets_tags_while_another_tag_is_locked_with_mariadb() {
    a_document_gets_tags_while_another_tag_is_locked(System::MariaDb).await;
}
