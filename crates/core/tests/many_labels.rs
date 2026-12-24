//! One change of many tags, correspondents and document types: all of them, or
//! none.

mod common;

use common::{
    NewDocument, Test, TestDatabase, all_of, everything, grants, holders, input, named, owned_by,
};
use depaper_core::{
    Actor, Correspondent, DocumentType, Error, Grants, GrantsInput, HoldersInput, LabelSelection,
    ManyChanged, SharingInput, SharingWay, Tag, TagInput, TextMatch,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Query};
use serde_json::json;

const RIGHTS: [&str; 6] = [
    "view_tag",
    "change_tag",
    "delete_tag",
    "view_documenttype",
    "change_documenttype",
    "delete_documenttype",
];

/// Four types as in #191: of Bert, without an owner, of Anna, and of Anna with
/// the right for Bert to change it.
struct Types {
    own: i64,
    free: i64,
    foreign: i64,
    shared: i64,
}

impl Types {
    async fn new(test: &Test, anna: i64, bert: i64) -> Self {
        let shared = grants(holders(&[], &[]), holders(&[bert], &[]));
        let shared = SharingInput {
            owner: Some(Some(anna)),
            grants: Some(input(&shared)),
        };
        Self {
            own: test.document_type("own", owned_by(Some(bert))).await,
            free: test.document_type("free", owned_by(None)).await,
            foreign: test.document_type("foreign", owned_by(Some(anna))).await,
            shared: test.document_type("shared", shared).await,
        }
    }
}

async fn new_tag(test: &Test, name: &str, parent: Option<i64>, owner: Option<i64>) -> i64 {
    let input = TagInput {
        label: named(name),
        parent_id: Some(parent),
        ..Default::default()
    };
    let tag = test
        .archive
        .create::<Tag>(&test.system, input, owned_by(owner));
    tag.await.unwrap().shown().unwrap().object.label.id
}

/// The owner and the grants of a type.
async fn rights(test: &Test, id: i64) -> (Option<i64>, Grants) {
    let found = test.archive.get::<DocumentType>(&test.system, id, true);
    let sharing = found.await.unwrap().sharing.unwrap();
    (sharing.owner, sharing.grants.unwrap())
}

async fn types(test: &Test, actor: &Actor) -> Vec<i64> {
    let list = test.archive.list(actor, everything::<DocumentType>()).await;
    list.unwrap().all_ids.unwrap()
}

async fn tags(test: &Test) -> Vec<i64> {
    let list = test.archive.list(&test.system, everything::<Tag>()).await;
    list.unwrap().all_ids.unwrap()
}

fn problem<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    match result.unwrap_err() {
        Error::Invalid(problems) => problems.to_string(),
        error => panic!("{error:?}"),
    }
}

fn is_forbidden<T>(result: &Result<T, Error>) -> bool {
    matches!(result, Err(Error::Forbidden(_)))
}

fn to_see(users: &[i64]) -> SharingInput {
    let view = all_of(&holders(users, &[]));
    SharingInput {
        owner: None,
        grants: Some(GrantsInput {
            view,
            change: HoldersInput::default(),
        }),
    }
}

