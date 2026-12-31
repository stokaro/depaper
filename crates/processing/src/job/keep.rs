//! Decides whether a page can go into a PDF/A file as it is, and copies it.
//!
//! The rule is strict: only what this file knows to be allowed is copied.
//! Everything else is an error with a reason, and the caller then uses a
//! picture of the page. So an unknown construct costs quality, but it never
//! makes an invalid file.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use super::archive_fonts::{self, Substitute, Substitutes};
use super::content::{INVISIBLE, Operation, Operations, without_hidden_text};
use super::fonts::{self, Contents, Font};
use super::known::{self, only_known};
use super::profile;
use super::source::inherited;
use crate::child::plain;
use crate::error::Result;
use crate::pdf::{
    Checked, Dictionary, Object, PdfFile, StoredStream, Stream, Writer, compressed, write_object,
};
use crate::settings::Output;

/// Limits against files that are built to cost time or memory.
const DEEPEST_FORM: usize = 8;
const LONGEST_CHAIN: usize = 32;
pub const LARGEST_CONTENT: usize = 64 << 20;
/// PDF/A allows 28 nested states. One is used for the page itself.
const DEEPEST_STATE: usize = 27;

pub struct Keeper<'a> {
    source: &'a PdfFile,
    output: Output,
    copies: HashMap<Key, u32>,
    fonts: HashMap<u32, Checked<AnyFont>>,
    pub substitutes: Substitutes<'a>,
    /// The profile for CMYK colors without one.
    cmyk: Option<u32>,
    /// Forms with invisible text, which was not copied.
    hiding: HashSet<Key>,
    /// What belongs to the page that is being copied.
    new: New,
}

/// An object of the source. The text of a form can be invisible because of the
/// page that draws it, so a form can have two copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Key {
    Object(u32),
    /// A generic copy of the dictionary would lack its embedded program.
    Font(u32),
    Substitute(&'static str),
    Form {
        id: u32,
        is_hidden: bool,
    },
}

enum AnyFont {
    File(Box<Font>, Option<Rc<Substitute>>),
    /// Each letter is a drawing.
    Drawn(Drawn),
}

struct Drawn {
    target: u32,
    letters: HashMap<u8, Checked<()>>,
}

/// Objects are written only when the whole page can be kept.
#[derive(Default)]
struct New {
    objects: Vec<(u32, NewObject)>,
    copies: Vec<Key>,
    fonts: Vec<u32>,
    letters: Vec<(u32, u8)>,
    had_hidden_text: bool,
}

enum NewObject {
    Plain(Object),
    Stream(Stream),
}

#[derive(Debug)]
pub struct KeptPage {
    pub content: Vec<u8>,
    pub resources: Dictionary,
    /// How transparent parts are mixed.
    pub group: Option<Dictionary>,
    /// The page had invisible text, which is not copied.
    pub had_hidden_text: bool,
}

/// Where a content stands.
#[derive(Clone, Copy)]
struct Place {
    depth: usize,
    is_hidden: bool,
    /// For a letter that is a drawing: its width, and how exact it is.
    letter: Option<(f64, f64)>,
}

/// The parts of a resource dictionary that a content really uses.
#[derive(Default)]
struct Used {
    names: BTreeSet<(&'static str, Vec<u8>)>,
    has_cmyk: bool,
}

#[derive(Clone, Default)]
struct State {
    font: Option<ChosenFont>,
}

#[derive(Clone)]
struct ChosenFont {
    name: Vec<u8>,
    id: u32,
    size: Object,
    /// The operator is written before the first text that needs it. So a font
    /// that only invisible text used is not copied.
    is_written: bool,
}

fn damaged_content() -> String {
    "its content has an error".into()
}

fn no_transparency() -> String {
    "it is transparent, which PDF/A-1 does not allow".into()
}

impl<'a> Keeper<'a> {
    pub fn new(source: &'a PdfFile, output: Output) -> Self {
        Self {
            source,
            output,
            copies: HashMap::new(),
            fonts: HashMap::new(),
            substitutes: Substitutes::default(),
            cmyk: None,
            hiding: HashSet::new(),
            new: New::default(),
        }
    }

    /// Writes what the page needs, and returns the page itself. If the page
    /// cannot be kept, nothing is written.
    pub fn page(&mut self, id: u32, target: &mut Writer) -> Result<Checked<KeptPage>> {
        let kept = self.attempt(target, |keeper, target| keeper.checked_page(id, target));
        let new = std::mem::take(&mut self.new);
        for (id, object) in new.objects {
            match object {
                NewObject::Plain(object) => target.write(id, &object)?,
                NewObject::Stream(stream) => target.write_stream(id, &stream)?,
            }
        }
        Ok(kept)
    }

    /// Forgets all new objects of a work that fails.
    fn attempt<T>(
        &mut self,
        target: &mut Writer,
        work: impl FnOnce(&mut Self, &mut Writer) -> Checked<T>,
    ) -> Checked<T> {
        let mark = target.mark();
        let new = &self.new;
        let (objects, copies, fonts) = (new.objects.len(), new.copies.len(), new.fonts.len());
        let letters = new.letters.len();
        let had_cmyk = self.cmyk.is_some();
        let result = work(self, target);
        if result.is_err() {
            target.go_back(mark);
            self.new.objects.truncate(objects);
            for key in self.new.copies.drain(copies..) {
                self.copies.remove(&key);
            }
            for id in self.new.fonts.drain(fonts..) {
                self.fonts.remove(&id);
            }
            for (id, code) in self.new.letters.drain(letters..) {
                if let Some(Ok(AnyFont::File(font, _))) = self.fonts.get_mut(&id) {
                    font.forget(code);
                }
            }
            if !had_cmyk {
                self.cmyk = None;
            }
        }
        result
    }

    fn allows_transparency(&self) -> bool {
        self.output != Output::PdfA1
    }

