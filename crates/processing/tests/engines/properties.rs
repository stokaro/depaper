//! The properties inside a PDF, whatever program has written it, and whoever
//! has sent it.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use depaper_processing::{Error, FileError, InstallationError, Processing, Property, Stop};
use jiff::tz::TimeZone;

use crate::access::{guarded, stand_in};
use crate::archive::pdf_of;
use crate::common::{PROCESSING, folder, processing, sample};
use crate::damage::pages;
use crate::hostile::{stream, zeros};

const PDF: &str = "application/pdf";

fn read(file: &Path) -> Result<Vec<Property>, Error> {
    read_with(&PROCESSING, file, &Stop::default())
}

fn read_with(processing: &Processing, file: &Path, stop: &Stop) -> Result<Vec<Property>, Error> {
    let mut read = processing.properties(&[(file.into(), PDF.into())], &TimeZone::UTC, stop)?;
    read.remove(0)
}

fn is_unreadable(file: &Path) {
    let read = read(file);
    assert!(
        matches!(read, Err(Error::File(_))),
        "{}: {read:?}",
        file.display()
    );
}

/// The same file, written again with these options.
fn rewritten(folder: &Path, name: &str, options: &[&str]) -> PathBuf {
    let output = folder.join(name);
    let mut qpdf = Command::new("qpdf");
    qpdf.arg(&sample("text-properties.pdf").file)
        .args(options)
        .arg(&output);
    assert!(qpdf.status().unwrap().success(), "{name}");
    output
}

#[test]
fn every_kind_of_pdf_shows_its_properties() {
    let original = &sample("text-properties.pdf").file;
    let expected = read(original).unwrap();
    assert_eq!(expected.len(), 14);
    assert_eq!(
        (&*expected[2].key, &*expected[2].value),
        ("title", "The green boat")
    );

    let folder = folder("properties");
    // A usual program of today packs the objects, and an owner can forbid to
    // print.
    let packed = &["--object-streams=generate", "--compress-streams=y"][..];
    let restricted = &["--encrypt", "", "owner", "256", "--print=none", "--"];
    for (name, options) in [("packed.pdf", packed), ("restricted.pdf", restricted)] {
        let file = rewritten(&folder, name, options);
        assert_eq!(read(&file).unwrap(), expected, "{name}");
    }
    // The end is missing, so qpdf looks through the whole file.
    let content = std::fs::read(original).unwrap();
    let cut = folder.join("cut.pdf");
    std::fs::write(&cut, &content[..content.len() - 200]).unwrap();
    match read(&cut) {
        Ok(found) => assert!(found == expected || found.is_empty(), "{found:?}"),
        Err(error) => assert!(matches!(error, Error::File(_)), "{error}"),
    }
}

#[test]
fn a_file_without_readable_properties_has_none() {
    assert_eq!(read(&sample("text.pdf").file).unwrap(), []);
    is_unreadable(&sample("text-properties-broken.pdf").file);
    let folder = folder("no-properties");
    let options = ["--encrypt", "user", "owner", "256", "--"];
    is_unreadable(&rewritten(&folder, "password.pdf", &options));
    for (name, content) in [("empty.pdf", ""), ("text.pdf", "%PDF-1.7\nno objects")] {
        let file = folder.join(name);
        std::fs::write(&file, content).unwrap();
        is_unreadable(&file);
    }
}

/// A stored file is only read. A second name for it would look like a change,
/// and Depaper would read all of it again.
#[test]
fn the_file_stays_as_it_is() {
    let folder = folder("properties-only-read");
    let file = folder.join("stored.pdf");
    std::fs::copy(&sample("text-properties.pdf").file, &file).unwrap();
    let state = |file: &Path| {
        let metadata = file.metadata().unwrap();
        (
            (metadata.ino(), metadata.nlink(), metadata.len()),
            (metadata.mtime(), metadata.mtime_nsec()),
            (metadata.ctime(), metadata.ctime_nsec()),
        )
    };
    let before = state(&file);
    let properties = read(&file).unwrap();
    assert_eq!(state(&file), before);
    // Also if qpdf may not open it.
    let read = read_with(&guarded(&folder), &file, &Stop::default());
    assert_eq!(read.unwrap(), properties);
    assert_eq!(state(&file), before);
}

