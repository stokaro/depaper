//! Links and bookmarks: where they lead, and how they are written again.
//!
//! They are not copied as objects. Depaper reads what they do and writes new
//! ones, so nothing else comes along with them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;

use super::source::area;
use crate::pdf::{Dictionary, Object, PdfFile, Writer, decode_text, encode_text};

/// Limits against files that are built to cost time or memory.
const MOST_BOOKMARKS: usize = 50_000;
const DEEPEST_BOOKMARK: usize = 50;
const MOST_NAMES: usize = 1_000_000;
/// PDF/A limits texts to 32,767 bytes.
const LONGEST_TEXT: usize = 32_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Address(Vec<u8>),
    /// A page of the document, counted from 0, and which part of it.
    Page(usize, Vec<Object>),
    /// `NextPage`, `PrevPage`, `FirstPage` or `LastPage`.
    Step(Vec<u8>),
}

/// An area of a page that leads somewhere.
#[derive(Clone, Debug)]
pub struct Link {
    pub area: [f32; 4],
    /// The look of the border and similar entries.
    look: Dictionary,
    pub target: Target,
}

#[derive(Clone, Debug)]
pub struct Bookmark {
    pub title: String,
    /// Nothing for a title that only holds other bookmarks together.
    pub target: Option<Target>,
    is_open: bool,
    color: Option<Vec<Object>>,
    style: Option<i64>,
    pub children: Vec<Bookmark>,
}

/// What was read, and how many did not lead to something that can be kept.
#[derive(Debug, Default)]
pub struct Read<T> {
    pub items: Vec<T>,
    /// The reasons with their numbers.
    pub lost: BTreeMap<&'static str, usize>,
}

impl<T> Read<T> {
    fn new() -> Self {
        Self {
            items: Vec::new(),
            lost: BTreeMap::new(),
        }
    }

    fn lose(&mut self, what: &'static str) {
        *self.lost.entry(what).or_default() += 1;
    }
}

/// Resolves the goals of links in one document.
pub struct Goals<'a> {
    file: &'a PdfFile,
    /// The position of each page object.
    pages: HashMap<u32, usize>,
    names: HashMap<Vec<u8>, &'a Object>,
}

impl<'a> Goals<'a> {
    pub fn new(file: &'a PdfFile, pages: &[u32]) -> Self {
        let pages = pages.iter().enumerate().map(|(index, id)| (*id, index));
        Self {
            file,
            pages: pages.collect(),
            names: names(file),
        }
    }

