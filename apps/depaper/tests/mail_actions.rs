//! What happens to a mail after its import: the checks of #124.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;
mod mailroom;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::TestDatabase;
use depaper_core::{
    Actions, MailAccount, MailAccountInput, MailRule, MailRuleInput, Workflow, WorkflowActionInput,
    WorkflowInput, WorkflowTriggerInput,
};
use mailroom::post_office::{Fault, Letter};
use mailroom::{World, create, letter, mail, with_action};

const NOTHING: Actions = Actions {
    done: 0,
    later: 0,
    waiting: 0,
    problems: Vec::new(),
};

const ONE: Actions = Actions {
    done: 1,
    later: 0,
    waiting: 0,
    problems: Vec::new(),
};

fn with_parameter(action: i32, parameter: &str) -> MailRuleInput {
    MailRuleInput {
        action_parameter: Some(Some(parameter.into())),
        ..with_action(action)
    }
}

impl World {
    async fn act(&self) -> Actions {
        self.room().act(self.account).await.unwrap()
    }

    /// Takes the mails, imports them, and does what their rules say.
    async fn handle(&self) -> Actions {
        self.fetch_all().await;
        self.act().await
    }

    /// The numbers of the mails in the inbox.
    fn inbox(&self) -> Vec<u32> {
        let letters = self.server.letters("INBOX").into_iter();
        letters.map(|(uid, _)| uid).collect()
    }

    /// The status and the text of the newest record.
    async fn last(&self) -> (String, String) {
        let last = self.records().await.pop().unwrap();
        (last.2, last.3.unwrap_or_default())
    }
}

