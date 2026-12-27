//! A file that a program may not open is not a damaged file. The import keeps
//! the first one and gives up the second one, so they must not be mixed up.

use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::time::Duration;

use depaper_processing::{Error, InstallationError, Preview, Processing, Programs, Source, Stop};

#[cfg(target_os = "linux")]
use crate::common::process;
use crate::common::{PROCESSING, always, folder, processing, sample, settings};
#[cfg(target_os = "linux")]
use crate::threads;

/// A script in the place of a program. `REAL` is the real one.
pub fn stand_in(folder: &Path, name: &str, real: &Path, script: &str) -> PathBuf {
    let path = folder.join(name);
    let script = format!("#!/bin/sh\nREAL='{}'\n{script}\n", real.display());
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    path
}

/// All programs of a task may write into its folder. A fault in one of them destroys
/// what is there, and not the file of the user.
#[test]
fn a_program_that_writes_into_its_folder_does_not_reach_the_original() {
    let folder = folder("destroying");
    let work = folder.join("work");
    let script = r#""$REAL" "$@"; code=$?
for file in *; do
case $file in answer.json|request.json|*.out|*.messages) ;; *) printf broken > "$file" ;; esac
done
exit $code"#;
    let destroying = processing(|programs, limits| {
        programs.qpdf = stand_in(&folder, "qpdf", &Programs::find().qpdf, script);
        limits.folder = work;
    });
    // In the first case, the file gets a link, because it is on the same disk.
    let original = folder.join("upload");
    std::fs::write(&original, sample("text.pdf").facts.content.clone()).unwrap();
    let elsewhere = tempfile::Builder::new().tempfile_in("/dev/shm");
    let elsewhere = elsewhere.map(|file| file.path().to_owned());
    for file in std::iter::once(original).chain(elsewhere) {
        let content = sample("text.pdf").facts.content.clone();
        std::fs::write(&file, &content).unwrap();
        // The result does not matter here.
        let _ = destroying.facts(&file, &Stop::default());
        let _ = destroying.process(&file, Source::Pdf, &settings(always), &Stop::default());
        assert!(
            std::fs::read(&file).unwrap() == content,
            "{file:?} is another file"
        );
    }
}

/// The libraries start threads of their own. All of them begin after the process has given up
/// its rights.
#[cfg(target_os = "linux")]
#[test]
fn no_thread_of_a_program_keeps_more_rights_than_the_others() {
    let work = std::thread::spawn(|| {
        for name in ["scan-gray.pdf", "text.pdf", "scan-black-white.pdf"] {
            process(name, always);
        }
    });
    let mut most = 0;
    while !work.is_finished() {
        most = most.max(threads::check_threads_of_child_processes());
        std::thread::sleep(Duration::from_millis(1));
    }
    work.join().unwrap();
    assert!(most > 1, "no process had a second thread");
}

/// The server gives the filter to its child processes. One that gets nothing takes it
/// itself.
#[test]
fn a_process_that_somebody_else_starts_gives_up_its_rights_too() {
    let left = PROCESSING.rights_left(&[]).unwrap();
    let folder = folder("alone");
    let foreign = std::env::temp_dir().canonicalize().unwrap();
    let ended = std::process::Command::new(env!("CARGO_BIN_EXE_depaper-processing"))
        .args(["child-process", "rights"])
        .arg(foreign)
        .current_dir(folder)
        .output()
        .unwrap();
    let word = |is_left| if is_left { "allowed" } else { "refused" };
    let said = String::from_utf8(ended.stdout).unwrap();
    assert_eq!(
        said.trim(),
        format!("{} {}", word(left.network), word(left.files))
    );
}

/// The rights are for places. If the documents are at the same place as a program, nothing
/// keeps them apart.
#[test]
fn a_folder_with_documents_at_the_place_of_a_program_is_named() {
    let folder = folder("shared");
    let [shared, apart] = ["programs", "documents"].map(|name| folder.join(name));
    let inside = shared.join("documents");
    for folder in [&inside, &apart] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let processing = processing(|programs, _| programs.others = vec![shared]);
    let rights = processing.rights_left(&[&inside, &apart]).unwrap();
    // Without Landlock, all folders are open.
    if !rights.files {
        assert_eq!(rights.folders, [inside]);
    }
}

