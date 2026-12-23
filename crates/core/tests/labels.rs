//! What the deletion of a correspondent, a type or a tag means for the rest.

mod common;
#[path = "common/log.rs"]
mod log;

use common::documents::insert;
use common::{NewDocument, Test, TestDatabase, holders, named, owned_by};
use depaper_core::{
    Correspondent, Date, Document, DocumentType, Editable, GrantsInput, Group, LabelInput, Month,
    SharingInput, Tag, User,
};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use log::Log;
use serde_json::json;

on_every_system! {
    async fn a_count_has_only_documents_that_the_reader_can_see(test: TestDatabase) {
        let test = Test::new(test).await;
        let rights = ["view_document", "view_correspondent"];
        let (anna, _) = test.user("anna", &rights).await;
        let (bert, _) = test.user("bert", &rights).await;
        let (carl, _) = test.user("carl", &["view_correspondent"]).await;
        let bank = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let of_year = |year| NewDocument {
            owner: Some(anna),
            correspondent: Some(bank),
            created: Date::from_calendar_date(year, Month::May, 5).unwrap(),
            ..Default::default()
        };
        let open = of_year(2020).insert(&test.database).await;
        of_year(2024).insert(&test.database).await;
        let view = common::all_of(&holders(&[bert], &[]));
        let grants = GrantsInput { view, change: Default::default() };
        let sharing = SharingInput { owner: None, grants: Some(grants) };
        let opened = test.archive.open::<Document>(&test.system, open).await.unwrap();
        opened.change(&Default::default(), &sharing, Default::default()).await.unwrap();
        for (user, count, year) in [(anna, 2, Some(2024)), (bert, 1, Some(2020)), (carl, 0, None)] {
            let actor = test.actor(user).await;
            let found = test.archive.get::<Correspondent>(&actor, bank, false).await.unwrap();
            let last = found.object.last_correspondence;
            assert_eq!((found.object.document_count, last.map(Date::year)), (count, year));
        }
    }

    async fn documents_stay_without_a_deleted_label(test: TestDatabase) {
        let test = Test::new(test).await;
        let bank = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let invoice = test.create::<DocumentType>(named("Invoice")).await.object.label.id;
        let document = NewDocument {
            correspondent: Some(bank),
            document_type: Some(invoice),
            ..Default::default()
        };
        let document = document.insert(&test.database).await;
        NewDocument::default().insert(&test.database).await;
        test.change::<Correspondent>(bank, named("Savings bank")).await;
        assert_eq!(test.search_updates().await, [document]);
        let input = LabelInput { match_text: Some("bank".into()), ..Default::default() };
        test.change::<Correspondent>(bank, input).await;
        assert!(test.search_updates().await.is_empty());

        test.archive.delete::<Correspondent>(&test.system, bank).await.unwrap();
        test.archive.delete::<DocumentType>(&test.system, invoice).await.unwrap();
        let found = test.archive.get::<Document>(&test.system, document, false).await.unwrap();
        let labels = (found.object.correspondent_id, found.object.document_type_id);
        assert_eq!(labels, (None, None));
        assert_eq!(test.search_updates().await, [document]);
        let entries = test.history(document).await;
        let changes: Vec<_> = entries.iter().map(common::HistoryEntry::changes).collect();
        let expected = [
            json!({ "correspondent": [bank.to_string(), "None"] }),
            json!({ "document_type": [invoice.to_string(), "None"] }),
        ];
        assert_eq!(changes, expected);
    }

    async fn a_workflow_without_its_filter_is_turned_off(test: TestDatabase) {
        let test = Test::new(test).await;
        let parent = test.tag("parent", None).await;
        let child = test.tag("child", Some(parent)).await;
        let kind = test.document_type("Invoice", owned_by(None)).await;
        let (anna, _) = test.user("anna", &[]).await;
        let of_anna = test.document_type("Letter", owned_by(Some(anna))).await;
        let team = test.group("team", &[]).await;
        let log = Log::start();
        let mut connection = test.database.connection().await.unwrap();
        // The tag and the type have different kinds of objects, but one can
        // have the ID of the other.
        for (id, filter, object, assigned) in [
            (1, "tag", child, kind),
            (2, "document_type", kind, child),
            (3, "tag", 999, child),
            (4, "user", anna, child),
            (5, "group", team, child),
        ] {
            // A name cannot look like the line of a failed sign-in.
            let name = format!("workflow\n`{id}`");
            let values = [
                ("id", id.into()),
                ("name", name.as_str().into()),
                ("position", id.into()),
                ("is_enabled", true.into()),
            ];
            insert(&mut connection, "depaper_workflows", values).await;
            let values = [
                ("id", id.into()),
                ("workflow_id", id.into()),
                ("position", 0.into()),
                ("kind", 2.into()),
                ("sources", "".into()),
                ("match_text", "".into()),
                ("match_algorithm", 0.into()),
                ("match_ignores_case", true.into()),
                ("schedule_offset_days", 0.into()),
                ("schedule_is_recurring", false.into()),
                ("schedule_interval_days", 1.into()),
                ("schedule_date_field", "added".into()),
            ];
            insert(&mut connection, "depaper_workflow_triggers", values).await;
            let values = [
                ("trigger_id", id.into()),
                ("role", "filter_has_tags".into()),
                ("object_kind", filter.into()),
                ("object_id", object.into()),
            ];
            insert(&mut connection, "depaper_workflow_trigger_objects", values).await;
            let mut values = vec![
                ("id", id.into()),
                ("workflow_id", id.into()),
                ("position", 0.into()),
                ("kind", 1.into()),
            ];
            for name in [
                "remove_all_tags", "remove_all_correspondents", "remove_all_document_types",
                "remove_all_storage_paths", "remove_all_custom_fields", "remove_all_owners",
                "remove_all_permissions", "ai_create_missing", "ai_overwrite_existing",
            ] {
                values.push((name, false.into()));
            }
            insert(&mut connection, "depaper_workflow_actions", values).await;
            let values = [
                ("action_id", id.into()),
                ("role", "assign".into()),
                ("object_kind", if filter == "tag" { "document_type" } else { "tag" }.into()),
                ("object_id", assigned.into()),
            ];
            insert(&mut connection, "depaper_workflow_action_objects", values).await;
        }
        drop(connection);
        let column = async |column, table| {
            let read = Query::select()
                .column(Alias::new(column))
                .from(Alias::new(table))
                .order_by(Alias::new(column), Order::Asc)
                .take();
            let mut connection = test.database.connection().await.unwrap();
            connection.fetch_all::<(i64,)>(&read).await.unwrap()
        };
        let enabled = async || {
            let read = Query::select()
                .column(Alias::new("id"))
                .from(Alias::new("depaper_workflows"))
                .and_where(Expr::col(Alias::new("is_enabled")).eq(true))
                .order_by(Alias::new("id"), Order::Asc)
                .take();
            let mut connection = test.database.connection().await.unwrap();
            connection.fetch_all::<(i64,)>(&read).await.unwrap()
        };
        test.archive.delete::<Tag>(&test.system, parent).await.unwrap();
        assert_eq!(enabled().await, [(2,), (3,), (4,), (5,)]);
        // The filter still shows what is missing.
        assert_eq!(column("trigger_id", "depaper_workflow_trigger_objects").await.len(), 5);
        assert_eq!(column("action_id", "depaper_workflow_action_objects").await, [(1,), (3,)]);
        test.archive.delete::<DocumentType>(&test.system, kind).await.unwrap();
        assert_eq!(enabled().await, [(3,), (4,), (5,)]);
        test.archive.delete::<Group>(&test.system, team).await.unwrap();
        assert_eq!(enabled().await, [(3,), (4,)]);

        // Somebody who owns objects stays, and so does the workflow.
        test.archive.delete::<User>(&test.system, anna).await.unwrap_err();
        assert_eq!(enabled().await, [(3,), (4,)]);
        assert_eq!(log.lines("is turned off now").len(), 3);
        test.archive.delete::<DocumentType>(&test.system, of_anna).await.unwrap();
        test.archive.delete::<User>(&test.system, anna).await.unwrap();
        assert_eq!(enabled().await, [(3,)]);
        assert_eq!(log.lines(r#"the workflow "workflow\n_4_" is turned off now"#).len(), 1);
    }
}

#[test]
fn a_name_that_is_taken_has_one_message() {
    assert_eq!(Correspondent::TAKEN, DocumentType::TAKEN);
    assert_eq!(Tag::TAKEN.0, "error");
}