on_every_system! {
    async fn an_edited_attachment_requires_the_input_and_the_document(raw: TestDatabase) {
        let world = World::with(raw, |importer| {
            importer.scripts(Some("printf ' revised' >> \"$DOCUMENT_WORKING_PATH\""), None);
        }).await;
        world.rule("All", with_action(1)).await;
        world.server.put("INBOX", &mail("Changed", &[("item.txt", "attachment", "Start")]));
        assert_eq!(world.handle().await, ONE);
        assert_eq!(world.inbox(), Vec::<u32>::new());
        assert_eq!(world.titles().await.len(), 1);
        assert_eq!(world.last().await, ("SUCCESS".into(), String::new()));

        world.server.put("INBOX", &mail("Missing input", &[("second.txt", "attachment", "Another")]));
        world.fetch_all().await;
        let mut files = world.importer.records().await;
        assert_eq!(files.len(), 2);
        for (task, _) in files.drain(..) {
            let path = world.importer.path("media/documents/depaper-scans").join(task);
            std::fs::write(path, "A different file").unwrap();
        }
        world.act().await;
        assert_eq!(world.inbox(), [2]);
        assert_eq!(world.last().await.0, "FAILED");
    }

    async fn a_skipped_attachment_counts_only_with_its_private_original(raw: TestDatabase) {
        let world = World::new(raw).await;
        let test = world.test();
        let (anna, _) = test.user("anna", &["view_document"]).await;
        let mut trigger = WorkflowTriggerInput::default();
        trigger.kind = Some(1);
        trigger.is_for_every_file = true;
        let mut skip = WorkflowActionInput::default();
        skip.kind = Some(6);
        test.create::<Workflow>(WorkflowInput {
            name: Some("Leave the attachment in the task".into()),
            triggers: Some(vec![trigger]),
            actions: Some(vec![skip]),
            ..WorkflowInput::default()
        }).await;
        world.rule_of(Some(anna), "Of Anna", with_action(1)).await;
        world.server.put("INBOX", &letter("First"));
        world.server.put("INBOX", &letter("Second"));
        world.fetch_all().await;
        assert!(world.titles().await.is_empty());
        let tasks = world.importer.records().await;
        assert_eq!(tasks.len(), 2);
        for (key, task) in tasks {
            assert_eq!(task.status, "success", "{task:?}");
            assert_eq!(task.owner, Some(anna));
            assert_eq!(task.result["workflow_skipped"], true);
            let path = world.importer.path("media/documents/depaper-scans").join(key);
            match std::fs::read_to_string(&path).unwrap().as_str() {
                "The letter First" => {}
                "The letter Second" => std::fs::write(path, "A different file").unwrap(),
                other => panic!("unexpected attachment {other:?}"),
            }
        }
        let actions = world.act().await;
        assert_eq!(actions.done, 2, "{actions:?}");
        assert_eq!(world.inbox(), [2]);
        assert_eq!(world.act().await, NOTHING);
    }

    async fn a_mail_goes_after_all_its_files_are_stored(raw: TestDatabase) {
        let world = World::new(raw).await;
        world.rule("All", with_action(1)).await;
        let files = [("a.txt", "attachment", "One letter"), ("b.txt", "attachment", "Another one")];
        world.server.put("INBOX", &mail("Two files", &files));
        world.server.put("INBOX", &mail("No file", &[]));
        world.fetch().await;
        // Nothing is stored yet.
        assert_eq!(world.act().await, NOTHING);
        assert_eq!(world.inbox(), [1, 2]);
        world.import().await;
        assert_eq!(world.act().await, ONE);
        assert_eq!(world.inbox(), [2]);
        assert_eq!(world.titles().await.len(), 2);
        assert_eq!(world.last().await, ("SUCCESS".into(), String::new()));
        assert_eq!(world.waiting().await, []);
        assert_eq!(world.act().await, NOTHING);
    }

    /// After the user has deleted the record, the mail comes again.
    async fn a_failed_import_keeps_the_mail(raw: TestDatabase) {
        let world = World::with(raw, |importer| importer.settings.deletes_duplicates = true).await;
        world.rule("All", with_action(1)).await;
        let files = [("a.txt", "attachment", "A good letter"), ("b.txt", "attachment", "A bad one")];
        world.server.put("INBOX", &mail("Two files", &files));
        world.fetch().await;
        let name_the_bad = "UPDATE depaper_tasks SET input = REPLACE(input, \
            '\"title\":\"Two files\"', '\"title\":\"bad\"') WHERE input LIKE '%b.txt%' \
            AND status = 'pending'";
        world.test().refuse("INSERT", "depaper_documents", "NEW.title = 'bad'").await;
        world.sql(name_the_bad).await;
        world.import().await;
        assert_eq!(world.act().await, NOTHING);
        let (status, error) = world.last().await;
        assert!(status == "FAILED" && error.contains("b.txt"), "{status} {error}");
        assert_eq!((world.inbox(), world.titles().await.len()), (vec![1], 1));

        assert_eq!(world.fetch().await.mails, 0);
        let test = world.test();
        let id = 1 + i64::from(world.records().await.is_empty());
        test.archive.forget_mails(&test.system, &[id, 4711]).await.unwrap();
        assert_eq!(world.records().await, []);
        assert_eq!(world.handle().await, ONE);
        // One file is new now, and the archive had the other one.
        assert_eq!((world.inbox(), world.titles().await.len()), (vec![], 2));
        assert_eq!(world.last().await.0, "SUCCESS");
    }

    /// Two servers can share a database, and each has a clock.
    async fn two_runs_write_one_record(raw: TestDatabase) {
        let world = World::new(raw).await;
        world.server.create("Done", 2);
        world.rule("All", with_parameter(2, "Done")).await;
        for subject in ["One", "Two", "Three"] {
            world.server.put("INBOX", &letter(subject));
        }
        world.fetch_all().await;
        tokio::join!(world.act(), world.act(), world.act());
        assert_eq!(world.act().await, NOTHING);
        assert_eq!(world.records().await.len(), 3);
        assert_eq!((world.inbox(), world.server.letters("Done").len()), (vec![], 3));
    }
}

async fn world() -> World {
    World::new(TestDatabase::create(depaper_database::System::Sqlite).await).await
}

