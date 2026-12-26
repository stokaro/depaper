//! Saved views: the rules that the API cannot show alone, on every system.

mod common;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use common::documents::insert;
use common::{Test, TestDatabase, holders, input, owned_by};
use depaper_core::{
    Actor, CustomField, CustomFieldInput, DataType, Error, FilterRule, Grants, SavedView,
    SavedViewInput, SharingInput,
};
use depaper_database::sea_query::{Alias, Order, Query};
use depaper_database::{folded, sort_key};
use depaper_texts::Text;
use futures_util::future::join_all;
use serde_json::{Value, json};

fn view(name: &str) -> SavedViewInput {
    SavedViewInput {
        name: Some(name.into()),
        rules: Some(Vec::new()),
        ..Default::default()
    }
}

fn columns(names: &[&str]) -> SavedViewInput {
    SavedViewInput {
        display_fields: Some(names.iter().map(ToString::to_string).collect()),
        ..Default::default()
    }
}

async fn create(
    test: &Test,
    actor: &Actor,
    input: SavedViewInput,
    owner: Option<i64>,
) -> Result<i64, Error> {
    let written = test
        .archive
        .create::<SavedView>(actor, input, owned_by(owner));
    Ok(written.await?.shown().unwrap().object.id)
}

async fn save(
    test: &Test,
    actor: &Actor,
    view: i64,
    input: SavedViewInput,
    sharing: SharingInput,
) -> Result<SavedView, Error> {
    let opened = test.archive.open::<SavedView>(actor, view).await?;
    let written = opened.save(input, sharing, Default::default()).await?;
    Ok(written.shown().unwrap().object)
}

async fn read(test: &Test, actor: &Actor, view: i64) -> SavedView {
    let found = test.archive.get::<SavedView>(actor, view, false).await;
    found.unwrap().object
}

async fn field(test: &Test, name: &str) -> i64 {
    let input = CustomFieldInput {
        name: Some(name.into()),
        data_type: Some(DataType::String),
        ..Default::default()
    };
    test.create::<CustomField>(input).await.object.id
}

/// The lists of a user, as the clients get them.
async fn lists(test: &Test, actor: &Actor) -> Value {
    let preferences = test.archive.preferences(actor).await.unwrap();
    preferences.get("saved_views").cloned().unwrap_or_default()
}

async fn put_lists(test: &Test, actor: &Actor, lists: Value) {
    let Value::Object(preferences) = json!({ "own": 1, "saved_views": lists }) else {
        unreachable!()
    };
    test.archive
        .save_preferences(actor, preferences)
        .await
        .unwrap();
}

fn is_taken<T: std::fmt::Debug>(result: Result<T, Error>) {
    let Err(Error::Invalid(problems)) = result else {
        panic!("{result:?}");
    };
    let problems: Vec<_> = problems.into_iter().collect();
    assert_eq!(problems.len(), 1);
    assert_eq!(
        (problems[0].field, &problems[0].message),
        ("error", &Text::NameTaken)
    );
}

/// A view of an old installation, whose owner has another one with this name.
async fn old_copy(test: &Test, id: i64, name: &str, copy: i32, owner: i64) {
    let mut connection = test.database.connection().await.unwrap();
    insert(
        &mut connection,
        "depaper_saved_views",
        [
            ("id", id.into()),
            ("name", name.into()),
            ("name_sort", sort_key(name).into()),
            ("name_fold", folded(name).into()),
            ("name_copy", copy.into()),
            ("icon", "funnel".into()),
            ("sort_reverse", false.into()),
            ("owner_id", owner.into()),
        ],
    )
    .await;
}

async fn name_copies(test: &Test) -> Vec<(i64, i32)> {
    let copies = Query::select()
        .columns(["id", "name_copy"].map(Alias::new))
        .from(Alias::new("depaper_saved_views"))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.fetch_all(&copies).await.unwrap()
}

const RIGHTS: [&str; 5] = [
    "view_savedview",
    "add_savedview",
    "change_savedview",
    "delete_savedview",
    "view_customfield",
];