    fn checked_page(&mut self, id: u32, target: &mut Writer) -> Checked<KeptPage> {
        let source = self.source;
        let entries = source
            .object(id)
            .as_dictionary()
            .ok_or("a page is damaged")?;
        only_known(entries, &known::PAGE, "a page")?;
        let content = page_content(source, entries)?;
        let nothing = Dictionary::new();
        let resources = match inherited(source, id, "Resources") {
            Some(resources) => resources.as_dictionary().ok_or("a page is damaged")?,
            None => &nothing,
        };
        let place = Place {
            depth: 0,
            is_hidden: false,
            letter: None,
        };
        let (content, resources) = self.content(&content, resources, place, target)?;
        let group = match source.dictionary(entries, "Group") {
            Some(group) if self.allows_transparency() => Some(self.group(group, target)?),
            _ => None,
        };
        Ok(KeptPage {
            content,
            resources,
            group,
            had_hidden_text: self.new.had_hidden_text,
        })
    }

    fn add(&mut self, target: &mut Writer, object: impl Into<Object>) -> u32 {
        let id = target.reserve();
        self.new.objects.push((id, NewObject::Plain(object.into())));
        id
    }

    fn add_stream(&mut self, target: &mut Writer, stream: Stream) -> u32 {
        let id = target.reserve();
        self.new.objects.push((id, NewObject::Stream(stream)));
        id
    }

    fn remember(&mut self, key: Key, copy: u32) {
        self.copies.insert(key, copy);
        self.new.copies.push(key);
    }

    /// Checks a content and returns it with the resources that it uses.
    fn content(
        &mut self,
        data: &[u8],
        resources: &Dictionary,
        place: Place,
        target: &mut Writer,
    ) -> Checked<(Vec<u8>, Dictionary)> {
        if place.depth > DEEPEST_FORM {
            return Err("its drawings are nested too deeply".into());
        }
        let mode = if place.is_hidden { INVISIBLE } else { 0 };
        let stripped = without_hidden_text(data, mode)?;
        self.new.had_hidden_text |= stripped.had_hidden_text;
        let mut operations = Operations::of(&stripped.content);
        let mut result = Vec::with_capacity(stripped.content.len());
        let mut used = Used::default();
        let mut state = State::default();
        let mut saved = Vec::new();
        // For each open mark: whether it is copied.
        let mut marks = Vec::new();
        let mut is_text = false;
        let mut is_first = true;
        while let Some(mut operation) = operations.next()? {
            check_operands(&operation)?;
            for operand in &operation.operands {
                self.limits(operand)?;
            }
            let begins_letter = matches!(operation.operator, b"d0" | b"d1");
            if begins_letter != (is_first && place.letter.is_some()) {
                return Err("a letter of its fonts is damaged".into());
            }
            is_first = false;
            match operation.operator {
                b"q" => {
                    saved.push(state.clone());
                    if saved.len() + place.depth > DEEPEST_STATE {
                        return Err("its graphics states are nested too deeply".into());
                    }
                }
                b"Q" => state = saved.pop().ok_or("its graphics states are not balanced")?,
                b"BT" | b"ET" => {
                    if is_text == (operation.operator == b"BT") {
                        return Err(damaged_content());
                    }
                    is_text = !is_text;
                }
                b"BDC" | b"BMC" => {
                    let text = self.spoken_text(&operation, resources)?;
                    marks.push(text.is_some());
                    let Some(text) = text else { continue };
                    operation.operands = vec![Object::name("Span"), text.into()];
                }
                b"EMC" => {
                    if !marks.pop().ok_or("its marks are not balanced")? {
                        continue;
                    }
                }
                // These marks belong to a structure that is not copied.
                b"MP" | b"DP" => continue,
                b"Tf" => {
                    state.font = Some(self.chosen_font(&operation, resources)?);
                    continue;
                }
                b"Tj" | b"'" | b"\"" | b"TJ" => {
                    if !is_text {
                        return Err(damaged_content());
                    }
                    let font = state.font.as_mut().ok_or("it has text without a font")?;
                    self.text(&operation, font.id, place, resources, target)?;
                    used.names.insert(("Font", font.name.clone()));
                    if !font.is_written {
                        font.is_written = true;
                        let operands = [Object::Name(font.name.clone()), font.size.clone()];
                        write_operation(&mut result, &operands, b"Tf");
                    }
                }
                b"d0" | b"d1" => {
                    let said = operation.operands[0].as_number().unwrap_or(f64::NAN);
                    let (width, exact) = place.letter.unwrap_or_default();
                    if (said - width).abs() > exact || said.is_nan() {
                        return Err("the widths of its font are wrong".into());
                    }
                }
                b"BI" => {
                    inner_picture(&operation, &mut result, &mut used)?;
                    continue;
                }
                _ => simple_operation(&operation, &mut used)?,
            }
            write_operation(&mut result, &operation.operands, operation.operator);
        }
        if !saved.is_empty() || is_text {
            return Err("its graphics states are not balanced".into());
        }
        if !marks.is_empty() {
            return Err("its marks are not balanced".into());
        }
        if place.letter.is_some() && is_first {
            return Err("a letter of its fonts is damaged".into());
        }
        let mut modes: BTreeMap<Vec<u8>, BTreeSet<bool>> = BTreeMap::new();
        for (name, mode) in stripped.modes {
            modes.entry(name).or_default().insert(mode == INVISIBLE);
        }
        let resources = self.resources(resources, &used, &modes, place, target)?;
        Ok((result, resources))
    }

    fn chosen_font(
        &self,
        operation: &Operation<'_>,
        resources: &Dictionary,
    ) -> Checked<ChosenFont> {
        let [Object::Name(name), size] = operation.operands.as_slice() else {
            return Err(damaged_content());
        };
        let fonts = self
            .source
            .dictionary(resources, "Font")
            .ok_or("it has no fonts")?;
        let id = fonts.get_name(name).and_then(Object::as_reference);
        Ok(ChosenFont {
            name: name.clone(),
            id: id.ok_or("a font is missing")?,
            size: size.clone(),
            is_written: false,
        })
    }