#[tokio::test]
async fn each_action_does_what_its_name_says() {
    for (rule, flags) in [
        (with_action(3), vec!["\\Seen"]),
        (with_action(4), vec!["\\Flagged"]),
        (with_parameter(5, "archived"), vec!["archived"]),
        (with_parameter(5, "apple:red"), vec!["\\Flagged"]),
        (
            with_parameter(5, "apple:Green"),
            vec!["$MailFlagBit0", "$MailFlagBit1", "\\Flagged"],
        ),
        (
            with_parameter(5, "apple:violet"),
            vec!["$MailFlagBit0", "$MailFlagBit2", "\\Flagged"],
        ),
    ] {
        let world = world().await;
        world.rule("All", rule.clone()).await;
        world.server.put("INBOX", &letter("One"));
        assert_eq!(world.handle().await, ONE, "{rule:?}");
        let flags = flags.into_iter().map(ToOwned::to_owned).collect();
        assert_eq!(world.server.letters("INBOX"), [(1, flags)], "{rule:?}");
        assert_eq!(world.last().await, ("SUCCESS".into(), String::new()));
        assert_eq!(world.fetch().await.mails, 0);
    }
}

#[tokio::test]
async fn a_server_of_gmail_gets_a_label() {
    let world = world().await;
    world.server.office().capabilities = "IMAP4rev1 MOVE UIDPLUS X-GM-EXT-1".into();
    world.rule("All", with_parameter(5, "In the archive")).await;
    world.server.put("INBOX", &letter("One"));
    assert_eq!(world.handle().await, ONE);
    let labels = vec!["label In the archive".to_owned()];
    // Somebody has given this one the label by hand.
    let label = ["label In the archive".to_owned()].into();
    let content = letter("Two");
    let done = Letter {
        content,
        flags: label,
        day: (9999, 1, 1),
    };
    world.server.put_letter("INBOX", done);
    assert_eq!(world.server.letters("INBOX")[0], (1, labels));
    assert_eq!(world.fetch().await.mails, 0);
}

/// The names of these files are the only trace of what is missing.
#[tokio::test]
async fn only_the_deletion_needs_every_file() {
    for (action, is_deletion) in [(1, true), (4, false)] {
        let world = world().await;
        world.rule("All", with_action(action)).await;
        let files = [
            ("a.txt", "attachment", "A good letter"),
            ("b.xyz", "attachment", "\u{1}\0"),
        ];
        world.server.put("INBOX", &mail("Two files", &files));
        assert_eq!(world.handle().await, ONE);
        assert_eq!(world.inbox(), [1]);
        let (status, error) = world.last().await;
        assert!(
            error.contains("Depaper cannot import \"b.xyz\"."),
            "{error}"
        );
        match is_deletion {
            true => assert!(status == "FAILED" && error.contains("stays on the server")),
            false => assert_eq!(status, "SUCCESS"),
        }
        let is_marked = !world.server.letters("INBOX")[0].1.is_empty();
        assert_eq!(is_marked, !is_deletion);
    }
}

#[tokio::test]
async fn a_missing_action_leaves_the_documents() {
    for (rule, parameter, reason) in [
        (with_parameter(2, "Done"), "Done", "no such folder"),
        (with_parameter(5, "a"), "two words", "cannot be a keyword"),
        (
            with_parameter(5, "apple:green"),
            "apple:pink",
            "no color \"pink\"",
        ),
    ] {
        let world = world().await;
        world.server.create("Done", 2);
        world.rule("All", rule).await;
        world.server.put("INBOX", &letter("One"));
        world.fetch_all().await;
        world.server.office().folders.remove("Done");
        // Somebody changes the rule after the import. Only an old installation has the last
        // one.
        let change = format!("UPDATE depaper_mail_rules SET action_parameter = '{parameter}'");
        world.sql(&change).await;
        assert_eq!(world.act().await, ONE);
        let (status, error) = world.last().await;
        assert!(status == "FAILED" && error.contains(reason), "{error}");
        assert!(error.contains("are in the archive"), "{error}");
        assert_eq!((world.inbox(), world.titles().await.len()), (vec![1], 1));
        assert_eq!(world.fetch().await.mails, 0);
    }
}

/// In its own folder, the mail would get another number, and come again and again.
#[tokio::test]
async fn a_move_into_the_same_folder_does_nothing() {
    let world = world().await;
    world.rule("All", with_parameter(2, "INBOX")).await;
    world.server.put("INBOX", &letter("One"));
    assert_eq!(world.handle().await, ONE);
    assert_eq!(world.inbox(), [1]);
    assert_eq!(world.last().await, ("SUCCESS".into(), String::new()));
}

