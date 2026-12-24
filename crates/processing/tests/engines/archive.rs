//! Archive files: they are valid, and nothing is lost without a word.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use depaper_processing::{
    ArchiveFiles, Colors, Error, FileError, Mode, Output, Processed, Settings, Source, Stop,
};
use serde_json::Value;

use crate::common::*;

/// The page is too long, and the colors of the picture are not known.
const REFUSED: [&str; 2] = ["odd-huge-page.pdf", "picture-cmyk.jpg"];

/// Converts all documents, several at the same time.
fn convert_all(change: fn(&mut Settings)) -> Vec<(&'static str, Processed)> {
    let names = depaper_test_documents::names().filter(|name| !REFUSED.contains(name));
    let names = Mutex::new(names);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, usize::from) {
            scope.spawn(|| {
                loop {
                    let Some(name) = names.lock().unwrap().next() else {
                        break;
                    };
                    let processed = process(name, change);
                    results.lock().unwrap().push((name, processed));
                }
            });
        }
    });
    results.into_inner().unwrap()
}

/// A page that stayed looks the same in another program. A picture of a page
/// can look a little different, because PDFium drew it.
fn assert_same_look(name: &str, original: &Path, processed: &Processed, archive: &Path) {
    // Poppler draws the fine lines of these files in its own way.
    if ["odd-pattern.pdf", "odd-plan.pdf"].contains(&name) {
        return;
    }
    let differences = differences(original, archive, &processed.report.pages);
    assert!(differences.is_empty(), "{name}: {differences:?}");
}

fn check_all(output: Output, change: fn(&mut Settings)) {
    let all = convert_all(change);
    let mut files = Vec::new();
    for (name, processed) in &all {
        // No free font has the letters of this page, see `fonts.rs`.
        if *name == "named-georgian.pdf" {
            assert!(processed.archive.is_none());
            continue;
        }
        let sample = sample(name);
        let archive = processed.archive.as_ref().expect(name).to_path_buf();
        assert_eq!(
            std::fs::read(&sample.file).unwrap(),
            sample.facts.content,
            "{name} changed"
        );
        let seen = see(&archive);
        assert_eq!(seen.pages.len(), sample.facts.pages.len(), "{name}");
        let original = std::fs::read(&sample.file).unwrap();
        assert!(original == sample.facts.content, "{name} was changed");
        let is_leveled = |page: &depaper_processing::PageReport| page.leveled.is_some();
        for (page, facts) in seen.pages.iter().zip(&sample.facts.pages) {
            let mut size = (f64::from(facts.width), f64::from(facts.height));
            // Only the recognition finds out how a scan stands.
            if name.starts_with("scan-turned") && (page.width - size.0).abs() > 0.6 {
                assert_ne!(output, Output::PdfA2);
                size = (size.1, size.0);
            }
            assert_near(page.width, size.0, 0.6);
            assert_near(page.height, size.1, 0.6);
        }
        let is_turned = |page: &depaper_processing::PageReport| page.turned != 0;
        let pages = &processed.report.pages;
        if name.ends_with(".pdf") && !pages.iter().any(|page| is_leveled(page) || is_turned(page)) {
            assert_same_look(name, &sample.file, processed, &archive);
        }
        files.push(archive);
    }
    assert_valid(output, &files);
}

#[test]
fn all_archive_files_are_valid_pdf_a_1() {
    check_all(Output::PdfA1, |settings| {
        always(settings);
        settings.mode = Mode::Off;
        settings.output = Output::PdfA1;
    });
}

#[test]
fn all_archive_files_are_valid_pdf_a_2() {
    check_all(Output::PdfA2, always);
}

#[test]
fn all_archive_files_are_valid_pdf_a_3() {
    check_all(Output::PdfA3, |settings| {
        always(settings);
        settings.mode = Mode::Off;
        settings.output = Output::PdfA3;
    });
}

