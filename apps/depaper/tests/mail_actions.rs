//! What happens to a mail after its import: the checks of #124.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;
mod mailroom;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::TestDatabase;
use depaper_core::{Actions, MailAccount, MailAccountInput, MailRule, MailRuleInput};
use mailroom::post_office::{Fault, Letter};
use mailroom::{World, letter, mail, with_action};

const NOTHING: Actions = Actions {
    done: 0,
    later: 0,
    problems: Vec::new(),
};

const ONE: Actions = Actions {
    done: 1,
    later: 0,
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
    let hour = 3_600_000_000_i64;
    for (hours, done) in [(23, 0), (2, 1)] {
        let passed = hours * hour;
        world
            .sql(&format!(
                "UPDATE depaper_mails_in_work SET due_since = due_since - {passed}"
            ))
            .await;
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

/// A server without `UIDPLUS` can only remove all marked mails.
#[tokio::test]
async fn the_record_says_that_a_mail_is_only_marked() {
    let world = world().await;
    world.server.office().capabilities = "IMAP4rev1".into();
    world.rule("All", with_action(1)).await;
    world.server.put("INBOX", &letter("One"));
    world.server.put("INBOX", &mail("Of somebody", &[]));
    world.fetch_all().await;
    {
        let mut office = world.server.office();
        let letters = &mut office.folders.get_mut("INBOX").unwrap().letters;
        letters
            .get_mut(&2)
            .unwrap()
            .flags
            .insert("\\Deleted".into());
    }
    assert_eq!(world.act().await, ONE);
    assert_eq!(world.inbox(), [1, 2]);
    let (status, error) = world.last().await;
    assert!(
        status == "SUCCESS" && error.contains("only marked"),
        "{error}"
    );
}

/// Exchange only estimates the size. There, a mail must go too, but only if it is there
/// as a whole.
#[tokio::test]
async fn a_mail_without_its_end_stays_on_the_server() {
    let whole = mail("Rent", &[("a.txt", "attachment", "The rent for March")]);
    for (length, is_whole) in [(whole.len(), true), (whole.len() - 12, false)] {
        for scope in [1, 2] {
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
            let done = "SET imports_left = '[]', due_since = 9000000000000000";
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
