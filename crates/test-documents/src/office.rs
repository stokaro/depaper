//! Office files, as the parts that are in them. They have the constructs of a
//! usual letter, table and talk, and one word for each construct, so that a
//! test sees what is lost.

use std::path::Path;

use arcforge_sdk::{CreateOptions, Job, create};

/// The parts of a file: a name and a content for each.
pub type Parts = Vec<(String, Vec<u8>)>;

/// An office file, and the words that a reader finds in it.
#[derive(Clone, Debug)]
pub struct OfficeDocument {
    pub parts: Parts,
    /// The words that the pages show.
    pub shown: Vec<&'static str>,
    /// The words that only the text has: comments, notes and hidden parts.
    pub hidden: Vec<&'static str>,
}

/// Packs the parts. The bytes differ from run to run, because the file has the
/// time of its creation.
///
/// # Panics
///
/// The folder for temporary files cannot be used, or two parts have one name.
#[must_use]
pub fn pack(parts: &Parts) -> Vec<u8> {
    let directory = tempfile::tempdir().expect("a temporary folder");
    let folder = directory.path().join("content");
    for (name, content) in parts {
        let file = folder.join(name);
        std::fs::create_dir_all(file.parent().unwrap_or(Path::new(""))).expect("a folder");
        assert!(!file.exists(), "two parts have the name {name}");
        std::fs::write(file, content).expect("a part");
    }
    let inputs = std::fs::read_dir(&folder).expect("the parts");
    let inputs: Vec<_> = inputs.map(|entry| entry.expect("a part").path()).collect();
    let file = directory.path().join("file.zip");
    let options = CreateOptions::default().with_level(9);
    create(&inputs, &file, &options, &Job::new()).expect("a ZIP file");
    std::fs::read(file).expect("the ZIP file")
}

/// The same with the list of the types at the end. Some programs write a file in
/// this way. It is a good one, but `file` does not know it.
///
/// # Panics
///
/// As for [`pack`].
#[must_use]
pub fn pack_with_types_last(parts: &Parts) -> Vec<u8> {
    const LIST: &str = "[Content_Types].xml";
    // ArcForge sorts the parts by their names. This one has the same length, so
    // nothing moves when the right one takes its place.
    const LAST: &str = "~Content_Types].xml";
    let mut parts = parts.clone();
    for (name, _) in parts.iter_mut().filter(|(name, _)| name == LIST) {
        LAST.clone_into(name);
    }
    let mut file = pack(&parts);
    let find = |file: &[u8]| {
        let mut places = file.windows(LAST.len());
        places.position(|part| part == LAST.as_bytes())
    };
    while let Some(at) = find(&file) {
        file[at..at + LIST.len()].copy_from_slice(LIST.as_bytes());
    }
    file
}

/// A file of the kind that Office wrote before 2007, with one stream. A new file
/// with a password has this form too, with the stream `EncryptedPackage`.
#[must_use]
pub fn compound_file(stream: &str, start: &[u8]) -> Vec<u8> {
    compound_files(&[(stream, start)])
}

