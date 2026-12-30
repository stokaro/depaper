//! Who starts a fetch of mails, and when: the checks of #125 with the whole program.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[cfg(feature = "engine-tests")]
#[path = "mail_fetches/encrypted.rs"]
mod encrypted;
#[allow(dead_code)]
mod installation;
#[allow(dead_code)]
#[path = "../../../crates/mail/tests/common/post_office.rs"]
mod post_office;
#[allow(dead_code)]
mod program;

use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::{TestDatabase, random_password};
use depaper_database::sea_query::{Expr, ExprTrait, Query};
use depaper_database::{Database, System};
use installation::{Client, Installation, SOON};
use post_office::{Fault, PostOffice};
use program::{exchange, program};
use serde_json::{Value, json};

const SCHEDULE: &str = "PAPERLESS_EMAIL_TASK_CRON";

struct World {
    installation: Installation,
    database: TestDatabase,
    office: PostOffice,
    password: String,
}

impl World {
    async fn new(schedule: &str) -> Self {
        let database = TestDatabase::create(System::Sqlite).await;
        let mut installation = Installation::new(&database.settings);
        installation.command.env(SCHEDULE, schedule);
        let password = random_password();
        let office = PostOffice::start(&format!("ada {password}")).await;
        Self {
            installation,
            database,
            office,
            password,
        }
    }

    fn account(&self, client: &Client, name: &str, password: &str) -> Value {
        let account = json!({
            "name": name,
            "imap_server": "localhost",
            "imap_port": self.office.port,
            "imap_security": 1,
            "username": "ada",
            "password": password,
        });
        client.create("/api/mail_accounts/", &account);
        let account = one(client, "mail_accounts", name);
        let rule = json!({ "name": name, "account": account["id"], "action": 3, "maximum_age": 0 });
        client.create("/api/mail_rules/", &rule);
        account
    }

    /// A command with the settings of the server. Returns its exit code and its log.
    fn run(&self, name: &str) -> (Option<i32>, String) {
        let mut command = program(name, &self.database.settings);
        let variables = self.installation.command.get_envs();
        command.envs(variables.filter_map(|(name, value)| Some((name, value?))));
        output(&mut command)
    }
}

fn output(command: &mut Command) -> (Option<i32>, String) {
    let output = command.stdin(Stdio::null()).output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(text).unwrap())
}

fn one(client: &Client, list: &str, name: &str) -> Value {
    let all = client.json(&format!("/api/{list}/"), &[]);
    let mut all = all["results"].as_array().unwrap().iter();
    all.find(|object| object["name"] == name).unwrap().clone()
}

fn process(client: &Client, account: &Value) {
    let line = format!("POST /api/mail_accounts/{}/process/", account["id"]);
    let headers = [("Authorization", &*client.token)];
    let (status, answer) = exchange(&client.address, &line, &headers, b"").unwrap();
    let answer: Value = serde_json::from_slice(&answer).unwrap();
    assert_eq!((status, answer), (200, json!({ "result": "OK" })));
}

fn fetches(client: &Client) -> Vec<Value> {
    let tasks = client.json(
        "/api/tasks/?task_type=mail_fetch&ordering=date_created",
        &[],
    );
    tasks["results"].as_array().unwrap().clone()
}

fn letter(subject: &str) -> Vec<u8> {
    format!(
        "From: bank@example.org\r\nSubject: {subject}\r\nDate: Fri, 01 Mar 2024 09:00:00 +0000\r\n\
         Message-ID: <{subject}@example.org>\r\nMIME-Version: 1.0\r\n\
         Content-Type: multipart/mixed; boundary=mm\r\n\r\n--mm\r\n\
         Content-Type: application/octet-stream\r\n\
         Content-Disposition: attachment; filename=\"letter.txt\"\r\n\r\n\
         The letter {subject}\r\n--mm--\r\n"
    )
    .into_bytes()
}

