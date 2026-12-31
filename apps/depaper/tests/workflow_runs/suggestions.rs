use super::*;
use axum::{Router, routing::post};
use depaper_config::LanguageModel;
use depaper_core::Models;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

fn automatic(fields: &[&str], create: bool, overwrite: bool) -> WorkflowActionInput {
    let mut suggest = action(8, &[]);
    suggest.ai_suggestion_fields = Some(json!(fields));
    suggest.ai_create_missing = Some(create);
    suggest.ai_overwrite_existing = Some(overwrite);
    suggest
}

async fn approve(importer: &mut Importer, base: &str, rule: i64) {
    let installation = Query::select()
        .columns(["uuid", "takeover_finished_at"].map(Alias::new))
        .from(Alias::new("depaper_installation"))
        .take();
    let workflow = Query::select()
        .column(Alias::new("ai_revision"))
        .from(Alias::new("depaper_workflows"))
        .and_where(Expr::col(Alias::new("id")).eq(rule))
        .take();
    let mut connection = importer.test.database.connection().await.unwrap();
    let (uuid, finished): (String, Option<i64>) =
        connection.fetch_one(&installation).await.unwrap();
    let (revision,): (Option<String>,) = connection.fetch_one(&workflow).await.unwrap();
    let service = format!("ollama {base}");
    let marker = Models::workflow_receipt(&service, &uuid, finished, rule, revision.as_deref());
    let local = LanguageModel {
        enabled: true,
        backend: Some("ollama".into()),
        endpoint: Some(Ok(base.into())),
        workflow_approval: Some(format!("{service} {marker}")),
        internal: true,
        ..Default::default()
    };
    importer.test.archive = importer
        .test
        .archive
        .clone()
        .with_workflow_suggestions(Models::new(local));
}

async fn tasks(test: &Test) -> Vec<(String, String)> {
    let query = Query::select()
        .columns(["task_id", "input"].map(Alias::new))
        .from(Alias::new("depaper_tasks"))
        .and_where(Expr::col(Alias::new("kind")).eq("apply_ai_suggestions"))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    test.database
        .connection()
        .await
        .unwrap()
        .fetch_all(&query)
        .await
        .unwrap()
}

