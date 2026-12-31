//! The contents of an embedded file belong in search. Its pages
//! do not go into the PDF of the outer document.
use super::common::{folder, see};
use super::office::{PPTX, lost, office};
use depaper_processing::Missing;
use depaper_test_documents::office::{
    embedded::{books, letter},
    xlsx,
};

const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

#[test]
fn an_embedded_book_is_searchable_without_adding_its_pages() {
    let book = xlsx();
    let all = [book.shown, book.hidden].concat();
    let folder = folder("embedded-books");
    for (name, outer) in books() {
        let media = match name {
            "letter.docx" => DOCX,
            "talk.pptx" => PPTX,
            _ => "text/rtf",
        };
        let processed = office(&folder, name, media, &outer);
        assert!(
            processed.text.contains("Amountword"),
            "{name}: {}",
            processed.text
        );
        assert_eq!(lost(&all, &processed.text), [""; 0], "{name}");
        if media != "text/rtf" {
            let at = processed.text.find("ledger.xlsx").unwrap();
            assert!(processed.text[at..].contains("Amountword"));
        }
        assert!(
            processed.missing.contains(&Missing::HiddenSheetsOnlyInText),
            "{name}: {:?}",
            processed.missing
        );
        let pages = see(&processed.pdf);
        assert!(!pages.text.contains("Amountword"));
        assert_eq!(std::fs::read(folder.join(name)).unwrap(), outer);
    }
}