fn until(what: &str, limit: Duration, mut is_there: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_there() {
        assert!(start.elapsed() < limit, "{what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn protected_letter(content: &str) -> Vec<u8> {
    format!(
        "From: Shop <shop@example.org>\r\nTo: ada@example.org\r\nSubject: Order\r\n\
         Date: Fri, 01 Mar 2024 09:00:00 +0000\r\nMessage-ID: <order@example.org>\r\n\
         MIME-Version: 1.0\r\nContent-Type: multipart/encrypted;\r\n\
         \tprotocol=\"application/pgp-encrypted\"; boundary=box\r\n\r\n\
         --box\r\nContent-Type: application/pgp-encrypted\r\n\r\nVersion: 1\r\n\
         --box\r\nContent-Type: application/octet-stream\r\n\r\n{content}\r\n--box--\r\n"
    )
    .into_bytes()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_decryption_leaves_the_mail_for_another_run() {
    let mut world = World::new("disable").await;
    let home = tempfile::tempdir().unwrap();
    world
        .installation
        .command
        .env("PAPERLESS_ENABLE_GPG_DECRYPTOR", "true")
        .env("PAPERLESS_EMAIL_GNUPG_HOME", home.path());
    {
        let server = world.installation.start();
        let ada = world.installation.client(&server);
        world.account(&ada, "Box", &world.password);
    }
    let marker = "A damaged envelope must stay private";
    world.office.put("INBOX", &protected_letter(marker));
    world.office.put("INBOX", &letter("April"));
    for expected in [1, 0] {
        let (_, log) = world.run("mail_fetcher");
        assert!(!log.contains(marker));
        assert!(log.contains("cannot decrypt"), "{log}");
        assert!(log.contains(&format!("{expected} file")), "{log}");
    }
    let log =
        std::fs::read_to_string(world.database.directory.path().join("log/mail.log")).unwrap();
    assert!(log.contains("cannot decrypt"));
    assert!(!log.contains(marker));
    let server = world.installation.start();
    let ada = world.installation.client(&server);
    until("the ordinary letter", SOON, || count(&ada) == 1);
    let documents = ada.json("/api/documents/", &[]);
    assert_eq!(documents["results"][0]["title"], "April");
    assert!(world.office.letters("INBOX")[0].1.is_empty());
    let records = ada.json("/api/processed_mail/", &[]);
    assert!(
        records["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["uid"] != "1")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_key_directory_leaves_normal_mail_enabled() {
    let mut world = World::new("disable").await;
    let folder = world.installation.folder.path().join("missing");
    world
        .installation
        .command
        .env("PAPERLESS_ENABLE_GPG_DECRYPTOR", "true")
        .env("PAPERLESS_EMAIL_GNUPG_HOME", &folder);
    {
        let server = world.installation.start();
        let ada = world.installation.client(&server);
        world.account(&ada, "Box", &world.password);
    }
    world.office.put("INBOX", &letter("May"));
    world
        .office
        .put("INBOX", &protected_letter("A sealed message"));
    let (code, log) = world.run("mail_fetcher");
    assert_eq!(code, Some(0));
    assert!(log.contains("PAPERLESS_EMAIL_GNUPG_HOME is not a directory"));
    assert!(!log.contains("cannot decrypt"));
    assert!(log.contains("1 file of 1 mail"));
    assert!(!folder.exists());
}

fn count(client: &Client) -> i64 {
    let documents = client.json("/api/documents/", &[]);
    documents["count"].as_i64().unwrap()
}

/// From the mail on its server to the document, and back to the mail.
#[tokio::test(flavor = "multi_thread")]
async fn the_schedule_brings_a_mail_into_the_archive() {
    let mut world = World::new("* * * * *").await;
    world.office.put("INBOX", &letter("Rent"));
    let server = world.installation.start();
    let ada = world.installation.client(&server);
    world.account(&ada, "Box", &world.password);
    // The first run of a new job is at its next time.
    until("a document", SOON + Duration::from_mins(2), || {
        count(&ada) == 1
    });
    until("an action", SOON, || {
        world.office.letters("INBOX") == [(1, vec!["\\Seen".to_owned()])]
    });
    until("a record", SOON, || {
        let records = ada.json("/api/processed_mail/", &[]);
        records["results"][0]["status"] == "SUCCESS"
    });
    let documents = ada.json("/api/documents/", &[]);
    assert_eq!(documents["results"][0]["title"], "Rent");
    let mut all = fetches(&ada).into_iter();
    let first = all
        .find(|task| task["result_data"]["mail_count"] == 1)
        .unwrap();
    assert_eq!(first["trigger_source"], "scheduled");
    assert_eq!(
        first["result_data"],
        json!({ "account_count": 1, "mail_count": 1, "file_count": 1 })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_user_can_fetch_the_mails_of_one_account() {
    let mut world = World::new("disable").await;
    let server = world.installation.start();
    let ada = world.installation.client(&server);
    let account = world.account(&ada, "Box", &world.password);
    let is_slow = Arc::new(AtomicBool::new(true));
    let slow = Arc::clone(&is_slow);
    world.office.play(move |line| {
        let is_slow = slow.load(Ordering::Relaxed) && line.starts_with("UID SEARCH");
        is_slow.then_some(Fault::Silence)
    });
    world.office.put("INBOX", &letter("Rent"));
    process(&ada, &account);
    until("a search", SOON, || {
        !world.office.heard("UID SEARCH").is_empty()
    });
    // The first fetch waits for the mail server, so the others do nothing.
    process(&ada, &account);
    until("a second task", SOON, || {
        fetches(&ada).iter().any(|task| task["status"] == "success")
    });
    let (code, log) = world.run("mail_fetcher");
    assert_eq!(code, Some(0), "{log}");
    assert!(log.contains("another fetch of mails is running"), "{log}");
    let tasks = fetches(&ada);
    assert_eq!(tasks.len(), 2);
    for task in &tasks {
        assert_eq!(task["trigger_source"], "manual");
        assert_eq!(
            task["input_data"],
            json!({ "account_ids": [account["id"]] })
        );
    }
    assert_eq!(tasks[0]["status"], "started");
    let words = tasks[1]["result_data"]["message"].as_str().unwrap();
    assert!(words.starts_with("Another fetch of mails is running"));

    // The server dies in the middle, and nobody has to clean up.
    drop(ada);
    drop(server);
    is_slow.store(false, Ordering::Relaxed);
    let server = world.installation.start();
    let ada = world.installation.client(&server);
    process(&ada, &account);
    until("a document", SOON, || count(&ada) == 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_command_goes_on_after_an_account_with_a_problem() {
    let mut world = World::new("disable").await;
    {
        let server = world.installation.start();
        let ada = world.installation.client(&server);
        let wrong = world.account(&ada, "Wrong password", &random_password());
        world.account(&ada, "Box", &world.password);
        // Others can see the tasks of the schedule, so there is no name.
        process(&ada, &wrong);
        until("the end of the task", SOON, || {
            fetches(&ada).iter().any(|task| task["status"] == "success")
        });
        let result = json!({
            "account_count": 1, "mail_count": 0, "file_count": 0, "failed_accounts": 1,
        });
        assert_eq!(fetches(&ada)[0]["result_data"], result);
    }
    world.office.put("INBOX", &letter("Rent"));
    let (code, log) = world.run("mail_fetcher");
    assert_eq!(code, Some(0), "{log}");
    let problem = "mail account \"Wrong password\": ";
    assert!(log.contains(problem), "{log}");
    let file = world.database.directory.path().join("log/mail.log");
    let file = std::fs::read_to_string(file).unwrap();
    assert!(file.contains(problem), "{file}");
    let last = log.trim_end().lines().last().unwrap();
    assert!(last.contains("1 file of 1 mail wait"), "{last}");
    assert!(
        last.ends_with("have the reasons: \"Wrong password\""),
        "{last}"
    );
    // The mails wait for a server.
    let (_, log) = world.run("mail_fetcher");
    assert!(log.contains("0 files of 0 mails"), "{log}");
    let server = world.installation.start();
    let ada = world.installation.client(&server);
    until("a document", SOON, || count(&ada) == 1);

    // The mail is from before the start, and there is no schedule. So the database can be
    // a copy, and the server leaves the mailbox alone until somebody fetches.
    let connections = world.office.office().connections;
    tokio::time::sleep(Duration::from_secs(12)).await;
    assert_eq!(world.office.office().connections, connections);
    assert_eq!(world.office.letters("INBOX"), [(1, vec![])]);
    world.run("mail_fetcher");
    let seen = vec!["\\Seen".to_owned()];
    assert_eq!(world.office.letters("INBOX"), [(1, seen)]);
}

/// A copy of an installation, for a trial, has the mail accounts of the real one.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_surprised_by_the_first_fetch() {
    let mut world = World::new("disable").await;
    let words = "fetches the mails of 1 account, on 2";
    {
        let server = world.installation.start();
        let ada = world.installation.client(&server);
        world.account(&ada, "Box", &world.password);
    }
    let (_, log) = world.run("migrate");
    assert!(!log.contains("mail"), "{log}");
    world.installation.command.env(SCHEDULE, "0 0 1 1 *");
    let (code, log) = world.run("migrate");
    assert_eq!(code, Some(0), "{log}");
    let last = log.trim_end().lines().last().unwrap();
    assert!(last.contains(" WARN ") && last.contains(words), "{last}");
    assert!(
        last.contains("PAPERLESS_EMAIL_TASK_CRON=disable stops it"),
        "{last}"
    );
    let database = Database::connect(&world.database.settings).await.unwrap();
    for level in [" WARN ", " INFO "] {
        let server = world.installation.start();
        let (log, _) = server.read_until("listening on ");
        let line = log.lines().find(|line| line.contains(words)).unwrap();
        assert!(line.contains(level), "{line}");
        // The server notes the first time of a new job soon after the start.
        let known = Query::select()
            .column("due_at")
            .from("depaper_job_runs")
            .and_where(Expr::col("job").eq("mail_fetch"))
            .take();
        let start = Instant::now();
        while database
            .connection()
            .await
            .unwrap()
            .fetch_optional::<(i64,)>(&known)
            .await
            .unwrap()
            .is_none()
        {
            assert!(start.elapsed() < SOON);
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}
