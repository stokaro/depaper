//! Workflows that run some days before or after a date of a document. `workflow_runs.rs` has
//! the filters and the actions.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use common::documents::NewDocument;
use common::{Test, TestDatabase};
use depaper_core::{
    CustomField, CustomFieldInput, DataType, Date, ScheduledRuns, Workflow, WorkflowActionInput,
    WorkflowInput, WorkflowTriggerInput,
};
use depaper_database::sea_query::{Alias, Order, Query};
use importer::Importer;

const SCHEDULED: i32 = 4;
const DAY: i64 = 24 * 60 * 60 * 1_000_000;

fn now() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    i64::try_from(now.unwrap().as_micros()).unwrap()
}

/// The day so many days after today, in UTC like the settings of the tests.
fn day(days: i64) -> Date {
    const FIRST: i64 = 2_440_588;
    let day = FIRST + now() / DAY + days;
    Date::from_julian_day(i32::try_from(day).unwrap()).unwrap()
}

fn on(field: &'static str, offset: i32) -> WorkflowTriggerInput {
    let mut trigger = WorkflowTriggerInput::default();
    trigger.kind = Some(SCHEDULED);
    trigger.schedule_date_field = Some(field);
    trigger.schedule_offset_days = Some(offset);
    trigger
}

/// It only leaves its run.
async fn workflow(test: &Test, name: &str, triggers: Vec<WorkflowTriggerInput>) -> i64 {
    let mut action = WorkflowActionInput::default();
    action.kind = Some(2);
    let input = WorkflowInput {
        name: Some(name.into()),
        triggers: Some(triggers),
        actions: Some(vec![action]),
        ..WorkflowInput::default()
    };
    test.create::<Workflow>(input).await.object.id
}

/// A document that is so many days old.
async fn document(test: &Test, days: i64, file: &str) -> i64 {
    let mut document = NewDocument {
        created: day(-days),
        added_at: now() - days * DAY,
        ..NewDocument::titled(file)
    };
    document.file.original_name = Some(file.into());
    document.insert(&test.database).await
}

async fn runs(test: &Test) -> Vec<(i64, Option<i64>)> {
    let rows = Query::select()
        .columns(["workflow_id", "document_id"].map(Alias::new))
        .from(Alias::new("depaper_workflow_runs"))
        .order_by(Alias::new("workflow_id"), Order::Asc)
        .order_by(Alias::new("document_id"), Order::Asc)
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.fetch_all(&rows).await.unwrap()
}

