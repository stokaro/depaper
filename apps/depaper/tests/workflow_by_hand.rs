//! Workflows that a user starts for some documents. `workflow_runs.rs` has the filters and the
//! actions.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use common::{Test, TestDatabase, grants, holders, input};
use depaper_core::{
    Actor, BulkAction, BulkEdit, Document, DocumentSelection, Error, ImportValues, SharingInput,
    Trigger, Workflow, WorkflowActionInput, WorkflowInput, WorkflowTriggerInput,
};
use depaper_database::sea_query::{Alias, Order, Query};
use importer::{Importer, Record, Working};
use serde_json::json;

const UPDATED: i32 = 3;
const BY_HAND: i32 = 5;

const USER: [&str; 3] = ["view_document", "change_document", "view_workflow"];

// End the task as its first document commits. This models a supervisor taking
// the claim away between two documents without relying on the speed of the worker.
#[tokio::test]
async fn losing_the_task_stops_the_workflow() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let importer = Importer::new(database).await;
    let test = &importer.test;
    let (anna, _) = test.user("anna", &USER).await;
    let working = importer.start().await;
    let first = import(&importer, &working, "first.txt", Some(anna)).await;
    let second = import(&importer, &working, "second.txt", Some(anna)).await;
    working.stop().await;
    let tag = test.tag("Seen", None).await;
    let rule = workflow(test, "Review", BY_HAND, None, tag).await;
    let task = start(test, anna, &[first, second], rule, true)
        .await
        .unwrap();
    test.sql(&format!(
        "CREATE TRIGGER end_the_run AFTER INSERT ON depaper_workflow_runs
         WHEN NEW.document_id = {first} BEGIN
           UPDATE depaper_tasks SET status = 'failure', claimed_by = NULL WHERE task_id = '{task}';
         END"
    ))
    .await;
    let working = importer.start().await;
    assert_eq!(importer.end_of(&task).await.status, "failure");
    working.stop().await;
    assert_eq!(runs(test).await, [(rule, Some(first), Some(BY_HAND))]);
}

#[tokio::test]
async fn a_broken_manual_expression_is_reported_but_the_next_document_can_run() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let importer = Importer::new(database).await;
    let test = &importer.test;
    let (anna, _) = test.user("anna", &USER).await;
    let working = importer.start().await;
    let first = import(&importer, &working, "letter.txt", Some(anna)).await;
    let second = import(&importer, &working, "invoice.txt", Some(anna)).await;
    let tag = test.tag("Reviewed", None).await;
    let mut broken = WorkflowTriggerInput::default();
    broken.kind = Some(BY_HAND);
    broken.match_algorithm = Some(depaper_core::MatchAlgorithm::RegularExpression as i32);
    broken.match_text = Some("letter".into());
    let mut good = WorkflowTriggerInput::default();
    good.kind = Some(BY_HAND);
    good.filter_filename = Some(Some("invoice*".into()));
    let mut action = WorkflowActionInput::default();
    action.kind = Some(1);
    action.references = vec![("assign_tags", vec![tag])];
    let input = WorkflowInput {
        name: Some("Check".into()),
        triggers: Some(vec![broken, good]),
        actions: Some(vec![action]),
        ..Default::default()
    };
    let rule = test.create::<Workflow>(input).await.object.id;
    test.sql(&format!(
        "UPDATE depaper_workflow_triggers SET match_text = '(letter' WHERE workflow_id = {rule} AND match_text = 'letter'"
    )).await;
    let task = start(test, anna, &[first, second], rule, true)
        .await
        .unwrap();
    let record = importer.end_of(&task).await;
    assert_eq!(record.status, "failure", "{record:?}");
    assert_eq!(
        record.result["failed"],
        json!([{ "document_id": first, "reason": "workflow_failed" }])
    );
    assert!(
        record
            .message()
            .contains(&format!("did not work for 1: {first}.")),
        "{record:?}"
    );
    assert_eq!(runs(test).await, [(rule, Some(second), Some(BY_HAND))]);
    let mistakes = working.imports.workflows_with_mistakes().await.unwrap();
    assert!(
        mistakes.iter().any(|name| name.contains("Check")),
        "{mistakes:?}"
    );
    let task = start(test, anna, &[first], rule, false).await.unwrap();
    assert_eq!(importer.end_of(&task).await.status, "success");
    working.stop().await;
}