on_every_system! {
    async fn many_labels_go_together_or_stay(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        let (carl, _) = test.user("carl", &["view_documenttype"]).await;
        let (dora, _) = test.user("dora", &["delete_documenttype"]).await;
        let (emil, _) = test.user("emil", &[]).await;
        let Types { own, free, foreign, shared } = Types::new(&test, anna, bert).await;
        let all = [own, free, foreign, shared];
        let document = NewDocument { document_type: Some(own), ..Default::default() };
        let document = document.insert(&test.database).await;
        let delete = async |user, ids: &[i64]| {
            let actor = test.actor(user).await;
            let selection = LabelSelection::<DocumentType>::Ids(ids.into());
            test.archive.delete_labels(&actor, &selection).await
        };

        // Nothing tells Bert that there is a type which he cannot see.
        let hidden = problem(delete(bert, &[own, foreign]).await);
        assert_eq!(hidden, problem(delete(bert, &[own, 4711]).await));
        assert_eq!(hidden, problem(delete(bert, &[own, own]).await));
        assert!(hidden.starts_with("non_field_errors:"), "{hidden}");
        assert!(problem(delete(bert, &[]).await).starts_with("non_field_errors:"));
        assert!(is_forbidden(&delete(bert, &[own, shared]).await));
        // Who may not delete types learns only about the ones that he sees.
        assert_eq!(hidden, problem(delete(carl, &[foreign]).await));
        assert!(is_forbidden(&delete(carl, &[free]).await));
        for ids in [&[4711][..], &[free], &[foreign]] {
            assert!(is_forbidden(&delete(emil, ids).await));
        }
        assert_eq!(types(&test, &test.system).await, all);

        assert_eq!(delete(bert, &[free, own]).await.unwrap().ids, [own, free]);
        assert_eq!(types(&test, &test.system).await, [foreign, shared]);
        assert_eq!(test.search_updates().await, [document]);
        let entries = test.history(document).await;
        let change = json!({ "document_type": [own.to_string(), "None"] });
        assert_eq!(entries.iter().map(|entry| entry.changes()).collect::<Vec<_>>(), [change]);
        // The right to delete is enough. The one to see all types is another one.
        let free = test.document_type("free again", owned_by(None)).await;
        assert_eq!(delete(dora, &[free]).await.unwrap().ids, [free]);
        // An old installation can have a right to delete one object. It counts
        // here as for a single deletion.
        test.sql(&format!(
            "UPDATE depaper_object_user_grants SET can_delete = true WHERE object_id = {shared} \
             AND object_kind = 'document_type'"
        )).await;
        assert_eq!(delete(bert, &[shared]).await.unwrap().ids, [shared]);
    }

    async fn a_filter_selects_only_what_the_user_may_change(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        let as_bert = test.actor(bert).await;
        let Types { own, free, foreign, shared } = Types::new(&test, anna, bert).await;
        let named_like = |part: &str| {
            let name = TextMatch::Contains(part.into());
            LabelSelection::Matching(vec![DocumentType::with_name(name)])
        };
        let everything = LabelSelection::<DocumentType>::Matching(vec![]);

        // Bert may change the shared one, but he does not own it.
        let shared_with_carl = to_see(&[anna]);
        let refused = test.archive
            .share_labels(&as_bert, &everything, &shared_with_carl, SharingWay::Add).await;
        assert!(is_forbidden(&refused), "{refused:?}");
        assert!(rights(&test, own).await.1.view.users.is_empty());

        let gone = test.archive.delete_labels(&as_bert, &named_like("nothing")).await.unwrap();
        assert_eq!(gone, ManyChanged::default());
        let gone = test.archive.delete_labels(&as_bert, &named_like("OWN")).await.unwrap();
        assert_eq!(gone.ids, [own]);
        let gone = test.archive.delete_labels(&as_bert, &everything).await.unwrap();
        assert_eq!(gone.ids, [free]);
        assert_eq!(types(&test, &test.system).await, [foreign, shared]);
    }

    async fn many_tags_take_their_branches_along(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        let as_bert = test.actor(bert).await;
        let parent = new_tag(&test, "parent", None, Some(bert)).await;
        let child = new_tag(&test, "child", Some(parent), Some(anna)).await;
        let low = new_tag(&test, "low", Some(child), Some(bert)).await;
        let single = new_tag(&test, "single", None, Some(bert)).await;
        let other = new_tag(&test, "other", None, Some(anna)).await;
        let tagged = async |tags: Vec<i64>| {
            NewDocument { tags, ..Default::default() }.insert(&test.database).await
        };
        let documents = [tagged(vec![parent, child]).await, tagged(vec![single, other]).await];
        tagged(vec![other]).await;
        test.search_updates().await;
        let of_bert = LabelSelection::<Tag>::Ids(vec![single, parent]);
        let matching = LabelSelection::<Tag>::Matching(vec![]);

        // Bert does not see the child, and it is in the way.
        for selection in [&of_bert, &matching] {
            let refused = test.archive.delete_labels(&as_bert, selection).await.unwrap_err();
            assert!(refused.to_string().contains("another user"), "{refused}");
        }
        let refused = test.archive
            .share_labels(&as_bert, &matching, &to_see(&[anna]), SharingWay::Add).await;
        assert!(is_forbidden(&refused), "{refused:?}");
        assert_eq!(tags(&test).await, [parent, child, low, single, other]);
        assert!(test.search_updates().await.is_empty());

        // The grants go too. Another tag can get the same ID one day.
        let sharing = to_see(&[anna]);
        test.archive
            .share_labels(&test.system, &of_bert, &sharing, SharingWay::Add).await.unwrap();
        let of_lower = LabelSelection::<Tag>::Ids(vec![low, parent, single]);
        let gone = test.archive.delete_labels(&test.system, &of_lower).await.unwrap();
        let mut ids = gone.ids.clone();
        ids.sort_unstable();
        assert_eq!(ids, [parent, child, low, single]);
        assert_eq!(tags(&test).await, [other]);
        let left = Query::select()
            .column(Alias::new("object_id"))
            .from(Alias::new("depaper_object_user_grants"))
            .and_where(Expr::col(Alias::new("object_kind")).eq("tag"))
            .take();
        let mut connection = test.database.connection().await.unwrap();
        assert!(connection.fetch_all::<(i64,)>(&left).await.unwrap().is_empty());
        drop(connection);
        assert_eq!(test.search_updates().await, documents);
        let names = async |document| {
            let entries = test.history(document).await.into_iter();
            let names = entries.map(|entry| entry.changes()["tags"]["objects"][0].clone());
            let mut names: Vec<_> = names.map(|name| name.as_str().unwrap().to_owned()).collect();
            names.sort();
            names
        };
        assert_eq!(names(documents[0]).await, ["child", "parent"]);
        assert_eq!(names(documents[1]).await, ["single"]);
    }

    async fn rights_are_replaced_or_added(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut users = Vec::new();
        for name in ["anna", "bert", "carl"] {
            users.push(test.user(name, &RIGHTS).await.0);
        }
        let [anna, bert, carl] = users[..] else { unreachable!() };
        let team = test.group("team", &[]).await;
        let owned = SharingInput {
            owner: Some(Some(anna)),
            grants: Some(input(&grants(holders(&[bert], &[]), holders(&[], &[team])))),
        };
        let owned = test.document_type("owned", owned).await;
        let free = test.document_type("free", owned_by(None)).await;
        let untouched = test.document_type("untouched", to_see(&[bert])).await;
        // An old installation can have rights that nobody can use.
        test.sql(&format!(
            "INSERT INTO depaper_object_user_grants (object_kind, object_id, user_id, can_view, \
             can_change, can_delete) VALUES ('document_type', {free}, {carl}, false, true, true)"
        )).await;
        let before = rights(&test, untouched).await;
        let share = async |sharing: &SharingInput, way| {
            let both = LabelSelection::<DocumentType>::Ids(vec![owned, free]);
            test.archive.share_labels(&test.system, &both, sharing, way).await.unwrap()
        };
        let sharing = |owner, view: &[i64], change: &[i64]| {
            let grants = grants(holders(view, &[]), holders(change, &[]));
            SharingInput { owner, grants: Some(input(&grants)) }
        };

        share(&sharing(Some(Some(carl)), &[carl], &[bert]), SharingWay::Add).await;
        let expected = grants(holders(&[bert, carl], &[team]), holders(&[bert], &[team]));
        assert_eq!(rights(&test, owned).await, (Some(anna), expected));
        let expected = grants(holders(&[bert, carl], &[]), holders(&[bert], &[]));
        assert_eq!(rights(&test, free).await, (Some(carl), expected));
        // Nobody loses an owner while rights are added, and what is there stays.
        share(&sharing(Some(None), &[bert], &[]), SharingWay::Add).await;
        assert_eq!(rights(&test, free).await.0, Some(carl));
        assert_eq!(rights(&test, free).await.1.change.users, [bert]);

        // What the request leaves out stays, also the groups here.
        let only_users = SharingInput {
            owner: None,
            grants: Some(GrantsInput {
                view: HoldersInput { users: Some(vec![bert, anna]), groups: None },
                change: HoldersInput { users: Some(vec![anna]), groups: None },
            }),
        };
        share(&only_users, SharingWay::Replace).await;
        let expected = grants(holders(&[anna, bert], &[team]), holders(&[anna], &[team]));
        assert_eq!(rights(&test, owned).await, (Some(anna), expected));
        share(&sharing(Some(None), &[], &[]), SharingWay::Replace).await;
        for id in [owned, free] {
            assert_eq!(rights(&test, id).await, (None, Grants::default()));
        }
        assert_eq!(rights(&test, untouched).await, before);

        let wrong = sharing(Some(Some(4711)), &[bert, bert, 4712], &[]);
        let one = LabelSelection::<DocumentType>::Ids(vec![owned]);
        let refused = test.archive
            .share_labels(&test.system, &one, &wrong, SharingWay::Replace).await;
        let Err(Error::Invalid(problems)) = refused else { panic!("{refused:?}") };
        let mut fields: Vec<_> = problems.into_iter().map(|problem| problem.field).collect();
        fields.dedup();
        assert_eq!(fields, ["owner", "non_field_errors"]);
    }

    async fn whoever_gives_labels_away_hears_which_are_gone(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        let as_bert = test.actor(bert).await;
        let one = test.document_type("one", owned_by(Some(bert))).await;
        let two = test.document_type("two", owned_by(Some(bert))).await;
        let give = async |ids: Vec<i64>, view: &[i64]| {
            let sharing = SharingInput { owner: Some(Some(anna)), ..to_see(view) };
            let ids = LabelSelection::<DocumentType>::Ids(ids);
            test.archive.share_labels(&as_bert, &ids, &sharing, SharingWay::Replace).await
        };
        let given = give(vec![one], &[bert]).await.unwrap();
        assert_eq!(given, ManyChanged { ids: vec![one], hidden: vec![] });
        // The first one belongs to Anna now.
        assert!(is_forbidden(&give(vec![one, two], &[]).await));
        let given = give(vec![two], &[]).await.unwrap();
        assert_eq!(given, ManyChanged { ids: vec![two], hidden: vec![two] });

        let same = [
            test.document_type("same", owned_by(None)).await,
            test.document_type("same", owned_by(Some(bert))).await,
        ];
        let refused = problem(give(same.into(), &[]).await);
        assert!(refused.starts_with("error:"), "{refused}");
        assert_eq!(rights(&test, same[1]).await.0, Some(bert));
    }

    async fn two_changes_of_the_same_labels_both_count(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        for round in 0..8 {
            let mut ids = Vec::new();
            for number in 0..5 {
                ids.push(test.document_type(&format!("{round} {number}"), owned_by(None)).await);
            }
            let share = async |user, ids: Vec<i64>| {
                let ids = LabelSelection::<DocumentType>::Ids(ids);
                test.archive
                    .share_labels(&test.system, &ids, &to_see(&[user]), SharingWay::Add).await
            };
            let backwards: Vec<_> = ids.iter().rev().copied().collect();
            let (one, other) = tokio::join!(share(anna, ids.clone()), share(bert, backwards));
            one.unwrap();
            other.unwrap();
            for id in &ids {
                assert_eq!(rights(&test, *id).await.1.view.users, [anna, bert]);
            }
            // One deletion wins. The other request then has an ID that is gone.
            let delete = async |ids: &[i64]| {
                let ids = LabelSelection::<DocumentType>::Ids(ids.into());
                test.archive.delete_labels(&test.system, &ids).await
            };
            let (one, other) = tokio::join!(delete(&ids[..3]), delete(&ids[2..]));
            let left = types(&test, &test.system).await;
            match (one.is_ok(), other.is_ok()) {
                (true, false) => assert_eq!(left, ids[3..]),
                (false, true) => assert_eq!(left, ids[..2]),
                both => panic!("{both:?}"),
            }
            let rest = delete(&left).await.unwrap();
            assert_eq!(rest.ids, left);
        }
    }

    async fn a_document_gets_a_label_while_many_go_away(test: TestDatabase) {
        let test = Test::new(test).await;
        for round in 0..8 {
            let one = new_tag(&test, &format!("one {round}"), None, None).await;
            let two = new_tag(&test, &format!("two {round}"), None, None).await;
            let document = NewDocument::default().insert(&test.database).await;
            let tag = async {
                let change = depaper_core::BulkInput { add_tags: vec![two], ..Default::default() };
                test.archive.change_documents(&test.system, &[document], &change).await
            };
            let both = LabelSelection::<Tag>::Ids(vec![one, two]);
            let (gone, tagged) = tokio::join!(test.archive.delete_labels(&test.system, &both), tag);
            assert_eq!(gone.unwrap().ids, [one, two]);
            // The tag was there before, or it is missing now.
            let entries = test.history(document).await.len();
            assert_eq!(entries, if tagged.is_ok() { 2 } else { 0 });
        }
    }

    async fn a_correspondent_goes_like_the_others(test: TestDatabase) {
        let test = Test::new(test).await;
        let bank = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let document = NewDocument { correspondent: Some(bank), ..Default::default() };
        let document = document.insert(&test.database).await;
        let selection = LabelSelection::<Correspondent>::Ids(vec![bank]);
        test.archive.delete_labels(&test.system, &selection).await.unwrap();
        let found = test.archive.get::<depaper_core::Document>(&test.system, document, false).await;
        assert_eq!(found.unwrap().object.correspondent_id, None);
    }
}