#[test]
fn a_page_of_a_usual_program_stays_as_it_is() {
    let names = depaper_test_documents::names().filter(|name| name.starts_with("producer-"));
    let names = names.chain([
        "text.pdf",
        "text-tagged.pdf",
        "text-links.pdf",
        "text-cmyk.pdf",
    ]);
    for name in names {
        let sample = sample(name);
        for output in [Output::PdfA1, Output::PdfA2, Output::PdfA3] {
            let processed = process(name, |settings| {
                always(settings);
                settings.output = output;
            });
            for page in &processed.report.pages {
                // Chrome draws its signs with transparency, and PDF/A-1 has none.
                let is_transparent = name == "producer-chrome.pdf" && output == Output::PdfA1;
                let is_picture = page.picture.is_some();
                assert!(!is_picture || is_transparent, "{name}: {:?}", page.picture);
            }
            // Another program gets exactly the same text out of both files.
            let is_kept = processed
                .report
                .pages
                .iter()
                .all(|page| page.picture.is_none());
            let after = see(processed.archive.as_ref().unwrap()).text;
            if is_kept {
                assert_eq!(after, see(&sample.file).text, "{name}, {output:?}");
            } else {
                assert_eq!(
                    found(words(&sample.facts), &after),
                    1.0,
                    "{name}, {output:?}"
                );
            }
        }
    }
}

/// The objects of a PDF, as qpdf sees them.
fn inspect(file: &Path) -> Value {
    let output = run("qpdf", &["--json=2", file.to_str().unwrap()]);
    serde_json::from_slice(&output).unwrap()
}

/// The addresses and the page numbers behind the links of a file.
fn links(file: &Value) -> (Vec<String>, Vec<u64>) {
    let objects = file["qpdf"][1].as_object().unwrap();
    let pages = file["pages"].as_array().unwrap();
    let number_of = |object: &Value| {
        let page = pages.iter().find(|page| page["object"] == *object);
        page.and_then(|page| page["pageposfrom1"].as_u64())
    };
    let (mut addresses, mut targets) = (Vec::new(), Vec::new());
    for object in objects.values() {
        let entries = &object["value"];
        if entries["/Subtype"] != "/Link" {
            continue;
        }
        if let Some(address) = entries["/A"]["/URI"].as_str() {
            addresses.push(address.trim_start_matches("u:").to_owned());
        }
        let action = &entries["/A"]["/D"][0];
        targets.extend(number_of(&entries["/Dest"][0]).or_else(|| number_of(action)));
    }
    addresses.sort();
    targets.sort_unstable();
    (addresses, targets)
}

#[test]
fn links_bookmarks_and_the_title_survive() {
    let changes: [fn(&mut Settings); 2] = [always, |settings| {
        // The pages become pictures.
        always(settings);
        settings.colors = Colors::Gray;
    }];
    for change in changes {
        let processed = process("text-links.pdf", change);
        let archive = assert_archive(&processed, Output::PdfA2);
        let file = inspect(&archive);
        let (addresses, targets) = links(&file);
        assert_eq!(addresses, ["https://example.org/prices"]);
        assert_eq!(targets, [2, 2, 2]);
        let outlines = file["outlines"].as_array().unwrap();
        let titles: Vec<_> = outlines
            .iter()
            .map(|item| item["title"].as_str().unwrap())
            .collect();
        assert_eq!(titles, ["Handbook", "Price list"]);
        let rules = &outlines[0]["kids"][0];
        assert_eq!(rules["title"], "Rules");
        let last = rules["kids"].as_array().unwrap().last().unwrap();
        assert_eq!(
            (&last["title"], &last["destpageposfrom1"]),
            (&"Łodzie".into(), &2.into())
        );
        let about = String::from_utf8(run("pdfinfo", &[archive.to_str().unwrap()])).unwrap();
        assert!(
            about.contains("Handbook of the Żuraw rowing club"),
            "{about}"
        );
        assert!(about.contains("Zdzisława Wieśniak"), "{about}");
        // What it cannot keep has a line in the report.
        let report = processed.report.to_string();
        assert!(report.contains("own page numbers"), "{report}");
        assert!(
            report.contains("1 x link that does something else"),
            "{report}"
        );
    }
}

