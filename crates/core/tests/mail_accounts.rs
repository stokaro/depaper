//! Mail accounts and their passwords, on every system. The API is tested in
//! `crates/http/tests/mail.rs`.

mod common;
#[path = "common/log.rs"]
mod log;

use common::{Test, TestDatabase, holders, input, random_password};
use depaper_core::{
    Actor, Archive, Error, Grants, MailAccount, MailAccountInput, MailRule, MailRuleInput, Secret,
    SharingInput,
};
use depaper_database::System;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use log::Log;

const ACCOUNTS: &str = "depaper_mail_accounts";

async fn with_key(database: TestDatabase) -> Test {
    let mut test = Test::new(database).await;
    test.archive = test.archive.with_secret_key(&random_password());
    test
}

fn secret(text: &str) -> Option<Secret> {
    Some(Secret::new(text.into()))
}

fn account(name: &str, password: &str) -> MailAccountInput {
    MailAccountInput {
        name: Some(name.into()),
        imap_server: Some("mail.example.org".into()),
        imap_port: Some(993),
        username: Some("ada".into()),
        password: secret(password),
        ..Default::default()
    }
}

async fn create(test: &Test, name: &str, password: &str) -> i64 {
    let written = test.archive.create::<MailAccount>(
        &test.system,
        account(name, password),
        SharingInput::default(),
    );
    written.await.unwrap().shown().unwrap().object.id
}

async fn save(test: &Test, id: i64, input: MailAccountInput) -> Result<MailAccount, Error> {
    let opened = test.archive.open::<MailAccount>(&test.system, id).await?;
    let sharing = SharingInput::default();
    let written = opened.save(input, sharing, Default::default()).await?;
    Ok(written.shown().unwrap().object)
}

/// What the server would send to the mail server.
async fn password(archive: &Archive, id: i64) -> Option<String> {
    let system = Actor::system();
    let opened = archive.open::<MailAccount>(&system, id).await.unwrap();
    let password = opened.password().await.unwrap();
    password.map(|password| password.expose().to_owned())
}

/// The secrets of all accounts as they are in the database.
async fn stored(test: &Test) -> Vec<(i64, String, Option<String>)> {
    let secrets = Query::select()
        .columns(["id", "password", "refresh_token"].map(Alias::new))
        .from(Alias::new(ACCOUNTS))
        .order_by(Alias::new("id"), Order::Asc)
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.fetch_all(&secrets).await.unwrap()
}

/// Writes these secrets as a takeover does, or as somebody does by hand.
async fn write(test: &Test, id: i64, password: &str, refresh_token: Option<&str>) {
    let update = Query::update()
        .table(Alias::new(ACCOUNTS))
        .value(Alias::new("password"), password)
        .value(Alias::new("refresh_token"), refresh_token)
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .take();
    let mut connection = test.database.connection().await.unwrap();
    connection.execute(&update).await.unwrap();
}

async fn count(test: &Test, rows: &str) -> i64 {
    let count = Query::select()
        .expr(Expr::cust(format!("(SELECT COUNT(*) FROM {rows})")))
        .take();
    let mut connection = test.database.connection().await.unwrap();
    let (count,): (i64,) = connection.fetch_one(&count).await.unwrap();
    count
}

