//! The limits for the child processes, and what remains of them.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use depaper_processing::{Error, InstallationError, Source, Stop};

use crate::common::*;

/// The processes that work in a folder below this one.
#[cfg(target_os = "linux")]
fn processes(place: &Path) -> usize {
    let all = std::fs::read_dir("/proc").unwrap().flatten();
    let folders = all.filter_map(|process| std::fs::read_link(process.path().join("cwd")).ok());
    folders.filter(|folder| folder.starts_with(place)).count()
}

#[cfg(not(target_os = "linux"))]
fn processes(_: &Path) -> usize {
    0
}

fn assert_nothing_remains(place: &Path) {
    assert_eq!(std::fs::read_dir(place).unwrap().count(), 0);
    assert_eq!(processes(place), 0);
}

#[test]
fn a_call_can_be_canceled() {
    let place = folder("canceled");
    let processing = processing(|_, limits| limits.folder.clone_from(&place));
    let file = &sample("scan-long.pdf").file;
    let stop = Stop::default();
    let start = Instant::now();
    let error = std::thread::scope(|scope| {
        scope.spawn(|| {
            // Tesseract is at work then.
            std::thread::sleep(Duration::from_millis(1200));
            #[cfg(target_os = "linux")]
            assert!(processes(&place) > 1);
            stop.stop();
        });
        processing
            .process(file, Source::Pdf, &settings(always), &stop)
            .unwrap_err()
    });
    assert_eq!(error, Error::Canceled);
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "{:?}",
        start.elapsed()
    );
    // The last processes of the group end a moment later.
    std::thread::sleep(Duration::from_millis(300));
    assert_nothing_remains(&place);
}

#[test]
fn a_call_ends_when_its_time_is_over() {
    let place = folder("time");
    let processing = processing(|_, limits| {
        limits.folder.clone_from(&place);
        limits.time = Duration::from_millis(1500);
    });
    let file = &sample("scan-long.pdf").file;
    let error = processing.process(file, Source::Pdf, &settings(always), &Stop::default());
    let error = error.unwrap_err();
    let took_too_long = InstallationError::TookTooLong {
        program: String::new(),
        seconds: 0,
    };
    let Error::Installation(kind) = &error else {
        panic!("{error}");
    };
    let is_right = std::mem::discriminant(kind) == std::mem::discriminant(&took_too_long);
    assert!(is_right, "{error}");
    std::thread::sleep(Duration::from_millis(300));
    assert_nothing_remains(&place);
}

#[test]
fn too_little_memory_ends_one_call_and_not_the_server() {
    let small = processing(|_, limits| limits.memory = 90 << 20);
    let process = |processing: &depaper_processing::Processing| {
        let file = &sample("odd-plan.pdf").file;
        processing.process(file, Source::Pdf, &settings(always), &Stop::default())
    };
    let error = process(&small).unwrap_err();
    assert!(matches!(error, Error::Installation(_)), "{error}");
    assert!(process(&PROCESSING).is_ok());
}

#[test]
fn a_file_that_grows_too_large_ends_the_call() {
    let processing = processing(|_, limits| limits.file = 200 << 10);
    let file = &sample("scan-gray.pdf").file;
    let error = processing.process(file, Source::Pdf, &settings(always), &Stop::default());
    let error = error.unwrap_err();
    assert!(matches!(error, Error::Installation(_)), "{error}");
}

/// The programs get no secrets of the server, and they see no other folder as
/// their own.
#[test]
fn a_program_starts_with_an_empty_environment() {
    let place = folder("environment");
    let program = place.join("tesseract");
    let output = place.join("seen");
    let script = format!(
        "#!/bin/sh\n/usr/bin/env > {0}\npwd >> {0}\nexit 1\n",
        output.display()
    );
    std::fs::write(&program, script).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&program, mode).unwrap();
    let processing = processing(|programs, _| programs.tesseract = program);
    assert!(processing.languages(&Stop::default()).is_err());
    let seen = std::fs::read_to_string(output).unwrap();
    let names = seen
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(name, _)| name);
    let mut names: Vec<_> = names
        .filter(|name| !["PWD", "SHLVL", "_", "OLDPWD"].contains(name))
        .collect();
    names.sort_unstable();
    names.retain(|name| *name != "TESSDATA_PREFIX");
    assert_eq!(names, ["LC_ALL", "MALLOC_ARENA_MAX", "TMPDIR"], "{seen}");
}

/// The server can be stopped at any time. Nothing works on without it.
#[cfg(target_os = "linux")]
#[test]
fn the_child_processes_end_with_the_server() {
    let place = folder("orphans");
    let temporary = place.join("temporary");
    std::fs::create_dir(&temporary).unwrap();
    let mut server = Command::new(env!("CARGO_BIN_EXE_depaper-processing"))
        .args([place.join("out"), "{\"archive_files\":\"Always\"}".into()])
        .arg(&sample("scan-long.pdf").file)
        .env("TMPDIR", &temporary)
        .env("DEPAPER_PDFIUM", pdfium())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while processes(&temporary) < 2 {
        let ended = server.try_wait().unwrap();
        assert!(ended.is_none(), "it ended without recognition: {ended:?}");
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "the recognition starts"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    server.kill().unwrap();
    server.wait().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(processes(&temporary), 0);
}