#[test]
fn a_font_that_is_not_embedded_leads_to_a_picture_with_words() {
    let processed = process("text-base-fonts.pdf", always);
    let reason = processed.report.pages[0].picture.as_deref().unwrap();
    assert_eq!(reason, "its font Helvetica is not embedded");
    let archive = assert_archive(&processed, Output::PdfA2);
    let wanted = &sample("text-base-fonts.pdf").facts;
    let seen = see(&archive);
    assert_eq!(found(words(wanted), &seen.text), 1.0);
    // The words stand where a person reads them.
    for word in &wanted.pages[0].words {
        let near = |other: &&depaper_test_documents::Word| {
            (other.left - word.left).abs() < 3.0 && (other.top - word.top).abs() < 6.0
        };
        assert!(
            seen.pages[0].words.iter().any(|other| near(&other)),
            "{word:?}"
        );
    }
}

#[test]
fn what_the_repair_did_not_find_is_in_the_report() {
    let processed = process("damaged-end.pdf", always);
    assert_archive(&processed, Output::PdfA2);
    let pages = &processed.report.pages;
    assert!(pages[0].losses.is_empty() && pages[1].losses.is_empty());
    assert_eq!(pages[2].losses, ["it is empty after the repair"]);
    assert!(
        processed
            .report
            .warnings
            .iter()
            .any(|warning| warning.contains("repaired"))
    );
}

/// The limit for the memory of each process is 1 GB.
#[test]
fn a_large_plan_becomes_a_picture_with_a_lower_resolution() {
    let processed = process("odd-plan.pdf", always);
    assert_archive(&processed, Output::PdfA2);
    let page = &processed.report.pages[0];
    assert!(page.picture.is_some());
    assert!(
        page.losses.iter().any(|loss| loss.contains("only 152 dpi")),
        "{:?}",
        page.losses
    );
}

#[test]
fn a_page_that_pdf_a_does_not_allow_stops_the_import() {
    let error = try_process("odd-huge-page.pdf", always).unwrap_err();
    assert!(
        matches!(error, Error::File(FileError::PageSize { page: 1, .. })),
        "{error}"
    );
    let reason = error.to_string();
    assert!(reason.contains("PAPERLESS_OCR_OUTPUT_TYPE=pdf"), "{reason}");
    assert!(
        reason.contains("PAPERLESS_ARCHIVE_FILE_GENERATION=never"),
        "{reason}"
    );
    let processed = process("odd-huge-page.pdf", |settings| {
        always(settings);
        settings.output = Output::Pdf;
    });
    assert_eq!(
        see(processed.archive.as_ref().unwrap()).pages[0].width,
        20_000.0
    );
}

fn has_colors(file: &Path) -> bool {
    let pages = draw(file, 36, false);
    let mut pixels = pages.iter().flat_map(|page| page.pixels.as_chunks::<3>().0);
    pixels.any(|[red, green, blue]| red.abs_diff(*green) > 20 || green.abs_diff(*blue) > 20)
}

#[test]
fn gray_removes_the_colors_only_from_pdf_a() {
    for name in ["photo-profile.jpg", "odd-default-color.pdf"] {
        for (output, colors, wanted) in [
            (Output::PdfA2, Colors::Gray, false),
            (Output::PdfA2, Colors::Unchanged, true),
            (Output::Pdf, Colors::Gray, true),
        ] {
            let processed = process(name, |settings| {
                always(settings);
                (settings.output, settings.colors) = (output, colors);
            });
            let archive = assert_archive(&processed, output);
            assert_eq!(
                has_colors(&archive),
                wanted,
                "{name}, {output:?}, {colors:?}"
            );
        }
    }
}

