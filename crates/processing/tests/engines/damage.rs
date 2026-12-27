//! Damaged files are read as far as possible, and the report says what is
//! missing.

use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use depaper_processing::{ArchiveFiles, Missing, Processed, Programs, Source, Stop};
use flate2::Compression;

use crate::access::stand_in;
use crate::archive::pdf_of;
use crate::common::{PROCESSING, folder, processing, run, sample, see, settings};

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
    // What the report says, and how many pages the person misses. PDFium reads the last one
    // without a problem.
    let files: [(PathBuf, Option<&str>, Option<u64>); 7] = [
        (changed("right.pdf", all, all, &[]), None, None),
        (
            changed("one.pdf", "Count 3", "Count 1", &[]),
            Some("it says that it has 1 pages, and it has 3"),
            None,
        ),
        (
            changed("two.pdf", "Count 3", "Count 2", &[]),
            Some("it says that it has 2 pages, and it has 3"),
            None,
        ),
        (
            changed("four.pdf", "Count 3", "Count 4", &[]),
            Some("it says that it has 4 pages, and it has 3"),
            Some(4),
        ),
        (
            changed("seven.pdf", "Count 3", "Count 7", &[]),
            Some("it says that it has 7 pages, and it has 3"),
            Some(7),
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
            Some(5),
        ),
        (
            changed(
                "parts.pdf",
                all,
                "[4 0 R 10 0 R]/Count 3",
                &["<</Type/Pages/Parent 2 0 R/Kids[5 0 R 6 0 R]/Count 1>>"],
            ),
            Some(""),
            None,
        ),
    ];
    for (file, said, named) in files {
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
            let pages = |part: &Missing| match part {
                Missing::PagesOfPdf { said, found: 3 } => Some(*said),
                _ => None,
            };
            assert_eq!(processed.missing.iter().find_map(pages), named, "{case}");
            assert_eq!(processed.missing.is_empty(), named.is_none(), "{case}");
            let warnings = processed.report.warnings.join("\n");
            assert!(said.is_some() || warnings.is_empty(), "{case}");
            assert!(warnings.contains(said.unwrap_or_default()), "{case}");
        }
        assert!(std::fs::read(&file).unwrap() == original);
    }
}

/// Four pages as a scanner writes them: the list of the pages, and then each picture with
/// its page behind it.
fn scanned() -> Vec<u8> {
    const PAGES: usize = 4;
    let picture = &sample("photo-profile.jpg").facts.content;
    let (width, height) = image::load_from_memory(picture)
        .unwrap()
        .to_luma8()
        .dimensions();
    let kids: Vec<_> = (1..=PAGES)
        .map(|page| format!("{} 0 R", 3 * page + 2))
        .collect();
    let mut objects = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        format!("<</Type/Pages/Kids[{}]/Count {PAGES}>>", kids.join(" ")).into_bytes(),
    ];
    let stream = |entries: &str, content: &[u8]| {
        let head = format!("<<{entries}/Length {}>>stream\n", content.len());
        [head.as_bytes(), content, b"\nendstream"].concat()
    };
    for page in 1..=PAGES {
        let number = 3 * page;
        let entries = format!(
            "/Type/XObject/Subtype/Image/Width {width}/Height {height}/ColorSpace/DeviceRGB\
             /BitsPerComponent 8/Filter/DCTDecode"
        );
        objects.push(stream(&entries, picture));
        objects.push(stream("", b"q 595 0 0 842 0 0 cm /I Do Q"));
        let page = format!(
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents {} 0 R\
             /Resources<</XObject<</I {number} 0 R>>>>>>",
            number + 1
        );
        objects.push(page.into_bytes());
    }
    pdf_of(&objects)
}

/// A scanner lost its connection, or a download ended too early.
#[test]
fn a_file_that_ends_too_early_says_that_pages_are_missing() {
    let folder = folder("cut");
    let whole = scanned();
    for (part, found) in [(100, 4), (95, 3), (60, 2), (30, 1)] {
        let file = folder.join(format!("{part}.pdf"));
        let content = &whole[..whole.len() * part / 100];
        std::fs::write(&file, content).unwrap();
        let missing = match found {
            4 => vec![],
            found => vec![Missing::EndOfPdf, Missing::PagesOfPdf { said: 4, found }],
        };
        for archive_files in [ArchiveFiles::Never, ArchiveFiles::Always] {
            let processed = processed(&file, archive_files);
            let case = format!("{part} percent, {archive_files:?}: {processed:?}");
            assert_eq!(processed.missing, missing, "{case}");
            assert_eq!(processed.page_count, Some(found as usize), "{case}");
        }
        assert_eq!(std::fs::read(&file).unwrap(), content, "{part}");
    }
}

