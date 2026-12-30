//! Mails that become documents, with a mail server of the test: the checks of #122
//! and #123. `mail_actions.rs` has what happens to a mail afterward.

#[path = "../../../crates/core/tests/common/mod.rs"]
mod common;
mod importer;
mod mailroom;

use std::collections::BTreeSet;
use std::time::Duration;

use common::TestDatabase;
use depaper_core::{
    Correspondent, DocumentType, Fetch, LabelInput, MailAccount, MailAccountInput, MailRule,
    MailRuleInput, MatchAlgorithm, Tag, TagInput,
};
use depaper_database::sea_query::{Alias, Order, Query};
use mailroom::post_office::{Fault, Letter};
use mailroom::{World, create, letter, mail, mail_from, with_action};

const NOTHING: Fetch = Fetch {
    mails: 0,
    files: 0,
    others: 0,
    recognized: 0,
    problems: Vec::new(),
    errors: Vec::new(),
    is_open: false,
    has_room: false,
};

on_every_system! {
    async fn each_mail_comes_once(raw: TestDatabase) {
        let world = World::new(raw).await;
        world.rule("All", with_action(3)).await;
        for subject in ["One", "Two", "Three"] {
            world.server.put("INBOX", &letter(subject));
        }
        assert_eq!(world.fetch().await, Fetch { mails: 3, files: 3, ..NOTHING });
        // The imports wait, and nobody takes the mails again.
        assert_eq!(world.fetch().await, NOTHING);
        assert_eq!(world.waiting().await.len(), 3);
        world.import().await;
        assert_eq!(world.titles().await, ["One", "Three", "Two"]);
        assert_eq!(world.fetch().await, NOTHING);
        // The action of the rule comes later. Until then the mails are unread.
        assert!(world.server.letters("INBOX").iter().all(|(_, flags)| flags.is_empty()));
        assert!(world.waiting().await.iter().all(|row| row.2 == "[]"));

        let task = &world.tasks().await[0];
        assert_eq!((task.trigger.as_str(), task.status.as_str()), ("email_consume", "success"));
    }

    async fn two_fetches_at_the_same_moment_share_the_mails(raw: TestDatabase) {
        let world = World::new(raw).await;
        world.rule("All", MailRuleInput::default()).await;
        for number in 0..12 {
            world.server.put("INBOX", &letter(&format!("Letter {number}")));
        }
        let (first, second, third) = tokio::join!(world.fetch(), world.fetch(), world.fetch());
        let mails: u64 = [&first, &second, &third].iter().map(|fetch| fetch.mails).sum();
        assert_eq!(mails, 12, "{first:?} {second:?} {third:?}");
        assert!(first.problems.is_empty() && second.problems.is_empty());
        assert_eq!(world.tasks().await.len(), 12);
        world.import().await;
        assert_eq!(world.titles().await.len(), 12);
        // The files of the others are gone.
        assert!(world.importer.files("data").iter().all(|name| !name.contains("depaper-imports/")));
    }

    async fn a_folder_with_another_validity_brings_only_new_mails(raw: TestDatabase) {
        let world = World::new(raw).await;
        world.rule("All", MailRuleInput::default()).await;
        world.server.put("INBOX", &letter("Known"));
        world.server.put("INBOX", b"From: a@example.org\r\nSubject: Empty\r\n\
            Date: Fri, 01 Mar 2024 09:00:00 +0000\r\n\r\nHello\r\n");
        world.server.put("INBOX", &letter("Waiting"));
        world.fetch_all().await;
        // The records of an old installation have no value.
        world.sql("DELETE FROM depaper_mails_in_work WHERE subject = 'Known'").await;
        world.sql("INSERT INTO depaper_processed_mails (rule_id, folder, uid, subject, \
            received_at, processed_at, status) SELECT id, 'INBOX', '1', 'Known', \
            1709283600000000, 0, 'SUCCESS' FROM depaper_mail_rules").await;
        assert_eq!(world.fetch().await, Fetch { recognized: 1, ..NOTHING });
        assert_eq!(world.fetch().await, NOTHING);

        // Somebody has made the folder again. The mails have other numbers now, and a
        // new one has the number of an old one.
        world.server.create("INBOX", 7);
        for subject in ["New", "Known"] {
            world.server.put("INBOX", &letter(subject));
        }
        let fetch = world.fetch_all().await;
        assert_eq!(fetch, Fetch { mails: 1, files: 1, recognized: 1, ..NOTHING });
        assert_eq!(world.titles().await, ["Known", "New", "Waiting"]);
        assert_eq!(world.fetch().await, NOTHING);
        let known: Vec<_> = world.records().await.into_iter().filter(|row| row.1 == "Known").collect();
        assert_eq!(known.len(), 1);
        assert_eq!(known[0].0, "2");
    }

    async fn another_mailbox_has_other_numbers(raw: TestDatabase) {
        let world = World::new(raw).await;
        let rule = world.rule("All", MailRuleInput::default()).await;
        world.server.put("INBOX", &letter("Waiting"));
        world.server.put("INBOX", &mail("Without a file", &[]));
        assert_eq!(world.fetch().await, Fetch { mails: 1, files: 1, others: 1, ..NOTHING });
        // The mails moved to another user, and there the first ones are new. The value
        // is the same, because some servers have only one.
        let move_to = |mails: &[&[u8]]| {
            world.server.create("INBOX", 1);
            mails.iter().for_each(|mail| { world.server.put("INBOX", mail); });
        };
        let (new, more) = (letter("New"), letter("More"));
        let (waiting, without) = (letter("Waiting"), mail("Without a file", &[]));
        move_to(&[&new, &more, &without]);
        {
            let mut office = world.server.office();
            office.login = office.login.replacen("ada", "bob", 1);
        }
        let input = MailAccountInput { username: Some("bob".into()), ..Default::default() };
        world.change::<MailAccount>(world.account, input).await;
        let fetch = world.fetch().await;
        assert_eq!(fetch, Fetch { mails: 2, files: 2, recognized: 1, ..NOTHING });
        assert_eq!(world.fetch().await, NOTHING);
        world.import().await;
        assert_eq!(world.titles().await, ["More", "New", "Waiting"]);

        // The same for a rule that gets another account.
        let other = MailAccountInput { name: Some("Other".into()), ..world.input() };
        let other = create::<MailAccount>(world.test(), other, None).await;
        let input = MailRuleInput { account_id: Some(other), ..Default::default() };
        world.change::<MailRule>(rule, input).await;
        let last = letter("Last");
        move_to(&[&last, &waiting, &without]);
        let fetch = world.room().fetch(other).await.unwrap();
        // One of them waits for its action, and the other one has a record.
        assert_eq!(fetch, Fetch { mails: 1, files: 1, recognized: 2, ..NOTHING });
    }

    /// The rules of labels fill only what the mail rule has left open.
    async fn a_label_of_the_mail_rule_wins_over_the_text(raw: TestDatabase) {
        let world = World::new(raw).await;
        let test = world.test();
        let label = |name: &str| LabelInput {
            name: Some(name.into()),
            match_text: Some("boathouse".into()),
            match_algorithm: Some(MatchAlgorithm::AnyWord),
            ..LabelInput::default()
        };
        create::<Correspondent>(test, label("From the text"), None).await;
        let by_text = create::<DocumentType>(test, label("Type"), None).await;
        let tag = |name: &str| TagInput { label: label(name), ..TagInput::default() };
        let tag_of_text = create::<Tag>(test, tag("Of the text"), None).await;
        let silent = TagInput {
            label: LabelInput { name: Some("Of the rule".into()), ..LabelInput::default() },
            ..TagInput::default()
        };
        let tag_of_rule = create::<Tag>(test, silent, None).await;
        let rule = MailRuleInput {
            assign_correspondent_from: Some(3),
            assign_tags: Some(vec![tag_of_rule]),
            ..MailRuleInput::default()
        };
        world.rule("All", rule).await;
        world.server.put("INBOX", &mail("Rent", &[("a.txt", "attachment", "The boathouse")]));
        world.fetch_all().await;
        let id = world.importer.document_ids().await[0];
        let document = world.importer.document(&test.system, id).await;
        let correspondent = document.correspondent_id.unwrap();
        let correspondent = test.archive.open::<Correspondent>(&test.system, correspondent).await;
        assert_eq!(correspondent.unwrap().current().object.label.name, "Blue Harbor Bank");
        assert_eq!(document.document_type_id, Some(by_text));
        let tags: BTreeSet<_> = document.tags.into_iter().collect();
        assert_eq!(tags, BTreeSet::from([tag_of_rule, tag_of_text]));
    }

    async fn a_failed_file_leaves_the_mail_alone(raw: TestDatabase) {
        let world = World::new(raw).await;
        world.rule("All", with_action(1)).await;
        world.server.put("INBOX", &mail("Two files", &[
            ("good.txt", "attachment", "A good letter"),
            ("bad.txt", "attachment", "A bad letter"),
            ("c.xyz", "attachment", "\u{1}\0"),
        ]));
        world.server.put("INBOX", &mail("No file", &[]));
        world.server.put("INBOX", &mail("Unknown", &[("a.xyz", "attachment", "\u{1}\u{2}\0\u{3}")]));
        let fetch = world.fetch().await;
        assert_eq!(fetch, Fetch { mails: 1, files: 2, others: 2, ..NOTHING });
        world.test().refuse("INSERT", "depaper_documents", "NEW.title = 'bad'").await;
        world.sql("UPDATE depaper_tasks SET input = REPLACE(input, '\"title\":\"Two files\"', \
            '\"title\":\"bad\"') WHERE input LIKE '%bad.txt%'").await;
        world.import().await;
        let records = world.records().await;
        let states: Vec<_> = records.iter().map(|row| (&*row.1, &*row.2)).collect();
        assert_eq!(states, [
            ("No file", "PROCESSED_WO_CONSUMPTION"),
            ("Unknown", "PROCESSED_WO_CONSUMPTION"),
            ("Two files", "FAILED"),
        ]);
        assert_eq!(records[0].3, None);
        assert_eq!(records[1].3.as_deref(), Some("Depaper cannot import \"a.xyz\"."));
        let error = records[2].3.as_ref().unwrap();
        assert!(error.contains("bad.txt") && error.contains("cannot import \"c.xyz\""), "{error}");
        assert_eq!(world.waiting().await, []);
        assert_eq!(world.titles().await, ["Two files"]);
        assert_eq!(world.server.letters("INBOX").len(), 3);
        assert_eq!(world.fetch().await, NOTHING);
    }

    async fn a_known_file_counts_unless_it_is_in_the_trash(raw: TestDatabase) {
        let world = World::with(raw, |importer| importer.settings.deletes_duplicates = true).await;
        world.rule("All", MailRuleInput::default()).await;
        let file = |subject: &str| mail(subject, &[("a.txt", "attachment", "The same letter")]);
        world.server.put("INBOX", &file("First"));
        world.server.put("INBOX", &file("Second"));
        world.fetch_all().await;
        assert_eq!(world.titles().await, ["First"]);
        // Both are done, and their actions are due.
        assert_eq!(world.waiting().await.iter().filter(|row| row.2 == "[]").count(), 2);

        let document = world.importer.document_ids().await[0];
        world.sql(&format!("UPDATE depaper_documents SET deleted_at = 1 WHERE id = {document}")).await;
        world.server.put("INBOX", &file("Third"));
        world.fetch_all().await;
        let records = world.records().await;
        assert_eq!((records[0].1.as_str(), records[0].2.as_str()), ("Third", "FAILED"));
        assert!(records[0].3.as_ref().unwrap().contains("trash"), "{records:?}");
    }

    async fn thousands_of_mails_wait_outside(raw: TestDatabase) {
        let world = World::new(raw).await;
        world.rule("All", MailRuleInput::default()).await;
        for number in 0..104 {
            world.server.put("INBOX", &letter(&format!("Letter {number}")));
        }
        let room = world.room();
        let first = room.fetch(world.account).await.unwrap();
        assert_eq!(first, Fetch { mails: 100, files: 100, is_open: true, ..NOTHING });
        assert_eq!(room.fetch(world.account).await.unwrap(), Fetch { is_open: true, ..NOTHING });
        world.import().await;
        assert_eq!(room.fetch(world.account).await.unwrap(), Fetch { mails: 4, files: 4, ..NOTHING });
    }
}