    fn text(
        &mut self,
        operation: &Operation<'_>,
        font: u32,
        place: Place,
        resources: &Dictionary,
        target: &mut Writer,
    ) -> Checked<()> {
        if !self.fonts.contains_key(&font) {
            // A letter can contain text in the same font.
            let itself = Err("a font refers to itself".into());
            self.fonts.insert(font, itself);
            let checked = self.any_font(font, place, resources, target);
            if !matches!(checked, Ok(AnyFont::File(..))) {
                self.new.fonts.push(font);
            }
            self.fonts.insert(font, checked);
        }
        let id = font;
        let Some(Ok(font)) = self.fonts.get_mut(&font) else {
            let reason = self.fonts.get(&font).and_then(|font| font.as_ref().err());
            return Err(reason.cloned().unwrap_or_default());
        };
        let mut shows = |text: &Object| match text {
            Object::Text(text) => font.shows(text, |code| self.new.letters.push((id, code))),
            _ => Err(damaged_content()),
        };
        match operation.operands.last() {
            Some(Object::Array(pieces)) if operation.operator == b"TJ" => {
                for piece in pieces {
                    if piece.as_number().is_none() {
                        shows(piece)?;
                    }
                }
                Ok(())
            }
            Some(text) if operation.operator != b"TJ" => shows(text),
            _ => Err(damaged_content()),
        }
    }

    fn any_font(
        &mut self,
        id: u32,
        place: Place,
        resources: &Dictionary,
        target: &mut Writer,
    ) -> Checked<AnyFont> {
        let source = self.source;
        let font = source
            .object(id)
            .as_dictionary()
            .ok_or("a font is missing")?;
        let kind = source.entry(font, "Subtype").and_then(Object::as_name);
        if kind == Some(b"Type3") {
            let drawn = self.drawn_font(font, place, resources, target);
            return drawn.map(AnyFont::Drawn);
        }
        let replacement = self.substitutes.for_font(source, font);
        let data = replacement.as_ref().map(|program| program.data.as_slice());
        let checked = Font::new(source, font, self.output, data)?;
        Ok(AnyFont::File(Box::new(checked), replacement))
    }

    /// A font of the kind Type 3. All letters are checked and copied now,
    /// because the next pages can use other ones. A letter that cannot be
    /// copied is left out, and a page that needs it is not kept.
    fn drawn_font(
        &mut self,
        font: &Dictionary,
        place: Place,
        outer: &Dictionary,
        target: &mut Writer,
    ) -> Checked<Drawn> {
        let source = self.source;
        let damaged = || String::from("a font with drawn letters is damaged");
        only_known(font, &known::DRAWN_FONT, "a font")?;
        let encoding = source.dictionary(font, "Encoding").ok_or_else(damaged)?;
        let names = fonts::differences(source, encoding).ok_or_else(damaged)?;
        let widths = fonts::simple_widths(source, font).ok_or_else(damaged)?;
        let matrix = source.array(font, "FontMatrix").ok_or_else(damaged)?;
        let matrix = matrix.iter().map(|value| source.resolve(value).as_number());
        let matrix: Vec<f64> = matrix.collect::<Option<_>>().ok_or_else(damaged)?;
        let scale = matrix
            .first()
            .filter(|_| matrix.len() == 6)
            .ok_or_else(damaged)?;
        // A thousandth of the font size, but never more than one unit.
        let exact = (0.001 / scale.abs()).min(1.0);
        let procedures = source.dictionary(font, "CharProcs").ok_or_else(damaged)?;
        let own = source.dictionary(font, "Resources").unwrap_or(outer);
        let mut letters = HashMap::new();
        let mut copies = Dictionary::new();
        let mut resources = Dictionary::new();
        for (code, name) in &names {
            let Some(width) = widths.get(&u16::from(*code)) else {
                continue;
            };
            let Some(stream) = procedures
                .get(name)
                .and_then(|letter| source.stream(letter))
            else {
                continue;
            };
            let inside = Place {
                depth: place.depth + 1,
                is_hidden: false,
                letter: Some((*width, exact)),
            };
            let kept = self.attempt(target, |keeper, target| {
                let content = stream.decoded(LARGEST_CONTENT)?;
                let (content, used) = keeper.content(&content, own, inside, target)?;
                let stream = compressed(Dictionary::new(), &content);
                Ok((stream.map_err(|error| error.to_string())?, used))
            });
            letters.insert(
                *code,
                kept.map(|(stream, used)| {
                    copies.set(name, Object::Reference(self.add_stream(target, stream)));
                    merge(&mut resources, used);
                }),
            );
        }
        let mut copy = Dictionary::new()
            .with("Type", Object::name("Font"))
            .with("Subtype", Object::name("Type3"))
            .with("CharProcs", copies)
            .with("Resources", resources);
        for (key, value) in font.iter() {
            let is_done = known::has(&["CharProcs", "Resources", "Type", "Subtype"], key);
            if !is_done && known::has(known::DRAWN_FONT[0], key) {
                copy.set(key, self.copy(value, target, 0)?);
            }
        }
        Ok(Drawn {
            target: self.add(target, copy),
            letters,
        })
    }

    fn resources(
        &mut self,
        resources: &Dictionary,
        used: &Used,
        modes: &BTreeMap<Vec<u8>, BTreeSet<bool>>,
        place: Place,
        target: &mut Writer,
    ) -> Checked<Dictionary> {
        let source = self.source;
        let mut result = Dictionary::new();
        let mut has_cmyk = used.has_cmyk;
        for (kind, name) in &used.names {
            let entries = source
                .dictionary(resources, kind)
                .ok_or("a resource is missing")?;
            let entry = entries.get_name(name).ok_or("a resource is missing")?;
            self.limits(&Object::Name(name.clone()))?;
            let copy = match *kind {
                "Font" => self.font_copy(entry, target)?,
                "ColorSpace" => {
                    self.color_space(entry, &mut has_cmyk, 0)?;
                    self.copy(entry, target, 0)?
                }
                "ExtGState" => {
                    self.graphics_state(entry)?;
                    self.copy(entry, target, 0)?
                }
                "XObject" => {
                    let modes = modes.get(name).ok_or("a resource is missing")?;
                    self.drawing(entry, resources, modes, place, &mut has_cmyk, target)?
                }
                "Shading" => {
                    let stream = source.stream(entry).map(|stream| stream.dictionary);
                    let shading = stream.or(source.resolve(entry).as_dictionary());
                    let space = shading.and_then(|shading| shading.get("ColorSpace"));
                    self.color_space(space.ok_or("a shading is damaged")?, &mut has_cmyk, 0)?;
                    self.copy(entry, target, 0)?
                }
                _ => return Err("it uses a pattern".into()),
            };
            result.inner(kind).set(name, copy);
        }
        // A page can say what its simple colors mean.
        if let Some(spaces) = source.dictionary(resources, "ColorSpace") {
            for name in ["DefaultGray", "DefaultRGB", "DefaultCMYK"] {
                let Some(space) = spaces.get(name) else {
                    continue;
                };
                if source.resolve(space).as_name().is_some() {
                    continue;
                }
                self.color_space(space, &mut false, 0)?;
                let copy = self.copy(space, target, 0)?;
                result.inner("ColorSpace").set(name, copy);
                has_cmyk &= name != "DefaultCMYK";
            }
        }
        if has_cmyk {
            // The colors stay as they are, and the profile says what they mean.
            let profile = self.cmyk_profile(target)?;
            result.inner("ColorSpace").set("DefaultCMYK", profile);
        }
        Ok(result)
    }