/// Entries that are rare in documents for a reader.
#[test]
fn a_rare_loss_has_a_line_in_the_report_too() {
    let xml = "<x:xmpmeta><rdf:RDF><rdf:Description><dc:title>A</dc:title><acme:Number>1\
               </acme:Number></rdf:Description></rdf:RDF></x:xmpmeta>";
    let stream = |entries: &str, content: &str| {
        let length = content.len();
        format!("<<{entries}/Length {length}>>stream\n{content}\nendstream")
    };
    let content = "q 100 0 0 100 0 0 cm /X Do Q";
    let file = write(
        "rare-losses",
        "rare.pdf",
        &pdf_of(&[
            "<</Type/Catalog/Pages 2 0 R/Metadata 5 0 R/OutputIntents[<</Type/OutputIntent\
             /S/GTS_PDFX/OutputConditionIdentifier(CGATS TR 001)>>]>>"
                .to_owned(),
            "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 200 200]>>".to_owned(),
            "<</Type/Page/Parent 2 0 R/Contents 4 0 R/TrimBox[9 9 190 190]/Trans<</S/Dissolve>>\
             /AF[7 0 R]/VP[<</Type/Viewport/BBox[0 0 100 100]>>]\
             /Resources<</XObject<</X 6 0 R>>>>>>"
                .to_owned(),
            stream("", content),
            stream("/Type/Metadata/Subtype/XML", xml),
            stream(
                "/Type/XObject/Subtype/Image/Width 1/Height 1/BitsPerComponent 8\
                 /ColorSpace/DeviceGray/AF[7 0 R]",
                "0",
            ),
            "<</Type/Filespec/F(a.csv)/UF(a.csv)/EF<</F 8 0 R>>>>".to_owned(),
            stream("/Type/EmbeddedFile", "1;2"),
        ]),
    );
    let settings = settings(always);
    let processed = PROCESSING.process(&file, Source::Pdf, &settings, &Stop::default());
    let report = processed.unwrap().report.to_string();
    for part in [
        "PDF/X",
        "the title, which stands only in the XMP metadata",
        "1 x own property in the XMP metadata",
        "2 x attached file",
        "1 x scale of a map",
        "a printing press cuts",
        "effect for a presentation",
    ] {
        let mut lines = report.lines();
        let is_named =
            lines.any(|line| line.starts_with("not in the archive") && line.contains(part));
        assert!(is_named, "{part}: {report}");
    }
}

/// Each document, with all that must stand in the report.
#[test]
fn each_loss_has_a_line_in_the_report() {
    let cases: [(&str, &[&str]); 6] = [
        ("text-script.pdf", &["attached files", "actions"]),
        ("text-tagged.pdf", &["the structure for screen readers"]),
        ("odd-layers.pdf", &["layers"]),
        ("form.pdf", &["form field"]),
        (
            "odd-annotations.pdf",
            &["text of a note", "Highlight", "FreeText"],
        ),
        ("producer-latex.pdf", &["own property"]),
    ];
    for (name, wanted) in cases {
        let report = process(name, always).report.to_string();
        for part in wanted {
            let mut losses = report
                .lines()
                .filter(|line| line.starts_with("not in the archive"));
            assert!(
                losses.any(|line| line.contains(part)),
                "{name}, {part}: {report}"
            );
        }
        // With normal PDF output, nothing is lost.
        let processed = process(name, |settings| {
            always(settings);
            settings.output = Output::Pdf;
        });
        let report = processed.report.to_string();
        assert!(!report.contains("not in the archive"), "{name}: {report}");
    }
}

