//! Each process can see whether the others are running.

mod common;

use common::TestDatabase;
use depaper_database::{Database, Presence, System};
use uuid::Uuid;

/// Ends the connections of all processes, or removes their lock files.
async fn disturb(database: &TestDatabase, presence: &Presence) {
    match database.settings.system() {
        System::Sqlite => {
            let name = format!("depaper.process-{}", presence.id());
            std::fs::remove_file(database.directory.path().join(name)).unwrap();
        }
        System::Postgres => {
            database
                .run_sql(
                    "SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
                     WHERE datname = current_database() AND pid <> pg_backend_pid()",
                )
                .await;
        }
        System::MariaDb => {
            let depaper_database::DatabaseSettings::MariaDb(server) = &database.settings else {
                unreachable!();
            };
            let kill = format!("KILL CONNECTION USER {}", server.name);
            database.run_sql(&kill).await;
        }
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