on_every_system! {
    async fn a_password_counts_only_for_its_server(database: TestDatabase) {
        let test = with_key(database).await;
        let id = create(&test, "Box", "pässword").await;
        write_refresh_token(&test, id).await;
        let before = stored(&test).await;
        assert!(before[0].1.starts_with("sealed:1:") && !before[0].1.contains("ssword"), "{before:?}");
        assert_eq!(password(&test.archive, id).await.as_deref(), Some("pässword"));

        // A client sends back what it has read.
        let same = MailAccountInput {
            name: Some("Other box".into()),
            imap_server: Some("mail.example.org".into()),
            password: secret("****"),
            ..Default::default()
        };
        let changed = save(&test, id, same).await.unwrap();
        assert_eq!(changed.name, "Other box");
        assert_eq!(stored(&test).await, before);

        for password in [None, secret("*"), secret(Secret::MASK)] {
            for other in [
                MailAccountInput { imap_server: Some("new.example.org".into()), ..Default::default() },
                MailAccountInput { imap_port: Some(143), ..Default::default() },
                MailAccountInput { imap_security: Some(1), ..Default::default() },
            ] {
                let input = MailAccountInput { password: password.clone(), ..other };
                let Err(Error::Invalid(problems)) = save(&test, id, input).await else {
                    panic!("the change needs the password");
                };
                let fields: Vec<_> = problems.into_iter().map(|problem| problem.field).collect();
                assert_eq!(fields, ["password"]);
            }
        }
        assert_eq!(stored(&test).await, before);

        // Another user name needs no password. A new password alone keeps the token
        // of the provider, and another server does not get it.
        let input = MailAccountInput { username: Some("tom".into()), ..Default::default() };
        save(&test, id, input).await.unwrap();
        let input = MailAccountInput { password: secret("new"), ..Default::default() };
        save(&test, id, input).await.unwrap();
        assert_eq!(password(&test.archive, id).await.as_deref(), Some("new"));
        assert_eq!(stored(&test).await[0].2, before[0].2);
        let input = MailAccountInput {
            imap_server: Some("other.example.org".into()),
            password: secret("third"),
            ..Default::default()
        };
        save(&test, id, input).await.unwrap();
        assert_eq!(password(&test.archive, id).await.as_deref(), Some("third"));
        assert_eq!(stored(&test).await[0].2, None);
    }

    /// Somebody who can write to the database, but does not have the key.
    async fn nobody_can_move_a_sealed_password(database: TestDatabase) {
        let test = with_key(database).await;
        let own = create(&test, "Own", "own").await;
        let other = create(&test, "Other", "other").await;
        let sealed = stored(&test).await;
        write(&test, own, &sealed[1].1, None).await;
        assert_eq!(password(&test.archive, own).await, None);
        assert_eq!(password(&test.archive, other).await.as_deref(), Some("other"));

        for change in ["imap_server = 'new.example.org'", "imap_port = 143", "imap_security = 1"] {
            write(&test, own, &sealed[0].1, None).await;
            assert_eq!(password(&test.archive, own).await.as_deref(), Some("own"));
            test.sql(&format!("UPDATE {ACCOUNTS} SET {change} WHERE id = {own}")).await;
            assert_eq!(password(&test.archive, own).await, None, "{change}");
            test.sql(&format!(
                "UPDATE {ACCOUNTS} SET imap_server = 'mail.example.org', imap_port = 993, \
                 imap_security = 2 WHERE id = {own}"
            ))
            .await;
        }
    }

    async fn a_password_for_another_server_is_not_given_out(database: TestDatabase) {
        let test = with_key(database).await;
        let id = create(&test, "Box", &random_password()).await;
        let opened = test.archive.open::<MailAccount>(&test.system, id).await.unwrap();
        let moved = MailAccountInput {
            imap_server: Some("new.example.org".into()),
            ..account("Box", &random_password())
        };
        save(&test, id, moved).await.unwrap();
        let answer = opened.password().await;
        assert!(matches!(answer, Err(Error::ChangedMeanwhile)), "{answer:?}");
    }

    async fn the_start_seals_what_a_takeover_has_left(database: TestDatabase) {
        let test = with_key(database).await;
        let mut ids = Vec::new();
        for name in ["Sealed", "Clear", "Like a sealed one", "Without a mark"] {
            ids.push(create(&test, name, "first").await);
        }
        write(&test, ids[1], "clear:second", Some("clear:token")).await;
        write(&test, ids[2], "clear:sealed:1:AAAA", None).await;
        write(&test, ids[3], "fourth", None).await;
        let before = stored(&test).await;
        let expected = ["first", "second", "sealed:1:AAAA", "fourth"];
        // The server can use them already.
        for (id, expected) in ids.iter().zip(expected) {
            assert_eq!(password(&test.archive, *id).await.as_deref(), Some(expected));
        }

        let log = Log::start();
        test.archive.seal_mail_accounts().await;
        assert_eq!(log.lines("").len(), 1, "{:?}", log.lines(""));
        assert!(log.lines("the passwords of 3 mail accounts are encrypted now").len() == 1);
        let after = stored(&test).await;
        assert_eq!(after[0], before[0]);
        for (row, expected) in after.iter().zip(expected) {
            assert!(row.1.starts_with("sealed:1:"));
            assert_eq!(password(&test.archive, row.0).await.as_deref(), Some(expected));
        }
        assert!(after[1].2.as_ref().unwrap().starts_with("sealed:1:"));

        // The next start has nothing to do.
        let log = Log::start();
        test.archive.seal_mail_accounts().await;
        assert_eq!(stored(&test).await, after);
        assert_eq!(log.lines(""), [""; 0]);

        // Another key reads none of them, says it, and leaves them alone.
        let archive = test.archive.clone().with_secret_key(&random_password());
        archive.seal_mail_accounts().await;
        let lines = log.lines("nobody can read the stored passwords of 4 mail accounts");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains(&format!("\"Clear\" ({})", ids[1])), "{lines:?}");
        assert_eq!(stored(&test).await, after);
        assert_eq!(password(&archive, ids[0]).await, None);
        let system = Actor::system();
        for id in &ids[..2] {
            let input = MailAccountInput { password: secret("again"), ..Default::default() };
            let opened = archive.open::<MailAccount>(&system, *id).await.unwrap();
            opened.save(input, SharingInput::default(), Default::default()).await.unwrap();
            assert_eq!(password(&archive, *id).await.as_deref(), Some("again"));
        }
        // The old token goes too. Otherwise the log would name the account forever.
        assert_eq!(stored(&test).await[1].2, None);
        archive.seal_mail_accounts().await;
        let lines = log.lines("nobody can read the stored passwords of 2 mail accounts");
        assert_eq!(lines.len(), 1, "{:?}", log.lines(""));
    }

    /// The error of PostgreSQL has the whole row, and MariaDB shows values too.
    async fn no_problem_shows_a_password(database: TestDatabase) {
        let test = with_key(database).await;
        let first = create(&test, "First", "first").await;
        let second = create(&test, "Second", "second").await;
        write(&test, first, "clear:very secret", None).await;
        write(&test, second, "clear:very secret", Some("clear:very secret")).await;
        let is_postgres = test.database.system() == System::Postgres;
        match is_postgres {
            true => test.sql(&format!(
                "ALTER TABLE {ACCOUNTS} ADD CONSTRAINT refused CHECK (length(password) < 30) NOT VALID"
            )).await,
            false => test.refuse("UPDATE", ACCOUNTS, &format!("OLD.id = {second}")).await,
        }
        let log = Log::start();
        test.archive.seal_mail_accounts().await;
        assert_eq!(log.lines("cannot encrypt the passwords of mail accounts").len(), 1);
        // The other one stays as it is, and the server can use it.
        assert_eq!(stored(&test).await[1].1, "clear:very secret");
        assert_eq!(password(&test.archive, second).await.as_deref(), Some("very secret"));

        let input = MailAccountInput { password: secret("very secret 2"), ..Default::default() };
        let error = save(&test, second, input.clone()).await.unwrap_err();
        let texts = [
            log.lines("").join("\n"),
            depaper_core::reasons(&error),
            format!("{input:?}"),
        ];
        for text in &texts {
            assert!(!text.contains("very secret") && !text.contains("sealed:1:"), "{text}");
        }
    }

    async fn a_deleted_account_takes_its_rules_along(database: TestDatabase) {
        let test = with_key(database).await;
        let (id, other) = (create(&test, "Box", "x").await, create(&test, "Other", "x").await);
        let user = test.user("anna", &[]).await.0;
        let mut rules = Vec::new();
        for account in [id, other] {
            let rule = MailRuleInput {
                name: Some(format!("Rule {account}")),
                account_id: Some(account),
                ..Default::default()
            };
            let grants = Grants { view: holders(&[user], &[]), ..Default::default() };
            let sharing = SharingInput { grants: Some(input(&grants)), ..Default::default() };
            let rule = test.archive.create::<MailRule>(&test.system, rule, sharing);
            let rule = rule.await.unwrap().shown().unwrap().object.id;
            rules.push(rule);
            test.sql(&format!(
                "INSERT INTO depaper_processed_mails (rule_id, folder, uid, subject, received_at, \
                 processed_at, status) VALUES ({rule}, 'INBOX', '1', 'x', 1, 1, 'SUCCESS')"
            ))
            .await;
        }
        test.archive.delete::<MailAccount>(&test.system, id).await.unwrap();
        assert_eq!(count(&test, "depaper_mail_rules").await, 1);
        assert_eq!(count(&test, "depaper_processed_mails").await, 1);
        let grants = "depaper_object_user_grants WHERE object_kind = 'mail_rule'";
        assert_eq!(count(&test, grants).await, 1);
        test.archive.get::<MailRule>(&test.system, rules[1], false).await.unwrap();
    }
}

async fn write_refresh_token(test: &Test, id: i64) {
    let password = stored(test).await.swap_remove(0).1;
    write(test, id, &password, Some("clear:token")).await;
}

/// A command that has no key can read the accounts, and cannot write a password.
#[tokio::test]
async fn an_archive_without_a_key_writes_no_password() {
    let test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    let input = account("Box", &random_password());
    let created = test
        .archive
        .create::<MailAccount>(&test.system, input, SharingInput::default());
    assert!(matches!(created.await, Err(Error::NoSecretKey)));
    assert_eq!(count(&test, ACCOUNTS).await, 0);
    let log = Log::start();
    test.archive.seal_mail_accounts().await;
    assert_eq!(log.lines("PAPERLESS_SECRET_KEY is not known here").len(), 1);
}