#[tokio::test]
async fn an_action_waits_a_day_for_the_server() {
    let world = world().await;
    world.rule("All", with_action(1)).await;
    for subject in ["One", "Two"] {
        world.server.put("INBOX", &letter(subject));
    }
    world.fetch_all().await;
    let is_away = Arc::new(AtomicBool::new(true));
    let away = Arc::clone(&is_away);
    world.server.play(move |line| {
        let is_away = away.load(Ordering::Relaxed) && line.starts_with("LOGIN");
        is_away.then_some(Fault::Close)
    });
    let before = world.server.office().connections;
    let actions = world.act().await;
    assert_eq!((actions.done, actions.later), (0, 2));
    assert_eq!(actions.problems.len(), 1);
    // The second mail does not try the same server again.
    assert_eq!(world.server.office().connections, before + 1);
    assert_eq!(world.records().await, []);
    is_away.store(false, Ordering::Relaxed);
    let actions = world.act().await;
    assert_eq!(actions, Actions { done: 2, ..NOTHING });
    assert!(world.inbox().is_empty());

    world.server.put("INBOX", &letter("Three"));
    world.fetch_all().await;
    is_away.store(true, Ordering::Relaxed);
    // Depaper was off for two days, and the day begins with the first attempt.
    let pass = async |hours: i64| {
        let passed = hours * 3_600_000_000;
        for column in ["due_since", "failing_since"] {
            let sql = format!("UPDATE depaper_mails_in_work SET {column} = {column} - {passed}");
            world.sql(&sql).await;
        }
    };
    for (hours, done) in [(48, 0), (23, 0), (2, 1)] {
        pass(hours).await;
        assert_eq!(world.act().await.done, done);
    }
    let (status, error) = world.last().await;
    assert!(
        status == "FAILED" && error.contains("are in the archive"),
        "{error}"
    );
    assert_eq!(world.inbox().len(), 1);
}

/// A connection can break at each command. Then the next run does the rest.
#[tokio::test]
async fn a_broken_connection_costs_nothing() {
    for command in 0..12 {
        let world = world().await;
        world.server.create("Done", 2);
        world.rule("All", with_parameter(2, "Done")).await;
        world.server.put("INBOX", &letter("One"));
        world.server.put("INBOX", &letter("Two"));
        world.fetch_all().await;
        let mut count = 0;
        world.server.play(move |_| {
            count += 1;
            (count == command + 1).then_some(Fault::Close)
        });
        world.act().await;
        world.server.play_nothing();
        world.act().await;
        let records = world.records().await;
        assert_eq!(records.len(), 2, "{command}");
        assert!(records.iter().all(|row| row.2 == "SUCCESS"), "{records:?}");
        assert_eq!(world.server.letters("Done").len(), 2, "{command}");
        assert!(world.inbox().is_empty());
    }
}

