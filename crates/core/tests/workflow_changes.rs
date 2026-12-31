//! Changes of workflows that depend on the database: everything in one step, and the
//! secrets. What a client can send is tested in `crates/http/tests/workflow_changes.rs`.

mod common;

use common::{Test, TestDatabase, random_password};
use depaper_core::{
    Editable, Error, InputSecret, Object, Secret, SharingInput, Workflow, WorkflowAction,
    WorkflowActionInput, WorkflowEmailInput, WorkflowInput, WorkflowTrigger, WorkflowTriggerInput,
    WorkflowWebhookInput,
};
use depaper_database::sea_query::{Alias, Query};
use serde_json::{Value, json};

const URL: &str = "https://a.example.org/";

async fn with_key(database: TestDatabase) -> Test {
    let mut test = Test::new(database).await;
    test.archive = test.archive.with_secret_key(&random_password());
    test
}

async fn create<T: Editable>(test: &Test, input: T::Input) -> T {
    let sharing = SharingInput::default();
    let created = test.archive.create::<T>(&test.system, input, sharing).await;
    created.unwrap().shown().unwrap().object
}

async fn change<T: Editable>(test: &Test, id: i64, input: T::Input) -> Result<T, Error> {
    let opened = test.archive.open::<T>(&test.system, id).await?;
    let sharing = SharingInput::default();
    let saved = opened.save(input, sharing, Default::default()).await?;
    Ok(saved.shown().unwrap().object)
}

async fn read(test: &Test, id: i64) -> Workflow {
    let opened = test
        .archive
        .open::<Workflow>(&test.system, id)
        .await
        .unwrap();
    opened.current().object.clone()
}

fn trigger(kind: i32) -> WorkflowTriggerInput {
    let mut input = WorkflowTriggerInput::default();
    input.kind = Some(kind);
    input.is_for_every_file = true;
    input
}

fn action(kind: i32) -> WorkflowActionInput {
    let mut input = WorkflowActionInput::default();
    input.kind = Some(kind);
    input
}

fn with_secrets(password: &str, header: &str) -> [WorkflowActionInput; 2] {
    let mut passwords = action(5);
    passwords.passwords = Some(InputSecret::new(json!([password])));
    let mut request = action(4);
    request.webhook = Some(WorkflowWebhookInput {
        url: URL.into(),
        headers: InputSecret::new(json!({ "X-Key": header })),
        ..WorkflowWebhookInput::default()
    });
    [passwords, request]
}

/// The columns with secrets as they are in the database.
async fn stored(test: &Test) -> Vec<Option<String>> {
    let mut connection = test.database.connection().await.unwrap();
    let mut all = Vec::new();
    for (table, column) in [
        ("depaper_workflow_actions", "passwords"),
        ("depaper_workflow_webhooks", "headers"),
    ] {
        let rows = Query::select()
            .column(Alias::new(column))
            .from(Alias::new(table))
            .take();
        let rows: Vec<(Option<String>,)> = connection.fetch_all(&rows).await.unwrap();
        all.extend(rows.into_iter().filter_map(|(text,)| text.map(Some)));
    }
    all
}

fn secrets(test: &Test, workflow: &Workflow) -> (Value, Value) {
    let shown = |place: usize| {
        let action = &workflow.actions[place];
        test.archive.action_secrets(&test.system, action)
    };
    (shown(0).passwords, shown(1).headers)
}