#[tokio::test]
async fn new_ocr_text_must_still_match_before_moving_a_document_to_the_trash() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let mut importer = Importer::new(database).await;
    let (held, begun) = (importer.path("held"), importer.path("begun"));
    importer.before_programs(&format!(
        "if [ -e '{}' ]; then echo >> '{}'; while [ -e '{}' ]; do sleep 0.05; done; fi",
        held.display(),
        begun.display(),
        held.display(),
    ));
    let test = &importer.test;
    let (anna, _) = test.user("anna", &USER).await;
    let working = importer.start().await;
    let id = import(&importer, &working, "letter.txt", Some(anna)).await;
    let mut trigger = WorkflowTriggerInput::default();
    trigger.kind = Some(BY_HAND);
    trigger.match_algorithm = Some(depaper_core::MatchAlgorithm::RegularExpression as i32);
    trigger.match_text = Some("letter".into());
    let mut action = WorkflowActionInput::default();
    action.kind = Some(6);
    let input = WorkflowInput {
        name: Some("Discard".into()),
        triggers: Some(vec![trigger]),
        actions: Some(vec![action]),
        ..Default::default()
    };
    let rule = test.create::<Workflow>(input).await.object.id;
    let original = importer.document(&test.system, id).await;
    std::fs::write(&held, "").unwrap();
    let task = start(test, anna, &[id], rule, true).await.unwrap();
    let began = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !begun.exists() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
    if began.is_ok() {
        // The text of a new recognition can change without a new modification time.
        test.sql(&format!(
            "UPDATE depaper_document_texts SET content = 'invoice' WHERE file_id = {}",
            original.current_file_id
        ))
        .await;
    }
    std::fs::remove_file(held).unwrap();
    began.unwrap();
    let record = importer.end_of(&task).await;
    assert_eq!(record.status, "success", "{record:?}");
    assert_eq!(record.result["filtered_out"], 1);
    assert_eq!(runs(test).await, []);
    let current = importer.document(&test.system, id).await;
    assert_eq!(current.modified_at, original.modified_at);
    assert_eq!(current.content, "invoice");
    working.stop().await;
}

#[tokio::test]
async fn a_title_from_a_manual_run_reaches_the_search_index() {
    find_the_new_title(BY_HAND).await;
}

#[tokio::test]
async fn a_title_from_a_scheduled_run_reaches_the_search_index() {
    find_the_new_title(4).await;
}