/// Another mail can have the number of the one that Depaper has read.
#[tokio::test]
async fn nothing_happens_to_another_mail() {
    let elsewhere = "not at its place";
    let world = world().await;
    let rule = world.rule("All", with_action(1)).await;
    let import = async |subject: &str| {
        world.server.put("INBOX", &letter(subject));
        world.fetch_all().await;
    };
    import("Gone").await;
    world.server.remove("INBOX", 1);
    assert_eq!(world.act().await, ONE);
    let (status, error) = world.last().await;
    assert!(status == "SUCCESS" && error.contains(elsewhere), "{error}");

    import("Another folder").await;
    world.server.create("INBOX", 7);
    world.server.put("INBOX", &letter("Not known"));
    world.server.put("INBOX", &letter("Not known either"));
    assert_eq!(world.act().await, ONE);
    assert!(world.last().await.1.contains(elsewhere));
    assert_eq!(world.inbox(), [1, 2]);
    world.handle().await;
    assert!(world.inbox().is_empty());

    import("Another content").await;
    world
        .server
        .office()
        .folders
        .get_mut("INBOX")
        .unwrap()
        .letters
        .get_mut(&3)
        .unwrap()
        .content = letter("Something else");
    assert_eq!(world.act().await, ONE);
    assert!(world.last().await.1.contains(elsewhere));
    assert_eq!(world.inbox(), [3]);

    // The number and the value of the folder are the same in the new mailbox.
    import("Another mailbox").await;
    world.server.create("INBOX", 7);
    for number in 1..=4 {
        world
            .server
            .put("INBOX", &letter(&format!("Of Bob {number}")));
    }
    {
        let mut office = world.server.office();
        office.login = office.login.replacen("ada", "bob", 1);
    }
    let input = MailAccountInput {
        username: Some("bob".into()),
        ..Default::default()
    };
    world.change::<MailAccount>(world.account, input).await;
    assert_eq!(world.act().await, ONE);
    assert!(world.last().await.1.contains(elsewhere));
    assert_eq!(world.inbox().len(), 4);

    let input = MailRuleInput {
        folder: Some("Nowhere".into()),
        ..Default::default()
    };
    world.fetch_all().await;
    world.change::<MailRule>(rule, input).await;
    world.server.office().folders.clear();
    let actions = world.act().await;
    assert_eq!(actions, Actions { done: 4, ..NOTHING });
    assert!(world.last().await.1.contains(elsewhere));
}

/// The rule of this moment counts.
#[tokio::test]
async fn a_changed_rule_has_another_action() {
    let world = world().await;
    let rule = world.rule("All", with_action(1)).await;
    world.server.put("INBOX", &letter("One"));
    world.fetch_all().await;
    world.change::<MailRule>(rule, with_action(4)).await;
    assert_eq!(world.act().await, ONE);
    assert_eq!(
        world.server.letters("INBOX"),
        [(1, vec!["\\Flagged".to_owned()])]
    );

    world.server.put("INBOX", &letter("Two"));
    world.change::<MailRule>(rule, with_action(1)).await;
    world.fetch_all().await;
    let input = MailRuleInput {
        is_enabled: Some(false),
        ..Default::default()
    };
    world.change::<MailRule>(rule, input).await;
    assert_eq!(world.act().await, ONE);
    let (status, error) = world.last().await;
    assert!(
        status == "SUCCESS" && error.contains("switched off"),
        "{error}"
    );
    assert_eq!(world.inbox(), [1, 2]);
}

/// A server without `UIDPLUS` can only remove all marked mails, and another program can
/// mark one at any moment.
#[tokio::test]
async fn the_record_says_that_a_mail_is_only_marked() {
    let world = world().await;
    world.server.office().capabilities = "IMAP4rev1".into();
    world.rule("All", with_action(1)).await;
    world.server.put("INBOX", &letter("One"));
    assert_eq!(world.handle().await, ONE);
    let deleted = vec!["\\Deleted".to_owned()];
    assert_eq!(world.server.letters("INBOX"), [(1, deleted)]);
    let (status, error) = world.last().await;
    assert!(
        status == "SUCCESS" && error.contains("only marked"),
        "{error}"
    );
    assert_eq!(world.fetch().await.mails, 0);
    // For another rule, this note is no problem of the mail.
    world.rule("Also", with_action(1)).await;
    assert_eq!(world.handle().await, ONE);
    let (status, error) = world.last().await;
    assert!(
        status == "SUCCESS" && error.contains("only marked"),
        "{error}"
    );
}

/// At Gmail, a folder is a label, and one mail can have several. What happens to it in one
/// can happen in all.
#[tokio::test]
async fn a_mail_in_two_folders_needs_both() {
    // The actions run in the order of the folders. So the other mail has a record in the
    // first case, and none in the second.
    for label in ["Archive", "Label"] {
        let world = world().await;
        world.server.create(label, 1);
        let of = |folder: &str, action: i32| MailRuleInput {
            folder: Some(folder.into()),
            ..with_action(action)
        };
        world.rule("First", of("INBOX", 1)).await;
        world.rule("Second", of(label, 4)).await;
        // Then the mail has another number there.
        world.server.put(label, &letter("Other"));
        for folder in ["INBOX", label] {
            world.server.put(folder, &letter("One"));
        }
        world.fetch_all().await;
        let lost = format!(
            "UPDATE depaper_mails_in_work SET lost_files = '[\"b.txt\"]' WHERE folder = '{label}'"
        );
        world.sql(&lost).await;
        assert_eq!(world.act().await.done, 3);
        assert_eq!(world.inbox(), [1], "{label}");
    }
}