async fn world() -> World {
    World::new(TestDatabase::create(depaper_database::System::Sqlite).await).await
}

#[tokio::test]
async fn the_rules_run_in_their_order() {
    let world = world().await;
    let of = |position: i32, subject: &str, stop: bool| MailRuleInput {
        position: Some(position),
        filter_subject: Some(Some(subject.into())),
        stop_processing: Some(stop),
        ..MailRuleInput::default()
    };
    let last = world.rule("Everything", of(3, "", false)).await;
    let first = world.rule("Invoices", of(1, "invoice", false)).await;
    let missing = MailRuleInput {
        folder: Some("Nowhere".into()),
        ..of(0, "", false)
    };
    world.rule("Missing", missing).await;
    let off = MailRuleInput {
        is_enabled: Some(false),
        ..of(0, "", false)
    };
    world.rule("Off", off).await;
    for subject in ["Invoice 1", "Letter"] {
        world.server.put("INBOX", &letter(subject));
    }
    let fetch = world.fetch().await;
    assert_eq!((fetch.mails, fetch.problems.len()), (2, 1));
    let problem = &fetch.problems[0];
    assert!(
        problem.contains("Missing") && problem.contains("INBOX"),
        "{problem}"
    );
    let rules: Vec<_> = world.tasks_of_rules().await;
    assert_eq!(rules, [first, last]);

    // In a later run, the second rule takes the mail of the first one too.
    let fetch = world.fetch().await;
    assert_eq!((fetch.mails, fetch.problems.len()), (1, 1));
    assert_eq!(world.tasks_of_rules().await, [first, last, last]);

    // With this flag, the second rule waits for a run in which the first one finds
    // nothing.
    world.server.create("INBOX", 2);
    world
        .sql("UPDATE depaper_mail_rules SET stop_processing = 1 WHERE name = 'Invoices'")
        .await;
    for subject in ["Invoice 2", "Another letter"] {
        world.server.put("INBOX", &letter(subject));
    }
    assert_eq!(world.fetch().await.mails, 1);
    assert_eq!(world.fetch().await.mails, 2);
    assert_eq!(world.tasks_of_rules().await[3..], [first, last, last]);
}

