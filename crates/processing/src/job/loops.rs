//! Drawings that contain themselves, or each other too many times.
//!
//! The standard forbids the first and has no limit for the second. PDFium goes
//! on until its memory is full. Other viewers stop somewhere and show the rest
//! of the page, so this is no reason to refuse the document.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::Path;

use super::content::Operations;
use super::edit::{copy_objects, keep_numbers};
use super::keep::{LARGEST_CONTENT, page_content};
use super::source::{inherited, pages};
use crate::error::{Error, Result};
use crate::pdf::{Dictionary, Object, PdfFile, Stream, Writer, compressed};

/// About how many drawings one page has at most. A drawing counts each time that it
/// is drawn.
const MOST_DRAWINGS: usize = 10_000;
const DEEPEST: usize = 40;

/// Leaves out the drawings above these limits. `file` is one that qpdf wrote,
/// and the new one takes its place. Returns how many places were changed.
pub fn cut(file: &Path) -> Result<usize> {
    let source = PdfFile::open(file).map_err(Error::damaged)?;
    let mut search = Search {
        file: &source,
        counts: HashMap::new(),
        open: Vec::new(),
        changed: HashMap::new(),
        places: 0,
    };
    let mut new_pages = HashMap::new();
    for id in pages(&source)? {
        let Some(entries) = source.object(id).as_dictionary() else {
            continue;
        };
        let resources = inherited(&source, id, "Resources").and_then(Object::as_dictionary);
        // What cannot be read cannot be cut.
        let content = page_content(&source, entries).unwrap_or_default();
        let (_, content) = search.content(content, resources);
        new_pages.extend(content.map(|content| (id, (entries, content))));
    }
    // Notes, patterns and letters have drawings too.
    for id in source.ids() {
        let stream = source.stream(&Object::Reference(id));
        if stream.is_some_and(|stream| is_drawing(&source, stream.dictionary)) {
            search.drawing(id, None);
        }
    }
    if search.places == 0 {
        return Ok(0);
    }
    let output = file.with_extension("cut");
    let mut target = Writer::create(&output, "1.7")?;
    let is_changed: HashSet<u32> = new_pages
        .keys()
        .chain(search.changed.keys())
        .copied()
        .collect();
    keep_numbers(&source, &mut target);
    copy_objects(&source, &mut target, |id| is_changed.contains(&id))?;
    for (id, (entries, content)) in new_pages {
        let content = target.add_stream(&compressed(Dictionary::new(), &content)?)?;
        let entries = entries.clone().with("Contents", Object::Reference(content));
        target.write(id, &entries.into())?;
    }
    for (id, stream) in search.changed {
        target.write_stream(id, &stream)?;
    }
    let mut trailer = Dictionary::new();
    for key in ["Root", "Info"] {
        if let Some(value) = source.trailer().get(key) {
            trailer.set(key, value.clone());
        }
    }
    target.finish(trailer)?;
    std::fs::rename(output, file)?;
    Ok(search.places)
}

fn is_drawing(file: &PdfFile, entries: &Dictionary) -> bool {
    file.entry(entries, "Subtype").and_then(Object::as_name) == Some(b"Form")
}

struct Search<'a> {
    file: &'a PdfFile,
    /// How many drawings each drawing consists of, itself included.
    counts: HashMap<u32, usize>,
    /// The drawings from the page to the current one.
    open: Vec<u32>,
    changed: HashMap<u32, Stream>,
    places: usize,
}

impl<'a> Search<'a> {
    /// Returns nothing if this drawing must not be drawn here.
    fn drawing(&mut self, id: u32, around: Option<&'a Dictionary>) -> Option<usize> {
        if let Some(count) = self.counts.get(&id) {
            return Some(*count);
        }
        if self.open.contains(&id) || self.open.len() >= DEEPEST {
            return None;
        }
        let stream = self.file.stream(&Object::Reference(id))?;
        // Without own resources it uses those around it.
        let own = self.file.dictionary(stream.dictionary, "Resources");
        let content = stream.decoded(LARGEST_CONTENT).unwrap_or_default();
        self.open.push(id);
        let (count, changed) = self.content(content, own.or(around));
        self.open.pop();
        if let Some(content) = changed {
            let mut entries = stream.dictionary.clone();
            entries.remove("DecodeParms");
            // Writing into memory does not fail.
            let stream = compressed(entries, &content).ok()?;
            self.changed.insert(id, stream);
        }
        self.counts.insert(id, count);
        Some(count)
    }

    /// Counts the drawings in a content. If there are too many, it returns the
    /// content without them.
    fn content(
        &mut self,
        mut content: Vec<u8>,
        resources: Option<&'a Dictionary>,
    ) -> (usize, Option<Vec<u8>>) {
        let drawings = resources.and_then(|entries| self.file.dictionary(entries, "XObject"));
        let mut count = 1;
        let Some(drawings) = drawings else {
            return (count, None);
        };
        let mut cut: Vec<Range<usize>> = Vec::new();
        let mut operations = Operations::of(&content);
        // Behind an error, a viewer draws nothing that Depaper knows about.
        while let Ok(Some(operation)) = operations.next() {
            let name = operation.operands.last().and_then(Object::as_name);
            let (b"Do", Some(name)) = (operation.operator, name) else {
                continue;
            };
            let drawing = drawings.get_name(name).and_then(Object::as_reference);
            let Some(id) = drawing.filter(|id| {
                let stream = self.file.stream(&Object::Reference(*id));
                stream.is_some_and(|stream| is_drawing(self.file, stream.dictionary))
            }) else {
                continue;
            };
            // The first one always stays, so that something is there of a tree
            // of drawings.
            match self.drawing(id, resources) {
                Some(more) if count == 1 || count + more <= MOST_DRAWINGS => count += more,
                _ => cut.push(operation.place),
            }
        }
        if cut.is_empty() {
            return (count, None);
        }
        self.places += cut.len();
        for place in cut {
            content[place].fill(b' ');
        }
        (count, Some(content))
    }
}