/// Nobody can count the pages without the password. In the form for the web, a file says
/// at its start that it needs one.
#[test]
fn a_protected_file_that_ends_too_early_says_so_too() {
    let folder = folder("cut-protected");
    let whole = folder.join("whole.pdf");
    let password = format!("{:x}", std::process::id());
    let source = sample("text.pdf").file.display().to_string();
    let protect = ["--encrypt", &password, &password, "256", "--"];
    let files = ["--linearize", &source, whole.to_str().unwrap()];
    run("qpdf", &[&protect[..], &files].concat());
    let content = std::fs::read(&whole).unwrap();
    let cut = folder.join("cut.pdf");
    std::fs::write(&cut, &content[..content.len() * 9 / 10]).unwrap();
    for (file, missing) in [(whole, vec![]), (cut, vec![Missing::EndOfPdf])] {
        let processed = processed(&file, ArchiveFiles::Auto);
        assert_eq!(processed.page_count, None, "{processed:?}");
        assert_eq!(processed.missing, missing, "{processed:?}");
    }
}

/// A program that only saves a change writes a table for it behind the first one. Without the
/// second table, a reader shows the state before, and a page is missing.
#[test]
fn a_change_that_is_cut_off_says_so() {
    let whole = pdf_of(&pages(&[Some(WORDS[0]), Some(WORDS[1])]));
    let start = b"\nxref\n";
    let old = whole.windows(start.len()).position(|part| part == start);
    let old = old.unwrap() + 1;
    let mut changed = whole;
    let mut places = Vec::new();
    for object in [
        "2 0 obj\n<</Type/Pages/Kids[4 0 R 5 0 R 8 0 R]/Count 3/MediaBox[0 0 400 200]>>",
        "8 0 obj\n<</Type/Page/Parent 2 0 R/Contents 6 0 R/Resources<</Font<</F 3 0 R>>>>>>",
    ] {
        places.push(changed.len());
        changed.extend(format!("{object}\nendobj\n").bytes());
    }
    let table = changed.len();
    let end = format!(
        "xref\n2 1\n{:010} 00000 n \n8 1\n{:010} 00000 n \n\
         trailer\n<</Size 9/Root 1 0 R/Prev {old}>>\nstartxref\n{table}\n%%EOF\n",
        places[0], places[1]
    );
    changed.extend(end.bytes());
    let file = folder("cut-change").join("changed.pdf");
    let cut = table + 30;
    for (length, count, missing) in [
        (changed.len(), 3, vec![]),
        (cut, 2, vec![Missing::EndOfPdf]),
    ] {
        std::fs::write(&file, &changed[..length]).unwrap();
        let facts = PROCESSING.facts(&file, &Stop::default()).unwrap();
        assert_eq!((facts.pages.len(), facts.missing), (count, missing));
    }
}

/// Everybody can open it, but its content needs a key that only the end of the file names.
#[test]
fn a_protected_file_without_its_key_says_so() {
    let folder = folder("cut-key");
    let whole = folder.join("whole.pdf");
    let source = sample("text.pdf").file.display().to_string();
    let owner = format!("{:x}", std::process::id());
    let form = "--object-streams=disable";
    let arguments = ["--encrypt", "", &owner, "256", "--", form, &source];
    run(
        "qpdf",
        &[&arguments[..], &[whole.to_str().unwrap()]].concat(),
    );
    let content = std::fs::read(&whole).unwrap();
    let start = b"\nxref\n";
    let table = content.windows(start.len()).rposition(|part| part == start);
    let cut = folder.join("cut.pdf");
    std::fs::write(&cut, &content[..table.unwrap() + 40]).unwrap();
    for (file, missing, has_text) in [(whole, vec![], true), (cut, vec![Missing::EndOfPdf], false)]
    {
        let facts = PROCESSING.facts(&file, &Stop::default()).unwrap();
        let text = facts.pages.concat();
        assert_eq!(facts.missing, missing);
        assert_eq!(!text.trim().is_empty(), has_text, "{text}");
    }
}

/// qpdf wants the password for the whole file, and PDFium for none of the pages.
#[test]
fn a_password_for_the_attachments_is_no_damage() {
    let mut objects = pages(&[Some(WORDS[0])]);
    let (owner, user) = ("5a".repeat(32), "a5".repeat(32));
    objects.push(format!(
        "<</Filter/Standard/V 4/R 4/Length 128/P -4/O<{owner}>/U<{user}>\
         /CF<</StdCF<</AuthEvent/EFOpen/CFM/AESV2/Length 16>>>>\
         /StmF/Identity/StrF/Identity/EFF/StdCF>>"
    ));
    let mut content = pdf_of(&objects);
    let start = b"trailer\n<<";
    let trailer = content.windows(start.len()).position(|part| part == start);
    let place = trailer.unwrap() + start.len();
    let id = "5a".repeat(16);
    let entries = format!("/Encrypt {} 0 R/ID[<{id}><{id}>]", objects.len());
    content.splice(place..place, entries.bytes());
    let file = folder("closed-attachments").join("closed.pdf");
    std::fs::write(&file, content).unwrap();
    let mut qpdf = Command::new("qpdf");
    let answer = qpdf.arg("--show-npages").arg(&file).output().unwrap();
    assert_eq!(answer.status.code(), Some(2));
    let facts = PROCESSING.facts(&file, &Stop::default()).unwrap();
    assert_eq!(facts.pages.len(), 1);
    assert!(facts.pages[0].contains(WORDS[0]), "{:?}", facts.pages);
    assert_eq!(facts.missing, []);
}

