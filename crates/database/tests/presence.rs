//! Each process can see whether the others are running.

mod common;

use common::{TestDatabase, prepare, ptah};
use depaper_database::{Database, Presence, Purpose, System};
use uuid::Uuid;

/// Ends the connections of all processes, or removes their lock files.
async fn disturb(database: &TestDatabase, presence: &Presence) {
    match database.settings.system() {
        System::Sqlite => {
            let name = format!("depaper.process-{}", presence.id());
            std::fs::remove_file(database.directory.path().join(name)).unwrap();
        }
        System::Postgres | System::MariaDb => database.end_connections().await,
    }
}

on_every_system! {
    async fn a_process_is_there_until_it_ends(test: TestDatabase) {
        let database = Database::connect(&test.settings).await.unwrap();
        let mut one = Presence::announce(&database).await.unwrap();
        let two = Presence::announce(&database).await.unwrap();
        one.keep().await.unwrap();
        assert!(!Presence::is_gone(&database, one.id()).await.unwrap());
        assert!(!Presence::is_gone(&database, two.id()).await.unwrap());
        assert!(Presence::is_gone(&database, Uuid::new_v4()).await.unwrap());

        let id = one.id();
        drop(one);
        // A server can need a moment until it sees the end of a connection.
        for _ in 0..100 {
            if Presence::is_gone(&database, id).await.unwrap() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(Presence::is_gone(&database, id).await.unwrap());
    }

    async fn only_one_process_does_a_work(raw: TestDatabase) {
        let database = prepare(&raw.settings, &ptah().await, "0").await.unwrap();
        let other = Database::connect(&raw.settings).await.unwrap();
        let (end, ended) = tokio::sync::oneshot::channel();
        let first = tokio::spawn(async move {
            Presence::alone(&database, Purpose(1, 2), async { ended.await.unwrap() }).await.unwrap()
        });
        // Until the first one works.
        let start = std::time::Instant::now();
        while Presence::alone(&other, Purpose(1, 2), async {}).await.unwrap().is_some() {
            assert!(start.elapsed() < std::time::Duration::from_secs(30));
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        // It has to say more than once that it is there.
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        assert_eq!(Presence::alone(&other, Purpose(1, 2), async { 7 }).await.unwrap(), None);
        assert!(Presence::is_in_work(&other, Purpose(1, 2)).await.unwrap());
        for free in [Purpose(2, 2), Purpose(1, 3), Purpose(1, 0), Purpose(3, 0)] {
            assert!(!Presence::is_in_work(&other, free).await.unwrap(), "{free:?}");
            assert_eq!(Presence::alone(&other, free, async { 7 }).await.unwrap(), Some(7));
        }
        end.send(3).unwrap();
        assert_eq!(first.await.unwrap(), Some(3));
        // A server can need a moment until it sees the end of a connection.
        while Presence::alone(&other, Purpose(1, 2), async {}).await.unwrap().is_none() {
            assert!(start.elapsed() < std::time::Duration::from_secs(60));
        }
    }

    async fn a_lost_lock_comes_back(test: TestDatabase) {
        let database = Database::connect(&test.settings).await.unwrap();
        let mut one = Presence::announce(&database).await.unwrap();
        disturb(&test, &one).await;
        assert!(Presence::is_gone(&database, one.id()).await.unwrap());
        one.keep().await.unwrap();
        assert!(!Presence::is_gone(&database, one.id()).await.unwrap());
    }

    async fn many_processes_can_look_at_the_same_time(test: TestDatabase) {
        let database = Database::connect(&test.settings).await.unwrap();
        let other = Presence::announce(&database).await.unwrap();
        let (running, gone) = (other.id(), Uuid::new_v4());
        let looks = (0..8).map(|_| {
            let database = database.clone();
            tokio::spawn(async move {
                for _ in 0..20 {
                    let mut own = Presence::announce(&database).await.unwrap();
                    assert!(Presence::is_gone(&database, gone).await.unwrap());
                    own.keep().await.unwrap();
                    assert!(!Presence::is_gone(&database, running).await.unwrap());
                }
            })
        });
        for look in looks.collect::<Vec<_>>() {
            look.await.unwrap();
        }
    }
}

#[tokio::test]
async fn lock_files_of_ended_processes_disappear() {
    let test = TestDatabase::create(System::Sqlite).await;
    let database = Database::connect(&test.settings).await.unwrap();
    let files = || {
        let names = std::fs::read_dir(test.directory.path()).unwrap();
        let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        names
            .filter(|name| name.contains("process"))
            .collect::<Vec<_>>()
    };
    let first = Presence::announce(&database).await.unwrap();
    assert_eq!(files().len(), 1);
    drop(first);
    assert_eq!(files(), [""; 0]);
    // Two processes that were killed.
    for _ in 0..2 {
        let name = format!("depaper.process-{}", Uuid::new_v4());
        std::fs::write(test.directory.path().join(name), "").unwrap();
    }
    let last = Presence::announce(&database).await.unwrap();
    assert_eq!(files(), [format!("depaper.process-{}", last.id())]);
}