on_every_system! {
    async fn a_workflow_edit_invalidates_local_suggestion_approval(database: TestDatabase) {
        let test = with_key(database).await;
        let mut suggest = action(8);
        suggest.ai_suggestion_fields = Some(json!(["title", "tags"]));
        let rule: Workflow = create(&test, WorkflowInput {
            name: Some("Tax letters".into()),
            triggers: Some(vec![trigger(2)]),
            actions: Some(vec![suggest]),
            ..WorkflowInput::default()
        }).await;
        let revision = async || {
            let query = Query::select()
                .column(Alias::new("ai_revision"))
                .from(Alias::new("depaper_workflows"))
                .take();
            let mut connection = test.database.connection().await.unwrap();
            let (value,): (Option<String>,) = connection.fetch_one(&query).await.unwrap();
            value.unwrap()
        };
        let mut seen = std::collections::BTreeSet::new();
        assert!(seen.insert(revision().await));
        let mut edit = WorkflowTriggerInput::default();
        edit.filter_filename = Some(Some("*.pdf".into()));
        change::<WorkflowTrigger>(&test, rule.triggers[0].id, edit).await.unwrap();
        assert!(seen.insert(revision().await));
        let mut edit = WorkflowActionInput::default();
        edit.ai_create_missing = Some(true);
        change::<WorkflowAction>(&test, rule.actions[0].id, edit).await.unwrap();
        assert!(seen.insert(revision().await));
        for enabled in [false, true] {
            change::<Workflow>(&test, rule.id, WorkflowInput {
                is_enabled: Some(enabled),
                ..WorkflowInput::default()
            }).await.unwrap();
            assert!(seen.insert(revision().await));
        }
    }

    async fn disabling_a_workflow_cancels_its_waiting_deliveries(database: TestDatabase) {
        let test = with_key(database).await;
        let mut ids = Vec::new();
        for name in ["First", "Second"] {
            let workflow: Workflow = create(&test, WorkflowInput {
                name: Some(name.into()),
                triggers: Some(vec![trigger(2)]),
                actions: Some(vec![action(6)]),
                ..WorkflowInput::default()
            }).await;
            ids.push(workflow.id);
            test.sql(&format!(
                "INSERT INTO depaper_workflow_deliveries \
                (id, workflow_id, payload, recipients, created_at, try_at, attempts) \
                VALUES ('{name}', {}, 'sealed', 1, 1, 1, 0)", workflow.id
            )).await;
        }
        for enabled in [false, true] {
            change::<Workflow>(&test, ids[0], WorkflowInput {
                is_enabled: Some(enabled),
                ..WorkflowInput::default()
            }).await.unwrap();
        }
        let rows = Query::select()
            .column(Alias::new("id"))
            .from(Alias::new("depaper_workflow_deliveries"))
            .take();
        let mut connection = test.database.connection().await.unwrap();
        let waiting: Vec<(String,)> = connection.fetch_all(&rows).await.unwrap();
        assert_eq!(waiting, [("Second".into(),)]);
    }

    async fn only_a_local_review_can_start_a_restored_webhook(database: TestDatabase) {
        let test = with_key(database).await;
        let [_, mut request] = with_secrets("unused", "example");
        let hook = request.webhook.as_mut().unwrap();
        hook.include_document = true;
        hook.use_params = true;
        hook.as_json = true;
        hook.params = json!({"title": "{{ doc_title }}"});
        let created: Workflow = create(&test, WorkflowInput {
            name: Some("Receipt".into()), triggers: Some(vec![trigger(2)]),
            actions: Some(vec![request.clone()]), ..WorkflowInput::default()
        }).await;
        assert!(!created.webhook_needs_review());
        // This is the state after an upgrade or a restore. Even an approved
        // mail on the same workflow must not enable an old webhook.
        test.sql("UPDATE depaper_workflows SET webhook_revision = NULL, mail_revision = 'local-mail'").await;
        request.id = Some(created.actions[0].id);
        let renamed = change::<Workflow>(&test, created.id, WorkflowInput {
            name: Some("Imported".into()), actions: Some(vec![request.clone()]),
            ..WorkflowInput::default()
        }).await.unwrap();
        assert!(renamed.webhook_needs_review());
        let approved = change::<Workflow>(&test, created.id, WorkflowInput {
            approve_webhooks: true, actions: Some(vec![request]),
            ..WorkflowInput::default()
        }).await.unwrap();
        assert!(!approved.webhook_needs_review());
        assert!(!read(&test, created.id).await.webhook_needs_review());
    }

    async fn a_restored_mail_action_needs_explicit_local_approval(database: TestDatabase) {
        let test = with_key(database).await;
        let mut mail = action(3);
        mail.email = Some(WorkflowEmailInput {
            subject: "New".into(), body: "Text".into(),
            recipients: "ada@example.test".into(), include_document: true,
        });
        let mut note = mail.clone();
        note.email.as_mut().unwrap().include_document = false;
        let created: Workflow = create(&test, WorkflowInput {
            name: Some("Receipt".into()), triggers: Some(vec![trigger(2)]),
            actions: Some(vec![note.clone(), mail.clone()]), ..WorkflowInput::default()
        }).await;
        assert_eq!(test.archive.mail_workflows().await.unwrap(), (1, 0));
        test.sql("UPDATE depaper_workflows SET mail_revision = NULL").await;
        assert_eq!(test.archive.mail_workflows().await.unwrap(), (1, 1));
        let mut keep = action(3);
        note.id = Some(created.actions[0].id);
        keep.id = Some(created.actions[1].id);
        // Confirming a text notice cannot approve an attachment to the same address.
        let renamed = change::<Workflow>(&test, created.id, WorkflowInput {
            name: Some("Imported".into()), actions: Some(vec![note.clone(), keep]),
            ..WorkflowInput::default()
        }).await.unwrap();
        assert!(renamed.mail_needs_review());
        mail.id = Some(created.actions[1].id);
        let approved = change::<Workflow>(&test, created.id, WorkflowInput {
            actions: Some(vec![note, mail]), ..WorkflowInput::default()
        }).await.unwrap();
        assert!(!approved.mail_needs_review());
        assert_eq!(test.archive.mail_workflows().await.unwrap(), (1, 0));
    }

    async fn changing_action_type_cannot_resurrect_a_dormant_workflow_mail(database: TestDatabase) {
        let test = with_key(database).await;
        let mut mail = action(3);
        mail.email = Some(WorkflowEmailInput {
            subject: "New".into(), body: "Text".into(),
            recipients: "ada@example.test".into(), include_document: true,
        });
        let created: Workflow = create(&test, WorkflowInput {
            name: Some("Receipt".into()), triggers: Some(vec![trigger(2)]),
            actions: Some(vec![mail.clone(), mail]), ..WorkflowInput::default()
        }).await;
        let id = created.actions[0].id;
        change::<WorkflowAction>(&test, id, action(1)).await.unwrap();
        assert!(matches!(change::<WorkflowAction>(&test, id, action(3)).await, Err(Error::Invalid(_))));
    }

    async fn a_workflow_comes_and_goes_as_a_whole(database: TestDatabase) {
        let test = with_key(database).await;
        let mut first = trigger(2);
        first.filter_filename = Some(Some("ä*.pdf".into()));
        first.match_text = Some("Rent \u{1f600}".into());
        let mut mail = action(3);
        mail.email = Some(WorkflowEmailInput {
            subject: "New".into(),
            body: "Text".into(),
            recipients: "ada@example.org".into(),
            include_document: true,
        });
        let created: Workflow = create(&test, WorkflowInput {
            name: Some("All".into()),
            triggers: Some(vec![first, trigger(3)]),
            actions: Some(vec![mail, action(6)]),
            ..WorkflowInput::default()
        }).await;
        assert_eq!(read(&test, created.id).await, created);
        assert_eq!(created.triggers[0].filter_filename.as_deref(), Some("ä*.pdf"));
        assert!(created.actions[0].email.as_ref().unwrap().include_document);

        // Nothing of a change stays if one part is wrong.
        let mut wrong = action(1);
        wrong.references = vec![("assign_tags", vec![4711])];
        let answer = change::<Workflow>(&test, created.id, WorkflowInput {
            name: Some("Other".into()),
            triggers: Some(Vec::new()),
            actions: Some(vec![action(6), wrong]),
            ..WorkflowInput::default()
        }).await;
        assert!(matches!(answer, Err(Error::Invalid(_))), "{answer:?}");
        assert_eq!(read(&test, created.id).await, created);

        test.archive.delete::<Workflow>(&test.system, created.id).await.unwrap();
        let mut connection = test.database.connection().await.unwrap();
        for table in [
            "depaper_workflow_triggers",
            "depaper_workflow_actions",
            "depaper_workflow_emails",
        ] {
            let rows = Query::select()
                .column(Alias::new("id"))
                .from(Alias::new(table))
                .take();
            let rows: Vec<(i64,)> = connection.fetch_all(&rows).await.unwrap();
            assert_eq!(rows, [], "{table}");
        }
    }

    async fn stored_secrets_survive_another_key(database: TestDatabase) {
        let mut test = with_key(database).await;
        let own = test.archive.clone();
        let [password, header] = [(); 2].map(|()| random_password());
        let created: Workflow = create(&test, WorkflowInput {
            name: Some("Secrets".into()),
            triggers: Some(Vec::new()),
            actions: Some(with_secrets(&password, &header).into()),
            ..WorkflowInput::default()
        }).await;
        let values = (json!([password]), json!({ "X-Key": header }));
        assert_eq!(secrets(&test, &created), values);
        let before = stored(&test).await;
        assert_eq!(before.len(), 2);
        for text in before.iter().flatten() {
            assert!(text.contains("sealed:1:"), "{text}");
            assert!(!text.contains(&password) && !text.contains(&header));
        }

        // With another key, everybody gets asterisks, and can send them back.
        test.archive = test.archive.clone().with_secret_key(&random_password());
        let masks = (json!([Secret::MASK]), json!({ "X-Key": Secret::MASK }));
        assert_eq!(secrets(&test, &read(&test, created.id).await), masks);
        let mut inputs = with_secrets(Secret::MASK, Secret::MASK);
        for (input, action) in inputs.iter_mut().zip(&created.actions) {
            input.id = Some(action.id);
        }
        let saved = change::<Workflow>(&test, created.id, WorkflowInput {
            name: Some("Renamed".into()),
            actions: Some(inputs.into()),
            ..WorkflowInput::default()
        }).await;
        assert_eq!(saved.unwrap().name, "Renamed");
        assert_eq!(stored(&test).await, before);
        test.archive = own;
        assert_eq!(secrets(&test, &read(&test, created.id).await), values);
    }

    /// One request sends back what it has read. Before it is saved, another one changes the
    /// address of the webhook and with it the headers.
    async fn a_late_request_loses_no_header(database: TestDatabase) {
        let test = with_key(database).await;
        let [password, header, other] = [(); 3].map(|()| random_password());
        for is_masked in [false, true] {
            let created: Workflow = create(&test, WorkflowInput {
                name: Some(format!("Masked {is_masked}")),
                triggers: Some(Vec::new()),
                actions: Some(with_secrets(&password, &header).into()),
                ..WorkflowInput::default()
            }).await;
            let webhook = |url: &str, header: &str| {
                let [_, mut input] = with_secrets(&password, header);
                input.id = Some(created.actions[1].id);
                input.webhook.as_mut().unwrap().url = url.into();
                WorkflowInput { actions: Some(vec![input]), ..WorkflowInput::default() }
            };
            let late = test.archive.open::<Workflow>(&test.system, created.id).await.unwrap();
            let elsewhere = webhook("https://b.example.org/", &other);
            change::<Workflow>(&test, created.id, elsewhere).await.unwrap();
            let sent = if is_masked { Secret::MASK } else { &header };
            let saved = late.save(webhook(URL, sent), SharingInput::default(), Default::default());
            let saved = saved.await;
            let now = read(&test, created.id).await;
            let action = &now.actions[0];
            let headers = test.archive.action_secrets(&test.system, action).headers;
            let url = &action.webhook.as_ref().unwrap().url;
            if is_masked {
                assert!(matches!(saved, Err(Error::Invalid(_))), "{saved:?}");
                assert_eq!((url.as_str(), headers), ("https://b.example.org/", json!({ "X-Key": other })));
            } else {
                saved.unwrap();
                assert_eq!((url.as_str(), headers), (URL, json!({ "X-Key": header })));
            }
        }
    }

    /// Remote OCR needs a trigger for the beginning of an import. One request takes this
    /// trigger away through its own path, and another one adds the action.
    async fn two_changes_cannot_break_a_rule_together(database: TestDatabase) {
        let test = with_key(database).await;
        for round in 0..8 {
            let created: Workflow = create(&test, WorkflowInput {
                name: Some(format!("Round {round}")),
                triggers: Some(vec![trigger(1)]),
                actions: Some(vec![action(6)]),
                ..WorkflowInput::default()
            }).await;
            let part = created.triggers[0].id();
            let add = WorkflowInput {
                actions: Some(vec![action(7)]),
                ..WorkflowInput::default()
            };
            let (other_trigger, new_action) = tokio::join!(
                change::<WorkflowTrigger>(&test, part, trigger(2)),
                change::<Workflow>(&test, created.id, add),
            );
            let problems = [other_trigger.is_err(), new_action.is_err()];
            assert_eq!(problems.iter().filter(|is_wrong| **is_wrong).count(), 1, "{problems:?}");
            let now = read(&test, created.id).await;
            let needs_import = now.actions.iter().any(|action| action.kind == 7);
            assert!(!needs_import || now.triggers.iter().any(|trigger| trigger.kind == 1));
        }
    }

    async fn an_action_that_was_alone_keeps_its_secrets(database: TestDatabase) {
        let test = with_key(database).await;
        let [password, header] = [(); 2].map(|()| random_password());
        let mut alone = Vec::new();
        for input in with_secrets(&password, &header) {
            let created: WorkflowAction = create(&test, input).await;
            assert_eq!(created.workflow_id, None);
            let mut input = WorkflowActionInput::default();
            input.id = Some(created.id);
            alone.push(input);
        }
        let empty: Workflow = create(&test, WorkflowInput {
            name: Some("Empty".into()),
            triggers: Some(Vec::new()),
            actions: Some(Vec::new()),
            ..WorkflowInput::default()
        }).await;
        let filled = change::<Workflow>(&test, empty.id, WorkflowInput {
            actions: Some(alone),
            ..WorkflowInput::default()
        }).await.unwrap();
        let values = (json!([password]), json!({ "X-Key": header }));
        assert_eq!(secrets(&test, &filled), values);
        assert!(stored(&test).await.iter().flatten().all(|text| !text.contains("clear:")));
    }
}