    fn cmyk_profile(&mut self, target: &mut Writer) -> Checked<Object> {
        let id = match self.cmyk {
            Some(id) => id,
            None => {
                let entries = Dictionary::new().with("N", 4);
                let stream = compressed(entries, profile::CMYK);
                let stream = stream.map_err(|error| error.to_string())?;
                let id = self.add_stream(target, stream);
                *self.cmyk.insert(id)
            }
        };
        Ok(vec![Object::name("ICCBased"), Object::Reference(id)].into())
    }

    /// The copy of a font. PDF/A-1 wants a list of its letters.
    fn font_copy(&mut self, font: &Object, target: &mut Writer) -> Checked<Object> {
        let source = self.source;
        let id = font.as_reference().ok_or("a font is missing")?;
        if let Some(Ok(AnyFont::Drawn(font))) = self.fonts.get(&id) {
            return Ok(Object::Reference(font.target));
        }
        if let Some(copy) = self.copies.get(&Key::Font(id)) {
            return Ok(Object::Reference(*copy));
        }
        let font = source
            .object(id)
            .as_dictionary()
            .ok_or("a font is missing")?;
        let contents = match self.output {
            Output::PdfA1 => fonts::contents(source, font)?,
            _ => None,
        };
        let copy = match fonts::child(source, font) {
            Some(child) => {
                let child = self.with_descriptor(child, contents, target, None)?;
                let child = Object::Reference(self.add(target, child));
                let mut copy = self.part_copy(font, &["DescendantFonts"], target, 0)?;
                copy.set("DescendantFonts", vec![child]);
                copy
            }
            None => {
                let replacement = match self.fonts.get(&id) {
                    Some(Ok(AnyFont::File(_, replacement))) => replacement.clone(),
                    _ => None,
                };
                let mut copy =
                    self.with_descriptor(font, contents, target, replacement.as_deref())?;
                if let Some(text) = super::named_fonts::symbol_table(source, font) {
                    let map = compressed(Dictionary::new(), text.as_bytes())
                        .map_err(|e| e.to_string())?;
                    copy.set("ToUnicode", Object::Reference(self.add_stream(target, map)));
                }
                copy
            }
        };
        let copy = self.add(target, copy);
        self.remember(Key::Font(id), copy);
        Ok(Object::Reference(copy))
    }

    /// A later page may use the same face with more letters. Only
    /// successful pages have entries in `copies`.
    pub fn write_substitutes(&self, target: &mut Writer) -> Result<Vec<String>> {
        let mut messages = Vec::new();
        for program in self.substitutes.prepared() {
            let face = program.face;
            let Some(&id) = self.copies.get(&Key::Substitute(face.original)) else {
                continue;
            };
            let small = self.trim(program);
            let data = small.as_deref().unwrap_or(&program.data);
            let entries = Dictionary::new().with("Length1", data.len() as i64);
            target.write_stream(id, &compressed(entries, data)?)?;
            messages.push(format!(
                "the archive file uses {} in place of {}",
                face.file, face.original
            ));
        }
        Ok(messages)
    }

    /// If trimming changes a width or loses a glyph, keep the already
    /// checked WinAnsi program. The final page check also compares pixels.
    fn trim(&self, program: &Substitute) -> Option<Vec<u8>> {
        let mut fonts = Vec::new();
        let mut used = BTreeSet::new();
        for (&id, entry) in &self.fonts {
            let Ok(AnyFont::File(font, Some(other))) = entry else {
                continue;
            };
            if program.face.original == other.face.original
                && self.copies.contains_key(&Key::Font(id))
            {
                used.extend(font.used());
                fonts.push((self.source.object(id).as_dictionary()?, font));
            }
        }
        if used.is_empty() {
            return None;
        }
        let data = archive_fonts::subset(&program.data, used.into_iter())?;
        for (dictionary, font) in fonts {
            let mut trimmed = Font::new(self.source, dictionary, self.output, Some(&data)).ok()?;
            trimmed.shows(&font.used().collect::<Vec<_>>()).ok()?;
        }
        Some(data)
    }

    fn with_descriptor(
        &mut self,
        font: &Dictionary,
        contents: Option<Contents>,
        target: &mut Writer,
        replacement: Option<&Substitute>,
    ) -> Checked<Dictionary> {
        let damaged = || String::from("a font is damaged");
        let source = self.source;
        let descriptor = source
            .dictionary(font, "FontDescriptor")
            .ok_or_else(damaged)?;
        let mut copy = self.part_copy(descriptor, &["FontFile"], target, 0)?;
        if let Some(file) = descriptor.get("FontFile") {
            let file = source.stream(file).ok_or_else(damaged)?;
            copy.set(
                "FontFile",
                Object::Reference(self.type_1_file(file, target)?),
            );
        }
        match contents {
            Some(Contents::Names(names)) => copy.set("CharSet", Object::Text(names)),
            Some(Contents::Codes(bits)) => {
                let stream = compressed(Dictionary::new(), &bits);
                let stream = stream.map_err(|error| error.to_string())?;
                copy.set("CIDSet", Object::Reference(self.add_stream(target, stream)));
            }
            None => {}
        }
        if let Some(program) = replacement {
            let key = Key::Substitute(program.face.original);
            let id = match self.copies.get(&key) {
                Some(id) => *id,
                None => {
                    let id = target.reserve();
                    self.remember(key, id);
                    id
                }
            };
            copy.set("FontName", Object::name(program.face.subset));
            copy.set("FontFile2", Object::Reference(id));
        }
        let descriptor = self.add(target, copy);
        let mut font = self.part_copy(font, &["FontDescriptor"], target, 0)?;
        if let Some(program) = replacement {
            font.set("BaseFont", Object::name(program.face.subset));
        }
        font.set("FontDescriptor", Object::Reference(descriptor));
        Ok(font)
    }

