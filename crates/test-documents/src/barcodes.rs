//! Small batches of scans with separators, archive serial numbers and tags.

mod labels;

use serde::Serialize;

use super::{Compression, File, Picture, Sheet, Typeface, tiff};
use labels::{CUT, EAN, HELLO, INVOICE, LOWER, METER, NEXT, QRCUT, SERIAL, SMALL};

#[derive(Serialize)]
pub struct Stack {
    pub name: &'static str,
    pub pages: Vec<Page>,
    #[serde(skip)]
    pub content: Vec<u8>,
}

#[derive(Serialize)]
pub struct Page {
    pub label: String,
    pub codes: &'static [Code],
}

#[derive(Serialize)]
pub struct Code {
    pub format: &'static str,
    pub value: &'static str,
    #[serde(skip)]
    rows: &'static [&'static str],
}

fn scan(page: &Page) -> Picture {
    let mut sheet = Sheet::blank((360.0, 432.0));
    sheet.add(Typeface::Sans, 18.0, 32.0, 54.0, &page.label);
    let positions: &[f32] = if page.codes.len() == 3 {
        &[82.0, 192.0, 302.0]
    } else {
        &[106.0, 260.0]
    };
    for (&top, code) in positions.iter().zip(page.codes) {
        let (width, height) = if code.rows.len() == 1 {
            (2.0, 72.0)
        } else {
            (5.0, 5.0)
        };
        let left = (sheet.width - width * code.rows[0].len() as f32) / 2.0;
        for (y, row) in code.rows.iter().enumerate() {
            for (x, cell) in row.bytes().enumerate() {
                if cell == b'#' {
                    sheet.bars.push([
                        left + x as f32 * width,
                        top + y as f32 * height,
                        width,
                        height,
                    ]);
                }
            }
        }
    }
    Picture::of(&sheet, 216)
}

fn stack(name: &'static str, title: &'static str, labels: &[&'static [Code]]) -> Stack {
    let pages: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(index, codes)| Page {
            label: format!("{title} page {}", index + 1),
            codes,
        })
        .collect();
    let content = if name.ends_with(".tiff") {
        tiff(&pages.iter().map(scan).collect::<Vec<_>>())
    } else {
        let mut file = File::new(title);
        for page in &pages {
            file.scanned_page(&scan(page), Compression::Fax);
        }
        file.finish()
    };
    Stack {
        name,
        pages,
        content,
    }
}

/// Page order and spelling are part of the test. Each label names its original
/// page even when an import splits the stack into several documents.
#[must_use]
pub fn samples() -> [Stack; 7] {
    [
        stack(
            "stack.pdf",
            "Willow",
            &[&[], &[CUT], &[], &[CUT], &[CUT], &[]],
        ),
        stack("keep.pdf", "Maple", &[&[QRCUT], &[], &[QRCUT], &[]]),
        stack("lower.pdf", "Linden", &[&[], &[LOWER], &[]]),
        stack("scanner.tiff", "Elm", &[&[], &[CUT], &[]]),
        stack("labels.pdf", "Beech", &[&[SERIAL, INVOICE], &[METER]]),
        stack("stock.pdf", "Pine", &[&[NEXT]]),
        stack("card.pdf", "Hazel", &[&[QRCUT]]),
    ]
}

/// Two additional files for metadata tests, outside the sample archive.
#[must_use]
pub fn readings() -> [Stack; 2] {
    [
        stack("pair.pdf", "Birch", &[&[SMALL], &[HELLO]]),
        stack("mixed.pdf", "Ash", &[&[SERIAL, EAN, METER]]),
    ]
}
