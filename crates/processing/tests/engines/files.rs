//! Which type a file has, texts, and programs that are missing.

use std::path::Path;

use depaper_processing::{Error, FileError, Processor, Settings, Source, Stop};

use crate::common::*;

#[test]
fn the_content_decides_and_not_the_name() {
    let folder = folder("types");
    let file = folder.join("letter.txt");
    std::fs::copy(&sample("text.pdf").file, &file).unwrap();
    let identify =
        |file: &Path, name: &str| PROCESSING.identify(file, name, false, &Stop::default());
    let identified = identify(&file, "letter.txt").unwrap();
    assert_eq!(identified.media_type, "application/pdf");
    assert_eq!(identified.processor, Processor::Depaper(Source::Pdf));

    for name in depaper_test_documents::names() {
        let sample = sample(name);
        let identified = identify(&sample.file, name).unwrap();
        // A damaged start hides the type, and then the name counts.
        let is_damaged = name == "damaged-start.pdf";
        let wanted = if is_damaged {
            "application/pdf"
        } else {
            sample.facts.media_type
        };
        assert_eq!(identified.media_type, wanted, "{name}");
    }
}

#[test]
fn a_text_that_only_has_the_name_of_an_option_is_a_file() {
    let file = folder("option").join("--files-from");
    std::fs::write(&file, "a normal text\n").unwrap();
    assert_eq!(
        PROCESSING.media_type(&file, &Stop::default()).unwrap(),
        "text/plain"
    );
}

#[test]
fn random_bytes_are_not_a_document() {
    let file = folder("random").join("upload");
    let bytes: Vec<u8> = (0_u32..4000)
        .map(|n| (n.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    std::fs::write(&file, bytes).unwrap();
    // With the name of a PDF, a repair is tried first.
    for name in ["a.bin", "a.pdf"] {
        let error = PROCESSING
            .identify(&file, name, false, &Stop::default())
            .unwrap_err();
        let reason = error.to_string();
        assert!(
            matches!(error, Error::File(FileError::Unsupported { .. })),
            "{name}: {reason}"
        );
        assert!(
            reason.contains("application/octet-stream"),
            "{name}: {reason}"
        );
    }
}

#[test]
fn an_empty_file_is_refused() {
    let file = folder("empty").join("empty.pdf");
    std::fs::write(&file, "").unwrap();
    let error = PROCESSING
        .identify(&file, "empty.pdf", false, &Stop::default())
        .unwrap_err();
    assert!(matches!(error, Error::File(FileError::Empty)), "{error}");
}

#[test]
fn a_pdf_with_a_damaged_start_is_found_by_its_name() {
    let folder = folder("start");
    let file = folder.join("upload");
    let mut content = sample("text.pdf").facts.content.clone();
    content[..8].copy_from_slice(b"\0\0\0\0\0\0\0\0");
    std::fs::write(&file, content).unwrap();
    let identify = |name| PROCESSING.identify(&file, name, false, &Stop::default());
    assert_eq!(
        identify("letter.pdf").unwrap().media_type,
        "application/pdf"
    );
    assert!(identify("letter.bin").is_err());
    let processed = PROCESSING.process(&file, Source::Pdf, &Settings::default(), &Stop::default());
    assert_eq!(processed.unwrap().page_count, Some(2));
}

#[test]
fn a_text_is_stored_as_it_is_and_never_gets_an_archive_file() {
    let folder = folder("texts");
    let text = "Größe,Preis  €\t5\r\nTür,7\r\n";
    let little: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let files = [
        ("utf-8.csv", text.as_bytes().to_vec()),
        (
            "mark.txt",
            ["\u{feff}".as_bytes(), text.as_bytes()].concat(),
        ),
        ("utf-16.txt", [b"\xff\xfe".to_vec(), little].concat()),
    ];
    let settings = settings(always);
    for (name, content) in files {
        let file = folder.join(name);
        std::fs::write(&file, content).unwrap();
        let identified = PROCESSING
            .identify(&file, name, false, &Stop::default())
            .unwrap();
        assert_eq!(
            identified.processor,
            Processor::Depaper(Source::Text),
            "{name}"
        );
        let processed = PROCESSING.process(&file, Source::Text, &settings, &Stop::default());
        let processed = processed.unwrap();
        assert_eq!(processed.text, text, "{name}");
        assert!(
            processed.archive.is_none() && processed.page_count.is_none(),
            "{name}"
        );
    }
    let file = folder.join("latin-1.csv");
    std::fs::write(&file, b"T\xfcr;7\n").unwrap();
    let processed = PROCESSING.process(&file, Source::Text, &settings, &Stop::default());
    assert_eq!(processed.unwrap().text, "T\u{fffd}r;7\n");
}

/// Another attempt can work, so the error does not blame the document.
#[test]
fn a_file_that_cannot_be_opened_is_not_damaged() {
    let file = folder("gone").join("gone");
    for source in [Source::Text, Source::Pdf, Source::Picture] {
        let processed = PROCESSING.process(&file, source, &settings(always), &Stop::default());
        let error = processed.unwrap_err();
        assert!(
            matches!(error, Error::Installation(_)),
            "{source:?}: {error}"
        );
    }
}

/// The reason names the program, and it does not blame the document.
#[test]
fn a_missing_program_is_not_the_fault_of_the_document() {
    let folder = folder("programs");
    let broken = folder.join("program");
    std::fs::write(&broken, "not a program").unwrap();
    let scan = &sample("scan-gray.pdf").file;
    let process = |change: fn(&mut depaper_processing::Programs, &Path)| {
        let processing = processing(|programs, _| change(programs, &broken));
        let stop = Stop::default();
        let identified = processing.identify(scan, "scan.pdf", false, &stop);
        identified.and_then(|_| processing.process(scan, Source::Pdf, &settings(always), &stop))
    };
    let cases = [
        (
            "qpdf",
            process(|programs, broken| programs.qpdf = broken.into()),
        ),
        (
            "tesseract",
            process(|programs, broken| programs.tesseract = broken.into()),
        ),
        (
            "file",
            process(|programs, broken| programs.file = broken.into()),
        ),
        (
            "PDFium",
            process(|programs, broken| programs.pdfium = broken.into()),
        ),
        (
            "qpdf",
            process(|programs, _| programs.qpdf = "/nonexistent/qpdf".into()),
        ),
    ];
    for (name, processed) in cases {
        let error = processed.unwrap_err();
        let reason = error.to_string();
        assert!(matches!(error, Error::Installation(_)), "{name}: {reason}");
        assert!(
            reason.contains(name) && !reason.contains("damaged"),
            "{name}: {reason}"
        );
    }
    assert!(process(|_, _| {}).is_ok());
}
