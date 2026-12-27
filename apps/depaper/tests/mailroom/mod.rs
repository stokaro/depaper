//! An archive with a mail account, and the mail server of this account.

#![allow(dead_code, reason = "not every test file needs everything")]

#[path = "../../../../crates/mail/tests/common/post_office.rs"]
pub mod post_office;

use std::time::Duration;

use depaper_core::{
    Fetch, MailAccount, MailAccountInput, MailRule, MailRuleInput, Mailroom, Secret, SharingInput,
};
use depaper_database::sea_query::{Alias, Order, Query};
use depaper_mail::Mailboxes;

use self::post_office::PostOffice;
use crate::common::{Test, TestDatabase, random_password};
use crate::importer::{Importer, Record};

pub struct World {
    pub importer: Importer,
    pub server: PostOffice,
    pub account: i64,
    /// The secret key of the archive.
    pub key: String,
}

/// What a client sees of a mail that was handled.
pub type Seen = (String, String, String, Option<String>);

impl World {
    pub async fn new(raw: TestDatabase) -> Self {
        Self::with(raw, |_| ()).await
    }

    pub async fn with(raw: TestDatabase, change: impl FnOnce(&mut Importer)) -> Self {
        let mut importer = Importer::new(raw).await;
        let archive = importer.test.archive.clone();
        let key = random_password();
        importer.test.archive = archive.with_secret_key(&key);
        change(&mut importer);
        let password = random_password();
        let server = PostOffice::start(&format!("ada {password}")).await;
        let input = login(&server);
        let account = create::<MailAccount>(&importer.test, input, None).await;
        Self {
            importer,
            server,
            account,
            key,
        }
    }

    /// The data of an account at the server.
    pub fn input(&self) -> MailAccountInput {
        login(&self.server)
    }

    pub async fn change<T: depaper_core::Editable>(&self, id: i64, input: T::Input) {
        let test = self.test();
        let opened = test.archive.open::<T>(&test.system, id).await.unwrap();
        let saved = opened.save(input, SharingInput::default(), Default::default());
        assert!(saved.await.is_ok());
    }

    pub fn test(&self) -> &Test {
        &self.importer.test
    }

    pub async fn rule(&self, name: &str, input: MailRuleInput) -> i64 {
        self.rule_of(None, name, input).await
    }

    pub async fn rule_of(&self, owner: Option<i64>, name: &str, input: MailRuleInput) -> i64 {
        let input = MailRuleInput {
            name: Some(name.into()),
            account_id: Some(self.account),
            maximum_age_days: input.maximum_age_days.or(Some(0)),
            ..input
        };
        create::<MailRule>(self.test(), input, owner).await
    }

    pub fn room(&self) -> Mailroom {
        let patience = Duration::from_secs(20);
        let mailboxes = Mailboxes::new(None, true).with_patience(patience);
        // On a slow computer, the usual turn would end before the other limits.
        Mailroom::new(self.importer.imports(), mailboxes).with_turn(Duration::from_hours(1))
    }

    pub async fn fetch(&self) -> Fetch {
        self.room().fetch(self.account).await.unwrap()
    }

    /// Fetches, and waits for the end of all imports.
    pub async fn fetch_all(&self) -> Fetch {
        let fetch = self.fetch().await;
        self.import().await;
        fetch
    }

    pub async fn import(&self) {
        let working = self.importer.start().await;
        for (task, _) in self.importer.records().await {
            self.importer.end_of(&task).await;
        }
        working.stop().await;
    }

    pub async fn records(&self) -> Vec<Seen> {
        let columns = ["uid", "subject", "status", "error"];
        self.rows("depaper_processed_mails", columns).await
    }

    /// The mails that wait for something: the number, the subject, the imports that
    /// are left, and the first error.
    pub async fn waiting(&self) -> Vec<Seen> {
        let columns = ["letter_key", "subject", "imports_left", "lost_files"];
        self.rows("depaper_mails_in_work", columns).await
    }

    pub async fn rows(&self, table: &str, columns: [&'static str; 4]) -> Vec<Seen> {
        let rows = Query::select()
            .columns(columns.map(Alias::new))
            .from(Alias::new(table))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.test().database.connection().await.unwrap();
        connection.fetch_all(&rows).await.unwrap()
    }

    pub async fn sql(&self, statement: &str) {
        self.test().sql(statement).await;
    }

    /// The titles of all documents.
    pub async fn titles(&self) -> Vec<String> {
        let mut titles = Vec::new();
        for id in self.importer.document_ids().await {
            let document = self.importer.document(&self.test().system, id).await;
            titles.push(document.title);
        }
        titles.sort();
        titles
    }

    pub async fn tasks(&self) -> Vec<Record> {
        let records = self.importer.records().await.into_iter();
        records.map(|(_, record)| record).collect()
    }
}

fn login(server: &PostOffice) -> MailAccountInput {
    let login = server.office().login.clone();
    let (user, password) = login.split_once(' ').unwrap();
    MailAccountInput {
        name: Some("Box".into()),
        imap_server: Some("127.0.0.1".into()),
        imap_port: Some(server.port.into()),
        imap_security: Some(1),
        username: Some(user.into()),
        password: Some(Secret::new(password.into())),
        ..MailAccountInput::default()
    }
}

pub async fn create<T: depaper_core::Editable>(
    test: &Test,
    input: T::Input,
    owner: Option<i64>,
) -> i64 {
    let sharing = SharingInput {
        owner: Some(owner),
        ..SharingInput::default()
    };
    let created = test.archive.create::<T>(&test.system, input, sharing).await;
    depaper_core::Object::id(&created.unwrap().shown().unwrap().object)
}

/// The name, the kind of the file and its content.
pub type File<'a> = (&'a str, &'a str, &'a str);

pub fn mail(subject: &str, files: &[File<'_>]) -> Vec<u8> {
    mail_from("Blue Harbor Bank <bank@example.org>", subject, files)
}

pub fn mail_from(sender: &str, subject: &str, files: &[File<'_>]) -> Vec<u8> {
    let mut mail = format!(
        "From: {sender}\r\nTo: ada@example.org\r\nSubject: {subject}\r\n\
         Date: Fri, 01 Mar 2024 09:00:00 +0000\r\nMessage-ID: <{subject}@example.org>\r\n\
         MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=mm\r\n\r\n\
         --mm\r\nContent-Type: text/plain\r\n\r\nHello from {subject}\r\n"
    );
    for (name, disposition, content) in files {
        mail += &format!(
            "--mm\r\nContent-Type: application/octet-stream\r\n\
             Content-Disposition: {disposition}; filename=\"{name}\"\r\n\r\n{content}\r\n"
        );
    }
    (mail + "--mm--\r\n").into_bytes()
}

pub fn letter(subject: &str) -> Vec<u8> {
    let content = format!("The letter {subject}");
    mail(subject, &[("letter.txt", "attachment", &content)])
}

pub fn with_action(action: i32) -> MailRuleInput {
    MailRuleInput {
        action: Some(action),
        ..MailRuleInput::default()
    }
}