/// Somebody has moved the mail away and back, so it has another number.
#[tokio::test]
async fn a_mail_that_comes_back_still_has_its_problem() {
    let world = world().await;
    let second = world.rule("Second", with_action(4)).await;
    world.server.put("INBOX", &letter("Scan"));
    world.fetch_all().await;
    let lost = "UPDATE depaper_mails_in_work SET lost_files = '[\"b.txt\"]'";
    world.sql(lost).await;
    assert_eq!(world.act().await, ONE);
    let off = MailRuleInput {
        is_enabled: Some(false),
        ..MailRuleInput::default()
    };
    world.change::<MailRule>(second, off).await;
    world.rule("First", with_action(1)).await;
    let inbox = "INBOX";
    world
        .server
        .office()
        .folders
        .get_mut(inbox)
        .unwrap()
        .letters
        .clear();
    world.server.put("INBOX", &letter("Scan"));
    world.server.put("INBOX", &letter("Other"));
    assert_eq!(world.handle().await.done, 2);
    assert_eq!(world.inbox(), [2]);
}

/// The last rule that wants a file of the mail decides when it can go.
#[tokio::test]
async fn a_mail_stays_until_the_other_rules_have_their_files() {
    for fails in [false, true] {
        let world = world().await;
        let of = |names: &str, action: i32| MailRuleInput {
            filter_attachment_filename_include: Some(Some(names.into())),
            ..with_action(action)
        };
        world.rule("First", of("a*", 1)).await;
        let files = [
            ("a.txt", "attachment", "One letter"),
            ("b.txt", "attachment", "Another one"),
        ];
        world.server.put("INBOX", &mail("Two files", &files));
        world.fetch_all().await;
        // Another account can have the same mailbox.
        let input = world.input();
        let second = MailAccountInput {
            name: Some("Second".into()),
            imap_server: input.imap_server.as_ref().map(|name| name.to_uppercase()),
            ..input
        };
        let second = create::<MailAccount>(world.test(), second, None).await;
        let input = MailRuleInput {
            name: Some("Second".into()),
            account_id: Some(second),
            folder: Some("inbox".into()),
            maximum_age_days: Some(0),
            ..of("b*", 4)
        };
        create::<MailRule>(world.test(), input, None).await;
        world.server.create("inbox", 1);
        let letters = world.server.office().folders["INBOX"].clone();
        world
            .server
            .office()
            .folders
            .insert("inbox".into(), letters);
        let fetch = world.room().fetch(second).await.unwrap();
        assert_eq!(fetch.mails, 1, "{fetch:?}");
        let waits = Actions {
            waiting: 1,
            ..NOTHING
        };
        assert_eq!(world.act().await, waits);
        assert_eq!(world.inbox(), [1]);

        if fails {
            world
                .test()
                .refuse("INSERT", "depaper_documents", "NEW.title = 'bad'")
                .await;
            let name = "UPDATE depaper_tasks SET input = REPLACE(input, \
                        '\"title\":\"Two files\"', '\"title\":\"bad\"') WHERE status = 'pending'";
            world.sql(name).await;
        }
        world.import().await;
        assert_eq!(world.act().await, ONE);
        assert_eq!(world.inbox().is_empty(), !fails);
        let (status, error) = world.last().await;
        match fails {
            true => assert!(
                status == "FAILED" && error.contains("another rule"),
                "{error}"
            ),
            false => assert_eq!(status, "SUCCESS"),
        }
    }
}

