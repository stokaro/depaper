//! The text of PDFs and the four ways to use text recognition.

use std::path::PathBuf;

use depaper_processing::{
    ArchiveFiles, Error, Languages, Mode, Output, Pages, Processing, SettingsError, Stop,
};

use crate::common::*;

fn is_recognized(processed: &depaper_processing::Processed) -> bool {
    processed.report.pages.iter().any(|page| page.is_recognized)
}

#[test]
fn a_digital_pdf_keeps_its_own_text_and_needs_no_archive_file() {
    for name in depaper_test_documents::names().filter(|name| name.starts_with("producer-")) {
        let sample = sample(name);
        let processed = process(name, |_| {});
        assert_eq!(
            found(words(&sample.facts), &processed.text),
            1.0,
            "{name}: {}",
            processed.text
        );
        assert_eq!(
            processed.page_count,
            Some(sample.facts.pages.len()),
            "{name}"
        );
        assert!(
            processed.archive.is_none() && !is_recognized(&processed),
            "{name}"
        );
    }
}

#[test]
fn the_archive_file_of_a_digital_pdf_has_the_same_words() {
    for name in [
        "producer-chrome-arabic.pdf",
        "producer-chrome-hebrew.pdf",
        "producer-latex.pdf",
    ] {
        let sample = sample(name);
        let processed = process(name, always);
        assert_eq!(
            found(words(&sample.facts), &processed.text),
            1.0,
            "{name}: {}",
            processed.text
        );
        let archive = assert_archive(&processed, Output::PdfA2);
        let facts = PROCESSING.facts(&archive, &Stop::default()).unwrap();
        assert_eq!(
            found(words(&sample.facts), &facts.text()),
            1.0,
            "{name}: {}",
            facts.text()
        );
    }
}

#[test]
fn fifty_letters_are_not_a_text_and_fifty_one_are() {
    let processed = process("text-51-letters.pdf", |_| {});
    assert_eq!(processed.text.chars().count(), 51);
    assert!(!is_recognized(&processed) && processed.archive.is_none());
    let processed = process("text-50-letters.pdf", |_| {});
    assert!(is_recognized(&processed) && processed.archive.is_some());
    assert_eq!(
        found(words(&sample("text-50-letters.pdf").facts), &processed.text),
        1.0
    );
}

#[test]
fn a_scan_gets_its_text_from_the_recognition() {
    let scan = words(&sample("scan-gray.pdf").facts).join(" ");
    let processed = process("scan-gray.pdf", |_| {});
    assert!(
        found(scan.split(' '), &processed.text) > 0.97,
        "{}",
        processed.text
    );
    let archive = assert_archive(&processed, Output::PdfA2);
    assert!(found(scan.split(' '), &see(&archive).text) > 0.97);

    let processed = process("scan-gray.pdf", |settings| settings.mode = Mode::Off);
    assert_eq!(processed.text, "");
    let archive = assert_archive(&processed, Output::PdfA2);
    assert_eq!(see(&archive).text.trim(), "");

    let never = |settings: &mut depaper_processing::Settings| {
        settings.archive_files = ArchiveFiles::Never;
    };
    let processed = process("scan-gray.pdf", never);
    assert!(processed.archive.is_none());
    assert!(found(scan.split(' '), &processed.text) > 0.97);
}

#[test]
fn the_mark_of_a_tagged_file_is_not_a_text() {
    let sample = sample("scan-tagged.pdf");
    assert!(
        PROCESSING
            .facts(&sample.file, &Stop::default())
            .unwrap()
            .is_tagged
    );
    let processed = process("scan-tagged.pdf", |_| {});
    assert!(
        found(words(&sample.facts), &processed.text) > 0.97,
        "{}",
        processed.text
    );
}

/// The first page has a text, and the others are scans.
#[test]
fn pages_without_text_are_read_only_for_an_archive_file() {
    let sample = sample("mixed.pdf");
    let page = |number: usize| texts(&sample.facts.pages[number].words);
    let processed = process("mixed.pdf", |_| {});
    assert_eq!(found(page(0), &processed.text), 1.0);
    assert_eq!(processed.text.split_whitespace().count(), page(0).len());
    let processed = process("mixed.pdf", always);
    let read: Vec<_> = processed
        .report
        .pages
        .iter()
        .map(|page| page.is_recognized)
        .collect();
    assert_eq!(read, [false, true, true]);
    assert!(
        found(words(&sample.facts), &processed.text) > 0.97,
        "{}",
        processed.text
    );
}

