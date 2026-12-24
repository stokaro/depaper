//! Office files: what must not be lost on the way to text and PDF, and files
//! that somebody made to hurt the server.

use std::path::{Path, PathBuf};
use std::time::Duration;

use depaper_processing::{Error, FileError, InstallationError, OfficeFile, Output, Source, Stop};
use depaper_test_documents::office::{self, OfficeDocument, Parts, pack};

use crate::common::*;
use crate::hostile::{Random, is_expected};

const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const PPTX: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation";

fn convert(folder: &Path, name: &str, media_type: &str, document: &OfficeDocument) -> OfficeFile {
    let file = folder.join(name);
    std::fs::write(&file, pack(&document.parts)).unwrap();
    // The type comes from the content, as in an import.
    let identified = PROCESSING.identify(&file, name, true, &Stop::default());
    assert_eq!(identified.unwrap().media_type, media_type);
    let office = PROCESSING.office(&file, media_type, &Stop::default());
    office.unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// The words of the list that the text does not have.
fn lost<'a>(words: &[&'a str], text: &str) -> Vec<&'a str> {
    let is_lost = |word: &&&str| !text.contains(**word);
    words.iter().filter(is_lost).copied().collect()
}

/// Words that a PDF has and that nobody sees, because nothing is drawn at their
/// place. A PDF can have a text that is not on its pages.
fn unseen(file: &Path) -> Vec<String> {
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

/// The names of fonts that a file uses and does not contain.
fn missing_fonts(file: &Path) -> Vec<String> {
    let list = String::from_utf8(run("pdffonts", &[file.to_str().unwrap()])).unwrap();
    let fonts = list.lines().skip(2).filter(|line| {
        let columns: Vec<_> = line.split_whitespace().rev().collect();
        // From the right: two numbers of the object, unicode, subset, embedded.
        columns.get(4) != Some(&"yes")
    });
    fonts.map(str::to_owned).collect()
}

fn pictures(file: &Path) -> usize {
    let list = String::from_utf8(run("pdfimages", &["-list", file.to_str().unwrap()])).unwrap();
    list.lines().skip(2).count()
}

fn assert_metadata(office: &OfficeFile, title: &str) {
    let metadata = &office.metadata;
    let found = [&metadata.title, &metadata.author, &metadata.keywords];
    assert_eq!(found, [title, "Erika Beispiel", "invented"]);
}

/// The PDF goes the same way as every other one, and nothing gets lost there.
fn assert_archive_has(office: &OfficeFile, words: &[&str], pages: usize) {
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
    assert_eq!(office.missing, [""; 0]);
    assert_metadata(&office, "Synthetic letter");
    assert_eq!(office.metadata.created, "2013-12-23T10:15:00Z");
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
    assert_eq!(office.missing, [""; 0]);
    assert_metadata(&office, "Synthetic talk");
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
    assert_eq!(office.missing, [""; 0]);
    assert_metadata(&office, "Synthetic table");
    let seen = see(&office.pdf);
    assert_eq!(seen.pages.len(), 2);
    assert_eq!(lost(&table.shown, &seen.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
    assert_eq!(missing_fonts(&office.pdf), [""; 0]);
    assert_archive_has(&office, &table.shown, 2);
}

/// Replaces something in one part.
fn changed(document: &OfficeDocument, name: &str, old: &str, new: &str) -> Vec<u8> {
    let mut parts = document.parts.clone();
    let (_, content) = parts.iter_mut().find(|(part, _)| part == name).expect(name);
    let text = std::str::from_utf8(content).unwrap();
    assert!(text.contains(old), "{name} has no {old}");
    *content = text.replacen(old, new, 1).into_bytes();
    pack(&parts)
}

fn levels(open: &str, close: &str, depth: usize) -> String {
    open.repeat(depth) + &close.repeat(depth)
}

/// Office files with one trap each.
fn traps(secret: &Path) -> Vec<(&'static str, &'static str, Vec<u8>)> {
    let (letter, table, talk) = (office::docx(), office::xlsx(), office::pptx());
    let body = "word/document.xml";
    let sheet = "xl/worksheets/sheet1.xml";
    let slide = "ppt/slides/slide1.xml";
    let good = pack(&letter.parts);
    let entities = "<!DOCTYPE x [<!ENTITY a \"aaaaaaaaaa\">\
        <!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;\"><!ENTITY c \"&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;\">\
        <!ENTITY d \"&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;\"><!ENTITY e \"&d;&d;&d;&d;&d;&d;&d;&d;&d;&d;\">\
        <!ENTITY f \"&e;&e;&e;&e;&e;&e;&e;&e;&e;&e;\"><!ENTITY g \"&f;&f;&f;&f;&f;&f;&f;&f;&f;&f;\">\
        <!ENTITY h \"&g;&g;&g;&g;&g;&g;&g;&g;&g;&g;\"><!ENTITY i \"&h;&h;&h;&h;&h;&h;&h;&h;&h;&h;\">]>";
    let outside = format!(
        "<!DOCTYPE x [<!ENTITY i SYSTEM \"file://{}\">]>",
        secret.display()
    );
    let with_entity = |start: &str| {
        let mut document = letter.clone();
        let (_, content) = document
            .parts
            .iter_mut()
            .find(|(name, _)| name == body)
            .unwrap();
        let text = String::from_utf8(std::mem::take(content)).unwrap();
        let text = text.replacen("<w:document", &format!("{start}<w:document"), 1);
        *content = text.replacen("Headingword", "&i;", 1).into_bytes();
        pack(&document.parts)
    };
    let picture = |target: &str| {
        let link = "Target=\"media/image1.png\"";
        let new = format!("Target=\"{target}\" TargetMode=\"External\"");
        changed(&letter, "word/_rels/document.xml.rels", link, &new)
    };
    let field = |code: &str| {
        let old = " DATE \\@ &quot;yyyy-MM-dd&quot; ";
        changed(&letter, body, old, code)
    };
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
    let formula = |formula: &str| {
        changed(
            &table,
            sheet,
            "<f>1+1</f><v>4711</v>",
            &format!("<f>{formula}</f>"),
        )
    };
    vec![
        ("empty-zip", DOCX, pack(&vec![("empty".into(), Vec::new())])),
        ("no-end", DOCX, good[..good.len() / 2].to_vec()),
        ("only-the-start", DOCX, good[..100].to_vec()),
        ("another-type", XLSX, good.clone()),
        ("many-entities", DOCX, with_entity(entities)),
        ("entity-of-a-file", DOCX, with_entity(&outside)),
        ("picture-of-the-system", DOCX, picture(&format!("file://{}", secret.display()))),
        ("picture-of-the-network", DOCX, picture("http://127.0.0.1:9/picture.png")),
        ("field-with-a-file", DOCX, field(&format!(" INCLUDETEXT &quot;{}&quot; ", secret.display()))),
        ("field-with-a-program", DOCX, field(" DDEAUTO c:\\\\windows\\\\system32\\\\cmd.exe &quot;/k&quot; ")),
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
        ("nested-formula", XLSX, formula(&levels("(1+", ")", 50_000))),
        ("formula-of-itself", XLSX, formula("SUM(B1:B1048576)*B3")),
        ("large-formula", XLSX, formula("REPT(REPT(&quot;x&quot;,32767),32767)&amp;SEQUENCE(1048576,16384)")),
        ("formula-with-an-address", XLSX, formula("WEBSERVICE(&quot;http://127.0.0.1:9/&quot;)")),
        ("many-merged-cells", XLSX, changed(&table, sheet, "<pageSetup", &format!("<mergeCells>{}</mergeCells><pageSetup", "<mergeCell ref=\"A1:XFD1048576\"/>".repeat(100_000)))),
    ]
}

/// A file that was converted.
struct Good {
    name: String,
    pdf: PathBuf,
    text: String,
    missing: Vec<String>,
}

/// Converts the files with small limits, and says what came out.
fn check(folder: &Path, files: Vec<(String, &'static str, Vec<u8>)>) -> Vec<Good> {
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
    let files = traps(&secret);
    let files = files
        .into_iter()
        .map(|(name, kind, file)| (name.into(), kind, file));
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

/// WordCraft lists 256 pictures and 256 letters, and gives the numbers of all.
#[test]
fn a_long_list_of_missing_parts_says_how_many_more_there_are() {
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
    let is_there = |line: &str| office.missing.iter().any(|other| other == line);
    let end = &office.missing[office.missing.len() - 1..];
    assert!(
        is_there("no font has 44 more letters of the file"),
        "{end:?}"
    );
    assert!(is_there("44 more pictures are left out"), "{end:?}");
    assert_eq!(office.missing.len(), 2 * (256 + 1));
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
        (format!("{round}.{end}"), *media_type, pack(&parts))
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
    let is_right = matches!(
        &error,
        Error::Installation(
            InstallationError::OutOfMemory { .. } | InstallationError::Stopped { .. }
        )
    );
    assert!(is_right || cfg!(not(target_os = "linux")), "{error}");
}

#[test]
fn other_types_are_refused() {
    let folder = folder("office-types");
    let file = folder.join("talk.odp");
    std::fs::write(&file, "a talk").unwrap();
    let kind = "application/vnd.oasis.opendocument.presentation";
    let error = PROCESSING
        .office(&file, kind, &Stop::default())
        .unwrap_err();
    assert!(
        matches!(error, Error::File(FileError::Unsupported { .. })),
        "{error}"
    );
}

/// A file of the kind that Office wrote before 2007, with one stream.
fn compound_file(stream: &str, start: &[u8]) -> Vec<u8> {
    const SECTOR: usize = 512;
    const NONE: u32 = 0xffff_ffff;
    const LAST: u32 = 0xffff_fffe;
    const TABLE: u32 = 0xffff_fffd;
    let numbers =
        |numbers: &[u32]| -> Vec<u8> { numbers.iter().flat_map(|it| it.to_le_bytes()).collect() };
    let mut header = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec();
    header.resize(24, 0);
    // The versions, the order of the bytes, and the sizes of the sectors.
    header.extend([0x3e, 0, 3, 0, 0xfe, 0xff, 9, 0, 6, 0]);
    header.resize(44, 0);
    header.extend(numbers(&[1, 1, 0, 4096, LAST, 0, LAST, 0, 0]));
    header.resize(SECTOR, 0xff);
    // The table is sector 0, the directory sector 1, and the stream has eight.
    let mut table = numbers(&[TABLE, LAST, 3, 4, 5, 6, 7, 8, 9, LAST]);
    table.resize(SECTOR, 0xff);
    let entry = |name: &str, kind: u8, child: u32, start: u32, length: u32| {
        let mut entry: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let size = if name.is_empty() { 0 } else { entry.len() + 2 };
        entry.resize(64, 0);
        entry.extend([size as u8, 0, kind, 1]);
        entry.extend(numbers(&[NONE, NONE, child]));
        entry.resize(116, 0);
        entry.extend(numbers(&[start, length, 0]));
        entry
    };
    let mut content = start.to_vec();
    content.resize(8 * SECTOR, 0);
    let directory = [
        entry("Root Entry", 5, 1, LAST, 0),
        entry(stream, 2, NONE, 2, 4096),
        entry("", 0, NONE, 0, 0),
        entry("", 0, NONE, 0, 0),
    ];
    [header, table, directory.concat(), content].concat()
}

/// A person can do something about these files, so the reason is not "damaged".
#[test]
fn a_file_with_a_password_and_an_old_file_have_reasons_of_their_own() {
    const DOC: &str = "application/msword";
    const XLS: &str = "application/vnd.ms-excel";
    const PPT: &str = "application/vnd.ms-powerpoint";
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
    // Nothing here is for the users of another program.
    for (name, media_type, content) in [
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
    }
}
