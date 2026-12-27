//! Presentations and drawings of OpenDocument: what must not be lost, and files
//! that somebody made to hurt the server.

use std::path::Path;

use depaper_processing::{Error, FileError, Missing, Names, Stop};
use depaper_test_documents::office::{OfficeDocument, pack};
use depaper_test_documents::open;

use crate::common::*;
use crate::office::{
    Trap, WRITTEN, assert_archive_has, assert_properties, changed, check, convert, levels, lost,
    missing_fonts, office, unseen,
};

pub const ODP: &str = "application/vnd.oasis.opendocument.presentation";
pub const ODG: &str = "application/vnd.oasis.opendocument.graphics";

const CONTENT: &str = "content.xml";
const STYLES: &str = "styles.xml";

#[test]
fn a_talk_of_opendocument_loses_nothing() {
    let talk = open::odp();
    let folder = folder("open-talk");
    let office = convert(&folder, "talk.odp", ODP, &talk);
    let all = [talk.shown.clone(), talk.hidden].concat();
    assert_eq!(lost(&all, &office.text), [""; 0]);
    let only_in_text = [
        Missing::NotesOnlyInText,
        Missing::CommentsOnlyInText,
        Missing::HiddenSlidesOnlyInText,
    ];
    assert_eq!(office.missing, only_in_text);
    assert_eq!(office.created.as_deref(), Some(WRITTEN));
    assert_properties(folder.join("talk.odp"), ODP, "Synthetic talk");
    let seen = see(&office.pdf);
    // The third slide is hidden.
    assert_eq!(seen.pages.len(), 2);
    for page in &seen.pages {
        let is_there = page.words.iter().any(|word| word.text == "Masterword");
        assert!(is_there, "the footer of the master page");
    }
    assert_eq!(lost(&talk.shown, &seen.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
    assert_eq!(missing_fonts(&office.pdf), [""; 0]);
    assert_archive_has(&office, &talk.shown, 2);
}

#[test]
fn a_drawing_has_a_page_for_each_page_of_the_file() {
    let drawing = open::odg();
    let folder = folder("open-drawing");
    let office = convert(&folder, "plan.odg", ODG, &drawing);
    let all = [drawing.shown.clone(), drawing.hidden.clone()].concat();
    assert_eq!(lost(&all, &office.text), [""; 0]);
    let hidden = Names {
        count: 1,
        names: drawing
            .hidden
            .iter()
            .map(|word| (*word).to_owned())
            .collect(),
    };
    assert_eq!(office.missing, [Missing::WordsOnlyInText(hidden)]);
    assert_eq!(office.created.as_deref(), Some(WRITTEN));
    assert_properties(folder.join("plan.odg"), ODG, "Synthetic drawing");
    let seen = see(&office.pdf);
    let sizes = seen
        .pages
        .iter()
        .map(|page| (page.width.round(), page.height.round()));
    let sizes: Vec<_> = sizes.collect();
    assert_eq!(sizes, [(842.0, 595.0), (842.0, 595.0), (420.0, 595.0)]);
    assert!(seen.text.contains("Page 3"), "{}", seen.text);
    assert_eq!(lost(&drawing.shown, &seen.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
    assert_eq!(missing_fonts(&office.pdf), [""; 0]);
    assert_archive_has(&office, &drawing.shown, 3);
}

#[test]
fn a_file_of_opendocument_with_a_password_has_a_reason() {
    let folder = folder("open-password");
    let entry =
        r#"<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>"#;
    let locked = r#"<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml" manifest:size="9"><manifest:encryption-data/></manifest:file-entry>"#;
    let file = folder.join("secret.odp");
    let content = changed(&open::odp(), "META-INF/manifest.xml", entry, locked);
    std::fs::write(&file, content).unwrap();
    let error = PROCESSING.office(&file, ODP, &Stop::default()).unwrap_err();
    assert_eq!(error, Error::File(FileError::OfficeNeedsPassword));
}

#[test]
fn a_macro_has_a_line_and_does_not_run() {
    let folder = folder("open-macro");
    let mut talk = open::odp();
    let program = r#"<script:module xmlns:script="http://openoffice.org/2000/script" script:name="Module1" script:language="StarBasic">Sub Main: MsgBox "Macroword": End Sub</script:module>"#;
    talk.parts
        .push(("Basic/Standard/Module1.xml".into(), program.into()));
    let office = office(&folder, "macro.odp", ODP, &pack(&talk.parts));
    assert!(
        office.missing.contains(&Missing::Macros),
        "{:?}",
        office.missing
    );
    assert!(!office.text.contains("Macroword"));
}

/// LibreOffice adds a picture of an inserted document in a format of its own.
#[test]
fn an_inserted_letter_and_an_inserted_table_are_on_the_page() {
    let folder = folder("open-inserted");
    let frame = |name: &str, x: u32| {
        format!(
            r#"<draw:frame svg:x="{x}cm" svg:y="1cm" svg:width="8cm" svg:height="4cm"><draw:object xlink:href="./{name}"/><draw:image xlink:href="./ObjectReplacements/{name}"/></draw:frame>"#
        )
    };
    let cell = |word: &str| format!("<table:table-cell><text:p>{word}</text:p></table:table-cell>");
    let letter = format!(
        "<office:text><text:p>Letterword</text:p><table:table><table:table-row>{}</table:table-row></table:table></office:text>",
        cell("Innercell")
    );
    let table = format!(
        r#"<office:spreadsheet><table:table><table:table-row table:number-rows-repeated="99"><table:table-cell table:number-columns-repeated="16384"/></table:table-row><table:table-row>{}{}</table:table-row></table:table><table:table><table:table-row>{}</table:table-row></table:table></office:spreadsheet>"#,
        cell("Sheetword"),
        cell("Besideword"),
        cell("Secondsheet")
    );
    let mut drawing = open::odg();
    insert(&mut drawing, "Object 1", &letter);
    insert(&mut drawing, "Object 2", &table);
    let objects = frame("Object 1", 1) + &frame("Object 2", 10);
    let office = office(&folder, "inserted.odg", ODG, &with(&drawing, &objects));
    assert!(
        office.missing.contains(&Missing::Objects { count: 2 }),
        "{:?}",
        office.missing
    );
    let shown = ["Letterword", "Innercell", "Sheetword", "Besideword"];
    assert_eq!(lost(&shown, &see(&office.pdf).text), [""; 0]);
    assert_eq!(lost(&["Secondsheet"], &office.text), [""; 0]);
    assert_eq!(unseen(&office.pdf), [""; 0]);
}

/// An empty place on a page looks as if the author wanted it.
#[test]
fn what_the_file_only_names_has_a_line() {
    let folder = folder("open-no-result");
    let field = r#"<draw:frame svg:x="1cm" svg:y="1cm" svg:width="8cm" svg:height="1cm"><draw:text-box><text:p><text:file-name/></text:p></draw:text-box></draw:frame>"#;
    let picture = r#"<draw:frame svg:x="1cm" svg:y="3cm" svg:width="8cm" svg:height="4cm"><draw:image xlink:href="../plan.png"/></draw:frame>"#;
    let chart = r#"<draw:frame svg:x="10cm" svg:y="1cm" svg:width="8cm" svg:height="4cm"><draw:object xlink:href="./Object 1"/></draw:frame>"#;
    let mut drawing = open::odg();
    let numbers = r#"<office:chart><chart:chart chart:class="chart:bar"><chart:plot-area><chart:series chart:values-cell-range-address="Sheet1.B1:.B2"/></chart:plot-area></chart:chart></office:chart>"#;
    insert(&mut drawing, "Object 1", numbers);
    let file = with(&drawing, &format!("{field}{picture}{chart}"));
    let missing = office(&folder, "named.odg", ODG, &file).missing;
    for line in [
        Missing::Fields { count: 1 },
        Missing::Objects { count: 1 },
        Missing::Pictures(Names {
            count: 1,
            names: vec!["plan.png".into()],
        }),
    ] {
        assert!(missing.contains(&line), "{line:?} in {missing:?}");
    }
}

/// Adds an inserted document, with a picture that no library here reads.
fn insert(document: &mut OfficeDocument, name: &str, body: &str) {
    let names = ["office", "text", "table", "chart"]
        .map(|name| format!(r#"xmlns:{name}="urn:oasis:names:tc:opendocument:xmlns:{name}:1.0""#));
    let far = r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:xlink="http://www.w3.org/1999/xlink""#;
    let content = format!(
        "<office:document-content {} {far}><office:body>{body}</office:body></office:document-content>",
        names.join(" ")
    );
    let picture = format!("ObjectReplacements/{name}");
    document
        .parts
        .push((format!("{name}/content.xml"), content.into_bytes()));
    document.parts.push((picture, b"VCLMTF".to_vec()));
}

/// Puts something before the first object of the first page.
fn with(document: &OfficeDocument, object: &str) -> Vec<u8> {
    let content = document.parts.iter().find(|(name, _)| name == CONTENT);
    let content = String::from_utf8_lossy(&content.unwrap().1);
    let start = content.find("<draw:page ").unwrap();
    let end = start + content[start..].find('>').unwrap() + 1;
    let page = &content[start..end];
    changed(document, CONTENT, page, &format!("{page}{object}"))
}

/// Files that name something outside of them.
pub fn lures(secret: &Path) -> Vec<Trap> {
    let (talk, drawing) = (open::odp(), open::odg());
    let secret = secret.display();
    let area = r#"svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="4cm""#;
    let picture = |link: &str| changed(&talk, CONTENT, "Pictures/image1.png", link);
    let object = |link: &str| {
        with(
            &drawing,
            &format!(r#"<draw:frame {area}><draw:object xlink:href="{link}"/></draw:frame>"#),
        )
    };
    let entity = {
        let start = format!(
            "<!DOCTYPE x [<!ENTITY i SYSTEM \"file://{secret}\">]><office:document-content"
        );
        let mut talk = talk.clone();
        for (name, content) in &mut talk.parts {
            if name == CONTENT {
                let text = String::from_utf8(std::mem::take(content)).unwrap();
                let text = text.replacen("<office:document-content", &start, 1);
                *content = text.replacen("Headingword", "&i;", 1).into_bytes();
            }
        }
        pack(&talk.parts)
    };
    let listener = r#"<office:event-listeners><script:event-listener script:event-name="dom:load" script:language="ooo:script" xlink:href="vnd.sun.star.script:Standard.Module1.Main?language=Basic&amp;location=document"/></office:event-listeners>"#;
    vec![
        (
            "open-picture-of-the-system",
            ODP,
            picture(&format!("file://{secret}")),
        ),
        (
            "open-picture-by-its-path",
            ODP,
            picture(&secret.to_string()),
        ),
        (
            "open-picture-above",
            ODP,
            picture("../../../../../../etc/passwd"),
        ),
        (
            "open-picture-of-the-network",
            ODP,
            picture("http://127.0.0.1:9/picture.png"),
        ),
        (
            "open-object-of-the-system",
            ODG,
            object(&format!("file://{secret}")),
        ),
        (
            "open-object-of-the-network",
            ODG,
            object("http://127.0.0.1:9/table.ods"),
        ),
        ("open-entity-of-a-file", ODP, entity),
        ("open-program", ODP, with(&talk, listener)),
    ]
}

/// Files of OpenDocument with one trap each.
fn traps() -> Vec<Trap> {
    let (talk, drawing) = (open::odp(), open::odg());
    let good = pack(&talk.parts);
    let area = r#"svg:x="1cm" svg:y="1cm" svg:width="20cm" svg:height="15cm""#;
    let boxed = |content: &str| {
        with(
            &talk,
            &format!("<draw:frame {area}><draw:text-box>{content}</draw:text-box></draw:frame>"),
        )
    };
    let style = |properties: &str| {
        let old = r##"<style:graphic-properties draw:stroke="solid" svg:stroke-width="0.05cm" svg:stroke-color="#204080" draw:fill="solid" draw:fill-color="#e0e8ff"/>"##;
        changed(
            &drawing,
            CONTENT,
            old,
            &format!("<style:graphic-properties {properties}/>"),
        )
    };
    let shape = |formulas: &str, path: &str| {
        with(
            &drawing,
            &format!(
                r#"<draw:custom-shape {area}><draw:enhanced-geometry svg:viewBox="0 0 100 100" draw:enhanced-path="{path}">{formulas}</draw:enhanced-geometry></draw:custom-shape>"#
            ),
        )
    };
    let table = |rows: &str| {
        with(
            &talk,
            &format!("<draw:frame {area}><table:table>{rows}</table:table></draw:frame>"),
        )
    };
    let cell = "<table:table-cell><text:p>x</text:p></table:table-cell>";
    let wide = {
        let mut talk = talk.clone();
        let picture = talk
            .parts
            .iter_mut()
            .find(|(name, _)| name.ends_with(".png"));
        // The width and the height stand in the first part of a PNG file.
        picture.unwrap().1[16..24].copy_from_slice(&[0, 1, 0, 0, 0, 1, 0, 0]);
        pack(&talk.parts)
    };
    let entities: String = ('b'..='i')
        .map(|name| {
            let below = char::from(name as u8 - 1);
            format!("<!ENTITY {name} \"{}\">", format!("&{below};").repeat(10))
        })
        .collect();
    let entities = {
        let mut talk = talk.clone();
        for (name, content) in &mut talk.parts {
            if name == CONTENT {
                let text = String::from_utf8(std::mem::take(content)).unwrap();
                let start = format!(
                    "<!DOCTYPE x [<!ENTITY a \"aaaaaaaaaa\">{entities}]><office:document-content"
                );
                let text = text.replacen("<office:document-content", &start, 1);
                *content = text.replacen("Headingword", "&i;", 1).into_bytes();
            }
        }
        pack(&talk.parts)
    };
    // Each page draws the whole master page again.
    let masters = {
        let master = r#"<style:master-page style:name="Large""#;
        let mut drawing = drawing.clone();
        for (name, content) in &mut drawing.parts {
            let text = String::from_utf8_lossy(content).into_owned();
            if name == STYLES {
                let start = text.find(master).unwrap();
                let start = start + text[start..].find('>').unwrap() + 1;
                let boxes = format!(r#"<draw:ellipse {area}/>"#).repeat(2_000);
                *content = format!("{}{boxes}{}", &text[..start], &text[start..]).into_bytes();
            } else if name == CONTENT {
                let page = r#"<draw:page draw:master-page-name="Large"/>"#.repeat(2_000);
                let pages = format!("<office:drawing>{page}");
                *content = text.replacen("<office:drawing>", &pages, 1).into_bytes();
            }
        }
        pack(&drawing.parts)
    };
    let formulas: String = (0..100_000)
        .map(|at| {
            format!(
                r#"<draw:equation draw:name="f{at}" draw:formula="?f{next}*?f{next}+?f{next}"/>"#,
                next = at + 1
            )
        })
        .collect();
    let points: String = (0..2_000_000)
        .map(|at| format!("{},{} ", at % 997, at % 991))
        .collect();
    let page = r#"<draw:page draw:master-page-name="Large"><draw:rect svg:width="9cm" svg:height="9cm"/></draw:page>"#;
    let size = r#"fo:page-width="29.7cm" fo:page-height="21cm""#;
    let sheet = |wide: &str, high: &str| {
        changed(
            &drawing,
            STYLES,
            size,
            &format!(r#"fo:page-width="{wide}" fo:page-height="{high}""#),
        )
    };
    let own = r#"<style:style style:name="line" style:family="graphic">"#;
    let spans = levels("<text:span>", "</text:span>", 20_000);
    let lists = levels(
        "<text:list><text:list-item>",
        "</text:list-item></text:list>",
        20_000,
    );
    let tables = levels(
        "<table:table><table:table-row><table:table-cell>",
        "</table:table-cell></table:table-row></table:table>",
        5_000,
    );
    let object = r#"<draw:object xlink:href="./Object 1"/>"#;
    let inserted = |body: &str| {
        let mut drawing = drawing.clone();
        insert(&mut drawing, "Object 1", body);
        with(
            &drawing,
            &format!("<draw:frame {area}>{object}</draw:frame>"),
        )
    };
    let itself = inserted(&format!(
        "<office:text><text:p><draw:frame {far_area}>{object}</draw:frame></text:p></office:text>",
        far_area = r#"text:anchor-type="as-char""#
    ));
    let many = (1..=2_000).map(|at| {
        format!(
            r#"<chart:series chart:values-cell-range-address="local-table.A1:.ZZ{at}" chart:label-cell-address="local-table.A{at}"/>"#
        )
    });
    let many: String = many.collect();
    let chart = inserted(&format!(
        r#"<office:chart><chart:chart chart:class="chart:bar"><chart:plot-area>{many}</chart:plot-area><table:table table:name="local-table"><table:table-row table:number-rows-repeated="1000000"><table:table-cell office:value="1e308" table:number-columns-repeated="1000000"/></table:table-row></table:table></chart:chart></office:chart>"#
    ));
    let bent = with(
        &drawing,
        &format!(
            r#"<draw:custom-shape {area}><text:p>{}</text:p><draw:enhanced-geometry svg:viewBox="0 0 100 100" draw:text-path="true" draw:type="fontwork-wave" draw:enhanced-path="M 0 0 L 100 100"/></draw:custom-shape>"#,
            "Many words ".repeat(20_000)
        ),
    );
    vec![
        ("open-object-of-itself", ODG, itself),
        ("open-chart-without-end", ODG, chart),
        ("open-bent-text", ODG, bent),
        ("open-no-end", ODP, good[..good.len() / 2].to_vec()),
        ("open-only-the-start", ODP, good[..100].to_vec()),
        ("open-another-type", ODG, good.clone()),
        ("open-no-pages", ODP, changed(&talk, CONTENT, "office:presentation", "office:text")),
        ("open-entities", ODP, entities),
        ("open-wide-picture", ODP, wide),
        ("open-spaces", ODP, boxed(r#"<text:p>a<text:s text:c="2000000000"/>b</text:p>"#)),
        ("open-nested-spans", ODP, boxed(&format!("<text:p>{spans}</text:p>"))),
        ("open-nested-lists", ODP, boxed(&lists)),
        ("open-nested-tables", ODP, boxed(&tables)),
        ("open-nested-groups", ODG, with(&drawing, &levels("<draw:g>", "</draw:g>", 20_000))),
        ("open-many-rows", ODP, table(&format!(r#"<table:table-row table:number-rows-repeated="1000000">{cell}</table:table-row>"#))),
        ("open-many-columns", ODP, table(&format!(r#"<table:table-column table:number-columns-repeated="1000000"/><table:table-row>{}</table:table-row>"#, cell.replacen("<table:table-cell>", r#"<table:table-cell table:number-columns-repeated="1000000">"#, 1)))),
        ("open-large-cell", ODP, table(&format!(r#"<table:table-row>{}</table:table-row>"#, cell.replacen("<table:table-cell>", r#"<table:table-cell table:number-columns-spanned="4000000000" table:number-rows-spanned="4000000000">"#, 1)))),
        ("open-huge-sheet", ODG, sheet("1000000000cm", "1000000000cm")),
        ("open-long-sheet", ODG, sheet("5m", "1mm")),
        ("open-no-sheet", ODG, sheet("0cm", "-1cm")),
        ("open-size-that-is-no-number", ODG, sheet("NaNcm", "infcm")),
        ("open-large-sheet", ODG, sheet("500cm", "500cm")),
        ("open-many-pages", ODG, changed(&drawing, CONTENT, "<office:drawing>", &format!("<office:drawing>{}", page.repeat(20_000)))),
        ("open-small-dashes", ODG, style(r#"draw:stroke="dash" draw:stroke-dash="tiny" svg:stroke-width="0.0001cm""#)),
        ("open-wide-line", ODG, style(r#"draw:stroke="solid" svg:stroke-width="100000cm" draw:marker-start="none""#)),
        ("open-style-of-itself", ODG, changed(&drawing, CONTENT, own, &own.replace('>', r#" style:parent-style-name="line">"#))),
        ("open-many-formulas", ODG, shape(&formulas, "M ?f0 0 L ?f1 ?f2 Z N")),
        ("open-formula-of-itself", ODG, shape(r#"<draw:equation draw:name="f0" draw:formula="?f0+1"/>"#, "M ?f0 0 L 1 1 Z N")),
        ("open-long-path", ODG, shape("", &"M 0 0 L 100 100 A 0 0 100 100 0 0 100 100 ".repeat(200_000))),
        ("open-many-points", ODG, with(&drawing, &format!(r#"<draw:polygon {area} svg:viewBox="0 0 1000 1000" draw:points="{points}"/>"#))),
        ("open-star", ODG, with(&drawing, &format!(r#"<draw:regular-polygon {area} draw:corners="4000000000" draw:concave="true" draw:sharpness="50%"/>"#))),
        ("open-many-boxes", ODG, with(&drawing, &format!(r#"<draw:ellipse {area}/>"#).repeat(50_000))),
        ("open-very-many-boxes", ODG, with(&drawing, &format!(r#"<draw:ellipse {area}/>"#).repeat(300_000))),
        ("open-many-masters", ODG, masters),
        ("open-far-away", ODG, with(&drawing, r#"<draw:rect svg:x="1e300cm" svg:y="-1e300cm" svg:width="1e300cm" svg:height="1e-300cm" draw:transform="matrix(1e300 0 0 1e300 1e300cm 1e300cm) rotate (1e300) skewX (1.5707963)"><text:p>Farword</text:p></draw:rect>"#)),
    ]
}

#[test]
fn a_hostile_file_of_opendocument_ends_only_its_own_call() {
    let folder = folder("hostile-open");
    let traps = traps().into_iter();
    let traps = traps.map(|(name, kind, file)| (name.into(), kind, file));
    let (good, _) = check(&folder, traps.collect());
    // What is left out has a line, so that nobody takes the PDF for complete.
    for (name, line) in [
        ("open-wide-picture", "Pictures"),
        ("open-very-many-boxes", "Other"),
        ("open-long-path", "Other"),
        ("open-many-rows", "Other"),
    ] {
        // A slow machine can end this file at the limit for the time.
        if let Some(file) = good.iter().find(|file| file.name == name) {
            let missing = format!("{:?}", file.missing);
            assert!(missing.contains(line), "{name}: {missing}");
        }
    }
}

#[test]
fn a_file_of_opendocument_gets_nothing_from_outside() {
    let folder = folder("lures-open");
    let secret = folder.join("secret.txt");
    std::fs::write(&secret, "Secretword").unwrap();
    for (name, kind, file) in lures(&secret) {
        let office = office(&folder, name, kind, &file);
        let pages = see(&office.pdf).text;
        for word in ["Secretword", "root:"] {
            let is_there = office.text.contains(word) || pages.contains(word);
            assert!(!is_there, "{word} in {name}");
        }
        let has_line = office
            .missing
            .iter()
            .any(|missing| matches!(missing, Missing::Pictures(_) | Missing::Objects { .. }));
        let is_link = name.starts_with("open-picture") || name.starts_with("open-object");
        assert!(has_line || !is_link, "{name}: {:?}", office.missing);
    }
}