impl World {
    /// The rule of each import.
    async fn tasks_of_rules(&self) -> Vec<i64> {
        let inputs = Query::select()
            .column(Alias::new("input"))
            .from(Alias::new("depaper_tasks"))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.test().database.connection().await.unwrap();
        let inputs: Vec<(String,)> = connection.fetch_all(&inputs).await.unwrap();
        let rule = |(input,): (String,)| {
            let input: serde_json::Value = serde_json::from_str(&input).unwrap();
            input["mailrule_id"].as_i64().unwrap()
        };
        inputs.into_iter().map(rule).collect()
    }
}

#[tokio::test]
async fn the_server_searches_with_all_filters() {
    let world = world().await;
    world.server.create("Done", 1);
    let rule = MailRuleInput {
        filter_from: Some(Some("harbor".into())),
        filter_body: Some(Some("hello".into())),
        maximum_age_days: Some(30),
        action: Some(2),
        action_parameter: Some(Some("Done".into())),
        ..MailRuleInput::default()
    };
    let id = world.rule("Harbor", rule).await;
    let today = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::UTC);
    let today = today.date();
    let day = |days: i32| {
        use jiff::ToSpan;
        let day = today.checked_sub(days.days()).unwrap();
        (day.year(), day.month(), day.day())
    };
    // The date in the mail is from the year 2024, and does not count.
    for (subject, days, is_read) in [("New", 1, true), ("Old", 40, false)] {
        let flags = is_read.then(|| "\\Seen".to_owned()).into_iter().collect();
        let letter = Letter {
            content: letter(subject),
            flags,
            day: day(days),
        };
        world.server.put_letter("INBOX", letter);
    }
    world.server.put(
        "INBOX",
        &mail_from("x@example.org", "Other", &[("a.txt", "attachment", "a")]),
    );
    assert_eq!(world.fetch().await.mails, 1);
    // A rule that marks mails as read leaves the ones alone that somebody has read.
    world
        .sql(&format!(
            "DELETE FROM depaper_mails_in_work WHERE rule_id = {id}"
        ))
        .await;
    world.sql("UPDATE depaper_mail_rules SET action = 3").await;
    assert_eq!(world.fetch().await, NOTHING);
    // Without the target, no mail is imported.
    world
        .sql("UPDATE depaper_mail_rules SET action = 2, action_parameter = 'Gone'")
        .await;
    let fetch = world.fetch().await;
    assert_eq!(fetch.mails, 0);
    assert!(fetch.problems[0].contains("Gone"), "{fetch:?}");
}