on_every_system! {
    async fn only_confirmed_rules_can_apply_suggestions(database: TestDatabase) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let heard = Arc::new(Mutex::new(Vec::new()));
        let requests = heard.clone();
        let answer = move |data: String| async move {
            requests.lock().unwrap().push(data);
            let result = json!({
                "title":"Z".repeat(139), "tags":["Blue folder", "Invoices"],
                "correspondents":["Electric Works"], "document_types":["Bill"],
                "storage_paths":["Do not create"], "dates":["2020-04-31","2024-06-02","2024-06-03"]
            });
            json!({"message":{"content":result.to_string()},"done":true}).to_string()
        };
        let router = Router::new().route("/api/chat", post(answer));
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let mut importer = Importer::new(database).await;
        let test = &importer.test;
        let (owner, _) = test
            .user(
                "clerk",
                &[
                    "view_document",
                    "change_document",
                    "view_tag",
                    "add_tag",
                    "view_correspondent",
                    "add_correspondent",
                    "view_documenttype",
                    "add_documenttype",
                    "view_storagepath",
                ],
            )
            .await;
        let existing = test.tag("Saved", None).await;
        let known = test.tag("Blue folder", None).await;
        let bill = test
            .create::<DocumentType>(named("Bill"))
            .await
            .object
            .label
            .id;
        let fill = automatic(
            &[
                "title",
                "tags",
                "correspondent",
                "created",
                "document_type",
                "storage_path",
            ],
            true,
            true,
        );
        let id = workflow(test, ("Approved", 1), on(ADDED), vec![fill.clone()]).await;
        workflow(test, ("Not approved", 2), on(ADDED), vec![fill]).await;
        let mut clear = action(REMOVE, &[]);
        clear.remove_all_tags = Some(true);
        workflow(test, ("On edit", 3), on(3), vec![clear]).await;
        assert!(test.archive.approved_workflows(&test.system).await.unwrap().is_empty());
        approve(&mut importer, &base, id).await;
        let test = &importer.test;
        assert_eq!(test.archive.approved_workflows(&test.system).await.unwrap(), [id]);
        let clerk = test.actor(owner).await;
        assert!(test.archive.approved_workflows(&clerk).await.unwrap().is_empty());
        let working = importer.start().await;
        let values = ImportValues {
            owner_id: Some(owner),
            tags: vec![existing],
            ..Default::default()
        };
        let original = import(&importer, &working, "Bill.txt", values).await;
        let queued = tasks(&importer.test).await;
        assert_eq!(queued.len(), 1);
        let (task, input) = &queued[0];
        let input: serde_json::Value = serde_json::from_str(input).unwrap();
        assert_eq!(input, json!({"document_id":original.id}));
        let result = importer.end_of(task).await;
        assert_eq!(result.status, "success", "{result:?}");
        assert_eq!(result.owner, Some(owner));
        working.stop().await;
        server.abort();
        let document = importer.document(&Actor::system(), original.id).await;
        assert_eq!(document.title, "Z".repeat(128));
        assert_eq!(document.created.to_string(), "2024-06-02");
        assert_eq!(document.document_type_id, Some(bill));
        assert_eq!(document.storage_path_id, None);
        assert!(document.correspondent_id.is_some());
        assert_eq!(document.tags.len(), 3);
        assert!(document.tags.contains(&existing) && document.tags.contains(&known));
        let calls = heard.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].contains("The letter Bill.txt"));
    }
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn turning_off_ai_while_the_reply_waits_for_the_document_prevents_the_write_on_postgres() {
    revoke_while_waiting(WaitFor::Document).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn turning_off_ai_while_assigning_a_tag_prevents_the_write_on_postgres() {
    revoke_while_waiting(WaitFor::Tag).await;
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_tag_made_private_during_assignment_is_not_applied_on_postgres() {
    revoke_while_waiting(WaitFor::Private).await;
}

enum WaitFor {
    Document,
    Tag,
    Private,
}

async fn revoke_while_waiting(target: WaitFor) {
    use depaper_database::sea_query::LockType;
    use tokio::sync::Notify;
    let database = TestDatabase::create(System::Postgres).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let first = Arc::new(Notify::new());
    let started = first.clone();
    let wait = Arc::new(Notify::new());
    let resume = wait.clone();
    let reply = move || async move {
        started.notify_one();
        resume.notified().await;
        let result = json!({"title":"Other", "tags":["Letters"]});
        json!({"message":{"content":result.to_string()},"done":true}).to_string()
    };
    let router = Router::new().route("/api/chat", post(reply));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut importer = Importer::new(database).await;
    let tag = importer.test.tag("Letters", None).await;
    let (other, _) = importer.test.user("clerk", &["view_tag"]).await;
    let id = workflow(
        &importer.test,
        ("Tax letters", 1),
        on(ADDED),
        vec![automatic(&["title", "tags"], false, true)],
    )
    .await;
    approve(&mut importer, &base, id).await;
    let working = importer.start().await;
    let before = import(&importer, &working, "Review.txt", ImportValues::default()).await;
    let queued = tasks(&importer.test).await;
    assert_eq!(queued.len(), 1);
    tokio::time::timeout(Duration::from_secs(10), first.notified())
        .await
        .unwrap();
    let mut tx = importer.test.database.begin().await.unwrap();
    let (table, row) = match target {
        WaitFor::Document => ("depaper_documents", before.id),
        _ => ("depaper_tags", tag),
    };
    let lock = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new(table))
        .and_where(Expr::col(Alias::new("id")).eq(row))
        .lock(LockType::Update)
        .take();
    tx.fetch_one::<(i64,)>(&lock).await.unwrap();
    wait.notify_one();
    importer.test.wait_for_locks(1).await;
    if matches!(target, WaitFor::Private) {
        let update = Query::update()
            .table(Alias::new("depaper_tags"))
            .value(Alias::new("owner_id"), other)
            .and_where(Expr::col(Alias::new("id")).eq(tag))
            .take();
        tx.execute(&update).await.unwrap();
    } else {
        importer
            .test
            .sql("INSERT INTO depaper_configuration (name,value) VALUES ('ai_enabled','false')")
            .await;
    }
    tx.commit().await.unwrap();
    let done = importer.end_of(&queued[0].0).await;
    working.stop().await;
    server.abort();
    assert_eq!(done.status, "failure", "{done:?}");
    let doc = importer.document(&Actor::system(), before.id).await;
    assert_eq!(doc.title, before.title);
    assert_eq!(doc.tags, before.tags);
}

/// A model call may still be pending when the next worker polls the queue.
/// Keep the first call open until we have observed the other worker.
async fn ordered_actions(database: TestDatabase, event: i32, trash: bool) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let calls = Arc::new(AtomicUsize::new(0));
    let heard = calls.clone();
    let first = Arc::new(Notify::new());
    let started = first.clone();
    let wait = Arc::new(Notify::new());
    let resume = wait.clone();
    let reply = move || async move {
        if heard.fetch_add(1, Ordering::SeqCst) == 0 {
            started.notify_one();
            resume.notified().await;
        }
        let result = json!({"title":"After review","tags":["Reviewed"]});
        json!({"message":{"content":result.to_string()},"done":true}).to_string()
    };
    let router = Router::new().route("/api/chat", post(reply));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut importer = Importer::new(database).await;
    importer.at_once = 2;
    let reviewed = importer.test.tag("Reviewed", None).await;
    let mut actions = vec![
        automatic(&["title"], false, true),
        automatic(&["tags"], false, false),
    ];
    if trash {
        actions.insert(0, action(TRASH, &[]));
    }
    let id = workflow(&importer.test, ("Order", 1), on(event), actions).await;
    approve(&mut importer, &base, id).await;
    let working = importer.start().await;
    let record = end(&importer, &working, "Review.txt", ImportValues::default()).await;
    let document = record.result["document_id"].as_i64().unwrap();
    let worker = depaper_core::WorkflowRuns::new(working.imports.clone());
    if event == 3 {
        let test = &importer.test;
        let opened = test
            .archive
            .open::<Document>(&test.system, document)
            .await
            .unwrap();
        let input = depaper_core::DocumentInput {
            title: Some("Edited".into()),
            ..Default::default()
        };
        opened
            .change(&input, &Default::default(), Default::default())
            .await
            .unwrap();
        worker.run_waiting().await.unwrap();
    }
    assert!(in_trash(&importer.test).await.is_empty());
    let queued = tasks(&importer.test).await;
    assert_eq!(queued.len(), 2);
    tokio::time::timeout(Duration::from_secs(10), first.notified())
        .await
        .unwrap();
    importer.test.search_updates().await;
    // Wait for the next poll by an independent queue on the same database.
    let other = importer.start().await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    // A rename alone must not discard the answer.
    if event == 3 {
        importer.test.sql(&format!("UPDATE depaper_documents SET modified_before_move=modified_at, moved_at=modified_at+1, modified_at=modified_at+1 WHERE id={document}")).await;
    }
    let concurrent = calls.load(Ordering::SeqCst);
    wait.notify_one();
    assert_eq!(concurrent, 1);
    for (task, _) in queued {
        let done = importer.end_of(&task).await;
        assert_eq!(done.status, "success", "{done:?}");
    }
    other.stop().await;
    working.stop().await;
    server.abort();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(worker.run_waiting().await.unwrap(), 0);
    if trash {
        assert_eq!(
            in_trash(&importer.test).await,
            vec![(document, "After review".into())]
        );
    } else {
        let doc = importer.document(&Actor::system(), document).await;
        assert_eq!(doc.title, "After review");
        assert_eq!(doc.tags, vec![reviewed]);
    }
    assert_eq!(importer.test.search_updates().await, vec![document]);
}

