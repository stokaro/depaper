//! Tasks run once, in their order, and none of them is forgotten.

#[path = "../../database/tests/common/mod.rs"]
mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{TestDatabase, prepare, ptah};
use depaper_database::sea_query::{Alias, Expr, ExprTrait, Order, Query};
use depaper_database::{Connection, Database, DatabaseSettings, Error};
use depaper_tasks::{
    Added, Bell, Cause, Failure, Jobs, Kind, Limits, NewTask, Outcome, Patience, Queue, Running,
    Schedule, Task, Trigger, Unfinished, Waiting, Work, add,
};
use serde_json::{Value, json};
use tokio::io::copy_bidirectional;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;

/// Does what the input of the task says, and writes down what it does.
#[derive(Clone, Default)]
struct Script {
    journal: Arc<Mutex<Vec<String>>>,
    /// How often the queue asked for a cleanup.
    cleanups: Arc<Mutex<usize>>,
    /// The failures that the queue wrote.
    failures: Arc<Mutex<Vec<String>>>,
    /// What the private input of the tasks begins with that nobody can do now.
    waiting: Arc<Mutex<Waiting>>,
    database: Option<Database>,
}

impl Script {
    fn note(&self, text: String) {
        self.journal.lock().unwrap().push(text);
    }

    fn journal(&self) -> Vec<String> {
        self.journal.lock().unwrap().clone()
    }

    /// A record says `started` a moment before the work writes its first line.
    async fn journal_with(&self, lines: usize) -> Vec<String> {
        while self.journal().len() < lines {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.journal()
    }
}

impl Work for Script {
    fn kinds(&self) -> &[Kind] {
        &[
            Kind::ReprocessDocument,
            Kind::ConsumeFile,
            Kind::BulkUpdate,
            Kind::SanityCheck,
            Kind::BuildShareLink,
        ]
    }

    async fn run(&self, task: Running) -> Result<Outcome, Unfinished> {
        let input: Value = serde_json::from_str(&task.input).unwrap();
        let name = input["filename"].as_str().unwrap().to_owned();
        self.note(format!("start {name} {}", task.attempt));
        match input["do"].as_str() {
            Some("sleep") => {
                let time = input["ms"].as_u64().unwrap();
                tokio::time::sleep(Duration::from_millis(time)).await;
            }
            Some("obey") => {
                task.stopped().await;
                self.note(format!("stopped {name}"));
                return Err(Failure::new("Test", "stopped").into());
            }
            Some("large_failure") => {
                let bytes = usize::try_from(input["bytes"].as_u64().unwrap()).unwrap();
                let failure = Failure::new("WorkflowError", "Check the documents.").with(
                    "failed",
                    json!([{"document_id":1, "reason":"x".repeat(bytes)}]),
                );
                return Err(failure.into());
            }
            Some("fail") => {
                let failure = Failure::new("ConsumerError", format!("{name}: broken"));
                return Err(failure.into());
            }
            Some("wait") => {
                if input["until"] == "stop" {
                    task.stopped().await;
                }
                let beginning = input["for"].as_str().unwrap().to_owned();
                self.waiting.lock().unwrap().inputs.push(beginning);
                return Err(Unfinished::Waits);
            }
            Some("panic") => panic!("a defect"),
            // Writes its failure in a transaction of its own.
            Some("record") => {
                let mut transaction = self.database.as_ref().unwrap().begin().await.unwrap();
                let failure = Failure::new("Test", "recorded");
                task.fail(&mut transaction, &failure).await.unwrap();
                assert!(task.fail(&mut transaction, &failure).await.is_err());
                transaction.commit().await.unwrap();
                return Err(Failure::new("Test", "too late").into());
            }
            // Writes its success in a transaction of its own.
            Some("commit") => {
                let time = input["ms"].as_u64().unwrap();
                tokio::time::sleep(Duration::from_millis(time)).await;
                let mut transaction = self.database.as_ref().unwrap().begin().await.unwrap();
                let outcome = Outcome::default().with("document_id", 5);
                let written = task.succeed(&mut transaction, &outcome).await;
                self.note(format!("succeed {name} {}", written.is_ok()));
                if written.is_err() {
                    return Err(Failure::new("Test", "lost").into());
                }
                transaction.commit().await.unwrap();
                return Ok(outcome);
            }
            _ => {}
        }
        self.note(format!("end {name}"));
        Ok(Outcome::default().with("document_id", 12))
    }

    fn waiting(&self) -> Waiting {
        self.waiting.lock().unwrap().clone()
    }

    fn explain(&self, task: &Task, cause: Cause) -> Failure {
        let name = task.input_value("filename").unwrap();
        let name = name.as_str().unwrap();
        Failure::new(
            cause.error_type(),
            format!("{name}: {}", cause.message(task)),
        )
    }

