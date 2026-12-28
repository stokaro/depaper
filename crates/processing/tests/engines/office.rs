//! Office files: what must not be lost on the way to text and PDF, and files
//! that somebody made to hurt the server.

#[cfg(target_os = "linux")]
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::Command;
use std::time::Duration;

use depaper_processing::{
    Error, FileError, Missing, Names, OfficeFile, Output, Property, Source, Stop,
};
use depaper_test_documents::contract::Program;
use depaper_test_documents::office::{
    self, OfficeDocument, Parts, compound_file, compound_files, pack, pack_with_types_last,
};
use depaper_test_documents::old_sheet::{self, Shape, record};
use depaper_test_documents::{contract, open, rich_text};
use jiff::tz::TimeZone;

use crate::access::stand_in;
use crate::common::*;
use crate::hostile::{Random, is_expected};
use crate::pages::{ODG, ODP};
use crate::tables::ODS;

const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
pub const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
pub const PPTX: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation";
const DOC: &str = "application/msword";
pub const XLS: &str = "application/vnd.ms-excel";
const PPT: &str = "application/vnd.ms-powerpoint";
const RTF: &str = "text/rtf";
const ODT: &str = "application/vnd.oasis.opendocument.text";
pub const WRITTEN: &str = "2013-12-23T10:15:00Z";

pub fn convert(
    folder: &Path,
    name: &str,
    media_type: &str,
    document: &OfficeDocument,
) -> OfficeFile {
    convert_file(folder, name, media_type, &pack(&document.parts))
}

pub fn convert_file(folder: &Path, name: &str, media_type: &str, content: &[u8]) -> OfficeFile {
    let file = folder.join(name);
    std::fs::write(&file, content).unwrap();
    // The type comes from the content, as in an import.
    let identified = PROCESSING.identify(&file, name, true, &Stop::default());
    assert_eq!(identified.unwrap().media_type, media_type);
    let office = PROCESSING.office(&file, media_type, &Stop::default());
    office.unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// The words of the list that the text does not have.
pub fn lost<'a>(words: &[&'a str], text: &str) -> Vec<&'a str> {
    let is_lost = |word: &&&str| !text.contains(**word);
    words.iter().filter(is_lost).copied().collect()
}

/// Words that a PDF has and that nobody sees, because nothing is drawn at their
/// place. A PDF can have a text that is not on its pages.
pub fn unseen(file: &Path) -> Vec<String> {
    const DPI: u32 = 100;
    let pixel = |points: f32| (points * DPI as f32 / 72.0).max(0.0) as usize;
    let mut unseen = Vec::new();
    for (page, drawn) in see(file).pages.iter().zip(draw(file, DPI, true)) {
        for word in &page.words {
            let right = (pixel(word.right) + 1).min(drawn.width);
            let bottom = (pixel(word.bottom) + 1).min(drawn.height);
            let rows = pixel(word.top)..bottom;
            let tones = rows.flat_map(|row| {
                let start = row * drawn.width;
                &drawn.pixels[start + pixel(word.left).min(right)..start + right]
            });
            let (darkest, lightest) = tones.fold((255, 0), |(darkest, lightest), tone| {
                (darkest.min(*tone), lightest.max(*tone))
            });
            if lightest < darkest || lightest - darkest < 60 {
                unseen.push(word.text.clone());
            }
        }
    }
    unseen
}

/// A table with a line for each font.
pub fn fonts(file: &Path) -> String {
    String::from_utf8(run("pdffonts", &[file.to_str().unwrap()])).unwrap()
}

/// The names of fonts that a file uses and does not contain.
pub fn missing_fonts(file: &Path) -> Vec<String> {
    let list = fonts(file);
    let fonts = list.lines().skip(2).filter(|line| {
        let columns: Vec<_> = line.split_whitespace().rev().collect();
        // From the right: two numbers of the object, unicode, subset, embedded.
        columns.get(4) != Some(&"yes")
    });
    fonts.map(str::to_owned).collect()
}

pub fn pictures(file: &Path) -> usize {
    let list = String::from_utf8(run("pdfimages", &["-list", file.to_str().unwrap()])).unwrap();
    list.lines().skip(2).count()
}

pub fn assert_properties(file: PathBuf, media_type: &str, title: &str) {
    let files = [(file, media_type.to_owned())];
    let mut read = PROCESSING
        .properties(&files, &TimeZone::UTC, &Stop::default())
        .unwrap();
    let list = read.remove(0).unwrap();
    let has_namespace = |found: &Property| !(found.namespace.is_empty() && found.prefix.is_empty());
    assert!(!list.iter().any(has_namespace), "{list:?}");
    let found = |key: &str| {
        let property = list.iter().find(|found| found.key == key);
        property.map(|property| property.value.as_str())
    };
    for (key, value) in [
        ("dc:title", title),
        ("dc:creator", "Erika Beispiel"),
        ("meta:keyword", "invented"),
        ("dcterms:created", WRITTEN),
        ("dcterms:modified", "2014-01-07T08:30:00Z"),
    ] {
        assert_eq!(found(key), Some(value), "{key}");
    }
}

/// The PDF goes the same way as every other one, and nothing gets lost there.
pub fn assert_archive_has(office: &OfficeFile, words: &[&str], pages: usize) {
    let processed = PROCESSING.process(
        &office.pdf,
        Source::Pdf,
        &settings(always),
        &Stop::default(),
    );
    let processed = processed.unwrap();
    assert_eq!(processed.page_count, Some(pages));
    assert_eq!(lost(words, &processed.text), [""; 0]);
    let became_pictures = processed.report.pages.iter();
    let became_pictures: Vec<_> = became_pictures
        .filter_map(|page| page.picture.as_ref())
        .collect();
    assert!(became_pictures.is_empty(), "{became_pictures:?}");
    let archive = assert_archive(&processed, Output::PdfA2);
    assert_eq!(lost(words, &see(&archive).text), [""; 0]);
    assert_eq!(unseen(&archive), [""; 0]);
}