#[test]
fn force_reads_each_page_from_its_picture() {
    let sample = sample("text.pdf");
    let force = |settings: &mut depaper_processing::Settings| settings.mode = Mode::Force;
    let processed = process("text.pdf", force);
    assert!(processed.archive.is_none() && is_recognized(&processed));
    assert!(
        found(words(&sample.facts), &processed.text) > 0.97,
        "{}",
        processed.text
    );
    let processed = process("text.pdf", |settings| {
        force(settings);
        always(settings);
    });
    assert!(
        processed
            .report
            .pages
            .iter()
            .all(|page| page.picture.is_some())
    );
    let archive = assert_archive(&processed, Output::PdfA2);
    assert!(found(words(&sample.facts), &see(&archive).text) > 0.97);
}

/// The invisible text of an earlier program is wrong on this scan.
#[test]
fn redo_replaces_an_earlier_recognition() {
    let sample = sample("scan-old-text.pdf");
    let wrong = texts(&sample.facts.pages[0].wrong_words);
    let processed = process("scan-old-text.pdf", |_| {});
    assert!(
        found(wrong.clone(), &processed.text) > 0.9,
        "{}",
        processed.text
    );

    for output in [Output::PdfA2, Output::Pdf] {
        let processed = process("scan-old-text.pdf", |settings| {
            always(settings);
            settings.mode = Mode::Redo;
            settings.output = output;
        });
        let archive = assert_archive(&processed, output);
        for text in [&processed.text, &see(&archive).text] {
            assert!(
                found(words(&sample.facts), text) > 0.95,
                "{output:?}: {text}"
            );
            assert!(found(wrong.clone(), text) < 0.1, "{output:?}: {text}");
        }
    }
}

/// The recognition does not read what is already there as a text.
#[test]
fn redo_keeps_visible_text_and_does_not_repeat_it() {
    let sample = sample("text.pdf");
    let processed = process("text.pdf", |settings| {
        always(settings);
        settings.mode = Mode::Redo;
    });
    let wanted = words(&sample.facts);
    assert_eq!(found(wanted.clone(), &processed.text), 1.0);
    let count = processed.text.split_whitespace().count();
    assert!(
        count <= wanted.len() + 3,
        "{count} words: {}",
        processed.text
    );
    assert!(
        processed
            .report
            .pages
            .iter()
            .all(|page| page.picture.is_none())
    );
    let archive = assert_archive(&processed, Output::PdfA2);
    let count = see(&archive).text.split_whitespace().count();
    assert!(count <= wanted.len() + 3, "{count} words");
}

#[test]
fn the_limit_for_pages_holds_only_for_the_recognition() {
    let processed = process("scan-black-white.pdf", |settings| {
        settings.pages = Pages::first(1)
    });
    let read: Vec<_> = processed
        .report
        .pages
        .iter()
        .map(|page| page.is_recognized)
        .collect();
    assert_eq!(read, [true, false, false]);
    let archive = assert_archive(&processed, Output::PdfA2);
    let seen = see(&archive);
    assert_eq!(seen.pages.len(), 3);
    assert!(!seen.pages[0].words.is_empty() && seen.pages[1].words.is_empty());
    let facts = &sample("scan-black-white.pdf").facts;
    let share = |page: usize| found(texts(&facts.pages[page].words), &processed.text);
    assert!(share(0) > 0.95 && share(1) < 0.2 && share(2) < 0.2);

    // The own text of a later page still counts.
    let processed = process("text.pdf", |settings| {
        always(settings);
        (settings.pages, settings.mode) = (Pages::first(1), Mode::Force);
    });
    assert!(found(words(&sample("text.pdf").facts), &processed.text) > 0.97);
}

#[test]
fn other_scripts_are_found_in_the_archive_file() {
    let pages = [
        ("page-arabic.png", 0.8),
        ("page-hebrew.png", 0.9),
        // Each line without its numbers is one word there, and one wrong letter
        // makes the line a wrong word.
        ("page-chinese.png", 0.5),
        ("page-japanese.png", 0.5),
    ];
    for (name, least) in pages {
        let processed = process(name, |_| {});
        let wanted = words(&sample(name).facts).join(" ");
        assert!(
            found(wanted.split(' '), &processed.text) >= least,
            "{name}: {}",
            processed.text
        );
        let archive = assert_archive(&processed, Output::PdfA2);
        // What Tesseract read must survive the way through the invisible text.
        let facts = PROCESSING.facts(&archive, &Stop::default()).unwrap().text();
        for (reader, text) in [("PDFium", facts), ("Poppler", see(&archive).text)] {
            let share = if ["page-chinese.png", "page-japanese.png"].contains(&name) {
                // Each program has an own idea of the spaces between numbers
                // and these letters.
                let letters = |text: &str| text.split_whitespace().collect::<String>();
                f64::from(u8::from(letters(&processed.text) == letters(&text)))
            } else {
                found(processed.text.split_whitespace(), &text)
            };
            // Poppler can join a number with the Arabic word beside it.
            assert!(share > 0.8, "{name}, {reader}, {share}: {text}");
        }
        assert!(!processed.text.contains(['\u{200e}', '\u{200f}']));
    }
    // A search for a short word finds the document.
    let chinese = process("page-chinese.png", |_| {}).text;
    assert!(
        chinese.contains("会议") && chinese.contains("图书馆"),
        "{chinese}"
    );
    let japanese = process("page-japanese.png", |_| {}).text;
    assert!(
        japanese.contains("会議") && japanese.contains("図書館"),
        "{japanese}"
    );
}