/// Between the import and the action, much can change.
#[tokio::test]
async fn a_mail_stays_if_something_of_it_is_missing_now() {
    let only = |names: &str, action: i32| MailRuleInput {
        filter_attachment_filename_include: Some(Some(names.into())),
        ..with_action(action)
    };
    for (change, reason) in [
        (None, ""),
        // The user wants to delete the mail now, and all files are here.
        (Some("rule: same files"), ""),
        (Some("rule: more files"), "wants other files"),
        (
            Some("UPDATE depaper_documents SET deleted_at = 1"),
            "in the trash",
        ),
        (Some("DELETE FROM depaper_documents"), "in the trash"),
    ] {
        let world = world().await;
        let action = if change.is_some_and(|change| change.starts_with("rule")) {
            3
        } else {
            1
        };
        let rule = world.rule("All", only("a*", action)).await;
        let files = [
            ("a.txt", "attachment", "One letter"),
            ("b.txt", "attachment", "Another one"),
        ];
        world.server.put("INBOX", &mail("Two files", &files));
        world.fetch_all().await;
        match change {
            None => {}
            Some("rule: same files") => world.change::<MailRule>(rule, with_action(1)).await,
            Some("rule: more files") => world.change::<MailRule>(rule, only("*", 1)).await,
            Some(sql) => world.sql(sql).await,
        }
        assert_eq!(world.act().await, ONE);
        assert_eq!(world.inbox().is_empty(), reason.is_empty(), "{change:?}");
        let (status, error) = world.last().await;
        match reason.is_empty() {
            true => assert_eq!((&*status, &*error), ("SUCCESS", "")),
            false => assert!(status == "FAILED" && error.contains(reason), "{error}"),
        }
    }
}

/// Exchange only estimates the size. There, a mail must go too, but only if it is there
/// as a whole.
#[tokio::test]
async fn a_mail_without_its_end_stays_on_the_server() {
    let whole = mail("Rent", &[("a.txt", "attachment", "The rent for March")]);
    // A mail without parts has no line at its end.
    let file = b"From: a@example.org\r\nSubject: Rent\r\nMessage-ID: <1@example.org>\r\n\
        Content-Type: text/plain\r\nContent-Disposition: attachment; filename=a.txt\r\n\r\n\
        The rent for March\r\n"
        .to_vec();
    let text = b"From: a@example.org\r\nSubject: Rent\r\nMessage-ID: <1@example.org>\r\n\r\n\
        The rent for March\r\n"
        .to_vec();
    for (whole, cut, is_whole, scopes) in [
        (whole.clone(), 0, true, &[1, 2][..]),
        (whole, 12, false, &[1, 2]),
        (file, 0, false, &[1, 2]),
        (text, 0, false, &[2]),
    ] {
        let length = whole.len() - cut;
        for scope in scopes.iter().copied() {
            let world = world().await;
            let rule = MailRuleInput {
                consumption_scope: Some(scope),
                ..with_action(1)
            };
            world.rule("All", rule).await;
            world.server.office().surplus = 300;
            world.server.put("INBOX", &whole[..length]);
            world.fetch().await;
            // Nobody can draw the pages of a mail here, so the import does not run.
            let done = "SET imports_left = '[]', stored_files = '[]', due_since = 9000000000000000";
            world
                .sql(&format!("UPDATE depaper_mails_in_work {done}"))
                .await;
            assert_eq!(world.act().await, ONE);
            assert_eq!(world.inbox().is_empty(), is_whole);
            let (status, error) = world.last().await;
            match is_whole {
                true => assert_eq!((&*status, &*error), ("SUCCESS", "")),
                false => assert!(status == "FAILED" && error.contains("the end of the mail")),
            }
        }
    }
}

/// Another program can have locked the folder for a moment.
#[tokio::test]
async fn a_busy_server_gets_the_action_later() {
    let world = world().await;
    world.server.create("Done", 2);
    world.rule("All", with_parameter(2, "Done")).await;
    world.server.put("INBOX", &letter("One"));
    world.fetch_all().await;
    world
        .server
        .play(|line| line.starts_with("UID MOVE").then_some(Fault::Busy));
    let actions = world.act().await;
    assert_eq!((actions.done, actions.later), (0, 1));
    assert_eq!(world.records().await, []);
    world.server.play_nothing();
    assert_eq!(world.act().await, ONE);
    assert_eq!(world.last().await, ("SUCCESS".into(), String::new()));
    assert!(world.inbox().is_empty());
}

