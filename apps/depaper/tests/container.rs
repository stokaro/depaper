//! What the image calls. image/test/run.sh has the tests that need root and a
//! container.

#[allow(dead_code)]
#[path = "../../../crates/database/tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
mod program;

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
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

/// The first program of the container, with folders in this one.
#[cfg(target_os = "linux")]
fn start(root: &std::path::Path, words: &[&str]) -> Command {
    let mut start = Command::new(env!("CARGO_BIN_EXE_depaper"));
    start
        .arg("start-container")
        .args(words)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("DEPAPER_CONTAINER", "yes")
        .env("PAPERLESS_DATA_DIR", root.join("data"))
        .env("PAPERLESS_MEDIA_ROOT", root.join("media"))
        .env("PAPERLESS_CONSUMPTION_DIR", root.join("consume"))
        .env("PAPERLESS_SCRATCH_DIR", root.join("scratch"));
    start
}

#[cfg(target_os = "linux")]
#[test]
fn the_container_becomes_the_command_that_somebody_gives_to_it() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let (code, output, log) = run(&mut start(
        root,
        &["sh", "-c", "echo \"$0\"; exit 5", "a b"],
    ));
    assert_eq!((code, output.as_str()), (Some(5), "a b\n"), "{log}");
    assert!(root.join("data").is_dir(), "{log}");

    let (code, _, log) = run(&mut start(root, &["does-not-exist"]));
    assert_eq!(code, Some(127));
    assert!(log.contains("cannot start \"does-not-exist\""), "{log}");
}

/// A command can be the way out of a mistake, and the server cannot start with it.
#[cfg(target_os = "linux")]
#[test]
fn a_mistake_stops_the_server_and_not_a_command() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let (code, output, log) = run(start(root, &["echo", "here"]).env("PAPERLESS_PORT", "web"));
    assert_eq!((code, output.as_str()), (Some(0), "here\n"), "{log}");
    assert!(log.contains("PAPERLESS_PORT is \"web\""), "{log}");
    assert!(
        log.contains("the owners of the files stay as they are"),
        "{log}"
    );

    let (code, _, log) = run(start(root, &[]).env("PAPERLESS_PORT", "web"));
    assert_eq!(code, Some(1));
    assert!(log.contains("PAPERLESS_PORT is \"web\""), "{log}");
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

/// Probably a volume is missing, or somebody starts Depaper beside the old
/// container.
#[test]
fn the_check_before_the_start_changes_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let mut check = Command::new(env!("CARGO_BIN_EXE_depaper"));
    check
        .arg("check-start")
        .env_clear()
        .env("DEPAPER_CONTAINER", "yes")
        .env("PAPERLESS_DATA_DIR", root.join("data"))
        .env("PAPERLESS_MEDIA_ROOT", root.join("media"))
        .env("PAPERLESS_DATADIR", "x");
    let entries = || {
        let entries = fs::read_dir(root).unwrap();
        let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        names
    };
    // The server repeats the warnings when it starts.
    assert_eq!(run(&mut check), (Some(0), String::new(), String::new()));
    assert!(entries().is_empty());

    let originals = root.join("media/documents/originals");
    fs::create_dir_all(&originals).unwrap();
    fs::write(originals.join("0000001.pdf"), "a").unwrap();
    let (code, _, log) = run(&mut check);
    assert_eq!(code, Some(1));
    assert!(log.contains("Depaper has changed nothing"), "{log}");
    assert!(log.contains("PAPERLESS_DATADIR"), "{log}");
    assert_eq!(entries(), ["media"]);

    let (code, _, log) = run(check.env("PAPERLESS_PORT", "web"));
    assert_eq!(code, Some(1));
    assert!(log.contains("PAPERLESS_PORT is \"web\""), "{log}");
    assert_eq!(entries(), ["media"]);
    let (code, _, log) = run(check.env("USERMAP_GID", "users"));
    assert_eq!(code, Some(1));
    assert!(log.contains("USERMAP_GID is \"users\""), "{log}");
}

