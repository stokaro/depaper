//! The program on an existing installation of paperless-ngx v3.6.3.

#[path = "../../../crates/takeover/tests/common/mod.rs"]
mod common;

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::{Installation, ptah_program};
use depaper_database::{DatabaseSettings, System};

fn program(old: &Installation, arguments: &[&str]) -> Command {
    let places = &old.places;
    let mut program = Command::new(env!("CARGO_BIN_EXE_depaper"));
    program
        .args(arguments)
        .env_clear()
        .env("DEPAPER_PTAH", ptah_program())
        .env("PAPERLESS_DATA_DIR", &places.data_directory)
        .env("PAPERLESS_MEDIA_ROOT", &places.media_directory);
    if let DatabaseSettings::Postgres(server) = &places.database {
        program
            .env("PAPERLESS_DBHOST", &server.host)
            .env("PAPERLESS_DBPORT", server.port.to_string())
            .env("PAPERLESS_DBNAME", &server.name)
            .env("PAPERLESS_DBUSER", &server.user)
            .env("PAPERLESS_DBPASS", server.password.expose());
    }
    program
}

fn log(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

on_both_systems! {
    async fn a_killed_takeover_ends_with_the_next_start(old: Installation) {
        let before = old.old_content().await;
        let output = program(&old, &["migrate"]).output().unwrap();
        let text = log(&output);
        assert!(output.status.success(), "{text}");
        assert!(text.contains("documents 7,") && text.contains("notes 3,"), "{text}");
        let complete = old.content().await;

        // The first run also applied the migrations, so a second one is measured.
        let begin_again = "UPDATE depaper_installation SET takeover = 'started'";
        old.test.run_sql(begin_again).await;
        let start = Instant::now();
        assert!(program(&old, &["migrate"]).output().unwrap().status.success());
        let mut whole = start.elapsed();

        let mut killed = 0;
        for step in 1..=12 {
            old.test.run_sql(begin_again).await;
            let start = Instant::now();
            let mut process = program(&old, &["migrate"]).stderr(Stdio::null()).spawn().unwrap();
            let status = loop {
                if let Some(status) = process.try_wait().unwrap() {
                    break status;
                }
                if start.elapsed() > whole * step / 13 {
                    process.kill().unwrap();
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            };
            if status.success() {
                // The computer has less to do now.
                whole = start.elapsed();
            } else {
                killed += 1;
            }
        }
        assert!(killed > 3, "{killed}");
        // The last kill can leave the mark of the beginning.
        let output = program(&old, &["migrate"]).output().unwrap();
        assert!(output.status.success(), "{}", log(&output));
        assert!(old.content().await == complete, "the result is another one");
        assert!(old.old_content().await == before, "the old tables have changed");
    }
}

#[tokio::test]
async fn the_commands_decide_between_two_archives() {
    let old = Installation::empty(System::Sqlite).await;
    let run = |arguments: &[&str]| {
        let output = program(&old, arguments).output().unwrap();
        (output.status.success(), log(&output))
    };
    assert!(run(&["migrate"]).0);
    old.add_old_database().await;
    let (started, text) = run(&["migrate"]);
    assert!(
        !started && text.contains("depaper old-database ignore"),
        "{text}"
    );

    let (done, text) = run(&["old-database", "take-over"]);
    assert!(!done && text.contains("--delete-depaper-data"), "{text}");
    assert!(run(&["old-database", "ignore"]).0);
    assert!(run(&["migrate"]).0);
    assert_eq!(old.content().await, [""; 0]);

    assert!(run(&["old-database", "take-over", "--delete-depaper-data"]).0);
    assert!(run(&["migrate"]).0);
    assert_eq!(old.rows("id", "depaper_documents").await.len(), 7);
}