#[tokio::test]
async fn a_document_gets_what_the_rule_says() {
    let world = world().await;
    let test = world.test();
    let owner = test.user("anna", &[]).await.0;
    let label = |name: &str| LabelInput {
        name: Some(name.into()),
        ..LabelInput::default()
    };
    let document_type = create::<DocumentType>(test, label("Invoice"), None).await;
    let tag = TagInput {
        label: label("Mail"),
        ..TagInput::default()
    };
    let tag = create::<Tag>(test, tag, None).await;
    let rule = MailRuleInput {
        assign_title_from: Some(2),
        assign_correspondent_from: Some(3),
        assign_document_type_id: Some(Some(document_type)),
        assign_tags: Some(vec![tag]),
        assign_owner_from_rule: Some(false),
        filter_attachment_filename_include: Some(Some("*.txt, *.csv".into())),
        filter_attachment_filename_exclude: Some(Some("*draft*".into())),
        ..MailRuleInput::default()
    };
    world.rule_of(Some(owner), "All", rule).await;
    let content = mail(
        "First",
        &[
            ("../../Invoice 1.TXT", "attachment", "The first letter"),
            ("draft.txt", "attachment", "The second letter"),
            ("picture.txt", "inline", "The third letter"),
            ("d.pdf", "attachment", "The fourth letter"),
        ],
    );
    world.server.put("INBOX", &content);
    world.server.put(
        "INBOX",
        &mail("Again", &[("b.txt", "attachment", "Another letter")]),
    );
    assert_eq!(
        world.fetch_all().await,
        Fetch {
            mails: 2,
            files: 2,
            ..NOTHING
        }
    );

    let mut documents = Vec::new();
    for id in world.importer.document_ids().await {
        let document = world.importer.document(&test.system, id).await;
        assert_eq!(document.document_type_id, Some(document_type));
        assert_eq!(document.tags, [tag]);
        documents.push((
            document.title.clone(),
            document.versions[0].original_name.clone(),
            document,
        ));
    }
    documents.sort_by(|one, other| one.0.cmp(&other.0));
    let names: Vec<_> = documents
        .iter()
        .map(|(title, name, ..)| (&**title, name.as_deref()))
        .collect();
    assert_eq!(
        names,
        [("Invoice 1", Some("Invoice 1.TXT")), ("b", Some("b.txt")),]
    );
    // One correspondent for both of them, without an owner.
    let correspondents: BTreeSet<_> = documents
        .iter()
        .map(|(.., it)| it.correspondent_id)
        .collect();
    assert_eq!(correspondents.len(), 1);
    let correspondent = correspondents.into_iter().next().unwrap().unwrap();
    let found = test
        .archive
        .open::<Correspondent>(&test.system, correspondent)
        .await
        .unwrap();
    let found = found.current().clone();
    assert_eq!(found.sharing.unwrap().owner, None);
    let label = found.object.label;
    assert_eq!(
        (&*label.name, &*label.match_text),
        ("Blue Harbor Bank", "Blue Harbor Bank")
    );
    assert_eq!(
        (label.match_algorithm(), label.match_ignores_case),
        (3, true)
    );
    let owners = || async {
        let tasks = world.tasks().await.into_iter();
        tasks.map(|task| task.owner).collect::<Vec<_>>()
    };
    assert_eq!(owners().await, [None, None]);
    world
        .sql("UPDATE depaper_mail_rules SET assign_owner_from_rule = 1, assign_title_from = 1")
        .await;
    world.server.put(
        "INBOX",
        &mail("{{ title }}", &[("c.txt", "attachment", "The last letter")]),
    );
    world.fetch_all().await;
    assert_eq!(owners().await[2], Some(owner));
    assert!(world.titles().await.contains(&"{{ title }}".to_owned()));
}

