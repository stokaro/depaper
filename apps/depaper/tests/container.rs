//! What the image calls. image/test.sh has the tests that need root and a
//! container.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod program;

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::process::{Command, Output};

use common::TestDatabase;
use depaper_database::System;
use program::{Server, program};

fn run(program: &mut Command) -> (Option<i32>, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = program.output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (status.code(), text(stdout), text(stderr))
}

#[tokio::test]
async fn the_health_check_asks_the_server_on_its_port() {
    let test = TestDatabase::create(System::Sqlite).await;
    // Another program could take a port that the test looks for before. The
    // server chooses one, and the check gets it with the other settings.
    let mut serve = program("serve", &test.settings);
    let mut server = Server::run(serve.env("PAPERLESS_FORCE_SCRIPT_NAME", "/archive"));
    let address = server.wait_for("listening on ");
    let port = address.rsplit(':').next().unwrap();
    let mut check = program("health", &test.settings);
    check.env("PAPERLESS_FORCE_SCRIPT_NAME", "/archive");
    for host in ["127.0.0.1", "0.0.0.0", "::"] {
        let check = check
            .env("PAPERLESS_PORT", port)
            .env("PAPERLESS_BIND_ADDR", host);
        assert_eq!(run(check), (Some(0), String::new(), String::new()));
    }

    server.signal("-TERM");
    assert!(server.wait_for_end().success());
    let (code, _, log) = run(&mut check);
    assert_eq!(code, Some(1));
    assert!(log.contains("no server listens on 127.0.0.1:"), "{log}");
}

#[test]
fn the_user_of_the_container_has_the_ids_of_the_settings() {
    let mut user = Command::new(env!("CARGO_BIN_EXE_depaper"));
    user.arg("container-user").env_clear();
    assert_eq!(run(&mut user).1, "1000:1000\n");
    user.env("USERMAP_UID", "1234").env("PAPERLESS_TYPO", "x");
    // The log of the server has the warning about the spelling mistake.
    let expected = (Some(0), "1234:1000\n".into(), String::new());
    assert_eq!(run(&mut user), expected);
    let (code, _, log) = run(user.env("USERMAP_GID", "users"));
    assert_eq!(code, Some(1));
    assert!(log.contains("USERMAP_GID is \"users\""), "{log}");
}

#[test]
fn missing_folders_are_created() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let mut prepare = Command::new(env!("CARGO_BIN_EXE_depaper"));
    prepare.arg("prepare-folders").env_clear();
    let folders = [
        ("PAPERLESS_DATA_DIR", "deep/data"),
        ("PAPERLESS_MEDIA_ROOT", "media"),
        ("PAPERLESS_CONSUMPTION_DIR", "consume"),
        ("PAPERLESS_SCRATCH_DIR", "scratch"),
    ];
    for (name, folder) in folders {
        prepare.env(name, root.join(folder));
    }
    fs::create_dir(root.join("media")).unwrap();
    let (code, _, log) = run(&mut prepare);
    assert_eq!(code, Some(0), "{log}");
    for (_, folder) in folders {
        assert!(root.join(folder).is_dir(), "{folder}: {log}");
    }
    // Only the new one can be a volume that somebody forgot to mount.
    let warnings = log.matches("files outside of a volume are lost").count();
    assert_eq!(warnings, 1, "{log}");
    assert!(log.contains("deep/data"), "{log}");

    let is_root = fs::metadata(root).unwrap().uid() == 0;
    let (code, _, log) = run(prepare.env("USERMAP_UID", "1234"));
    assert_eq!(code, Some(0), "{log}");
    assert_eq!(log.contains("have no effect"), !is_root, "{log}");
}

#[test]
fn a_command_that_is_missing_names_its_issue() {
    let mut export = Command::new(env!("CARGO_BIN_EXE_depaper"));
    export.args(["document_exporter", "--zip", "../export"]);
    let (code, output, log) = run(&mut export);
    assert_eq!((code, output.as_str()), (Some(1), ""));
    assert!(log.contains("depaper/issues/142"), "{log}");

    let mut unknown = Command::new(env!("CARGO_BIN_EXE_depaper"));
    let (code, output, log) = run(unknown.arg("dbshell"));
    assert_eq!((code, output.as_str()), (Some(2), ""));
    assert!(log.contains("no command \"dbshell\""), "{log}");
}
