//! Real files of Microsoft Word, see `tools/install-word-files.sh`.

use depaper_processing::{Output, Source, Stop};

use crate::common::*;

/// One of the most common sources of a PDF. A page that becomes a picture is a
/// reason to change Depaper, not to leave the file out.
#[test]
fn a_pdf_of_word_stays_as_it_is_in_the_archive_file() {
    let folder = folder("word");
    let files = std::fs::read_dir(installed("word-files")).expect("the files of Word");
    let mut files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    files.sort();
    let (mut archives, mut wrong) = (Vec::new(), Vec::new());
    for file in &files {
        let name = file.file_name().unwrap().to_str().unwrap();
        let settings = settings(always);
        let processed = PROCESSING.process(file, Source::Pdf, &settings, &Stop::default());
        let processed = processed.unwrap_or_else(|error| panic!("{name}: {error}"));
        let pictures = processed.report.pages.iter();
        wrong.extend(
            pictures.filter_map(|page| Some(format!("{name}: {}", page.picture.as_ref()?))),
        );
        // The page in Japanese is only a picture, and Depaper reads it.
        let seen = see(file).text;
        if !seen.trim().is_empty() {
            let share = found(seen.split_whitespace(), &processed.text);
            assert_eq!(share, 1.0, "{name}");
            // The order in which Word wrote the letters. The footer is first.
            // Poppler joins two words of one file, so spaces do not count.
            let written = run("pdftotext", &["-raw", file.to_str().unwrap(), "-"]);
            let letters = |text: &str| text.split_whitespace().collect::<String>();
            let written = letters(&String::from_utf8(written).unwrap());
            assert_eq!(letters(&processed.text), written, "{name}");
        }
        let archive = folder.join(name);
        std::fs::copy(processed.archive.expect(name), &archive).unwrap();
        let changes = differences(file, &archive, &processed.report.pages);
        wrong.extend(changes.iter().map(|change| format!("{name}: {change}")));
        archives.push(archive);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(archives.len(), 14);
    assert_valid(Output::PdfA2, &archives);
}
