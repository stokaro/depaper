//! A file that a program may not open is not a damaged file. The import keeps
//! the first one and gives up the second one, so they must not be mixed up.

use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use depaper_processing::{Error, InstallationError, Preview, Processing, Programs, Source, Stop};

use crate::archive::pdf_of;
use crate::common::{always, folder, processing, sample, settings};

/// A script in the place of a program. `REAL` is the real one.
fn stand_in(folder: &Path, name: &str, real: &Path, script: &str) -> PathBuf {
    let path = folder.join(name);
    let script = format!("#!/bin/sh\nREAL='{}'\n{script}\n", real.display());
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    path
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
    let own = Path::new(env!("CARGO_BIN_EXE_depaper-processing"));
    let own = stand_in(&folder, "own", own, &script);
    let late = processing(|programs, _| programs.own = own);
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
    let processing = processing(|programs, _| programs.tesseract = tesseract);
    let file = &sample("photo-profile.jpg").file;
    let result = processing.process(file, Source::Picture, &settings(always), &stop);
    let (program, reason) = refusal(result, "tesseract");
    assert_eq!(program, "tesseract");
    assert!(reason.contains("No such file or directory"), "{reason}");
}

/// PDFium has read the file already. The question whether an empty page is a
/// damage only explains it.
#[test]
fn an_empty_page_does_not_need_an_answer_of_qpdf() {
    let folder = folder("no-answer");
    let file = folder.join("empty.pdf");
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 200 200]>>",
        "<</Type/Page/Parent 2 0 R>>",
    ];
    std::fs::write(&file, pdf_of(&objects)).unwrap();
    let called = folder.join("called");
    let script = format!("touch '{}'\nkill -9 $$", called.display());
    let qpdf = stand_in(&folder, "dying", &Programs::find().qpdf, &script);
    let processing = processing(|programs, _| programs.qpdf = qpdf);
    let facts = processing.facts(&file, &Stop::default()).unwrap();
    assert_eq!((facts.pages, facts.damage), (vec![String::new()], vec![]));
    assert!(called.exists());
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