    async fn failed(
        &self,
        connection: &mut Connection,
        task: &Task,
        words: &str,
        _: bool,
    ) -> Result<(), Error> {
        // It is one transaction, so the record has its end already.
        let status = Query::select()
            .columns(["status", "result"].map(Alias::new))
            .from(Alias::new("depaper_tasks"))
            .and_where(Expr::col(Alias::new("id")).eq(task.id))
            .take();
        let (status, result): (String, String) = connection.fetch_one(&status).await?;
        let result: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(result["error_message"], words);
        let name = task.input_value("filename").unwrap();
        let line = format!("{} {} {status}", name.as_str().unwrap(), task.attempt);
        self.failures.lock().unwrap().push(line);
        Ok(())
    }

    async fn counts(&self, _: &mut Connection, task: &Task) -> Result<bool, Error> {
        Ok(task.input_value("unread").is_none())
    }

    fn clean_up(&self) {
        *self.cleanups.lock().unwrap() += 1;
    }
}

struct Test {
    database: Database,
    raw: TestDatabase,
}

#[derive(Clone, Debug, sqlx::FromRow)]
struct Record {
    id: i64,
    task_id: String,
    kind: String,
    trigger_source: String,
    status: String,
    started_at: Option<i64>,
    finished_at: Option<i64>,
    duration_seconds: Option<f64>,
    wait_seconds: Option<f64>,
    input: String,
    result: Option<String>,
    private_input: Option<String>,
    attempt: i32,
    file_name_fold: Option<String>,
    message_fold: Option<String>,
    document_id: Option<i64>,
    owner_id: Option<i64>,
}

impl Record {
    fn result(&self) -> Value {
        serde_json::from_str(self.result.as_deref().unwrap()).unwrap()
    }

    fn message(&self) -> String {
        self.result()["error_message"].as_str().unwrap().to_owned()
    }
}

struct Server {
    stop: Option<oneshot::Sender<()>>,
    end: JoinHandle<()>,
    bell: Bell,
}

impl Server {
    /// Waits for the running tasks.
    async fn stop(mut self) {
        self.stop.take().unwrap().send(()).unwrap();
        self.end.await.unwrap();
    }

    /// Ends as if the process had died, but the work of its tasks goes on. A
    /// process without its connection is in the same state.
    async fn vanish(self) {
        self.end.abort();
        let _ = self.end.await;
    }
}

impl Test {
    async fn new(raw: TestDatabase) -> Self {
        let database = prepare(&raw.settings, &ptah().await, "0").await.unwrap();
        Self { database, raw }
    }

    async fn serve(&self, script: &Script, limits: Limits) -> Server {
        let database = self.database.clone();
        self.serve_with(database, script, limits).await
    }

    async fn serve_with(&self, database: Database, script: &Script, limits: Limits) -> Server {
        let script = Script {
            database: Some(database.clone()),
            ..script.clone()
        };
        let bell = Bell::default();
        let job = |_| async { Err(Failure::new("Test", "a broken job")) };
        let jobs = Jobs::default().with(Kind::TrainClassifier, Schedule::Disabled, job);
        let queue = Queue::open(database, script, jobs, limits, bell.clone());
        let queue = queue.await.unwrap();
        let (stop, stopped) = oneshot::channel();
        let run = async {
            queue
                .run(async {
                    let _ = stopped.await;
                })
                .await;
        };
        Server {
            stop: Some(stop),
            end: tokio::spawn(run),
            bell,
        }
    }

    async fn add_kind(&self, kind: Kind, name: &str, mut input: Value) -> Added {
        input["filename"] = name.into();
        let Value::Object(input) = input else {
            unreachable!()
        };
        let task = NewTask {
            kind,
            trigger: Trigger::ApiUpload,
            owner: None,
            input,
            private_input: Some(format!("/secret/{name}")),
        };
        let mut transaction = self.database.begin().await.unwrap();
        let added = add(&mut transaction, &task).await.unwrap();
        transaction.commit().await.unwrap();
        added
    }

    async fn add(&self, name: &str, input: Value) -> Added {
        self.add_kind(Kind::ConsumeFile, name, input).await
    }

    async fn records(&self) -> Vec<Record> {
        let columns = [
            "id",
            "task_id",
            "kind",
            "trigger_source",
            "status",
            "started_at",
            "finished_at",
            "duration_seconds",
            "wait_seconds",
            "input",
            "result",
            "private_input",
            "attempt",
            "file_name_fold",
            "message_fold",
            "document_id",
            "owner_id",
        ];
        let records = Query::select()
            .columns(columns.map(Alias::new))
            .from(Alias::new("depaper_tasks"))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.database.connection().await.unwrap();
        connection.fetch_all(&records).await.unwrap()
    }

