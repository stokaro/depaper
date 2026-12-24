//! Regular jobs run at the times of their schedules, and each run happens once.

#[path = "../../database/tests/common/mod.rs"]
mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{TestDatabase, prepare, ptah};
use depaper_database::Database;
use depaper_database::sea_query::{Alias, Order, Query};
use depaper_tasks::{
    Bell, Failure, Jobs, Kind, Limits, NewTask, Outcome, Patience, Queue, Running, Schedule,
    Trigger, Work, add,
};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Map, Value, json};
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;

const LIMITS: Limits = Limits {
    at_once: 1,
    time: Duration::from_mins(5),
    patience: Patience {
        own_lock: Duration::from_secs(5),
        other_lock: Duration::from_secs(7),
        stop: Duration::from_secs(3),
    },
};

/// An import that ends when the test says so.
struct Import(watch::Receiver<bool>);

impl Work for Import {
    fn kinds(&self) -> &[Kind] {
        &[Kind::ConsumeFile]
    }

    async fn run(&self, _: Running) -> Result<Outcome, Failure> {
        self.0.clone().wait_for(|may_end| *may_end).await.unwrap();
        Ok(Outcome::default())
    }
}

struct Test {
    database: Database,
    clock: Arc<Mutex<Timestamp>>,
    /// What the jobs did, with the time on the clock.
    journal: Arc<Mutex<Vec<String>>>,
    imports: watch::Sender<bool>,
    _raw: TestDatabase,
}

#[derive(Debug, PartialEq, sqlx::FromRow)]
struct Record {
    kind: String,
    trigger_source: String,
    status: String,
    finished_at: Option<i64>,
    result: Option<String>,
    owner_id: Option<i64>,
}

struct Server {
    stop: oneshot::Sender<()>,
    end: JoinHandle<()>,
    bell: Bell,
}

impl Server {
    async fn stop(self) {
        self.stop.send(()).unwrap();
        self.end.await.unwrap();
    }
}

impl Test {
    async fn new(raw: TestDatabase, time: &str) -> Self {
        Self {
            database: prepare(&raw.settings, &ptah().await, "0").await.unwrap(),
            clock: Arc::new(Mutex::new(time.parse().unwrap())),
            journal: Arc::default(),
            imports: watch::channel(true).0,
            _raw: raw,
        }
    }

    fn jobs(&self) -> Jobs {
        self.jobs_in("UTC")
    }

    fn jobs_in(&self, zone: &str) -> Jobs {
        let clock = self.clock.clone();
        Jobs::new(TimeZone::get(zone).unwrap()).with_clock(move || *clock.lock().unwrap())
    }

    /// Writes the name and the time on the clock into the journal.
    fn note(&self, name: &'static str) -> impl Fn() + Send + Sync + Clone + use<> {
        let (clock, journal) = (self.clock.clone(), self.journal.clone());
        move || {
            let time = *clock.lock().unwrap();
            journal.lock().unwrap().push(format!("{name} {time}"));
        }
    }

    /// With a job that learns and has a record.
    fn learning(&self, jobs: Jobs, schedule: &str) -> Jobs {
        let note = self.note("learn");
        jobs.with(
            Kind::TrainClassifier,
            schedule.parse().unwrap(),
            move |_| {
                note();
                async { Ok(Outcome::default()) }
            },
        )
    }

    /// With a job that has no record.
    fn cleaning(&self, jobs: Jobs, schedule: &str) -> Jobs {
        let note = self.note("clean");
        jobs.with_silent("cleaning", schedule.parse().unwrap(), move || {
            note();
            async {}
        })
    }

    async fn serve(&self, jobs: Jobs) -> Server {
        let bell = Bell::default();
        let import = Import(self.imports.subscribe());
        let queue = Queue::open(self.database.clone(), import, jobs, LIMITS, bell.clone());
        let queue = queue.await.unwrap();
        let (stop, stopped) = oneshot::channel();
        let run = queue.run(async { stopped.await.unwrap() });
        let end = tokio::spawn(run);
        Server { stop, end, bell }
    }

    async fn add(&self, kind: Kind, trigger: Trigger) {
        let task = NewTask {
            kind,
            trigger,
            owner: None,
            input: Map::new(),
            private_input: None,
        };
        let mut transaction = self.database.begin().await.unwrap();
        add(&mut transaction, &task).await.unwrap();
        transaction.commit().await.unwrap();
    }

