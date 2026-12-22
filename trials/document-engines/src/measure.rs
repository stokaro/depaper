//! Compares an archive file with the facts about a test document.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::geometry::Word;
use crate::viewer::Viewer;
use crate::{Result, fail};

#[derive(Deserialize)]
struct Document {
    name: String,
    pages: Vec<Page>,
}

#[derive(Deserialize)]
struct Page {
    width: f32,
    height: f32,
    words: Vec<Word>,
}

pub fn run(viewer: &Viewer, facts: &Path, name: &str, file: &Path) -> Result<Value> {
    let documents: Vec<Document> = serde_json::from_slice(&std::fs::read(facts)?)?;
    let expected = documents.into_iter().find(|document| document.name == name);
    let expected = expected.ok_or_else(|| fail("the facts do not have this document"))?;
    let opened = viewer.open(file)?;
    let (mut wanted, mut found, mut extra, mut placed) = (0, 0, 0, 0);
    let mut size_error: f32 = 0.0;
    let mut missing = Vec::new();
    for (index, page) in expected.pages.iter().enumerate().take(opened.page_count()) {
        let (width, height) = opened.size(index)?;
        size_error = size_error
            .max((width - page.width).abs())
            .max((height - page.height).abs());
        let words = opened.words(index, opened.frame(index)?, None)?;
        let mut by_text: HashMap<&str, Vec<&Word>> = HashMap::new();
        for word in &words {
            by_text.entry(&word.text).or_default().push(word);
        }
        let mut used = 0;
        for word in &page.words {
            wanted += 1;
            let Some(places) = by_text
                .get_mut(word.text.as_str())
                .filter(|p| !p.is_empty())
            else {
                missing.push(word.text.clone());
                continue;
            };
            used += 1;
            // The same word can stand several times on a page.
            let nearest = (0..places.len()).min_by(|a, b| {
                let distance = |place: &Word| {
                    let ((x1, y1), (x2, y2)) = (place.center(), word.center());
                    (x1 - x2).hypot(y1 - y2)
                };
                distance(places[*a]).total_cmp(&distance(places[*b]))
            });
            let place = places.swap_remove(nearest.unwrap_or(0));
            placed += usize::from(word.contains(place.center()));
        }
        found += used;
        extra += words.len() - used;
    }
    Ok(json!({
        "pages": opened.page_count(),
        "wanted_pages": expected.pages.len(),
        "size_error_points": (size_error * 100.0).round() / 100.0,
        "words": wanted,
        "found": found,
        "extra": extra,
        "in_place": placed,
        "missing": missing,
        "bookmarks": opened.bookmarks(),
        "links": opened.links(),
        "size": std::fs::metadata(file)?.len(),
    }))
}

/// Draws each page of two files and returns the share of the page, in percent,
/// that looks different.
pub fn compare(viewer: &Viewer, source: &Path, archive: &Path) -> Result<serde_json::Value> {
    const DPI: f32 = 50.0;
    const VISIBLE_DIFFERENCE: u8 = 64;
    let (source, archive) = (viewer.open(source)?, viewer.open(archive)?);
    if source.page_count() != archive.page_count() {
        return Err(fail("the files have different numbers of pages"));
    }
    let mut shares = Vec::new();
    for page in 0..source.page_count() {
        let before = source.render(page, DPI)?.gray();
        let after = archive.render(page, DPI)?.gray();
        if before.width().abs_diff(after.width()) > 1
            || before.height().abs_diff(after.height()) > 1
        {
            shares.push(100.0);
            continue;
        }
        let (width, height) = (
            before.width().min(after.width()),
            before.height().min(after.height()),
        );
        let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let different = places
            .filter(|(x, y)| {
                let (before, after) = (before.get_pixel(*x, *y)[0], after.get_pixel(*x, *y)[0]);
                before.abs_diff(after) > VISIBLE_DIFFERENCE
            })
            .count();
        let share = 100.0 * different as f64 / f64::from(width * height);
        shares.push((share * 100.0).round() / 100.0);
    }
    Ok(json!(shares))
}