    /// A Type 1 font has a readable and an encrypted part. Their lengths are
    /// often wrong, and a strict reader needs them.
    fn type_1_file(&mut self, file: StoredStream<'_>, target: &mut Writer) -> Checked<u32> {
        only_known(file.dictionary, &known::PARTS, "a font")?;
        let data = file.decoded(fonts::LARGEST_FONT)?;
        let word = b"eexec";
        let end = data.windows(word.len()).position(|part| part == word);
        let mut first = end.ok_or("a font is damaged")? + word.len();
        while data
            .get(first)
            .is_some_and(|byte| b" \t\r\n".contains(byte))
        {
            first += 1;
        }
        // At the end there can be a line of 512 zeros and a last command.
        let is_filling = |byte: &u8| b"0 \t\r\ncleartomark".contains(byte);
        let filled = data
            .iter()
            .rev()
            .take_while(|byte| is_filling(byte))
            .count();
        let zeros = data[data.len() - filled..]
            .iter()
            .filter(|byte| **byte == b'0')
            .count();
        let last = if zeros >= 512 { filled } else { 0 };
        let last = last.min(data.len() - first);
        let entries = Dictionary::new()
            .with("Length1", first as i64)
            .with("Length2", (data.len() - first - last) as i64)
            .with("Length3", last as i64);
        let stream = Stream {
            dictionary: self.part_copy(
                file.dictionary,
                &["Length1", "Length2", "Length3"],
                target,
                0,
            )?,
            data: file.data(),
        };
        let mut stream = stream;
        for (key, value) in entries.iter() {
            stream.dictionary.set(key, value.clone());
        }
        Ok(self.add_stream(target, stream))
    }

    fn drawing(
        &mut self,
        object: &Object,
        outer: &Dictionary,
        modes: &BTreeSet<bool>,
        place: Place,
        has_cmyk: &mut bool,
        target: &mut Writer,
    ) -> Checked<Object> {
        let source = self.source;
        let id = object.as_reference().ok_or("a drawing is damaged")?;
        let stream = source.stream(object).ok_or("a drawing is damaged")?;
        let kind = source
            .entry(stream.dictionary, "Subtype")
            .and_then(Object::as_name);
        match kind {
            Some(b"Image") => {
                self.image(stream, has_cmyk, 0)?;
                self.copy(object, target, 0)
            }
            Some(b"Form") => {
                let mut modes = modes.iter();
                let (Some(is_hidden), None) = (modes.next(), modes.next()) else {
                    return Err("a drawing has visible and invisible copies".into());
                };
                let key = Key::Form {
                    id,
                    is_hidden: *is_hidden,
                };
                self.new.had_hidden_text |= self.hiding.contains(&key);
                if let Some(copy) = self.copies.get(&key) {
                    return Ok(Object::Reference(*copy));
                }
                let before = std::mem::take(&mut self.new.had_hidden_text);
                let place = Place {
                    depth: place.depth + 1,
                    is_hidden: *is_hidden,
                    letter: None,
                };
                let copy = self.form(stream, outer, place, target)?;
                if self.new.had_hidden_text {
                    self.hiding.insert(key);
                }
                self.new.had_hidden_text |= before;
                let copy = self.add_stream(target, copy);
                self.remember(key, copy);
                Ok(Object::Reference(copy))
            }
            _ => Err("a drawing is damaged".into()),
        }
    }

    fn form(
        &mut self,
        form: StoredStream<'_>,
        outer: &Dictionary,
        place: Place,
        target: &mut Writer,
    ) -> Checked<Stream> {
        let source = self.source;
        only_known(form.dictionary, &known::FORM, "a drawing")?;
        let data = form.decoded(LARGEST_CONTENT)?;
        // Without own resources it uses those of its page. This is an old way.
        let resources = source
            .dictionary(form.dictionary, "Resources")
            .unwrap_or(outer);
        let (data, resources) = self.content(&data, resources, place, target)?;
        let mut entries = Dictionary::new()
            .with("Type", Object::name("XObject"))
            .with("Subtype", Object::name("Form"))
            .with("Resources", resources);
        for key in ["BBox", "Matrix"] {
            if let Some(value) = source.entry(form.dictionary, key) {
                entries.set(key, self.copy(value, target, 0)?);
            }
        }
        if let Some(group) = source.dictionary(form.dictionary, "Group")
            && self.allows_transparency()
        {
            entries.set("Group", self.group(group, target)?);
        }
        compressed(entries, &data).map_err(|error| error.to_string())
    }

    fn group(&mut self, group: &Dictionary, target: &mut Writer) -> Checked<Dictionary> {
        let source = self.source;
        let mut copy = Dictionary::new().with("S", Object::name("Transparency"));
        if let Some(space) = group.get("CS") {
            let mut has_cmyk = false;
            self.color_space(space, &mut has_cmyk, 0)?;
            let space = if has_cmyk {
                self.cmyk_profile(target)?
            } else {
                self.copy(space, target, 0)?
            };
            copy.set("CS", space);
        }
        for flag in ["I", "K"] {
            if let Some(value) = source.entry(group, flag).and_then(Object::as_bool) {
                copy.set(flag, value);
            }
        }
        Ok(copy)
    }