#[test]
fn a_normal_pdf_keeps_everything_and_gets_only_the_new_text() {
    let to_pdf = |settings: &mut Settings| {
        always(settings);
        settings.output = Output::Pdf;
    };
    for name in [
        "text.pdf",
        "form.pdf",
        "text-script.pdf",
        "producer-chrome.pdf",
    ] {
        let processed = process(name, to_pdf);
        let archive = std::fs::read(processed.archive.unwrap()).unwrap();
        assert!(archive == sample(name).facts.content, "{name}");
    }
    let processed = process("scan-gray.pdf", |settings| {
        to_pdf(settings);
        settings.mode = Mode::Off;
    });
    let archive = std::fs::read(processed.archive.unwrap()).unwrap();
    assert!(archive == sample("scan-gray.pdf").facts.content);

    // The links and bookmarks of a file whose pages were read again.
    let processed = process("text-links.pdf", |settings| {
        to_pdf(settings);
        settings.mode = Mode::Force;
    });
    let archive = processed.archive.unwrap();
    run("qpdf", &["--check", archive.to_str().unwrap()]);
    let file = inspect(&archive);
    assert_eq!(links(&file).0, ["https://example.org/prices"]);
    assert_eq!(file["outlines"].as_array().unwrap().len(), 2);
    assert_eq!(file["pagelabels"].as_array().unwrap().len(), 2);
    assert!(found(words(&sample("text-links.pdf").facts), &see(&archive).text) > 0.95);
}

#[test]
fn a_scan_gets_a_text_layer_in_a_normal_pdf() {
    for (name, turns) in [
        ("scan-gray.pdf", 1),
        ("scan-turned.pdf", 4),
        ("scan-tilted.pdf", 1),
    ] {
        let processed = process(name, |settings| settings.output = Output::Pdf);
        let archive = processed.archive.unwrap();
        run("qpdf", &["--check", archive.to_str().unwrap()]);
        let seen = see(&archive);
        assert_eq!(seen.pages.len(), turns);
        for (page, facts) in seen.pages.iter().zip(&sample(name).facts.pages) {
            assert_near(page.width, facts.width.into(), 0.6);
            let text = texts(&page.words).join(" ");
            assert!(found(texts(&facts.words), &text) > 0.95, "{name}: {text}");
        }
    }
}

/// The words of the invisible text lie on the words of the picture.
#[test]
fn the_text_layer_lies_on_the_picture() {
    for name in [
        "scan-gray.pdf",
        "scan-turned.pdf",
        "photo-turned.jpg",
        "odd-page-size.pdf",
    ] {
        let processed = process(name, always);
        let archive = assert_archive(&processed, Output::PdfA2);
        for (page, facts) in see(&archive).pages.iter().zip(&sample(name).facts.pages) {
            let is_near = |word: &&depaper_test_documents::Word| {
                let same = |other: &&depaper_test_documents::Word| {
                    other.text == word.text
                        && (other.left - word.left).abs() < 6.0
                        && (other.bottom - word.bottom).abs() < 8.0
                };
                page.words.iter().any(|other| same(&other))
            };
            let near = facts.words.iter().filter(is_near).count();
            let share = near as f64 / facts.words.len().max(1) as f64;
            assert!(share > 0.9 || facts.words.is_empty(), "{name}: {share}");
        }
    }
}

/// A PDF with these objects. The first one has the number 1 and is the catalog.
pub fn pdf_of(objects: &[impl AsRef<[u8]>]) -> Vec<u8> {
    let mut file = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut places = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        places.push(file.len());
        file.extend(format!("{} 0 obj\n", index + 1).bytes());
        file.extend(object.as_ref());
        file.extend(b"\nendobj\n");
    }
    let table = file.len();
    file.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for place in places {
        file.extend(format!("{place:010} 00000 n \n").bytes());
    }
    let size = objects.len() + 1;
    let trailer = format!("trailer\n<</Size {size}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF\n");
    file.extend(trailer.bytes());
    file
}

fn write(test: &str, name: &str, content: &[u8]) -> PathBuf {
    let file = folder(test).join(name);
    std::fs::write(&file, content).unwrap();
    file
}