on_every_system! {
    async fn two_servers_apply_the_actions_in_order(database: TestDatabase) {
        ordered_actions(database, ADDED, false).await;
    }
    async fn trash_waits_for_suggestions_during_import(database: TestDatabase) {
        ordered_actions(database, ADDED, true).await;
    }
    async fn trash_waits_for_suggestions_after_an_edit(database: TestDatabase) {
        ordered_actions(database, 3, true).await;
    }
}

/// Keep the first response in flight while a second action waits in the queue.
async fn changed_while_waiting(database: TestDatabase, change_owner: bool) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::Notify;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let ready = Arc::new(Notify::new());
    let answer = Arc::new(Notify::new());
    let count = Arc::new(AtomicUsize::new(0));
    let heard = count.clone();
    let received = ready.clone();
    let wait = answer.clone();
    let respond = move || async move {
        if heard.fetch_add(1, Ordering::SeqCst) == 0 {
            received.notify_one();
            wait.notified().await;
        }
        let result = json!({"title":"Other title","tags":["Mint"]});
        json!({"message":{"content":result.to_string()},"done":true}).to_string()
    };
    let router = Router::new().route("/api/chat", post(respond));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut importer = Importer::new(database).await;
    let (owner, _) = importer
        .test
        .user(
            "clerk",
            &["view_document", "change_document", "view_tag", "add_tag"],
        )
        .await;
    let fill = automatic(&["title", "tags"], true, true);
    let id = workflow(
        &importer.test,
        ("Tax letters", 1),
        on(ADDED),
        vec![fill.clone(), fill],
    )
    .await;
    approve(&mut importer, &base, id).await;
    let working = importer.start().await;
    let values = ImportValues {
        owner_id: Some(owner),
        ..Default::default()
    };
    let before = import(&importer, &working, "Tax.txt", values).await;
    let queued = tasks(&importer.test).await;
    assert_eq!(queued.len(), 2);
    tokio::time::timeout(Duration::from_secs(10), ready.notified())
        .await
        .unwrap();
    if change_owner {
        importer
            .test
            .sql(&format!(
                "UPDATE depaper_users SET is_active=FALSE WHERE id={owner}"
            ))
            .await;
    } else {
        importer
            .test
            .change::<Workflow>(
                id,
                WorkflowInput {
                    name: Some("Different scope".into()),
                    ..Default::default()
                },
            )
            .await;
    }
    answer.notify_one();
    for (task, _) in queued {
        let done = importer.end_of(&task).await;
        assert_eq!(done.status, "failure", "{done:?}");
        assert_eq!(done.attempt, 1);
        assert!(done.private_input.is_none());
        assert!(!done.result.to_string().contains("Tax"));
    }
    working.stop().await;
    server.abort();
    assert_eq!(count.load(Ordering::SeqCst), 1);
    let current = importer.document(&Actor::system(), before.id).await;
    assert_eq!(current.title, before.title);
    assert_eq!(current.tags, before.tags);
    let query = Query::select()
        .column(Alias::new("id"))
        .from(Alias::new("depaper_tags"))
        .take();
    let tags: Vec<(i64,)> = importer
        .test
        .database
        .connection()
        .await
        .unwrap()
        .fetch_all(&query)
        .await
        .unwrap();
    assert!(tags.is_empty());
}