/// Bytes in the middle are gone, for example after a mistake of a disk.
#[test]
fn a_file_with_a_hole_says_so() {
    let folder = folder("hole");
    let whole = scanned();
    let middle = whole.len() / 2;
    let file = folder.join("hole.pdf");
    std::fs::write(&file, [&whole[..middle], &whole[middle + 512..]].concat()).unwrap();
    for archive_files in [ArchiveFiles::Never, ArchiveFiles::Always] {
        let processed = processed(&file, archive_files);
        assert_eq!(processed.missing[0], Missing::PartsOfPdf, "{processed:?}");
    }
}

/// People stop to read a note that comes with good files too.
#[test]
fn a_repair_that_loses_nothing_is_no_loss() {
    for name in depaper_test_documents::names().filter(|name| name.ends_with(".pdf")) {
        let facts = PROCESSING
            .facts(&sample(name).file, &Stop::default())
            .unwrap();
        let expected: &[Missing] = match name {
            "damaged-end.pdf" => &[Missing::EndOfPdf],
            _ => &[],
        };
        assert_eq!(facts.missing, expected, "{name}");
    }
}

/// PDFium shows an empty page then, and qpdf knows the reason only if it
/// unpacks the content.
#[test]
fn a_page_with_a_broken_content_is_named() {
    let folder = folder("broken-content");
    let packed = |change: fn(&mut Vec<u8>)| {
        let line = b"BT /F 14 Tf 20 100 Td (The Boathouse is open on every second Friday) Tj ET";
        let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), Compression::default());
        packer.write_all(line).unwrap();
        let mut content = packer.finish().unwrap();
        change(&mut content);
        content
    };
    for (name, content, is_broken) in [
        ("sound.pdf", packed(|_| ()), false),
        // The first two bytes name the method, and the next one the kind of
        // the first block.
        (
            "method.pdf",
            packed(|content| content[..2].fill(0xff)),
            true,
        ),
        ("block.pdf", packed(|content| content[2] = 0xff), true),
    ] {
        let mut objects: Vec<_> = three_pages().into_iter().map(String::into_bytes).collect();
        let entries = format!("<</Filter/FlateDecode/Length {}>>stream\n", content.len());
        objects[6] = [entries.as_bytes(), &content, b"\nendstream"].concat();
        let file = folder.join(name);
        std::fs::write(&file, pdf_of(&objects)).unwrap();
        for archive_files in [ArchiveFiles::Never, ArchiveFiles::Auto] {
            let processed = processed(&file, archive_files);
            let case = format!("{name} {archive_files:?}: {processed:?}");
            assert!(processed.archive.is_none(), "{case}");
            assert_eq!(processed.page_count, Some(3), "{case}");
            assert_eq!(processed.text.contains(WORDS[0]), !is_broken, "{case}");
            assert!(processed.text.contains(WORDS[1]), "{case}");
            assert!(processed.text.contains(WORDS[2]), "{case}");
            let warnings = &processed.report.warnings;
            if is_broken {
                assert_eq!(warnings.len(), 2, "{case}");
                assert!(warnings[0].contains("error decoding stream data"), "{case}");
                let empty = "page 1: it is empty after the repair";
                assert_eq!(warnings[1], empty, "{case}");
            } else {
                assert!(warnings.is_empty(), "{case}");
            }
        }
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
        // The script can write nowhere, so each call takes one byte out of this pipe.
        let pipe = folder.join(format!("{name}-calls"));
        run("mkfifo", &[pipe.to_str().unwrap()]);
        let mut calls = File::options().read(true).write(true).open(&pipe).unwrap();
        calls.write_all(b"xxxxxxxx").unwrap();
        let script = format!("head -c 1 '{}' >/dev/null\n{script}", pipe.display());
        let qpdf = stand_in(&folder, name, &Programs::find().qpdf, &script);
        let processing = processing(|programs, limits| {
            programs.qpdf = qpdf;
            programs.others = vec![pipe];
            limits.short_time = Duration::from_secs(12);
        });
        let start = Instant::now();
        let facts = processing.facts(&file, &Stop::default());
        let facts = facts.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(facts.pages, [""], "{name}");
        assert_eq!(facts.damage, [""; 0], "{name}");
        assert_eq!(facts.missing, [], "{name}");
        // One question is about the number of pages, one about the empty page.
        calls.write_all(b"\n").unwrap();
        let mut left = String::new();
        BufReader::new(calls).read_line(&mut left).unwrap();
        assert_eq!(left, "xxxxxx\n", "{name}");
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
    assert_eq!(facts.missing, [Missing::PartsOfPdf]);
}