async fn find_the_new_title(kind: i32) {
    use depaper_core::{SearchIndex, SearchOrder, SearchStatus, SearchText, Within};
    use std::time::Duration;
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let mut importer = Importer::new(database).await;
    let index = SearchIndex::new(
        importer.path("data").join("search"),
        None,
        depaper_config::TimeZone::UTC,
        None,
    );
    importer.test.archive = importer.test.archive.clone().with_search(index);
    let test = &importer.test;
    let (anna, _) = test.user("anna", &USER).await;
    let working = importer.start().await;
    let id = import(&importer, &working, "letter.txt", Some(anna)).await;
    let mut trigger = WorkflowTriggerInput::default();
    trigger.kind = Some(kind);
    let mut action = WorkflowActionInput::default();
    action.kind = Some(1);
    action.assign_title = Some(Some("Gannet".into()));
    let input = WorkflowInput {
        name: Some("Rename".into()),
        triggers: Some(vec![trigger]),
        actions: Some(vec![action]),
        ..Default::default()
    };
    let rule = test.create::<Workflow>(input).await.object.id;
    let archive = &test.archive;
    let request = SearchText {
        words: Some(("Gannet".into(), Within::TitleAndContent)),
        query: None,
    };
    let actor = test.actor(anna).await;
    let find = || async {
        let result = archive.search(&actor, &request).await.unwrap();
        let all = common::everything::<Document>();
        archive
            .list_found(&actor, &result, SearchOrder::BestFirst, all)
            .await
            .unwrap()
            .all_ids
            .unwrap()
    };
    let check = async {
        while archive.search_index().unwrap().state().status != SearchStatus::Complete {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(find().await.is_empty());
        if kind == BY_HAND {
            let task = start(test, anna, &[id], rule, true).await.unwrap();
            let record = importer.end_of(&task).await;
            assert_eq!(record.status, "success", "{record:?}");
        } else {
            let scheduled = depaper_core::ScheduledRuns::new(importer.imports());
            assert_eq!(scheduled.check().await.unwrap(), 1);
        }
        while find().await != [id] {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::select! {
        () = archive.keep_search_index() => panic!("the search index stopped"),
        result = tokio::time::timeout(Duration::from_secs(60), check) => result.unwrap(),
    }
    working.stop().await;
}

async fn workflow(test: &Test, name: &str, kind: i32, file: Option<&str>, tag: i64) -> i64 {
    let mut trigger = WorkflowTriggerInput::default();
    trigger.kind = Some(kind);
    trigger.filter_filename = Some(file.map(Into::into));
    let mut action = WorkflowActionInput::default();
    action.kind = Some(1);
    action.references = vec![("assign_tags", vec![tag])];
    let input = WorkflowInput {
        name: Some(name.into()),
        triggers: Some(vec![trigger]),
        actions: Some(vec![action]),
        ..WorkflowInput::default()
    };
    test.create::<Workflow>(input).await.object.id
}

async fn import(importer: &Importer, working: &Working, name: &str, owner: Option<i64>) -> i64 {
    let values = ImportValues {
        owner_id: owner,
        ..ImportValues::default()
    };
    let system = Actor::system();
    let task = working.upload(&system, name, name.as_bytes(), values).await;
    let record = importer.end_of(&task.unwrap()).await;
    record.result["document_id"].as_i64().unwrap()
}

async fn start(
    test: &Test,
    user: i64,
    documents: &[i64],
    workflow: i64,
    uses_filters: bool,
) -> Result<String, Error> {
    let edit = BulkEdit {
        method: "run_workflow",
        action: BulkAction::RunWorkflow {
            workflow,
            uses_filters,
        },
        trigger: Trigger::ApiUpload,
    };
    let actor = test.actor(user).await;
    let these = DocumentSelection::Ids(documents.into());
    test.archive.start_bulk_edit(&actor, &these, &edit).await
}

async fn runs(test: &Test) -> Vec<(i64, Option<i64>, Option<i32>)> {
    let rows = Query::select()
        .columns(["workflow_id", "document_id", "trigger_kind"].map(Alias::new))
        .from(Alias::new("depaper_workflow_runs"))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.fetch_all(&rows).await.unwrap()
}

on_every_system! {
    async fn a_waiting_document_uses_the_current_workflow(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let (anna, _) = test.user("anna", &USER).await;
        let working = importer.start().await;
        let id = import(&importer, &working, "letter.txt", Some(anna)).await;
        working.stop().await;

        let first = test.tag("First", None).await;
        let second = test.tag("Second", None).await;
        let rule = workflow(test, "Review", BY_HAND, None, first).await;
        let task = start(test, anna, &[id], rule, true).await.unwrap();
        let mut action = WorkflowActionInput::default();
        action.kind = Some(1);
        action.references = vec![("assign_tags", vec![second])];
        let input = WorkflowInput { actions: Some(vec![action]), ..WorkflowInput::default() };
        test.change::<Workflow>(rule, input).await;

        let working = importer.start().await;
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert_eq!(importer.document(&test.system, id).await.tags, [second]);
        working.stop().await;
    }

    async fn a_user_starts_a_workflow_for_some_documents(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let (anna, _) = test.user("anna", &USER).await;
        let mut documents = Vec::new();
        for name in ["bill 1.txt", "letter.txt", "bill 2.txt", "bill 3.txt"] {
            documents.push(import(&importer, &working, name, Some(anna)).await);
        }
        let [seen, other] = [test.tag("Seen", None).await, test.tag("Other", None).await];
        let bills = workflow(test, "Bills", BY_HAND, Some("bill*"), seen).await;
        // Its changes start no other workflow.
        workflow(test, "Changes", UPDATED, None, other).await;

        let tags = async |id| importer.document(&test.system, id).await.tags;
        let end = async |task: Result<String, Error>| -> Record {
            importer.end_of(&task.unwrap()).await
        };
        let record = end(start(test, anna, &documents[..3], bills, true).await).await;
        assert_eq!((&*record.status, record.owner), ("success", Some(anna)));
        let result = json!({
            "document_count": 3, "operation": "run_workflow", "workflow_runs": 2, "filtered_out": 1,
            "failed": [],
        });
        assert_eq!(record.result, result);
        for (document, expected) in documents.iter().zip([vec![seen], vec![], vec![seen], vec![]]) {
            assert_eq!(tags(*document).await, expected);
        }
        let ran = |document: i64| (bills, Some(document), Some(BY_HAND));
        assert_eq!(runs(test).await, [ran(documents[0]), ran(documents[2])]);

        let record = end(start(test, anna, &documents[1..2], bills, false).await).await;
        assert_eq!(record.result["workflow_runs"], 1);
        assert_eq!(tags(documents[1]).await, [seen]);
        let worker = depaper_core::WorkflowRuns::new(working.imports.clone());
        assert_eq!(worker.run_waiting().await.unwrap(), 0);
        working.stop().await;
    }

    async fn only_who_may_give_a_document_away_can_start_one(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let (anna, _) = test.user("anna", &USER).await;
        let (ben, _) = test.user("ben", &["view_document", "change_document"]).await;
        let [own, free, shared] = [
            import(&importer, &working, "own.txt", Some(anna)).await,
            import(&importer, &working, "free.txt", None).await,
            import(&importer, &working, "shared.txt", Some(ben)).await,
        ];
        let rights = grants(holders(&[anna], &[]), holders(&[anna], &[]));
        let sharing = SharingInput { grants: Some(input(&rights)), ..SharingInput::default() };
        let opened = test.archive.open::<Document>(&test.system, shared).await.unwrap();
        opened.change(&Default::default(), &sharing, Default::default()).await.unwrap();
        let seen = test.tag("Seen", None).await;
        let good = workflow(test, "Good", BY_HAND, None, seen).await;
        let other = workflow(test, "Other event", UPDATED, None, seen).await;
        let off = workflow(test, "Off", BY_HAND, None, seen).await;
        let input = WorkflowInput { is_enabled: Some(false), ..WorkflowInput::default() };
        test.change::<Workflow>(off, input).await;

        for (user, documents, workflow) in [
            // The right to change a document is not enough.
            (anna, &[own, shared][..], good),
            // Ben may not see workflows.
            (ben, &[shared], good),
        ] {
            let answer = start(test, user, documents, workflow, true).await;
            assert!(matches!(answer, Err(Error::Forbidden(_))), "{answer:?}");
        }
        for workflow in [other, off, 4711] {
            for uses_filters in [true, false] {
                let answer = start(test, anna, &[own], workflow, uses_filters).await;
                assert!(matches!(answer, Err(Error::Invalid(_))), "{workflow}: {answer:?}");
            }
        }
        assert_eq!(runs(test).await, []);

        // Somebody gives one of the documents away before its turn.
        working.stop().await;
        let task = start(test, anna, &[own, free], good, true).await.unwrap();
        test.sql(&format!("UPDATE depaper_documents SET owner_id = {ben} WHERE id = {own}")).await;
        let late = start(test, anna, &[free], good, true).await.unwrap();
        let working = importer.start().await;
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "failure", "{record:?}");
        let words = format!("ran for 1 of 2 documents. Its filters left out 0. It did not work for 1: {own}.");
        assert!(record.message().contains(&words), "{record:?}");
        assert_eq!(runs(test).await[0], (good, Some(free), Some(BY_HAND)));
        importer.end_of(&late).await;

        // The workflow itself can give a document away. Anna needs no right for that after it.
        let mut to_ben = WorkflowActionInput::default();
        to_ben.kind = Some(1);
        to_ben.references = vec![("assign_owner", vec![ben])];
        let input = WorkflowInput { actions: Some(vec![to_ben]), ..WorkflowInput::default() };
        test.change::<Workflow>(good, input).await;
        let gift = import(&importer, &working, "gift.txt", Some(anna)).await;
        let task = start(test, anna, &[gift], good, true).await.unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert_eq!(runs(test).await.last(), Some(&(good, Some(gift), Some(BY_HAND))));
        let answer = start(test, anna, &[gift], good, true).await;
        // Anna cannot see the document anymore. The selection must give the same
        // answer as for an unknown document.
        assert!(matches!(answer, Err(Error::Invalid(_))), "{answer:?}");

        // Somebody turns the workflow off before the run.
        working.stop().await;
        let task = start(test, anna, &[free], good, true).await.unwrap();
        let input = WorkflowInput { is_enabled: Some(false), ..WorkflowInput::default() };
        test.change::<Workflow>(good, input).await;
        let working = importer.start().await;
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "failure", "{record:?}");
        assert!(record.message().contains("turned the workflow off"), "{record:?}");
        assert_eq!(runs(test).await.len(), 3);
        working.stop().await;

        // The workflow is available but the user no longer has the right to run it.
        let last = workflow(test, "Last", BY_HAND, None, seen).await;
        let task = start(test, anna, &[free], last, true).await.unwrap();
        test.sql(&format!(
            "DELETE FROM depaper_user_permissions WHERE user_id = {anna} AND code = 'view_workflow'"
        )).await;
        let working = importer.start().await;
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "failure", "{record:?}");
        assert_eq!(runs(test).await.len(), 3);
        working.stop().await;
    }
}
