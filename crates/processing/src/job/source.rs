//! The pages of a PDF that qpdf wrote.

use std::collections::HashSet;

use super::geometry::Frame;
use crate::error::{Error, Result};
use crate::pdf::{Dictionary, Object, PdfFile};

/// Real trees have two or three levels.
pub const DEEPEST_TREE: usize = 64;
/// More pages than any real document has. Each one needs memory.
pub const MOST_PAGES: usize = 100_000;

/// The numbers of the page objects, in the order of the document.
pub fn pages(file: &PdfFile) -> Result<Vec<u32>> {
    let damaged = || Error::damaged("its list of pages cannot be read");
    let root = file.catalog().and_then(|catalog| catalog.get("Pages"));
    let root = root.and_then(Object::as_reference).ok_or_else(damaged)?;
    let mut pages = Vec::new();
    let mut seen = HashSet::new();
    let mut waiting = vec![(root, 0)];
    while let Some((id, depth)) = waiting.pop() {
        // A tree that contains itself has no end.
        if !seen.insert(id) || depth > DEEPEST_TREE || pages.len() >= MOST_PAGES {
            return Err(damaged());
        }
        let node = file.object(id).as_dictionary().ok_or_else(damaged)?;
        match file.array(node, "Kids") {
            Some(kids) => {
                let kids = kids.iter().rev().map(Object::as_reference);
                let kids: Option<Vec<_>> = kids.collect();
                waiting.extend(
                    kids.ok_or_else(damaged)?
                        .into_iter()
                        .map(|kid| (kid, depth + 1)),
                );
            }
            None => pages.push(id),
        }
    }
    if pages.is_empty() {
        Err(damaged())
    } else {
        Ok(pages)
    }
}

/// An entry of a page that can also stand in the tree above it.
pub fn inherited<'a>(file: &'a PdfFile, page: u32, key: &str) -> Option<&'a Object> {
    let mut node = file.object(page).as_dictionary()?;
    for _ in 0..DEEPEST_TREE {
        if let Some(value) = file.entry(node, key) {
            return Some(value);
        }
        node = file.dictionary(node, "Parent")?;
    }
    None
}

/// The resources of a page and of the drawings on it.
pub fn all_resources(file: &PdfFile, page: u32) -> Vec<&Dictionary> {
    let resources = inherited(file, page, "Resources").and_then(Object::as_dictionary);
    let mut all: Vec<_> = resources.into_iter().collect();
    let mut seen = HashSet::new();
    let mut next = 0;
    while let Some(resources) = all.get(next).copied() {
        next += 1;
        let drawings = file.dictionary(resources, "XObject").into_iter();
        for (_, drawing) in drawings.flat_map(Dictionary::iter) {
            let is_new = drawing.as_reference().is_some_and(|id| seen.insert(id));
            if let Some(drawing) = file.stream(drawing).filter(|_| is_new) {
                all.extend(file.dictionary(drawing.dictionary, "Resources"));
            }
        }
    }
    all
}

/// The corners of an area: left, bottom, right, top.
pub fn area(file: &PdfFile, object: &Object) -> Option<[f32; 4]> {
    let numbers = file.resolve(object).as_array()?.iter();
    let numbers = numbers.map(|number| Some(file.resolve(number).as_number()? as f32));
    let numbers: Vec<_> = numbers.collect::<Option<_>>()?;
    let [x1, y1, x2, y2] = numbers.try_into().ok()?;
    let area = [x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2)];
    area.iter().all(|value| value.is_finite()).then_some(area)
}

/// The area of the whole page, and the visible part of it.
pub fn frame(file: &PdfFile, page: u32) -> Result<([f32; 4], Frame)> {
    /// Viewers use the size of a letter for a page that says no size.
    const LETTER: [f32; 4] = [0.0, 0.0, 612.0, 792.0];
    let entry = |key| inherited(file, page, key);
    let has_size = |area: &[f32; 4]| area[0] < area[2] && area[1] < area[3];
    let media = entry("MediaBox").and_then(|media| area(file, media));
    let media = media.filter(has_size).unwrap_or(LETTER);
    let crop = entry("CropBox")
        .and_then(|crop| area(file, crop))
        .filter(has_size);
    // Only the part of the crop box inside the page counts.
    let crop = crop.map_or(media, |crop| {
        [
            crop[0].max(media[0]),
            crop[1].max(media[1]),
            crop[2].min(media[2]),
            crop[3].min(media[3]),
        ]
    });
    let [left, bottom, right, top] = crop;
    if !has_size(&crop) {
        return Err(Error::damaged("a page has no size"));
    }
    let turn = entry("Rotate").and_then(Object::as_number).unwrap_or(0.0) as i64;
    let frame = Frame {
        left,
        bottom,
        right,
        top,
        turn: turn.rem_euclid(360) / 90 * 90,
    };
    Ok((media, frame))
}

/// Whether the page says what its simple colors mean. PDFium does not look at
/// it.
pub fn says_what_colors_mean(file: &PdfFile, page: u32) -> bool {
    let resources = inherited(file, page, "Resources").and_then(Object::as_dictionary);
    let spaces = resources.and_then(|resources| file.dictionary(resources, "ColorSpace"));
    let names = ["DefaultGray", "DefaultRGB", "DefaultCMYK"];
    spaces.is_some_and(|spaces: &Dictionary| names.iter().any(|name| spaces.has(name)))
}
