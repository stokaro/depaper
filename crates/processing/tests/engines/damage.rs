//! Damaged files are read as far as possible, and the report says what is
//! missing.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use depaper_processing::{ArchiveFiles, Processed, Programs, Source, Stop};

use crate::access::stand_in;
use crate::archive::pdf_of;
use crate::common::{PROCESSING, folder, processing, see, settings};

const WORDS: [&str; 3] = ["Boathouse", "Sandwiches", "Storeroom"];

/// The objects of a file with these pages. A page without a word is empty. The
/// catalog has the number 1, the tree 2, the font 3, and the pages follow.
pub fn pages(words: &[Option<&str>]) -> Vec<String> {
    let first = 4;
    let numbers = first..first + words.len();
    let kids: Vec<_> = numbers.map(|number| format!("{number} 0 R")).collect();
    let (kids, count) = (kids.join(" "), words.len());
    let mut objects = vec![
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        format!("<</Type/Pages/Kids[{kids}]/Count {count}/MediaBox[0 0 400 200]>>"),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_owned(),
    ];
    let mut content = first + count;
    for word in words {
        let entries = word.map_or_else(String::new, |_| {
            content += 1;
            let number = content - 1;
            format!("/Contents {number} 0 R/Resources<</Font<</F 3 0 R>>>>")
        });
        objects.push(format!("<</Type/Page/Parent 2 0 R{entries}>>"));
    }
    for word in words.iter().flatten() {
        // A few letters are not a text.
        let line = format!("The {word} is open on every second Friday of the month");
        let content = format!("BT /F 14 Tf 20 100 Td ({line}) Tj ET");
        objects.push(format!(
            "<</Length {}>>stream\n{content}\nendstream",
            content.len()
        ));
    }
    objects
}

fn three_pages() -> Vec<String> {
    pages(&WORDS.map(Some))
}

fn processed(file: &Path, archive_files: ArchiveFiles) -> Processed {
    let settings = settings(|settings| settings.archive_files = archive_files);
    let processed = PROCESSING.process(file, Source::Pdf, &settings, &Stop::default());
    processed.unwrap_or_else(|error| panic!("{} {archive_files:?}: {error}", file.display()))
}

/// PDFium believes the number that the file says.
#[test]
fn a_wrong_number_of_pages_loses_no_page() {
    let folder = folder("page-count");
    let changed = |name: &str, from: &str, to: &str, more: &[&str]| {
        let mut objects = three_pages();
        assert!(objects[1].contains(from), "{from}");
        objects[1] = objects[1].replace(from, to);
        objects.extend(more.iter().map(|object| (*object).to_owned()));
        let file = folder.join(name);
        std::fs::write(&file, pdf_of(&objects)).unwrap();
        file
    };
    let all = "[4 0 R 5 0 R 6 0 R]/Count 3";
    // What the report says. PDFium reads the last one without a problem.
    let files: [(PathBuf, Option<&str>); 7] = [
        (changed("right.pdf", all, all, &[]), None),
        (
            changed("one.pdf", "Count 3", "Count 1", &[]),
            Some("it says that it has 1 pages, and it has 3"),
        ),
        (
            changed("two.pdf", "Count 3", "Count 2", &[]),
            Some("it says that it has 2 pages, and it has 3"),
        ),
        (
            changed("four.pdf", "Count 3", "Count 4", &[]),
            Some("it says that it has 4 pages, and it has 3"),
        ),
        (
            changed("seven.pdf", "Count 3", "Count 7", &[]),
            Some("it says that it has 7 pages, and it has 3"),
        ),
        (
            // Nobody has these pages.
            changed(
                "lost.pdf",
                all,
                "[4 0 R 5 0 R 90 0 R 6 0 R 91 0 R]/Count 5",
                &[],
            ),
            Some("3 of its 5 pages can be read"),
        ),
        (
            changed(
                "parts.pdf",
                all,
                "[4 0 R 10 0 R]/Count 3",
                &["<</Type/Pages/Parent 2 0 R/Kids[5 0 R 6 0 R]/Count 1>>"],
            ),
            Some(""),
        ),
    ];
    for (file, said) in files {
        let original = std::fs::read(&file).unwrap();
        for archive_files in [
            ArchiveFiles::Never,
            ArchiveFiles::Auto,
            ArchiveFiles::Always,
        ] {
            let processed = processed(&file, archive_files);
            let case = format!("{} {archive_files:?}: {processed:?}", file.display());
            assert_eq!(processed.page_count, Some(3), "{case}");
            for word in WORDS {
                assert!(processed.text.contains(word), "{case}");
            }
            let wanted = archive_files == ArchiveFiles::Always;
            assert_eq!(processed.archive.is_some(), wanted, "{case}");
            if let Some(archive) = &processed.archive {
                let seen = see(archive);
                assert_eq!(seen.pages.len(), 3, "{case}");
                for (page, word) in seen.pages.iter().zip(WORDS) {
                    assert!(page.words.iter().any(|seen| seen.text == word), "{case}");
                }
            }
            let warnings = processed.report.warnings.join("\n");
            assert!(said.is_some() || warnings.is_empty(), "{case}");
            assert!(warnings.contains(said.unwrap_or_default()), "{case}");
        }
        assert!(std::fs::read(&file).unwrap() == original);
    }
}

/// PDFium has read the file already, so nothing is lost without the answer.
#[test]
fn a_question_to_qpdf_never_ends_an_import() {
    let folder = folder("no-answer");
    let file = folder.join("empty.pdf");
    std::fs::write(&file, pdf_of(&pages(&[None]))).unwrap();
    for (name, script) in [
        ("dying", "kill -9 $$"),
        ("hanging", "exec sleep 600"),
        ("confused", "echo 'what is this'\nexit 7"),
        ("missing", "exec /nowhere"),
    ] {
        let called = folder.join(format!("{name}-called"));
        let script = format!("echo x >> '{}'\n{script}", called.display());
        let qpdf = stand_in(&folder, name, &Programs::find().qpdf, &script);
        let processing = processing(|programs, limits| {
            programs.qpdf = qpdf;
            limits.short_time = Duration::from_secs(12);
        });
        let start = Instant::now();
        let facts = processing.facts(&file, &Stop::default());
        let facts = facts.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(facts.pages, [""], "{name}");
        assert_eq!(facts.damage, [""; 0], "{name}");
        // One question is about the number of pages, one about the empty page.
        assert_eq!(std::fs::read_to_string(called).unwrap(), "x\nx\n", "{name}");
        assert!(start.elapsed() < Duration::from_secs(12), "{name}");
    }
}

#[test]
fn a_file_that_only_pdfium_reads_is_not_called_repaired() {
    let folder = folder("only-pdfium");
    let file = folder.join("empty.pdf");
    std::fs::write(&file, pdf_of(&pages(&[Some(WORDS[0]), None]))).unwrap();
    let script = "echo 'a.pdf: nothing fits here' >&2\nexit 2";
    let qpdf = stand_in(&folder, "refusing", &Programs::find().qpdf, script);
    let processing = processing(|programs, _| programs.qpdf = qpdf);
    let facts = processing.facts(&file, &Stop::default()).unwrap();
    assert_eq!(facts.damage.len(), 2, "{:?}", facts.damage);
    let start = "the file is damaged and was read as far as possible: qpdf: ";
    assert!(facts.damage[0].starts_with(start), "{:?}", facts.damage);
    assert_eq!(facts.damage[1], "page 2: it is empty");
}