    /// The text that a mark gives for reading and searching, instead of the
    /// letters that are drawn. All other marks belong to a structure that is
    /// not copied.
    fn spoken_text(
        &self,
        mark: &Operation<'_>,
        resources: &Dictionary,
    ) -> Checked<Option<Dictionary>> {
        let source = self.source;
        if mark.operands.first().and_then(Object::as_name) == Some(b"OC") {
            return Err("it has layers that can be switched off".into());
        }
        let entries = match mark.operands.get(1) {
            Some(Object::Dictionary(entries)) => entries,
            Some(Object::Name(name)) => {
                let lists = source.dictionary(resources, "Properties");
                let list = lists.and_then(|lists| lists.get_name(name));
                let list = list.map(|list| source.resolve(list));
                list.and_then(Object::as_dictionary)
                    .ok_or("a mark is damaged")?
            }
            _ => return Ok(None),
        };
        let Some(text) = source.entry(entries, "ActualText") else {
            return Ok(None);
        };
        self.limits(text)?;
        let text = text.as_text().ok_or("a mark is damaged")?;
        let text = Object::Text(text.to_vec());
        Ok(Some(Dictionary::new().with("ActualText", text)))
    }

    fn image(&self, image: StoredStream<'_>, has_cmyk: &mut bool, depth: usize) -> Checked<()> {
        let source = self.source;
        let damaged = || String::from("a picture is damaged");
        // A mask of a mask does not exist.
        if depth > 1 {
            return Err(damaged());
        }
        let entries = image.dictionary;
        only_known(entries, &known::IMAGE, "a picture")?;
        for filter in image.filters() {
            let known: [&[u8]; 5] = [
                b"FlateDecode",
                b"DCTDecode",
                b"CCITTFaxDecode",
                b"JBIG2Decode",
                b"RunLengthDecode",
            ];
            if !known.contains(&filter.as_slice()) {
                let filter = plain(&String::from_utf8_lossy(&filter));
                return Err(format!("it has a picture with {filter}"));
            }
        }
        let number = |key| source.entry(entries, key).and_then(Object::as_integer);
        let is_size =
            |key| number(key).is_some_and(|size| (1..=i64::from(i32::MAX)).contains(&size));
        if !is_size("Width") || !is_size("Height") {
            return Err(damaged());
        }
        match number("BitsPerComponent") {
            Some(1 | 2 | 4 | 8) => {}
            Some(16) if self.output != Output::PdfA1 => {}
            Some(16) => return Err("it has a picture with 16 bits for each color".into()),
            // Some kinds of compression say it themselves.
            None if entries.has("ImageMask") || entries.has("Filter") => {}
            _ => return Err(damaged()),
        }
        if let Some(value) = source.entry(entries, "Intent") {
            intent(value)?;
        }
        if let Some(mask) = entries.get("SMask") {
            if !self.allows_transparency() {
                return Err(no_transparency());
            }
            self.image(
                source.stream(mask).ok_or_else(damaged)?,
                has_cmyk,
                depth + 1,
            )?;
        }
        if let Some(mask) = entries.get("Mask")
            && source.resolve(mask).as_array().is_none()
        {
            self.image(
                source.stream(mask).ok_or_else(damaged)?,
                has_cmyk,
                depth + 1,
            )?;
        }
        match entries.get("ColorSpace") {
            Some(space) => self.color_space(space, has_cmyk, 0),
            None => Ok(()),
        }
    }

    fn color_space(&self, space: &Object, has_cmyk: &mut bool, depth: usize) -> Checked<()> {
        let source = self.source;
        let damaged = || String::from("a color space is damaged");
        let space = source.resolve(space);
        if let Some(name) = space.as_name() {
            return match name {
                b"DeviceGray" | b"DeviceRGB" | b"Pattern" => Ok(()),
                b"DeviceCMYK" => {
                    *has_cmyk = true;
                    Ok(())
                }
                _ => Err(damaged()),
            };
        }
        let parts = space.as_array().ok_or_else(damaged)?;
        let kind = parts
            .first()
            .and_then(|kind| source.resolve(kind).as_name());
        match kind.ok_or_else(damaged)? {
            b"CalGray" | b"CalRGB" | b"Lab" => Ok(()),
            b"ICCBased" => {
                let stream = parts.get(1).and_then(|profile| source.stream(profile));
                let stream = stream.ok_or_else(damaged)?;
                let data = stream.decoded(profile::LARGEST)?;
                let channels = source
                    .entry(stream.dictionary, "N")
                    .and_then(Object::as_integer);
                profile::check(&data, channels.unwrap_or(0), self.output)
            }
            b"Indexed" if depth == 0 => {
                let base = parts.get(1).ok_or_else(damaged)?;
                if source.resolve(base).as_name() == Some(b"DeviceCMYK") {
                    return Err("it has a palette with CMYK colors".into());
                }
                self.color_space(base, has_cmyk, depth + 1)
            }
            other => {
                let other = plain(&String::from_utf8_lossy(other));
                Err(format!("it uses the color space {other}"))
            }
        }
    }

    fn graphics_state(&self, state: &Object) -> Checked<()> {
        let source = self.source;
        let state = source.resolve(state).as_dictionary();
        for (key, value) in state.ok_or("a graphics state is damaged")?.iter() {
            let value = source.resolve(value);
            match key {
                b"Type" | b"LW" | b"LC" | b"LJ" | b"ML" | b"D" | b"FL" | b"SM" | b"SA" | b"OP"
                | b"op" | b"AIS" | b"TK" => {}
                b"OPM" if value.as_integer() == Some(0) => {}
                // A hint of macOS for its own viewer. Word writes it there.
                b"AAPL:AA" => {}
                b"RI" => intent(value)?,
                b"SMask" if value.as_name() == Some(b"None") => {}
                b"CA" | b"ca" => {
                    let is_opaque = value.as_number().is_some_and(|alpha| alpha >= 1.0);
                    if !is_opaque && !self.allows_transparency() {
                        return Err(no_transparency());
                    }
                }
                b"BM" => {
                    const MODES: [&[u8]; 17] = [
                        b"Normal",
                        b"Compatible",
                        b"Multiply",
                        b"Screen",
                        b"Overlay",
                        b"Darken",
                        b"Lighten",
                        b"ColorDodge",
                        b"ColorBurn",
                        b"HardLight",
                        b"SoftLight",
                        b"Difference",
                        b"Exclusion",
                        b"Hue",
                        b"Saturation",
                        b"Color",
                        b"Luminosity",
                    ];
                    let allowed = if self.allows_transparency() {
                        &MODES[..]
                    } else {
                        &MODES[..2]
                    };
                    if !allowed.contains(&value.as_name().unwrap_or_default()) {
                        return Err(no_transparency());
                    }
                }
                other => {
                    let other = plain(&String::from_utf8_lossy(other));
                    return Err(format!("it uses the graphics setting {other}"));
                }
            }
        }
        Ok(())
    }