#[tokio::test]
async fn a_mail_can_be_too_large_or_no_mail() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let world = World::with(database, |importer| {
        importer.settings.largest_upload = Some(1 << 20);
    });
    let world = world.await;
    world.rule("All", MailRuleInput::default()).await;
    let large = "x".repeat(2 << 20);
    world
        .server
        .put("INBOX", &mail("Large", &[("a.txt", "attachment", &large)]));
    world.server.put("INBOX", b"no mail at all");
    world.server.put("INBOX", &letter("Good"));
    let many = vec![("a.txt", "attachment", "a"); 501];
    world.server.put("INBOX", &mail("Many", &many));
    assert_eq!(
        world.fetch_all().await,
        Fetch {
            mails: 1,
            files: 1,
            others: 3,
            ..NOTHING
        }
    );
    let records = world.records().await;
    assert_eq!(
        (records[0].1.as_str(), records[0].2.as_str()),
        ("Large", "FAILED")
    );
    assert!(
        records[0].3.as_ref().unwrap().contains("1 MiB"),
        "{records:?}"
    );
    assert_eq!(records[1].2, "FAILED");
    assert!(records[2].3.as_ref().unwrap().contains("500 files"));
}

/// The computer had no memory left, and not the mail is the reason. Only after some
/// attempts nobody tries it again.
#[tokio::test]
async fn a_mail_has_some_attempts_when_the_child_process_dies() {
    for (deaths, is_taken) in [(1, true), (2, true), (3, false)] {
        let database = TestDatabase::create(depaper_database::System::Sqlite).await;
        let world = World::with(database, |importer| {
            // The programs of the shell are not there.
            let mark = importer.folder.path().join("death");
            let mark = mark.display();
            let deaths: Vec<_> = (0..deaths).map(|death| death.to_string()).collect();
            importer.before_programs(&format!(
                "for death in {}; do [ -e {mark}$death ] || {{ : > {mark}$death; kill -9 $$; }}; done",
                deaths.join(" ")
            ));
        });
        let world = world.await;
        world.rule("All", MailRuleInput::default()).await;
        world.server.put("INBOX", &letter("Rent"));
        let room = world.room().with_pauses(&[Duration::ZERO; 2]);
        for _ in 1..deaths {
            let fetch = room.fetch(world.account).await.unwrap();
            assert_eq!((fetch.mails, fetch.others), (0, 0), "{fetch:?}");
            assert_eq!(fetch.problems.len(), 1);
            assert_eq!(world.records().await, []);
        }
        let last = room.fetch(world.account).await.unwrap();
        assert_eq!((last.mails, last.others), (0, u64::from(!is_taken)));
        assert_eq!(last.problems.len(), usize::from(is_taken));
        let fetch = room.fetch(world.account).await.unwrap();
        assert_eq!(fetch.mails, u64::from(is_taken), "{fetch:?}");
        if !is_taken {
            let record = &world.records().await[0];
            assert_eq!(record.2, "FAILED");
            assert!(record.3.as_ref().unwrap().contains("signal 9"));
        }
    }
}

/// A mail that needs too much must not keep the computer busy at each run.
#[tokio::test]
async fn an_attempt_with_a_mail_waits_for_its_time() {
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let world = World::with(database, |importer| importer.before_programs("kill -9 $$"));
    let world = world.await;
    world.rule("All", MailRuleInput::default()).await;
    world.server.put("INBOX", &letter("Rent"));
    const PAUSES: [Duration; 1] = [Duration::from_secs(4)];
    let room = world.room().with_pauses(&PAUSES);
    let first = room.fetch(world.account).await.unwrap();
    assert_eq!(first.problems.len(), 1);
    assert_eq!(room.fetch(world.account).await.unwrap(), NOTHING);
    assert_eq!(world.records().await, []);
    tokio::time::sleep(Duration::from_secs(5)).await;
    let last = room.fetch(world.account).await.unwrap();
    assert_eq!(
        last,
        Fetch {
            others: 1,
            ..NOTHING
        }
    );
}

/// A mail without a file for one rule can have one for the next.
#[tokio::test]
async fn a_later_rule_gets_a_mail_that_the_first_one_did_not_want() {
    let world = world().await;
    let of = |position: i32, names: &str| MailRuleInput {
        position: Some(position),
        filter_attachment_filename_include: Some(Some(names.into())),
        ..MailRuleInput::default()
    };
    world.rule("PDF", of(1, "*.pdf")).await;
    let texts = world.rule("Texts", of(2, "*.txt")).await;
    world.server.put("INBOX", &letter("Rent"));
    let fetch = world.fetch().await;
    assert_eq!(
        fetch,
        Fetch {
            mails: 1,
            files: 1,
            others: 1,
            ..NOTHING
        }
    );
    assert_eq!(world.tasks_of_rules().await, [texts]);
}

#[tokio::test]
async fn the_message_about_a_missing_folder_is_short() {
    let world = world().await;
    let input = MailRuleInput {
        folder: Some("Nowhere".into()),
        ..Default::default()
    };
    world.rule("All", input).await;
    for number in 0..200 {
        world.server.create(&format!("Folder {number:03}"), 1);
    }
    let fetch = world.fetch().await;
    let problem = &fetch.problems[0];
    assert!(problem.contains("\"Folder 009\""), "{problem}");
    assert!(problem.ends_with(" and 191 more"), "{problem}");
}