on_every_system! {
    async fn the_rules_are_written_as_a_whole(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        // More than one statement can take.
        let rules: Vec<_> = (0..2500)
            .map(|number| FilterRule {
                rule_type: number % 51,
                value: (number % 7 != 0).then(|| format!("{number} ü")),
            })
            .collect();
        let input = SavedViewInput { rules: Some(rules.clone()), ..view("Many") };
        let many = create(&test, system, input, None).await.unwrap();
        let other = SavedViewInput { rules: Some(rules[..3].to_vec()), ..view("Few") };
        let few = create(&test, system, other, None).await.unwrap();
        assert_eq!(read(&test, system, many).await.rules, rules);

        let rename = SavedViewInput { name: Some("Name".into()), ..Default::default() };
        let renamed = save(&test, system, many, rename, SharingInput::default()).await.unwrap();
        assert_eq!((renamed.name.as_str(), &renamed.rules), ("Name", &rules));
        let one = SavedViewInput { rules: Some(rules[5..6].to_vec()), ..Default::default() };
        save(&test, system, many, one, SharingInput::default()).await.unwrap();
        assert_eq!(read(&test, system, many).await.rules, rules[5..6]);
        test.archive.delete::<SavedView>(system, many).await.unwrap();
        assert_eq!(read(&test, system, few).await.rules, rules[..3]);
    }

    async fn an_owner_cannot_use_a_name_twice(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        for (id, copy) in [(1, 0), (2, 1), (3, 2)] {
            old_copy(&test, id, "Old", copy, anna).await;
        }
        // An old view keeps its name through another change.
        let change = SavedViewInput { sort_reverse: Some(true), ..Default::default() };
        let changed = save(&test, system, 2, change, SharingInput::default()).await.unwrap();
        assert!(changed.sort_reverse && changed.name == "Old");
        let same = SavedViewInput { name: Some("Old".into()), ..Default::default() };
        save(&test, system, 2, same.clone(), SharingInput::default()).await.unwrap();
        assert_eq!(name_copies(&test).await, [(1, 0), (2, 1), (3, 2)]);

        // The first one goes away. The two others still have the name.
        let rename = SavedViewInput { name: Some("New".into()), ..Default::default() };
        save(&test, system, 1, rename.clone(), SharingInput::default()).await.unwrap();
        is_taken(create(&test, system, view("Old"), Some(anna)).await);
        is_taken(save(&test, system, 1, same.clone(), SharingInput::default()).await);
        is_taken(save(&test, system, 2, rename, SharingInput::default()).await);

        // A new owner has only one of them, and it is the first one there.
        let nothing = SavedViewInput::default;
        save(&test, system, 3, nothing(), owned_by(Some(bert))).await.unwrap();
        assert_eq!(name_copies(&test).await, [(1, 0), (2, 1), (3, 0)]);
        is_taken(save(&test, system, 2, nothing(), owned_by(Some(bert))).await);
        is_taken(create(&test, system, view("Old"), Some(bert)).await);
        // Views without an owner have names of their own.
        save(&test, system, 2, nothing(), owned_by(None)).await.unwrap();
        is_taken(create(&test, system, view("Old"), None).await);
        create(&test, system, view("Old"), Some(anna)).await.unwrap();
        create(&test, system, view("old"), Some(anna)).await.unwrap();
    }

    async fn two_new_views_with_one_name_are_one(test: TestDatabase) {
        let test = Test::new(test).await;
        for round in 0..10 {
            let name = format!("View {round}");
            let new = (0..4).map(|_| create(&test, &test.system, view(&name), None));
            let results = join_all(new).await;
            assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
            results.into_iter().filter(Result::is_err).for_each(is_taken);
        }
    }

    /// Each request changes one entry, and reads and writes the whole object.
    async fn no_entry_is_lost_when_a_user_shows_several_views_at_once(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let anna = test.actor(anna).await;
        let mut views = Vec::new();
        for number in 0..8 {
            views.push(create(&test, &anna, view(&format!("{number}")), None).await.unwrap());
        }
        let expected = |ids: &[i64]| ids.iter().copied().collect::<BTreeSet<_>>();
        let ids = async |list: &str| {
            let lists = lists(&test, &anna).await;
            let ids = lists[list].as_array().unwrap().iter();
            ids.map(|id| id.as_i64().unwrap()).collect::<BTreeSet<_>>()
        };
        // The first round makes the row of the user.
        for round in 0..10 {
            let is_shown = round % 2 == 0;
            let changes = views.iter().map(|view| {
                let input = SavedViewInput {
                    is_on_dashboard: Some(is_shown),
                    is_in_sidebar: Some(view % 2 == 0),
                    ..Default::default()
                };
                save(&test, &anna, *view, input, SharingInput::default())
            });
            for result in join_all(changes).await {
                assert_eq!(result.unwrap().is_on_dashboard, is_shown);
            }
            let shown = if is_shown { &views[..] } else { &[] };
            assert_eq!(ids("dashboard_views_visible_ids").await, expected(shown), "{round}");
            let even: Vec<_> = views.iter().copied().filter(|view| view % 2 == 0).collect();
            assert_eq!(ids("sidebar_views_visible_ids").await, expected(&even), "{round}");
        }
    }

    async fn a_flag_changes_only_its_own_entry(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        let (anna, bert) = (test.actor(anna).await, test.actor(bert).await);
        let own = create(&test, &anna, view("Own"), anna.user_id()).await.unwrap();
        let hidden = create(&test, &bert, view("Hidden"), bert.user_id()).await.unwrap();
        // One of the entries is a text, one is hidden from the user, and one
        // never existed.
        let own_text = own.to_string();
        put_lists(&test, &anna, json!({
            "dashboard_views_visible_ids": [hidden, 4711, own_text, "x"],
            "sidebar_views_visible_ids": null,
            "dashboard_views_sort_order": [own],
            "more": true,
        })).await;
        put_lists(&test, &bert, json!({ "dashboard_views_visible_ids": [hidden] })).await;
        let shown = read(&test, &anna, own).await;
        assert!(shown.is_on_dashboard && !shown.is_in_sidebar);
        let shown = read(&test, &bert, hidden).await;
        assert!(shown.is_on_dashboard && !shown.is_in_sidebar);
        assert!(!read(&test, &test.system, hidden).await.is_on_dashboard);

        let flags = |dashboard, sidebar| SavedViewInput {
            is_on_dashboard: dashboard,
            is_in_sidebar: sidebar,
            ..Default::default()
        };
        let sharing = SharingInput::default;
        save(&test, &anna, own, flags(Some(true), Some(true)), sharing()).await.unwrap();
        let mut expected = json!({
            "dashboard_views_visible_ids": [hidden, 4711, own_text, "x"],
            "sidebar_views_visible_ids": [own],
            "dashboard_views_sort_order": [own],
            "more": true,
        });
        assert_eq!(lists(&test, &anna).await, expected);
        save(&test, &anna, own, flags(Some(false), None), sharing()).await.unwrap();
        expected["dashboard_views_visible_ids"] = json!([hidden, 4711, "x"]);
        assert_eq!(lists(&test, &anna).await, expected);
        assert_eq!(test.archive.preferences(&anna).await.unwrap()["own"], 1);
        let of_bert = json!({ "dashboard_views_visible_ids": [hidden] });
        assert_eq!(lists(&test, &bert).await, of_bert);

        // The preferences of an old installation can have any form.
        for strange in [json!(5), json!([]), json!({ "sidebar_views_visible_ids": {} })] {
            put_lists(&test, &anna, strange).await;
            save(&test, &anna, own, flags(None, Some(true)), sharing()).await.unwrap();
            assert_eq!(lists(&test, &anna).await["sidebar_views_visible_ids"], json!([own]));
        }
    }

    async fn a_deleted_view_leaves_the_lists_of_all_users(test: TestDatabase) {
        let test = Test::new(test).await;
        let mut users = Vec::new();
        for name in ["anna", "bert", "cora"] {
            users.push(test.actor(test.user(name, &RIGHTS).await.0).await);
        }
        let mut views = Vec::new();
        for number in 0..6 {
            views.push(create(&test, &users[0], view(&format!("{number}")), None).await.unwrap());
        }
        for user in &users[..2] {
            put_lists(&test, user, json!({
                "dashboard_views_visible_ids": views,
                "sidebar_views_visible_ids": [views[1].to_string(), views[5]],
                "dashboard_views_sort_order": views,
                "sidebar_views_sort_order": [views[0]],
            })).await;
        }
        test.archive.delete::<SavedView>(&users[2], views[0]).await.unwrap();
        for user in &users[..2] {
            assert_eq!(lists(&test, user).await, json!({
                "dashboard_views_visible_ids": views[1..],
                "sidebar_views_visible_ids": [views[1].to_string(), views[5]],
                "dashboard_views_sort_order": views[1..],
                "sidebar_views_sort_order": [],
            }));
            assert_eq!(test.archive.preferences(user).await.unwrap()["own"], 1);
        }
        assert_eq!(lists(&test, &users[2]).await, Value::Null);

        // All of them write the same rows, and the last view changes its place
        // at the same moment.
        let deletions = views[1..5].iter();
        let deletions = deletions.map(|view| test.archive.delete::<SavedView>(&users[0], *view));
        let flag = SavedViewInput { is_on_dashboard: Some(false), ..Default::default() };
        let change = save(&test, &users[1], views[5], flag, SharingInput::default());
        let (deleted, changed) = tokio::join!(join_all(deletions), change);
        deleted.into_iter().for_each(Result::unwrap);
        assert!(!changed.unwrap().is_on_dashboard);
        for (user, dashboard) in [(&users[0], &views[5..]), (&users[1], &[])] {
            let lists = lists(&test, user).await;
            assert_eq!(lists["dashboard_views_visible_ids"], json!(dashboard));
            assert_eq!(lists["sidebar_views_visible_ids"], json!(views[5..]));
        }
    }

    async fn a_hidden_custom_field_is_like_a_missing_one(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS[..3]).await;
        let anna = test.actor(anna).await;
        let field = field(&test, "Field").await;
        let own = create(&test, &anna, view("Own"), anna.user_id()).await.unwrap();
        let mut texts = Vec::new();
        for id in [field, field + 1] {
            let name = format!("custom_field_{id}");
            let input = columns(&["title", &name]);
            let result = save(&test, &anna, own, input, SharingInput::default()).await;
            let Err(Error::Invalid(problems)) = result else {
                panic!("{result:?}");
            };
            let problems: Vec<_> = problems.into_iter().collect();
            assert_eq!((problems.len(), problems[0].field), (1, "non_field_errors"));
            texts.push(problems[0].message.to_string().replace(&id.to_string(), "ID"));
        }
        assert_eq!(texts[0], texts[1]);

        // Somebody else puts the field into the view. It stays there when the
        // client sends back what it got.
        let name = format!("custom_field_{field}");
        let input = columns(&[&name]);
        save(&test, &test.system, own, input, SharingInput::default()).await.unwrap();
        let input = columns(&[&name, "title"]);
        let saved = save(&test, &anna, own, input, SharingInput::default()).await.unwrap();
        assert_eq!(saved.display_fields(), Some(vec![name, "title".into()]));
    }

    async fn a_shared_view_has_the_rights_of_its_grants(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, _) = test.user("anna", &RIGHTS).await;
        let (bert, _) = test.user("bert", &RIGHTS).await;
        let (anna, bert) = (test.actor(anna).await, test.actor(bert).await);
        let own = create(&test, &anna, view("Own"), anna.user_id()).await.unwrap();
        let hidden = test.archive.get::<SavedView>(&bert, own, false).await;
        assert!(matches!(hidden, Err(Error::NotFound)), "{hidden:?}");
        let grants = Grants { view: holders(&[bert.user_id().unwrap()], &[]), ..Default::default() };
        let share = SharingInput { grants: Some(input(&grants)), ..Default::default() };
        save(&test, &anna, own, SavedViewInput::default(), share).await.unwrap();
        assert_eq!(read(&test, &bert, own).await.name, "Own");
        // Also the own dashboard needs the right to change the view.
        let flag = SavedViewInput { is_on_dashboard: Some(true), ..Default::default() };
        let refused = save(&test, &bert, own, flag, SharingInput::default()).await;
        assert!(matches!(refused, Err(Error::Forbidden(_))), "{refused:?}");
        assert_eq!(lists(&test, &bert).await, Value::Null);
        let refused = test.archive.delete::<SavedView>(&bert, own).await;
        assert!(matches!(refused, Err(Error::Forbidden(_))), "{refused:?}");
    }

    /// The deletion of a field and a change of a view at the same moment: #397.
    async fn no_view_keeps_the_column_of_a_deleted_field(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        // One view has the field already, the second one gets it, and the third one
        // gives it up. The fourth one is new.
        let has = create(&test, system, view("Has"), None).await.unwrap();
        let gets = create(&test, system, view("Gets"), None).await.unwrap();
        let drops = create(&test, system, view("Drops"), None).await.unwrap();
        let mut longest = Duration::ZERO;
        for round in 0..200 {
            let field = field(&test, &format!("Field {round}")).await;
            let name = format!("custom_field_{field}");
            let before = SavedViewInput {
                sort_field: Some(Some(name.clone())),
                ..columns(&["title", &name])
            };
            save(&test, system, has, before, SharingInput::default()).await.unwrap();
            save(&test, system, gets, columns(&["added"]), SharingInput::default()).await.unwrap();
            let before = columns(&["title", &name]);
            save(&test, system, drops, before, SharingInput::default()).await.unwrap();

            let new_name = format!("Has {round}");
            let rename = SavedViewInput { name: Some(new_name.clone()), ..Default::default() };
            let more = columns(&["title", &name, "note"]);
            let add = SavedViewInput {
                sort_field: Some(Some(name.clone())),
                ..columns(&[&name, "asn"])
            };
            let new = SavedViewInput {
                display_fields: Some(vec!["note".into(), name.clone()]),
                sort_field: Some(Some(name.clone())),
                ..view(&format!("New {round}"))
            };
            let start = Instant::now();
            let sharing = SharingInput::default;
            let (deleted, renamed, changed, added, dropped, created) = tokio::join!(
                test.archive.delete::<CustomField>(system, field),
                save(&test, system, has, rename, sharing()),
                save(&test, system, has, more, sharing()),
                save(&test, system, gets, add, sharing()),
                save(&test, system, drops, columns(&["asn", "owner"]), sharing()),
                create(&test, system, new, None),
            );
            longest = longest.max(start.elapsed());
            deleted.unwrap();
            renamed.unwrap();
            dropped.unwrap();
            let after = read(&test, system, drops).await;
            assert_eq!(after.display_fields().unwrap(), ["asn", "owner"], "round {round}");
            match created {
                Ok(new) => {
                    let after = read(&test, system, new).await;
                    assert_eq!(after.display_fields().unwrap(), ["note"], "round {round}");
                    assert_eq!(after.sort_field.as_deref(), Some("created"), "round {round}");
                }
                Err(Error::Invalid(_)) => {}
                Err(error) => panic!("round {round}: {error:?}"),
            }
            let is_refused = |result: Result<SavedView, Error>| match result {
                Ok(_) => false,
                Err(Error::Invalid(_)) => true,
                Err(error) => panic!("round {round}: {error:?}"),
            };
            let after = read(&test, system, has).await;
            assert_eq!(after.name, new_name);
            assert_eq!(after.sort_field.as_deref(), Some("created"));
            let expected: &[&str] = match is_refused(changed) {
                true => &["title"],
                false => &["title", "note"],
            };
            assert_eq!(after.display_fields().unwrap(), expected, "round {round}");
            let after = read(&test, system, gets).await;
            let (expected, order) = match is_refused(added) {
                true => ("added", None),
                false => ("asn", Some("created")),
            };
            assert_eq!(after.display_fields().unwrap(), [expected], "round {round}");
            assert_eq!(after.sort_field.as_deref(), order, "round {round}");
            let input = SavedViewInput { sort_field: Some(None), ..Default::default() };
            save(&test, system, gets, input, sharing()).await.unwrap();
        }
        assert!(longest < Duration::from_secs(10), "{longest:?}");
    }

    async fn a_view_has_room_for_many_columns(test: TestDatabase) {
        let test = Test::new(test).await;
        let system = &test.system;
        let id = create(&test, system, view("View"), None).await.unwrap();
        // The database gives out numbers up to the last one.
        let field = i64::MAX - 1;
        test.sql(&format!("UPDATE depaper_custom_fields SET id = {field} WHERE id = {}", {
            self::field(&test, "Field").await
        })).await;
        let name = format!("custom_field_{field}");
        let input = |count| columns(&vec![name.as_str(); count]);
        let saved = save(&test, system, id, input(1000), SharingInput::default()).await.unwrap();
        assert_eq!(saved.display_fields().unwrap().len(), 1000);
        let refused = save(&test, system, id, input(1001), SharingInput::default()).await;
        let Err(Error::Invalid(problems)) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(problems.into_iter().next().unwrap().field, "display_fields");
    }

    async fn a_view_without_other_columns_uses_the_usual_ones(test: TestDatabase) {
        let test = Test::new(test).await;
        let field = field(&test, "Only").await;
        let name = format!("custom_field_{field}");
        let input = SavedViewInput { ..columns(&[&name]) };
        let input = SavedViewInput { name: Some("View".into()), rules: Some(Vec::new()), ..input };
        let id = create(&test, &test.system, input, None).await.unwrap();
        test.archive.delete::<CustomField>(&test.system, field).await.unwrap();
        assert_eq!(read(&test, &test.system, id).await.display_fields(), None);
    }
}