/// The same with several streams. A name that ends with `/` is an empty folder.
///
/// # Panics
///
/// The streams have more than 7 MB together.
#[must_use]
pub fn compound_files(streams: &[(&str, &[u8])]) -> Vec<u8> {
    const SECTOR: usize = 512;
    const NONE: u32 = 0xffff_ffff;
    const LAST: u32 = 0xffff_fffe;
    const TABLE: u32 = 0xffff_fffd;
    const NUMBERS: usize = SECTOR / 4;
    let numbers =
        |numbers: &[u32]| -> Vec<u8> { numbers.iter().flat_map(|it| it.to_le_bytes()).collect() };
    let mut streams = streams.to_vec();
    // The order of the entries is a part of the format.
    streams.sort_by_key(|(name, _)| (name.encode_utf16().count(), name.to_uppercase()));
    let entry = |name: &str, kind: u8, links: [u32; 3], start: u32, length: u32| {
        let mut entry: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let size = if name.is_empty() { 0 } else { entry.len() + 2 };
        entry.resize(64, 0);
        entry.extend([size as u8, 0, kind, 1]);
        entry.extend(numbers(&links));
        entry.resize(116, 0);
        entry.extend(numbers(&[start, length, 0]));
        entry
    };
    // A number for each sector says which one comes next. First the directory.
    let mut table = Vec::new();
    let add = |table: &mut Vec<u32>, count: usize| {
        let start = table.len() as u32;
        table.extend((1..count as u32).map(|index| start + index));
        table.push(LAST);
        start
    };
    add(&mut table, (streams.len() + 1).div_ceil(4));
    let mut directory = entry("Root Entry", 5, [NONE, NONE, 1], LAST, 0);
    let mut contents = Vec::new();
    for (index, (name, start)) in streams.iter().enumerate() {
        let next = if index + 1 < streams.len() {
            index as u32 + 2
        } else {
            NONE
        };
        if let Some(folder) = name.strip_suffix('/') {
            directory.extend(entry(folder, 1, [NONE, next, NONE], 0, 0));
            continue;
        }
        let mut content = start.to_vec();
        // Shorter streams have a form of their own.
        content.resize(content.len().max(8 * SECTOR), 0);
        let length = content.len();
        content.resize(length.next_multiple_of(SECTOR), 0);
        let start = add(&mut table, content.len() / SECTOR);
        directory.extend(entry(name, 2, [NONE, next, NONE], start, length as u32));
        contents.extend(content);
    }
    while !directory.len().is_multiple_of(SECTOR) {
        directory.extend(entry("", 0, [NONE; 3], 0, 0));
    }
    // The table itself comes last, and has a number for each of its sectors too.
    let start = table.len() as u32;
    let mut count = 1;
    while table.len() + count > count * NUMBERS {
        count += 1;
    }
    assert!(count <= 109, "the streams are too long");
    table.extend(vec![TABLE; count]);
    table.resize(count * NUMBERS, NONE);
    let mut header = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1".to_vec();
    header.resize(24, 0);
    // The versions, the order of the bytes, and the sizes of the sectors.
    header.extend([0x3e, 0, 3, 0, 0xfe, 0xff, 9, 0, 6, 0]);
    header.resize(44, 0);
    header.extend(numbers(&[count as u32, 0, 0, 4096, LAST, 0, LAST, 0]));
    header.extend((start..).take(count).flat_map(u32::to_le_bytes));
    header.resize(SECTOR, 0xff);
    [header, directory, contents, numbers(&table)].concat()
}

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MAIN: &str = "application/vnd.openxmlformats-officedocument";

/// Some of all the letters that a font can miss. No reader may lose them.
pub const LANGUAGES: [&str; 6] = [
    "\u{dc}berma\u{df}",
    "\u{17c}\u{f3}\u{142}\u{107}",
    "\u{3b2}\u{3b4}\u{3b5}\u{3bb}\u{3c5}\u{3b3}\u{3bc}\u{3af}\u{3b1}",
    "\u{431}\u{443}\u{43b}\u{43e}\u{43a}",
    "\u{5d1}\u{5d9}\u{5dd}",
    "\u{91d1}\u{984d}",
];

pub(crate) fn part(name: &str, content: &str) -> (String, Vec<u8>) {
    (name.into(), format!("{HEAD}\n{content}").into_bytes())
}