/// A server can send less than somebody asks for, and its number for the size can be
/// wrong. Nobody may lose the end of a mail in silence.
#[tokio::test]
async fn a_mail_arrives_completely_in_small_pieces() {
    for (largest_piece, surplus) in [(1000, 0), (1000, 77), (usize::MAX, 77)] {
        let world = world().await;
        world.rule("All", MailRuleInput::default()).await;
        {
            let mut office = world.server.office();
            (office.largest_piece, office.surplus) = (largest_piece, surplus);
        }
        let text = "Rent ".repeat(1200);
        let mail = mail("Rent", &[("a.txt", "attachment", &text)]);
        world.server.put("INBOX", &mail);
        let fetch = world.fetch_all().await;
        assert_eq!(
            fetch,
            Fetch {
                mails: 1,
                files: 1,
                ..NOTHING
            }
        );
        let id = world.importer.document_ids().await[0];
        assert_eq!(world.importer.original(id).await.1, text.as_bytes());
    }
}

/// Perhaps it can do it later, so the mail is not lost.
#[tokio::test]
async fn a_mail_of_which_the_server_sends_nothing_comes_later() {
    let world = world().await;
    world.rule("All", MailRuleInput::default()).await;
    world.server.put("INBOX", &letter("Rent"));
    world.server.office().largest_piece = 0;
    let fetch = world.fetch().await;
    assert_eq!((fetch.mails, fetch.others), (0, 0));
    assert!(fetch.problems[0].contains("sends nothing"), "{fetch:?}");
    world.server.office().largest_piece = usize::MAX;
    assert_eq!(world.fetch().await.mails, 1);
}

/// The server fails at each command, one after the other. Afterward, every mail is
/// one document.
#[tokio::test]
async fn no_mail_is_lost_when_the_server_fails() {
    for fault in [Fault::Close, Fault::Refusal] {
        for number in 0..14 {
            let world = world().await;
            world.rule("All", MailRuleInput::default()).await;
            for subject in ["One", "Two", "Three"] {
                world.server.put("INBOX", &letter(subject));
            }
            let mut left = number;
            world.server.play(move |_| {
                left -= 1;
                (left == -1).then_some(fault)
            });
            let first = world.fetch().await;
            world.server.play_nothing();
            let second = world.fetch().await;
            assert_eq!(
                first.mails + second.mails,
                3,
                "{fault:?} {number} {first:?} {second:?}"
            );
            assert_eq!(world.tasks().await.len(), 3);
            assert!(second.problems.is_empty(), "{second:?}");
        }
    }
}

/// Somebody gives the account another user while a mail arrives. Its number would mean
/// another mail there.
#[tokio::test(flavor = "multi_thread")]
async fn a_mail_of_the_former_mailbox_is_not_taken() {
    let world = world().await;
    world.rule("All", MailRuleInput::default()).await;
    world.server.put("INBOX", &letter("Former"));
    let (arrives, waits) = std::sync::mpsc::channel();
    let (go_on, stop) = std::sync::mpsc::channel::<()>();
    world.server.play(move |command| {
        if command.starts_with("UID FETCH 1 (UID BODY") {
            arrives.send(()).unwrap();
            stop.recv().unwrap();
        }
        None
    });
    let (room, account) = (world.room(), world.account);
    let fetch = tokio::spawn(async move { room.fetch(account).await.unwrap() });
    tokio::task::spawn_blocking(move || waits.recv().unwrap())
        .await
        .unwrap();
    let input = MailAccountInput {
        username: Some("bob".into()),
        ..MailAccountInput::default()
    };
    world.change::<MailAccount>(account, input).await;
    go_on.send(()).unwrap();
    let fetch = fetch.await.unwrap();
    assert_eq!((fetch.mails, fetch.problems.len()), (0, 1), "{fetch:?}");
    assert!(fetch.problems[0].contains("changed"), "{fetch:?}");
    assert_eq!(world.waiting().await, []);
    assert!(world.tasks().await.is_empty());
    let files = world.importer.files("data");
    assert!(files.iter().all(|name| !name.contains("depaper-imports/")));
}

/// The server cannot give one mail. The others come in, and this one later.
#[tokio::test]
async fn one_bad_mail_does_not_block_the_others() {
    for fault in [Fault::Close, Fault::Refusal] {
        let world = world().await;
        world.rule("All", MailRuleInput::default()).await;
        for subject in ["One", "Two", "Three"] {
            world.server.put("INBOX", &letter(subject));
        }
        let trick = move |command: &str| {
            let is_second = command.starts_with("UID FETCH 2 (UID BODY");
            is_second.then_some(fault)
        };
        world.server.play(trick);
        let fetch = world.fetch().await;
        assert_eq!((fetch.mails, fetch.problems.len()), (2, 1), "{fetch:?}");
        assert!(fetch.problems[0].contains("the mail 2 in"), "{fetch:?}");
        world.server.play_nothing();
        assert_eq!(world.fetch().await.mails, 1);
    }
}

