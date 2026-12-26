//! The limits for the child processes, and what remains of them.

use std::path::Path;
#[cfg(target_os = "linux")]
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use depaper_processing::{Error, InstallationError, Preview, Source, Stop};
use jiff::tz::TimeZone;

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

/// How many of them are this program.
#[cfg(target_os = "linux")]
fn running(place: &Path, program: &str) -> usize {
    let all = std::fs::read_dir("/proc").unwrap().flatten();
    let processes = all.filter(|process| {
        let folder = std::fs::read_link(process.path().join("cwd"));
        folder.is_ok_and(|folder| folder.starts_with(place))
    });
    let names =
        processes.filter_map(|process| std::fs::read_to_string(process.path().join("comm")).ok());
    names.filter(|name| name.trim() == program).count()
}

/// Two pages at the same time are the limit here, whatever the settings say.
#[cfg(target_os = "linux")]
#[test]
fn no_more_programs_run_than_the_limit_allows() {
    let place = folder("programs");
    let processing = processing(|_, limits| {
        limits.folder.clone_from(&place);
        limits.at_once = 2;
    });
    for name in ["scan-long.pdf", "pages.tif"] {
        let settings = settings(|settings| {
            settings.mode = depaper_processing::Mode::Force;
            settings.pages_at_once = 200;
        });
        let (file, is_done) = (&sample(name).file, AtomicBool::new(false));
        let most = std::thread::scope(|scope| {
            let counting = scope.spawn(|| {
                let mut most = 0;
                while !is_done.load(Ordering::SeqCst) {
                    most = most.max(running(&place, "tesseract"));
                }
                most
            });
            let processed = processing.process(file, source(name), &settings, &Stop::default());
            is_done.store(true, Ordering::SeqCst);
            assert!(processed.is_ok(), "{name}");
            counting.join().unwrap()
        });
        assert_eq!(most, 2, "{name}");
    }
}

/// An upload needs the type of its file, and a list needs previews, while the
/// text recognition of another document runs.
#[test]
fn short_calls_do_not_wait_for_a_long_one() {
    let place = folder("short-calls");
    let processing = processing(|_, limits| {
        limits.folder.clone_from(&place);
        limits.at_once = 1;
    });
    let file = &sample("scan-long.pdf").file;
    let (stop, is_done) = (Stop::default(), AtomicBool::new(false));
    std::thread::scope(|scope| {
        let long = scope.spawn(|| {
            let processed = processing.process(file, Source::Pdf, &settings(always), &stop);
            is_done.store(true, Ordering::SeqCst);
            processed
        });
        while std::fs::read_dir(&place).unwrap().count() == 0 && !is_done.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let stop = Stop::default();
        let small = &sample("text-51-letters.pdf").file;
        assert_eq!(
            processing.media_type(small, "small", false, &stop).unwrap(),
            "application/pdf"
        );
        assert_eq!(processing.facts(small, &stop).unwrap().pages.len(), 1);
        assert!(!processing.languages(&stop).unwrap().is_empty());
        let preview = depaper_processing::Preview {
            page: 0,
            width: 200,
            height: 200,
            pixels: None,
        };
        assert!(
            processing
                .picture(small, Source::Pdf, preview, &stop)
                .is_ok()
        );
        assert!(
            !is_done.load(Ordering::SeqCst),
            "the long call was too short"
        );
        assert!(long.join().unwrap().is_ok());
    });
}