/// The container creates missing folders, but it cannot write everywhere. As
/// root, it creates only what its environment names.
#[test]
fn the_check_finds_a_folder_that_the_start_cannot_create() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let allow = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(root, 0o755);
    for (name, mode) in [("media", 0o777), ("open", 0o777), ("closed", 0o555)] {
        fs::create_dir(root.join(name)).unwrap();
        allow(&root.join(name), mode);
    }
    let write = |name: &str, content: String| {
        let path = root.join(name);
        fs::write(&path, content).unwrap();
        allow(&path, 0o644);
        path
    };
    for (place, code) in [("closed/deep/data", 1), ("open/deep/data", 0)] {
        let data = root.join(place);
        let secret = write("secret", data.display().to_string());
        let conf = write("conf", format!("PAPERLESS_DATA_DIR={}\n", data.display()));
        for (name, path) in [
            ("PAPERLESS_DATA_DIR_FILE", secret),
            ("PAPERLESS_CONFIGURATION_PATH", conf),
        ] {
            let mut check = Command::new(env!("CARGO_BIN_EXE_depaper"));
            check
                .arg("check-start")
                .env_clear()
                .env("DEPAPER_CONTAINER", "yes")
                .env("PAPERLESS_MEDIA_ROOT", root.join("media"))
                .env(name, path);
            let (found, _, log) = run(&mut check);
            assert_eq!(found, Some(code), "{name}: {log}");
            if code == 1 {
                for part in ["does not exist; create it", "PAPERLESS_DATA_DIR"] {
                    assert!(log.contains(part), "{log}");
                }
            }
            assert!(!root.join("open/deep").exists());
        }
    }
}

/// Root gives the folder of its environment to the server, but it cannot repair
/// what is above it.
#[test]
fn the_check_finds_a_folder_that_the_server_cannot_reach() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let is_root = fs::metadata(root).unwrap().uid() == 0;
    let folders = [
        (".", 0o755),
        ("media", 0o777),
        ("open", 0o777),
        ("read", 0o555),
        ("private", 0o700),
        ("private/there", 0o777),
    ];
    for (name, mode) in folders {
        let path = root.join(name);
        fs::create_dir_all(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    }
    fs::write(root.join("file"), "a").unwrap();
    for (folder, is_right) in [
        ("open/consume", true),
        ("file", false),
        ("file/consume", false),
        ("read/consume", is_root),
        ("private/consume", !is_root),
        ("private/there", !is_root),
    ] {
        let mut check = Command::new(env!("CARGO_BIN_EXE_depaper"));
        check
            .arg("check-start")
            .env_clear()
            .env("DEPAPER_CONTAINER", "yes")
            .env("PAPERLESS_DATA_DIR", root.join("open/data"))
            .env("PAPERLESS_MEDIA_ROOT", root.join("media"))
            .env("PAPERLESS_CONSUMPTION_DIR", root.join(folder));
        let (code, _, log) = run(&mut check);
        assert_eq!(code, Some(i32::from(!is_right)), "{folder}: {log}");
        assert_eq!(
            log.contains("PAPERLESS_CONSUMPTION_DIR"),
            !is_right,
            "{folder}: {log}"
        );
        // This one is in the environment.
        assert!(!log.contains("only a folder that its environment"), "{log}");
    }
}

/// The old installation ran with other numbers.
#[test]
fn a_database_that_nobody_can_read_has_a_way_out() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("db.sqlite3");
    fs::write(&file, "a").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&file).is_ok() {
        // Root can read it all the same.
        return;
    }
    let mut check = Command::new(env!("CARGO_BIN_EXE_depaper"));
    check
        .arg("check-start")
        .env_clear()
        .env("PAPERLESS_DATA_DIR", directory.path())
        .env("PAPERLESS_MEDIA_ROOT", directory.path());
    let (code, _, log) = run(&mut check);
    assert_eq!(code, Some(1));
    for part in ["db.sqlite3", "set USERMAP_UID and USERMAP_GID"] {
        assert!(log.contains(part), "{log}");
    }
}

#[test]
fn missing_folders_are_created() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let mut prepare = Command::new(env!("CARGO_BIN_EXE_depaper"));
    prepare.arg("prepare-folders").env_clear();
    prepare.env("DEPAPER_CONTAINER", "yes");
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
fn the_model_index_needs_an_action_and_an_unknown_command_is_an_error() {
    let mut index = Command::new(env!("CARGO_BIN_EXE_depaper"));
    let (code, output, log) = run(index.arg("document_llmindex"));
    assert_eq!((code, output.as_str()), (Some(2), ""));
    assert!(log.contains("document_llmindex"), "{log}");
    let mut help = Command::new(env!("CARGO_BIN_EXE_depaper"));
    let (code, text, log) = run(help.args(["document_llmindex", "--help"]));
    assert_eq!(code, Some(0), "{log}");
    for action in ["rebuild", "update", "compact", "migrate"] {
        assert!(text.contains(action), "{text}");
    }

    let mut unknown = Command::new(env!("CARGO_BIN_EXE_depaper"));
    let (code, output, log) = run(unknown.arg("dbshell"));
    assert_eq!((code, output.as_str()), (Some(2), ""));
    assert!(log.contains("no command \"dbshell\""), "{log}");
}