#[test]
fn a_letter_loses_nothing() {
    let letter = office::docx();
    let folder = folder("office-letter");
    let office = convert(&folder, "letter.docx", DOCX, &letter);
    let all = [letter.shown.clone(), letter.hidden].concat();
    assert_eq!(lost(&all, &office.text), [""; 0]);
    assert_eq!(office.missing, [Missing::CommentsOnlyInText]);
    assert_eq!(office.created.as_deref(), Some(WRITTEN));
    assert_properties(folder.join("letter.docx"), DOCX, "Synthetic letter");
    let seen = see(&office.pdf);
    assert_eq!(seen.pages.len(), 2);
    assert_eq!(lost(&letter.shown, &seen.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
    assert_eq!(missing_fonts(&office.pdf), [""; 0]);
    assert_eq!(pictures(&office.pdf), 1);
    assert_archive_has(&office, &letter.shown, 2);
}

#[test]
fn a_talk_loses_nothing() {
    let talk = office::pptx();
    let folder = folder("office-talk");
    let office = convert(&folder, "talk.pptx", PPTX, &talk);
    let all = [talk.shown.clone(), talk.hidden].concat();
    assert_eq!(lost(&all, &office.text), [""; 0]);
    let only_in_text = [Missing::NotesOnlyInText, Missing::HiddenSlidesOnlyInText];
    assert_eq!(office.missing, only_in_text);
    assert_eq!(office.created.as_deref(), Some(WRITTEN));
    assert_properties(folder.join("talk.pptx"), PPTX, "Synthetic talk");
    let seen = see(&office.pdf);
    // The third slide is hidden.
    assert_eq!(seen.pages.len(), 2);
    assert_eq!(lost(&talk.shown, &seen.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
    assert_eq!(missing_fonts(&office.pdf), [""; 0]);
    assert_archive_has(&office, &talk.shown, 2);
}

#[test]
fn a_table_loses_nothing_and_keeps_its_stored_results() {
    let table = office::xlsx();
    let folder = folder("office-table");
    let office = convert(&folder, "table.xlsx", XLSX, &table);
    let all = [table.shown.clone(), table.hidden].concat();
    assert_eq!(lost(&all, &office.text), [""; 0]);
    let only_in_text = [Missing::CommentsOnlyInText, Missing::HiddenSheetsOnlyInText];
    assert_eq!(office.missing, only_in_text);
    assert_eq!(office.created.as_deref(), Some(WRITTEN));
    assert_properties(folder.join("table.xlsx"), XLSX, "Synthetic table");
    let seen = see(&office.pdf);
    assert_eq!(seen.pages.len(), 2);
    assert_eq!(lost(&table.shown, &seen.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
    assert_eq!(missing_fonts(&office.pdf), [""; 0]);
    assert_archive_has(&office, &table.shown, 2);
}

#[test]
fn an_old_table_loses_nothing_and_keeps_its_stored_results() {
    let table = old_sheet::table();
    let folder = folder("office-old-table");
    let office = convert_file(&folder, "table.xls", XLS, &table.content);
    let all = [table.shown.clone(), table.hidden].concat();
    assert_eq!(lost(&all, &office.text), [""; 0]);
    let expected = [
        Missing::Charts { count: 1 },
        Missing::CommentsOnlyInText,
        Missing::HiddenSheetsOnlyInText,
    ];
    assert_eq!(office.missing, expected);
    assert_eq!(office.created.as_deref(), Some(WRITTEN));
    assert_properties(folder.join("table.xls"), XLS, "Synthetic table");
    let seen = see(&office.pdf);
    assert_eq!(seen.pages.len(), 2);
    for page in &seen.pages {
        // A4 in points.
        let size = [page.width, page.height].map(f64::round);
        assert_eq!(size, [595.0, 842.0]);
    }
    assert_eq!(lost(&table.shown, &seen.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
    assert_eq!(missing_fonts(&office.pdf), [""; 0]);
    assert_eq!(pictures(&office.pdf), 1);
    assert_archive_has(&office, &table.shown, 2);
}

#[test]
fn a_letter_as_rich_text_loses_nothing() {
    let letter = rich_text::letter();
    let folder = folder("office-rich-text");
    let office = convert_file(&folder, "letter.rtf", RTF, letter.content.as_bytes());
    let all = [letter.shown.clone(), letter.hidden].concat();
    assert_eq!(lost(&all, &office.text), [""; 0]);
    assert_eq!(office.missing, [Missing::CommentsOnlyInText]);
    assert_eq!(office.created.as_deref(), Some(WRITTEN));
    assert_properties(folder.join("letter.rtf"), RTF, "Synthetic letter");
    let seen = see(&office.pdf);
    assert_eq!(seen.pages.len(), 2);
    for page in &seen.pages {
        // A4 in points.
        let size = [page.width, page.height].map(f64::round);
        assert_eq!(size, [595.0, 842.0]);
    }
    assert_eq!(lost(&letter.shown, &seen.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
    assert_eq!(missing_fonts(&office.pdf), [""; 0]);
    assert_eq!(pictures(&office.pdf), 1);
    assert_archive_has(&office, &letter.shown, 2);
}

/// It is written in another way than by Word: no paragraph has an end of its own,
/// and the numbers of a list come from its table.
#[test]
fn a_rich_text_of_another_program_loses_nothing() {
    let folder = folder("office-rich-text-other");
    let office = office(&folder, "textedit.rtf", RTF, rich_text::TEXTEDIT);
    assert_eq!(office.missing, []);
    assert_eq!(office.created, None);
    let seen = see(&office.pdf);
    assert_eq!(seen.pages.len(), 1);
    let words = "Sommerfest Größe: 12,5 m² 1.234,56 €. Привет, 東京. Betrag 17,30 example.org";
    let words: Vec<_> = words.split(' ').collect();
    assert_eq!(lost(&words, &office.text), [""; 0]);
    assert_eq!(lost(&words, &seen.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
    let lines: Vec<_> = seen.text.lines().map(str::trim).collect();
    let list = [
        ["1", "Grill anzünden"],
        ["2", "Tische aufbauen"],
        ["1", "lange Tische"],
        ["2", "kurze Tische"],
        ["3", "Gäste begrüßen"],
        ["•", "Salat"],
        ["•", "Brot"],
    ];
    let has_list = lines.windows(14).any(|part| part == list.concat());
    assert!(has_list, "{lines:?}");
}

/// A wrong number of a paragraph is an error that nobody sees.
#[test]
fn a_contract_has_the_same_numbers_in_each_format() {
    let folder = folder("office-contract");
    let expected = contract::lines();
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let starts = |file: &Path| -> Vec<(String, f32)> {
        let pages = see(file).pages;
        let words = pages.into_iter().flat_map(|page| page.words);
        words.map(|word| (word.text, word.left.round())).collect()
    };
    let office = convert_file(&folder, "contract.docx", DOCX, &pack(&contract::docx()));
    assert_eq!(office.missing, []);
    assert_eq!(words(&office.text), expected.join(" "));
    assert_eq!(words(&see(&office.pdf).text), expected.join(" "));
    let places = starts(&office.pdf);
    for program in [Program::Word, Program::LibreOffice, Program::WordPad] {
        let content = contract::rich_text(program);
        let name = format!("{program:?}.rtf");
        let office = convert_file(&folder, &name, RTF, content.as_bytes());
        assert_eq!(office.missing, [], "{name}");
        // The search finds the numbers too.
        assert_eq!(words(&office.text), expected.join(" "), "{name}");
        let found = starts(&office.pdf);
        let mut pairs = places.iter().zip(&found);
        assert_eq!(pairs.find(|(expected, found)| expected != found), None);
    }
}

#[test]
fn extra_bytes_do_not_change_an_office_document() {
    let folder = folder("office-trailers");
    let files = [
        ("letter.docx", DOCX, office::docx()),
        ("table.xlsx", XLSX, office::xlsx()),
        ("talk.pptx", PPTX, office::pptx()),
    ];
    for (name, media_type, document) in files {
        let zipped = pack(&document.parts);
        let original = convert_file(&folder, name, media_type, &zipped);
        let drawn = see(&original.pdf).text;
        let file = folder.join(name);
        let properties = || {
            PROCESSING
                .properties(
                    &[(file.clone(), media_type.into())],
                    &TimeZone::UTC,
                    &Stop::default(),
                )
                .unwrap()
                .pop()
                .unwrap()
                .unwrap()
        };
        let expected = properties();
        for extra in [vec![b'\n'], vec![0; 512], vec![0; 70_000]] {
            let with_extra = [zipped.as_slice(), &extra].concat();
            let found = convert_file(&folder, name, media_type, &with_extra);
            assert_eq!(found.text, original.text, "{name}");
            assert_eq!(found.created, original.created, "{name}");
            assert_eq!(found.missing, original.missing, "{name}");
            assert_eq!(see(&found.pdf).text, drawn, "{name}");
            assert_eq!(properties(), expected);
            assert_eq!(std::fs::read(&file).unwrap(), with_extra);
        }
        convert_file(
            &folder,
            "download",
            media_type,
            &[zipped.as_slice(), b"\n"].concat(),
        );
    }
}

#[test]
fn a_slide_reports_words_that_run_off_the_page() {
    let folder = folder("long-slide-line");
    let names = (0..60).map(|i| format!("word{i:02}")).collect::<Vec<_>>();
    for wrap in ["none", "square"] {
        let mut parts = office::pptx().parts;
        let slide = "ppt/slides/slide1.xml";
        change(
            &mut parts,
            slide,
            "<a:bodyPr/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"2000\"/><a:t>Boxword",
            &format!(
                "<a:bodyPr wrap=\"{wrap}\"/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1000\"/><a:t>{}",
                names.join(" ")
            ),
        );
        let office = convert_file(&folder, "line.pptx", PPTX, &pack(&parts));
        for word in &names {
            assert!(office.text.contains(word), "{word}: {}", office.text);
        }
        let missing: Vec<_> = office
            .missing
            .iter()
            .filter_map(|line| match line {
                Missing::WordsOnlyInText(words) => Some(words),
                _ => None,
            })
            .collect();
        if wrap == "none" {
            assert!(missing.iter().any(|words| words.count > 10), "{missing:?}");
        } else {
            assert!(missing.is_empty(), "{missing:?}");
        }
    }
}

/// Replaces something in one part.
pub fn changed(document: &OfficeDocument, name: &str, old: &str, new: &str) -> Vec<u8> {
    let mut parts = document.parts.clone();
    change(&mut parts, name, old, new);
    pack(&parts)
}

pub fn change(parts: &mut Parts, name: &str, old: &str, new: &str) {
    let (_, content) = parts.iter_mut().find(|(part, _)| part == name).expect(name);
    let text = std::str::from_utf8(content).unwrap();
    assert!(text.contains(old), "{name} has no {old}");
    *content = text.replacen(old, new, 1).into_bytes();
}

/// Adds a part, a link to it, and its type.
pub fn add(parts: &mut Parts, name: &str, content: Vec<u8>, link: [&str; 4]) {
    let [owner, id, kind, media_type] = link;
    let (folder, file) = owner.rsplit_once('/').unwrap();
    let types = format!("<Override PartName=\"/{name}\" ContentType=\"{media_type}\"/></Types>");
    change(parts, "[Content_Types].xml", "</Types>", &types);
    let link = format!(
        "<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/\
         2006/relationships/{kind}\" Target=\"/{name}\"/></Relationships>"
    );
    let links = format!("{folder}/_rels/{file}.rels");
    change(parts, &links, "</Relationships>", &link);
    parts.push((name.into(), content));
}

pub fn office(folder: &Path, name: &str, media_type: &str, content: &[u8]) -> OfficeFile {
    let file = folder.join(name);
    std::fs::write(&file, content).unwrap();
    PROCESSING
        .office(&file, media_type, &Stop::default())
        .unwrap()
}

/// Depaper does not calculate. So the document has the results of the file, and
/// says which of them are missing or old.
#[test]
fn a_table_says_what_its_formulas_lack() {
    const BOOK: &str = "xl/workbook.xml";
    const SHEET: &str = "xl/worksheets/sheet1.xml";
    let folder = folder("office-formulas");
    let cells = "<row r=\"20\"><c r=\"A20\"><f>1+1</f></c><c r=\"B20\"><f>1+2</f></c>\
                 <c r=\"C20\" t=\"str\"><f>\"\"</f><v></v></c></row>\
                 <row r=\"21\"><c r=\"A21\"><f t=\"array\" ref=\"A21:B22\">C1:D2</f><v>7001</v></c>\
                 <c r=\"B21\"><v>7002</v></c></row>\
                 <row r=\"22\"><c r=\"A22\" t=\"str\"><v>Arrayword</v></c>\
                 <c r=\"B22\" t=\"e\"><v>#DIV/0!</v></c></row></sheetData>";
    let mut parts = office::xlsx().parts;
    change(&mut parts, SHEET, "</sheetData>", cells);
    let table = office(&folder, "table.xlsx", XLSX, &pack(&parts));
    assert!(
        table.missing.contains(&Missing::Formulas { count: 2 }),
        "{:?}",
        table.missing
    );
    let results = ["7001", "7002", "Arrayword", "#DIV/0!", "4711"];
    assert_eq!(lost(&results, &table.text), [""; 0]);
    assert_eq!(lost(&results, &see(&table.pdf).text), [""; 0]);
    let is_old = |missing: &Missing| matches!(missing, Missing::OldResults { .. });
    assert!(!table.missing.iter().any(is_old));

    let settings = "<calcPr calcId=\"124519\" fullCalcOnLoad=\"1\"/></workbook>";
    change(&mut parts, BOOK, "</workbook>", settings);
    let table = office(&folder, "old.xlsx", XLSX, &pack(&parts));
    // The two that have one, and the empty text.
    assert!(
        table.missing.contains(&Missing::OldResults { count: 3 }),
        "{:?}",
        table.missing
    );

    let mut parts = office::xlsx().parts;
    change(&mut parts, SHEET, "<v>4711</v>", "<v>0</v>");
    let table = office(&folder, "zero.xlsx", XLSX, &pack(&parts));
    let line = Missing::EmptyResults { count: 1 };
    assert!(table.missing.contains(&line), "{:?}", table.missing);
}

#[test]
fn a_sheet_that_is_only_a_chart_has_a_line() {
    let folder = folder("office-chart-sheet");
    let mut parts = office::xlsx().parts;
    let chart = "<chartsheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
                 <sheetViews><sheetView workbookViewId=\"0\"/></sheetViews></chartsheet>";
    add(
        &mut parts,
        "xl/chartsheets/sheet1.xml",
        chart.into(),
        [
            "xl/workbook.xml",
            "rId90",
            "chartsheet",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.chartsheet+xml",
        ],
    );
    let sheet = "<sheet name=\"Salaries\" sheetId=\"90\" r:id=\"rId90\"/></sheets>";
    change(&mut parts, "xl/workbook.xml", "</sheets>", sheet);
    let table = office(&folder, "table.xlsx", XLSX, &pack(&parts));
    let expected = [
        Missing::OtherSheets { count: 1 },
        Missing::CommentsOnlyInText,
        Missing::HiddenSheetsOnlyInText,
    ];
    assert_eq!(table.missing, expected);
}

/// No page has them, and the library does not say so.
#[test]
fn a_button_of_a_table_has_a_line() {
    const SHEET: &str = "xl/worksheets/sheet1.xml";
    let folder = folder("office-button");
    let button = "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" \
                  xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><v:shape id=\"_x0000_s1025\">\
                  <v:textbox><div>Buttonword</div></v:textbox><x:ClientData ObjectType=\"Button\">\
                  <x:Anchor>1, 0, 6, 0, 3, 0, 7, 0</x:Anchor></x:ClientData></v:shape></xml>";
    let mut parts = office::xlsx().parts;
    let media_type = "application/vnd.openxmlformats-officedocument.vmlDrawing";
    let link = [SHEET, "rId90", "vmlDrawing", media_type];
    add(&mut parts, "xl/drawings/button.vml", button.into(), link);
    let end = "<legacyDrawing r:id=\"rId90\"/></worksheet>";
    change(&mut parts, SHEET, "</worksheet>", end);
    let table = office(&folder, "table.xlsx", XLSX, &pack(&parts));
    assert!(!see(&table.pdf).text.contains("Buttonword"));
    let missing = table.missing;
    assert!(missing.contains(&Missing::Controls), "{missing:?}");
}

fn old_sheet_with(records: &[Vec<u8>]) -> old_sheet::Sheet {
    let cells = [old_sheet::number(0, 0, 15, 4711.0), records.concat()];
    old_sheet::Sheet {
        name: "First".into(),
        records: cells.concat(),
        ..old_sheet::Sheet::default()
    }
}

/// An old table with one sheet, and with the pictures that its shapes name.
pub fn old_table(pictures: &[(u16, u16, Vec<u8>)], records: &[Vec<u8>]) -> Vec<u8> {
    let globals = [old_sheet::globals(&[]), old_sheet::pictures(pictures)];
    let sheets = [old_sheet_with(records)];
    old_sheet::file(&old_sheet::workbook(&globals.concat(), &sheets))
}

pub fn shape(object: u16, form: u16) -> Shape {
    Shape {
        object,
        form,
        cells: [1, 1, 3, 6],
        ..Shape::default()
    }
}

/// The reader of the cells is silent about these parts.
#[test]
fn each_part_that_an_old_table_loses_has_a_line() {
    let folder = folder("office-old-parts");
    let one = |shape: Shape| old_table(&[], &[old_sheet::shapes(&[shape])]);
    let words = |shape: Shape| Shape {
        text: "Shapeword",
        ..shape
    };
    let picture = |kind: u16| {
        let shape = Shape {
            settings: vec![(0x4104, 1)],
            ..shape(old_sheet::PICTURE, 75)
        };
        let content = b"no picture".to_vec();
        old_table(&[(0x3d4, kind, content)], &[old_sheet::shapes(&[shape])])
    };
    let place = |name: &str| {
        Missing::Pictures(Names {
            count: 1,
            names: vec![name.into()],
        })
    };
    let second = |sheet: old_sheet::Sheet| {
        let sheets = [old_sheet_with(&[]), sheet];
        old_sheet::file(&old_sheet::workbook(&old_sheet::globals(&[]), &sheets))
    };
    let chart = old_sheet::Sheet {
        name: "Chart".into(),
        kind: 2,
        is_hidden: false,
        records: old_sheet::name_in_chart("Shapeword"),
    };
    let macros = old_sheet::Sheet {
        name: "Macro".into(),
        kind: 1,
        ..old_sheet::Sheet::default()
    };
    let with_macros = {
        let globals = old_sheet::globals(&[]);
        let records = old_sheet::workbook(&globals, &[old_sheet_with(&[])]);
        compound_files(&[("Workbook", &records), ("_VBA_PROJECT_CUR/", b"")])
    };
    let button = words(shape(old_sheet::BUTTON, 201));
    // A star.
    let star = words(shape(0x1e, 12));
    let on_a_chart = Shape {
        chart: old_sheet::chart(&["Shapeword"]),
        ..shape(old_sheet::CHART, 201)
    };
    let hidden = Shape {
        settings: vec![(0x03bf, 0x0002_0002)],
        ..words(shape(old_sheet::TEXT_BOX, 202))
    };
    let header = old_table(&[], &[record(0x0866, &[0; 14])]);
    // Another program calculates the results when it opens the file.
    let formula = |result: [u8; 8]| old_sheet::formula(1, 0, result, &[0x1e, 1, 0]);
    let old = [record(0x005e, &[0; 2]), formula(7f64.to_le_bytes())];
    let mut one_old = formula(7f64.to_le_bytes());
    // The settings of the formula, behind the head of the record.
    one_old[4 + 14] = 3;
    // The programs that write these never calculate, and do not say so.
    let empty = formula([3, 0, 0, 0, 0, 0, 0xff, 0xff]);
    // The text of the result should follow, and does not.
    let no_text = formula(old_sheet::TEXT_BEHIND);
    let good = [
        formula([0; 8]),
        empty.clone(),
        old_sheet::formula(2, 0, 7f64.to_le_bytes(), &[0x1e, 7, 0]),
    ];
    let lines = [
        ("button", true, one(button), vec![Missing::Controls]),
        ("star", true, one(star), vec![Missing::Shapes { count: 1 }]),
        (
            "chart",
            true,
            one(on_a_chart),
            vec![Missing::Charts { count: 1 }],
        ),
        ("hidden", true, one(hidden), vec![]),
        ("drawing", false, picture(0xf01b), vec![place("First!B2")]),
        ("broken", false, picture(0xf01e), vec![place("First!B2")]),
        (
            "sheet",
            true,
            second(chart),
            vec![Missing::Charts { count: 1 }],
        ),
        ("macro", false, second(macros), vec![Missing::Macros]),
        ("macros", false, with_macros, vec![Missing::Macros]),
        ("header", false, header, vec![Missing::HeaderPictures]),
        (
            "old",
            false,
            old_table(&[], &old),
            vec![Missing::OldResults { count: 1 }],
        ),
        (
            "one-old",
            false,
            old_table(&[], &[one_old]),
            vec![Missing::OldResults { count: 1 }],
        ),
        (
            "zero",
            false,
            old_table(&[], &[formula([0; 8]), empty.clone()]),
            vec![Missing::EmptyResults { count: 2 }],
        ),
        (
            "no-text",
            false,
            old_table(&[], &[no_text]),
            vec![Missing::Formulas { count: 1 }],
        ),
        ("good", false, old_table(&[], &good), vec![]),
    ];
    // Black, if the kind of the area is one color.
    let filled = |form, kind| Shape {
        settings: vec![(0x0180, kind), (0x0181, 0)],
        font: old_sheet::WHITE,
        ..words(shape(old_sheet::TEXT_BOX, form))
    };
    // Without the dark area, white letters would not be seen.
    let shapes = Missing::Shapes { count: 1 };
    let lines = lines.into_iter().chain([
        ("white", true, one(filled(202, 0)), vec![]),
        ("white-star", true, one(filled(12, 0)), vec![shapes]),
        ("white-pattern", true, one(filled(202, 1)), vec![]),
        (
            "white-photo",
            true,
            one(filled(202, 3)),
            vec![place("First!B2")],
        ),
        ("white-colors", true, one(filled(202, 7)), vec![]),
    ]);
    for (name, has_words, content, expected) in lines {
        let table = office(&folder, &format!("{name}.xls"), XLS, &content);
        assert_eq!(unseen(&table.pdf), [""; 0], "{name}");
        // The words of a hidden shape are somewhere, and that is a line too.
        let only_in_text = |missing: &Missing| matches!(missing, Missing::WordsOnlyInText(_));
        let mut missing = table.missing;
        missing.retain(|missing| !only_in_text(missing));
        assert_eq!(missing, expected, "{name}");
        assert_eq!(table.text.contains("Shapeword"), has_words, "{name}");
        assert!(table.text.contains("4711"), "{name}");
    }
}

/// The words of each page, from the left to the right and then down.
fn words(office: &OfficeFile) -> Vec<Vec<String>> {
    let pages = see(&office.pdf).pages.into_iter();
    let words = pages.map(|page| page.words.into_iter().map(|word| word.text).collect());
    words.collect()
}

#[test]
fn an_old_table_has_the_pages_of_its_author() {
    let folder = folder("office-old-pages");
    let number = |row, column, value| old_sheet::number(row, column, 15, value);
    // The usual font of this file is large. As wide as Excel makes a column for ten
    // digits.
    let wide = [0, 0, 10 * 256 + 182, 15, 0, 0];
    let rows = old_sheet_with(&[
        old_sheet::page(9, "&COddword", ""),
        old_sheet::landscape(),
        old_sheet::other_headers("&CEvenword", "&CFirstword"),
        old_sheet::breaks(&[10, 20], &[]),
        record(0x007d, &old_sheet::numbers(&wide)),
        number(10, 0, 1_234_567_890.0),
        number(20, 0, 4_713.0),
        old_sheet::rule(),
    ]);
    let columns = old_sheet::Sheet {
        name: "Second".into(),
        records: [
            old_sheet::page(9, "", ""),
            old_sheet::breaks(&[], &[2]),
            number(0, 0, 4_714.0),
            number(0, 2, 4_715.0),
        ]
        .concat(),
        ..old_sheet::Sheet::default()
    };
    let records = old_sheet::workbook(&old_sheet::globals(&[]), &[rows, columns]);
    let table = office(&folder, "table.xls", XLS, &old_sheet::file(&records));
    assert_eq!(table.missing, [Missing::Rules]);
    let expected = [
        ["Firstword", "4711"].as_slice(),
        &["Evenword", "1234567890"],
        &["Oddword", "4713"],
        &["4714"],
        &["4715"],
    ];
    assert_eq!(words(&table), expected);
    let pages = see(&table.pdf).pages;
    let is_wide: Vec<_> = pages.iter().map(|page| page.width > page.height).collect();
    assert_eq!(is_wide, [true, true, true, false, false]);
}

#[test]
fn the_shapes_of_a_group_have_their_own_places() {
    let folder = folder("office-old-group");
    let part = |text, part| Shape {
        text,
        part: Some(part),
        ..shape(old_sheet::TEXT_BOX, 202)
    };
    let group = Shape {
        group: Some((2, [0, 0, 1_000, 1_000])),
        cells: [1, 1, 5, 11],
        ..shape(0, 0)
    };
    let shapes = old_sheet::shapes(&[
        group,
        part("Upperword", [0, 0, 500, 200]),
        part("Lowerword", [500, 800, 1_000, 1_000]),
        Shape {
            cells: [1, 12, 5, 17],
            text: "Lastword",
            ..shape(old_sheet::TEXT_BOX, 202)
        },
    ]);
    let table = office(&folder, "table.xls", XLS, &old_table(&[], &[shapes]));
    assert_eq!(table.missing, []);
    let pages = see(&table.pdf).pages;
    let place = |text: &str| {
        let word = pages[0].words.iter().find(|word| word.text == text);
        word.map(|word| (word.left, word.top)).expect(text)
    };
    let [upper, lower, last] = ["Upperword", "Lowerword", "Lastword"].map(place);
    // The group is as wide as the shape below it.
    assert!((upper.0 - last.0).abs() < 1.0, "{upper:?} {last:?}");
    assert!(lower.0 > upper.0 + 40.0, "{upper:?} {lower:?}");
    assert!(lower.1 > upper.1 + 40.0, "{upper:?} {lower:?}");
    assert!(last.1 > lower.1 + 40.0, "{lower:?} {last:?}");
}

/// Red at the left and blue at the right.
fn two_colors() -> Vec<u8> {
    let color = |x, _| image::Rgb(if x < 20 { [255, 0, 0] } else { [0, 0, 255] });
    let mut png = std::io::Cursor::new(Vec::new());
    let picture = image::RgbImage::from_fn(40, 20, color);
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// Whether the pages have red and blue.
fn colors(file: &Path) -> [bool; 2] {
    let pages = draw(file, 100, false);
    let points = || pages.iter().flat_map(|page| page.pixels.as_chunks::<3>().0);
    let has = |color: [u8; 3]| points().any(|point| *point == color);
    [has([255, 0, 0]), has([0, 0, 255])]
}

/// An XLSX file with a picture. `cut` stands behind its content.
fn table_with_picture(picture: Vec<u8>, cut: &str) -> Vec<u8> {
    pack(&parts_with_pictures(picture, cut, 1))
}

/// The same picture `count` times, one below the other.
fn parts_with_pictures(picture: Vec<u8>, cut: &str, count: usize) -> Parts {
    const DRAWING: &str = "xl/drawings/drawing9.xml";
    const SHEET: &str = "xl/worksheets/sheet1.xml";
    let places = (0..count).map(|number| 9 + 4 * number);
    let pictures = places.map(|row| {
        format!(
            "<xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff>\
             <xdr:row>{row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>\
             <xdr:ext cx=\"1000000\" cy=\"500000\"/><xdr:pic><xdr:nvPicPr>\
             <xdr:cNvPr id=\"2\" name=\"Picture\"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill>\
             <a:blip r:embed=\"rId1\"/>{cut}<a:stretch/></xdr:blipFill><xdr:spPr/></xdr:pic>\
             <xdr:clientData/></xdr:oneCellAnchor>"
        )
    });
    let pictures: String = pictures.collect();
    let drawing = format!(
        "<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/\
         spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         {pictures}</xdr:wsDr>"
    );
    let links = "<Relationships \
                 xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                 </Relationships>";
    let mut parts = office::xlsx().parts;
    let media_type = "application/vnd.openxmlformats-officedocument.drawing+xml";
    let link = [SHEET, "rId99", "drawing", media_type];
    add(&mut parts, DRAWING, drawing.into(), link);
    parts.push(("xl/drawings/_rels/drawing9.xml.rels".into(), links.into()));
    let link = [DRAWING, "rId1", "image", "image/png"];
    add(&mut parts, "xl/media/picture.png", picture, link);
    let end = "<drawing r:id=\"rId99\"/></worksheet>";
    change(&mut parts, SHEET, "</worksheet>", end);
    parts
}

/// It can be the part that nobody should see.
#[test]
fn a_page_does_not_show_what_was_cut_from_a_picture() {
    let folder = folder("office-cut");
    let old = |cut: u32| {
        let settings = vec![(0x4104, 1), (0x0102, cut)];
        let shape = Shape {
            settings,
            ..shape(old_sheet::PICTURE, 75)
        };
        old_table(
            &[(0x6e0, 0xf01e, two_colors())],
            &[old_sheet::shapes(&[shape])],
        )
    };
    let cut = "<a:srcRect l=\"50000\"/>";
    let letter = |words: &str| {
        let picture = rich_text::drawn(words, &two_colors());
        format!("{}{picture}\\par}}", rich_text::HEAD).into_bytes()
    };
    for (name, media_type, content, expected) in [
        ("whole.xls", XLS, old(0), [true, true]),
        ("cut.xls", XLS, old(0x8000), [false, true]),
        (
            "whole.xlsx",
            XLSX,
            table_with_picture(two_colors(), ""),
            [true, true],
        ),
        (
            "cut.xlsx",
            XLSX,
            table_with_picture(two_colors(), cut),
            [false, true],
        ),
        ("whole.rtf", RTF, letter("pngblip"), [true, true]),
        (
            "cut.rtf",
            RTF,
            letter("piccropl567\\pngblip"),
            [false, true],
        ),
    ] {
        let table = office(&folder, name, media_type, &content);
        assert_eq!(colors(&table.pdf), expected, "{name}");
    }
}

/// Photos of a phone are large. Only the points that the pages show stay in the
/// memory, and never the points of all photos.
#[test]
fn photos_that_somebody_cut_need_little_memory() {
    let folder = folder("office-photos");
    let mut random = Random(7);
    let photo = image::RgbImage::from_fn(1_600, 1_200, |_, _| {
        image::Rgb([0; 3].map(|_: u8| random.below(256) as u8))
    });
    let mut jpeg = std::io::Cursor::new(Vec::new());
    photo.write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
    let cut = "<a:srcRect l=\"5000\" t=\"5000\"/>";
    let content = pack(&parts_with_pictures(jpeg.into_inner(), cut, 40));
    let file = folder.join("photos.xlsx");
    std::fs::write(&file, content).unwrap();
    let processing = processing(|_, limits| limits.memory = 256 << 20);
    let missing = processing
        .office(&file, XLSX, &Stop::default())
        .unwrap()
        .missing;
    let is_lost = |missing: &Missing| matches!(missing, Missing::Pictures(_));
    assert!(!missing.iter().any(is_lost), "{missing:?}");
}

/// The library says nothing about them.
#[test]
fn a_picture_that_the_library_leaves_out_has_a_line() {
    let folder = folder("office-left-out");
    // A shape in cell C30 with a photo as its area.
    let shape = "<xdr:oneCellAnchor><xdr:from><xdr:col>2</xdr:col><xdr:colOff>0</xdr:colOff>\
                 <xdr:row>29</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>\
                 <xdr:ext cx=\"900000\" cy=\"900000\"/><xdr:sp><xdr:nvSpPr>\
                 <xdr:cNvPr id=\"3\" name=\"Shape\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr>\
                 <a:prstGeom prst=\"rect\"/><a:blipFill><a:blip r:embed=\"rId1\"/></a:blipFill>\
                 </xdr:spPr></xdr:sp><xdr:clientData/></xdr:oneCellAnchor></xdr:wsDr>";
    for (name, from, to, place) in [
        ("whole", "r:embed=", "r:embed=", None),
        // The file has only the address of the picture.
        ("linked", "r:embed=", "r:link=", Some("First!B10")),
        ("area", "</xdr:wsDr>", shape, Some("First!C30")),
    ] {
        let mut parts = parts_with_pictures(two_colors(), "", 1);
        change(&mut parts, "xl/drawings/drawing9.xml", from, to);
        let table = office(&folder, &format!("{name}.xlsx"), XLSX, &pack(&parts));
        let names = table.missing.iter().find_map(|missing| match missing {
            Missing::Pictures(names) => Some(names.names.clone()),
            _ => None,
        });
        assert_eq!(names, place.map(|place| vec![place.into()]), "{name}");
    }
}

#[test]
fn a_damaged_picture_of_a_table_has_a_line() {
    let folder = folder("office-damaged-picture");
    let mut half = two_colors();
    half.truncate(half.len() / 2);
    let shape = Shape {
        settings: vec![(0x4104, 1)],
        ..shape(old_sheet::PICTURE, 75)
    };
    let shapes = old_sheet::shapes(&[shape]);
    let old = old_table(&[(0x6e0, 0xf01e, half.clone())], &[shapes]);
    let new = table_with_picture(half, "");
    for (name, media_type, content, place) in [
        ("table.xls", XLS, old, "First!B2"),
        ("table.xlsx", XLSX, new, "First!B10"),
    ] {
        let missing = office(&folder, name, media_type, &content).missing;
        let line = Missing::Pictures(Names {
            count: 1,
            names: vec![place.into()],
        });
        assert!(missing.contains(&line), "{name}: {missing:?}");
    }
}

/// Excel shows it only in the line for formulas, and the text has it as it has a
/// hidden word.
#[test]
fn a_number_that_its_form_hides_is_in_the_text() {
    let folder = folder("office-hidden-number");
    let form = [old_sheet::numbers(&[165]), old_sheet::text(";;;")].concat();
    let look = [0, 165, 1, 0x20, 0, 0, 0, 0, 0, 0x20c0];
    let globals = [
        old_sheet::globals(&[]),
        record(0x041e, &form),
        record(0x00e0, &old_sheet::numbers(&look)),
    ];
    let cells = [(1, 90_210.5), (2, 0.0)].map(|(row, value)| old_sheet::number(row, 0, 17, value));
    let sheets = [old_sheet_with(&cells)];
    let records = old_sheet::workbook(&globals.concat(), &sheets);
    let table = office(&folder, "table.xls", XLS, &old_sheet::file(&records));
    assert_eq!(table.text, "First\n4711\n90210.5");
    assert_eq!(words(&table), [["4711"]]);
}

/// Other programs write them.
#[test]
fn a_sheet_can_have_a_name_that_excel_does_not_allow() {
    let folder = folder("office-old-names");
    let long = "A name with more than 31 letters, and a comma";
    let names = ["Blatt/1", long, "", "Twice", "twice", "Sheet1"];
    let sheet = |name: &str| {
        let mut sheet = old_sheet_with(&[old_sheet::page(9, "&C&A", "")]);
        sheet.name = name.into();
        sheet
    };
    let records = old_sheet::workbook(&old_sheet::globals(&[]), &names.map(sheet));
    let table = office(&folder, "table.xls", XLS, &old_sheet::file(&records));
    assert_eq!(table.missing, []);
    let expected = names.map(|name| match name {
        "" => "\n4711".into(),
        _ => format!("{name}\n{name}\n4711"),
    });
    assert_eq!(table.text, expected.join("\n\n"));
    assert_eq!(words(&table)[0], ["Blatt/1", "4711"]);
}

#[test]
fn each_part_that_a_rich_text_loses_has_a_line() {
    let folder = folder("office-rich-text-parts");
    let picture = |kind: &str| rich_text::drawn(kind, b"no picture");
    let shape = |kind: u16, parts: &str| {
        format!(
            "{{\\shp{{\\*\\shpinst\\shpleft0\\shptop0\\shpright2000\\shpbottom2000\
             {{\\sp{{\\sn shapeType}}{{\\sv {kind}}}}}{parts}}}}}"
        )
    };
    let object =
        |result: &str| format!("{{\\object\\objemb{{\\*\\objdata 0105}}{{\\result {result}}}}}");
    let pictures = || {
        Missing::Pictures(Names {
            count: 1,
            names: Vec::new(),
        })
    };
    let good = rich_text::drawn("pngblip", &office::picture());
    let lines = [
        ("star", shape(12, ""), vec![Missing::Shapes { count: 1 }]),
        ("words", shape(12, "{\\shptxt Shapeword\\par}"), vec![]),
        // The library knows a rectangle, and says nothing about a picture in it.
        (
            "photo",
            shape(1, &format!("{{\\sp{{\\sn pib}}{{\\sv {good}}}}}")),
            vec![],
        ),
        ("mac", picture("macpict"), vec![pictures()]),
        ("bitmap", picture("dibitmap0"), vec![pictures()]),
        (
            "area",
            shape(1, &format!("{{\\sp{{\\sn fillBlip}}{{\\sv {good}}}}}")),
            vec![pictures()],
        ),
        // LibreOffice writes the picture of a frame two times.
        (
            "frame",
            shape(
                75,
                &["pib", "fillBlip"]
                    .map(|name| format!("{{\\sp{{\\sn {name}}}{{\\sv {good}}}}}"))
                    .concat(),
            ),
            vec![],
        ),
        // The star has a copy as a picture, and the other picture is lost.
        (
            "copy",
            format!(
                "{}{}",
                shape(12, "").replacen("}}}}", &format!("}}}}}}{{\\shprslt{good}}}}}"), 1),
                picture("macpict")
            ),
            vec![pictures()],
        ),
        (
            "address",
            "{\\field{\\*\\fldinst INCLUDEPICTURE a.png}{\\fldrslt }}".into(),
            vec![pictures()],
        ),
        // A check mark is in the place of the letter "u with two dots".
        (
            "sign",
            "{\\fonttbl{\\f9\\fcharset2 Wingdings;}}{\\f9\\'fc}".into(),
            vec![],
        ),
        (
            "list-numbers",
            "{\\*\\pn\\pnlvlbody\\pndec}".into(),
            vec![Missing::ListNumbers { count: 1 }],
        ),
        ("file", object(""), vec![pictures()]),
        ("file-with-picture", object(&good), vec![]),
        (
            "list",
            "{\\*\\listtable{\\list{\\listlevel\\levelpicture0}}}".into(),
            vec![pictures()],
        ),
        ("file-with-words", object("Shapeword"), vec![]),
        // Nobody knows on which day somebody wanted to print it.
        (
            "date",
            "{\\field{\\*\\fldinst DATE}}".into(),
            vec![Missing::Other],
        ),
        // As in the other formats of Word.
        (
            "hidden",
            "{\\v Hiddenword}".into(),
            vec![Missing::WordsOnlyInText(Names {
                count: 1,
                names: vec!["Hiddenword".into()],
            })],
        ),
        (
            "deleted",
            "{\\deleted Deletedword}".into(),
            vec![Missing::DeletedText],
        ),
    ];
    for (name, body, expected) in lines {
        let words = if body.contains("Shapeword") {
            "4711 Shapeword"
        } else {
            "4711"
        };
        let content = format!("{}\\pard\\plain\\fs24 4711 {body}\\par}}", rich_text::HEAD);
        let text = office(&folder, &format!("{name}.rtf"), RTF, content.as_bytes());
        assert_eq!(text.missing, expected, "{name}");
        assert_eq!(
            lost(&words.split(' ').collect::<Vec<_>>(), &text.text),
            [""; 0],
            "{name}"
        );
        assert!(!text.text.contains("Deletedword"), "{name}");
    }
    let content = format!("{}\\pard\\plain\\fs24 4711 Lastword", rich_text::HEAD);
    let text = office(&folder, "half.rtf", RTF, content.as_bytes());
    assert_eq!(text.missing, [Missing::DamagedParts { count: 1 }]);
    assert_eq!(lost(&["4711", "Lastword"], &text.text), [""; 0]);
}

/// A table is imported completely, or the person reads the reason.
#[test]
fn an_old_table_that_is_not_complete_is_refused() {
    let folder = folder("office-old-damage");
    let globals = old_sheet::globals(&[]);
    let mut sheets = [old_sheet_with(&[]), old_sheet_with(&[])];
    sheets[1].name = "Second".into();
    let whole = old_sheet::workbook(&globals, &sheets);
    let last = whole.len() - sheets[1].records.len() - 24;
    let mut without_a_sheet = whole.clone();
    without_a_sheet[last..].fill(0);
    let cuts = [whole.len() - 4, last + 30, last].map(|end| whole[..end].to_vec());
    for (number, records) in cuts.into_iter().chain([without_a_sheet]).enumerate() {
        let file = folder.join(format!("{number}.xls"));
        std::fs::write(&file, old_sheet::file(&records)).unwrap();
        let error = PROCESSING.office(&file, XLS, &Stop::default()).err();
        let is_refused = matches!(
            error,
            Some(Error::File(FileError::OfficeNotReadable { .. }))
        );
        assert!(is_refused, "{number}: {error:?}");
    }
}

/// The libraries read such a part up to the damage, or not at all, and say
/// nothing.
#[test]
fn a_damaged_part_of_a_file_has_a_line() {
    let folder = folder("office-damaged-part");
    let check = |name: &str, media_type: &str, content: &[u8]| {
        let file = office(&folder, name, media_type, content);
        let missing = file.missing;
        let damaged = Missing::DamagedParts { count: 1 };
        assert!(missing.contains(&damaged), "{name}: {missing:?}");
        // The word stands before the damage.
        let is_named = |missing: &Missing| match missing {
            Missing::Words(words) => words.names.iter().any(|word| word == "Headingword"),
            _ => false,
        };
        let is_there = file.text.contains("Headingword");
        assert!(
            is_there || missing.iter().any(is_named),
            "{name}: {missing:?}"
        );
    };
    let slide = "ppt/slides/slide1.xml";
    let talk = office::pptx();
    let cut = |parts: &Parts, name: &str| {
        let mut parts = parts.clone();
        let (_, content) = parts.iter_mut().find(|(part, _)| part == name).unwrap();
        content.truncate(content.len() * 2 / 3);
        pack(&parts)
    };
    check("cut.pptx", PPTX, &cut(&talk.parts, slide));
    for (name, damage) in [("sign", " & "), ("end", "</a:x>"), ("name", "&nobody;")] {
        let word = format!("Celltwo{damage}");
        let talk = changed(&talk, slide, "Celltwo", &word);
        check(&format!("{name}.pptx"), PPTX, &talk);
    }
    let footer = cut(&office::docx().parts, "word/footer1.xml");
    check("footer.docx", DOCX, &footer);

    // A valid package with a trailing line break is compared like the original.
    let mut longer = pack(&office::docx().parts);
    longer.push(b'\n');
    let letter = office(&folder, "longer.docx", DOCX, &longer);
    assert!(letter.text.contains("Headingword"));
    assert_eq!(letter.missing, [Missing::CommentsOnlyInText]);
}

/// The same file, but one part of the ZIP file does not fit its checksum. With `is_unreadable`,
/// also its packed bytes are damaged.
fn spoiled(parts: &Parts, name: &str, is_unreadable: bool) -> Vec<u8> {
    const LOCAL: &[u8] = b"PK\x03\x04";
    const CENTRAL: &[u8] = b"PK\x01\x02";
    let mut file = pack(parts);
    let number = |file: &[u8], at: usize, size: usize| {
        let bytes = file[at..at + size].iter().rev();
        bytes.fold(0, |number, byte| number << 8 | usize::from(*byte))
    };
    // The place of the checksum and of the name in both kinds of headers.
    for (kind, checksum, start) in [(LOCAL, 14, 30), (CENTRAL, 16, 46)] {
        let is_header = |at: &usize| {
            file[*at..].starts_with(kind)
                && file[at + start..].starts_with(name.as_bytes())
                && number(&file, at + start - if start == 30 { 4 } else { 18 }, 2) == name.len()
        };
        let at = (0..file.len() - start).find(is_header).expect(name);
        file[at + checksum] ^= 0x5a;
        if is_unreadable && kind == CENTRAL {
            let (size, local) = (number(&file, at + 20, 4), number(&file, at + 42, 4));
            let content = local + 30 + number(&file, local + 26, 2) + number(&file, local + 28, 2);
            for byte in &mut file[content + size / 2..][..6] {
                *byte ^= 0xff;
            }
        }
    }
    file
}

/// A letter as OpenDocument. Its header is in the part with the styles.
fn open_letter() -> Parts {
    let document = |kind: &str, body: &str| {
        let names = [
            ("office", "office"),
            ("style", "style"),
            ("text", "text"),
            ("fo", "xsl-fo-compatible"),
        ];
        let names = names.map(|(prefix, name)| {
            format!("xmlns:{prefix}=\"urn:oasis:names:tc:opendocument:xmlns:{name}:1.0\"")
        });
        let names = names.join(" ");
        let content = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
             <office:document-{kind} {names} office:version=\"1.3\">{body}\
             </office:document-{kind}>"
        );
        (format!("{kind}.xml"), content.into_bytes())
    };
    vec![
        ("mimetype".into(), ODT.into()),
        document(
            "content",
            "<office:body><office:text><text:p>Bodyword</text:p></office:text></office:body>",
        ),
        document(
            "styles",
            "<office:automatic-styles><style:page-layout style:name=\"pm1\">\
             <style:page-layout-properties fo:page-width=\"21cm\" fo:page-height=\"29.7cm\"/>\
             </style:page-layout></office:automatic-styles><office:master-styles>\
             <style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\">\
             <style:header><text:p>Headerword</text:p></style:header>\
             </style:master-page></office:master-styles>",
        ),
    ]
}

/// One damaged part is no reason to refuse a whole file. The rest of it comes into the archive,
/// and the report says what is missing.
#[test]
fn a_part_with_a_wrong_checksum_does_not_refuse_the_file() {
    let folder = folder("office-wrong-checksum");
    let slide = Missing::Slides { count: 1 };
    let letter = open_letter();
    let (talk, open_talk) = (office::pptx().parts, open::odp().parts);
    let (table, drawing) = (open::ods().parts, open::odg().parts);
    // The part, a word of another part, and what the report has to say.
    for (name, kind, parts, part, word, line) in [
        (
            "letter.docx",
            DOCX,
            &office::docx().parts,
            "word/header1.xml",
            "Headingword",
            None,
        ),
        (
            "letter.odt",
            ODT,
            &letter,
            "content.xml",
            "Headerword",
            None,
        ),
        ("letter.odt", ODT, &letter, "styles.xml", "Bodyword", None),
        (
            "talk.pptx",
            PPTX,
            &talk,
            "ppt/slides/slide1.xml",
            "Secondslide",
            Some(slide),
        ),
        (
            "talk.pptx",
            PPTX,
            &talk,
            "ppt/notesSlides/notesSlide1.xml",
            "Headingword",
            None,
        ),
        (
            "talk.odp",
            ODP,
            &open_talk,
            "styles.xml",
            "Headingword",
            None,
        ),
        ("drawing.odg", ODG, &drawing, "styles.xml", "Rectword", None),
        ("table.ods", ODS, &table, "styles.xml", "Headingword", None),
    ] {
        for is_unreadable in [false, true] {
            let content = spoiled(parts, part, is_unreadable);
            let file = office(&folder, name, kind, &content);
            assert!(file.text.contains(word), "{name} {part}: {}", file.text);
            let lines = [Some(Missing::NotCompared), line.clone()];
            for line in lines.iter().flatten() {
                assert!(
                    file.missing.contains(line),
                    "{name} {part}: {:?}",
                    file.missing
                );
            }
        }
    }
    // These have no words. So all words are compared, and the report does not say otherwise.
    for (name, kind, parts) in [
        ("talk.odp", ODP, &open_talk),
        ("drawing.odg", ODG, &drawing),
        ("table.ods", ODS, &table),
    ] {
        let whole = office(&folder, name, kind, &pack(parts));
        for part in ["Pictures/image1.png", "meta.xml", "META-INF/manifest.xml"] {
            for is_unreadable in [false, true] {
                let content = spoiled(parts, part, is_unreadable);
                let file = office(&folder, name, kind, &content);
                assert_eq!(file.text, whole.text, "{name} {part}");
                let is_new = |line: &&Missing| !whole.missing.contains(line);
                let new: Vec<_> = file.missing.iter().filter(is_new).collect();
                let is_picture = part.starts_with("Pictures");
                assert_eq!(new.len(), usize::from(is_picture), "{name} {part}: {new:?}");
                assert!(new.iter().all(|line| matches!(line, Missing::Pictures(_))));
            }
        }
    }
}

/// The day of the import would look like a day of the document.
#[test]
fn a_date_on_a_slide_is_the_one_that_the_author_saw() {
    let folder = folder("office-dates");
    let talk = depaper_test_documents::office::pptx();
    let old = "<a:t>Boxword</a:t></a:r>";
    let with = |saved: &str| {
        let field = format!(
            r#"{old}<a:fld id="{{B1C5A4F0-6C0D-4F0B-9C35-2A7D8B1E0F11}}" type="datetime1"><a:rPr lang="en-US" sz="2000"/><a:t>{saved}</a:t></a:fld>"#
        );
        changed(&talk, "ppt/slides/slide1.xml", old, &field)
    };
    let seen = office(&folder, "saved.pptx", PPTX, &with(" 7/4/2013"));
    assert!(see(&seen.pdf).text.contains("7/4/2013"));
    assert!(seen.text.contains("7/4/2013"));
    assert_eq!(unseen(&seen.pdf), [""; 0]);
    let is_empty = |missing: &Missing| matches!(missing, Missing::Fields { .. });
    assert!(!seen.missing.iter().any(is_empty));

    let empty = office(&folder, "empty.pptx", PPTX, &with(""));
    assert!(empty.missing.contains(&Missing::Fields { count: 1 }));
    let year = unix_year();
    assert!(!see(&empty.pdf).text.contains(&year), "{year}");
}

/// The year of today, for example "2026".
fn unix_year() -> String {
    let now = std::time::SystemTime::now();
    let days = now.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() / 86_400;
    (1970 + days * 400 / 146_097).to_string()
}

/// Word takes such a file into the letter when it opens it.
#[test]
fn a_file_that_is_inserted_into_a_letter_is_not_lost_in_silence() {
    const DOCUMENT: &str = "word/document.xml";
    let folder = folder("office-inserted");
    let inner = changed(&office::docx(), DOCUMENT, "Headingword", "Innerword");
    let page = "<html><body><p>Pageword</p></body></html>";
    let with_picture = "<html><body><p>Photoword</p><img src=\"https://example.org/a.png\">\
                        </body></html>";
    let mail = "MIME-Version: 1.0\r\nContent-Type: multipart/related; boundary=\"b\"\r\n\r\n--b\r\n\
                Content-Type: text/html; charset=\"utf-8\"\r\n\r\n<html><body><p>Mailword</p></body>\
                </html>\r\n--b--\r\n";
    let rich = r"{\rtf1\ansi{\fonttbl{\f0 Arial;}}\f0 Richword\par}";
    let files: [(&str, &str, &[u8], &str, u64); 8] = [
        ("a.docx", DOCX, &inner, "Innerword", 0),
        ("b.htm", "text/html", page.as_bytes(), "Pageword", 0),
        ("c.txt", "text/plain", b"Plainword", "Plainword", 0),
        ("d.mht", "message/rfc822", mail.as_bytes(), "Mailword", 0),
        // Its pictures would be lost without a sign.
        ("e.rtf", "application/rtf", rich.as_bytes(), "Richword", 1),
        (
            "f.htm",
            "text/html",
            with_picture.as_bytes(),
            "Photoword",
            1,
        ),
        ("g.docx", DOCX, b"PK\x03\x04 is no package", "", 1),
        ("h.bin", "application/octet-stream", b"\x01\x02", "", 1),
    ];
    for (file, media_type, content, word, incomplete) in files {
        let mut parts = office::docx().parts;
        let name = format!("word/{file}");
        let link = [DOCUMENT, "rId90", "aFChunk", media_type];
        add(&mut parts, &name, content.into(), link);
        let place = "<w:altChunk r:id=\"rId90\"/><w:sectPr>";
        change(&mut parts, DOCUMENT, "<w:sectPr>", place);
        let letter = office(&folder, &format!("{file}.docx"), DOCX, &pack(&parts));
        assert!(letter.text.contains(word), "{file}: {}", letter.text);
        assert!(see(&letter.pdf).text.contains(word), "{file}");
        let counts = letter.missing.iter().filter_map(|missing| match missing {
            Missing::InsertedFiles { count } => Some(*count),
            _ => None,
        });
        assert_eq!(
            counts.sum::<u64>(),
            incomplete,
            "{file}: {:?}",
            letter.missing
        );
    }

    // A header has a list of links of its own. The file does not have the first of
    // these parts, and the second is damaged.
    const HEADER: &str = "word/header1.xml";
    let mut parts = office::docx().parts;
    let names = "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
    let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/aFChunk";
    let links = format!(
        "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"{kind}\" Target=\"nowhere.docx\"/></Relationships>"
    );
    parts.push(("word/_rels/header1.xml.rels".into(), links.into_bytes()));
    let damaged = b"PK\x03\x04 is no package";
    let link = [HEADER, "rId2", "aFChunk", DOCX];
    add(&mut parts, "word/inner.docx", damaged.to_vec(), link);
    let chunks = format!("<w:altChunk {names} r:id=\"rId1\"/><w:altChunk {names} r:id=\"rId2\"/>");
    change(&mut parts, HEADER, "</w:hdr>", &(chunks + "</w:hdr>"));
    let letter = office(&folder, "header.docx", DOCX, &pack(&parts));
    assert!(letter.text.contains("Headerword"));
    let expected = Missing::InsertedFiles { count: 2 };
    assert!(letter.missing.contains(&expected), "{:?}", letter.missing);
}

pub fn levels(open: &str, close: &str, depth: usize) -> String {
    open.repeat(depth) + &close.repeat(depth)
}

const LETTER: &str = "word/document.xml";

fn with_entity(letter: &OfficeDocument, start: &str) -> Vec<u8> {
    let mut document = letter.clone();
    let mut parts = document.parts.iter_mut();
    let (_, content) = parts.find(|(name, _)| name == LETTER).unwrap();
    let text = String::from_utf8(std::mem::take(content)).unwrap();
    let text = text.replacen("<w:document", &format!("{start}<w:document"), 1);
    *content = text.replacen("Headingword", "&i;", 1).into_bytes();
    pack(&document.parts)
}

fn with_formula(table: &OfficeDocument, formula: &str) -> Vec<u8> {
    changed(
        table,
        "xl/worksheets/sheet1.xml",
        "<f>1+1</f><v>4711</v>",
        &format!("<f>{formula}</f>"),
    )
}

/// A name for the messages of a test, the type, and the content.
pub type Trap = (&'static str, &'static str, Vec<u8>);

/// Office files that name something outside of them: a file, a server or a
/// program.
fn lures(secret: &Path) -> Vec<Trap> {
    let letter = office::docx();
    let entity = format!(
        "<!DOCTYPE x [<!ENTITY i SYSTEM \"file://{}\">]>",
        secret.display()
    );
    let picture = |target: &str| {
        let link = "Target=\"media/image1.png\"";
        let new = format!("Target=\"{target}\" TargetMode=\"External\"");
        changed(&letter, "word/_rels/document.xml.rels", link, &new)
    };
    let field = |code: &str| {
        let old = " DATE \\@ &quot;yyyy-MM-dd&quot; ";
        changed(&letter, LETTER, old, code)
    };
    vec![
        ("entity-of-a-file", DOCX, with_entity(&letter, &entity)),
        (
            "picture-of-the-system",
            DOCX,
            picture(&format!("file://{}", secret.display())),
        ),
        (
            "picture-of-the-network",
            DOCX,
            picture("http://127.0.0.1:9/picture.png"),
        ),
        (
            "field-with-a-file",
            DOCX,
            field(&format!(" INCLUDETEXT &quot;{}&quot; ", secret.display())),
        ),
        (
            "field-with-a-program",
            DOCX,
            field(" DDEAUTO c:\\\\windows\\\\system32\\\\cmd.exe &quot;/k&quot; "),
        ),
        (
            "formula-with-an-address",
            XLSX,
            with_formula(
                &office::xlsx(),
                "WEBSERVICE(&quot;http://127.0.0.1:9/&quot;)",
            ),
        ),
    ]
}

/// Rich Text files with one trap each.
fn rich_text_traps(secret: &Path) -> Vec<Trap> {
    const DEEP: usize = 100_000;
    let letter = rich_text::letter().content.into_bytes();
    let picture_at = letter.windows(8).position(|it| it == b"\\pngblip").unwrap();
    let file = |body: &str| format!("{}\\pard\\plain {body}\\par}}", rich_text::HEAD).into_bytes();
    let nested = |start: &str, end: &str| {
        file(&format!(
            "{}Deepword{}",
            start.repeat(DEEP),
            end.repeat(DEEP)
        ))
    };
    // The width and the height stand in the first part.
    let mut wide = Vec::from(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
    wide.extend([0, 1, 0, 0, 0, 1, 0, 0, 8, 2, 0, 0, 0, 0, 0, 0, 0]);
    let wide = rich_text::drawn("pngblip", &wide);
    let huge = rich_text::drawn("pngblip", &office::picture()).replace("1134", "2147483647");
    let field = |code: &str| {
        let result = "{\\fldrslt Resultword}";
        file(&format!("{{\\field{{\\*\\fldinst {code}}}{result}}}"))
    };
    let path = secret.to_str().unwrap();
    let shape = "{\\shp{\\*\\shpinst\\shpleft0\\shptop0\\shpright-2147483648\\shpbottom2147483647\
                 {\\sp{\\sn shapeType}{\\sv 202}}{\\shptxt Shapeword\\par}}}";
    let row = "\\trowd\\cellx100\\cellx200\\intbl a\\cell b\\cell\\row\n";
    let cells = "\\cellx100".repeat(DEEP) + &"\\intbl\\cell".repeat(DEEP);
    let sizes = "\\paperw2147483647\\paperh1\\margl-9\\li2147483647\\fi-2147483648\\fs2147483647\\sb9999999";
    vec![
        ("rich-half", RTF, letter[..picture_at + 60].to_vec()),
        ("rich-start", RTF, letter[..300].to_vec()),
        ("rich-groups", RTF, nested("{", "}")),
        ("rich-open-groups", RTF, nested("{", "")),
        ("rich-fields", RTF, nested("{\\field{\\fldrslt ", "}}")),
        ("rich-notes", RTF, nested("{\\footnote ", "}")),
        (
            "rich-shapes",
            RTF,
            nested("{\\shp{\\*\\shpinst{\\shptxt ", "}}}"),
        ),
        ("rich-objects", RTF, nested("{\\object{\\result ", "}}")),
        (
            "rich-formulas",
            RTF,
            nested("{\\mmath{\\moMath{\\mf{\\mnum ", "}}}}"),
        ),
        ("rich-new-versions", RTF, nested("{\\upr{a}{\\*\\ud ", "}}")),
        (
            "rich-tables",
            RTF,
            file(&format!(
                "{}Deepword",
                "\\itap9999\\intbl a\\nestcell".repeat(DEEP)
            )),
        ),
        ("rich-rows", RTF, file(&row.repeat(DEEP))),
        ("rich-cells", RTF, file(&format!("\\trowd{cells}\\row"))),
        ("rich-boxes", RTF, file(&shape.repeat(20_000))),
        ("rich-wide-picture", RTF, file(&wide)),
        ("rich-huge-picture", RTF, file(&huge)),
        ("rich-long-bytes", RTF, file("\\bin2147483647 Hiddenword")),
        (
            "rich-long-fallback",
            RTF,
            file("\\uc2147483647\\u-2147483648 Hiddenword"),
        ),
        ("rich-sizes", RTF, file(&format!("{sizes} Sizeword"))),
        ("rich-breaks", RTF, file(&"\\page\\sect".repeat(DEEP))),
        (
            "rich-text-of-the-system",
            RTF,
            field(&format!("INCLUDETEXT \"{path}\"")),
        ),
        (
            "rich-picture-of-the-system",
            RTF,
            field(&format!("INCLUDEPICTURE \"{path}\" \\\\d")),
        ),
        (
            "rich-picture-of-the-network",
            RTF,
            field("INCLUDEPICTURE \"http://127.0.0.1:9/a.png\""),
        ),
        (
            "rich-program",
            RTF,
            field("DDEAUTO c:\\\\windows\\\\cmd.exe \"/k\""),
        ),
        (
            "rich-template",
            RTF,
            file(&format!(
                "{{\\*\\template {path}}}{{\\*\\filetbl{{\\file\\fid1 {path}}}}}\
                           {{\\subdocument1 }}Mainword"
            )),
        ),
        (
            "rich-object",
            RTF,
            file(
                "{\\object\\objautlink\\objupdate{\\*\\objclass Word.Document.8}\
                  {\\*\\objdata 0105000002000000}}Mainword",
            ),
        ),
    ]
}

/// Office files with one trap each.
fn traps(secret: &Path) -> Vec<Trap> {
    let (letter, table, talk) = (office::docx(), office::xlsx(), office::pptx());
    let body = LETTER;
    let sheet = "xl/worksheets/sheet1.xml";
    let slide = "ppt/slides/slide1.xml";
    let good = pack(&letter.parts);
    let entities = "<!DOCTYPE x [<!ENTITY a \"aaaaaaaaaa\">\
        <!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;\"><!ENTITY c \"&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;\">\
        <!ENTITY d \"&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;\"><!ENTITY e \"&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;\">\
        <!ENTITY f \"&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;\"><!ENTITY g \"&f;&f;&f;&f;&f;&f;&f;&f;&f;&f;\">\
        <!ENTITY h \"&g;&g;&g;&g;&g;&g;&g;&g;&g;&g;\"><!ENTITY i \"&h;&h;&h;&h;&h;&h;&h;&h;&h;&h;\">]>";
    let large = |mut document: OfficeDocument, name: &str, end: &str| {
        let (_, content) = document
            .parts
            .iter_mut()
            .find(|(part, _)| part == name)
            .unwrap();
        let text = String::from_utf8(std::mem::take(content)).unwrap();
        let (start, rest) = text.split_once(end).expect(end);
        *content = [
            start.as_bytes(),
            &vec![b' '; 300 << 20],
            end.as_bytes(),
            rest.as_bytes(),
        ]
        .concat();
        pack(&document.parts)
    };
    // The same length, so the places in the file stay right.
    let climbing = {
        let (old, new) = (b"word/media/image1.png", b"../../../../climb.png");
        let mut file = good.clone();
        while let Some(at) = file.windows(old.len()).position(|part| part == old) {
            file[at..at + new.len()].copy_from_slice(new);
        }
        file
    };
    let wide = {
        let mut document = letter.clone();
        let (_, content) = document
            .parts
            .iter_mut()
            .find(|(name, _)| name.ends_with(".png"))
            .unwrap();
        // The width and the height stand in the first part of a PNG file.
        content[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
        pack(&document.parts)
    };
    let tables = levels(
        "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol/></w:tblGrid><w:tr><w:tc>",
        "<w:p/></w:tc></w:tr></w:tbl>",
        5_000,
    );
    let end = "<w:sectPr>";
    let far = "<row r=\"1048576\"><c r=\"XFD1048576\" t=\"inlineStr\"><is><t>Farword</t></is></c></row></sheetData>";
    let mut traps = lures(secret);
    traps.extend([
        ("empty-zip", DOCX, pack(&vec![("empty".into(), Vec::new())])),
        ("no-end", DOCX, good[..good.len() / 2].to_vec()),
        ("only-the-start", DOCX, good[..100].to_vec()),
        ("another-type", XLSX, good.clone()),
        ("many-entities", DOCX, with_entity(&letter, entities)),
        ("name-outside", DOCX, climbing),
        ("wide-picture", DOCX, wide),
        ("large-letter", DOCX, large(letter.clone(), body, "</w:body>")),
        ("large-table", XLSX, large(table.clone(), sheet, "</sheetData>")),
        ("large-slide", PPTX, large(talk.clone(), slide, "</p:spTree>")),
        ("nested-tables", DOCX, changed(&letter, body, end, &(tables + end))),
        ("many-pages", DOCX, changed(&letter, body, end, &("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>".repeat(200_000) + end))),
        ("nested-groups", PPTX, changed(&talk, slide, "</p:spTree>", &(levels("<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"9\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>", "</p:grpSp>", 20_000) + "</p:spTree>"))),
        ("huge-slide", PPTX, changed(&talk, "ppt/presentation.xml", "cx=\"9144000\" cy=\"5143500\"", "cx=\"2147483647\" cy=\"2147483647\"")),
        ("many-boxes", PPTX, changed(&talk, slide, "</p:spTree>", &("<p:sp><p:nvSpPr><p:cNvPr id=\"9\" name=\"\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"9000000\" cy=\"5000000\"/></a:xfrm><a:prstGeom prst=\"ellipse\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"00FF00\"><a:alpha val=\"1000\"/></a:srgbClr></a:solidFill></p:spPr></p:sp>".repeat(50_000) + "</p:spTree>"))),
        ("far-cell", XLSX, changed(&table, sheet, "</sheetData>", far)),
        ("nested-formula", XLSX, with_formula(&table, &levels("(1+", ")", 50_000))),
        ("formula-of-itself", XLSX, with_formula(&table, "SUM(B1:B1048576)*B3")),
        ("large-formula", XLSX, with_formula(&table, "REPT(REPT(&quot;x&quot;,32767),32767)&amp;SEQUENCE(1048576,16384)")),
        ("many-merged-cells", XLSX, changed(&table, sheet, "<pageSetup", &format!("<mergeCells>{}</mergeCells><pageSetup", "<mergeCell ref=\"A1:XFD1048576\"/>".repeat(100_000)))),
    ]);
    traps
}

/// The same for a file from before 2007.
fn old_traps(secret: &Path) -> Vec<Trap> {
    let table = old_sheet::table().content;
    let globals = old_sheet::all_globals();
    let with = |records: Vec<u8>| old_table(&[], &[records]);
    let picture = |instance: u16, kind: u16, content: Vec<u8>| {
        let shape = Shape {
            settings: vec![(0x4104, 1)],
            ..shape(old_sheet::PICTURE, 75)
        };
        old_table(&[(instance, kind, content)], &[old_sheet::shapes(&[shape])])
    };
    // The width and the height stand in the first part of both kinds of pictures.
    let mut wide = Vec::from(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
    wide.extend([0, 1, 0, 0, 0, 1, 0, 0, 8, 2, 0, 0, 0, 0, 0, 0, 0]);
    let mut bitmap = [40_u32, 0x7fff_ffff, 0x7fff_ffff, 0x0018_0001]
        .map(u32::to_le_bytes)
        .concat();
    bitmap.extend([0; 24]);
    let box_ = Shape {
        text: "Boxword",
        ..shape(old_sheet::TEXT_BOX, 202)
    };
    // A document of Word has only one name for many files, and a table has a list.
    let address = secret.to_str().unwrap();
    let link = [
        old_sheet::link(0, 0, address),
        old_sheet::link(1, 0, "http://127.0.0.1:9/page"),
    ];
    let other_book = [
        old_sheet::numbers(&[1]),
        old_sheet::text(&format!("\u{1}{address}")),
        old_sheet::text("Sheet1"),
    ];
    let mut book = globals.clone();
    book.extend(record(0x01ae, &other_book.concat()));
    book.extend(record(0x0017, &old_sheet::numbers(&[1, 0, 0, 0])));
    let outside = [0x3a, 0, 0, 0, 0, 0, 0];
    let formula = old_sheet::formula(1, 1, 7.0_f64.to_le_bytes(), &outside);
    let book = old_sheet::workbook(&book, &[old_sheet_with(&[formula])]);
    // Three million empty cells.
    let many_cells = |kind: u16| {
        let rows = (0..12_000).flat_map(|row| {
            let cells = [vec![row, 0], vec![15; 256], vec![255]].concat();
            record(kind, &old_sheet::numbers(&cells))
        });
        with(rows.collect())
    };
    // Each cell of the whole sheet belongs to a formula with one result.
    let whole = [
        &old_sheet::numbers(&[0, u16::MAX])[..],
        &[0, 255],
        &[0; 8],
        &[1, 0, 0x1d, 1],
    ];
    let merged = old_sheet::numbers(&[1, 0, u16::MAX, 0, 255]);
    let break_ = |row: u16| old_sheet::numbers(&[row, 0, 255]);
    let breaks: Vec<_> = (1..1_300).map(break_).collect();
    let breaks = [old_sheet::numbers(&[1_299]), breaks.concat()].concat();
    vec![
        ("old-half", XLS, table[..table.len() / 2].to_vec()),
        ("old-start", XLS, table[..600].to_vec()),
        ("old-link", XLS, with(link.concat())),
        ("old-other-book", XLS, old_sheet::file(&book)),
        ("old-wide-picture", XLS, picture(0x6e0, 0xf01e, wide)),
        ("old-wide-bitmap", XLS, picture(0x7a8, 0xf01f, bitmap)),
        (
            "old-many-boxes",
            XLS,
            with(old_sheet::shapes(&vec![box_; 20_000])),
        ),
        ("old-many-cells", XLS, many_cells(0x00be)),
        (
            "old-whole-formula",
            XLS,
            with(record(0x0221, &whole.concat())),
        ),
        (
            "old-many-merged-cells",
            XLS,
            with(record(0x00e5, &merged).repeat(50_000)),
        ),
        ("old-many-breaks", XLS, with(record(0x001b, &breaks))),
        (
            "old-far-cell",
            XLS,
            with(old_sheet::number(u16::MAX, 255, 15, 1.0)),
        ),
        (
            "old-long-header",
            XLS,
            with(old_sheet::page(9, &"&P".repeat(30_000), "")),
        ),
        (
            "old-wide-columns",
            XLS,
            with(record(
                0x007d,
                &old_sheet::numbers(&[0, 255, u16::MAX, 15, 0, 0]),
            )),
        ),
    ]
}

/// A file that was converted.
pub struct Good {
    pub name: String,
    pub pdf: PathBuf,
    pub text: String,
    pub missing: Vec<Missing>,
}

/// Converts the files with small limits, and says what came out.
pub fn check(folder: &Path, files: Vec<(String, &'static str, Vec<u8>)>) -> Vec<Good> {
    let place = folder.join("temporary");
    std::fs::create_dir(&place).unwrap();
    let processing = processing(|_, limits| {
        limits.folder.clone_from(&place);
        limits.time = Duration::from_secs(20);
        limits.at_once = 2;
    });
    let (mut wrong, mut good) = (Vec::new(), Vec::new());
    for (name, media_type, content) in files {
        let file = folder.join(&name);
        std::fs::write(&file, content).unwrap();
        let start = std::time::Instant::now();
        let result = processing.office(&file, media_type, &Stop::default());
        let state = result.as_ref().map_or_else(Error::to_string, |office| {
            format!(
                "{} bytes of text, missing {:?}",
                office.text.len(),
                office.missing
            )
        });
        println!("{name} ({:.1} s): {state}", start.elapsed().as_secs_f32());
        match result {
            Ok(office) => {
                let pdf = folder.join(format!("{name}.pdf"));
                std::fs::copy(&office.pdf, &pdf).unwrap();
                good.push(Good {
                    name,
                    pdf,
                    text: office.text,
                    missing: office.missing,
                });
            }
            Err(error) if is_expected(&error) => {}
            Err(error) => wrong.push(format!("{name}: {error}")),
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(std::fs::read_dir(place).unwrap().count(), 0);
    good
}

#[test]
fn a_hostile_office_file_ends_only_its_own_call() {
    let folder = folder("hostile-office");
    let secret = folder.join("secret.txt");
    std::fs::write(&secret, "Secretword").unwrap();
    let files = traps(&secret).into_iter().chain(old_traps(&secret));
    let files = files.chain(rich_text_traps(&secret));
    let files = files.map(|(name, kind, file)| (name.into(), kind, file));
    let good = check(&folder, files.collect());
    for Good {
        name, pdf, text, ..
    } in &good
    {
        assert!(!text.contains("Secretword"), "{name}");
        assert!(!see(pdf).text.contains("Secretword"), "{name}");
    }
    // What is left out has a line, so that nobody takes the PDF for complete.
    for name in [
        "picture-of-the-system",
        "picture-of-the-network",
        "name-outside",
        "wide-picture",
        "large-slide",
        "nested-groups",
        "far-cell",
        "old-wide-picture",
        "old-wide-bitmap",
        "rich-half",
        "rich-start",
        "rich-open-groups",
        "rich-wide-picture",
        "rich-object",
    ] {
        let file = good.iter().find(|file| file.name == name).expect(name);
        assert!(!file.missing.is_empty(), "{name}");
    }
    let is_there =
        |entry: std::io::Result<std::fs::DirEntry>| entry.unwrap().file_name() == "climb.png";
    for outside in folder.ancestors().take(6) {
        assert!(
            !std::fs::read_dir(outside).unwrap().any(is_there),
            "{outside:?}"
        );
    }
}

/// A document can name an address, a file or a program. `strace` writes down
/// what the converter asks from the system.
#[cfg(target_os = "linux")]
#[test]
fn the_converter_asks_no_server_and_opens_no_other_file() {
    const NETWORK: [&str; 8] = [
        "socket",
        "socketpair",
        "connect",
        "bind",
        "listen",
        "sendto",
        "sendmsg",
        "recvfrom",
    ];
    let folder = folder("office-calls");
    let secret = folder.join("secret.txt");
    std::fs::write(&secret, "Secretword").unwrap();
    let mut files = lures(&secret);
    files.extend(crate::pages::lures(&secret));
    files.extend(crate::tables::lures(&secret));
    files.extend(crate::mail::lures(&secret));
    files.push(("letter", DOCX, pack(&office::docx().parts)));
    files.push(("talk", PPTX, pack(&office::pptx().parts)));
    files.push(("rich-text", RTF, rich_text::letter().content.into()));
    files.extend(rich_text_traps(&secret).into_iter().rev().take(6));
    // `strace` shows the place of a program, and not its short name.
    let qpdf = String::from_utf8(run("which", &["qpdf"])).unwrap();
    let programs = [env!("CARGO_BIN_EXE_depaper-processing"), qpdf.trim()];
    let scratch = std::env::temp_dir().join("depaper-work-");
    let scratch = scratch.to_string_lossy();
    let calls = folder.join("calls");
    for (name, media_type, content) in files {
        let file = folder.join(name);
        std::fs::write(&file, content).unwrap();
        // A child process has no right to watch another one, so `strace` watches from
        // outside.
        let ended = Command::new("strace")
            .args(["-f", "-q", "-e", "trace=%network,%file,%process", "-o"])
            .arg(&calls)
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", "office::one_file_for_strace", "--ignored"])
            .envs([
                ("TRACED_FILE", &*file),
                ("TRACED_QPDF", qpdf.trim().as_ref()),
            ])
            .env("TRACED_TYPE", media_type)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ended.stdout);
        assert!(ended.status.success(), "{name}:\n{said}");
        let calls = std::fs::read_to_string(&calls).unwrap();
        let calls = of_child_processes(&calls);
        // The program for the document, with its limits before.
        assert!(calls.contains("\"document\""), "{name}:\n{calls}");
        assert!(!calls.contains("secret.txt"), "{name}:\n{calls}");
        for line in calls.lines() {
            let call = line
                .split_once(' ')
                .map_or("", |(_, call)| call.trim_start());
            let (kind, rest) = call.split_once('(').unwrap_or_default();
            // The first text of a call is its path.
            let path = rest.split('"').nth(1).unwrap_or_default();
            assert!(!NETWORK.contains(&kind), "{name}: {line}");
            if kind == "execve" {
                assert!(programs.contains(&path), "{name}: {line}");
            }
            let writes = ["O_WRONLY", "O_RDWR", "O_CREAT"];
            if path.starts_with('/') && writes.iter().any(|flag| rest.contains(flag)) {
                let own = [&*scratch, "/dev/null", "/proc/self/"];
                let is_own = own.iter().any(|own| path.starts_with(own));
                assert!(is_own, "{name}: {line}");
            }
        }
    }
}

/// A part of the test above.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "another test starts it"]
fn one_file_for_strace() {
    let Some(file) = std::env::var_os("TRACED_FILE").map(PathBuf::from) else {
        return;
    };
    let [media_type, qpdf] =
        ["TRACED_TYPE", "TRACED_QPDF"].map(|name| std::env::var(name).unwrap());
    let processing = processing(|all, _| all.qpdf = qpdf.into());
    let result = if media_type == crate::mail::MAIL {
        crate::mail::draw_with(&processing, &file).map(drop)
    } else {
        let office = processing.office(&file, &media_type, &Stop::default());
        office.map(drop)
    };
    if let Err(error) = &result {
        assert!(is_expected(error), "{error}");
    }
}

/// The lines of the processes that Depaper has started as its child processes, with all
/// their threads and programs. Each line starts with the number of its process.
#[cfg(target_os = "linux")]
fn of_child_processes(calls: &str) -> String {
    let mut watched = BTreeSet::new();
    loop {
        let before = watched.len();
        for line in calls.lines() {
            let (process, call) = line.split_once(' ').unwrap_or_default();
            if call.contains("execve(") && call.contains("\"child-process\"") {
                watched.insert(process);
            }
            // The new process is the result of the call.
            let is_start = ["clone", "fork"].iter().any(|kind| call.contains(kind));
            if is_start && watched.contains(process) {
                let (_, new) = call.rsplit_once("= ").unwrap_or_default();
                if new.parse::<u32>().is_ok() {
                    watched.insert(new);
                }
            }
        }
        if watched.len() == before {
            break;
        }
    }
    let lines = calls.lines().filter(|line| {
        let process = line.split_whitespace().next();
        process.is_some_and(|process| watched.contains(process))
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// A letter can have a table of its own program inside of it, with a picture in
/// a format that only LibreOffice reads.
#[test]
fn a_document_inside_of_a_letter_is_not_lost_in_silence() {
    let names = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
                 xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
                 xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
                 xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
                 xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" \
                 xmlns:xlink=\"http://www.w3.org/1999/xlink\" office:version=\"1.2\"";
    let document = |body: &str| {
        format!(
            "<office:document-content {names}><office:body>{body}</office:body>\
             </office:document-content>"
        )
    };
    let letter = document(
        "<office:text><text:p>Letterword</text:p><text:p><draw:frame svg:width=\"5cm\" \
         svg:height=\"2cm\"><draw:object xlink:href=\"./Object 1\"/>\
         <draw:image xlink:href=\"./ObjectReplacements/Object 1\"/></draw:frame></text:p>\
         </office:text>",
    );
    let table = document(
        "<office:spreadsheet><table:table><table:table-row><table:table-cell>\
         <text:p>Insideword</text:p></table:table-cell></table:table-row></table:table>\
         </office:spreadsheet>",
    );
    let parts: Parts = vec![
        ("mimetype".into(), ODT.into()),
        ("content.xml".into(), letter.into()),
        ("Object 1/content.xml".into(), table.into()),
        (
            "ObjectReplacements/Object 1".into(),
            b"VCLMTF\x01\0".to_vec(),
        ),
    ];
    let file = folder("object-in-letter").join("letter.odt");
    std::fs::write(&file, pack(&parts)).unwrap();
    let office = PROCESSING.office(&file, ODT, &Stop::default()).unwrap();
    assert!(office.text.contains("Letterword"), "{}", office.text);
    let one = |name: &str| Names {
        count: 1,
        names: vec![name.into()],
    };
    let expected = [
        Missing::Pictures(one("Object 1")),
        Missing::Words(one("Insideword")),
    ];
    assert_eq!(office.missing, expected);
}

/// Lines and pages end at the same places only with the same widths.
#[test]
fn the_usual_fonts_of_office_have_free_ones_in_their_place() {
    let folder = folder("office-fonts");
    let bold = "<w:rPr><w:b/></w:rPr>";
    let cambria = "<w:rPr><w:rFonts w:ascii=\"Cambria\" w:hAnsi=\"Cambria\"/><w:b/></w:rPr>";
    let letter = changed(&office::docx(), LETTER, bold, cambria);
    let minor = "<a:minorFont><a:latin typeface=\"Arial\"/>";
    let calibri = minor.replace("Arial", "Calibri");
    let talk = changed(&office::pptx(), "ppt/theme/theme1.xml", minor, &calibri);
    // Its only font is Calibri.
    let table = pack(&office::xlsx().parts);
    for (name, media_type, content, font) in [
        ("letter.docx", DOCX, letter, "Caladea-Bold"),
        ("table.xlsx", XLSX, table, "Carlito"),
        ("talk.pptx", PPTX, talk, "Carlito"),
    ] {
        let file = folder.join(name);
        std::fs::write(&file, content).unwrap();
        let office = PROCESSING.office(&file, media_type, &Stop::default());
        let fonts = fonts(&office.unwrap().pdf);
        assert!(fonts.contains(font), "{name}: {fonts}");
    }
}

/// They stand in a stream of numbered values, and not in a part with XML.
#[test]
fn a_file_from_before_2007_has_its_properties_too() {
    let words =
        |words: &[u32]| -> Vec<u8> { words.iter().flat_map(|it| it.to_le_bytes()).collect() };
    let mut stream = vec![0xfe, 0xff];
    stream.resize(44, 0);
    // The place of the set, its size, one value: the title, and its place in
    // the set.
    stream.extend(words(&[48, 0, 1, 2, 16]));
    // A text with its length.
    stream.extend(words(&[30, 4]));
    stream.extend(b"Oar\0");
    let folder = folder("office-properties");
    let files = [("letter.doc", DOC), ("table.xls", XLS), ("talk.ppt", PPT)];
    let files = files.map(|(name, media_type)| {
        let file = folder.join(name);
        std::fs::write(&file, compound_file("\u{5}SummaryInformation", &stream)).unwrap();
        (file, media_type.to_owned())
    });
    for read in PROCESSING
        .properties(&files, &TimeZone::UTC, &Stop::default())
        .unwrap()
    {
        let read = read.unwrap();
        let read: Vec<_> = read.iter().map(|it| (&*it.key, &*it.value)).collect();
        assert_eq!(read, [("dc:title", "Oar")]);
    }
}

fn names(missing: &[Missing], kind: impl Fn(&Missing) -> Option<&Names>) -> &Names {
    let found = missing.iter().find_map(kind);
    found.unwrap_or_else(|| panic!("{missing:?}"))
}

/// The number is for all of them, and the list is short.
#[test]
fn a_long_list_of_missing_parts_says_how_many_there_are() {
    let folder = folder("many-missing");
    let letter = office::docx();
    let body = "word/document.xml";
    let (_, content) = letter.parts.iter().find(|(name, _)| name == body).unwrap();
    let text = std::str::from_utf8(content).unwrap();
    let start = text[..text.find("<w:drawing>").unwrap()]
        .rfind("<w:p>")
        .unwrap();
    let end = start + text[start..].find("</w:p>").unwrap() + "</w:p>".len();
    let picture = &text[start..end];
    // Egyptian hieroglyphs. The fonts of Depaper do not have them.
    let letters: String = (0x13000..0x13000 + 300)
        .filter_map(char::from_u32)
        .collect();
    let mut parts = format!("<w:p><w:r><w:t>{letters}</w:t></w:r></w:p>");
    for number in 0..300 {
        parts += &picture.replace("rId5", &format!("rId{}", 1000 + number));
    }
    let content = changed(&letter, body, "<w:body>", &format!("<w:body>{parts}"));
    let file = folder.join("many.docx");
    std::fs::write(&file, content).unwrap();
    let office = PROCESSING.office(&file, DOCX, &Stop::default()).unwrap();
    let letters = names(&office.missing, |missing| match missing {
        Missing::Letters(names) => Some(names),
        _ => None,
    });
    assert_eq!((letters.count, letters.names.len()), (300, 50));
    assert_eq!(letters.names[0], "\u{13000}");
    let pictures = names(&office.missing, |missing| match missing {
        Missing::Pictures(names) => Some(names),
        _ => None,
    });
    assert_eq!((pictures.count, pictures.names.len()), (300, 50));
}

#[test]
fn a_merged_cell_continues_on_the_next_page() {
    let entries: String = (0..90)
        .map(|number| format!("<w:p><w:r><w:t>Entry{number}</w:t></w:r></w:p>"))
        .collect();
    let row = |first: &str, merge: &str| {
        format!(
            "<w:tr><w:tc><w:tcPr><w:vMerge{merge}/></w:tcPr>{first}</w:tc>\
             <w:tc><w:p><w:r><w:t>Beside</w:t></w:r></w:p></w:tc></w:tr>"
        )
    };
    let table = format!(
        "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/>\
         </w:tblGrid>{}{}</w:tbl><w:p/>",
        row(&entries, " w:val=\"restart\""),
        row("<w:p/>", "")
    );
    let folder = folder("below-the-paper");
    let office = letter_with(&folder, "merged.docx", &table);
    assert!(office.text.contains("Entry89"));
    assert!(
        !office
            .missing
            .iter()
            .any(|part| matches!(part, Missing::Words(_) | Missing::WordsOnlyInText(_))),
        "{:?}",
        office.missing
    );
    let seen = see(&office.pdf);
    let seen: Vec<_> = seen
        .pages
        .iter()
        .flat_map(|page| texts(&page.words))
        .collect();
    for number in 0..90 {
        assert!(
            seen.contains(&format!("Entry{number}").as_str()),
            "Entry{number}"
        );
    }
}

/// The body of a letter with one more part at its end.
fn letter_with(folder: &Path, name: &str, part: &str) -> OfficeFile {
    let end = "<w:sectPr>";
    let content = changed(
        &office::docx(),
        "word/document.xml",
        end,
        &(part.to_owned() + end),
    );
    let file = folder.join(name);
    std::fs::write(&file, content).unwrap();
    PROCESSING.office(&file, DOCX, &Stop::default()).unwrap()
}

#[test]
fn words_that_the_libraries_lose_have_a_name() {
    let folder = folder("lost-words");
    let paragraph = |text: &str| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");

    let mut boxes = paragraph("Deepestword");
    for number in (1..=5).rev() {
        boxes = format!(
            "<w:p><w:r><w:t>Level{number}</w:t></w:r><w:r><w:pict xmlns:v=\"urn:schemas-microsoft-com:vml\">\
             <v:shape style=\"width:300pt;height:200pt\"><v:textbox><w:txbxContent>{boxes}\
             </w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>"
        );
    }
    let office = letter_with(&folder, "boxes.docx", &boxes);
    assert!(office.text.contains("Level4"));
    assert!(!office.text.contains("Deepestword"));
    assert!(office.missing.contains(&Missing::DeepTextBoxes));
    let words = names(&office.missing, |missing| match missing {
        Missing::Words(names) => Some(names),
        _ => None,
    });
    assert_eq!(words.names, ["Deepestword"]);

    let mut tables = paragraph("Deepestword");
    for number in (1..=10).rev() {
        tables = format!(
            "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"8000\"/></w:tblGrid><w:tr><w:tc>\
             <w:p><w:r><w:t>Table{number}</w:t></w:r></w:p>{tables}<w:p/></w:tc></w:tr></w:tbl>"
        );
    }
    let office = letter_with(&folder, "tables.docx", &tables);
    assert!(office.text.contains("Deepestword"));
    assert!(office.missing.contains(&Missing::DeepTables));
    let words = names(&office.missing, |missing| match missing {
        Missing::WordsOnlyInText(names) => Some(names),
        _ => None,
    });
    assert!(words.names.contains(&"Deepestword".into()), "{words:?}");
}

#[test]
fn deleted_text_is_not_in_the_document_and_has_a_line() {
    let deleted = "<w:p><w:r><w:t>Keptword</w:t></w:r><w:del w:id=\"77\" w:author=\"Ada\" \
                   w:date=\"2013-12-23T10:00:00Z\"><w:r><w:delText>Deletedword</w:delText>\
                   </w:r></w:del></w:p>";
    let office = letter_with(&folder("deleted-text"), "letter.docx", deleted);
    assert!(office.text.contains("Keptword"));
    assert!(!office.text.contains("Deletedword"));
    assert!(!see(&office.pdf).text.contains("Deletedword"));
    let lines = [Missing::DeletedText, Missing::CommentsOnlyInText];
    assert_eq!(office.missing, lines);
}

/// Changes a few places in the parts of the files, before they are packed.
/// `DEPAPER_FUZZ_FILES` sets the number of files, and `DEPAPER_FUZZ_START`
/// starts with other ones.
#[test]
fn changed_office_files_end_only_their_own_call() {
    let number = |name, default| {
        let value = std::env::var(name).ok();
        value.map_or(default, |value| value.parse().expect(name))
    };
    let count: usize = number("DEPAPER_FUZZ_FILES", 60);
    let start: usize = number("DEPAPER_FUZZ_START", 1);
    let documents = [
        ("docx", DOCX, office::docx().parts),
        ("xlsx", XLSX, office::xlsx().parts),
        ("pptx", PPTX, office::pptx().parts),
        ("pptx", PPTX, crate::slides::full_talk()),
        (
            "rtf",
            RTF,
            vec![(String::new(), rich_text::letter().content.into())],
        ),
        ("ods", ODS, open::ods().parts),
        ("odp", ODP, open::odp().parts),
        ("odg", ODG, open::odg().parts),
    ];
    let values = [
        "0",
        "-1",
        "99999999999",
        "\"",
        "<",
        "/>",
        "&",
        "\0",
        "\u{ffff}",
        "NaN",
        "1e99",
    ];
    let files = (start..start + count).map(|round| {
        let mut random = Random((round as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let (end, media_type, parts) = &documents[round % documents.len()];
        let mut parts: Parts = parts.clone();
        for _ in 0..=random.below(4) {
            let chosen = random.below(parts.len());
            let content = &mut parts[chosen].1;
            let at = random.below(content.len());
            match random.below(4) {
                0 => content[at] = random.below(256) as u8,
                1 => {
                    // Numbers in the attributes decide about sizes and places.
                    let digits = content.iter().skip(at).position(u8::is_ascii_digit);
                    let at = at + digits.unwrap_or(0);
                    let value = values[random.below(values.len())].bytes();
                    content.splice(at..=at, value);
                }
                2 => {
                    let end = (at + random.below(200)).min(content.len() - 1);
                    content.drain(at..end);
                }
                _ => {
                    let end = (at + random.below(2000)).min(content.len());
                    let part = content[at..end].to_vec();
                    let to = random.below(content.len());
                    content.splice(to..to, part);
                }
            }
        }
        let content = match *media_type {
            RTF => parts.remove(0).1,
            _ => pack(&parts),
        };
        (format!("{round}.{end}"), *media_type, content)
    });
    check(&folder("changed-office"), files.collect());
}

#[test]
fn an_office_file_needs_no_more_than_its_limit_of_memory() {
    let folder = folder("office-memory");
    let file = folder.join("talk.pptx");
    std::fs::write(&file, pack(&office::pptx().parts)).unwrap();
    // The pages of a talk become pictures, and those need more.
    let processing = processing(|_, limits| limits.memory = 24 << 20);
    let error = processing
        .office(&file, PPTX, &Stop::default())
        .unwrap_err();
    // Without the message of the allocator, the crash itself is the sign.
    let is_right = matches!(
        &error,
        Error::File(
            FileError::OfficeTooLarge { megabytes: 24 } | FileError::OfficeNotReadable { .. }
        )
    );
    assert!(is_right || cfg!(not(target_os = "linux")), "{error}");
}

/// A talk with many photos can be larger than the memory for its conversion. The readers of
/// these files take one part after the other.
#[test]
fn a_file_of_opendocument_is_not_in_the_memory_as_a_whole() {
    let folder = folder("office-large-file");
    const SIZE: usize = 128 << 20;
    // Nobody needs this part, and it does not get smaller in a ZIP file.
    let mut random = Random(5);
    let bytes = (0..SIZE / 8).flat_map(|_| {
        random.below(1);
        random.0.to_le_bytes()
    });
    let photo: Vec<u8> = bytes.collect();
    let processing = processing(|_, limits| limits.memory = 96 << 20);
    for (name, media_type, document) in [
        ("talk.odp", ODP, open::odp()),
        ("drawing.odg", ODG, open::odg()),
        ("table.ods", ODS, open::ods()),
    ] {
        let mut parts = document.parts;
        parts.push(("Pictures/unused.jpg".into(), photo.clone()));
        let file = folder.join(name);
        std::fs::write(&file, pack(&parts)).unwrap();
        assert!(std::fs::metadata(&file).unwrap().len() > SIZE as u64);
        let stop = Stop::default();
        let found = processing.identify(&file, name, true, &stop).unwrap();
        assert_eq!(found.media_type, media_type);
        let office = processing.office(&file, media_type, &stop);
        let office = office.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(lost(&document.shown, &office.text), [""; 0], "{name}");
        let files = [(file, media_type.to_owned())];
        let properties = processing.properties(&files, &TimeZone::UTC, &stop);
        assert!(!properties.unwrap().remove(0).unwrap().is_empty(), "{name}");
    }
}

/// The system does this when the computer has no memory left. Nobody knows then
/// whether the file or the computer is the reason.
#[test]
fn a_conversion_that_somebody_kills_names_both_reasons() {
    let folder = folder("office-killed");
    let own = stand_in(&folder, "own", Path::new("/bin/sh"), "kill -9 $$");
    let processing = processing(|all, _| all.own = own);
    let file = folder.join("letter.docx");
    std::fs::write(&file, pack(&office::docx().parts)).unwrap();
    let error = processing
        .office(&file, DOCX, &Stop::default())
        .unwrap_err();
    assert_eq!(error, Error::File(FileError::OfficeKilled));
}

#[test]
fn other_types_are_refused() {
    let folder = folder("office-types");
    let file = folder.join("book.epub");
    std::fs::write(&file, "a book").unwrap();
    let kind = "application/epub+zip";
    let error = PROCESSING
        .office(&file, kind, &Stop::default())
        .unwrap_err();
    assert!(
        matches!(error, Error::File(FileError::Unsupported { .. })),
        "{error}"
    );
}

/// `file` looks only at the first parts of a package, and Depaper at the list of
/// all parts.
#[test]
fn an_office_file_with_another_order_of_parts_is_recognized() {
    let folder = folder("order-of-parts");
    let odt = |media_type: &str| -> Parts {
        vec![
            ("META-INF/manifest.xml".into(), b"<manifest/>".to_vec()),
            ("mimetype".into(), media_type.into()),
        ]
    };
    let text = "application/vnd.oasis.opendocument.text";
    let show = "application/vnd.openxmlformats-officedocument.presentationml.slideshow";
    let ppsx = changed(
        &office::pptx(),
        "[Content_Types].xml",
        "presentation.main+xml",
        "slideshow.main+xml",
    );
    let files = [
        ("letter.docx", office::docx().parts, DOCX),
        ("table.xlsx", office::xlsx().parts, XLSX),
        ("talk.pptx", office::pptx().parts, PPTX),
        ("letter.odt", odt(text), text),
    ];
    let identify = |file: &Path, office| {
        // The name says nothing, also not a wrong thing.
        PROCESSING.identify(file, "upload", office, &Stop::default())
    };
    for (name, parts, media_type) in files {
        let file = folder.join(name);
        std::fs::write(&file, pack_with_types_last(&parts)).unwrap();
        let answer = type_of_file(&file);
        assert!(!answer.contains("officedocument"), "{name}: {answer}");
        assert_eq!(identify(&file, true).unwrap().media_type, media_type);
        assert!(identify(&file, false).is_err(), "{name}");
    }
    let file = folder.join("show.ppsx");
    std::fs::write(&file, ppsx).unwrap();
    let found = identify(&file, true).unwrap().media_type;
    assert!([show, PPTX].contains(&found.as_str()), "{found}");
}

#[test]
fn an_old_office_file_is_recognized_by_its_streams() {
    let folder = folder("streams");
    let identify = |name: &str, content: &[u8]| {
        let file = folder.join(name);
        std::fs::write(&file, content).unwrap();
        PROCESSING.identify(&file, name, true, &Stop::default())
    };
    for (stream, media_type) in [
        ("WordDocument", "application/msword"),
        ("BOOK", "application/vnd.ms-excel"),
        ("PowerPoint Document", "application/vnd.ms-powerpoint"),
        ("PP40", "application/vnd.ms-powerpoint"),
    ] {
        let identified = identify(stream, &compound_file(stream, b"\x01"));
        assert_eq!(identified.unwrap().media_type, media_type, "{stream}");
    }
    // A person can do something about it, and the type is not the reason.
    let error = identify("secret.docx", &compound_file("EncryptedPackage", b"")).unwrap_err();
    assert_eq!(error, FileError::OfficeNeedsPassword.into());
}

#[test]
fn another_container_is_no_office_file() {
    let folder = folder("containers");
    let zip = |parts: Parts| pack(&parts);
    let word = format!("<Default ContentType=\"{DOCX}.main+xml\"/>");
    let mut damaged = pack(&office::docx().parts);
    damaged.truncate(damaged.len() / 2);
    for (name, content) in [
        (
            "files.zip",
            zip(vec![("letter.txt".into(), b"Hello".to_vec())]),
        ),
        // The list is not at its place.
        (
            "inside.zip",
            zip(vec![("old/[Content_Types].xml".into(), word.into())]),
        ),
        (
            "book.zip",
            zip(vec![("mimetype".into(), b"application/epub+zip".to_vec())]),
        ),
        ("mail.msg", compound_file("__properties_version1.0", b"")),
        ("start.doc", b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec()),
        ("damaged.zip", damaged[40..].to_vec()),
    ] {
        let file = folder.join(name);
        std::fs::write(&file, content).unwrap();
        let error = PROCESSING
            .identify(&file, name, true, &Stop::default())
            .unwrap_err();
        let is_refused = matches!(error, Error::File(FileError::Unsupported { .. }));
        assert!(is_refused, "{name}: {error}");
    }
}

/// A person can do something about these files, so the reason is not "damaged".
#[test]
fn a_file_with_a_password_and_an_old_file_have_reasons_of_their_own() {
    let folder = folder("office-reasons");
    let start_of_97 = b"\x09\x08\x10\0\0\x06\x05\0\xbb\x0d\xcc\x07\0\0\0\0\x06\0\0\0";
    let start_of_95 = b"\x09\x08\x08\0\0\x05\x05\0\xbb\x0d\xcc\x07";
    // The record for a password, with the oldest way and with the later one.
    let oldest = [&start_of_97[..], b"\x2f\0\x06\0\0\0\x34\x12\x78\x56"].concat();
    let later = [
        &start_of_97[..],
        b"\x2f\0\x36\0\x01\0\x01\0\x01\0",
        &[7; 48],
    ]
    .concat();
    let reason = |name: &str, media_type, content: &[u8]| {
        let file = folder.join(name);
        std::fs::write(&file, content).unwrap();
        match PROCESSING.office(&file, media_type, &Stop::default()) {
            Err(Error::File(reason)) => reason,
            other => panic!("{name}: {:?}", other.map(|office| office.text)),
        }
    };
    for (name, media_type, content) in [
        ("oldest.xls", XLS, compound_file("Workbook", &oldest)),
        ("later.xls", XLS, compound_file("Workbook", &later)),
        ("new.xlsx", XLSX, compound_file("EncryptedPackage", b"")),
        ("new.docx", DOCX, compound_file("EncryptedPackage", b"")),
        ("new.pptx", PPTX, compound_file("EncryptedPackage", b"")),
    ] {
        let reason = reason(name, media_type, &content);
        assert!(
            matches!(reason, FileError::OfficeNeedsPassword),
            "{name}: {reason}"
        );
    }
    for (name, media_type, content) in [
        ("95.xls", XLS, compound_file("Book", start_of_95)),
        ("4.xls", XLS, b"\x09\x04\x06\0\0\0\x10\0\0\0".to_vec()),
        ("2.doc", DOC, b"\xdb\xa5\x2d\0\x31\x40\x09\x04".to_vec()),
        (
            "95.doc",
            DOC,
            compound_file("WordDocument", b"\x99\xa6\x68"),
        ),
        ("4.ppt", PPT, compound_file("PP40", b"")),
        ("95.ppt", PPT, compound_file("Text_Content", b"")),
    ] {
        let reason = reason(name, media_type, &content);
        let is_old = matches!(reason, FileError::OfficeTooOld);
        assert!(is_old, "{name}: {reason}");
    }
    // Nothing here is for the users of another program, and nothing has a word of
    // the file.
    let letter = |old: &str, new: &str| changed(&office::docx(), "word/document.xml", old, new);
    for (name, media_type, content) in [
        ("entity.docx", DOCX, letter("Headingword", "&Mustermann;")),
        ("end.docx", DOCX, letter("Headingword", "</Mustermann>")),
        ("root.docx", DOCX, letter("<w:document", "<Mustermann")),
        ("other.xls", XLS, compound_file("WordDocument", b"")),
        ("damaged.xls", XLS, compound_file("Workbook", b"\x01")),
        ("damaged.doc", DOC, compound_file("WordDocument", b"\x01")),
        (
            "damaged.ppt",
            PPT,
            compound_file("PowerPoint Document", b"\x01"),
        ),
    ] {
        let reason = reason(name, media_type, &content);
        let is_damaged = matches!(reason, FileError::OfficeNotReadable { .. });
        let text = reason.to_string();
        assert!(is_damaged && !text.contains("GridCraft"), "{name}: {text}");
        assert!(!text.contains("file.xls"), "{name}: {text}");
        assert!(!text.contains("Mustermann"), "{name}: {text}");
    }
}
