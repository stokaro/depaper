//! Writes a normal PDF: the source with few changes. Links, bookmarks, form
//! fields and attached files stay as they are.

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use super::archive::{add_image, picture_content};
use super::content::{INVISIBLE, Operations, without_hidden_text};
use super::context::Wishes;
use super::document::Document;
use super::keep::{LARGEST_CONTENT, page_content};
use super::layer::{LayerFont, free_name};
use super::pages::{Page, whole_page};
use super::source::inherited;
use crate::error::{Error, Result};
use crate::pdf::{Checked, Dictionary, Object, PdfFile, Writer, compressed, encode_text};
use crate::rules::Reading;

const DEEPEST_FORM: usize = 8;

struct Editor<'a> {
    source: &'a PdfFile,
    target: Writer,
    layer: LayerFont,
    layer_id: u32,
    /// The new number of each drawing that had invisible text, or nothing if
    /// it had none.
    forms: HashMap<(u32, bool), Option<u32>>,
}

/// A page becomes a picture if it cannot be changed safely. Then the caller
/// tries again.
pub fn write(
    document: &Document<'_>,
    input: &Path,
    pages: &mut [Page],
    output: &Path,
    wishes: &Wishes<'_>,
) -> Result<()> {
    let Some((source, ids)) = document.whole() else {
        return Err(Error::answer(
            "Depaper",
            "the structure of the file is missing",
        ));
    };
    let settings = wishes.settings;
    let is_changed = |page: &Page| page.scan.is_some() || page.picture.is_some();
    let has_own_entries = settings.title.is_some() || settings.author.is_some();
    if document.repairs.is_empty() && !has_own_entries && !pages.iter().any(is_changed) {
        // `fs::copy` also copies the rights of the file, and this process may not set any.
        std::io::copy(&mut File::open(input)?, &mut File::create(output)?)?;
        return Ok(());
    }
    let version = source
        .catalog()
        .and_then(|catalog| source.entry(catalog, "Version"));
    let version = version.and_then(Object::as_name).unwrap_or_default();
    let version = std::str::from_utf8(version)
        .ok()
        .filter(|version| version.len() == 3);
    let mut target = Writer::create(output, version.unwrap_or("1.7"))?;
    keep_numbers(source, &mut target);
    let layer_id = target.reserve();
    let mut editor = Editor {
        source,
        target,
        layer: LayerFont::new(),
        layer_id,
        forms: HashMap::new(),
    };
    let mut changed = HashMap::new();
    for page in pages.iter_mut().filter(|page| is_changed(page)) {
        let id = ids[page.index];
        let entries = editor.page(document, page, id)?;
        let entries = match entries {
            Ok(entries) => entries,
            Err(reason) => {
                page.draw(document, wishes, reason)?;
                let entries = editor.page(document, page, id)?;
                entries.map_err(Error::damaged)?
            }
        };
        changed.insert(id, entries);
    }
    editor.finish(changed, wishes)
}

