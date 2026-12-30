//! Invented files for the office reader and the search tests.

use super::{Parts, compound_file, docx, pack, pptx, xlsx};
use crate::rich_text;

const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// Change the first occurrence of a string in a known XML part.
///
/// # Panics
///
/// The part, the string or valid UTF-8 is missing.
pub fn change(parts: &mut Parts, name: &str, old: &str, new: &str) {
    let (_, content) = parts.iter_mut().find(|(part, _)| part == name).expect(name);
    let text = std::str::from_utf8(content).unwrap();
    assert!(text.contains(old), "{name} has no {old}");
    *content = text.replacen(old, new, 1).into_bytes();
}

/// Adds a part, a link to it, and its type.
///
/// # Panics
///
/// The test document lacks its content types or relationships.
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

/// A letter with one embedded file.
///
/// # Panics
///
/// The template lacks a part or the writer rejects it.
#[must_use]
pub fn letter(name: &str, data: Vec<u8>) -> Vec<u8> {
    let mut parts = docx().parts;
    let owner = "word/document.xml";
    add(
        &mut parts,
        &format!("word/embeddings/{name}"),
        data,
        [
            owner,
            "rId90",
            "package",
            if name.ends_with(".xlsx") {
                XLSX
            } else {
                "application/octet-stream"
            },
        ],
    );
    change(
        &mut parts,
        owner,
        "<w:sectPr>",
        r#"<w:p><w:r><w:object><o:OLEObject xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" Type="Embed" r:id="rId90"/></w:object></w:r></w:p><w:sectPr>"#,
    );
    pack(&parts)
}

fn talk(data: Vec<u8>) -> Parts {
    let mut parts = pptx().parts;
    let owner = "ppt/slides/slide1.xml";
    add(
        &mut parts,
        "ppt/embeddings/ledger.xlsx",
        data,
        [owner, "rId90", "package", XLSX],
    );
    change(
        &mut parts,
        "ppt/slides/_rels/slide1.xml.rels",
        "/ppt/embeddings/ledger.xlsx",
        "../embeddings/ledger.xlsx",
    );
    change(
        &mut parts,
        owner,
        "</p:spTree>",
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="9" name="Ledger"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="1" cy="1"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/presentationml/2006/ole"><p:oleObj r:id="rId90"><p:embed/></p:oleObj></a:graphicData></a:graphic></p:graphicFrame></p:spTree>"#,
    );
    parts
}

/// Slide 1 has been removed. Its private parts are still in the package.
///
/// # Panics
///
/// A template lacks a part or the writer rejects it.
#[must_use]
pub fn without_first_slide(keep_relationship: bool) -> Vec<u8> {
    let mut parts = talk(pack(&xlsx().parts));
    change(
        &mut parts,
        "ppt/presentation.xml",
        r#"<p:sldId id="256" r:id="rId2"/>"#,
        "",
    );
    if !keep_relationship {
        change(
            &mut parts,
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>"#,
            "",
        );
    }
    pack(&parts)
}

// MS-OLEDS 2.2.5. The presentation in this case is the RTF result.
fn rich(data: &[u8]) -> Vec<u8> {
    let mut object = vec![];
    for value in [0x501_u32, 2, 15] {
        object.extend(value.to_le_bytes());
    }
    object.extend(b"Excel.Sheet.12\0");
    object.extend([0; 8]);
    object.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
    object.extend(data);
    let mut hex = String::new();
    for b in object {
        use std::fmt::Write as _;
        write!(hex, "{b:02x}").unwrap();
    }
    format!(r"{} \pard Coverword\par {{\object\objemb{{\*\objclass Excel.Sheet.12}}{{\*\objdata {hex}}}{{\result Ledger}}}}\par}}",rich_text::HEAD).into_bytes()
}

/// The same book inside a letter, a talk and a Rich Text file.
///
/// # Panics
///
/// A template lacks a part or the writer rejects it.
#[must_use]
pub fn books() -> [(&'static str, Vec<u8>); 3] {
    let data = pack(&xlsx().parts);
    [
        ("letter.docx", letter("ledger.xlsx", data.clone())),
        ("talk.pptx", pack(&talk(data.clone()))),
        ("rich.rtf", rich(&compound_file("Package", &data))),
    ]
}