    /// The goal of a link or a bookmark, or what is lost.
    fn target(&self, entries: &'a Dictionary) -> Result<Target, &'static str> {
        const BROKEN: &str = "that leads to nothing";
        let file = self.file;
        if let Some(goal) = entries.get("Dest") {
            return self.page(goal).ok_or(BROKEN);
        }
        let action = file.dictionary(entries, "A").ok_or(BROKEN)?;
        let kind = file.entry(action, "S").and_then(Object::as_name);
        match kind.unwrap_or_default() {
            b"GoTo" => self.page(action.get("D").ok_or(BROKEN)?).ok_or(BROKEN),
            b"URI" => {
                let address = file.entry(action, "URI").and_then(Object::as_text);
                let address = address.ok_or(BROKEN)?;
                let is_usable = !address.is_empty()
                    && address.len() <= LONGEST_TEXT
                    && address.iter().all(|byte| matches!(byte, b' '..=b'~'));
                if is_usable {
                    Ok(Target::Address(address.to_vec()))
                } else {
                    Err("with an address that is not valid")
                }
            }
            b"Named" => match file.entry(action, "N").and_then(Object::as_name) {
                Some(step @ (b"NextPage" | b"PrevPage" | b"FirstPage" | b"LastPage")) => {
                    Ok(Target::Step(step.to_vec()))
                }
                _ => Err("that does something else than opening a page or an address"),
            },
            _ => Err("that does something else than opening a page or an address"),
        }
    }

    /// Follows the name of a goal, and the dictionary around it.
    fn page(&self, goal: &'a Object) -> Option<Target> {
        let file = self.file;
        let mut goal = file.resolve(goal);
        for _ in 0..4 {
            goal = match goal {
                Object::Name(name) | Object::Text(name) => {
                    file.resolve(self.names.get(name.as_slice())?)
                }
                Object::Dictionary(entries) => file.entry(entries, "D")?,
                Object::Array(parts) => return self.part(parts),
                _ => return None,
            };
        }
        None
    }

    fn part(&self, parts: &[Object]) -> Option<Target> {
        let file = self.file;
        let page = match parts.first()? {
            Object::Reference(id) => *self.pages.get(id)?,
            // Not allowed here, but usual.
            Object::Integer(number) => usize::try_from(*number)
                .ok()
                .filter(|page| *page < self.pages.len())?,
            _ => return None,
        };
        let kind = parts.get(1).and_then(|kind| file.resolve(kind).as_name());
        let count = match kind.unwrap_or(b"Fit") {
            b"XYZ" => 3,
            b"FitH" | b"FitV" | b"FitBH" | b"FitBV" => 1,
            b"FitR" => 4,
            b"Fit" | b"FitB" => 0,
            _ => return None,
        };
        let mut view = vec![Object::Name(kind.unwrap_or(b"Fit").to_vec())];
        for index in 0..count {
            let value = parts.get(index + 2).map(|value| file.resolve(value));
            // Without a number, a viewer keeps the present place.
            let number = value.and_then(Object::as_number);
            view.push(
                number
                    .filter(|value| value.abs() < 32_000.0)
                    .map_or(Object::Null, Object::Real),
            );
        }
        Some(Target::Page(page, view))
    }

    pub fn links(&self, page: u32) -> Read<Link> {
        let file = self.file;
        let mut links = Read::new();
        let entries = file.object(page).as_dictionary();
        let notes = entries.and_then(|page| file.array(page, "Annots"));
        for note in notes.unwrap_or_default() {
            let Some(note) = file.resolve(note).as_dictionary() else {
                continue;
            };
            if file.entry(note, "Subtype").and_then(Object::as_name) != Some(b"Link") {
                continue;
            }
            // 2 is hidden, and 32 is not visible on the screen.
            let flags = file.entry(note, "F").and_then(Object::as_integer);
            if flags.unwrap_or(0) & (2 | 32) != 0 {
                links.lose("that is hidden");
                continue;
            }
            let area = note.get("Rect").and_then(|area_of| area(file, area_of));
            match (self.target(note), area) {
                (Ok(target), Some(area)) => {
                    let look = self.look(note);
                    links.items.push(Link { area, look, target });
                }
                (Ok(_), None) => links.lose("without a place"),
                (Err(reason), _) => links.lose(reason),
            }
        }
        links
    }

    /// The entries that say how a link looks, if they have usual values.
    fn look(&self, note: &Dictionary) -> Dictionary {
        let file = self.file;
        let mut look = Dictionary::new();
        let is_number = |value: &Object| {
            let number = file.resolve(value).as_number();
            number.is_some_and(|number| number.abs() < 32_000.0)
        };
        let numbers = |entries: &Dictionary, key: &str, counts: &[usize]| {
            let values = file.array(entries, key)?;
            let is_usual = counts.contains(&values.len()) && values.iter().all(is_number);
            let values = values.iter().map(|value| file.resolve(value).clone());
            is_usual.then(|| values.collect::<Vec<_>>())
        };
        if let Some(border) = numbers(note, "Border", &[3]) {
            look.set("Border", border);
        }
        if let Some(color) = numbers(note, "C", &[0, 1, 3]) {
            look.set("C", color);
        }
        let corners: Vec<_> = (1..=64).map(|count| count * 8).collect();
        if let Some(areas) = numbers(note, "QuadPoints", &corners) {
            look.set("QuadPoints", areas);
        }
        if let Some(style) = file.dictionary(note, "BS") {
            let mut copy = Dictionary::new();
            if let Some(width) = file
                .number(style, "W")
                .filter(|width| (0.0..100.0).contains(width))
            {
                copy.set("W", width);
            }
            if let Some(kind @ (b"S" | b"D" | b"B" | b"I" | b"U")) =
                file.entry(style, "S").and_then(Object::as_name)
            {
                copy.set("S", Object::Name(kind.to_vec()));
            }
            if let Some(dashes) = numbers(style, "D", &[1, 2, 3, 4]) {
                copy.set("D", dashes);
            }
            look.set("BS", copy);
        }
        if let Some(kind @ (b"N" | b"I" | b"O" | b"P")) =
            file.entry(note, "H").and_then(Object::as_name)
        {
            look.set("H", Object::Name(kind.to_vec()));
        }
        // What a screen reader says for the link.
        let text = file.entry(note, "Contents").and_then(Object::as_text);
        if let Some(text) = text.filter(|text| text.len() <= LONGEST_TEXT) {
            look.set("Contents", Object::Text(text.to_vec()));
        }
        look
    }

    pub fn bookmarks(&self) -> Read<Bookmark> {
        let file = self.file;
        let mut read = Read::new();
        let outlines = file
            .catalog()
            .and_then(|catalog| file.dictionary(catalog, "Outlines"));
        let first = outlines.and_then(|outlines| outlines.get("First"));
        let mut seen = HashSet::new();
        let mut lost = Read::new();
        read.items = self.siblings(first, &mut seen, &mut lost, 0);
        read.lost = lost.lost;
        read
    }

    fn siblings(
        &self,
        first: Option<&Object>,
        seen: &mut HashSet<u32>,
        lost: &mut Read<Bookmark>,
        depth: usize,
    ) -> Vec<Bookmark> {
        let file = self.file;
        let mut result = Vec::new();
        let mut next = first.and_then(Object::as_reference);
        while let Some(id) = next {
            // A list that contains itself has no end.
            if depth > DEEPEST_BOOKMARK || seen.len() >= MOST_BOOKMARKS || !seen.insert(id) {
                lost.lose("in a list that is too long, or that contains itself");
                break;
            }
            let Some(entries) = file.object(id).as_dictionary() else {
                lost.lose("that is damaged");
                break;
            };
            let title = file.entry(entries, "Title").and_then(Object::as_text);
            let title = decode_text(title.unwrap_or_default());
            let has_target = entries.has("Dest") || entries.has("A");
            let target = match self.target(entries) {
                Ok(target) => Some(target),
                Err(reason) => {
                    if has_target {
                        lost.lose(reason);
                    }
                    None
                }
            };
            let children = self.siblings(entries.get("First"), seen, lost, depth + 1);
            let color = file.array(entries, "C").map(|color| {
                let color = color.iter().map(|value| file.resolve(value).clone());
                color.collect::<Vec<_>>()
            });
            let is_part =
                |value: &Object| value.as_number().is_some_and(|v| (0.0..=1.0).contains(&v));
            let color = color.filter(|color| color.len() == 3 && color.iter().all(is_part));
            let count = file.entry(entries, "Count").and_then(Object::as_integer);
            let style = file.entry(entries, "F").and_then(Object::as_integer);
            result.push(Bookmark {
                title: title.chars().take(LONGEST_TEXT / 4).collect(),
                target,
                is_open: count.unwrap_or(0) > 0,
                color,
                style: style.map(|style| style & 3).filter(|style| *style != 0),
                children,
            });
            next = entries.get("Next").and_then(Object::as_reference);
        }
        result
    }
}

/// The named goals of a document: an old list, and a tree.
fn names(file: &PdfFile) -> HashMap<Vec<u8>, &Object> {
    let mut names = HashMap::new();
    let Some(catalog) = file.catalog() else {
        return names;
    };
    for (name, goal) in file
        .dictionary(catalog, "Dests")
        .into_iter()
        .flat_map(Dictionary::iter)
    {
        names.insert(name.to_vec(), goal);
    }
    let tree = file.dictionary(catalog, "Names");
    let mut waiting: Vec<_> = tree
        .and_then(|names| names.get("Dests"))
        .into_iter()
        .collect();
    let mut seen = HashSet::new();
    while let Some(node) = waiting.pop() {
        if let Object::Reference(id) = node
            && !seen.insert(*id)
        {
            continue;
        }
        let Some(node) = file.resolve(node).as_dictionary() else {
            continue;
        };
        waiting.extend(file.array(node, "Kids").unwrap_or_default());
        let pairs = file.array(node, "Names").unwrap_or_default();
        for [name, goal] in pairs.as_chunks::<2>().0 {
            if let Some(name) = file.resolve(name).as_text() {
                names.insert(name.to_vec(), goal);
            }
        }
        if names.len() + waiting.len() > MOST_NAMES {
            break;
        }
    }
    names
}

/// Writes goals into a new file.
pub struct GoalWriter<'a> {
    /// The new page objects.
    pub pages: &'a [u32],
    /// Units can have another size in the new file.
    pub scales: &'a [f32],
}