/// A fault in a library can do what its process can do. This program tries it before its
/// work, and fails if something works.
#[test]
fn a_program_of_a_document_reaches_nothing_else() {
    if PROCESSING.rights_left(&[]).unwrap().files {
        eprintln!("this system does not protect files, so there is nothing to test");
        return;
    }
    let folder = folder("rights");
    let path = |name: &str| folder.join(name);
    std::fs::write(path("foreign"), "Secretword").unwrap();
    std::fs::write(path("upload"), &sample("text.pdf").facts.content).unwrap();
    let script = format!(
        r#"try() {{ if "$@" >/dev/null 2>&1; then echo "reached: $*" >&2; exit 5; fi; }}
try cat '{0}/foreign'
try cat '{0}/upload' '{0}/foreign'
try cat /etc/passwd
try cat "/proc/$PPID/root{0}/foreign"
try ls '{0}'
try cp /dev/null '{0}/new'
try cp /dev/null '{0}/upload'
try rm '{0}/foreign'
try ln -s '{0}/foreign' link
try ln '{0}/foreign' link
try chmod 777 .
try cp /bin/sh ./program
try ./program -c true
exec "$REAL" "$@""#,
        folder.display()
    );
    // It may write a program into its folder, but not start it.
    let script = script.replace("try cp /bin/sh", "cp /bin/sh");
    let trying = processing(|programs, _| {
        programs.qpdf = stand_in(&folder, "qpdf", &Programs::find().qpdf, &script);
    });
    let upload = path("upload");
    let archive = |processing: &Processing| {
        let settings = settings(always);
        let processed = processing.process(&upload, Source::Pdf, &settings, &Stop::default());
        processed.map(|processed| processed.archive.is_some())
    };
    assert!(archive(&trying).unwrap());
    assert_eq!(std::fs::read(path("foreign")).unwrap(), b"Secretword");
    assert!(!path("new").exists());

    // Without a place for the file, the same program finds it.
    let open = processing(|programs, _| {
        programs.qpdf = stand_in(&folder, "open", &Programs::find().qpdf, &script);
        programs.others = vec![path("foreign")];
    });
    let error = archive(&open).unwrap_err().to_string();
    assert!(error.contains("foreign") || error.contains('5'), "{error}");
}