    /// Sets the clock, and waits until this server has looked at it.
    async fn at(&self, server: &Server, time: &str) {
        *self.clock.lock().unwrap() = time.parse().unwrap();
        self.look(server).await;
    }

    /// The queue looks at the clock before it starts a task. So all that is due
    /// has begun when a new import has ended.
    async fn look(&self, server: &Server) {
        self.add(Kind::ConsumeFile, Trigger::ApiUpload).await;
        server.bell.ring();
        self.wait_for(|records| {
            let mut statuses = records.iter().map(|record| record.status.as_str());
            statuses.all(|status| ["success", "revoked"].contains(&status))
        })
        .await;
    }

    async fn wait_for(&self, is_ready: impl Fn(&[Record]) -> bool) {
        let start = std::time::Instant::now();
        loop {
            let records = self.records(None).await;
            if is_ready(&records) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "{records:?}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn records(&self, kind: Option<Kind>) -> Vec<Record> {
        let columns = [
            "kind",
            "trigger_source",
            "status",
            "finished_at",
            "result",
            "owner_id",
        ];
        let records = Query::select()
            .columns(columns.map(Alias::new))
            .from(Alias::new("depaper_tasks"))
            .order_by(Alias::new("id"), Order::Asc)
            .take();
        let mut connection = self.database.connection().await.unwrap();
        let mut records: Vec<Record> = connection.fetch_all(&records).await.unwrap();
        records.retain(|record| kind.is_none_or(|kind| record.kind == kind.name()));
        records
    }

    /// The journal since the last call.
    fn journal(&self) -> Vec<String> {
        let mut journal = std::mem::take(&mut *self.journal.lock().unwrap());
        journal.sort();
        journal
    }
}

on_every_system! {
    async fn a_job_runs_at_its_times(raw: TestDatabase) {
        let test = Test::new(raw, "2026-12-24T10:00:30Z").await;
        let jobs = test.cleaning(test.jobs(), "*/20 * * * *");
        let server = test.serve(test.learning(jobs, "*/10 * * * *")).await;
        for time in ["10:00:59", "10:09:59", "10:10:00", "10:10:59", "10:19:59", "10:20:01"] {
            test.at(&server, &format!("2026-12-24T{time}Z")).await;
        }
        assert_eq!(test.journal(), [
            "clean 2026-12-24T10:20:01Z", "learn 2026-12-24T10:10:00Z", "learn 2026-12-24T10:20:01Z",
        ]);
        let records = test.records(Some(Kind::TrainClassifier)).await;
        assert_eq!(records.len(), 2);
        for record in records {
            assert_eq!((record.trigger_source.as_str(), record.status.as_str()), ("scheduled", "success"));
            assert_eq!(record.owner_id, None);
        }
        server.stop().await;
    }

    async fn missed_runs_are_made_up_once(raw: TestDatabase) {
        let test = Test::new(raw, "2026-12-24T10:00:30Z").await;
        let jobs = || test.learning(test.cleaning(test.jobs(), "*/10 * * * *"), "*/10 * * * *");
        let server = test.serve(jobs()).await;
        test.look(&server).await;
        server.stop().await;
        assert!(test.journal().is_empty());

        *test.clock.lock().unwrap() = "2026-12-24T11:05:00Z".parse().unwrap();
        let server = test.serve(jobs()).await;
        test.look(&server).await;
        assert_eq!(test.journal(), ["clean 2026-12-24T11:05:00Z", "learn 2026-12-24T11:05:00Z"]);
        test.at(&server, "2026-12-24T11:09:00Z").await;
        assert!(test.journal().is_empty());
        test.at(&server, "2026-12-24T11:10:00Z").await;
        assert_eq!(test.journal(), ["clean 2026-12-24T11:10:00Z", "learn 2026-12-24T11:10:00Z"]);
        server.stop().await;
    }

    async fn two_servers_do_each_run_once(raw: TestDatabase) {
        let test = Test::new(raw, "2026-12-24T10:00:30Z").await;
        let jobs = || test.learning(test.cleaning(test.jobs(), "* * * * *"), "* * * * *");
        let servers = [test.serve(jobs()).await, test.serve(jobs()).await];
        test.look(&servers[0]).await;
        test.look(&servers[1]).await;
        for _ in 0..10 {
            *test.clock.lock().unwrap() += SignedDuration::from_mins(1);
            // Both look at the same moment.
            for server in &servers {
                server.bell.ring();
            }
            test.look(&servers[0]).await;
            test.look(&servers[1]).await;
        }
        let expected = ["clean", "learn"].map(|name| {
            (1..=10).map(move |minute| format!("{name} 2026-12-24T10:{minute:02}:30Z"))
        });
        assert_eq!(test.journal(), expected.into_iter().flatten().collect::<Vec<_>>());
        for server in servers {
            server.stop().await;
        }
    }

    async fn a_run_that_still_waits_is_dropped_when_the_next_one_is_due(raw: TestDatabase) {
        let test = Test::new(raw, "2026-12-24T10:00:30Z").await;
        let server = test.serve(test.learning(test.jobs(), "*/10 * * * *")).await;
        test.look(&server).await;
        test.imports.send_replace(false);
        test.add(Kind::ConsumeFile, Trigger::ApiUpload).await;
        test.add(Kind::TrainClassifier, Trigger::Manual).await;
        for dropped in 0..3 {
            *test.clock.lock().unwrap() += SignedDuration::from_mins(10);
            server.bell.ring();
            // The first one is the run of the user.
            let mut expected = vec!["pending"];
            expected.resize(1 + dropped, "revoked");
            expected.push("pending");
            test.wait_for(|records| {
                let jobs = records.iter().filter(|record| record.kind == "train_classifier");
                jobs.map(|record| record.status.as_str()).eq(expected.iter().copied())
            }).await;
        }
        test.imports.send_replace(true);
        test.look(&server).await;
        assert_eq!(test.journal(), ["learn 2026-12-24T10:30:30Z"; 2]);
        let records = test.records(Some(Kind::TrainClassifier)).await;
        assert!(records[1].finished_at.is_some());
        let result: Value = serde_json::from_str(records[1].result.as_deref().unwrap()).unwrap();
        assert_eq!(result, json!({"reason": "This run did not start before the next one was due."}));
        server.stop().await;
    }

    async fn a_job_without_a_schedule_runs_only_by_hand(raw: TestDatabase) {
        let test = Test::new(raw, "2026-12-24T10:00:30Z").await;
        let server = test.serve(test.learning(test.jobs(), "0 * * * *")).await;
        test.look(&server).await;
        server.stop().await;

        let server = test.serve(test.learning(test.jobs(), "disable")).await;
        test.at(&server, "2026-12-25T10:00:30Z").await;
        assert!(test.journal().is_empty());
        test.add(Kind::TrainClassifier, Trigger::Manual).await;
        test.look(&server).await;
        assert_eq!(test.journal(), ["learn 2026-12-25T10:00:30Z"]);
        server.stop().await;

        // Nothing was missed meanwhile.
        let server = test.serve(test.learning(test.jobs(), "0 * * * *")).await;
        test.look(&server).await;
        assert!(test.journal().is_empty());
        test.at(&server, "2026-12-25T11:00:00Z").await;
        assert_eq!(test.journal(), ["learn 2026-12-25T11:00:00Z"]);
        server.stop().await;
    }

    async fn the_schedule_is_in_the_time_zone(raw: TestDatabase) {
        let test = Test::new(raw, "2026-12-23T12:00:00Z").await;
        let jobs = test.learning(test.jobs_in("Asia/Tokyo"), "0 9 * * *");
        let server = test.serve(jobs).await;
        for time in ["2026-12-23T12:00:00Z", "2026-12-23T23:59:59Z", "2026-12-24T00:00:00Z"] {
            test.at(&server, time).await;
        }
        assert_eq!(test.journal(), ["learn 2026-12-24T00:00:00Z"]);
        server.stop().await;
    }

    async fn a_defect_and_a_wrong_clock_do_not_stop_a_job(raw: TestDatabase) {
        let test = Test::new(raw, "2040-01-01T00:00:30Z").await;
        let note = test.note("clean");
        let jobs = test.jobs().with_silent("cleaning", "*/10 * * * *".parse::<Schedule>().unwrap(), move || {
            note();
            async { panic!("a defect") }
        });
        let server = test.serve(jobs).await;
        test.look(&server).await;
        for time in ["10:00:30", "10:10:30", "10:20:30"] {
            test.at(&server, &format!("2026-12-24T{time}Z")).await;
        }
        assert_eq!(test.journal(), ["clean 2026-12-24T10:10:30Z", "clean 2026-12-24T10:20:30Z"]);
        server.stop().await;
    }
}