/// The list of links from one part to others: number, kind and target.
pub(crate) fn links(name: &str, links: &[(u32, &str, &str)]) -> (String, Vec<u8>) {
    let links: String = links
        .iter()
        .map(|(id, kind, target)| {
            let mode = match target.contains("://") {
                true => r#" TargetMode="External""#,
                false => "",
            };
            let start = match *kind {
                "core-properties" => {
                    "http://schemas.openxmlformats.org/package/2006/relationships/metadata"
                }
                _ => OFFICE,
            };
            format!(r#"<Relationship Id="rId{id}" Type="{start}/{kind}" Target="{target}"{mode}/>"#)
        })
        .collect();
    let space = "http://schemas.openxmlformats.org/package/2006/relationships";
    part(
        name,
        &format!(r#"<Relationships xmlns="{space}">{links}</Relationships>"#),
    )
}

/// The parts that each of these files has.
pub(crate) fn frame(main: &str, types: &[(&str, &str)], title: &str) -> Parts {
    let types: String = types
        .iter()
        .map(|(name, kind)| {
            format!(r#"<Override PartName="/{name}" ContentType="{MAIN}.{kind}+xml"/>"#)
        })
        .collect();
    let package = "http://schemas.openxmlformats.org/package/2006";
    vec![
        part(
            "[Content_Types].xml",
            &format!(
                r#"<Types xmlns="{package}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>{types}</Types>"#
            ),
        ),
        links(
            "_rels/.rels",
            &[
                (1, "officeDocument", main),
                (2, "core-properties", "docProps/core.xml"),
            ],
        ),
        part(
            "docProps/core.xml",
            &format!(
                r#"<cp:coreProperties xmlns:cp="{package}/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>{title}</dc:title><dc:creator>Erika Beispiel</dc:creator><cp:keywords>invented</cp:keywords><dcterms:created xsi:type="dcterms:W3CDTF">2013-12-23T10:15:00Z</dcterms:created><dcterms:modified xsi:type="dcterms:W3CDTF">2014-01-07T08:30:00Z</dcterms:modified></cp:coreProperties>"#
            ),
        ),
    ]
}

/// A red square of 8 x 8 pixels.
#[must_use]
pub fn picture() -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, 8, 8);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().expect("a small picture");
    let pixels = [200, 30, 30].repeat(64);
    writer.write_image_data(&pixels).expect("a small picture");
    writer.finish().expect("a small picture");
    file
}

/// Where a picture lies, for all three kinds of files.
fn drawing(id: u32) -> String {
    format!(r#"<a:blip r:embed="rId{id}"/><a:stretch><a:fillRect/></a:stretch>"#)
}

/// A letter.
#[must_use]
pub fn docx() -> OfficeDocument {
    let word = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let names = format!(
        r#"xmlns:w="{word}" xmlns:r="{OFFICE}" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing""#
    );
    let run = |text: &str| format!("<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r>");
    let line = |text: &str| format!("<w:p>{}</w:p>", run(text));
    let cell = |text: &str| {
        format!(
            "<w:tc><w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>",
            line(text)
        )
    };
    let row = |cells: [&str; 2]| format!("<w:tr>{}{}</w:tr>", cell(cells[0]), cell(cells[1]));
    let fill = drawing(5);
    let body = [
        "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t>Headingword</w:t></w:r></w:p>".into(),
        // The date of the last print is in the file, and it stays.
        format!("<w:p>{}<w:fldSimple w:instr=\" DATE \\@ &quot;yyyy-MM-dd&quot; \">{}</w:fldSimple></w:p>", run("Stored "), run("2013-12-23")),
        format!("<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Boldword</w:t></w:r>{}<w:r><w:footnoteReference w:id=\"2\"/></w:r><w:commentRangeStart w:id=\"1\"/>{}<w:commentRangeEnd w:id=\"1\"/><w:r><w:commentReference w:id=\"1\"/></w:r></w:p>", run(" middle "), run("discussed")),
        format!("<w:p><w:hyperlink r:id=\"rId6\">{}</w:hyperlink></w:p>", run("Linkword")),
        format!("<w:tbl><w:tblPr><w:tblW w:w=\"6000\" w:type=\"dxa\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"3000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid>{}{}</w:tbl>", row(["Cellone", "Celltwo"]), row(["Cellthree", "Cellfour"])),
        line(&LANGUAGES.join(" ")),
        format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"720000\" cy=\"720000\"/><wp:docPr id=\"1\" name=\"Picture\" descr=\"a square\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"1\" name=\"Picture\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill>{fill}</pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"720000\" cy=\"720000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"),
        format!("<w:p><w:r><w:br w:type=\"page\"/></w:r>{}</w:p>", run("Secondpage")),
    ]
    .concat();
    let end = "<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rId1\"/><w:footerReference w:type=\"default\" r:id=\"rId2\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"567\" w:footer=\"567\" w:gutter=\"0\"/></w:sectPr>";
    let types = [
        ("word/document.xml", "wordprocessingml.document.main"),
        ("word/header1.xml", "wordprocessingml.header"),
        ("word/footer1.xml", "wordprocessingml.footer"),
        ("word/footnotes.xml", "wordprocessingml.footnotes"),
        ("word/comments.xml", "wordprocessingml.comments"),
    ];
    let mut parts = frame("word/document.xml", &types, "Synthetic letter");
    parts.extend([
        links(
            "word/_rels/document.xml.rels",
            &[
                (1, "header", "header1.xml"),
                (2, "footer", "footer1.xml"),
                (3, "footnotes", "footnotes.xml"),
                (4, "comments", "comments.xml"),
                (5, "image", "media/image1.png"),
                (6, "hyperlink", "https://example.com/"),
            ],
        ),
        part("word/document.xml", &format!("<w:document {names}><w:body>{body}{end}</w:body></w:document>")),
        part("word/header1.xml", &format!("<w:hdr {names}>{}</w:hdr>", line("Headerword"))),
        part("word/footer1.xml", &format!("<w:ftr {names}>{}</w:ftr>", line("Footerword"))),
        part("word/footnotes.xml", &format!("<w:footnotes {names}><w:footnote w:type=\"separator\" w:id=\"0\"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:id=\"2\">{}</w:footnote></w:footnotes>", line("Footnoteword"))),
        part("word/comments.xml", &format!("<w:comments {names}><w:comment w:id=\"1\" w:author=\"Max Muster\" w:initials=\"MM\">{}</w:comment></w:comments>", line("Commentword"))),
        ("word/media/image1.png".into(), picture()),
    ]);
    let mut shown = vec![
        "Headingword",
        "2013-12-23",
        "Boldword",
        "discussed",
        "Linkword",
        "Cellone",
        "Celltwo",
        "Cellthree",
        "Cellfour",
        "Secondpage",
        "Headerword",
        "Footerword",
        "Footnoteword",
    ];
    shown.extend(LANGUAGES);
    OfficeDocument {
        parts,
        shown,
        hidden: vec!["Commentword", "Muster"],
    }
}

/// A table with two sheets that are shown and one that is not, and a comment.
#[must_use]
pub fn xlsx() -> OfficeDocument {
    let sheet = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let text = |place: &str, text: &str| {
        format!(r#"<c r="{place}" t="inlineStr"><is><t>{text}</t></is></c>"#)
    };
    let page = |rows: &str| {
        format!(
            r#"<worksheet xmlns="{sheet}" xmlns:r="{OFFICE}"><cols><col min="1" max="3" width="22" customWidth="1"/></cols><sheetData>{rows}</sheetData><pageSetup paperSize="9"/><headerFooter><oddHeader>&amp;CHeaderword</oddHeader><oddFooter>&amp;CFooterword</oddFooter></headerFooter></worksheet>"#
        )
    };
    let languages: String = LANGUAGES
        .iter()
        .zip(4..)
        .map(|(word, row)| format!(r#"<row r="{row}">{}</row>"#, text(&format!("A{row}"), word)))
        .collect();
    let first = page(&format!(
        "<row r=\"1\">{}{}</row>\
         <row r=\"2\">{}<c r=\"B2\" s=\"1\"><v>41631</v></c></row>\
         <row r=\"3\">{}<c r=\"B3\"><f>1+1</f><v>4711</v></c></row>{languages}",
        text("A1", "Headingword"),
        text("B1", "Amountword"),
        text("A2", "Dateword"),
        // The result in the file is the one that its author saw.
        text("A3", "Resultword"),
    ));
    let types = [
        ("xl/workbook.xml", "spreadsheetml.sheet.main"),
        ("xl/worksheets/sheet1.xml", "spreadsheetml.worksheet"),
        ("xl/worksheets/sheet2.xml", "spreadsheetml.worksheet"),
        ("xl/worksheets/sheet3.xml", "spreadsheetml.worksheet"),
        ("xl/styles.xml", "spreadsheetml.styles"),
        ("xl/comments1.xml", "spreadsheetml.comments"),
    ];
    let mut parts = frame("xl/workbook.xml", &types, "Synthetic table");
    parts.extend([
        links("xl/_rels/workbook.xml.rels", &[
            (1, "worksheet", "worksheets/sheet1.xml"),
            (2, "worksheet", "worksheets/sheet2.xml"),
            (3, "worksheet", "worksheets/sheet3.xml"),
            (4, "styles", "styles.xml"),
        ]),
        part("xl/workbook.xml", &format!(r#"<workbook xmlns="{sheet}" xmlns:r="{OFFICE}"><sheets><sheet name="First" sheetId="1" r:id="rId1"/><sheet name="Second" sheetId="2" r:id="rId2"/><sheet name="Third" sheetId="3" state="hidden" r:id="rId3"/></sheets></workbook>"#)),
        part("xl/styles.xml", &format!(r#"<styleSheet xmlns="{sheet}"><numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy\-mm\-dd"/></numFmts><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="1"><fill><patternFill patternType="none"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf/></cellStyleXfs><cellXfs count="2"><xf/><xf numFmtId="164" applyNumberFormat="1"/></cellXfs></styleSheet>"#)),
        part("xl/worksheets/sheet1.xml", &first),
        links("xl/worksheets/_rels/sheet1.xml.rels", &[(1, "comments", "../comments1.xml")]),
        part("xl/comments1.xml", &format!(r#"<comments xmlns="{sheet}"><authors><author>Max Muster</author></authors><commentList><comment ref="B1" authorId="0"><text><t>Commentword</t></text></comment></commentList></comments>"#)),
        part("xl/worksheets/sheet2.xml", &page(&format!("<row r=\"1\">{}</row>", text("A1", "Secondsheet")))),
        part("xl/worksheets/sheet3.xml", &page(&format!("<row r=\"1\">{}</row>", text("A1", "Hiddensheet")))),
    ]);
    let mut shown = vec![
        "Headingword",
        "Amountword",
        "Dateword",
        "2013-12-23",
        "Resultword",
        "4711",
        "Secondsheet",
        "Headerword",
        "Footerword",
    ];
    shown.extend(LANGUAGES);
    OfficeDocument {
        parts,
        shown,
        hidden: vec!["Hiddensheet", "Commentword", "Muster"],
    }
}

/// A talk with two slides that are shown and one that is not.
#[must_use]
pub fn pptx() -> OfficeDocument {
    let names = format!(
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{OFFICE}" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#
    );
    let place = |x: u32, y: u32, wide: u32, high: u32| {
        format!(r#"<a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{wide}" cy="{high}"/></a:xfrm>"#)
    };
    let shape = |id: u32, kind: &str, place: &str, text: &str| {
        let form = match place {
            "" => String::new(),
            place => format!(r#"{place}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#),
        };
        format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Shape {id}"/><p:cNvSpPr/><p:nvPr>{kind}</p:nvPr></p:nvSpPr><p:spPr>{form}</p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:rPr lang="en-US" sz="2000"/><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"#
        )
    };
    let tree = |shapes: &str| {
        format!(
            r#"<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{shapes}</p:spTree></p:cSld>"#
        )
    };
    let slide = |state: &str, shapes: &str| {
        format!(
            "<p:sld {names}{state}>{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>",
            tree(shapes)
        )
    };
    let title = r#"<p:ph type="title"/>"#;
    let top = place(600_000, 400_000, 7_000_000, 900_000);
    let middle = place(600_000, 1_600_000, 7_000_000, 900_000);
    let bottom = place(2_000_000, 4_300_000, 5_000_000, 600_000);
    let cell = |text: &str| {
        format!(
            r#"<a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:rPr lang="en-US"/><a:t>{text}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>"#
        )
    };
    let table = format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Table"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="600000" y="2800000"/><a:ext cx="6000000" cy="800000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr/><a:tblGrid><a:gridCol w="3000000"/><a:gridCol w="3000000"/></a:tblGrid><a:tr h="800000">{}{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
        cell("Cellone"),
        cell("Celltwo")
    );
    let image = format!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="5" name="Picture"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill>{}</p:blipFill><p:spPr>{}<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
        drawing(3),
        place(600_000, 4_200_000, 900_000, 900_000)
    );
    let color =
        |name: &str, value: &str| format!(r#"<a:{name}><a:srgbClr val="{value}"/></a:{name}>"#);
    let colors: String = [
        ("dk1", "000000"),
        ("lt1", "FFFFFF"),
        ("dk2", "1F3864"),
        ("lt2", "E7E6E6"),
        ("accent1", "4472C4"),
        ("accent2", "ED7D31"),
        ("accent3", "A5A5A5"),
        ("accent4", "FFC000"),
        ("accent5", "5B9BD5"),
        ("accent6", "70AD47"),
        ("hlink", "0563C1"),
        ("folHlink", "954F72"),
    ]
    .map(|(name, value)| color(name, value))
    .concat();
    let font = |name: &str| {
        format!(
            r#"<a:{name}><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:{name}>"#
        )
    };
    let solid = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let theme = format!(
        r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Plain"><a:themeElements><a:clrScheme name="Plain">{colors}</a:clrScheme><a:fontScheme name="Plain">{}{}</a:fontScheme><a:fmtScheme name="Plain"><a:fillStyleLst>{}</a:fillStyleLst><a:lnStyleLst>{}</a:lnStyleLst><a:effectStyleLst>{}</a:effectStyleLst><a:bgFillStyleLst>{}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#,
        font("majorFont"),
        font("minorFont"),
        solid.repeat(3),
        format!(r#"<a:ln w="6350">{solid}</a:ln>"#).repeat(3),
        "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3),
        solid.repeat(3),
    );
    let map = r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>"#;
    let types = [
        ("ppt/presentation.xml", "presentationml.presentation.main"),
        (
            "ppt/slideMasters/slideMaster1.xml",
            "presentationml.slideMaster",
        ),
        (
            "ppt/slideLayouts/slideLayout1.xml",
            "presentationml.slideLayout",
        ),
        ("ppt/theme/theme1.xml", "theme"),
        ("ppt/slides/slide1.xml", "presentationml.slide"),
        ("ppt/slides/slide2.xml", "presentationml.slide"),
        ("ppt/slides/slide3.xml", "presentationml.slide"),
        (
            "ppt/notesSlides/notesSlide1.xml",
            "presentationml.notesSlide",
        ),
    ];
    let layout = (1, "slideLayout", "../slideLayouts/slideLayout1.xml");
    let mut parts = frame("ppt/presentation.xml", &types, "Synthetic talk");
    parts.extend([
        part("ppt/presentation.xml", &format!(r#"<p:presentation {names}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId3"/><p:sldId id="258" r:id="rId4"/></p:sldIdLst><p:sldSz cx="9144000" cy="5143500"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#)),
        links("ppt/_rels/presentation.xml.rels", &[
            (1, "slideMaster", "slideMasters/slideMaster1.xml"),
            (2, "slide", "slides/slide1.xml"),
            (3, "slide", "slides/slide2.xml"),
            (4, "slide", "slides/slide3.xml"),
        ]),
        part("ppt/theme/theme1.xml", &theme),
        part("ppt/slideMasters/slideMaster1.xml", &format!(r#"<p:sldMaster {names}>{}{map}<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#, tree(&[shape(2, title, &top, "Title"), shape(3, "", &bottom, "Masterword")].concat()))),
        links("ppt/slideMasters/_rels/slideMaster1.xml.rels", &[(1, "slideLayout", "../slideLayouts/slideLayout1.xml"), (2, "theme", "../theme/theme1.xml")]),
        part("ppt/slideLayouts/slideLayout1.xml", &format!("<p:sldLayout {names}>{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>", tree(&shape(2, title, "", "Title")))),
        links("ppt/slideLayouts/_rels/slideLayout1.xml.rels", &[(1, "slideMaster", "../slideMasters/slideMaster1.xml")]),
        part("ppt/slides/slide1.xml", &slide("", &[shape(2, title, "", "Headingword"), shape(3, "", &middle, "Boxword"), table, image].concat())),
        links("ppt/slides/_rels/slide1.xml.rels", &[layout, (2, "notesSlide", "../notesSlides/notesSlide1.xml"), (3, "image", "../media/image1.png")]),
        part("ppt/slides/slide2.xml", &slide("", &[shape(2, title, "", "Secondslide"), shape(3, "", &middle, &LANGUAGES.join(" "))].concat())),
        links("ppt/slides/_rels/slide2.xml.rels", &[layout]),
        part("ppt/slides/slide3.xml", &slide(" show=\"0\"", &shape(2, title, "", "Hiddenslide"))),
        links("ppt/slides/_rels/slide3.xml.rels", &[layout]),
        part("ppt/notesSlides/notesSlide1.xml", &format!("<p:notes {names}>{}</p:notes>", tree(&shape(2, r#"<p:ph type="body" idx="1"/>"#, "", "Noteword")))),
        links("ppt/notesSlides/_rels/notesSlide1.xml.rels", &[(1, "slide", "../slides/slide1.xml")]),
        ("ppt/media/image1.png".into(), picture()),
    ]);
    let mut shown = vec![
        "Headingword",
        "Boxword",
        "Cellone",
        "Celltwo",
        "Secondslide",
        "Masterword",
    ];
    shown.extend(LANGUAGES);
    OfficeDocument {
        parts,
        shown,
        hidden: vec!["Noteword", "Hiddenslide"],
    }
}