on_every_system! {
    async fn concurrent_checks_share_a_single_run(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let id = document(test, 1, "today.txt").await;
        let rule = workflow(test, "Once", vec![on("created", 0), on("added", 0)]).await;
        let first = ScheduledRuns::new(importer.imports());
        let second = ScheduledRuns::new(importer.imports());
        let (one, other) = tokio::join!(first.check(), second.check());
        assert_eq!(one.unwrap() + other.unwrap(), 1);
        assert_eq!(runs(test).await, [(rule, Some(id))]);
    }

    async fn large_offsets_and_intervals_do_not_wrap(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let id = document(test, 1, "today.txt").await;
        workflow(test, "Later", vec![on("added", i32::MAX)]).await;
        let mut early = on("added", -i32::MAX);
        early.schedule_is_recurring = Some(true);
        early.schedule_interval_days = Some(i32::MAX);
        let rule = workflow(test, "Early", vec![early]).await;
        let scheduled = ScheduledRuns::new(importer.imports());
        assert_eq!(scheduled.check().await.unwrap(), 1);
        assert_eq!(scheduled.check().await.unwrap(), 0);
        assert_eq!(runs(test).await, [(rule, Some(id))]);
    }

    async fn a_document_is_due_some_days_from_a_date(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let scheduled = ScheduledRuns::new(importer.imports());
        let [new, week, year] = [
            document(test, 0, "new.txt").await,
            document(test, 7, "week.txt").await,
            document(test, 400, "year.txt").await,
        ];
        let mut expected = Vec::new();
        for (name, field, offset, documents) in [
            ("Added", "added", 0, vec![new, week, year]),
            ("A week later", "added", 7, vec![week, year]),
            ("Later", "added", 8, vec![year]),
            ("Created", "created", 7, vec![week, year]),
            ("Tomorrow", "created", 401, vec![]),
        ] {
            let id = workflow(test, name, vec![on(field, offset)]).await;
            expected.extend(documents.into_iter().map(|document| (id, Some(document))));
        }
        assert_eq!(scheduled.check().await.unwrap(), expected.len());
        assert_eq!(runs(test).await, expected);
        // Each one runs once.
        assert_eq!(scheduled.check().await.unwrap(), 0);
        test.sql("UPDATE depaper_documents SET deleted_at = 1").await;
        workflow(test, "Trash", vec![on("added", 0)]).await;
        assert_eq!(scheduled.check().await.unwrap(), 0);
    }

    async fn a_custom_field_has_the_date(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let scheduled = ScheduledRuns::new(importer.imports());
        let input = CustomFieldInput {
            name: Some("Ends".into()),
            data_type: Some(DataType::Date),
            ..CustomFieldInput::default()
        };
        let field = test.create::<CustomField>(input).await.object.id;
        let last = document(test, 1, "end.txt").await;
        test.sql(&format!(
            "INSERT INTO depaper_custom_field_values
                 (document_id, field_id, added_at, is_empty, date_value)
             VALUES ({last}, {field}, 0, FALSE, '9999-12-31')"
        )).await;
        let mut too_late = on("custom_field", i32::MIN);
        too_late.references = vec![("schedule_date_custom_field", vec![field])];
        workflow(test, "Outside the calendar", vec![too_late]).await;
        workflow(test, "Far in the future", vec![on("created", i32::MAX)]).await;
        let mut documents = Vec::new();
        for (name, days) in [("soon", Some(5)), ("later", Some(10)), ("old", Some(-400)), ("none", None),
            ("due", Some(-380)), ("last", Some(-745)), ("missed", Some(-746)),
            ("last before", Some(-358)), ("missed before", Some(-359))] {
            let id = document(test, 1, name).await;
            let value = days.map(|days| format!("'{}'", day(days)));
            let (is_empty, value) = (value.is_none(), value.unwrap_or("NULL".into()));
            test.sql(&format!(
                "INSERT INTO depaper_custom_field_values
                     (document_id, field_id, added_at, is_empty, date_value)
                 VALUES ({id}, {field}, 0, {is_empty}, {value})"
            )).await;
            documents.push(id);
        }
        // A week before the contract ends. An old contract is no reason, and with 366 days
        // the day of the run counts, and not the one in the field.
        let mut before = on("custom_field", -7);
        before.references = vec![("schedule_date_custom_field", vec![field])];
        let first = workflow(test, "Before", vec![before]).await;
        let mut after = on("custom_field", 380);
        after.references = vec![("schedule_date_custom_field", vec![field])];
        let second = workflow(test, "After", vec![after]).await;
        scheduled.check().await.unwrap();
        let expected = [
            (first, Some(documents[0])), (first, Some(documents[7])),
            (second, Some(documents[2])), (second, Some(documents[4])), (second, Some(documents[5])),
        ];
        assert_eq!(runs(test).await, expected);
    }

    async fn a_workflow_repeats_from_its_last_run(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let scheduled = ScheduledRuns::new(importer.imports());
        document(test, 100, "a.txt").await;
        let mut trigger = on("added", 0);
        trigger.schedule_is_recurring = Some(true);
        trigger.schedule_interval_days = Some(10);
        workflow(test, "Every ten days", vec![trigger]).await;
        assert_eq!(scheduled.check().await.unwrap(), 1);
        for (days, count) in [(9, 0), (35, 1)] {
            let time = now() - days * DAY;
            test.sql(&format!("UPDATE depaper_workflow_runs SET run_at = {time}")).await;
            assert_eq!(scheduled.check().await.unwrap(), count, "{days}");
            // Not once for each interval that has passed.
            assert_eq!(scheduled.check().await.unwrap(), 0, "{days}");
        }
    }

    async fn a_prior_scheduled_run_prevents_a_repeat(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let old = document(test, 60, "old.txt").await;
        let handled = document(test, 61, "handled.txt").await;
        let id = workflow(test, "Reminder", vec![on("added", 30)]).await;
        test.sql(&format!(
            "INSERT INTO depaper_workflow_runs (workflow_id, document_id, trigger_kind, run_at)
             VALUES ({id}, {handled}, 4, {})", now() - 25 * DAY
        )).await;
        let scheduled = ScheduledRuns::new(importer.imports());
        assert_eq!(scheduled.check().await.unwrap(), 1);
        assert_eq!(scheduled.check().await.unwrap(), 0);
        assert_eq!(runs(test).await, [(id, Some(old)), (id, Some(handled))]);
    }

    async fn the_change_of_a_workflow_does_not_stop_its_own_run(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let old = document(test, 30, "old.txt").await;
        test.sql(&format!("UPDATE depaper_documents SET modified_at = {}", now() - 30 * DAY)).await;
        let seen = test.tag("Seen", None).await;
        let id = workflow(test, "Nobody has touched it", vec![on("modified", 20)]).await;
        let mut action = WorkflowActionInput::default();
        action.kind = Some(1);
        action.references = vec![("assign_tags", vec![seen])];
        let input = WorkflowInput { actions: Some(vec![action]), ..WorkflowInput::default() };
        test.change::<Workflow>(id, input).await;

        // The run changes the time of the last change, and the document is not due after it.
        let scheduled = ScheduledRuns::new(importer.imports());
        assert_eq!(scheduled.check().await.unwrap(), 1);
        assert_eq!(scheduled.check().await.unwrap(), 0);
        assert_eq!(runs(test).await, [(id, Some(old))]);
        assert_eq!(importer.document(&test.system, old).await.tags, [seen]);
    }

    async fn each_trigger_has_its_own_filters_and_day(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let scheduled = ScheduledRuns::new(importer.imports());
        let [bill, letter] = [document(test, 10, "bill.txt").await, document(test, 10, "letter.txt").await];
        let with_name = |offset, name: &str| {
            let mut trigger = on("added", offset);
            trigger.filter_filename = Some(Some(format!("{name}*")));
            trigger
        };
        // The day for the letter has not come, although the one for the bill has.
        let id = workflow(test, "Two", vec![with_name(5, "bill"), with_name(20, "letter")]).await;
        scheduled.check().await.unwrap();
        assert_eq!(runs(test).await, [(id, Some(bill))]);
        assert_ne!(bill, letter);
    }
}