#[test]
fn two_languages_are_read_together() {
    let processed = process("text-languages.pdf", |settings| {
        settings.mode = Mode::Force;
        settings.languages = Languages::parse("eng+deu+fra").unwrap();
        settings.pages = Pages::first(3);
    });
    let pages = &sample("text-languages.pdf").facts.pages;
    let wanted = pages[..3].iter().flat_map(|page| texts(&page.words));
    assert!(found(wanted, &processed.text) > 0.95, "{}", processed.text);
}

#[test]
fn a_language_without_data_has_its_name_in_the_error() {
    let languages = Languages::parse("eng+pol").unwrap();
    let missing = |languages: &str| {
        let languages = Languages::parse(languages).unwrap();
        PROCESSING.missing_languages(&languages, &Stop::default())
    };
    assert_eq!(missing("eng+pol+deu+ces").unwrap(), ["pol", "ces"]);
    assert_eq!(missing("deu+eng").unwrap(), [""; 0]);
    let processed = try_process("scan-gray.pdf", |settings| {
        settings.languages = languages.clone()
    });
    let error = processed.unwrap_err();
    let is_missing = matches!(
        &error,
        Error::Settings(SettingsError::MissingLanguage { language }) if language == "pol"
    );
    assert!(is_missing, "{error}");
    // A file that needs no recognition does not need the language.
    assert!(try_process("text.pdf", |settings| settings.languages = languages).is_ok());
}

/// The container keeps the data of added languages in another folder.
#[test]
fn languages_can_be_in_two_folders() {
    let usual = std::env::var_os("TESSDATA_PREFIX").map_or_else(
        || "/usr/share/tesseract-ocr/5/tessdata".into(),
        PathBuf::from,
    );
    let added = folder("added-languages");
    std::fs::create_dir(added.join("script")).unwrap();
    for name in ["xyz", "script/Xyz"] {
        let file = added.join(format!("{name}.traineddata"));
        std::fs::copy(usual.join("deu.traineddata"), file).unwrap();
    }
    // An administrator can keep the data at another place.
    let elsewhere = folder("languages-elsewhere").join("data");
    std::fs::rename(added.join("xyz.traineddata"), &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, added.join("xyz.traineddata")).unwrap();
    let mut processing = processing(|_, _| {});
    let languages = Languages::parse("eng+xyz+script/Xyz").unwrap();
    let missing = |processing: &Processing| {
        let missing = processing.missing_languages(&languages, &Stop::default());
        missing.unwrap()
    };
    assert_eq!(missing(&processing), ["xyz", "script/Xyz"]);
    processing.add_languages(&usual, &added).unwrap();
    assert_eq!(missing(&processing), [""; 0]);

    let sample = sample("scan-gray.pdf");
    let settings = settings(|settings| settings.languages = languages.clone());
    let processed = processing.process(
        &sample.file,
        source("scan-gray.pdf"),
        &settings,
        &Stop::default(),
    );
    let processed = processed.unwrap();
    let wanted = texts(&sample.facts.pages[0].words);
    assert!(found(wanted, &processed.text) > 0.9, "{}", processed.text);
}

/// With these languages, Tesseract is sure that a few of the shapes are words.
#[test]
fn a_pattern_is_not_a_text() {
    let processed = process("odd-pattern.pdf", |settings| {
        settings.languages = Languages::parse("deu+eng+fra+ita+spa").unwrap();
    });
    assert_eq!(processed.text, "");
    let report = &processed.report.pages[0];
    assert_eq!(report.turned, 0);
    let warnings = report.warnings.join("\n");
    assert!(warnings.contains("sure of only"), "{warnings}");
}

#[test]
fn a_document_without_text_is_not_an_error() {
    let processed = process("scan-empty.pdf", |_| {});
    assert_eq!(processed.text, "");
    assert!(
        processed
            .report
            .warnings
            .iter()
            .any(|warning| warning.contains("no text"))
    );
}

/// The reference stores such lines too.
#[test]
fn an_empty_line_separates_parts_of_a_page() {
    let text = process("text-links.pdf", |_| {}).text;
    let part = "The price list is on the web.\n\nThe rules are on the next page.\n\n";
    assert!(text.contains(part), "{text}");
    // The lines of a paragraph stay together.
    let text = process("text.pdf", |_| {}).text;
    let part = "checked the boiler, the\npump and the six radiators";
    assert!(text.contains(part), "{text}");
    assert!(!text.contains("\n\n\n"), "{text}");
}