on_every_system! {
    async fn a_changed_rule_stops_both_the_response_and_the_queued_request(database: TestDatabase) {
        changed_while_waiting(database, false).await;
    }

    async fn a_disabled_account_stops_both_the_response_and_the_queued_request(database: TestDatabase) {
        changed_while_waiting(database, true).await;
    }

    async fn ownerless_suggestions_keep_filled_fields_and_ignore_private_names(database: TestDatabase) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let reply = || async {
            let result = json!({"title":"Replacement","tags":["Hidden","Accounts","Unknown"],"dates":["2020-03-19"],
                "correspondents":["Known"],"document_types":["Public type"],"storage_paths":["Unknown"]});
            json!({"message":{"content":result.to_string()},"done":true}).to_string()
        };
        let router = Router::new().route("/api/chat", post(reply));
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let mut importer = Importer::new(database).await;
        let test = &importer.test;
        let (other, _) = test.user("other", &["view_tag"]).await;
        let private = test.tag("Hidden", None).await;
        test.sql(&format!(
            "UPDATE depaper_tags SET owner_id={other} WHERE id={private}"
        ))
        .await;
        let public = test.tag("Accounts", None).await;
        let known = correspondent(test, "Known").await;
        test.document_type("Public type", owned_by(None)).await;
        let automatic = automatic(
            &["tags", "correspondent", "created", "title", "storage_path"],
            false,
            false,
        );
        let id = workflow(test, ("Shared", 1), on(ADDED), vec![automatic]).await;
        approve(&mut importer, &base, id).await;
        let working = importer.start().await;
        let before = import(&importer, &working, "Shared.txt", ImportValues::default()).await;
        let queued = tasks(&importer.test).await;
        assert_eq!(queued.len(), 1);
        let result = importer.end_of(&queued[0].0).await;
        assert_eq!(result.status, "success", "{result:?}");
        working.stop().await;
        server.abort();
        let doc = importer.document(&Actor::system(), before.id).await;
        assert_eq!(doc.title, "Shared");
        assert_ne!(doc.created.to_string(), "2020-03-19");
        assert_eq!(doc.tags, vec![public]);
        assert_eq!(doc.correspondent_id, Some(known));
        assert_eq!(doc.storage_path_id, None);
        assert_eq!(doc.document_type_id, None);
        assert_eq!(importer.test.tag("Unknown", None).await, public + 1);
    }

    async fn approving_manual_requests_alone_still_runs_other_actions(database: TestDatabase) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap());
        let mut importer = Importer::new(database).await;
        let test = &importer.test;
        let public = test.tag("Accounts", None).await;
        let suggest = automatic(&["title"], false, true);
        workflow(
            test,
            ("Manual only", 1),
            on(ADDED),
            vec![suggest, action(ASSIGN, &[("assign_tags", &[public])])],
        )
        .await;
        let local = LanguageModel {
            enabled: true,
            backend: Some("ollama".into()),
            approval: Some(format!("ollama {base}")),
            endpoint: Some(Ok(base)),
            internal: true,
            ..Default::default()
        };
        importer.test.archive = importer
            .test
            .archive
            .clone()
            .with_workflow_suggestions(Models::new(local));
        let working = importer.start().await;
        let doc = import(&importer, &working, "Keep.txt", ImportValues::default()).await;
        assert_eq!(doc.tags, vec![public]);
        assert!(tasks(&importer.test).await.is_empty());
        working.stop().await;
        assert!(
            tokio::time::timeout(Duration::from_millis(50), listener.accept())
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn retry_only_timeouts_and_stop_after_three_retries() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let calls = Arc::new(AtomicUsize::new(0));
    let heard = calls.clone();
    let answer = move || async move {
        if heard.fetch_add(1, Ordering::SeqCst) < 4 {
            tokio::time::sleep(Duration::from_secs(8)).await;
        }
        axum::http::StatusCode::BAD_REQUEST
    };
    let router = Router::new().route("/api/chat", post(answer));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut importer = Importer::new(TestDatabase::create(System::Sqlite).await).await;
    let id = workflow(
        &importer.test,
        ("Tax letters", 1),
        on(ADDED),
        vec![automatic(&["title"], false, true)],
    )
    .await;
    approve(&mut importer, &base, id).await;
    importer
        .test
        .sql("INSERT INTO depaper_configuration (name,value) VALUES ('llm_request_timeout','1')")
        .await;
    let working = importer.start().await;
    for (name, total) in [("Timeout.txt", 4), ("Refused.txt", 5)] {
        let doc = import(&importer, &working, name, ImportValues::default()).await;
        let queued = tasks(&importer.test).await;
        let result = importer.end_of(&queued.last().unwrap().0).await;
        assert_eq!(result.status, "failure", "{result:?}");
        assert_eq!(result.attempt, 1);
        assert_eq!(calls.load(Ordering::SeqCst), total);
        assert_eq!(
            doc.title,
            importer.document(&Actor::system(), doc.id).await.title
        );
    }
    working.stop().await;
    server.abort();
}
