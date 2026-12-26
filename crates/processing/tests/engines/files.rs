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
        PROCESSING
            .media_type(&file, "--files-from", false, &Stop::default())
            .unwrap(),
        "text/plain"
    );
}

/// `file` looks at the first words, and takes many texts for something else.
#[test]
fn a_text_is_a_text_whatever_its_first_words_are() {
    let folder = folder("first-words");
    let texts = [
        ("fortran", "C 4711 is the number of your contract.\n"),
        ("shell", "#!/bin/sh\necho Hello\n"),
        ("python", "#!/usr/bin/python3\nprint(4711)\n"),
        ("c", "#include <stdio.h>\nint main(void) { return 0; }\n"),
        (
            "patch",
            "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-1\n+2\n",
        ),
        ("tex", "\\documentclass{letter}\n\\begin{document}\nHello\n"),
        ("man", ".TH LETTER 1\nThe letter.\n"),
        ("font", "OTTO GmbH, Hamburg\nYour order from Monday.\n"),
        ("plotter", "PS The keys are in the kitchen.\n"),
        ("picture", "P1 The first page is missing.\n"),
        ("mails", "From the house in the street you see the sea.\n"),
        ("news", "Article 5 of the contract is new.\n"),
    ];
    let mut unchanged = Vec::new();
    for (name, text) in texts {
        let file = folder.join(name);
        std::fs::write(&file, text).unwrap();
        if type_of_file(&file) == "text/plain" {
            unchanged.push(name);
        }
        for name in ["letter.txt", "Letter to Dr. Smith"] {
            let identified = PROCESSING.identify(&file, name, false, &Stop::default());
            let identified = identified.unwrap_or_else(|error| panic!("{text:?}: {error}"));
            assert_eq!(identified.media_type, "text/plain", "{text:?}");
            assert_eq!(identified.processor, Processor::Depaper(Source::Text));
        }
        let processed =
            PROCESSING.process(&file, Source::Text, &Settings::default(), &Stop::default());
        assert_eq!(processed.unwrap().text, text);
        // Its name says that it is not a letter.
        let identified = PROCESSING.identify(&file, "file.sh", false, &Stop::default());
        assert_eq!(identified.is_err(), !unchanged.contains(&name), "{text:?}");
    }
    // Another version of `file` can have better rules, but not for everything.
    assert!(unchanged.len() < texts.len() / 2, "{unchanged:?}");
}

#[test]
fn a_name_makes_no_text_of_another_file() {
    let folder = folder("no-text");
    let sample = |name| sample(name).facts.content.clone();
    let program = std::fs::read(env!("CARGO_BIN_EXE_depaper-processing")).unwrap();
    // The start is a script, and `file` does not look at the end of a large file.
    let mut archive = b"#!/bin/sh\nexit 0\n".to_vec();
    archive.extend(b"# a comment\n".repeat(1 << 20));
    let end = archive.len();
    archive.extend([0, 1, 2, 3]);
    let files = [
        ("program", program[..1 << 20].to_vec(), None),
        ("picture", sample("page.png"), Some("image/png")),
        ("document", sample("text.pdf"), Some("application/pdf")),
        ("page", b"<!DOCTYPE html><html><p>Hello</p></html>".to_vec(), None),
        ("data", br#"{"name": "letter", "number": 4711}"#.to_vec(), None),
        ("drawing", br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#.to_vec(), None),
        ("script", archive.clone(), None),
        ("comments", archive[..end].to_vec(), Some("text/plain")),
        ("rich", br"{\rtf1\ansi Hello}".to_vec(), Some("text/rtf")),
        ("old rich", br"{\rtf\ansi Hello}".to_vec(), Some("text/rtf")),
        ("table", b"a,b,c\n1,2,3\n4,5,6\n7,8,9\n".to_vec(), Some("text/csv")),
        (
            "mail",
            b"From: a@example.org\nTo: b@example.org\nSubject: Hello\nDate: Mon, 23 Dec 2013 10:00:00 +0000\n\nHello\n"
                .to_vec(),
            Some("message/rfc822"),
        ),
    ];
    for (name, content, wanted) in files {
        let file = folder.join(name);
        std::fs::write(&file, content).unwrap();
        let identified = PROCESSING.identify(&file, "letter.txt", true, &Stop::default());
        let found = identified.as_ref().ok().map(|found| &*found.media_type);
        assert_eq!(found, wanted, "{name}: {identified:?}");
    }
}

/// `file` knows a mail only by some names in its first line. The name of the file helps, and a
/// text with another name stays a text.
#[test]
fn a_mail_can_begin_with_any_line_of_its_header() {
    let folder = folder("first-line");
    let end = "From: a@example.org\nSubject: Hello\n\nFrom Monday on, all is new.\n";
    let mailbox = "From a@example.org Mon Dec 23 10:00:00 2013\n";
    for (start, is_mail) in [
        ("MIME-Version: 1.0\n", true),
        ("Message-ID: <4711@example.org>\n", true),
        ("DKIM-Signature: v=1; a=rsa-sha256;\n\tb=abc\n", true),
        ("X-Mozilla-Status: 0001\n", true),
        ("To: b@example.org\n", true),
        (mailbox, true),
        ("Dear all,\n", false),
        ("Note: x\n\n", false),
    ] {
        let file = folder.join("upload");
        let type_of = |content: &str, name: &str| {
            std::fs::write(&file, content).unwrap();
            let found = PROCESSING.media_type(&file, name, false, &Stop::default());
            found.unwrap()
        };
        let content = format!("{start}{end}");
        let found = type_of(&content, "a mail.EML");
        assert_eq!(found == "message/rfc822", is_mail, "{start}: {found}");
        let many = format!("{mailbox}{end}\n{mailbox}{end}");
        assert_ne!(type_of(&many, "folder.eml"), "message/rfc822");
        if start.starts_with("X-") {
            assert_eq!(type_of(&content, "notes.txt"), "text/plain");
        }
    }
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
