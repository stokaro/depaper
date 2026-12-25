//! The preferences of users, on every supported system.

mod common;

use common::{Test, TestDatabase};
use depaper_core::{Actor, Group, User};
use serde_json::{Map, Value, json};

fn object(value: Value) -> Map<String, Value> {
    let Value::Object(object) = value else {
        panic!("{value} is not an object");
    };
    object
}

on_every_system! {
    async fn preferences_come_back_as_they_were(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, bert) = (test.user("anna", &[]).await.0, test.user("bert", &[]).await.0);
        let (anna, bert) = (test.actor(anna).await, test.actor(bert).await);
        let read = async |actor: &Actor| test.archive.preferences(actor).await.unwrap();
        assert_eq!(read(&anna).await, Map::new());
        let texts = "\u{0} \u{1f5c4} \\ \" ' % ß";
        let one = object(json!({
            "a": { "b": [1, 1.5, -0.1, 0.1 + 0.2, 1e300, null, true, u64::MAX, i64::MIN] },
            "": texts,
            texts: {},
        }));
        test.archive.save_preferences(&anna, one.clone()).await.unwrap();
        let other = object(json!({ "c": 1 }));
        test.archive.save_preferences(&bert, other.clone()).await.unwrap();
        assert_eq!((read(&anna).await, read(&bert).await), (one, other.clone()));
        // The new object replaces the old one.
        test.archive.save_preferences(&anna, other.clone()).await.unwrap();
        assert_eq!(read(&anna).await, other);
        assert!(test.archive.save_preferences(&test.system, other).await.is_err());

        for old in ["null", "[1]", "3", "", "{"] {
            test.sql(&format!("UPDATE depaper_user_preferences SET settings = '{old}'")).await;
            assert_eq!(read(&anna).await, Map::new(), "{old}");
        }
    }

    async fn a_deleted_user_or_group_leaves_the_preferences(test: TestDatabase) {
        let test = Test::new(test).await;
        let (anna, bert) = (test.user("anna", &[]).await.0, test.user("bert", &[]).await.0);
        let (carl, _) = test.user("carl", &[]).await;
        let (gone, _) = test.user("gone", &[]).await;
        let group = test.group("group", &[]).await;
        let other_group = test.group("other", &[]).await;
        let preferences = |user: &[i64], owner: Value, group: &[i64]| object(json!({
            "permissions": {
                "default_owner": owner,
                "default_view_users": user,
                "default_view_groups": group,
                "default_edit_users": user,
                "default_edit_groups": group,
                "default_others": [gone, group],
            },
            "default_owner": gone,
            "text": "\"permissions\"",
        }));
        let strange = object(json!({ "permissions": [gone], "a": { "permissions": gone } }));
        let nobody = object(json!({ "permissions": { "default_owner": null } }));
        let (anna, bert) = (test.actor(anna).await, test.actor(bert).await);
        let carl = test.actor(carl).await;
        let full = preferences(&[gone, 99], json!(gone), &[other_group, group]);
        test.archive.save_preferences(&anna, full).await.unwrap();
        test.archive.save_preferences(&bert, strange.clone()).await.unwrap();
        test.archive.save_preferences(&carl, nobody.clone()).await.unwrap();

        test.archive.delete::<User>(&test.system, gone).await.unwrap();
        test.archive.delete::<Group>(&test.system, group).await.unwrap();
        let read = async |actor: &Actor| test.archive.preferences(actor).await.unwrap();
        let expected = {
            let mut expected = preferences(&[99], json!(null), &[other_group]);
            let permissions = expected["permissions"].as_object_mut().unwrap();
            // Null would mean that new objects have no owner, and everybody
            // could see them. Without the key, they belong to their author.
            permissions.remove("default_owner");
            // Only the known keys are lists of users and groups.
            permissions["default_others"] = json!([gone, [other_group, group]]);
            expected
        };
        assert_eq!(read(&anna).await, expected);
        assert_eq!(read(&bert).await, strange);
        // This user has chosen that new objects have no owner.
        assert_eq!(read(&carl).await, nobody);
    }
}
