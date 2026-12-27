//! The look at the system that the status page and other programs share (#81).

mod common;
#[path = "common/many.rs"]
mod many;

use std::time::Duration;

use common::{Test, TestDatabase};
use depaper_core::{FolderName, Health, SystemWatch, TaskKind};
use depaper_database::System;
use depaper_texts::Text;

/// A program with a short time limit must not make the folders look silent for everybody.
#[tokio::test]
async fn a_reader_who_leaves_takes_nothing_away() {
    let test = Test::new(TestDatabase::create(System::Sqlite).await).await;
    let folder = tempfile::tempdir().unwrap();
    let imports = many::imports(&test, folder.path());
    for round in 0..50 {
        let folders = [(FolderName::Data, folder.path().to_owned())];
        let watch = SystemWatch::new(imports.clone(), None, Vec::new(), false, folders);
        // Poll once, then drop the first request before the spawned look can run.
        tokio::select! {
            biased;
            _ = watch.status() => panic!("a new look must wait for its worker"),
            () = std::future::ready(()) => {}
        }
        let status = watch.status().await;
        assert!(status.folders[0].space.is_some(), "{round}: {status:?}");
    }
}

/// Whoever reads the status must know whether the database is away or only slow.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_slow_question_does_not_make_the_database_look_away_postgres() {
    let test = Test::new(TestDatabase::create(System::Postgres).await).await;
    let folder = tempfile::tempdir().unwrap();
    let imports = many::imports(&test, folder.path());
    let jobs = vec![TaskKind::TrainClassifier];
    let missing = [(FolderName::Consumption, folder.path().join("missing"))];
    let other = SystemWatch::new(imports.clone(), None, Vec::new(), false, missing);
    let watch = SystemWatch::new(imports, None, jobs, false, []);
    // Nobody can read the tasks meanwhile.
    let lock =
        "BEGIN; LOCK TABLE depaper_tasks IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(5); COMMIT";
    let look = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        tokio::join!(watch.status(), other.status())
    };
    let ((), (status, absent)) = tokio::join!(test.sql(lock), look);
    assert_eq!(status.mails.health, Health::Off(Text::StatusNoSchedule));
    assert_eq!(
        absent.imports.health,
        Health::Broken(Text::StatusConsumptionAway)
    );
    assert_eq!(status.database, Health::Good);
    let unknown = Health::Warning(Text::StatusNotKnown);
    assert_eq!(
        (&status.training.health, &status.imports.health),
        (&unknown, &unknown)
    );
    // One look counts for five seconds.
    tokio::time::sleep(Duration::from_secs(5)).await;
    let status = watch.status().await;
    let never = Health::Warning(Text::StatusNoTraining);
    assert_eq!(
        (&status.training.health, &status.imports.health),
        (&never, &Health::Good)
    );
}