/// A user waits for the properties of a slow file, and perhaps asks again and
/// again.
#[test]
fn a_picture_does_not_wait_for_properties() {
    let place = folder("slow-properties");
    let slow = crate::access::stand_in(&place, "slow", Path::new("qpdf"), "sleep 60");
    let processing = processing(|programs, limits| {
        programs.qpdf = slow;
        limits.short_at_once = 1;
    });
    let file = sample("text-properties.pdf").file.clone();
    let files = [(file, "application/pdf".to_owned())];
    let small = &sample("text.pdf").file;
    let (stop, ended) = (Stop::default(), AtomicUsize::new(0));
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                let read = processing.properties(&files, &TimeZone::UTC, &stop);
                assert!(read.is_ok_and(|read| read[0].is_err()) || stop.is_stopped());
                ended.fetch_add(1, Ordering::SeqCst);
            });
        }
        std::thread::sleep(Duration::from_millis(300));
        let preview = depaper_processing::Preview {
            page: 0,
            width: 200,
            height: 200,
            pixels: None,
        };
        let picture = processing.picture(small, Source::Pdf, preview, &Stop::default());
        assert!(picture.is_ok(), "{picture:?}");
        assert_eq!(ended.load(Ordering::SeqCst), 0);
        stop.stop();
    });
}

/// A list with many documents asks for many pictures.
#[test]
fn the_type_of_a_file_does_not_wait_for_pictures() {
    let place = folder("types");
    let processing = processing(|_, limits| {
        limits.folder.clone_from(&place);
        limits.short_at_once = 1;
    });
    let (file, damaged) = (&sample("scan-long.pdf").file, place.with_extension("pdf"));
    // Only a repair shows that this is a PDF.
    let mut content = std::fs::read(&sample("text-51-letters.pdf").file).unwrap();
    content[..5].copy_from_slice(b"\0\0\0\0\0");
    std::fs::write(&damaged, content).unwrap();
    let preview = depaper_processing::Preview {
        page: 0,
        width: 2480,
        height: 3508,
        pixels: None,
    };
    let (stop, started) = (Stop::default(), AtomicUsize::new(0));
    std::thread::scope(|scope| {
        // They stand in the queue until the end of the test.
        for _ in 0..8 {
            scope.spawn(|| {
                started.fetch_add(1, Ordering::SeqCst);
                while !stop.is_stopped() {
                    let drawn = processing.picture(file, Source::Pdf, preview, &stop);
                    assert!(matches!(drawn, Ok(_) | Err(Error::Canceled)), "{drawn:?}");
                }
            });
        }
        while started.load(Ordering::SeqCst) < 8 {
            std::thread::sleep(Duration::from_millis(1));
        }
        let own = Stop::default();
        let waiting = |call: &dyn Fn()| {
            let start = Instant::now();
            call();
            start.elapsed()
        };
        let picture = waiting(&|| {
            processing
                .picture(file, Source::Pdf, preview, &own)
                .unwrap();
        });
        let kind = waiting(&|| {
            let kind = processing.media_type(file, "file", false, &own).unwrap();
            assert_eq!(kind, "application/pdf");
        });
        let repair = waiting(&|| {
            let identified = processing.identify(&damaged, "a.pdf", false, &own).unwrap();
            assert_eq!(identified.media_type, "application/pdf");
        });
        stop.stop();
        println!("{picture:?} {kind:?} {repair:?}");
        assert!(kind * 3 < picture, "{kind:?}, {picture:?}");
        assert!(repair < picture, "{repair:?}, {picture:?}");
    });
}

/// Right after the end of a call, because nobody looks again later.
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
    let (error, stopped) = std::thread::scope(|scope| {
        let stopping = scope.spawn(|| {
            // Until a program works for the child process. Other systems than
            // Linux do not show it.
            let start = Instant::now();
            let least = if cfg!(target_os = "linux") { 60 } else { 1 };
            while processes(&place) < 2 && start.elapsed() < Duration::from_secs(least) {
                std::thread::sleep(Duration::from_millis(5));
            }
            stop.stop();
            Instant::now()
        });
        let processed = processing.process(file, Source::Pdf, &settings(always), &stop);
        (processed.unwrap_err(), stopping.join().unwrap())
    });
    assert_eq!(error, Error::Canceled);
    let needed = stopped.elapsed();
    assert!(needed < Duration::from_secs(2), "{needed:?}");
    assert_nothing_remains(&place);
}

