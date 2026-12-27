//! Workflows that run after a change of a document. `workflow_runs.rs` has the ones for new
//! documents, and the filters and actions are the same.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;

use std::time::Duration;

use common::{Test, TestDatabase, grants, holders, input, named};
use depaper_core::{
    Actor, BulkAction, BulkEdit, BulkInput, Correspondent, Document, DocumentInput,
    DocumentSelection, FileNames, ImportTarget, ImportValues, NoteFormat, NoteInput, SharingInput,
    Tag, TagInput, Trash, Trigger, VersionMerge, Workflow, WorkflowActionInput, WorkflowInput,
    WorkflowRuns, WorkflowTriggerInput,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, Order, Query};
use depaper_storage::MediaStore;
use importer::{Importer, Working};

const UPDATED: i32 = 3;
const ASSIGN: i32 = 1;
const REMOVE: i32 = 2;
const TRASH: i32 = 6;

fn updated(filters: &[(&'static str, i64)]) -> WorkflowTriggerInput {
    let mut input = WorkflowTriggerInput::default();
    input.kind = Some(UPDATED);
    input.references = filters
        .iter()
        .map(|(name, id)| (*name, vec![*id]))
        .collect();
    input
}

fn action(kind: i32, references: &[(&'static str, i64)]) -> WorkflowActionInput {
    let mut input = WorkflowActionInput::default();
    input.kind = Some(kind);
    input.references = references
        .iter()
        .map(|(name, id)| (*name, vec![*id]))
        .collect();
    input
}

async fn workflow(
    test: &Test,
    name: &str,
    trigger: WorkflowTriggerInput,
    actions: Vec<WorkflowActionInput>,
) -> i64 {
    let input = WorkflowInput {
        name: Some(name.into()),
        triggers: Some(vec![trigger]),
        actions: Some(actions),
        ..WorkflowInput::default()
    };
    test.create::<Workflow>(input).await.object.id
}

async fn import(importer: &Importer, working: &Working, name: &str) -> i64 {
    let (system, values) = (Actor::system(), ImportValues::default());
    let task = working.upload(&system, name, name.as_bytes(), values).await;
    let record = importer.end_of(&task.unwrap()).await;
    record.result["document_id"].as_i64().unwrap()
}

async fn save(test: &Test, id: i64, change: DocumentInput, sharing: SharingInput) {
    let opened = test.archive.open::<Document>(&test.system, id).await;
    let details = Default::default();
    let saved = opened.unwrap().change(&change, &sharing, details).await;
    saved.unwrap();
}

async fn retitle(test: &Test, id: i64, title: &str) {
    let change = DocumentInput {
        title: Some(title.into()),
        ..DocumentInput::default()
    };
    save(test, id, change, SharingInput::default()).await;
}

async fn runs(test: &Test) -> Vec<(i64, Option<i64>)> {
    let rows = Query::select()
        .columns(["workflow_id", "document_id"].map(Alias::new))
        .from(Alias::new("depaper_workflow_runs"))
        .and_where(Expr::col(Alias::new("trigger_kind")).eq(UPDATED))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.fetch_all(&rows).await.unwrap()
}

on_every_system! {
    async fn a_change_of_a_user_starts_them(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let worker = WorkflowRuns::new(working.imports.clone());
        let media = MediaStore::open(&importer.path("media")).unwrap();
        let trash = Trash::new(test.archive.clone(), media, None, None);
        let [one, two] = [
            import(&importer, &working, "one.txt").await,
            import(&importer, &working, "two.txt").await,
        ];
        let tag = test.tag("Tag", None).await;
        let above = test.tag("Above", None).await;
        let label = test.create::<Correspondent>(named("Bank")).await.object.label.id;
        let (anna, _) = test.user("anna", &["view_document"]).await;
        let (root, _) = test
            .user("root", &["view_document", "change_document", "delete_document", "view_correspondent"])
            .await;

        // Nothing waits as long as no workflow is for this event.
        retitle(test, one, "Before").await;
        assert_eq!(worker.run_waiting().await.unwrap(), 0);
        let every = workflow(test, "Every change", updated(&[]), vec![action(REMOVE, &[])]).await;
        assert_eq!(worker.run_waiting().await.unwrap(), 0);

        let mut before = 0;
        let mut started = async |what: &str, count: usize| {
            worker.run_waiting().await.unwrap();
            let all = runs(test).await;
            assert_eq!(all.len() - before, count, "{what}: {all:?}");
            before = all.len();
        };
        let nobody = SharingInput::default;
        retitle(test, one, "New").await;
        started("a new title", 1).await;
        retitle(test, one, "New").await;
        started("the same title", 1).await;
        save(test, one, DocumentInput::default(), nobody()).await;
        started("nothing", 1).await;
        let change = DocumentInput { tags: Some(vec![tag]), ..DocumentInput::default() };
        save(test, one, change, nobody()).await;
        started("a tag", 1).await;
        let rights = grants(holders(&[anna], &[]), holders(&[], &[]));
        let sharing = SharingInput { grants: Some(input(&rights)), ..SharingInput::default() };
        save(test, one, DocumentInput::default(), sharing).await;
        started("rights", 1).await;
        // Several changes at once are one event.
        for title in ["1", "2", "3"] {
            retitle(test, one, title).await;
        }
        started("three changes", 1).await;

        let root = test.actor(root).await;
        for (what, count) in [("two documents", 2), ("two documents without a difference", 0)] {
            let input = BulkInput { correspondent_id: Some(Some(label)), ..BulkInput::default() };
            let edit = BulkEdit {
                method: "set_correspondent",
                action: BulkAction::Change(Box::new(input)),
                trigger: Trigger::ApiUpload,
            };
            let these = DocumentSelection::Ids(vec![one, two]);
            let task = test.archive.start_bulk_edit(&root, &these, &edit).await.unwrap();
            let record = importer.end_of(&task).await;
            assert_eq!(record.status, "success", "{record:?}");
            started(what, count).await;
        }
        let below = TagInput { parent_id: Some(Some(above)), ..TagInput::default() };
        test.change::<Tag>(tag, below).await;
        started("a tag gets a parent", 1).await;
        test.change::<Correspondent>(label, named("Other bank")).await;
        started("another name of a correspondent", 0).await;

        let target = ImportTarget::Version { document: one, label: None };
        let task = working.upload(&test.system, "v.txt", b"second", target).await.unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        started("a new version", 1).await;
        let version = importer.document(&test.system, one).await.current_file_id;
        test.archive.label_version(&test.system, one, version, Some("x")).await.unwrap();
        started("a name for a version", 1).await;
        test.archive.move_version_to_trash(&test.system, one, version).await.unwrap();
        started("a version goes", 1).await;
        trash.restore(&test.system, &[version]).await.unwrap();
        started("a version comes back", 1).await;
        let other = import(&importer, &working, "other.txt").await;
        let merge = VersionMerge {
            documents: vec![one, other],
            root: one,
            label: None,
            trigger: Trigger::ApiUpload,
        };
        let task = working.imports.start_version_merge(&root, &merge).await.unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        started("another document becomes a version", 1).await;

        // Whoever has changed one document does not wait behind a large change from before.
        retitle(test, two, "Large change").await;
        retitle(test, one, "Small change").await;
        started("two changes", 2).await;
        let all = runs(test).await;
        assert_eq!(all[all.len() - 2..], [(every, Some(one)), (every, Some(two))]);

        let note = NoteInput { content: "Call them".into(), format: NoteFormat::Plain };
        test.archive.add_note(&test.system, one, &note).await.unwrap();
        started("a note", 0).await;
        import(&importer, &working, "three.txt").await;
        started("an import", 0).await;
        test.archive.move_to_trash(&test.system, two).await.unwrap();
        started("the trash", 0).await;
        trash.restore(&test.system, &[two]).await.unwrap();
        started("the way back", 0).await;
        // A change from before the trash is not lost.
        retitle(test, two, "Private").await;
        test.archive.move_to_trash(&test.system, two).await.unwrap();
        started("a change before the trash", 0).await;
        trash.restore(&test.system, &[two]).await.unwrap();
        started("the way back after a change", 1).await;

        // Workflows count as they are at the run.
        retitle(test, one, "Before the workflow is off").await;
        let off = WorkflowInput { is_enabled: Some(false), ..WorkflowInput::default() };
        test.change::<Workflow>(every, off).await;
        started("a change before the workflow was turned off", 0).await;
        assert!(runs(test).await.iter().all(|(workflow, _)| *workflow == every));
        working.stop().await;
    }

    async fn two_workflows_cannot_start_each_other(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let worker = WorkflowRuns::new(working.imports.clone());
        let id = import(&importer, &working, "a.txt").await;
        let [ping, pong] = [test.tag("Ping", None).await, test.tag("Pong", None).await];
        // Each one makes what the other one waits for.
        let to_pong = vec![
            action(REMOVE, &[("remove_tags", ping)]),
            action(ASSIGN, &[("assign_tags", pong)]),
        ];
        let to_ping = vec![
            action(REMOVE, &[("remove_tags", pong)]),
            action(ASSIGN, &[("assign_tags", ping)]),
        ];
        let first = workflow(test, "Ping", updated(&[("filter_has_tags", ping)]), to_pong).await;
        let second = workflow(test, "Pong", updated(&[("filter_has_tags", pong)]), to_ping).await;
        let change = DocumentInput { tags: Some(vec![ping]), ..DocumentInput::default() };
        save(test, id, change, SharingInput::default()).await;
        test.search_updates().await;
        for _ in 0..3 {
            worker.run_waiting().await.unwrap();
        }
        // They end where they began, so there is nothing to write.
        assert_eq!(test.search_updates().await, [0_i64; 0]);
        assert_eq!(runs(test).await, [(first, Some(id)), (second, Some(id))]);
        assert_eq!(importer.document(&test.system, id).await.tags, [ping]);
        working.stop().await;
    }

    /// The example of docs/migration.md: a tag takes a document away from a group.
    async fn two_servers_share_the_work(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let mut ids = Vec::new();
        for number in 0..12 {
            ids.push(import(&importer, &working, &format!("{number}.txt")).await);
        }
        let seen = test.tag("Seen", None).await;
        let tag = vec![action(ASSIGN, &[("assign_tags", seen)])];
        let id = workflow(test, "Seen", updated(&[]), tag).await;
        for document in &ids {
            retitle(test, *document, "Mine").await;
        }
        let [one, two] = [(); 2].map(|()| WorkflowRuns::new(working.imports.clone()));
        let (one, two) = tokio::join!(one.run_waiting(), two.run_waiting());
        assert!(one.is_ok() && two.is_ok(), "{one:?}, {two:?}");
        let mut all = runs(test).await;
        all.sort_unstable();
        let expected: Vec<_> = ids.iter().map(|document| (id, Some(*document))).collect();
        assert_eq!(all, expected);
        working.stop().await;
    }

    /// A user locks the document, and then writes the event. The worker has the same order, also
    /// if its workflow has nothing to change. Otherwise each waits for the other one.
    async fn the_worker_does_not_stop_a_user(database: TestDatabase) {
        // SQLite has one writer at a time.
        if database.settings.system() == System::Sqlite {
            return;
        }
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let id = import(&importer, &working, "one.txt").await;
        workflow(test, "Every change", updated(&[]), vec![action(REMOVE, &[])]).await;
        retitle(test, id, "Mine").await;

        let mut change = test.database.begin().await.unwrap();
        let lock = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_documents"))
            .and_where(Expr::col(Alias::new("id")).eq(id))
            .lock(LockType::Update)
            .take();
        change.fetch_all::<(i64,)>(&lock).await.unwrap();
        let worker = WorkflowRuns::new(working.imports.clone());
        let work = tokio::spawn(async move { worker.run_waiting().await.unwrap() });
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(!work.is_finished());
        let event = Query::update()
            .table(Alias::new("depaper_workflow_events"))
            .value(Alias::new("stamp"), Expr::col(Alias::new("stamp")).add(1))
            .and_where(Expr::col(Alias::new("document_id")).eq(id))
            .take();
        change.execute(&event).await.unwrap();
        change.commit().await.unwrap();
        assert_eq!(work.await.unwrap(), 1);
        assert_eq!(runs(test).await.len(), 1);
        working.stop().await;
    }

    async fn a_document_becomes_private(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let worker = WorkflowRuns::new(working.imports.clone());
        let group = test.group("Office", &["view_document"]).await;
        let [(anna, _), (ben, _)] = [
            test.user("anna", &["view_document"]).await,
            test.user("ben", &["view_document"]).await,
        ];
        test.join(ben, &[group]).await;
        let id = import(&importer, &working, "a.txt").await;
        let rights = grants(holders(&[], &[group]), holders(&[], &[]));
        let sharing = SharingInput { grants: Some(input(&rights)), ..SharingInput::default() };
        save(test, id, DocumentInput::default(), sharing).await;
        let private = test.tag("Private", None).await;
        let actions = vec![
            action(REMOVE, &[("remove_view_groups", group)]),
            action(ASSIGN, &[("assign_owner", anna)]),
        ];
        workflow(test, "Private", updated(&[("filter_has_tags", private)]), actions).await;
        // The worker of a server hears of the change by itself.
        let of_server = tokio::spawn(async move { worker.run().await });
        let change = DocumentInput { tags: Some(vec![private]), ..DocumentInput::default() };
        save(test, id, change, SharingInput::default()).await;
        let mut is_private = false;
        for _ in 0..500 {
            let actor = test.actor(ben).await;
            let found = test.archive.get::<Document>(&actor, id, Default::default()).await;
            is_private = found.is_err();
            if is_private {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(is_private);
        let actor = test.actor(anna).await;
        assert!(test.archive.get::<Document>(&actor, id, Default::default()).await.is_ok());
        let last = test.history(id).await.pop().unwrap();
        assert_eq!(last.actor_id, None);
        of_server.abort();
        working.stop().await;
    }
}

#[tokio::test]
async fn a_title_knows_the_file_and_the_trash_is_last() {
    let mut importer = Importer::new(TestDatabase::create(System::Sqlite).await).await;
    importer.settings.names = FileNames {
        template: Some("Letters/{{ title }}".into()),
        removes_missing: false,
    };
    let test = &importer.test;
    let working = importer.start().await;
    let worker = WorkflowRuns::new(working.imports.clone());
    let id = import(&importer, &working, "scan.txt").await;
    let mut title = action(ASSIGN, &[]);
    title.assign_title = Some(Some(
        "{{ filename }}|{{ original_filename }}|{{ doc_id }}|{{ doc_title }}".into(),
    ));
    let mut letter = updated(&[]);
    letter.match_text = Some("scan".into());
    letter.match_algorithm = Some(1);
    let named = workflow(test, "Title", letter, vec![title.clone()]).await;
    retitle(test, id, "Mine").await;
    test.search_updates().await;
    worker.run_waiting().await.unwrap();
    assert_eq!(test.search_updates().await, [id]);
    let title_now = importer.document(&test.system, id).await.title;
    assert_eq!(title_now, format!("scan|scan|{id}|"));

    test.archive
        .delete::<Workflow>(&test.system, named)
        .await
        .unwrap();
    let mut last = action(ASSIGN, &[]);
    last.assign_title = Some(Some("Gone".into()));
    workflow(test, "Away", updated(&[]), vec![action(TRASH, &[]), last]).await;
    workflow(test, "Never", updated(&[]), vec![title]).await;
    retitle(test, id, "Mine again").await;
    assert_eq!(worker.run_waiting().await.unwrap(), 1);
    let gone = test
        .archive
        .get::<Document>(&test.system, id, Default::default())
        .await;
    assert!(gone.is_err());
    // The runs of the first one went away with it.
    assert_eq!(runs(test).await.len(), 1);
    working.stop().await;
}

/// A document with a problem does not hold up the others, and a change in the middle of the
/// work is not lost.
#[tokio::test]
async fn no_event_waits_for_ever() {
    let importer = Importer::new(TestDatabase::create(System::Sqlite).await).await;
    let test = &importer.test;
    let working = importer.start().await;
    let worker = WorkflowRuns::new(working.imports.clone());
    let [one, two] = [
        import(&importer, &working, "one.txt").await,
        import(&importer, &working, "two.txt").await,
    ];
    let seen = test.tag("Seen", None).await;
    let mut only_one = updated(&[]);
    only_one.filter_filename = Some(Some("one*".into()));
    let id = workflow(test, "Broken", only_one, vec![action(ASSIGN, &[])]).await;
    // Nobody can make such an action. It stands for each problem with one document.
    test.sql(&format!(
        "INSERT INTO depaper_workflow_action_objects (action_id, role, object_kind, object_id)
         SELECT id, 'assign_tags', 'tag', 4711 FROM depaper_workflow_actions
         WHERE workflow_id = {id}"
    ))
    .await;
    let tag = vec![action(ASSIGN, &[("assign_tags", seen)])];
    workflow(test, "Works", updated(&[]), tag).await;
    retitle(test, one, "1").await;
    retitle(test, two, "2").await;
    assert_eq!(worker.run_waiting().await.unwrap(), 1);
    assert_eq!(worker.run_waiting().await.unwrap(), 0);
    let tags = async |id| importer.document(&test.system, id).await.tags;
    assert_eq!((tags(one).await, tags(two).await), (vec![], vec![seen]));

    // Users change the title all the time while the worker takes the tag away and gives it back.
    test.archive
        .delete::<Workflow>(&test.system, id)
        .await
        .unwrap();
    let of_server = tokio::spawn(async move { worker.run().await });
    for number in 0..30 {
        let change = DocumentInput {
            title: Some(format!("Title {number}")),
            tags: Some(Vec::new()),
            ..DocumentInput::default()
        };
        save(test, one, change, SharingInput::default()).await;
    }
    for _ in 0..500 {
        if tags(one).await == [seen] {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let document = importer.document(&test.system, one).await;
    assert_eq!((&*document.title, document.tags), ("Title 29", vec![seen]));
    of_server.abort();
    working.stop().await;
}

/// The worker has read the document already when a user makes it private.
#[tokio::test]
async fn a_change_during_the_run_is_not_lost() {
    let mut importer = Importer::new(TestDatabase::create(System::Sqlite).await).await;
    let (held, begun) = (importer.path("held"), importer.path("begun"));
    importer.before_programs(&format!(
        "echo >> '{}'; while [ -e '{}' ]; do sleep 0.05; done",
        begun.display(),
        held.display(),
    ));
    let test = &importer.test;
    let working = importer.start().await;
    let worker = WorkflowRuns::new(working.imports.clone());
    let id = import(&importer, &working, "a.txt").await;
    let [private, seen] = [
        test.tag("Private", None).await,
        test.tag("Seen", None).await,
    ];
    // The search for its expression is a program, so the test can hold the worker there.
    let mut slow = updated(&[]);
    slow.match_text = Some("^a".into());
    slow.match_algorithm = Some(4);
    workflow(test, "Slow", slow, vec![action(REMOVE, &[])]).await;
    let hide = vec![action(ASSIGN, &[("assign_tags", seen)])];
    workflow(test, "Hide", updated(&[("filter_has_tags", private)]), hide).await;

    std::fs::write(&held, "").unwrap();
    std::fs::remove_file(&begun).unwrap();
    retitle(test, id, "Open").await;
    let work = tokio::spawn(async move { worker.run_waiting().await.unwrap() });
    while !begun.exists() {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let change = DocumentInput {
        tags: Some(vec![private]),
        ..DocumentInput::default()
    };
    save(test, id, change, SharingInput::default()).await;
    std::fs::remove_file(&held).unwrap();
    assert_eq!(work.await.unwrap(), 1);
    let tags = importer.document(&test.system, id).await.tags;
    assert_eq!(tags, [private, seen]);
    working.stop().await;
}