impl Editor<'_> {
    /// The new entries of a page.
    fn page(
        &mut self,
        document: &Document<'_>,
        page: &Page,
        id: u32,
    ) -> Result<Checked<Dictionary>> {
        let source = self.source;
        let Some(entries) = source.object(id).as_dictionary() else {
            return Ok(Err("a page is damaged".into()));
        };
        let mut entries = entries.clone();
        let upright = page.upright();
        let is_kept = page.picture.is_none();
        let words = page.words(document, is_kept, false)?;
        let (content, mut resources) = match &page.picture {
            Some((_, picture)) => {
                let image = add_image(&mut self.target, picture)?;
                let mut resources = Dictionary::new();
                resources
                    .inner("XObject")
                    .set("Page", Object::Reference(image));
                (picture_content("Page", whole_page(&upright)), resources)
            }
            None => {
                let content = page_content(source, &entries);
                let resources = inherited(source, id, "Resources").and_then(Object::as_dictionary);
                let resources = resources.cloned().unwrap_or_default();
                let is_replaced = page.reading == Reading::Redo && page.scan.is_some();
                let edited = content.and_then(|content| {
                    if is_replaced {
                        self.without_hidden_text(&content, resources, false, 0)
                    } else {
                        Ok((content, resources))
                    }
                });
                match edited.and_then(|(content, resources)| Ok((balanced(content)?, resources))) {
                    Ok(edited) => edited,
                    Err(reason) => return Ok(Err(reason)),
                }
            }
        };
        let fonts = source
            .dictionary(&resources, "Font")
            .cloned()
            .unwrap_or_default();
        resources.set("Font", fonts);
        let name = free_name(&resources);
        let text = self
            .layer
            .text(&words, upright.matrix(), upright.size().1, &name);
        if !text.is_empty() {
            resources
                .inner("Font")
                .set(&name, Object::Reference(self.layer_id));
        }
        let content = [content, text].concat();
        let content = self
            .target
            .add_stream(&compressed(Dictionary::new(), &content)?)?;
        entries.set("Contents", Object::Reference(content));
        entries.set("Resources", resources);
        entries.set("Rotate", upright.turn);
        Ok(Ok(entries))
    }

    /// Removes the invisible text of a content and of the drawings in it.
    fn without_hidden_text(
        &mut self,
        content: &[u8],
        mut resources: Dictionary,
        is_hidden: bool,
        depth: usize,
    ) -> Checked<(Vec<u8>, Dictionary)> {
        if depth > DEEPEST_FORM {
            return Err("its drawings are nested too deeply".into());
        }
        let mode = if is_hidden { INVISIBLE } else { 0 };
        let stripped = without_hidden_text(content, mode)?;
        let mut drawings = self
            .source
            .dictionary(&resources, "XObject")
            .cloned()
            .unwrap_or_default();
        let mut is_changed = false;
        let mut done = HashMap::new();
        for (name, mode) in stripped.modes {
            let is_hidden = mode == INVISIBLE;
            if *done.entry(name.clone()).or_insert(is_hidden) != is_hidden {
                return Err("a drawing has visible and invisible copies".into());
            }
            let Some(id) = drawings.get_name(&name).and_then(Object::as_reference) else {
                continue;
            };
            if let Some(new) = self.form(id, &resources, is_hidden, depth)? {
                drawings.set(name, Object::Reference(new));
                is_changed = true;
            }
        }
        if is_changed {
            resources.set("XObject", drawings);
        }
        Ok((stripped.content, resources))
    }

    /// The number of the new drawing, if there was invisible text in it.
    fn form(
        &mut self,
        id: u32,
        outer: &Dictionary,
        is_hidden: bool,
        depth: usize,
    ) -> Checked<Option<u32>> {
        if let Some(known) = self.forms.get(&(id, is_hidden)) {
            return Ok(*known);
        }
        let source = self.source;
        let Some(form) = source.stream(&Object::Reference(id)) else {
            return Ok(None);
        };
        // The number belongs to a drawing that is written already.
        let is_form = |form: &Dictionary| {
            source.entry(form, "Subtype").and_then(Object::as_name) == Some(b"Form")
        };
        if !is_form(form.dictionary) {
            return Ok(None);
        }
        let before = form.decoded(LARGEST_CONTENT)?;
        let own = source
            .dictionary(form.dictionary, "Resources")
            .unwrap_or(outer);
        let (after, resources) =
            self.without_hidden_text(&before, own.clone(), is_hidden, depth + 1)?;
        let mut new = None;
        if after != before || resources != *own {
            let mut entries = form.dictionary.clone();
            entries.remove("DecodeParms");
            entries.set("Resources", resources);
            let stream = compressed(entries, &after).map_err(|error| error.to_string())?;
            let id = self
                .target
                .add_stream(&stream)
                .map_err(|error| error.to_string())?;
            new = Some(id);
        }
        self.forms.insert((id, is_hidden), new);
        Ok(new)
    }

    fn finish(mut self, changed: HashMap<u32, Dictionary>, wishes: &Wishes<'_>) -> Result<()> {
        let source = self.source;
        copy_objects(source, &mut self.target, |id| changed.contains_key(&id))?;
        for (id, entries) in changed {
            self.target.write(id, &entries.into())?;
        }
        if self.layer.is_used() {
            self.layer.write(&mut self.target, self.layer_id)?;
        } else {
            self.target.write(self.layer_id, &Object::Null)?;
        }
        let mut trailer = Dictionary::new();
        if let Some(root) = source.trailer().get("Root") {
            trailer.set("Root", root.clone());
        }
        let info = source.dictionary(source.trailer(), "Info");
        let mut info = info.cloned().unwrap_or_default();
        let settings = wishes.settings;
        for (key, value) in [("Title", &settings.title), ("Author", &settings.author)] {
            if let Some(value) = value {
                info.set(key, Object::Text(encode_text(value)));
            }
        }
        if !info.is_empty() {
            let info = self.target.add(info)?;
            trailer.set("Info", Object::Reference(info));
        }
        self.target.finish(trailer)?;
        Ok(())
    }
}

/// Reserves the numbers of the source, so that all references stay right.
pub fn keep_numbers(source: &PdfFile, target: &mut Writer) {
    let last = source.ids().max().unwrap_or(0);
    while target.mark() <= last as usize {
        target.reserve();
    }
}

/// Copies all objects but the changed ones. Their numbers are reserved.
pub fn copy_objects(
    source: &PdfFile,
    target: &mut Writer,
    is_changed: impl Fn(u32) -> bool,
) -> Result<()> {
    for id in source.ids().filter(|id| !is_changed(*id)) {
        match source.stream(&Object::Reference(id)) {
            Some(stream) => target.write_stream(id, &stream.to_stream())?,
            None => target.write(id, source.object(id))?,
        }
    }
    Ok(())
}

/// Puts a copy with some other objects in the place of a file. `write` writes
/// the changed ones.
pub fn replace_objects(
    file: &Path,
    source: &PdfFile,
    is_changed: impl Fn(u32) -> bool,
    write: impl FnOnce(&mut Writer) -> Result<()>,
) -> Result<()> {
    let output = file.with_extension("new");
    let mut target = Writer::create(&output, "1.7")?;
    keep_numbers(source, &mut target);
    copy_objects(source, &mut target, is_changed)?;
    write(&mut target)?;
    let mut trailer = Dictionary::new();
    for key in ["Root", "Info"] {
        if let Some(value) = source.trailer().get(key) {
            trailer.set(key, value.clone());
        }
    }
    target.finish(trailer)?;
    std::fs::rename(output, file)?;
    Ok(())
}

/// Puts a frame around a content, so that the invisible text behind it does
/// not depend on what the content left behind.
fn balanced(content: Vec<u8>) -> Checked<Vec<u8>> {
    let mut open = 0_usize;
    let mut operations = Operations::of(&content);
    while let Some(operation) = operations.next()? {
        match operation.operator {
            b"q" => open += 1,
            b"Q" => {
                open = open
                    .checked_sub(1)
                    .ok_or("its graphics states are not balanced")?
            }
            _ => {}
        }
    }
    let mut result = b"q\n".to_vec();
    result.extend(content);
    result.extend(b"\nQ".repeat(open + 1));
    result.push(b'\n');
    Ok(result)
}