/// A mailbox with many mails comes in steps, and another account does not wait behind
/// it. The steps are one run, so the last rule gets only what the first one leaves.
#[tokio::test(flavor = "multi_thread")]
async fn a_large_mailbox_comes_in_steps() {
    let world = world().await;
    let of = |position: i32, subject: &str| MailRuleInput {
        position: Some(position),
        filter_subject: Some(Some(subject.into())),
        ..MailRuleInput::default()
    };
    let invoices = world.rule("Invoices", of(1, "invoice")).await;
    let others = world.rule("Others", of(2, "")).await;
    for number in 0..130 {
        let subject = match number % 13 {
            0 => format!("Letter {number}"),
            _ => format!("Invoice {number}"),
        };
        world.server.put("INBOX", &letter(&subject));
    }
    let second = MailAccountInput {
        name: Some("Second".into()),
        ..world.input()
    };
    let second = create::<MailAccount>(world.test(), second, None).await;
    world.server.create("Other", 1);
    let input = MailRuleInput {
        name: Some("Other folder".into()),
        account_id: Some(second),
        folder: Some("Other".into()),
        maximum_age_days: Some(0),
        ..Default::default()
    };
    let other_folder = create::<MailRule>(world.test(), input, None).await;
    world.server.put("Other", &letter("Other"));

    let room = world.room();
    let round = room.fetch_accounts(None, true).await.unwrap().unwrap();
    assert_eq!((round.mails, round.files), (101, 101));
    assert_eq!((round.open, round.failed), (vec!["Box".into()], vec![]));
    let working = world.importer.start().await;
    let server = tokio::spawn(room.follow_up(0));
    let start = std::time::Instant::now();
    while world.tasks().await.len() < 131 {
        assert!(start.elapsed() < Duration::from_secs(120));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // One more look finds nothing.
    tokio::time::sleep(Duration::from_secs(12)).await;
    server.abort();
    // A shutdown during an import creates a retry. Count the tasks from the mail rules
    // after the worker has finished the files it received.
    let draining = std::time::Instant::now();
    while world
        .tasks()
        .await
        .iter()
        .any(|task| matches!(task.status.as_str(), "pending" | "started"))
    {
        assert!(draining.elapsed() < Duration::from_secs(120));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    working.stop().await;
    let rules = world.tasks_of_rules().await;
    let count = |rule| rules.iter().filter(|one| **one == rule).count();
    assert_eq!(rules.len(), 131);
    assert_eq!((count(invoices), count(others)), (120, 10));
    assert_eq!(count(other_folder), 1);
}

/// The server goes on with a large mailbox, and its mail server does not answer. A run of
/// the schedule takes the other accounts in this time.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_mailbox_does_not_shut_the_others_out() {
    let world = world().await;
    world.rule("All", MailRuleInput::default()).await;
    for number in 0..101 {
        world
            .server
            .put("INBOX", &letter(&format!("Letter {number}")));
    }
    let second = MailAccountInput {
        name: Some("Second".into()),
        ..world.input()
    };
    let second = create::<MailAccount>(world.test(), second, None).await;
    world.server.create("Other", 1);
    let input = MailRuleInput {
        name: Some("Other folder".into()),
        account_id: Some(second),
        folder: Some("Other".into()),
        ..Default::default()
    };
    create::<MailRule>(world.test(), input, None).await;
    let room = world.room();
    let round = room.fetch_accounts(None, true).await.unwrap().unwrap();
    assert_eq!((round.mails, round.open), (100, vec!["Box".into()]));

    world.import().await;
    let is_asked = |line: &str| line.starts_with("EXAMINE") && line.contains("INBOX");
    world.server.office().heard.clear();
    world
        .server
        .play(move |line| is_asked(line).then_some(Fault::Silence));
    let server = tokio::spawn(room.clone().follow_up(0));
    let start = std::time::Instant::now();
    while !world
        .server
        .office()
        .heard
        .iter()
        .any(|line| is_asked(line))
    {
        assert!(start.elapsed() < Duration::from_secs(30));
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    world.server.put("Other", &letter("Other"));
    let round = room.fetch_accounts(None, true).await.unwrap().unwrap();
    server.abort();
    assert_eq!((round.mails, round.open), (1, vec!["Box".into()]));
}

/// The imports can be as fast as the mail server, so the number of waiting mails never
/// ends a step. Then the time does. A mail with a problem gets only one try in a run.
#[tokio::test]
async fn each_account_has_a_turn() {
    let world = world().await;
    world.rule("All", MailRuleInput::default()).await;
    for subject in ["One", "Two", "Three"] {
        world.server.put("INBOX", &letter(subject));
    }
    let second = MailAccountInput {
        name: Some("Second".into()),
        ..world.input()
    };
    let second = create::<MailAccount>(world.test(), second, None).await;
    world.server.create("Other", 1);
    let input = MailRuleInput {
        name: Some("Other folder".into()),
        account_id: Some(second),
        folder: Some("Other".into()),
        ..Default::default()
    };
    create::<MailRule>(world.test(), input, None).await;
    world.server.put("Other", &letter("Other"));
    world
        .server
        .play(|line| line.starts_with("UID FETCH 1 ").then_some(Fault::Refusal));

    let room = world.room().with_turn(Duration::ZERO);
    let first = room.fetch_accounts(None, true).await.unwrap().unwrap();
    // The first mail of each of them has a problem.
    let names = ["Box".to_owned(), "Second".to_owned()];
    assert_eq!((first.mails, &first.failed[..]), (0, &names[..]));
    assert_eq!(first.next, [(world.account, names[0].clone())]);
    let next = room.fetch_accounts(Some(&[world.account]), true).await;
    let next = next.unwrap().unwrap();
    assert_eq!((next.mails, next.failed.len(), next.next.len()), (1, 0, 1));

    // The command has its own memory of the run, and goes on to the end.
    let command = world.room().with_turn(Duration::ZERO);
    let all = command.fetch_all(true).await.unwrap().unwrap();
    assert_eq!((all.mails, &all.failed[..]), (1, &names[..]));
    assert_eq!((all.open.len(), all.next.len()), (0, 0));
}

/// Without a schedule, the server opens no mailbox by itself, because its database can be
/// a copy. A fetch by hand also does what is left from earlier.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_schedule_a_copy_leaves_the_mailbox_alone() {
    let world = world().await;
    let rule = MailRuleInput {
        action: Some(1),
        ..MailRuleInput::default()
    };
    world.rule("All", rule).await;
    world.server.put("INBOX", &letter("One"));
    world.fetch_all().await;
    let room = world.room();
    let newest = room.newest_mail().await.unwrap();
    let server = tokio::spawn(room.clone().follow_up(newest));
    world.server.office().connections = 0;
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert_eq!(world.server.office().connections, 0);

    world.server.put("INBOX", &letter("Two"));
    let round = room.fetch_accounts(None, false).await.unwrap().unwrap();
    assert_eq!((round.mails, world.server.letters("INBOX").len()), (1, 1));
    world.import().await;
    let start = std::time::Instant::now();
    while !world.server.letters("INBOX").is_empty() {
        assert!(start.elapsed() < Duration::from_secs(30));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    server.abort();
}

#[derive(Debug, Default)]
struct Refusal(std::sync::atomic::AtomicUsize);

impl depaper_core::MailTokenSource for Refusal {
    fn request(
        &self,
        provider: depaper_core::MailProvider,
        grant: depaper_core::MailGrant,
    ) -> futures_util::future::BoxFuture<'_, Option<depaper_core::MailTokens>> {
        Box::pin(async move {
            assert_eq!(provider, depaper_core::MailProvider::Gmail);
            let depaper_core::MailGrant::Refresh(refresh) = grant else {
                panic!("expected a renewal")
            };
            assert_eq!(refresh.expose(), "stored");
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            None
        })
    }
}

/// A refused renewal affects one account and one run. The next account can
/// still connect to the test IMAP server and import its mail.
#[tokio::test]
async fn a_refused_renewal_skips_only_one_account() {
    use depaper_core::Secret;
    use std::sync::Arc;
    let service = Arc::new(Refusal::default());
    let database = TestDatabase::create(depaper_database::System::Sqlite).await;
    let world = World::with(database, |importer| {
        importer.test.archive = importer
            .test
            .archive
            .clone()
            .with_mail_tokens(service.clone());
    })
    .await;
    let test = world.test();
    let input = MailAccountInput {
        name: Some("First".into()),
        imap_server: Some("imap.gmail.com".into()),
        imap_port: Some(993),
        username: Some("office@example.org".into()),
        account_type: Some(2),
        is_token: Some(true),
        token_expires_at: Some(Some(1)),
        password: Some(Secret::new("expired".into())),
        refresh_token: Some(Secret::new("stored".into())),
        ..Default::default()
    };
    let first = create::<MailAccount>(test, input, None).await;
    let second = create::<MailAccount>(
        test,
        MailAccountInput {
            name: Some("Second".into()),
            ..world.input()
        },
        None,
    )
    .await;
    for id in [first, second] {
        let rule = MailRuleInput {
            name: Some(format!("Account {id}")),
            account_id: Some(id),
            maximum_age_days: Some(0),
            ..Default::default()
        };
        create::<MailRule>(test, rule, None).await;
    }
    world.server.put("INBOX", &letter("Next"));
    let room = world.room();
    for (n, mails) in [(1, 1), (2, 0)] {
        let result = room.fetch_all(true).await.unwrap().unwrap();
        assert_eq!(result.failed, ["First"]);
        assert_eq!(result.mails, mails);
        assert_eq!(service.0.load(std::sync::atomic::Ordering::SeqCst), n);
    }
}

#[tokio::test]
async fn an_account_that_cannot_be_reached_is_a_problem_and_no_error() {
    let world = world().await;
    world.rule("One", MailRuleInput::default()).await;
    world.rule("Two", MailRuleInput::default()).await;
    world.server.office().login = "other".into();
    let fetch = world.fetch().await;
    // The second rule does not try the same login again.
    assert_eq!(fetch.problems.len(), 1, "{fetch:?}");
    assert_eq!(world.server.office().connections, 1);
    world
        .sql("UPDATE depaper_mail_accounts SET password = 'sealed:1:AAAA'")
        .await;
    let fetch = world.fetch().await;
    assert!(fetch.problems[0].contains("password"), "{fetch:?}");
    assert_eq!(world.server.office().connections, 1);
    // An old installation can have such a port.
    world
        .sql("UPDATE depaper_mail_accounts SET imap_port = 70000")
        .await;
    assert_eq!(world.fetch().await.problems.len(), 1);
    // An account without a rule needs no connection.
    world.sql("DELETE FROM depaper_mail_rules").await;
    assert_eq!(world.fetch().await, NOTHING);
}