    /// PDF/A has limits for the size of values, so that each reader can use
    /// them. The limits of PDF/A-1 are narrower.
    fn limits(&self, object: &Object) -> Checked<()> {
        let is_first = self.output == Output::PdfA1;
        let is_inside = match object {
            Object::Integer(value) => i32::try_from(*value).is_ok(),
            Object::Real(value) => {
                let largest = if is_first { 32767.0 } else { 3.403e38 };
                *value == 0.0 || (1.175e-38..=largest).contains(&value.abs())
            }
            Object::Text(text) => text.len() <= 32767,
            Object::Name(name) => name.len() <= 127 && std::str::from_utf8(name).is_ok(),
            Object::Array(items) => {
                for item in items {
                    self.limits(item)?;
                }
                !is_first || items.len() <= 8191
            }
            Object::Dictionary(entries) => {
                for (key, value) in entries.iter() {
                    self.limits(&Object::Name(key.to_vec()))?;
                    self.limits(value)?;
                }
                !is_first || entries.len() <= 4095
            }
            _ => true,
        };
        if is_inside {
            Ok(())
        } else {
            Err("it has a value that is too large or too small".into())
        }
    }

    /// Copies an object with everything that it refers to.
    fn copy(&mut self, object: &Object, target: &mut Writer, depth: usize) -> Checked<Object> {
        if depth > LONGEST_CHAIN {
            return Err("its objects are nested too deeply".into());
        }
        let source = self.source;
        Ok(match object {
            Object::Reference(id) => {
                let key = Key::Object(*id);
                if let Some(copy) = self.copies.get(&key) {
                    return Ok(Object::Reference(*copy));
                }
                let copy = target.reserve();
                self.remember(key, copy);
                let new = match source.stream(object) {
                    Some(stream) => NewObject::Stream(Stream {
                        dictionary: self.part_copy(
                            stream.dictionary,
                            &["Length"],
                            target,
                            depth + 1,
                        )?,
                        data: stream.data(),
                    }),
                    None => match source.object(*id) {
                        Object::Null => return Err("an object is missing".into()),
                        other => NewObject::Plain(self.copy(other, target, depth + 1)?),
                    },
                };
                self.new.objects.push((copy, new));
                Object::Reference(copy)
            }
            Object::Array(items) => {
                let items = items.iter().map(|item| self.copy(item, target, depth + 1));
                let items = Object::Array(items.collect::<Checked<_>>()?);
                self.limits(&items)?;
                items
            }
            Object::Dictionary(entries) => self.part_copy(entries, &[], target, depth + 1)?.into(),
            other => {
                self.limits(other)?;
                other.clone()
            }
        })
    }

