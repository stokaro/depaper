//! Creates the files of the synthetic documents. The same description always
//! gives the same bytes.

use std::collections::BTreeMap;
use std::fmt::Write;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DocumentText {
    file: String,
    /// The text of each page. A text file has one page.
    #[serde(default)]
    pages: Vec<String>,
    /// So many bytes without a meaning, in place of pages.
    #[serde(default)]
    noise: usize,
    /// The name of a file of `crates/test-documents`, in place of pages.
    #[serde(default)]
    from: Option<String>,
}

pub struct Document {
    pub file: String,
    pub content: Vec<u8>,
    /// The text that an import finds.
    pub text: String,
    /// Only for a PDF.
    pub page_count: Option<usize>,
}

pub type Documents = BTreeMap<String, Document>;

pub fn read(text: &str) -> Result<Documents> {
    let texts: BTreeMap<String, DocumentText> =
        serde_saphyr::from_str(text).context("documents.yaml")?;
    let documents = texts.into_iter().map(|(name, text)| {
        let document = text
            .make()
            .with_context(|| format!("the document {name}"))?;
        Ok((name, document))
    });
    documents.collect()
}

/// Makes a file that a case describes itself.
pub fn one(description: &Value) -> Result<Document> {
    let text: DocumentText = serde_json::from_value(description.clone())?;
    text.make()
}

impl DocumentText {
    fn make(self) -> Result<Document> {
        let is_pdf = self.from.is_none() && self.file.ends_with(".pdf");
        let text = match is_pdf {
            true => self.pages.join("\n").replace("\n\n", "\n").trim().into(),
            false => self.pages.concat(),
        };
        let content = match (self.from, self.file.rsplit('.').next()) {
            (Some(name), _) => {
                let made = depaper_test_documents::create(&name);
                made.with_context(|| format!("crates/test-documents has no {name}"))?
                    .content
            }
            _ if self.noise > 0 => noise(self.noise),
            (None, Some("pdf")) => pdf(&self.pages),
            (None, Some("txt" | "csv")) => self.pages.concat().into_bytes(),
            _ => bail!("a file with pages needs the ending pdf, txt or csv"),
        };
        Ok(Document {
            file: self.file,
            content,
            text,
            page_count: is_pdf.then_some(self.pages.len()),
        })
    }
}

/// Bytes that belong to no type of file. They are the same each time.
fn noise(size: usize) -> Vec<u8> {
    let blocks = (0_u32..).flat_map(|number| Sha256::digest(number.to_le_bytes()));
    blocks.take(size).collect()
}

/// A PDF with a text layer: one page of A4 for each text, in Helvetica.
/// Characters outside of Latin-1 become question marks.
fn pdf(pages: &[String]) -> Vec<u8> {
    let page_ids: Vec<_> = (0..pages.len()).map(|page| 4 + page * 2).collect();
    let kids: String = page_ids.iter().map(|id| format!("{id} 0 R ")).collect();
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", pages.len()).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    ];
    for (page, id) in pages.iter().zip(page_ids) {
        let content = id + 1;
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {content} 0 R \
                 /Resources << /Font << /F1 3 0 R >> >> >>"
            )
            .into_bytes(),
        );
        let mut lines = b"BT /F1 12 Tf 16 TL 56 780 Td\n".to_vec();
        for line in page.lines() {
            lines.push(b'(');
            for character in line.chars() {
                if "()\\".contains(character) {
                    lines.push(b'\\');
                }
                lines.push(u8::try_from(character).unwrap_or(b'?'));
            }
            lines.extend(b") Tj T*\n");
        }
        lines.extend(b"ET");
        let mut stream = format!("<< /Length {} >>\nstream\n", lines.len()).into_bytes();
        stream.extend(lines);
        stream.extend(b"\nendstream");
        objects.push(stream);
    }
    let mut file = b"%PDF-1.4\n".to_vec();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (index, object) in objects.iter().enumerate() {
        writeln!(table, "{:010} 00000 n ", file.len()).expect("a text takes all writes");
        file.extend(format!("{} 0 obj\n", index + 1).into_bytes());
        file.extend(object);
        file.extend(b"\nendobj\n");
    }
    let start = file.len();
    file.extend(table.into_bytes());
    let size = objects.len() + 1;
    file.extend(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n")
            .into_bytes(),
    );
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pdf_has_correct_offsets() {
        let file = pdf(&["one (1)".into(), "zwei \u{fc}".into()]);
        let text: String = file.iter().map(|byte| char::from(*byte)).collect();
        assert!(
            text.contains(r"(one \(1\)) Tj") && text.contains("zwei \u{fc}"),
            "{text}"
        );
        let start: usize = text.lines().rev().nth(1).unwrap().parse().unwrap();
        let table = String::from_utf8(file[start..].to_vec()).unwrap();
        assert!(table.starts_with("xref\n0 8\n"), "{table}");
        for (number, line) in table.lines().skip(3).take(7).enumerate() {
            let offset: usize = line[..10].parse().unwrap();
            let object = format!("{} 0 obj\n", number + 1);
            assert_eq!(&file[offset..offset + object.len()], object.as_bytes());
        }
    }
}