/// With a stand-in for the security profile of Ubuntu: qpdf opens only names that
/// end in `.pdf`, and only in the private folders. It takes a list of arguments
/// that it cannot open for the name of a file.
pub fn guarded(folder: &Path) -> Processing {
    let work = folder.join("work");
    let script = format!(
        r#"for argument; do
case $argument in
@-) ;;
@*) exec "$REAL" "$1" ./arguments result.pdf ;;
'{0}'/*.pdf) ;;
/*) echo "qpdf: open $argument: Permission denied" >&2; exit 2 ;;
esac
done
exec "$REAL" "$@""#,
        work.display()
    );
    let qpdf = stand_in(folder, "qpdf", &Programs::find().qpdf, &script);
    processing(|programs, limits| {
        programs.qpdf = qpdf;
        limits.folder = work;
    })
}

/// The name of the program and the reason, if the error says that a file was
/// refused.
fn refusal<T>(result: Result<T, Error>, case: &str) -> (String, String) {
    match result.err() {
        Some(Error::Installation(InstallationError::NoAccess { program, reason })) => {
            (program, reason)
        }
        other => panic!("{case}: {other:?}"),
    }
}

/// All calls that read a file, as a file of the given source.
fn assert_all_refuse(processing: &Processing, source: Source, renew: &dyn Fn() -> PathBuf) {
    let stop = Stop::default();
    let case = format!("{source:?}");
    let processed = processing.process(&renew(), source, &settings(always), &stop);
    assert_eq!(refusal(processed, &case).0, "Depaper");
    if source == Source::Text {
        return;
    }
    let preview = Preview {
        page: 0,
        width: 100,
        height: 100,
        pixels: None,
    };
    let picture = processing.picture(&renew(), source, preview, &stop);
    assert_eq!(refusal(picture, &case).0, "Depaper");
    if source == Source::Pdf {
        assert_eq!(
            refusal(processing.facts(&renew(), &stop), &case).0,
            "Depaper"
        );
    }
}

#[test]
fn a_file_that_cannot_be_opened_is_not_a_damaged_one() {
    const SOURCES: [(Source, &str); 3] = [
        (Source::Pdf, "named-greek.pdf"),
        (Source::Picture, "photo-profile.jpg"),
        (Source::Text, "named-greek.pdf"),
    ];
    let folder = folder("not-opened");
    let file = folder.join("upload");
    let with_mode = |name: &'static str, mode: u32| {
        let _ = std::fs::remove_file(&file);
        std::fs::write(&file, &sample(name).facts.content).unwrap();
        std::fs::set_permissions(&file, PermissionsExt::from_mode(mode)).unwrap();
        file.clone()
    };
    let usual = processing(|_, _| {});
    for (source, name) in SOURCES {
        assert_all_refuse(&usual, source, &|| folder.join("missing"));
        // The administrator may read all files.
        if std::fs::File::open(with_mode(name, 0o000)).is_err() {
            assert_all_refuse(&usual, source, &|| with_mode(name, 0o000));
        }
    }
    // The file is still there for the call, but not for its child process.
    let script = format!("/bin/rm -f '{}'\nexec \"$REAL\" \"$@\"", file.display());
    let real = Path::new(env!("CARGO_BIN_EXE_depaper-processing"));
    let own = stand_in(&folder, "own", real, &script);
    let late = processing(|programs, _| {
        programs.own = own;
        programs.others = vec![real.into()];
    });
    for (source, name) in &SOURCES[..2] {
        assert_all_refuse(&late, *source, &|| with_mode(name, 0o644));
    }
}

#[test]
fn each_program_that_may_not_use_a_file_says_so() {
    let folder = folder("refused");
    let programs = Programs::find();
    let stop = Stop::default();
    // qpdf has the same exit code for a damaged file.
    for (name, script) in [
        ("input", r#"exec "$REAL" /nowhere/in.pdf out.pdf"#),
        (
            "output",
            r#"for last; do :; done; exec "$REAL" --empty "/nowhere/$last""#,
        ),
    ] {
        let qpdf = stand_in(&folder, name, &programs.qpdf, script);
        let processing = processing(|programs, _| programs.qpdf = qpdf);
        let file = &sample("named-greek.pdf").file;
        let result = processing.process(file, Source::Pdf, &settings(always), &stop);
        let (program, reason) = refusal(result, name);
        assert_eq!(program, "qpdf");
        assert!(reason.ends_with(": No such file or directory"), "{reason}");
        let result = processing.facts(&sample("damaged-end.pdf").file, &stop);
        assert_eq!(refusal(result, name).0, "qpdf");
    }
    // Tesseract has the same exit code for a picture without a readable text.
    let script = r#"shift; exec "$REAL" /nowhere/page.pgm "$@""#;
    let tesseract = stand_in(&folder, "tesseract", &programs.tesseract, script);
    let processing = processing(|all, _| {
        all.tesseract = tesseract;
        // It can be at a place where nobody expects programs.
        all.others = vec![programs.tesseract.clone()];
    });
    let file = &sample("photo-profile.jpg").file;
    let result = processing.process(file, Source::Picture, &settings(always), &stop);
    let (program, reason) = refusal(result, "tesseract");
    assert_eq!(program, "tesseract");
    assert!(reason.contains("No such file or directory"), "{reason}");
}

/// Ubuntu has a security profile for qpdf that allows only names which end in
/// `.pdf`. An upload has no such name.
#[test]
fn qpdf_gets_only_names_that_a_security_profile_allows() {
    const PROFILE: &str = r#"for argument; do
case $argument in
--* | *.pdf) ;;
*) echo "qpdf: open $argument: Permission denied" >&2; exit 2 ;;
esac
done
exec "$REAL" "$@""#;
    let folder = folder("profile");
    let qpdf = stand_in(&folder, "qpdf", &Programs::find().qpdf, PROFILE);
    let processing = processing(|programs, limits| {
        programs.qpdf = qpdf;
        limits.folder = folder.join("work");
    });
    let upload = folder.join("0193-upload");
    let link = folder.join("link");
    symlink("0193-upload", &link).unwrap();
    for name in ["named-greek.pdf", "damaged-end.pdf", "form.pdf"] {
        let content = &sample(name).facts.content;
        std::fs::write(&upload, content).unwrap();
        for file in [&upload, &link] {
            let stop = Stop::default();
            let processed = processing.process(file, Source::Pdf, &settings(always), &stop);
            let processed = processed.unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(processed.archive.is_some(), "{name}: {}", processed.report);
            assert!(processing.facts(file, &stop).is_ok(), "{name}");
        }
        // Another name for the same file is no way to change it.
        assert_eq!(&std::fs::read(&upload).unwrap(), content, "{name}");
        assert_eq!(upload.metadata().unwrap().nlink(), 1, "{name}");
    }
}