#[test]
fn a_signed_pdf_stays_the_only_file() {
    let signed = |pages: &str| {
        let signature = "<</Type/Sig/Filter/Adobe.PPKLite/SubFilter/adbe.pkcs7.detached\
             /ByteRange[0 100 200 100]/Contents<0123456789abcdef>>>";
        let field = "<</Type/Annot/Subtype/Widget/FT/Sig/T(Signature)/Rect[0 0 0 0]/F 2/V 5 0 R>>";
        pdf_of(&[
            "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R]/SigFlags 3>>>>",
            pages,
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]/Annots[4 0 R]>>",
            field,
            signature,
        ])
    };
    let whole = "<</Type/Pages/Kids[3 0 R]/Count 1>>";
    // qpdf refuses the loop, and a copy of the page has no signature.
    let loops = "<</Type/Pages/Kids[2 0 R 3 0 R]/Count 2>>";
    for (name, pages, lost) in [
        ("signed.pdf", whole, "signature"),
        ("signed-loop.pdf", loops, "1 of its 2 pages can be read"),
    ] {
        let file = write("signed", name, &signed(pages));
        let process = |change: fn(&mut Settings)| {
            PROCESSING
                .process(&file, Source::Pdf, &settings(change), &Stop::default())
                .unwrap()
        };
        let processed = process(always);
        let report = processed.report.to_string();
        assert!(processed.archive.is_none(), "{name}: {report}");
        assert_eq!(processed.page_count, Some(1), "{name}: {report}");
        assert!(report.contains("the PDF is signed"), "{name}: {report}");
        let processed = process(|settings| {
            always(settings);
            settings.ignore_signatures = true;
        });
        let report = processed.report.to_string();
        assert!(processed.archive.is_some(), "{name}: {report}");
        assert!(report.contains(lost), "{name}: {report}");
    }
}

#[test]
fn a_protected_pdf_gets_no_archive_file() {
    // The test needs any password. It is new each time.
    let password = format!("{:?}", std::time::Instant::now());
    let folder = folder("protected");
    let protect = |name: &'static str, user: &str| {
        let file = folder.join(format!("{}-{name}", user.len()));
        let original = &sample(name).file;
        let (from, to) = (original.to_str().unwrap(), file.to_str().unwrap());
        run(
            "qpdf",
            &[
                "--encrypt",
                user,
                &password,
                "256",
                "--print=none",
                "--",
                from,
                to,
            ],
        );
        file
    };
    let process = |file: &Path| {
        PROCESSING
            .process(file, Source::Pdf, &settings(always), &Stop::default())
            .unwrap()
    };
    // Everybody can open these two, so the text recognition reads the scan.
    for (name, least) in [("text.pdf", 1.0), ("scan-gray.pdf", 0.95)] {
        let processed = process(&protect(name, ""));
        let facts = &sample(name).facts;
        assert!(processed.archive.is_none(), "{name}");
        assert!(processed.page_count.is_some(), "{name}");
        assert!(found(words(facts), &processed.text) >= least, "{name}");
        assert!(processed.report.to_string().contains("protected"), "{name}");
    }
    let processed = process(&protect("text.pdf", &password));
    assert!(processed.archive.is_none() && processed.page_count.is_none());
    assert_eq!(processed.text, "");
    assert!(processed.report.to_string().contains("password"));
}

#[test]
fn the_table_of_the_archive_files() {
    let has_archive = |name, archive_files, mode| {
        let processed = process(name, |settings| {
            (settings.archive_files, settings.mode) = (archive_files, mode);
        });
        processed.archive.is_some()
    };
    for mode in [Mode::Auto, Mode::Off] {
        for (name, wanted) in [
            ("page.png", [true, true, false]),
            ("scan-gray.pdf", [true, true, false]),
            ("text.pdf", [false, true, false]),
        ] {
            let kinds = [
                ArchiveFiles::Auto,
                ArchiveFiles::Always,
                ArchiveFiles::Never,
            ];
            assert_eq!(
                kinds.map(|kind| has_archive(name, kind, mode)),
                wanted,
                "{name}"
            );
        }
    }
}