    /// The known entries of a dictionary, without the ones that the caller
    /// sets.
    fn part_copy(
        &mut self,
        entries: &Dictionary,
        without: &[&str],
        target: &mut Writer,
        depth: usize,
    ) -> Checked<Dictionary> {
        only_known(entries, &known::PARTS, "an object")?;
        let mut copy = Dictionary::new();
        for (key, value) in entries.iter() {
            if known::has(known::PARTS[0], key) && !known::has(without, key) {
                copy.set(key, self.copy(value, target, depth + 1)?);
            }
        }
        Ok(copy)
    }
}

impl AnyFont {
    fn shows(&mut self, text: &[u8], first: impl FnMut(u8)) -> Checked<()> {
        match self {
            Self::File(font, Some(_)) => font.uses(text, first),
            Self::File(font, None) => font.shows(text),
            Self::Drawn(font) => {
                let missing = || Err("a letter is missing in its font".into());
                let mut codes = text.iter();
                codes.try_for_each(|code| font.letters.get(code).cloned().unwrap_or_else(missing))
            }
        }
    }
}

/// Adds the resources of one letter to those of the font. All letters use the
/// same names for the same things.
fn merge(resources: &mut Dictionary, new: Dictionary) {
    for (kind, entries) in new.iter() {
        let Object::Dictionary(entries) = entries else {
            continue;
        };
        let kind = String::from_utf8_lossy(kind);
        for (name, value) in entries.iter() {
            resources.inner(&kind).set(name, value.clone());
        }
    }
}

/// The content of a page can have several parts, and only all together follow
/// the grammar.
pub fn page_content(source: &PdfFile, page: &Dictionary) -> Checked<Vec<u8>> {
    let damaged = || String::from("its content cannot be read");
    let Some(contents) = page.get("Contents") else {
        return Ok(Vec::new());
    };
    let one = [contents.clone()];
    let parts = source.resolve(contents).as_array().unwrap_or(&one);
    let mut content = Vec::new();
    for part in parts {
        if *source.resolve(part) == Object::Null {
            continue;
        }
        let part = source.stream(part).ok_or_else(damaged)?;
        content.extend(part.decoded(LARGEST_CONTENT - content.len().min(LARGEST_CONTENT))?);
        content.push(b'\n');
    }
    Ok(content)
}

fn write_operation(content: &mut Vec<u8>, operands: &[Object], operator: &[u8]) {
    for operand in operands {
        write_object(content, operand);
        content.push(b' ');
    }
    content.extend(operator);
    content.push(b'\n');
}

/// Viewers do different things with a wrong number of operands.
fn check_operands(operation: &Operation<'_>) -> Checked<()> {
    let count = operation.operands.len();
    let is_right = match operation.operator {
        b"q" | b"Q" | b"h" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*"
        | b"n" | b"W" | b"W*" | b"BT" | b"ET" | b"T*" | b"EMC" => count == 0,
        b"w" | b"J" | b"j" | b"M" | b"i" | b"ri" | b"gs" | b"Tc" | b"Tw" | b"Tz" | b"TL"
        | b"Ts" | b"Tr" | b"Tj" | b"TJ" | b"'" | b"g" | b"G" | b"cs" | b"CS" | b"sh" | b"Do"
        | b"BMC" | b"MP" | b"BI" => count == 1,
        b"d" | b"m" | b"l" | b"Tf" | b"Td" | b"TD" | b"BDC" | b"DP" | b"d0" => count == 2,
        b"rg" | b"RG" | b"\"" => count == 3,
        b"v" | b"y" | b"re" | b"k" | b"K" => count == 4,
        b"cm" | b"c" | b"Tm" | b"d1" => count == 6,
        b"sc" | b"SC" | b"scn" | b"SCN" => (1..=32).contains(&count),
        // The operator itself is the problem, and its name is the reason.
        _ => true,
    };
    if is_right {
        Ok(())
    } else {
        Err(damaged_content())
    }
}

fn simple_operation(operation: &Operation<'_>, used: &mut Used) -> Checked<()> {
    let name = || match operation.operands.first() {
        Some(Object::Name(name)) => Ok(name.clone()),
        _ => Err(damaged_content()),
    };
    match operation.operator {
        b"cm" | b"w" | b"J" | b"j" | b"M" | b"d" | b"i" | b"m" | b"l" | b"c" | b"v" | b"y"
        | b"h" | b"re" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n"
        | b"W" | b"W*" | b"Tc" | b"Tw" | b"Tz" | b"TL" | b"Ts" | b"Tr" | b"Td" | b"TD" | b"Tm"
        | b"T*" | b"g" | b"G" | b"rg" | b"RG" | b"sc" | b"SC" => {
            // Only a line of dashes has a list, and none of them has a name.
            let has_list = operation.operator == b"d";
            let is_right = |(index, operand): (usize, &Object)| {
                let is_list = index == 0 && has_list;
                operand.as_number().is_some() != is_list && operand.as_array().is_some() == is_list
            };
            if !operation.operands.iter().enumerate().all(is_right) {
                return Err(damaged_content());
            }
        }
        b"ri" => intent(&Object::Name(name()?))?,
        b"k" | b"K" => used.has_cmyk = true,
        b"cs" | b"CS" => match name()?.as_slice() {
            b"DeviceGray" | b"DeviceRGB" | b"Pattern" => {}
            b"DeviceCMYK" => used.has_cmyk = true,
            name => _ = used.names.insert(("ColorSpace", name.to_vec())),
        },
        b"scn" | b"SCN" => {
            if let Some(Object::Name(name)) = operation.operands.last() {
                used.names.insert(("Pattern", name.clone()));
            }
        }
        b"sh" => _ = used.names.insert(("Shading", name()?)),
        b"gs" => _ = used.names.insert(("ExtGState", name()?)),
        b"Do" => _ = used.names.insert(("XObject", name()?)),
        other => {
            let other = plain(&String::from_utf8_lossy(other));
            return Err(format!("it uses the operator {other}"));
        }
    }
    Ok(())
}

/// A small picture in the content, as in fonts whose letters are pictures.
fn inner_picture(operation: &Operation<'_>, result: &mut Vec<u8>, used: &mut Used) -> Checked<()> {
    let damaged = || String::from("a picture in its content is damaged");
    let (Some(Object::Dictionary(entries)), Some(data)) =
        (operation.operands.first(), operation.picture)
    else {
        return Err(damaged());
    };
    only_known(entries, &known::INNER_IMAGE, "a picture in its content")?;
    let get = |short: &str, long: &str| entries.get(short).or_else(|| entries.get(long));
    let is_known = |filter: &Object| {
        let known: [&[u8]; 12] = [
            b"AHx",
            b"ASCIIHexDecode",
            b"A85",
            b"ASCII85Decode",
            b"Fl",
            b"FlateDecode",
            b"RL",
            b"RunLengthDecode",
            b"CCF",
            b"CCITTFaxDecode",
            b"DCT",
            b"DCTDecode",
        ];
        filter
            .as_name()
            .is_some_and(|filter| known.contains(&filter))
    };
    let has_known_filters = match get("F", "Filter") {
        Some(Object::Array(filters)) => filters.iter().all(is_known),
        Some(filter) => is_known(filter),
        None => true,
    };
    if !has_known_filters {
        return Err("a picture in its content is compressed in an unknown way".into());
    }
    let mut check_space = |space: &Object| match space.as_name() {
        Some(b"G" | b"DeviceGray" | b"RGB" | b"DeviceRGB") => Ok(()),
        Some(b"CMYK" | b"DeviceCMYK") => {
            used.has_cmyk = true;
            Ok(())
        }
        _ => Err(String::from("a picture in its content has unknown colors")),
    };
    match get("CS", "ColorSpace") {
        Some(Object::Array(palette)) => match palette.as_slice() {
            [
                Object::Name(kind),
                Object::Name(base),
                Object::Integer(_),
                Object::Text(_),
            ] if matches!(kind.as_slice(), b"I" | b"Indexed")
                && !matches!(base.as_slice(), b"CMYK" | b"DeviceCMYK") =>
            {
                check_space(&palette[1])?;
            }
            _ => return Err("a picture in its content has unknown colors".into()),
        },
        Some(space) => check_space(space)?,
        None => {}
    }
    if let Some(value) = entries.get("Intent") {
        intent(value)?;
    }
    let bits = get("BPC", "BitsPerComponent").map(Object::as_integer);
    if !matches!(bits, None | Some(Some(1 | 2 | 4 | 8))) {
        return Err(damaged());
    }
    result.extend(b"BI");
    for (key, value) in entries
        .iter()
        .filter(|(key, _)| known::has(known::INNER_IMAGE[0], key))
    {
        result.push(b'\n');
        write_object(result, &Object::Name(key.to_vec()));
        result.push(b' ');
        write_object(result, value);
    }
    result.extend(b"\nID ");
    result.extend(data);
    result.extend(b"\nEI\n");
    Ok(())
}

fn intent(name: &Object) -> Checked<()> {
    match name.as_name() {
        Some(b"RelativeColorimetric" | b"AbsoluteColorimetric" | b"Perceptual" | b"Saturation") => {
            Ok(())
        }
        _ => Err("it has an unknown rendering intent".into()),
    }
}
