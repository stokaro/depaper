//! What workflows do with a new document. The unit tests of `depaper-core` have the filters
//! and the single actions.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;
#[path = "../../../crates/core/tests/common/log.rs"]
mod log;
#[allow(dead_code)]
#[path = "../../../crates/mail/tests/common/mod.rs"]
mod smtp;
#[path = "workflow_runs/suggestions.rs"]
mod suggestions;

use std::fs;
use std::time::Duration;

use common::live::{reader, superuser};
use common::{Test, TestDatabase, named, owned_by};
use depaper_core::{
    Actor, Audience, Correspondent, CustomField, CustomFieldInput, CustomValue, DataType, Document,
    DocumentType, Error, FileNames, ImportStep, ImportTarget, ImportValues, LabelInput,
    LiveMessage, MatchAlgorithm, Tag, TagInput, User, Workflow, WorkflowActionInput,
    WorkflowEmailInput, WorkflowInput, WorkflowTriggerInput,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use importer::{Importer, Record, Working};
use log::Log;
use serde_json::json;

const STARTED: i32 = 1;
const ADDED: i32 = 2;

const ASSIGN: i32 = 1;
const REMOVE: i32 = 2;
const MAIL: i32 = 3;
const TRASH: i32 = 6;

const USER: [&str; 2] = ["add_document", "view_document"];

fn on(kind: i32) -> WorkflowTriggerInput {
    let mut input = WorkflowTriggerInput::default();
    input.kind = Some(kind);
    input.is_for_every_file = true;
    input
}

/// Only for files whose name begins with this.
fn on_file(kind: i32, name: &str) -> WorkflowTriggerInput {
    let mut input = on(kind);
    input.filter_filename = Some(Some(format!("{name}*")));
    input
}

fn action(kind: i32, references: &[(&'static str, &[i64])]) -> WorkflowActionInput {
    let mut input = WorkflowActionInput::default();
    input.kind = Some(kind);
    let references = references.iter().map(|(name, ids)| (*name, ids.to_vec()));
    input.references = references.collect();
    input
}

fn title(template: &str) -> WorkflowActionInput {
    let mut input = action(ASSIGN, &[]);
    input.assign_title = Some(Some(template.into()));
    input
}

async fn workflow(
    test: &Test,
    (name, position): (&str, i32),
    trigger: WorkflowTriggerInput,
    actions: Vec<WorkflowActionInput>,
) -> i64 {
    let input = WorkflowInput {
        name: Some(name.into()),
        position: Some(position),
        triggers: Some(vec![trigger]),
        actions: Some(actions),
        ..WorkflowInput::default()
    };
    test.create::<Workflow>(input).await.object.id
}

async fn end(importer: &Importer, working: &Working, name: &str, values: ImportValues) -> Record {
    let system = Actor::system();
    let text = format!("The letter {name}");
    let task = working.upload(&system, name, text.as_bytes(), values).await;
    importer.end_of(&task.unwrap()).await
}

async fn import(
    importer: &Importer,
    working: &Working,
    name: &str,
    values: ImportValues,
) -> Document {
    let record = end(importer, working, name, values).await;
    assert_eq!(record.status, "success", "{record:?}");
    let id = record.result["document_id"].as_i64().unwrap();
    importer.document(&Actor::system(), id).await
}

/// The stored runs, in their order: the workflow, the document and the kind of the event.
async fn runs(test: &Test) -> Vec<(i64, Option<i64>, Option<i32>)> {
    let rows = Query::select()
        .columns(["workflow_id", "document_id", "trigger_kind"].map(Alias::new))
        .from(Alias::new("depaper_workflow_runs"))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.fetch_all(&rows).await.unwrap()
}

fn steps(heard: Vec<LiveMessage>) -> Vec<ImportStep> {
    let steps = heard.into_iter().filter_map(|message| match message {
        LiveMessage::Import(import) => Some(import.step),
        _ => None,
    });
    steps.collect()
}

async fn in_trash(test: &Test) -> Vec<(i64, String)> {
    let rows = Query::select()
        .columns(["id", "title"].map(Alias::new))
        .from(Alias::new("depaper_documents"))
        .and_where(Expr::col(Alias::new("deleted_at")).is_not_null())
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.fetch_all(&rows).await.unwrap()
}

async fn correspondent(test: &Test, name: &str) -> i64 {
    let created = test.create::<Correspondent>(named(name)).await;
    created.object.label.id
}

fn letter(include_document: bool, subject: &str) -> WorkflowActionInput {
    let mut mail = action(MAIL, &[]);
    mail.email = Some(WorkflowEmailInput {
        subject: subject.into(),
        body: "Read this at {{ doc_url }}".into(),
        recipients: "a@example.test, b@example.test".into(),
        include_document,
    });
    mail
}

fn point_at(importer: &mut Importer, server: &smtp::Server) {
    let mailer = server.mailer(|s| s.host = "127.0.0.1".into());
    importer.test.archive = importer
        .test
        .archive
        .clone()
        .with_workflow_mail(mailer, Some("https://docs.example.test/docs".into()));
}

async fn ready_for_mail(database: TestDatabase, server: &smtp::Server) -> Importer {
    let mut importer = Importer::new(database).await;
    importer.test.archive = importer
        .test
        .archive
        .clone()
        .with_secret_key(&common::random_password());
    point_at(&mut importer, server);
    importer
}

/// Stand in for a receiver without opening a network connection.
#[derive(Clone, Debug, Default)]
struct Receiver(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl Receiver {
    fn count(&self) -> usize {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl depaper_core::WebhookSender for Receiver {
    fn accepts(&self, _: &str) -> bool {
        true
    }

    fn send(
        &self,
        request: depaper_core::WebhookRequest,
        file: Option<depaper_mail::Attachment>,
    ) -> futures_util::future::BoxFuture<'_, depaper_core::WebhookResult> {
        use depaper_core::{WebhookContent, WebhookResult};
        Box::pin(async move {
            let WebhookContent::Fields(fields) = request.content else {
                panic!("expected fields");
            };
            assert_eq!(fields["subject"], "First");
            assert_eq!(request.headers["X-Team"], "{{ doc_title }}");
            let file = file.unwrap();
            assert_eq!(file.name, "sample.txt");
            assert_eq!(file.content, b"The letter sample.txt");
            match self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
                3 => std::future::pending().await,
                _ => WebhookResult::Rejected,
            }
        })
    }
}

fn original_webhook() -> WorkflowActionInput {
    let mut hook = action(4, &[]);
    hook.webhook = Some(depaper_core::WorkflowWebhookInput {
        url: "https://receiver.example.test/events".into(),
        params: json!({"subject": "{{ doc_title }}"}),
        use_params: true,
        as_json: true,
        include_document: true,
        headers: depaper_core::InputSecret::new(json!({"X-Team": "{{ doc_title }}"})),
        ..Default::default()
    });
    hook
}

#[tokio::test]
async fn a_crash_on_the_last_attempt_cannot_send_a_fifth_request() {
    let db = TestDatabase::create(System::Sqlite).await;
    let mut importer = Importer::new(db).await;
    let receiver = Receiver::default();
    importer.test.archive = importer
        .test
        .archive
        .clone()
        .with_secret_key(&common::random_password())
        .with_workflow_webhooks(receiver.clone());
    let test = &importer.test;
    let working = importer.start().await;
    workflow(
        test,
        ("Letter", 1),
        on_file(ADDED, "sample"),
        vec![title("First"), original_webhook(), title("Second")],
    )
    .await;
    let document = import(&importer, &working, "sample.txt", ImportValues::default()).await;
    assert_eq!(document.title, "Second");
    let worker = depaper_core::WorkflowRuns::new(working.imports.clone());
    working.stop().await;
    for attempt in 1..=3 {
        assert_eq!(worker.deliver_waiting().await.unwrap(), 1);
        assert_eq!(receiver.count(), attempt);
        assert_eq!(worker.deliver_waiting().await.unwrap(), 0);
        test.sql("UPDATE depaper_workflow_deliveries SET try_at=0")
            .await;
    }
    let fourth = worker.deliver_waiting();
    tokio::select! {
        result = fourth => panic!("the receiver should be waiting: {result:?}"),
        () = tokio::time::sleep(Duration::from_secs(2)) => {}
    }
    assert_eq!(receiver.count(), 4);
    test.sql("UPDATE depaper_workflow_deliveries SET try_at=0")
        .await;
    worker.deliver_waiting().await.unwrap();
    assert_eq!(receiver.count(), 4);
}

on_every_system! {
    async fn a_workflow_mail_waits_for_the_document_and_survives_a_restart(database: TestDatabase) {
        let log = Log::start();
        let server = smtp::Server::start(smtp::Behavior::default()).await;
        let importer = ready_for_mail(database, &server).await;
        let test = &importer.test;
        let mail = letter(true, "New {{ doc_title }}");
        workflow(test, ("Letter", 1), on_file(ADDED, "sample"), vec![mail, action(TRASH, &[])]).await;
        let working = importer.start().await;
        let sent = end(&importer, &working, "sample.txt", ImportValues::default()).await;
        assert_eq!(sent.status, "success", "{sent:?}");
        let id = sent.result["document_id"].as_i64().unwrap();
        working.stop().await;
        assert!(server.heard().mails.is_empty());
        assert_eq!(in_trash(&importer.test).await, [(id, "sample".to_owned())], "{:?}",log.lines(""));
        let query = Query::select().column(Alias::new("payload"))
            .from(Alias::new("depaper_workflow_deliveries")).take();
        let mut db = importer.test.database.connection().await.unwrap();
        let (stored,): (String,) = db.fetch_one(&query).await.unwrap();
        drop(db);
        assert!(!stored.contains("sample") && !stored.contains("example.test"));
        let working = importer.start().await;
        let [one, two] = [(); 2].map(|()| depaper_core::WorkflowRuns::new(working.imports.clone()));
        let (a, b) = tokio::join!(one.deliver_waiting(), two.deliver_waiting());
        assert_eq!(a.unwrap() + b.unwrap(), 1);
        assert_eq!(one.deliver_waiting().await.unwrap(), 0);
        let letter = String::from_utf8(server.mail()).unwrap();
        for expected in ["a@example.test", "b@example.test", "New sample", "sample.txt"] {
            assert!(letter.contains(expected), "missing {expected}");
        }
        let url = format!("https://docs.example.test/docs/documents/{id}/");
        assert!(letter.contains(&url));
        working.stop().await;
    }

    async fn workflow_mail_retries_only_temporary_refusals(database: TestDatabase) {
        let log = Log::start();
        let busy = smtp::Server::start(smtp::Behavior {
            refuses: Some(("RCPT", "450 postponed")), ..Default::default()
        }).await;
        let mut importer = ready_for_mail(database, &busy).await;
        let rule = workflow(&importer.test, ("Letter", 1), on(ADDED), vec![letter(true, "First")]).await;
        let working = importer.start().await;
        let doc = import(&importer, &working, "letter.txt", ImportValues::default()).await;
        working.stop().await;
        let due = |importer: &Importer| depaper_core::WorkflowRuns::new(importer.imports());
        assert_eq!(due(&importer).deliver_waiting().await.unwrap(), 1);
        assert!(busy.heard().has("RCPT"));
        assert_eq!(due(&importer).deliver_waiting().await.unwrap(), 0);
        let db = &importer.test;
        db.sql("UPDATE depaper_workflow_deliveries SET try_at=0").await;
        let ready = smtp::Server::start(Default::default()).await;
        point_at(&mut importer, &ready);
        assert_eq!(due(&importer).deliver_waiting().await.unwrap(), 1);
        assert_eq!(ready.heard().mails.len(), 1);
        let history = importer.test.archive.history(&Actor::system(), doc.id).await.unwrap();
        assert!(history.iter().any(|entry| entry.changes.get("Email Sent").is_some_and(
            |change| change[1] == "a@example.test, b@example.test")), "{history:?}");
        let refuses = smtp::Server::start(smtp::Behavior {
            refuses: Some(("RCPT", "550 not accepted")), ..Default::default()
        }).await;
        point_at(&mut importer, &refuses);
        let working = importer.start().await;
        let refused = import(&importer, &working, "refused.txt", Default::default()).await;
        working.stop().await;
        assert_eq!(due(&importer).deliver_waiting().await.unwrap(), 1);
        assert!(refuses.heard().has("RCPT"));
        assert_eq!(log.lines("recipient or message was refused").iter().filter(|line| {
            line.contains(&format!("workflow={rule}")) && line.contains(&format!("document={}", refused.id))
        }).count(), 1, "{:?}",log.lines(""));
        importer.test.sql("UPDATE depaper_workflow_deliveries SET try_at=0").await;
        assert_eq!(due(&importer).deliver_waiting().await.unwrap(), 0);
    }

    async fn workflow_mail_at_start_attaches_only_a_stored_original(database: TestDatabase) {
        let log = Log::start();
        let server = smtp::Server::start(Default::default()).await;
        let mut importer = ready_for_mail(database, &server).await;
        importer.settings.deletes_duplicates = true;
        let actions = vec![letter(false, "Start {{ doc_title }}"), letter(true, "Attached {{ doc_title }}")];
        workflow(&importer.test, ("At start", 1), on(STARTED), actions).await;
        let working = importer.start().await;
        let record = end(&importer, &working, "sample.txt", Default::default()).await;
        assert_eq!(record.status, "success", "{record:?}");
        let second = end(&importer, &working, "sample.txt", Default::default()).await;
        assert_ne!(second.status, "success", "{second:?}");
        working.stop().await;
        let deliveries = depaper_core::WorkflowRuns::new(importer.imports());
        assert_eq!(deliveries.deliver_waiting().await.unwrap(), 3);
        let heard = server.heard();
        let texts: Vec<_> = heard.mails.iter().map(|message| String::from_utf8_lossy(message)).collect();
        assert_eq!(texts.iter().filter(|m| m.contains("Start sample")).count(), 2);
        assert_eq!(texts.iter().filter(|m| m.contains("sample.txt")).count(), 1);
        assert_eq!(log.lines("workflow attachments were not sent").len(), 1);
    }

    async fn workflow_mail_waits_for_the_next_hour_and_can_be_canceled(database: TestDatabase) {
        let log = Log::start();
        let server = smtp::Server::start(Default::default()).await;
        let importer = ready_for_mail(database, &server).await;
        let test = &importer.test;
        let rule = workflow(test, ("Letter", 1), on(ADDED), vec![letter(true, "First")]).await;
        let working = importer.start().await;
        for name in ["one.txt","two.txt"] {
            import(&importer, &working, name, Default::default()).await;
        }
        working.stop().await;
        let deliveries = depaper_core::WorkflowRuns::new(importer.imports());
        test.sql(&format!(
            "INSERT INTO depaper_workflow_deliveries (id,workflow_id,recipients,created_at,try_at,attempts,charged_at)
             SELECT 'prior',{rule},199,MAX(created_at),0,0,MAX(created_at) FROM depaper_workflow_deliveries"
        )).await;
        assert_eq!(deliveries.deliver_waiting().await.unwrap(), 0);
        assert_eq!(log.lines("hourly limit").len(), 1);
        assert!(server.heard().mails.is_empty());
        test.sql("UPDATE depaper_workflow_deliveries SET charged_at=0,try_at=0").await;
        assert_eq!(deliveries.deliver_waiting().await.unwrap(), 2);
        let working = importer.start().await;
        import(&importer, &working, "three.txt", Default::default()).await;
        working.stop().await;
        test.change::<Workflow>(rule, WorkflowInput {
            actions: Some(vec![letter(false,"Changed")]), ..Default::default()
        }).await;
        assert_eq!(deliveries.deliver_waiting().await.unwrap(), 0);
        assert_eq!(server.heard().mails.len(), 2);
    }

    async fn invalid_workflow_mail_does_not_stop_later_actions(database: TestDatabase) {
        let log = Log::start();
        let server = smtp::Server::start(Default::default()).await;
        let importer = ready_for_mail(database, &server).await;
        let working = importer.start().await;
        workflow(&importer.test, ("Broken", 1), on(ADDED), vec![
            letter(false, "Bad {{ unknown_key }}"), title("Continued")
        ]).await;
        let doc = import(&importer, &working, "sample.txt", Default::default()).await;
        working.stop().await;
        assert_eq!(doc.title, "Continued");
        let deliveries = depaper_core::WorkflowRuns::new(importer.imports());
        assert_eq!(deliveries.deliver_waiting().await.unwrap(), 0);
        assert_eq!(log.lines("invalid template").len(), 1);
        assert!(server.heard().mails.is_empty());
    }

    async fn workflow_mail_sees_the_title_at_each_action(database: TestDatabase) {
        let server = smtp::Server::start(Default::default()).await;
        let importer = ready_for_mail(database, &server).await;
        let working = importer.start().await;
        for (kind, name, first, last) in [
            (STARTED, "Early", "Received", "Assigned"),
            (ADDED, "Stored", "Opened", "Filed"),
        ] {
            let actions = vec![letter(false, "Before {{ doc_title }}"), title(first),
                letter(false, "At {{ doc_title }}"), title(last)];
            workflow(&importer.test, (name, 1), on(kind), actions).await;
        }
        let doc = import(&importer, &working, "letter.txt", Default::default()).await;
        assert_eq!(doc.title, "Filed");
        working.stop().await;
        let deliveries = depaper_core::WorkflowRuns::new(importer.imports());
        assert_eq!(deliveries.deliver_waiting().await.unwrap(), 4);
        let heard = server.heard();
        let texts: Vec<_> = heard.mails.iter().map(|message| String::from_utf8_lossy(message)).collect();
        for expected in ["Before letter", "At Received", "Before Assigned", "At Opened"] {
            assert!(texts.iter().any(|message| message.contains(expected)), "missing {expected}");
        }
    }

    async fn accepted_workflow_mail_is_recorded_across_an_edit(database: TestDatabase) {
        let ready = std::sync::Arc::new(tokio::sync::Notify::new());
        let server = smtp::Server::start(smtp::Behavior {
            before_data: Some(ready.clone()), ..Default::default()
        }).await;
        let importer = ready_for_mail(database, &server).await;
        let test = &importer.test;
        let rule = workflow(test, ("Letter", 1), on(ADDED), vec![letter(true, "First")]).await;
        let working = importer.start().await;
        let doc = import(&importer, &working, "one.txt", Default::default()).await;
        let deliveries = depaper_core::WorkflowRuns::new(importer.imports());
        let edit = async {
            tokio::time::timeout(Duration::from_secs(10), async {
                while !server.heard().has("DATA") {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }).await.unwrap();
            // SMTP is still waiting. Another import must make progress.
            import(&importer, &working, "two.txt", Default::default()).await;
            test.change::<Workflow>(rule, WorkflowInput {
                is_enabled: Some(false), ..Default::default()
            }).await;
            ready.notify_one();
        };
        let (sent, ()) = tokio::join!(deliveries.deliver_waiting(),edit);
        assert_eq!(sent.unwrap(), 1);
        working.stop().await;
        assert_eq!(server.heard().mails.len(), 1);
        let history = test.archive.history(&Actor::system(), doc.id).await.unwrap();
        assert!(history.iter().any(|entry| entry.changes.contains_key("Email Sent")));
        let rows = Query::select().column(Alias::new("recipients"))
            .from(Alias::new("depaper_workflow_deliveries"))
            .and_where(Expr::col(Alias::new("charged_at")).is_not_null()).take();
        let charged: Vec<(i32,)> = test.database.connection().await.unwrap().fetch_all(&rows).await.unwrap();
        assert_eq!(charged, [(2,)]);
    }

    async fn expired_workflow_mail_consumes_no_recipient_budget(database: TestDatabase) {
        let server = smtp::Server::start(Default::default()).await;
        let importer = ready_for_mail(database, &server).await;
        let test = &importer.test;
        workflow(test, ("Letter", 1), on(ADDED), vec![letter(false, "Old")]).await;
        let working = importer.start().await;
        import(&importer, &working, "old.txt", Default::default()).await;
        test.sql("UPDATE depaper_workflow_deliveries SET created_at=0").await;
        let deliveries = depaper_core::WorkflowRuns::new(importer.imports());
        deliveries.deliver_waiting().await.unwrap();
        assert!(server.heard().commands.is_empty());
        import(&importer, &working, "new.txt", Default::default()).await;
        working.stop().await;
        assert_eq!(deliveries.deliver_waiting().await.unwrap(), 1);
        test.sql("UPDATE depaper_workflow_deliveries SET created_at=0").await;
        assert_eq!(deliveries.deliver_waiting().await.unwrap(), 0);
        let rows = Query::select().column(Alias::new("recipients"))
            .from(Alias::new("depaper_workflow_deliveries"))
            .and_where(Expr::col(Alias::new("charged_at")).is_not_null()).take();
        let charged: Vec<(i32,)> = test.database.connection().await.unwrap().fetch_all(&rows).await.unwrap();
        assert_eq!(charged, [(2,)]);
    }

    async fn each_workflow_sees_the_ones_before_it(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let [first, second] = [correspondent(test, "First").await, correspondent(test, "Second").await];
        let rule = LabelInput {
            match_text: Some("letter".into()),
            match_algorithm: Some(MatchAlgorithm::AnyWord),
            ..named("A rule")
        };
        test.create::<Correspondent>(rule.clone()).await;
        let by_rule = test.create::<DocumentType>(rule).await.object.label.id;
        let above = test.tag("Above", None).await;
        let below = test.tag("Below", Some(above)).await;
        let seen = test.tag("Seen", None).await;
        let missed = test.tag("Missed", None).await;

        let assign = |field, id| vec![action(ASSIGN, &[(field, &[id])])];
        // The number counts, and then the age.
        let late = workflow(test, ("Late", 2), on(STARTED), assign("assign_correspondent", second)).await;
        let early = workflow(test, ("Early", 1), on(STARTED), assign("assign_correspondent", first)).await;
        let with = |tag| {
            let mut input = on(ADDED);
            input.references = vec![
                ("filter_has_all_tags", vec![tag]),
                ("filter_has_document_type", vec![by_rule]),
                ("filter_has_correspondent", vec![second]),
            ];
            input
        };
        workflow(test, ("Too early", 0), with(above), assign("assign_tags", missed)).await;
        let tags = workflow(test, ("Tags", 1), on(ADDED), assign("assign_tags", below)).await;
        let sees = workflow(test, ("Sees", 1), with(above), assign("assign_tags", seen)).await;
        let off = workflow(test, ("Off", 9), on(ADDED), assign("assign_tags", missed)).await;
        test.change::<Workflow>(off, WorkflowInput { is_enabled: Some(false), ..Default::default() }).await;

        let document = import(&importer, &working, "a.txt", ImportValues::default()).await;
        assert_eq!(document.correspondent_id, Some(second));
        assert_eq!(document.document_type_id, Some(by_rule));
        assert_eq!(document.tags, [above, below, seen]);
        let id = Some(document.id);
        let expected = [
            (early, id, Some(STARTED)),
            (late, id, Some(STARTED)),
            (tags, id, Some(ADDED)),
            (sees, id, Some(ADDED)),
        ];
        assert_eq!(runs(test).await, expected);
        // Nobody of the users did this.
        for entry in test.history(document.id).await {
            assert_eq!(entry.actor_id, None, "{entry:?}");
        }
        working.stop().await;
    }

    async fn a_new_document_is_private_from_the_start(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let group = test.group("Office", &USER).await;
        let mut anna = reader(test, "anna", &USER).await;
        let mut ben = reader(test, "ben", &USER).await;
        let mut carl = reader(test, "carl", &USER).await;
        let mut root = superuser(test).await;
        test.join(ben.user, &[group]).await;

        let to_anna = action(ASSIGN, &[("assign_owner", &[anna.user]), ("assign_view_groups", &[group])]);
        for (name, kind) in [("started", STARTED), ("added", ADDED)] {
            workflow(test, (name, 1), on_file(kind, name), vec![to_anna.clone()]).await;
        }
        for name in ["started", "added"] {
            let file = importer.file(&format!("{name}.txt"), name.as_bytes());
            let task = working.consume(&file).await;
            let record = importer.end_of(&task).await;
            assert_eq!(record.status, "success", "{record:?}");
            // Without an owner, everybody would see the task with the name of the file.
            assert_eq!(record.owner, Some(anna.user), "{name}");
            let id = record.result["document_id"].as_i64().unwrap();
            for (user, sees) in [(anna.user, true), (ben.user, true), (carl.user, false)] {
                let actor = test.actor(user).await;
                let found = test.archive.get::<Document>(&actor, id, Default::default()).await;
                assert_eq!(found.is_ok(), sees, "{name} {user}");
            }
            // The workflow at the start runs before the first message. The one at the end can only
            // hide the last one.
            let before = if name == "started" { 0 } else { 5 };
            for (browser, count) in [(&mut anna, 6), (&mut ben, 6), (&mut carl, before), (&mut root, 6)] {
                assert_eq!(steps(browser.heard(test).await).len(), count, "{name} {}", browser.user);
            }
        }

        // The message about a failure has the name of the file too.
        let file = importer.file("started.zip", b"PK\x03\x04 no archive");
        let record = importer.end_of(&working.consume(&file).await).await;
        assert_eq!((&*record.status, record.owner), ("failure", Some(anna.user)));
        let all = [ImportStep::NewFile, ImportStep::UnsupportedType];
        for (browser, steps_of) in [(&mut anna, &all[..]), (&mut ben, &all), (&mut carl, &[])] {
            assert_eq!(steps(browser.heard(test).await), steps_of, "{}", browser.user);
        }

        // Whoever has sent the file still sees what became of it.
        let actor = test.actor(carl.user).await;
        let values = ImportValues { owner_id: Some(carl.user), ..Default::default() };
        // The rules count that the owner of the document can see at this moment.
        let mut private = Vec::new();
        for user in [anna.user, carl.user] {
            let label = LabelInput {
                match_text: Some("started added".into()),
                match_algorithm: Some(MatchAlgorithm::AnyWord),
                ..named(&format!("Of {user}"))
            };
            let input = TagInput { label, ..TagInput::default() };
            let sharing = owned_by(Some(user));
            let tag = test.archive.create::<Tag>(&test.system, input, sharing).await.unwrap();
            private.push(tag.shown().unwrap().object.label.id);
        }
        for (name, tag) in [("started 2", private[0]), ("added 2", private[1])] {
            let sent = working.upload(&actor, name, name.as_bytes(), values.clone());
            let record = importer.end_of(&sent.await.unwrap()).await;
            assert_eq!(record.owner, Some(carl.user), "{name}");
            let id = record.result["document_id"].as_i64().unwrap();
            let owner = test.owners("depaper_documents").await;
            assert_eq!(owner.last(), Some(&Some(anna.user)), "{name}");
            let found = test.archive.get::<Document>(&actor, id, Default::default()).await;
            assert!(found.is_err(), "{name}");
            assert_eq!(importer.document(&test.system, id).await.tags, [tag], "{name}");
            // So the upload does not seem to hang. Nothing says who has the document.
            let heard = carl.heard(test).await;
            assert_eq!(heard.len(), 6, "{name}");
            for message in heard {
                let LiveMessage::Import(import) = message else {
                    panic!("{message:?}");
                };
                assert_eq!(import.document_id, None);
                let known = Audience { owner: Some(carl.user), ..Audience::default() };
                assert_eq!(import.audience, known, "{name}");
            }
        }
        working.stop().await;
    }

    async fn a_user_who_gets_documents_cannot_go(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let (held, begun) = (importer.path("held"), importer.path("begun"));
        importer.before_programs(&format!(
            // The upload runs the first one, to find the type of the file.
            "echo >> '{0}'; while [ -e '{1}' ] && [ $(wc -l < '{0}') -gt 1 ]; do sleep 0.05; done",
            begun.display(),
            held.display(),
        ));
        let test = &importer.test;
        let working = importer.start().await;
        let [(carl, _), (anna, _)] = [test.user("carl", &USER).await, test.user("anna", &USER).await];
        let to_anna = action(ASSIGN, &[("assign_owner", &[anna])]);
        let id = workflow(test, ("To Anna", 1), on(STARTED), vec![to_anna]).await;

        // Without her, the next document would be there for everybody. That is so for a workflow
        // that is off too: whoever turns it on would not see it.
        for is_enabled in [true, false] {
            let input = WorkflowInput { is_enabled: Some(is_enabled), ..Default::default() };
            test.change::<Workflow>(id, input).await;
            let answer = test.archive.delete::<User>(&test.system, anna).await;
            let Err(Error::Invalid(problems)) = answer else {
                panic!("{answer:?}");
            };
            assert!(format!("{problems:?}").contains("UserGetsDocuments"), "{problems:?}");
        }
        let input = WorkflowInput { is_enabled: Some(true), ..Default::default() };
        test.change::<Workflow>(id, input).await;

        // Somebody deletes the workflow and then Anna while an import runs.
        let values = ImportValues { owner_id: Some(carl), ..Default::default() };
        let actor = test.actor(carl).await;
        fs::write(&held, "").unwrap();
        let log = Log::start();
        let task = working.upload(&actor, "b.txt", b"b.txt", values).await.unwrap();
        while fs::read(&begun).unwrap().len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        test.archive.delete::<Workflow>(&test.system, id).await.unwrap();
        test.archive.delete::<User>(&test.system, anna).await.unwrap();
        fs::remove_file(&held).unwrap();
        let record = importer.end_of(&task).await;
        assert_eq!(record.status, "success", "{record:?}");
        assert_eq!(test.owners("depaper_documents").await, [Some(carl)]);
        assert_eq!(log.lines("so the import begins again").len(), 1);
        working.stop().await;
    }

    /// An old database can have an action with a user who does not exist.
    async fn a_file_for_a_missing_user_is_not_for_everybody(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let (carl, _) = test.user("carl", &USER).await;
        for (name, kind) in [("started", STARTED), ("added", ADDED)] {
            let id = workflow(test, (name, 1), on_file(kind, name), vec![action(ASSIGN, &[])]).await;
            test.sql(&format!(
                "INSERT INTO depaper_workflow_action_objects (action_id, role, object_kind, object_id)
                 SELECT id, 'assign_owner', 'user', 4711 FROM depaper_workflow_actions
                 WHERE workflow_id = {id}"
            )).await;
            // The sender keeps an upload.
            let values = ImportValues { owner_id: Some(carl), ..Default::default() };
            import(&importer, &working, &format!("{name} 1.txt"), values).await;
            assert_eq!(test.owners("depaper_documents").await.pop(), Some(Some(carl)));
            // Nobody else is there for a file from the folder.
            let file = importer.file(&format!("{name} 2.txt"), name.as_bytes());
            let record = importer.end_of(&working.consume(&file).await).await;
            assert_eq!(record.status, "failure", "{record:?}");
            assert!(record.message().contains("a user who does not exist"), "{record:?}");
            assert!(file.exists());
        }
        assert_eq!(importer.document_ids().await.len(), 2);
        working.stop().await;
    }

    async fn a_new_attempt_asks_the_workflows_again(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        let (held, begun) = (importer.path("held"), importer.path("begun"));
        importer.before_programs(&format!(
            "echo >> '{}'; while [ -e '{}' ]; do sleep 0.05; done",
            begun.display(),
            held.display(),
        ));
        let test = &importer.test;
        let [(anna, _), (ben, _)] = [test.user("anna", &USER).await, test.user("ben", &USER).await];
        let to = |user| vec![action(ASSIGN, &[("assign_owner", &[user])])];
        let first = workflow(test, ("First", 1), on(STARTED), to(anna)).await;
        let seen = test.tag("Seen", None).await;
        let tag = vec![action(ASSIGN, &[("assign_tags", &[seen])])];
        let second = workflow(test, ("Second", 1), on(ADDED), tag).await;

        let working = importer.start().await;
        fs::write(&held, "").unwrap();
        let task = working.consume(&importer.file("a.txt", b"A letter")).await;
        while !begun.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        working.stop().await;
        assert_eq!(runs(test).await, []);
        let input = WorkflowInput { actions: Some(to(ben)), ..Default::default() };
        test.change::<Workflow>(first, input).await;
        fs::remove_file(&held).unwrap();

        let working = importer.start().await;
        let mut record = importer.end_of(&task).await;
        while let Some(next) = record.result["next_task_id"].as_str() {
            // Also the task that has ended is not for everybody.
            assert_eq!(record.owner, Some(anna));
            record = importer.end_of(next).await;
        }
        assert_eq!((&*record.status, record.owner), ("success", Some(ben)));
        assert_eq!(test.owners("depaper_documents").await, [Some(ben)]);
        let id = record.result["document_id"].as_i64();
        let expected = [(first, id, Some(STARTED)), (second, id, Some(ADDED))];
        assert_eq!(runs(test).await, expected);
        working.stop().await;
    }

    async fn the_task_of_a_file_follows_its_document(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.deletes_duplicates = true;
        let test = &importer.test;
        let mut anna = reader(test, "anna", &USER).await;
        let mut ben = reader(test, "ben", &USER).await;
        let mut carl = reader(test, "carl", &USER).await;
        let working = importer.start().await;
        for (name, kind, user) in [("Anna", STARTED, anna.user), ("Ben", ADDED, ben.user)] {
            let to = action(ASSIGN, &[("assign_owner", &[user])]);
            workflow(test, (name, 1), on_file(kind, "letter"), vec![to]).await;
        }
        let file = importer.file("letter.txt", b"The letter");
        let record = importer.end_of(&working.consume(&file).await).await;
        assert_eq!((&*record.status, record.owner), ("success", Some(ben.user)));
        assert_eq!(test.owners("depaper_documents").await, [Some(ben.user)]);
        // Anna is no sender. She has heard the steps until the document became one of Ben.
        assert!(!steps(anna.heard(test).await).contains(&ImportStep::Finished));
        assert_eq!(steps(ben.heard(test).await), [ImportStep::Finished]);
        assert_eq!(steps(carl.heard(test).await), []);

        // A second copy is as private as the first one.
        let file = importer.file("letter 2.txt", b"The letter");
        let record = importer.end_of(&working.consume(&file).await).await;
        assert_eq!((&*record.status, record.owner), ("failure", Some(anna.user)));
        assert_eq!(steps(carl.heard(test).await), []);
        working.stop().await;
    }

    async fn what_a_workflow_starts_with_is_added_to_the_upload(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let [sent, given] = [test.tag("Sent", None).await, test.tag("Given", None).await];
        let [one, other] = [correspondent(test, "One").await, correspondent(test, "Other").await];
        let mut fields = Vec::new();
        for name in ["A", "B", "C"] {
            let input = CustomFieldInput {
                name: Some(name.into()),
                data_type: Some(DataType::Integer),
                ..Default::default()
            };
            fields.push(test.create::<CustomField>(input).await.object.id);
        }
        let mut assign = action(ASSIGN, &[
            ("assign_correspondent", &[other]),
            ("assign_tags", &[given]),
            ("assign_custom_fields", &fields),
        ]);
        assign.assign_title = Some(Some("{{ correspondent }} {{ custom_fields.A.value }}".into()));
        assign.assign_custom_field_values = Some(json!({fields[1].to_string(): 6}));
        workflow(test, ("Gives", 1), on(STARTED), vec![assign]).await;
        // It takes only what a workflow has given.
        let mut remove = action(REMOVE, &[]);
        remove.remove_all_tags = Some(true);
        workflow(test, ("Takes", 2), on(STARTED), vec![remove]).await;

        let values = ImportValues {
            title: Some("From the form".into()),
            correspondent_id: Some(one),
            tags: vec![sent],
            custom_fields: vec![(fields[0], json!(5)), (fields[1], json!(5))],
            ..Default::default()
        };
        let document = import(&importer, &working, "a.txt", values).await;
        assert_eq!(document.title, "Other 5");
        assert_eq!(document.correspondent_id, Some(other));
        assert_eq!(document.tags, [sent]);
        let mut found: Vec<_> = document.custom_fields.iter().map(|field| (field.field_id, field.value.clone())).collect();
        found.sort_by_key(|(id, _)| *id);
        let number = |number| Some(CustomValue::Integer(number));
        assert_eq!(found, [(fields[0], number(5)), (fields[1], number(6)), (fields[2], None)]);
        working.stop().await;
    }

    async fn inbox_tags_are_there_before_the_last_workflows(database: TestDatabase) {
        let mut importer = Importer::new(database).await;
        importer.settings.names = FileNames {
            template: Some("{{ tag_list }}/{{ title }}".into()),
            removes_missing: false,
        };
        let test = &importer.test;
        let working = importer.start().await;
        let inbox = TagInput { label: named("Inbox"), is_inbox_tag: Some(true), ..Default::default() };
        let inbox = test.create::<Tag>(inbox).await.object.label.id;
        let done = test.tag("Done", None).await;
        let mut has_inbox = on_file(ADDED, "out");
        has_inbox.references = vec![("filter_has_tags", vec![inbox])];
        let actions = vec![
            action(REMOVE, &[("remove_tags", &[inbox])]),
            action(ASSIGN, &[("assign_tags", &[done])]),
        ];
        workflow(test, ("Out of the inbox", 1), has_inbox, actions).await;
        for (name, tags, path) in [
            ("in.txt", vec![inbox], "Inbox/in.txt"),
            ("out.txt", vec![done], "Done/out.txt"),
        ] {
            let document = import(&importer, &working, name, ImportValues::default()).await;
            assert_eq!(document.tags, tags, "{name}");
            // The file has its last name at once.
            assert_eq!(importer.original(document.id).await.0, path);
        }
        working.stop().await;
    }

    async fn a_broken_message_cannot_hide_a_later_owner_assignment(database: TestDatabase) {
        let server = smtp::Server::start(Default::default()).await;
        let importer = ready_for_mail(database, &server).await;
        let working = importer.start().await;
        let test = &importer.test;
        let (owner, _) = test.user("ada", &USER).await;
        let broken = vec![action(TRASH, &[]), letter(false, "Bad {{ unknown_key }}")];
        workflow(test, ("First", 1), on(STARTED), broken).await;
        let assign = action(ASSIGN, &[("assign_owner", &[owner])]);
        workflow(test, ("Later", 2), on(STARTED), vec![assign, title("Still here")]).await;
        let file = importer.file("private.txt", b"Private folder file");
        let done = importer.end_of(&working.consume(&file).await).await;
        working.stop().await;
        assert_eq!(done.status, "success", "{done:?}");
        assert_eq!(test.owners("depaper_documents").await, [Some(owner)]);
        let id = done.result["document_id"].as_i64().unwrap();
        assert_eq!(importer.document(&Actor::system(), id).await.title, "Still here");
        assert_eq!(depaper_core::WorkflowRuns::new(importer.imports()).deliver_waiting().await.unwrap(), 0);
        assert!(server.heard().mails.is_empty());
    }

    async fn a_skipped_original_stays_with_its_sender_and_ends_the_workflows(database: TestDatabase) {
        let server = smtp::Server::start(Default::default()).await;
        let importer = ready_for_mail(database, &server).await;
        let test = &importer.test;
        let rights = ["add_document", "view_document", "view_paperlesstask"];
        let (sender, _) = test.user("ada", &rights).await;
        let (other, _) = test.user("ben", &rights).await;
        let actor = test.actor(sender).await;
        let working = importer.start().await;
        let actions = vec![
            action(TRASH, &[]),
            action(ASSIGN, &[("assign_owner", &[other])]),
            letter(false, "Skipped by first rule"),
        ];
        workflow(test, ("First", 1), on(STARTED), actions).await;
        workflow(test, ("Later", 2), on(STARTED), vec![letter(false, "Must not run")]).await;
        let values = ImportValues { owner_id: actor.user_id(), ..Default::default() };
        let upload = working.upload(&actor, "private.txt", b"Private source", values).await.unwrap();
        let done = importer.end_of(&upload).await;
        assert_eq!(done.status, "success", "{done:?}");
        assert_eq!(done.result["workflow_skipped"], true, "{done:?}");
        assert_eq!(done.owner, Some(sender));
        assert!(importer.document_ids().await.is_empty());
        assert!(in_trash(test).await.is_empty());
        let source = Query::select()
            .column(Alias::new("task_id"))
            .from(Alias::new("depaper_scan_sources"))
            .and_where(Expr::col(Alias::new("storage_id")).eq(upload.clone()))
            .take();
        let (id,): (i64,) = test.database.connection().await.unwrap().fetch_one(&source).await.unwrap();
        let (name, key, _) = test.archive.original_scan(&actor, id).await.unwrap();
        assert_eq!(name, "private.txt");
        assert_eq!(key, upload);
        assert!(matches!(test.archive.original_scan(&test.actor(other).await, id).await, Err(Error::NotFound)));
        working.stop().await;
        let deliveries = depaper_core::WorkflowRuns::new(importer.imports());
        assert_eq!(deliveries.deliver_waiting().await.unwrap(), 1);
        let heard = server.heard();
        assert_eq!(heard.mails.len(), 1);
        let message = String::from_utf8_lossy(&heard.mails[0]);
        assert!(message.contains("Skipped by first rule"));
        assert!(!message.contains("Private source"));
    }

    async fn a_skipped_upload_stays_when_its_private_copy_cannot_be_saved(database: TestDatabase) {
        let importer = Importer::new(database).await;
        workflow(&importer.test, ("Skip", 1), on(STARTED), vec![action(TRASH, &[])]).await;
        let working = importer.start().await;
        let folder = importer.path("media/documents/depaper-scans");
        fs::create_dir_all(&folder).unwrap();
        fs::rename(&folder, importer.path("unavailable")).unwrap();
        fs::write(&folder, b"Another file").unwrap();
        let done = end(&importer, &working, "letter.txt", ImportValues::default()).await;
        assert_eq!(done.status, "failure", "{done:?}");
        assert_ne!(done.result["scan_original"], true);
        assert!(importer.document_ids().await.is_empty());
        assert_eq!(fs::read(importer.kept_file(&done)).unwrap(), b"The letter letter.txt");
        assert_eq!(fs::read(folder).unwrap(), b"Another file");
        working.stop().await;
    }

    async fn the_trash_is_the_last_step(database: TestDatabase) {
        let importer = Importer::new(database).await;
        let test = &importer.test;
        let working = importer.start().await;
        let never = test.tag("Never", None).await;
        let trash = || action(TRASH, &[]);
        workflow(test, ("Away", 1), on_file(ADDED, "away"), vec![trash(), title("Thrown away")]).await;
        let after = vec![action(ASSIGN, &[("assign_tags", &[never])])];
        workflow(test, ("After", 2), on_file(ADDED, "away"), after).await;
        let mut mail = action(MAIL, &[]);
        mail.email = Some(WorkflowEmailInput {
            subject: "New".into(),
            body: "Text".into(),
            recipients: "ada@example.org".into(),
            include_document: true,
        });
        workflow(test, ("Send it", 1), on_file(ADDED, "sent"), vec![mail, trash(), title("Sent")]).await;
        workflow(test, ("At once", 1), on_file(STARTED, "early"), vec![trash()]).await;

        let log = Log::start();
        let away = end(&importer, &working, "away.txt", ImportValues::default()).await;
        assert_eq!(away.status, "success", "{away:?}");
        let id = away.result["document_id"].as_i64().unwrap();
        assert_eq!(in_trash(test).await, [(id, "Thrown away".to_owned())]);
        assert_eq!(runs(test).await.len(), 1);
        // No mail server is configured. Without the message the document would only be gone.
        for _ in 0..2 {
            let name = format!("sent {}.txt", runs(test).await.len());
            let sent = import(&importer, &working, &name, ImportValues::default()).await;
            assert_eq!(sent.title, "Sent");
        }
        let before = importer.document_ids().await;
        let uploaded = working.upload(&Actor::system(), "early.txt", b"Private upload", ImportValues::default()).await.unwrap();
        let file = importer.file("early-folder.txt", b"Private folder file");
        let from_folder = working.consume(&file).await;
        for (task, bytes) in [
            (uploaded, b"Private upload".as_slice()),
            (from_folder, b"Private folder file".as_slice()),
        ] {
            let done = importer.end_of(&task).await;
            assert_eq!(done.status, "success", "{done:?}");
            assert!(done.result["document_id"].is_null(), "{done:?}");
            assert_eq!(done.result["scan_original"], true, "{done:?}");
            assert_eq!(done.result["workflow_skipped"], true, "{done:?}");
            assert!(done.result["reason"].as_str().unwrap().contains("workflow"));
            let source = importer.path("media/documents/depaper-scans").join(&task);
            assert_eq!(fs::read(source).unwrap(), bytes);
        }
        assert!(importer.is_tidy().await);
        assert!(importer::is_gone(&file).await);
        assert_eq!(importer.document_ids().await, before);
        assert_eq!(in_trash(test).await, [(id, "Thrown away".to_owned())]);
        assert!(log.lines("Depaper cannot do this yet").is_empty(), "{:?}", log.lines(""));
        assert_eq!(log.lines("configure PAPERLESS_EMAIL_HOST").len(), 1);
        assert_eq!(log.lines("should send a mail").len(), 1);
        assert!(log.lines("should throw the file away").is_empty());
        working.stop().await;
    }
}

#[tokio::test]
async fn a_title_that_fails_changes_nothing_else() {
    let importer = Importer::new(TestDatabase::create(System::Sqlite).await).await;
    let test = &importer.test;
    let working = importer.start().await;
    let known = correspondent(test, "Known").await;
    let with_correspondent = |template: &str| {
        let mut input = title(template);
        input.references = vec![("assign_correspondent", vec![known])];
        input
    };
    let long = "ä".repeat(200);
    for (name, kind, templates, expected) in [
        (
            "a",
            ADDED,
            vec!["{{ correspondent }} {{ doc_id }}"],
            "Known 1".to_owned(),
        ),
        (
            "b",
            ADDED,
            vec!["{{ custom_fields.Missing.value }}"],
            "Given".into(),
        ),
        (
            "c",
            ADDED,
            vec!["{% if false %}x{% endif %}"],
            "Given".into(),
        ),
        (
            "d",
            ADDED,
            vec!["Good", "{{ custom_fields.Missing.value }}"],
            "Good".into(),
        ),
        ("e", ADDED, vec![long.as_str()], "ä".repeat(128)),
        (
            "f",
            STARTED,
            vec!["{{ correspondent }} {{ original_filename }}"],
            "Known f".into(),
        ),
        // Only the last one counts, and then the name of the file.
        ("g", STARTED, vec!["Good", "{{ created_year }}"], "g".into()),
        ("two", ADDED, vec!["One", "Two"], "Two".into()),
        ("three", STARTED, vec!["One", "Two"], "Two".into()),
        ("h", STARTED, vec!["{% if false %}x{% endif %}"], "h".into()),
        ("i", STARTED, vec![long.as_str()], "ä".repeat(127)),
        // A value is no template.
        (
            "{{ added }}",
            ADDED,
            vec!["{{ original_filename }}"],
            "{{ added }}".into(),
        ),
    ] {
        let actions = templates.into_iter().map(&with_correspondent).collect();
        let mut trigger = on(kind);
        trigger.filter_filename = Some(Some(format!("{name}.txt")));
        workflow(test, (name, 1), trigger, actions).await;
        let values = ImportValues {
            title: Some("Given".into()),
            ..Default::default()
        };
        let document = import(&importer, &working, &format!("{name}.txt"), values).await;
        let expected = expected.replace("Known 1", &format!("Known {}", document.id));
        assert_eq!(document.title, expected, "{name}");
        assert_eq!(document.correspondent_id, Some(known), "{name}");
    }
    working.stop().await;
}

/// The unit tests have the other filters.
#[tokio::test]
async fn a_workflow_looks_at_the_text_and_the_custom_fields() {
    let importer = Importer::new(TestDatabase::create(System::Sqlite).await).await;
    let test = &importer.test;
    let working = importer.start().await;
    let input = CustomFieldInput {
        name: Some("Total".into()),
        data_type: Some(DataType::Integer),
        ..Default::default()
    };
    let field = test.create::<CustomField>(input).await.object.id;
    let mut tags = Vec::new();
    for (name, pattern, algorithm, query) in [
        ("Word", "letter", MatchAlgorithm::AnyWord, None),
        ("Other word", "invoice", MatchAlgorithm::AnyWord, None),
        (
            "Expression",
            r"^the \w+",
            MatchAlgorithm::RegularExpression,
            None,
        ),
        ("Nothing to look for", "", MatchAlgorithm::AnyWord, None),
        (
            "Query",
            "",
            MatchAlgorithm::None,
            Some(format!(r#"[{field}, "gt", 5]"#)),
        ),
        (
            "Other query",
            "",
            MatchAlgorithm::None,
            Some(format!(r#"[{field}, "gt", 7]"#)),
        ),
        (
            "Both",
            "letter",
            MatchAlgorithm::AnyWord,
            Some(format!(r#"[{field}, "exists", true]"#)),
        ),
        (
            "One of two",
            "invoice",
            MatchAlgorithm::AnyWord,
            Some(format!(r#"[{field}, "exists", true]"#)),
        ),
    ] {
        let tag = test.tag(name, None).await;
        let mut trigger = on(ADDED);
        trigger.match_text = Some(pattern.into());
        trigger.match_algorithm = Some(algorithm as i32);
        trigger.filter_custom_field_query = Some(query);
        let actions = vec![action(ASSIGN, &[("assign_tags", &[tag])])];
        workflow(test, (name, 1), trigger, actions).await;
        tags.push(tag);
    }
    // An old installation can have an expression with a mistake. Then nobody knows whether the
    // workflow is for the document.
    let broken = test.tag("Broken", None).await;
    let mut trigger = on(ADDED);
    trigger.match_text = Some("letter".into());
    trigger.match_algorithm = Some(MatchAlgorithm::RegularExpression as i32);
    let actions = vec![action(ASSIGN, &[("assign_tags", &[broken])])];
    let id = workflow(test, ("Broken", 1), trigger, actions).await;
    test.sql(&format!(
        "UPDATE depaper_workflow_triggers SET match_text = '(letter' WHERE workflow_id = {id}"
    ))
    .await;
    let log = Log::start();
    let values = ImportValues {
        custom_fields: vec![(field, json!(6))],
        ..Default::default()
    };
    let document = import(&importer, &working, "a.txt", values).await;
    assert_eq!(document.tags, [tags[0], tags[2], tags[4], tags[6]]);
    let lines = log.lines("so it does not run");
    assert!(lines.len() == 1 && lines[0].contains("Broken"), "{lines:?}");
    // The list of tasks shows it, without the name: its reader may not see workflows.
    let record = importer.records().await.pop().unwrap().1;
    let missing = json!([{"kind": "workflows", "count": 1}]);
    assert_eq!(record.result["missing"], missing, "{record:?}");
    let mistakes = working.imports.workflows_with_mistakes().await.unwrap();
    assert!(
        mistakes.len() == 1 && mistakes[0].contains("Broken"),
        "{mistakes:?}"
    );

    // A new version of a document starts none of them.
    let before = runs(test).await.len();
    let target = ImportTarget::Version {
        document: document.id,
        label: None,
    };
    let task = working
        .upload(&Actor::system(), "b.txt", b"The second letter", target)
        .await;
    let record = importer.end_of(&task.unwrap()).await;
    assert_eq!(record.status, "success", "{record:?}");
    assert_eq!(runs(test).await.len(), before);
    working.stop().await;
}
