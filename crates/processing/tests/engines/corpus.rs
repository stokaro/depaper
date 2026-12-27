//! The public test files of veraPDF. Most of them have one deliberate error, so
//! they show what a converter must not take over.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use depaper_processing::{Error, FileError, Mode, Output, Source, Stop};

use crate::common::*;

/// PDFium draws these originals as the archive files look, and each file was
/// looked at. Poppler does something else with the original:
const POPPLER_DIFFERS: [&str; 15] = [
    // It does not draw the button.
    "PDF_A-1b/6.5 Annotations/6.5.3 Annotation dictionaries/veraPDF test suite 6-5-3-t01-pass-a.pdf",
    "TWG test files/TWG test suite A012-pdfa1-pass-a.pdf",
    // It reads color values above 1 as black or white, and not as 1.
    "PDF_UA-1/7.20 XObjects/7.20-t02-fail-a.pdf",
    // It draws the frame of an empty field for a signature.
    "PDF_A-1b/6.9 Interactive Forms/veraPDF test suite 6-9-t01-fail-b.pdf",
    // It makes an own drawing for a note that has none. The report names these
    // notes.
    "PDF_A-2b/6.3 Annotations/6.3.2 Annotation dictionaries/veraPDF test suite 6-3-2-t01-fail-i.pdf",
    "PDF_A-2b/6.3 Annotations/6.3.3 Annotation appearances/veraPDF test suite 6-3-3-t01-fail-d.pdf",
    "PDF_A-2b/6.3 Annotations/6.3.3 Annotation appearances/veraPDF test suite 6-3-3-t01-fail-h.pdf",
    "PDF_A-2b/6.3 Annotations/6.3.3 Annotation appearances/veraPDF test suite 6-3-3-t01-fail-m.pdf",
    "PDF_A-2b/6.3 Annotations/6.3.3 Annotation appearances/veraPDF test suite 6-3-3-t01-fail-o.pdf",
    "PDF_A-4/6.3 Annotations/6.3.2 Annotation dictionaries/veraPDF test suite 6-3-2-t01-fail-i.pdf",
    "PDF_A-4/6.3 Annotations/6.3.3 Annotation appearances/veraPDF test suite 6-3-3-t01-fail-d.pdf",
    "PDF_A-4/6.3 Annotations/6.3.3 Annotation appearances/veraPDF test suite 6-3-3-t01-fail-h.pdf",
    "PDF_A-4/6.3 Annotations/6.3.3 Annotation appearances/veraPDF test suite 6-3-3-t01-fail-m.pdf",
    "PDF_A-4/6.3 Annotations/6.3.3 Annotation appearances/veraPDF test suite 6-3-3-t01-fail-o.pdf",
    "PDF_A-4f/6.3 Annotations/6.3.3 Annotation appearances/veraPDF test suite 6-3-3-t01-fail-a.pdf",
];

fn pdfs(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            pdfs(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "pdf") {
            files.push(path);
        }
    }
}

/// `cargo xtask corpus` sets `DEPAPER_CORPUS`, the folder with the files, and `DEPAPER_CORPUS_PART`,
/// the part of PDF/A: 1, 2 or 3.
#[test]
#[ignore = "run it with cargo xtask corpus <part>"]
fn all_files_of_verapdf_become_valid_and_keep_their_look() {
    let corpus = std::env::var_os("DEPAPER_CORPUS").expect("DEPAPER_CORPUS is a folder");
    let output = match std::env::var("DEPAPER_CORPUS_PART").as_deref() {
        Ok("1") => Output::PdfA1,
        Ok("3") => Output::PdfA3,
        _ => Output::PdfA2,
    };
    let mut files = Vec::new();
    pdfs(Path::new(&corpus), &mut files);
    files.sort();
    assert!(files.len() > 2000, "{} files", files.len());
    let place = folder("corpus");
    let settings = settings(|settings| {
        always(settings);
        settings.mode = Mode::Off;
        settings.output = output;
    });

    let next = Mutex::new(files.iter().enumerate());
    let archives = Mutex::new(Vec::new());
    let wrong = Mutex::new(Vec::new());
    let counts = Mutex::new(BTreeMap::<String, usize>::new());
    let count = |what: &str| *counts.lock().unwrap().entry(what.into()).or_default() += 1;
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| {
                loop {
                    let Some((number, file)) = next.lock().unwrap().next() else {
                        break;
                    };
                    let name = file.strip_prefix(&corpus).unwrap().display();
                    let processed =
                        PROCESSING.process(file, Source::Pdf, &settings, &Stop::default());
                    let processed = match processed {
                        Ok(processed) => processed,
                        Err(Error::File(FileError::PageSize { .. })) => {
                            count("refused: the size of a page");
                            continue;
                        }
                        Err(error) => {
                            wrong.lock().unwrap().push(format!("{name}: {error}"));
                            continue;
                        }
                    };
                    // Their mistakes are deliberate, and all of their bytes are there.
                    if !processed.missing.is_empty() {
                        let missing = &processed.missing;
                        wrong.lock().unwrap().push(format!("{name}: {missing:?}"));
                    }
                    let Some(archive) = processed.archive else {
                        count("no archive file: signed or protected");
                        continue;
                    };
                    count("written");
                    let kept = place.join(format!("{number}.pdf"));
                    std::fs::copy(&archive, &kept).unwrap();
                    let pages = &processed.report.pages;
                    for page in pages {
                        match &page.picture {
                            None => count("page kept"),
                            Some(reason) => {
                                count("page as a picture");
                                count(&format!("picture: {reason}"));
                            }
                        }
                    }
                    let is_known = POPPLER_DIFFERS.iter().any(|end| file.ends_with(end));
                    if !is_known && pages.iter().any(|page| page.picture.is_none()) {
                        for difference in differences(file, &kept, pages) {
                            wrong.lock().unwrap().push(format!("{name}: {difference}"));
                        }
                    }
                    archives.lock().unwrap().push(kept);
                }
            });
        }
    });
    let mut counts: Vec<_> = counts.into_inner().unwrap().into_iter().collect();
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    for (what, count) in counts.iter().take(60) {
        println!("{count:6} {what}");
    }
    let wrong = wrong.into_inner().unwrap();
    println!("{wrong:#?}");
    for part in archives.into_inner().unwrap().chunks(500) {
        assert_valid(output, part);
    }
    assert!(wrong.is_empty(), "{} files", wrong.len());
}