/// A killed server cannot remove its private folder, so the next one does.
#[cfg(target_os = "linux")]
#[test]
fn what_a_killed_server_leaves_is_removed() {
    let (place, results) = (folder("killed"), folder("killed-results"));
    let mut server = Command::new(env!("CARGO_BIN_EXE_depaper-processing"))
        .args([&results, Path::new(r#"{"archive_files":"Always"}"#)])
        .arg(&sample("scan-long.pdf").file)
        .env("TMPDIR", &place)
        .env("DEPAPER_PDFIUM", pdfium())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while running(&place, "tesseract") == 0 {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(5));
    }
    // It belongs to a server that runs.
    assert_eq!(depaper_processing::remove_leftovers(&place).unwrap(), 0);
    server.kill().unwrap();
    server.wait().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(processes(&place), 0);
    // One is for the work, and one has the link to the original.
    assert_eq!(std::fs::read_dir(&place).unwrap().count(), 2);
    assert_eq!(depaper_processing::remove_leftovers(&place).unwrap(), 2);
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
    let Error::Installation(InstallationError::TookTooLong {
        seconds, worked, ..
    }) = &error
    else {
        panic!("{error}");
    };
    // The next program does not start when the time is over.
    let is_told = worked.is_some() || *seconds == 0;
    assert!(is_told || cfg!(not(target_os = "linux")), "{error}");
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

/// A folder on the small disk, for one test at a time, because one of them
/// fills the disk. The folder goes before the lock.
pub fn on_the_small_disk() -> (MutexGuard<'static, ()>, tempfile::TempDir) {
    static ALONE: Mutex<()> = Mutex::new(());
    let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let disk = std::env::var_os("DEPAPER_SMALL_DISK").expect("DEPAPER_SMALL_DISK is a folder");
    (alone, tempfile::tempdir_in(disk).unwrap())
}

/// Leaves so many kilobytes free on the small disk. `DEPAPER_SMALL_DISK` is a
/// folder on a disk with at most 200 MB.
pub fn fill(place: &Path, free: u64) {
    let block = vec![0; 1 << 10];
    let mut file = std::fs::File::create(place.join("filler")).unwrap();
    let mut size = 0;
    while std::io::Write::write_all(&mut file, &block).is_ok() {
        size += block.len() as u64;
        assert!(size < 200 << 20, "the disk is too large");
    }
    file.set_len(size.saturating_sub(free << 10)).unwrap();
}

/// A result on a nearly full disk is a whole one, or there is none.
#[test]
#[ignore = "needs a small disk, set DEPAPER_SMALL_DISK"]
fn a_full_disk_is_the_reason_and_not_the_file() {
    let (_alone, place) = on_the_small_disk();
    let processing = processing(|_, limits| limits.folder = place.path().join("work"));
    let stop = Stop::default();
    let names = ["scan-long.pdf", "damaged-end.pdf", "pages.tif"];
    let whole = names.map(|name| {
        let file = &sample(name).file;
        let processed = PROCESSING.process(file, source(name), &settings(always), &stop);
        let processed = processed.unwrap();
        let archive = processed.archive.expect("the settings want one");
        (processed.text, std::fs::read(archive).unwrap())
    });
    let mut failed = 0;
    for free in [0, 100, 300, 600, 1000, 1500, 2000, 3000, 5000, 10_000] {
        fill(place.path(), free);
        for (name, (text, archive)) in names.iter().zip(&whole) {
            let file = &sample(name).file;
            match processing.process(file, source(name), &settings(always), &stop) {
                Ok(processed) => {
                    assert_eq!(&processed.text, text, "{name}, {free} kB");
                    let file = processed.archive.expect("the settings want one");
                    let file = std::fs::read(file).unwrap();
                    assert!(file == *archive, "{name}, {free} kB: another archive file");
                }
                Err(error) => {
                    failed += 1;
                    let message = error.to_string();
                    let is_said = message.contains("space left");
                    assert!(is_said, "{name}, {free} kB: {message}");
                }
            }
        }
    }
    assert!(failed >= 5, "{failed}");
}

/// The last part of a small picture is written at the end.
#[test]
#[ignore = "needs a small disk, set DEPAPER_SMALL_DISK"]
fn a_preview_on_a_full_disk_is_whole_or_there_is_none() {
    let (_alone, place) = on_the_small_disk();
    let processing = processing(|_, limits| limits.folder = place.path().join("work"));
    let file = &sample("named-greek.pdf").file;
    let picture = |processing: &depaper_processing::Processing| {
        let wanted = Preview {
            page: 0,
            width: 300,
            height: 300,
            pixels: None,
        };
        processing.picture(file, Source::Pdf, wanted, &Stop::default())
    };
    let whole = picture(&PROCESSING).unwrap().webp;
    let is_there = |free| {
        fill(place.path(), free);
        match picture(&processing) {
            Ok(picture) => {
                assert!(picture.webp == whole, "{free} kB: another picture");
                true
            }
            Err(error) => {
                let message = error.to_string();
                assert!(message.contains("space left"), "{free} kB: {message}");
                false
            }
        }
    };
    let (mut too_little, mut enough) = (0, 8192);
    assert!(!is_there(too_little) && is_there(enough));
    while enough - too_little > 4 {
        let free = u64::midpoint(too_little, enough);
        *(if is_there(free) {
            &mut enough
        } else {
            &mut too_little
        }) = free;
    }
    // The end of the picture is the last thing that needs space.
    for free in too_little.saturating_sub(20)..enough + 8 {
        is_there(free);
    }
}

/// The question whether an empty page is a damage only explains something.
#[test]
#[ignore = "needs a small disk, set DEPAPER_SMALL_DISK"]
fn an_empty_page_is_read_on_a_full_disk() {
    let (_alone, place) = on_the_small_disk();
    let file = folder("full-disk").join("empty.pdf");
    let objects = crate::damage::pages(&[None]).into_iter();
    let mut objects: Vec<_> = objects.map(String::into_bytes).collect();
    // The file is on another disk, so qpdf needs a copy of it there.
    objects.push([b"(".to_vec(), vec![b'a'; 40 << 20], b")".to_vec()].concat());
    std::fs::write(&file, crate::archive::pdf_of(&objects)).unwrap();
    let processing = processing(|_, limits| limits.folder = place.path().join("work"));
    let facts = processing.facts(&file, &Stop::default()).unwrap();
    assert_eq!((facts.pages, facts.damage), (vec![String::new()], vec![]));
}

/// The programs get no secrets of the server, and not the list of what they may read.
#[test]
fn a_program_starts_with_an_empty_environment() {
    let place = folder("environment");
    let program = place.join("tesseract");
    // It cannot write to another place than its folder, so its message has the names.
    let script = "#!/bin/sh\nenv | cut -d= -f1 | sort | tr '\\n' ' ' >&2\nexit 1\n";
    std::fs::write(&program, script).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(&program, mode).unwrap();
    let processing = processing(|programs, _| programs.tesseract = program);
    let error = processing.languages(&Stop::default()).unwrap_err();
    let Error::Installation(InstallationError::Answer { reason, .. }) = error else {
        panic!("{error}");
    };
    // The shell adds some of its own.
    let of_shell = ["PWD", "SHLVL", "_", "OLDPWD", "TESSDATA_PREFIX"];
    let names = reason.split_whitespace();
    let names: Vec<_> = names.filter(|name| !of_shell.contains(name)).collect();
    assert_eq!(names, ["LC_ALL", "MALLOC_ARENA_MAX", "TMPDIR"], "{reason}");
}

/// Too much work and too little memory end a program with different signals. The
/// reason in the error depends on it.
#[cfg(target_os = "linux")]
#[test]
fn too_much_work_has_its_own_signal() {
    use std::os::unix::process::ExitStatusExt;
    const XCPU: i32 = 24;
    let megabytes = (64 << 20).to_string();
    let status = Command::new(env!("CARGO_BIN_EXE_depaper-processing"))
        .args(["child-process", "limited", &megabytes, &megabytes, "1"])
        .arg(std::process::id().to_string())
        .args(["/bin/sh", "-c", "while :; do :; done"])
        .status()
        .unwrap();
    assert_eq!(status.signal(), Some(XCPU), "{status}");
}

/// With too little memory for all, Linux ends the process with the highest number.
#[cfg(target_os = "linux")]
#[test]
fn the_server_outlives_its_child_processes() {
    let much = (1_u64 << 30).to_string();
    let output = Command::new(env!("CARGO_BIN_EXE_depaper-processing"))
        .args(["child-process", "limited", &much, &much, "9"])
        .arg(std::process::id().to_string())
        .args(["/bin/cat", "/proc/self/oom_score_adj"])
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"1000\n");
}

/// The memory of a program contains the document, and it must not reach a disk
/// when the program ends itself. Linux ignores a limit of 0 when it gives the
/// memory to a program such as systemd-coredump, and that took so long that the
/// dead process looked like one that hangs. It obeys a limit of 1 in both cases.
#[cfg(target_os = "linux")]
#[test]
fn the_memory_of_a_program_is_never_stored() {
    let much = (1_u64 << 30).to_string();
    let output = Command::new(env!("CARGO_BIN_EXE_depaper-processing"))
        .args(["child-process", "limited", &much, &much, "9"])
        .arg(std::process::id().to_string())
        .args(["/bin/cat", "/proc/self/limits"])
        .output()
        .unwrap();
    let limits = String::from_utf8(output.stdout).unwrap();
    let mut lines = limits.lines();
    let core = lines.find_map(|line| line.strip_prefix("Max core file size"));
    let core: Vec<_> = core.expect(&limits).split_whitespace().collect();
    assert_eq!(core, ["1", "1", "bytes"], "{limits}");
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

/// Each page of this document becomes a picture. All of them together must not
/// need more open files than a few.
#[cfg(unix)]
#[test]
fn a_long_document_does_not_need_many_open_files() {
    const PAGES: usize = 120;
    let folder = folder("open-files");
    let mut kids = String::new();
    let mut objects = vec!["<</Type/Catalog/Pages 2 0 R>>".to_owned(), String::new()];
    objects.push("<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into());
    for page in 1..=PAGES {
        let content = format!("BT /F 8 Tf 5 20 Td (Sheet {page}) Tj ET");
        let length = content.len();
        objects.push(format!("<</Length {length}>>stream\n{content}\nendstream"));
        let content = objects.len();
        objects.push(format!(
            "<</Type/Page/Parent 2 0 R/Contents {content} 0 R/Resources<</Font<</F 3 0 R>>>>>>"
        ));
        kids += &format!("{} 0 R ", objects.len());
    }
    objects[1] = format!("<</Type/Pages/Kids[{kids}]/Count {PAGES}/MediaBox[0 0 60 40]>>");
    let file = folder.join("sheets.pdf");
    std::fs::write(&file, crate::archive::pdf_of(&objects)).unwrap();
    let status = Command::new("sh")
        .args(["-c", "ulimit -n 64; exec \"$0\" \"$@\""])
        .arg(env!("CARGO_BIN_EXE_depaper-processing"))
        .arg(folder.join("out"))
        .arg(r#"{"archive_files":"Always"}"#)
        .arg(&file)
        .env("DEPAPER_PDFIUM", pdfium())
        .status();
    assert!(status.unwrap().success());
    let out = folder.join("out/sheets.pdf");
    let text = std::fs::read_to_string(out.join("text.txt")).unwrap();
    assert!(
        text.trim_end().ends_with(&format!("Sheet {PAGES}")),
        "{text}"
    );
    let seen = see(&out.join("archive.pdf")).text;
    assert!(seen.contains("Sheet 1\n") && seen.contains(&format!("Sheet {PAGES}")));
    let report = std::fs::read_to_string(out.join("report.txt")).unwrap();
    assert_eq!(
        report.matches("became a picture").count(),
        PAGES,
        "{report}"
    );
}