impl GoalWriter<'_> {
    /// The entries for a link or a bookmark.
    fn set(&self, entries: &mut Dictionary, target: &Target) {
        match target {
            Target::Address(address) => {
                let action = Dictionary::new()
                    .with("S", Object::name("URI"))
                    .with("URI", Object::Text(address.clone()));
                entries.set("A", action);
            }
            Target::Step(step) => {
                let action = Dictionary::new()
                    .with("S", Object::name("Named"))
                    .with("N", Object::Name(step.clone()));
                entries.set("A", action);
            }
            Target::Page(page, view) => {
                let Some(id) = self.pages.get(*page) else {
                    return;
                };
                let scale = f64::from(self.scales.get(*page).copied().unwrap_or(1.0));
                // The last number of this kind is a zoom, and not a place.
                let zoom = (view.first() == Some(&Object::name("XYZ"))).then_some(3);
                let view = view.iter().enumerate().map(|(index, value)| match value {
                    Object::Real(value) if Some(index) != zoom => Object::Real(value * scale),
                    other => other.clone(),
                });
                let goal: Vec<_> = [Object::Reference(*id)].into_iter().chain(view).collect();
                entries.set("Dest", goal);
            }
        }
    }

    pub fn link(&self, link: &Link, page: usize) -> Dictionary {
        let scale = self.scales.get(page).copied().unwrap_or(1.0);
        let area: Vec<_> = link
            .area
            .iter()
            .map(|value| Object::from(value * scale))
            .collect();
        let mut entries = link.look.clone();
        if let Some(Object::Array(corners)) = link.look.get("QuadPoints") {
            let scale = f64::from(scale);
            let corners = corners.iter().filter_map(Object::as_number);
            entries.set(
                "QuadPoints",
                corners
                    .map(|value| Object::Real(value * scale))
                    .collect::<Vec<_>>(),
            );
        }
        entries.set("Type", Object::name("Annot"));
        entries.set("Subtype", Object::name("Link"));
        entries.set("Rect", area);
        // PDF/A wants every note to be printed.
        entries.set("F", 4);
        self.set(&mut entries, &link.target);
        entries
    }

    /// Writes the bookmarks and returns the number of their root.
    pub fn bookmarks(&self, bookmarks: &[Bookmark], target: &mut Writer) -> io::Result<u32> {
        let root = target.reserve();
        let (first, last, count) = self.level(bookmarks, root, target)?;
        let entries = Dictionary::new()
            .with("Type", Object::name("Outlines"))
            .with("First", Object::Reference(first))
            .with("Last", Object::Reference(last))
            .with("Count", count);
        target.write(root, &entries.into())?;
        Ok(root)
    }

    /// Returns the first and the last bookmark, and how many are visible.
    fn level(
        &self,
        bookmarks: &[Bookmark],
        parent: u32,
        target: &mut Writer,
    ) -> io::Result<(u32, u32, i64)> {
        let ids: Vec<_> = bookmarks.iter().map(|_| target.reserve()).collect();
        let mut visible = bookmarks.len() as i64;
        for (index, (bookmark, id)) in bookmarks.iter().zip(&ids).enumerate() {
            let title = Object::Text(encode_text(&bookmark.title));
            let mut entries = Dictionary::new()
                .with("Title", title)
                .with("Parent", Object::Reference(parent));
            if index > 0 {
                entries.set("Prev", Object::Reference(ids[index - 1]));
            }
            if let Some(next) = ids.get(index + 1) {
                entries.set("Next", Object::Reference(*next));
            }
            if let Some(color) = &bookmark.color {
                entries.set("C", color.clone());
            }
            if let Some(style) = bookmark.style {
                entries.set("F", style);
            }
            if let Some(target) = &bookmark.target {
                self.set(&mut entries, target);
            }
            if !bookmark.children.is_empty() {
                let (first, last, count) = self.level(&bookmark.children, *id, target)?;
                entries.set("First", Object::Reference(first));
                entries.set("Last", Object::Reference(last));
                entries.set("Count", if bookmark.is_open { count } else { -count });
                visible += if bookmark.is_open { count } else { 0 };
            }
            target.write(*id, &entries.into())?;
        }
        match (ids.first(), ids.last()) {
            (Some(first), Some(last)) => Ok((*first, *last, visible)),
            _ => Err(io::Error::other("a list of bookmarks is empty")),
        }
    }
}