/// With `PAPERLESS_CONSUMER_DELETE_DUPLICATES`, a file does not become a second document.
/// That somebody else has it is of no use for the owner of the mail, and no message says
/// it.
#[tokio::test]
async fn a_hidden_document_is_no_reason_to_delete_a_mail() {
    for (has_owner, is_in_trash, is_deleted) in [
        (true, false, false),
        (true, true, false),
        // Without an owner, every document counts.
        (false, false, true),
        (false, true, false),
    ] {
        let database = TestDatabase::create(depaper_database::System::Sqlite).await;
        let world = World::with(database, |importer| {
            importer.settings.deletes_duplicates = true;
        });
        let world = world.await;
        let (anna, _) = world.test().user("anna", &[]).await;
        let (bert, _) = world.test().user("bert", &[]).await;
        world.server.create("Of Bert", 1);
        let folder = MailRuleInput {
            folder: Some("Of Bert".into()),
            ..with_action(3)
        };
        world.rule_of(Some(bert), "Of Bert", folder).await;
        world.server.put("Of Bert", &letter("Rent"));
        world.handle().await;
        if is_in_trash {
            world
                .sql("UPDATE depaper_documents SET deleted_at = 1")
                .await;
        }
        let before = world.importer.files("media").len();
        let owner = has_owner.then_some(anna);
        world.rule_of(owner, "Own", with_action(1)).await;
        world.server.put("INBOX", &letter("Rent"));
        world.handle().await;
        assert_eq!(world.importer.files("media").len(), before);
        assert_eq!(world.inbox().is_empty(), is_deleted);
        let (status, error) = world.last().await;
        match is_deleted {
            true => assert_eq!((&*status, &*error), ("SUCCESS", "")),
            false => {
                assert!(status == "FAILED" && error.contains("already"), "{error}");
                assert!(!error.contains("trash"), "{error}");
            }
        }
    }
}

/// A workflow gives each new document to Bert, and Anna has the rule. That is no reason to
/// keep the mail. But what a person does with the document later is one.
#[tokio::test]
async fn a_workflow_can_give_the_document_to_somebody_else() {
    for (after_import, is_deleted) in [
        ("", true),
        ("owner_id = {carl}", false),
        ("deleted_at = 1", false),
        // Anna sees it now.
        ("owner_id = NULL", true),
    ] {
        for (kind, has_owner) in [(1, true), (2, true), (2, false)] {
            let world = world().await;
            let test = world.test();
            let [(anna, _), (bert, _), (carl, _)] = [
                test.user("anna", &["view_document"]).await,
                test.user("bert", &["view_document"]).await,
                test.user("carl", &["view_document"]).await,
            ];
            let mut trigger = WorkflowTriggerInput::default();
            trigger.kind = Some(kind);
            trigger.is_for_every_file = true;
            let mut action = WorkflowActionInput::default();
            action.kind = Some(1);
            action.references = vec![("assign_owner", vec![bert])];
            let workflow = WorkflowInput {
                name: Some("To Bert".into()),
                triggers: Some(vec![trigger]),
                actions: Some(vec![action]),
                ..WorkflowInput::default()
            };
            test.create::<Workflow>(workflow).await;
            let rule = MailRuleInput {
                assign_owner_from_rule: Some(has_owner),
                ..with_action(1)
            };
            world.rule_of(Some(anna), "Of Anna", rule).await;
            world.server.put("INBOX", &letter("Rent"));
            world.fetch_all().await;
            assert_eq!(test.owners("depaper_documents").await, [Some(bert)]);
            if !after_import.is_empty() {
                let change = after_import.replace("{carl}", &carl.to_string());
                world
                    .sql(&format!("UPDATE depaper_documents SET {change}"))
                    .await;
            }
            assert_eq!(world.act().await, ONE);
            assert_eq!(
                world.inbox().is_empty(),
                is_deleted,
                "{kind} {after_import}"
            );
            let status = if is_deleted { "SUCCESS" } else { "FAILED" };
            assert_eq!(world.last().await.0, status, "{kind} {after_import}");
        }
    }
}