    async fn states(&self) -> Vec<String> {
        let records = self.records().await;
        records.into_iter().map(|record| record.status).collect()
    }

    /// Waits until the statuses of all records are these.
    async fn wait_for(&self, expected: &[&str]) {
        let start = std::time::Instant::now();
        loop {
            let states = self.states().await;
            if states == expected {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "{states:?} instead of {expected:?}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

const ONE: Limits = Limits {
    at_once: 1,
    time: Duration::from_mins(5),
    patience: Patience {
        own_lock: Duration::from_secs(5),
        other_lock: Duration::from_secs(7),
        stop: Duration::from_secs(3),
    },
};

const FOUR: Limits = Limits { at_once: 4, ..ONE };

const FOREVER: u64 = 600_000;

/// A folder with a name that a pattern or a careless text in a statement would break.
const AWAY: &str = r"/secret/Ä%_'\/";

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_failure_list_above_the_current_packet_limit_releases_the_mariadb_worker() {
    let test = Test::new(TestDatabase::create(depaper_database::System::MariaDb).await).await;
    let script = Script::default();
    let mut connection = test.database.connection().await.unwrap();
    let query = Query::select()
        .expr(Expr::cust("CAST(@@max_allowed_packet AS SIGNED)"))
        .take();
    let (limit,): (i64,) = connection.fetch_one(&query).await.unwrap();
    drop(connection);
    // The limit might be lower for this worker than for the request.
    test.add_kind(
        Kind::BulkUpdate,
        "batch",
        json!({"do":"large_failure","bytes":limit}),
    )
    .await;
    test.add("next", json!({})).await;
    let server = test.serve(&script, ONE).await;
    server.bell.ring();
    test.wait_for(&["failure", "success"]).await;
    let records = test.records().await;
    let result = records[0].result();
    assert_eq!(result["error_message"], "Check the documents.");
    assert_eq!(result["error_type"], "WorkflowError");
    assert_eq!(result["failed_list_omitted"], true);
    assert!(result.get("failed").is_none());
    assert_eq!(
        script.journal(),
        ["start batch 1", "start next 1", "end next"]
    );
    server.stop().await;
}

on_every_system! {
    /// The folder of two files is away. That is no failure, and nobody waits for them.
    async fn a_task_that_waits_holds_up_no_other(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let waits = json!({"do": "wait", "for": AWAY});
        test.add(r"Ä%_'\/1", waits.clone()).await;
        test.add(r"Ä%_'\/2", waits).await;
        // A pattern would take this one for a file of the folder.
        test.add(r"Äa_b'\/3", json!({})).await;
        test.add("upload", json!({})).await;
        test.add_kind(Kind::BulkUpdate, "change", json!({})).await;
        let script = Script::default();
        let server = test.serve(&script, ONE).await;
        test.wait_for(&["pending", "pending", "success", "success", "success"]).await;
        let first = r"start Ä%_'\/1 1".to_owned();
        assert_eq!(script.journal()[..2], [first.clone(), r"start Äa_b'\/3 1".into()]);
        assert_eq!(script.journal().len(), 7);
        let records = test.records().await;
        for record in &records[..2] {
            assert_eq!((record.attempt, record.started_at, record.finished_at), (1, None, None));
            assert_eq!((record.wait_seconds, &record.result), (None, &None));
            assert!(record.private_input.as_ref().unwrap().starts_with(AWAY));
        }
        assert!(script.failures.lock().unwrap().is_empty());

        // It is still away. The next server does not know it, and tries the first one.
        *script.waiting.lock().unwrap() = Waiting::default();
        server.bell.ring();
        assert_eq!(script.journal_with(8).await[7], first);
        test.wait_for(&["pending", "pending", "success", "success", "success"]).await;
        assert_eq!(test.records().await.len(), 5);
        server.stop().await;
    }

    async fn a_waiting_scan_blocks_only_its_own_folder(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let a = test.add("front", json!({"do":"wait", "for":"/secret/front"})).await;
        let back = test.add("back", json!({})).await;
        let b = test.add("elsewhere", json!({})).await;
        for (task, key) in [(a.id, "a"), (back.id, "a"), (b.id, "b")] {
            test.raw.run_sql(&format!("INSERT INTO depaper_scan_sides \
                (arrival, arrived_at, task_id, folder_key, marker, tiff) \
                VALUES ({task}, 1, {task}, '{key}', 'double-sided', FALSE)")).await;
        }
        let script = Script::default();
        let server = test.serve(&script, ONE).await;
        test.wait_for(&["pending", "pending", "success"]).await;
        assert_eq!(script.journal(), ["start front 1", "start elsewhere 1", "end elsewhere"]);
        server.stop().await;
    }

    /// One worker must be free to take the parts even if their source
    /// is the oldest task. A failed part still releases the source.
    async fn a_scan_waits_for_its_parts(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let parent = test.add("stack", json!({})).await;
        let part = test.add("part", json!({})).await;
        let next = test.add("next", json!({"do":"fail"})).await;
        test.raw.run_sql(&format!("INSERT INTO depaper_scan_sources \
            (task_id, storage_id, checksum, parts) VALUES ({}, 'scan', 'test', 2)", parent.id)).await;
        test.raw.run_sql(&format!("INSERT INTO depaper_scan_parts (task_id, source_id) \
            VALUES ({}, {}), ({}, {})", part.id, parent.id, next.id, parent.id)).await;
        let script = Script::default();
        let server = test.serve(&script, ONE).await;
        test.wait_for(&["success", "success", "failure"]).await;
        let starts: Vec<_> = script.journal().into_iter().filter(|line| line.starts_with("start")).collect();
        assert_eq!(starts, ["start part 1", "start next 1", "start stack 1"]);
        server.stop().await;
    }

    async fn a_task_can_come_after_all_others(raw: TestDatabase) {
        let test = Test::new(raw).await;
        for name in ["a", "b", "c", "d"] {
            test.add(name, json!({})).await;
        }
        let ids: Vec<_> = test.records().await.iter().map(|record| record.id).collect();
        let script = Script::default();
        script.waiting.lock().unwrap().last = vec![ids[2], ids[0], 4711];
        let server = test.serve(&script, ONE).await;
        let journal = script.journal_with(8).await;
        let starts: Vec<_> = journal.iter().filter(|line| line.starts_with("start")).collect();
        assert_eq!(starts, ["start b 1", "start d 1", "start a 1", "start c 1"]);
        server.stop().await;
    }

    /// There can be thousands of new readings, and an upload does not wait for them.
    async fn a_new_reading_comes_after_all_other_work(raw: TestDatabase) {
        let test = Test::new(raw).await;
        for name in ["again 1", "again 2"] {
            test.add_kind(Kind::ReprocessDocument, name, json!({})).await;
        }
        test.add_kind(Kind::BulkUpdate, "change", json!({})).await;
        test.add("upload", json!({})).await;
        // It comes after the other imports, and not after the readings.
        let last = test.records().await[3].id;
        test.add("upload 2", json!({})).await;
        let script = Script::default();
        script.waiting.lock().unwrap().last = vec![last];
        let server = test.serve(&script, ONE).await;
        let journal = script.journal_with(10).await;
        let starts: Vec<_> = journal.iter().filter(|line| line.starts_with("start")).collect();
        let expected = ["change", "upload 2", "upload", "again 1", "again 2"];
        assert_eq!(starts, expected.map(|name| format!("start {name} 1")).each_ref());
        server.stop().await;
    }

    /// It reads all files, perhaps for hours. An upload does not wait for that, and it has no
    /// limit for its time. But two of them would only be in the way of each other.
    async fn a_check_of_the_files_holds_up_no_other(raw: TestDatabase) {
        let test = Test::new(raw).await;
        for name in ["check 1", "check 2"] {
            test.add_kind(Kind::SanityCheck, name, json!({"do": "obey"})).await;
        }
        test.add("long", json!({"do": "obey"})).await;
        let script = Script::default();
        let short = Limits { time: Duration::from_secs(1), ..ONE };
        let server = test.serve(&script, short).await;
        test.wait_for(&["started", "pending", "failure"]).await;
        test.add("upload", json!({})).await;
        server.bell.ring();
        test.wait_for(&["started", "pending", "failure", "success"]).await;

        // Another server does not start the second one either.
        let other = test.serve(&script, ONE).await;
        test.add("upload 2", json!({})).await;
        other.bell.ring();
        test.wait_for(&["started", "pending", "failure", "success", "success"]).await;
        server.stop().await;
        other.bell.ring();
        test.wait_for(&["failure", "started", "failure", "success", "success"]).await;
        other.stop().await;
    }

    async fn a_zip_file_and_an_upload_do_not_wait_for_each_other(raw: TestDatabase) {
        let test = Test::new(raw).await;
        for name in ["zip 1", "zip 2"] {
            test.add_kind(Kind::BuildShareLink, name, json!({"do": "sleep", "ms": 3000})).await;
        }
        for name in ["a", "b"] {
            test.add(name, json!({})).await;
        }
        let script = Script::default();
        let server = test.serve(&script, ONE).await;
        let journal = script.journal_with(8).await;
        let place = |line: &str| journal.iter().position(|known| known == line).unwrap();
        assert!(place("start zip 1 1") < place("start a 1"));
        assert!(place("end b") < place("end zip 1"), "{journal:?}");
        assert!(place("end zip 1") < place("start zip 2 1"), "{journal:?}");
        server.stop().await;
    }

    async fn a_task_that_waits_is_not_interrupted(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.add("a", json!({"do": "wait", "for": "/secret/a", "until": "stop"})).await;
        let script = Script::default();
        let server = test.serve(&script, ONE).await;
        script.journal_with(1).await;
        server.stop().await;
        let records = test.records().await;
        assert_eq!((records.len(), &*records[0].status, records[0].attempt), (1, "pending", 1));
        assert!(script.failures.lock().unwrap().is_empty());
    }

    async fn a_task_has_a_record_from_its_start_to_its_end(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.raw.run_sql("INSERT INTO depaper_users \
            (id, username, username_fold, username_sort, password_hash, first_name, last_name, \
             email, is_active, is_staff, is_superuser, is_internal, joined_at) VALUES \
            (7, 'a', 'a', 'a', '', '', '', '', TRUE, FALSE, FALSE, FALSE, 0)").await;
        let mut transaction = test.database.begin().await.unwrap();
        let task = NewTask {
            kind: Kind::ConsumeFile,
            trigger: Trigger::WebUi,
            owner: Some(7),
            input: json!({"filename": "Ärger.PDF", "do": "sleep", "ms": 1500}).as_object().unwrap().clone(),
            private_input: Some("/secret/place".into()),
        };
        let added = add(&mut transaction, &task).await.unwrap();
        transaction.commit().await.unwrap();
        let [record] = &test.records().await[..] else { panic!() };
        assert_eq!((record.id, &record.task_id), (added.id, &added.task_id));
        assert_eq!((record.kind.as_str(), record.trigger_source.as_str()), ("consume_file", "web_ui"));
        assert_eq!(record.status, "pending");
        assert_eq!(record.file_name_fold.as_deref(), Some("ärger.pdf"));
        assert_eq!(record.private_input.as_deref(), Some("/secret/place"));
        assert_eq!((record.attempt, record.owner_id), (1, Some(7)));
        assert!(record.input.starts_with('{') && !record.input.contains("secret"));
        assert!(record.started_at.is_none() && record.result.is_none());

        let server = test.serve(&Script::default(), ONE).await;
        test.wait_for(&["started"]).await;
        assert!(test.records().await[0].wait_seconds.unwrap() >= 0.0);
        test.wait_for(&["success"]).await;
        let record = &test.records().await[0];
        assert_eq!(record.result(), json!({"document_id": 12}));
        assert_eq!(record.document_id, Some(12));
        assert!(record.duration_seconds.unwrap() >= 1.5, "{record:?}");
        assert!(record.finished_at.unwrap() > record.started_at.unwrap());
        server.stop().await;
    }

    async fn a_failed_task_does_not_stop_the_others(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let script = Script::default();
        let server = test.serve(&script, ONE).await;
        test.add("a", json!({"do": "fail"})).await;
        test.add("b", json!({"do": "panic"})).await;
        test.add("c", json!({})).await;
        server.bell.ring();
        test.wait_for(&["failure", "failure", "success"]).await;
        let records = test.records().await;
        assert_eq!(records[0].result(), json!({"error_type": "ConsumerError", "error_message": "a: broken"}));
        assert_eq!(records[0].message_fold.as_deref(), Some("a: broken"));
        assert!(records[1].message().starts_with("b: The task ended because of a defect"));
        // Nothing is repeated.
        assert_eq!(script.journal(), ["start a 1", "start b 1", "start c 1", "end c"]);
        server.stop().await;
    }

    async fn the_work_hears_of_its_own_failures_only(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let script = Script::default();
        let server = test.serve(&script, ONE).await;
        test.add_kind(Kind::TrainClassifier, "job", json!({})).await;
        test.add("import", json!({"do": "fail"})).await;
        server.bell.ring();
        test.wait_for(&["failure", "failure"]).await;
        assert_eq!(test.records().await[0].message(), "a broken job");
        assert_eq!(*script.failures.lock().unwrap(), ["import 1 failure"]);
        server.stop().await;
    }

    async fn the_work_cleans_up_after_each_end_that_the_queue_writes(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let script = Script::default();
        let limits = Limits { time: Duration::from_secs(2), ..ONE };
        let server = test.serve(&script, limits).await;
        test.add("a", json!({"do": "fail"})).await;
        test.add("b", json!({"do": "record"})).await;
        test.add("c", json!({"do": "panic"})).await;
        test.add("d", json!({"do": "obey"})).await;
        test.wait_for(&["failure"; 4]).await;
        server.stop().await;
        // One is for the start. What the work writes itself is its own business.
        assert_eq!(*script.cleanups.lock().unwrap(), 4);
        assert_eq!(*script.failures.lock().unwrap(), ["a 1 failure", "c 1 failure", "d 1 failure"]);
        let records = test.records().await;
        assert_eq!(records[1].message(), "recorded");
        assert_eq!(records[2].result()["error_type"], "InternalError");
        assert_eq!(records[3].result()["error_type"], "TimeLimitExceeded");
    }

    async fn tasks_run_in_their_order_and_the_limit_holds(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let script = Script::default();
        for name in ["a", "b", "c"] {
            test.add(name, json!({"do": "sleep", "ms": 50})).await;
        }
        let server = test.serve(&script, ONE).await;
        test.wait_for(&["success"; 3]).await;
        assert_eq!(script.journal(), ["start a 1", "end a", "start b 1", "end b", "start c 1", "end c"]);
        server.stop().await;

        let script = Script::default();
        for _ in 0..5 {
            test.add("d", json!({"do": "sleep", "ms": 3000})).await;
        }
        let server = test.serve(&script, FOUR).await;
        let mut expected = vec!["success"; 3];
        expected.extend(["started", "started", "started", "started", "pending"]);
        test.wait_for(&expected).await;
        test.wait_for(&["success"; 8]).await;
        server.stop().await;
    }

    async fn two_servers_never_do_the_same_work(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let script = Script::default();
        for number in 0..40 {
            test.add(&number.to_string(), json!({"do": "commit", "ms": 5})).await;
        }
        let servers = [test.serve(&script, FOUR).await, test.serve(&script, FOUR).await];
        test.wait_for(&["success"; 40]).await;
        let mut starts = script.journal();
        starts.retain(|line| line.starts_with("start"));
        starts.sort();
        let mut expected: Vec<_> = (0..40).map(|number| format!("start {number} 1")).collect();
        expected.sort();
        assert_eq!(starts, expected);
        for server in servers {
            server.stop().await;
        }
    }

    async fn a_task_ends_at_the_time_limit(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let script = Script::default();
        let limits = Limits { time: Duration::from_secs(1), ..ONE };
        let server = test.serve(&script, limits).await;
        test.add("a", json!({"do": "obey"})).await;
        // It does not listen, and it must not succeed later.
        test.add("b", json!({"do": "commit", "ms": 3000})).await;
        test.add("c", json!({})).await;
        test.wait_for(&["failure", "failure", "pending"]).await;
        test.wait_for(&["failure", "failure", "success"]).await;
        for record in &test.records().await[..2] {
            let message = record.message();
            assert!(message.contains("longer than the limit of 1 seconds"), "{message}");
        }
        assert_eq!(script.journal(), [
            "start a 1", "stopped a", "start b 1", "succeed b false", "start c 1", "end c",
        ]);
        server.stop().await;
    }

    async fn an_interrupted_import_starts_again_but_only_three_times(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.add("a", json!({"do": "sleep", "ms": FOREVER})).await;
        test.add_kind(Kind::BulkUpdate, "bulk", json!({"do": "sleep", "ms": FOREVER})).await;
        let script = Script::default();
        let two = Limits { at_once: 2, ..ONE };
        test.serve(&script, two).await.vanish_after(&test, &["started", "started"]).await;
        let first = test.records().await;

        test.serve(&script, two).await.vanish_after(&test, &["failure", "failure", "started"]).await;
        let records = test.records().await;
        assert_eq!(records[1].message(), "bulk: The server ended during this task.");
        assert_eq!(records[0].message(), "a: The server ended during this task. The work starts again as a new task.");
        assert!(records[0].finished_at.is_some());
        let (old, new) = (&first[0], &records[2]);
        assert_ne!(old.task_id, new.task_id);
        assert_eq!((&old.input, &old.private_input, old.owner_id), (&new.input, &new.private_input, new.owner_id));
        assert_eq!((&old.file_name_fold, &old.trigger_source), (&new.file_name_fold, &new.trigger_source));
        assert_eq!(new.attempt, 2);

        test.serve(&script, two).await.vanish_after(&test, &["failure", "failure", "failure", "started"]).await;
        let server = test.serve(&script, two).await;
        test.wait_for(&["failure"; 4]).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        test.wait_for(&["failure"; 4]).await;
        assert_eq!(test.records().await[3].message(), "a: The server ended during this task.");
        server.stop().await;
        // An import that starts again has not failed yet.
        assert_eq!(*script.failures.lock().unwrap(), ["bulk 1 failure", "a 3 failure"]);
    }

    /// People stop the server again and again when their share hangs.
    async fn an_attempt_that_read_nothing_does_not_count(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.add("a", json!({"do": "obey", "unread": true})).await;
        let script = Script::default();
        // One that vanishes writes nothing about its end.
        for round in 1..=7 {
            let server = test.serve(&script, ONE).await;
            while script.journal().iter().filter(|line| *line == "start a 1").count() < round {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            match round {
                5 | 6 => server.vanish_after(&test, &["started"]).await,
                _ => server.stop().await,
            }
        }
        let records = test.records().await;
        assert_eq!((records.len(), &*records[0].status, records[0].attempt), (1, "pending", 1));
        assert_eq!((records[0].started_at, &records[0].result), (None, &None));
        assert!(script.failures.lock().unwrap().is_empty());
    }

    async fn a_repeated_import_runs_alone(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.add("a", json!({"do": "sleep", "ms": 1500})).await;
        test.add("b", json!({"do": "sleep", "ms": 1500})).await;
        let script = Script::default();
        test.serve(&script, FOUR).await.vanish_after(&test, &["started", "started"]).await;
        script.journal.lock().unwrap().clear();
        for name in ["c", "d", "e"] {
            test.add(name, json!({"do": "sleep", "ms": 100})).await;
        }
        test.add_kind(Kind::BulkUpdate, "bulk", json!({})).await;
        let servers = [test.serve(&script, FOUR).await, test.serve(&script, FOUR).await];
        test.wait_for(&["failure", "failure", "success", "success", "success", "success", "success", "success"]).await;
        let journal = script.journal();
        // The interrupted ones of the first server go on, because it only
        // looks dead. Their end is not in the records.
        for name in ["a", "b"] {
            let start = journal.iter().position(|line| *line == format!("start {name} 2")).unwrap();
            let next = &journal[start + 1..];
            let end = next.iter().position(|line| *line == format!("end {name}")).unwrap();
            let others: Vec<_> = next[..end].iter().filter(|line| line.starts_with("start") && !line.contains("bulk")).collect();
            assert!(others.is_empty(), "{journal:?}");
        }
        for server in servers {
            server.stop().await;
        }
    }

    async fn a_server_that_only_looks_dead_cannot_succeed(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.add("a", json!({"do": "commit", "ms": 15000})).await;
        let script = Script::default();
        let first = test.serve(&script, ONE).await;
        script.journal_with(1).await;
        first.vanish().await;
        let server = test.serve(&script, ONE).await;
        test.wait_for(&["failure", "started"]).await;
        test.wait_for(&["failure", "success"]).await;
        assert_eq!(script.journal(), [
            "start a 1", "start a 2", "succeed a false", "succeed a true",
        ]);
        server.stop().await;
    }

    async fn the_tasks_of_a_living_server_stay(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.add("a", json!({"do": "sleep", "ms": 9000})).await;
        let script = Script::default();
        let one = test.serve(&script, ONE).await;
        test.wait_for(&["started"]).await;
        let two = test.serve(&script, ONE).await;
        test.wait_for(&["success"]).await;
        assert_eq!(script.journal(), ["start a 1", "end a"]);
        one.stop().await;
        two.stop().await;
    }

    async fn a_task_survives_a_short_loss_of_all_connections(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.add("a", json!({"do": "sleep", "ms": 9000})).await;
        let script = Script::default();
        let servers = [test.serve(&script, ONE).await, test.serve(&script, ONE).await];
        test.wait_for(&["started"]).await;
        break_connections(&test.raw).await;
        test.wait_for(&["success"]).await;
        assert_eq!(script.journal(), ["start a 1", "end a"]);
        for server in servers {
            server.stop().await;
        }
    }

    async fn a_server_without_the_database_stops_before_another_one_starts(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let Some(relay) = Relay::start(&test.raw.settings).await else {
            // Nothing can come between a process and its SQLite file.
            return;
        };
        test.add("a", json!({"do": "obey"})).await;
        test.add_kind(Kind::BulkUpdate, "bulk", json!({"do": "obey"})).await;
        let script = Script::default();
        let two = Limits { at_once: 2, ..ONE };
        let database = Database::connect(&relay.settings).await.unwrap();
        let cut_off = test.serve_with(database, &script, two).await;
        script.journal_with(2).await;
        let other = test.serve(&script, two).await;
        relay.cut();
        test.wait_for(&["failure", "failure", "started"]).await;
        let mut journal = script.journal_with(5).await;
        journal[..2].sort();
        journal[2..4].sort();
        assert_eq!(journal, ["start a 1", "start bulk 1", "stopped a", "stopped bulk", "start a 2"]);
        assert!(test.records().await[0].message().starts_with("a: The server ended"));
        cut_off.vanish().await;
        other.vanish().await;
    }

    async fn a_server_that_loses_the_database_starts_its_imports_again(raw: TestDatabase) {
        let test = Test::new(raw).await;
        let Some(relay) = Relay::start(&test.raw.settings).await else { return };
        test.add("a", json!({"do": "obey"})).await;
        let script = Script::default();
        let database = Database::connect(&relay.settings).await.unwrap();
        let server = test.serve_with(database, &script, ONE).await;
        script.journal_with(1).await;
        relay.cut();
        script.journal_with(2).await;
        relay.open();
        test.wait_for(&["failure", "started"]).await;
        assert_eq!(script.journal_with(3).await, ["start a 1", "stopped a", "start a 2"]);
        let records = test.records().await;
        assert_eq!(records[0].message(), "a: The server lost its connection to the database during this \
            task. The work starts again as a new task.");
        assert_eq!(records[1].attempt, 2);
        server.stop().await;
    }

    async fn a_claim_without_an_answer_is_not_forgotten(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.add("a", json!({"do": "sleep", "ms": 8000})).await;
        test.add("b", json!({})).await;
        let script = Script::default();
        let server = test.serve(&script, ONE).await;
        test.wait_for(&["started", "pending"]).await;
        // The state after a claim whose commit lost its connection.
        test.raw.run_sql("UPDATE depaper_tasks SET status = 'started', started_at = created_at, \
            claimed_by = (SELECT claimed_by FROM (SELECT claimed_by FROM depaper_tasks) AS tasks \
            WHERE claimed_by IS NOT NULL) WHERE status = 'pending'").await;
        test.wait_for(&["started", "success"]).await;
        test.wait_for(&["success", "success"]).await;
        assert_eq!(script.journal(), ["start a 1", "start b 1", "end b", "end a"]);
        server.stop().await;
    }

    async fn the_end_of_the_server_waits_a_little(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.add("a", json!({"do": "sleep", "ms": 1000})).await;
        test.add("b", json!({})).await;
        let server = test.serve(&Script::default(), ONE).await;
        test.wait_for(&["started", "pending"]).await;
        server.stop().await;
        test.wait_for(&["success", "pending"]).await;
    }

    async fn the_end_of_the_server_closes_what_does_not_end(raw: TestDatabase) {
        let test = Test::new(raw).await;
        test.add("a", json!({"do": "obey"})).await;
        test.add_kind(Kind::BulkUpdate, "bulk", json!({"do": "obey"})).await;
        let script = Script::default();
        let server = test.serve(&script, Limits { at_once: 2, ..ONE }).await;
        test.wait_for(&["started", "started"]).await;
        server.stop().await;
        test.wait_for(&["failure", "failure", "pending"]).await;
        assert_eq!(test.records().await[2].attempt, 2);
    }
}

/// Stands between a server and its database, and can cut the connections.
struct Relay {
    settings: DatabaseSettings,
    is_open: watch::Sender<bool>,
}

impl Relay {
    async fn start(settings: &DatabaseSettings) -> Option<Self> {
        let mut settings = settings.clone();
        let (DatabaseSettings::Postgres(server) | DatabaseSettings::MariaDb(server)) =
            &mut settings
        else {
            return None;
        };
        let target = (server.host.clone(), server.port);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        server.host = "127.0.0.1".into();
        server.port = listener.local_addr().unwrap().port();
        let (is_open, open) = watch::channel(true);
        tokio::spawn(async move {
            loop {
                let (mut near, _) = listener.accept().await.unwrap();
                let (target, mut open) = (target.clone(), open.clone());
                if *open.borrow() {
                    tokio::spawn(async move {
                        let mut far = TcpStream::connect(target).await.unwrap();
                        tokio::select! {
                            _ = copy_bidirectional(&mut near, &mut far) => {}
                            _ = open.wait_for(|open| !open) => {}
                        }
                    });
                }
            }
        });
        Some(Self { settings, is_open })
    }

    fn cut(&self) {
        self.is_open.send_replace(false);
    }

    fn open(&self) {
        self.is_open.send_replace(true);
    }
}

impl Server {
    async fn vanish_after(self, test: &Test, states: &[&str]) {
        test.wait_for(states).await;
        self.vanish().await;
    }
}

async fn break_connections(database: &TestDatabase) {
    let statement = match &database.settings {
        DatabaseSettings::Sqlite { .. } => return,
        DatabaseSettings::Postgres(_) => {
            "SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
             WHERE datname = current_database() AND pid <> pg_backend_pid()"
        }
        DatabaseSettings::MariaDb(server) => &format!("KILL CONNECTION USER {}", server.name),
    };
    database.run_sql(statement).await;
}