#[test]
fn a_file_of_a_stranger_does_not_hold_the_server_up() {
    let folder = folder("hostile-properties");
    let with = |name: &str, entry: &str, more: Option<Vec<u8>>| {
        let mut objects = pages(&[Some("Boat")]);
        objects[0] = format!("<</Type/Catalog/Pages 2 0 R{entry}>>");
        let mut objects: Vec<_> = objects.into_iter().map(String::into_bytes).collect();
        objects.extend(more);
        let file = folder.join(name);
        std::fs::write(&file, pdf_of(&objects)).unwrap();
        file
    };
    // The objects of the page have the numbers up to 5.
    let metadata = "/Metadata 6 0 R";
    let long = stream("", &vec![b' '; 5 << 20]);
    is_unreadable(&with("long.pdf", metadata, Some(long)));
    let itself = b"<</Length 6 0 R>>stream\n<a/>\nendstream".to_vec();
    let nested = "<a>".repeat(100_000) + &"</a>".repeat(100_000);
    // The reader of XML would compare each attribute with all others.
    let attributes: String = (0..60_000)
        .map(|number| format!(" b:c{number}=''"))
        .collect();
    let attributes = format!("<a xmlns:b='b'{attributes}/>");
    // One gigabyte. The limit for files ends it.
    let packed = stream("/Filter/FlateDecode", &zeros(1 << 10));
    for (name, entry, more) in [
        ("itself.pdf", "/Metadata 1 0 R", None),
        ("missing.pdf", "/Metadata 99 0 R", None),
        ("number.pdf", "/Metadata 7", None),
        ("length.pdf", metadata, Some(itself)),
        ("nested.pdf", metadata, Some(stream("", nested.as_bytes()))),
        (
            "attributes.pdf",
            metadata,
            Some(stream("", attributes.as_bytes())),
        ),
        ("packed.pdf", metadata, Some(packed)),
    ] {
        let file = with(name, entry, more);
        let start = Instant::now();
        match read(&file) {
            Ok(found) => assert_eq!(found, [], "{name}"),
            Err(error) => println!("{name}: {error}"),
        }
        assert!(start.elapsed() < Duration::from_secs(4), "{name}");
    }
}

/// The caller must know whether the file or the installation is the reason.
#[test]
fn a_program_that_does_not_work_is_not_the_fault_of_the_file() {
    let folder = folder("properties-program");
    let file = &sample("text-properties.pdf").file;
    let refuse = "echo \"qpdf: open $2: Permission denied\" >&2; exit 2";
    let wait = "sleep 60";
    let refusing = stand_in(&folder, "refusing", Path::new("qpdf"), refuse);
    let waiting = stand_in(&folder, "waiting", Path::new("qpdf"), wait);
    for program in [refusing, waiting, "/nonexistent/qpdf".into()] {
        let name = program.display().to_string();
        let start = Instant::now();
        let own = processing(|programs, _| programs.qpdf = program);
        let read = read_with(&own, file, &Stop::default());
        assert!(
            matches!(read, Err(Error::Installation(_))),
            "{name}: {read:?}"
        );
        assert!(start.elapsed() < Duration::from_secs(20), "{name}");
    }
    let missing = read(&folder.join("missing.pdf"));
    let refused = matches!(
        missing,
        Err(Error::Installation(InstallationError::NoAccess { .. }))
    );
    assert!(refused, "{missing:?}");
    let stop = Stop::default();
    stop.stop();
    let stopped = read_with(&PROCESSING, file, &stop);
    assert!(matches!(stopped, Err(Error::Canceled)), "{stopped:?}");
    assert!(!matches!(stopped, Err(Error::File(FileError::Defect))));
}

/// A document has an original and an archive file, and its reader waits for
/// both.
#[test]
fn all_files_of_a_document_share_the_time() {
    let folder = folder("properties-time");
    let files = ["original.pdf", "archive.pdf"].map(|name| {
        let file = folder.join(name);
        std::fs::copy(&sample("text-properties.pdf").file, &file).unwrap();
        (file, PDF.to_owned())
    });
    let both = PROCESSING
        .properties(&files, &TimeZone::UTC, &Stop::default())
        .unwrap();
    assert_eq!(both.len(), 2);
    for read in both {
        assert_eq!(read.unwrap().len(), 14);
    }

    let slow = stand_in(&folder, "slow", Path::new("qpdf"), "sleep 60");
    let limited = processing(|programs, limits| {
        programs.qpdf = slow;
        limits.short_time = Duration::from_secs(2);
    });
    let start = Instant::now();
    let both = limited
        .properties(&files, &TimeZone::UTC, &Stop::default())
        .unwrap();
    let time = start.elapsed();
    assert!(both.len() == 2 && both.iter().all(Result::is_err));
    assert!(time < Duration::from_millis(3900), "{time:?}");
}