#[test]
fn a_removed_master_or_layout_does_not_contribute_words() {
    use depaper_test_documents::office::{
        embedded::{add, change},
        pack, pptx,
    };
    let folder = folder("embedded-designs");
    for (kind, parent, element) in [
        ("slideMaster", "ppt/presentation.xml", "sldMasterId"),
        (
            "slideLayout",
            "ppt/slideMasters/slideMaster1.xml",
            "sldLayoutId",
        ),
    ] {
        let mut parts = pptx().parts;
        let old = format!("ppt/{kind}s/{kind}1.xml");
        let extra = format!("ppt/{kind}s/{kind}2.xml");
        let body = parts
            .iter()
            .find(|(path, _)| path == &old)
            .unwrap()
            .1
            .clone();
        let mime =
            format!("application/vnd.openxmlformats-officedocument.presentationml.{kind}+xml");
        add(&mut parts, &extra, body, [parent, "rId93", kind, &mime]);
        parts.push((format!("ppt/{kind}s/_rels/{kind}2.xml.rels"), br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>"#.to_vec()));
        add(
            &mut parts,
            "ppt/embeddings/note.txt",
            b"Mastercopyword".to_vec(),
            [&extra, "rId90", "package", "text/plain"],
        );
        change(
            &mut parts,
            &extra,
            "</p:spTree>",
            r#"<p:graphicFrame><p:oleObj r:id="rId90"><p:embed/></p:oleObj></p:graphicFrame></p:spTree>"#,
        );
        let convert = |name: &str, data: &depaper_test_documents::office::Parts| {
            office(&folder, &format!("{kind}-{name}.pptx"), PPTX, &pack(data))
        };
        let unused = convert("unused", &parts);
        assert!(!unused.text.contains("Mastercopyword"), "{kind}");
        let end = format!("</p:{element}Lst>");
        change(
            &mut parts,
            parent,
            &end,
            &format!(r#"<p:{element} id="2147483650" r:id="rId93"/>{end}"#),
        );
        let used = convert("used", &parts);
        assert!(used.text.contains("Mastercopyword"), "{kind}");
    }
}

#[test]
fn nested_text_and_an_unknown_attachment_are_accounted_for() {
    let folder = folder("embedded-letter");
    let inner = letter("note.txt", b"Copperword".to_vec());
    let outer = letter("folder.docx", inner);
    let result = office(&folder, "nested.docx", DOCX, &outer);
    let at = result.text.find("folder.docx").unwrap();
    let inner = &result.text[at..];
    assert!(inner.find("note.txt").unwrap() < inner.find("Copperword").unwrap());

    // Inert bytes with an unsupported file name must not become text.
    let other = letter("tool.exe", b"Notdocumenttext".to_vec());
    let result = office(&folder, "other.docx", DOCX, &other);
    assert!(!result.text.contains("Notdocumenttext"));
    assert!(
        result
            .missing
            .contains(&Missing::InsertedFiles { count: 1 }),
        "{:?}",
        result.missing
    );
}

#[test]
fn an_embedded_pdf_contributes_text_but_no_pages() {
    let folder = folder("embedded-pdf");
    let pdf = depaper_test_documents::create("text-50-letters.pdf").unwrap();
    let outer = letter("ferry.pdf", pdf.content);
    let result = office(&folder, "letter.docx", DOCX, &outer);
    assert!(
        result
            .text
            .contains("ferry.pdf\nThe ferry to Hollow Garden"),
        "{}",
        result.text
    );
    assert!(!see(&result.pdf).text.contains("Hollow Garden"));
}

#[test]
fn only_an_internal_relationship_in_use_contributes_text() {
    let folder = folder("embedded-unused");
    let mut parts = depaper_test_documents::office::docx().parts;
    let owner = "word/document.xml";
    super::office::add(
        &mut parts,
        "word/embeddings/old.txt",
        b"Discardedtext".to_vec(),
        [owner, "rId89", "package", "text/plain"],
    );
    super::office::add(
        &mut parts,
        "word/embeddings/remote.txt",
        b"Externaltext".to_vec(),
        [owner, "rId90", "package", "text/plain"],
    );
    super::office::change(
        &mut parts,
        "word/_rels/document.xml.rels",
        r#"Id="rId90""#,
        r#"Id="rId90" TargetMode="External""#,
    );
    super::office::change(
        &mut parts,
        owner,
        "<w:sectPr>",
        concat!(
            r#"<w:p><w:r><w:object><o:OLEObject xmlns:o="urn:schemas-microsoft-com:office:office" Type="Link" r:id="rId90"/></w:object></w:r>"#,
            r#"<w:r><w:object><w:objectEmbed r:id="rId90"/></w:object></w:r>"#,
            r#"<w:r><w:object><x:objectEmbed xmlns:x="urn:other" r:id="rId89"/></w:object></w:r>"#,
            r#"<w:r><w:objectEmbed r:id="rId89"/></w:r>"#,
            r#"<w:del><w:r><w:object><w:objectEmbed r:id="rId89"/></w:object></w:r></w:del>"#,
            r#"</w:p><w:sectPr>"#
        ),
    );
    let outer = depaper_test_documents::office::pack(&parts);
    let result = office(&folder, "letter.docx", DOCX, &outer);
    assert!(!result.text.contains("Discardedtext"));
    assert!(!result.text.contains("Externaltext"));
}

#[test]
fn the_depth_limit_covers_the_whole_worker_call() {
    use super::common::PROCESSING;
    use depaper_processing::Stop;
    let folder = folder("embedded-depth");
    let mut outer = letter("one.txt", b"Atdepth".to_vec());
    for name in ["two.docx", "three.docx", "four.docx"] {
        outer = letter(name, outer);
    }
    let path = folder.join("outer.docx");
    std::fs::write(&path, &outer).unwrap();
    let problem = PROCESSING
        .office(&path, DOCX, &Stop::default())
        .expect_err("depth limit");
    assert!(problem.to_string().contains("nesting depth"), "{problem}");
    assert_eq!(std::fs::read(path).unwrap(), outer);
}

#[test]
fn the_words_of_a_deleted_slide_are_not_indexed() {
    let folder = folder("embedded-deleted");
    for keep_relationship in [false, true] {
        let name = if keep_relationship {
            "stale.pptx"
        } else {
            "discarded.pptx"
        };
        let outer =
            depaper_test_documents::office::embedded::without_first_slide(keep_relationship);
        let converted = office(&folder, name, PPTX, &outer);
        assert!(!converted.text.contains("Amountword"), "{name}");
    }
}

#[test]
fn skip_a_deleted_attachment_in_rich_text() {
    let folder = folder("embedded-rich-history");
    let rich = String::from_utf8(books().into_iter().last().unwrap().1).unwrap();
    let deleted = rich
        .replace(r"{\object", r"{\deleted{\object")
        .replace(r"\par}", r"}\par}");
    assert_ne!(deleted, rich);
    let result = office(&folder, "marked.rtf", "text/rtf", deleted.as_bytes());
    assert!(result.text.contains("Coverword"));
    assert!(!result.text.contains("Amountword"));

    let restored = deleted.replace(r"\deleted", r"\deleted\deleted0");
    let result = office(&folder, "restored.rtf", "text/rtf", restored.as_bytes());
    assert!(result.text.contains("Amountword"));
}

#[test]
fn text_from_an_embedded_file_survives_an_ordinary_trailer() {
    let folder = folder("embedded-trailer");
    let mut outer = letter("note.txt", b"Copperword".to_vec());
    let plain = office(&folder, "regular.docx", DOCX, &outer);
    outer.push(b'\n');
    let with = office(&folder, "trailing.docx", DOCX, &outer);
    assert_eq!(plain.text, with.text);
    assert_eq!(std::fs::read(folder.join("trailing.docx")).unwrap(), outer);
}

#[test]
fn deleted_objects_of_tracked_changes_stay_out_of_search() {
    use depaper_test_documents::office::{
        docx,
        embedded::{add, change},
        pack,
    };
    let mut parts = docx().parts;
    let owner = "word/document.xml";
    add(
        &mut parts,
        "word/embeddings/removed.txt",
        b"Discardedtext".to_vec(),
        [owner, "rId89", "package", "text/plain"],
    );
    change(
        &mut parts,
        owner,
        "<w:sectPr>",
        r#"<w:p><w:del w:id="77" w:author="Ada" w:date="2013-12-23T10:00:00Z"><w:r><w:object><o:OLEObject xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" Type="Embed" r:id="rId89"/></w:object></w:r></w:del></w:p><w:sectPr>"#,
    );
    let result = office(
        &folder("embedded-changes"),
        "letter.docx",
        DOCX,
        &pack(&parts),
    );
    assert!(!result.text.contains("Discardedtext"));
}

#[test]
fn nested_text_accepts_the_same_extensions_as_a_plain_text_upload() {
    let folder = folder("embedded-plain");
    for name in ["story.text", "table.CSV"] {
        let outer = letter(name, b"Riverword".to_vec());
        let result = office(&folder, &format!("{name}.docx"), DOCX, &outer);
        assert!(result.text.contains("Riverword"), "{name}");
    }
}

#[test]
fn a_native_package_supplies_its_display_name_and_text() {
    use depaper_test_documents::office::compound_file;
    let mut body = b"\x02\0M\xfcller.txt\0D:\\Drafts\\budget.txt\0\0\0\x03\0".to_vec();
    for data in [b"Y:\\tmp\\a\0".as_slice(), b"Gardenword"] {
        body.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
        body.extend(data);
    }
    let mut native = u32::try_from(body.len()).unwrap().to_le_bytes().to_vec();
    native.extend(body);
    let embedded = compound_file("\u{1}Ole10Native", &native);
    let outer = letter("oleObject1.bin", embedded);
    let result = office(&folder("embedded-label"), "letter.docx", DOCX, &outer);
    assert!(result.text.contains("Müller.txt\nGardenword"));
    assert!(!result.text.contains("Drafts"));
    assert!(!result.text.contains("oleObject1"));
}
