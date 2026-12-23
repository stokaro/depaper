//! What a client gets when a change has no space on the disk.

mod common;

use std::env;
use std::fs;
use std::io::Write;

use common::{Answer, Server, TestDatabase, User};
use depaper_database::{DatabaseSettings, System};
use serde_json::json;

const CORRESPONDENTS: &str = "/api/correspondents/";
const EDITOR: [&str; 2] = ["view_correspondent", "add_correspondent"];

async fn create(user: &User<'_>, name: &str) -> Answer {
    user.send("POST", CORRESPONDENTS, json!({ "name": name }))
        .await
}

fn has_no_space(answer: &Answer) {
    answer.refused(507);
    let text = "The server has no space left for this change.";
    assert_eq!(answer.json, json!({ "detail": text }));
}

#[tokio::test]
#[ignore = "needs a small disk, run `cargo xtask check --databases`"]
async fn a_change_on_a_full_disk_is_not_a_defect_of_the_server() {
    let disk = env::temp_dir().join("depaper-test-disks/small");
    assert!(disk.exists(), "run tools/test-disks.sh mount");
    let mut test = TestDatabase::create(System::Sqlite).await;
    test.directory = tempfile::tempdir_in(disk).unwrap();
    test.settings = DatabaseSettings::sqlite(test.directory.path().join("depaper.sqlite3"));
    let filler = test.directory.path().join("filler");
    let server = Server::new(test).await;
    let anna = server.user("anna", &EDITOR).await;

    let mut file = fs::File::create(&filler).unwrap();
    while file.write_all(&[0; 4096]).is_ok() {}
    drop(file);
    // SQLite has some space in its files.
    let mut stored = 0;
    let refused = loop {
        let answer = create(&anna, &format!("{stored:0100}")).await;
        if answer.status != 201 {
            break answer;
        }
        stored += 1;
        assert!(stored < 5000, "the disk is not full");
    };
    has_no_space(&refused);
    assert_eq!(
        anna.get(CORRESPONDENTS).await.ok()["count"],
        stored,
        "a read works, and the refused change is not there"
    );
    fs::remove_file(filler).unwrap();
    assert_eq!(create(&anna, "after").await.status, 201);
}

/// The database of a server is on another disk, so a trigger gives the error
/// that the server gives when this disk is full.
async fn a_server_without_space(system: System, trigger: &str) {
    let server = Server::new(TestDatabase::create(system).await).await;
    let anna = server.user("anna", &EDITOR).await;
    server.test.sql(trigger).await;
    has_no_space(&create(&anna, "a").await);
    assert_eq!(anna.get(CORRESPONDENTS).await.ok()["count"], 0);
}

#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn a_full_disk_of_postgres() {
    let trigger = "CREATE FUNCTION is_full() RETURNS trigger LANGUAGE plpgsql AS \
                   'BEGIN RAISE EXCEPTION USING ERRCODE = ''53100''; END'; \
                   CREATE TRIGGER is_full BEFORE INSERT ON depaper_correspondents \
                   FOR EACH ROW EXECUTE FUNCTION is_full()";
    a_server_without_space(System::Postgres, trigger).await;
}

#[tokio::test]
#[ignore = "needs MariaDB, run `cargo xtask check --databases`"]
async fn a_full_disk_of_mariadb() {
    let trigger = "CREATE TRIGGER is_full BEFORE INSERT ON depaper_correspondents \
                   FOR EACH ROW SIGNAL SQLSTATE 'HY000' SET MYSQL_ERRNO = 1114, \
                   MESSAGE_TEXT = 'The table is full'";
    a_server_without_space(System::MariaDb, trigger).await;
}
