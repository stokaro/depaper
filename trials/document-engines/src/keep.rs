//! Decides whether a page can go into a PDF/A file as it is, and copies it.
//!
//! The rule is strict: only what this file knows to be allowed is copied.
//! Everything else is an error with a reason, and the caller then uses a
//! picture of the page. So an unknown construct costs quality, but it never
//! makes an invalid file.

use std::collections::BTreeSet;
use std::collections::HashMap;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use crate::archive::Part;
use crate::fonts::{self, FontCheck};
use crate::syntax;

/// The entries of fonts, pictures, colors, shadings and functions that are
/// copied.
const KNOWN_ENTRIES: &[&str] = &[
    "Type",
    "Subtype",
    "Length",
    "Filter",
    "DecodeParms",
    // Compression
    "Predictor",
    "Colors",
    "BitsPerComponent",
    "Columns",
    "Rows",
    "K",
    "EndOfLine",
    "EndOfBlock",
    "EncodedByteAlign",
    "BlackIs1",
    "DamagedRowsBeforeError",
    "JBIG2Globals",
    "ColorTransform",
    // Pictures
    "Width",
    "Height",
    "ColorSpace",
    "Intent",
    "ImageMask",
    "Mask",
    "SMask",
    "Matte",
    "Decode",
    // Colors
    "N",
    "Range",
    "WhitePoint",
    "BlackPoint",
    "Gamma",
    "Matrix",
    // Shadings and functions
    "ShadingType",
    "Background",
    "BBox",
    "Domain",
    "Coords",
    "Function",
    "Extend",
    "BitsPerCoordinate",
    "BitsPerFlag",
    "VerticesPerRow",
    "FunctionType",
    "Size",
    "BitsPerSample",
    "Order",
    "Encode",
    "C0",
    "C1",
    "Functions",
    "Bounds",
    // Graphics states
    "LW",
    "LC",
    "LJ",
    "ML",
    "D",
    "FL",
    "SM",
    "SA",
    "OP",
    "op",
    "OPM",
    "AIS",
    "TK",
    "RI",
    "CA",
    "ca",
    "BM",
    // Fonts
    "BaseFont",
    "FirstChar",
    "LastChar",
    "Widths",
    "FontDescriptor",
    "Encoding",
    "ToUnicode",
    "DescendantFonts",
    "CIDSystemInfo",
    "Registry",
    "Ordering",
    "Supplement",
    "W",
    "DW",
    "CIDToGIDMap",
    "FontName",
    "FontFamily",
    "FontStretch",
    "FontWeight",
    "Flags",
    "FontBBox",
    "ItalicAngle",
    "Ascent",
    "Descent",
    "Leading",
    "CapHeight",
    "XHeight",
    "StemV",
    "StemH",
    "AvgWidth",
    "MaxWidth",
    "MissingWidth",
    "FontFile2",
    "Length1",
    "BaseEncoding",
    "Differences",
];

/// Entries of the same objects that are left out. They do not change how a page
/// looks. Any other entry is a reason for a picture.
const ENTRIES_WITHOUT_EFFECT: &[&str] = &[
    "AF",
    "Alternate",
    "Alternates",
    "AntiAlias",
    "CharSet",
    "CIDSet",
    "CMapName",
    "DL",
    "ID",
    "Interpolate",
    "Lang",
    "LastModified",
    "Length2",
    "Length3",
    "Measure",
    "Metadata",
    "Name",
    "PieceInfo",
    "PtData",
    "StructParent",
    "Style",
];

/// What a page, a picture and a form can have. The first list is used here or
/// copied. The second one has no influence on the look of the page. An entry
/// that is in neither list is a reason for a picture, so that nothing is left
/// out silently. Viewers ignore names with a private prefix.
const PAGE: [&[&str]; 2] = [
    &[
        "Type",
        "Parent",
        "Resources",
        "MediaBox",
        "CropBox",
        "Rotate",
        "Contents",
        "Annots",
        "Group",
    ],
    &[
        "ProcSet",
        "BleedBox",
        "TrimBox",
        "ArtBox",
        "BoxColorInfo",
        "LastModified",
        "Metadata",
        "PieceInfo",
        "StructParents",
        "Thumb",
        "B",
        "Tabs",
        "ID",
        "PZ",
        "Dur",
        "Trans",
        "AA",
        "PresSteps",
        "TemplateInstantiated",
        "SeparationInfo",
        "AF",
        "VP",
        "DPart",
    ],
];
const IMAGE: [&[&str]; 2] = [
    &[
        "Type",
        "Subtype",
        "Length",
        "Filter",
        "DecodeParms",
        "Width",
        "Height",
        "ColorSpace",
        "BitsPerComponent",
        "Intent",
        "ImageMask",
        "Mask",
        "SMask",
        "Matte",
        "Decode",
    ],
    &[
        "Name",
        "DL",
        "StructParent",
        "ID",
        "Metadata",
        "Interpolate",
        "Alternates",
        "AF",
        "Measure",
        "PtData",
        "LastModified",
        "PieceInfo",
    ],
];
const FORM: [&[&str]; 2] = [
    &[
        "Type",
        "Subtype",
        "Length",
        "Filter",
        "DecodeParms",
        "BBox",
        "Matrix",
        "Resources",
        "Group",
    ],
    &[
        "FormType",
        "Name",
        "DL",
        "Metadata",
        "PieceInfo",
        "LastModified",
        "StructParent",
        "StructParents",
        "AF",
        "Measure",
        "PtData",
    ],
];

type Reason = String;
type Checked<T> = std::result::Result<T, Reason>;

/// Limits against files that are built to cost time or memory.
const DEEPEST_FORM: usize = 8;
const LARGEST_CONTENT: usize = 64 << 20;
/// PDF/A allows 28 nested states. One is used for the page itself.
const DEEPEST_STATE: usize = 27;

pub struct Keeper<'a> {
    source: &'a Document,
    part: Part,
    copies: HashMap<ObjectId, ObjectId>,
    fonts: HashMap<ObjectId, FontCheck>,
    cmyk: Option<ObjectId>,
}

pub struct KeptPage {
    pub content: Vec<u8>,
    pub resources: Dictionary,
    /// How transparent parts are mixed.
    pub group: Option<Dictionary>,
    /// The page had invisible text, which is not copied.
    pub had_invisible_text: bool,
}

/// The parts of a resource dictionary that a content stream really uses.
#[derive(Default)]
struct Used {
    names: BTreeSet<(&'static str, Vec<u8>)>,
    cmyk: bool,
    invisible_text: bool,
}

impl<'a> Keeper<'a> {
    pub fn new(source: &'a Document, part: Part) -> Self {
        Self {
            source,
            part,
            copies: HashMap::new(),
            fonts: HashMap::new(),
            cmyk: None,
        }
    }

    pub fn page(&mut self, page: ObjectId, target: &mut Document) -> Checked<KeptPage> {
        let entries = self
            .source
            .get_dictionary(page)
            .map_err(|_| "a page is damaged")?;
        only_known(entries, &PAGE, "a page")?;
        let content = self
            .source
            .get_page_content_with_limit(page, LARGEST_CONTENT)
            .map_err(|_| "its content cannot be read")?;
        let resources = match inherited(self.source, page, b"Resources") {
            Some(object) => self.dictionary(object)?.clone(),
            None => Dictionary::new(),
        };
        let mut invisible = false;
        let (content, resources) = self.content(&content, &resources, target, 0, &mut invisible)?;
        let group = match entries.get(b"Group") {
            Ok(group) if self.part.allows_transparency() => Some(self.group(group, target)?),
            _ => None,
        };
        Ok(KeptPage {
            content,
            resources,
            group,
            had_invisible_text: invisible,
        })
    }

    fn resolve<'b>(&self, object: &'b Object) -> Checked<&'b Object>
    where
        'a: 'b,
    {
        let resolved = self.source.dereference(object);
        resolved
            .map(|(_, object)| object)
            .map_err(|_| "an object is missing".into())
    }

    fn dictionary<'b>(&self, object: &'b Object) -> Checked<&'b Dictionary>
    where
        'a: 'b,
    {
        let object = self.resolve(object)?;
        object
            .as_dict()
            .map_err(|_| "an object has the wrong type".into())
    }

    /// Checks a content stream and returns it with the resources that it uses.
    fn content(
        &mut self,
        data: &[u8],
        resources: &Dictionary,
        target: &mut Document,
        depth: usize,
        invisible: &mut bool,
    ) -> Checked<(Vec<u8>, Dictionary)> {
        if depth > DEEPEST_FORM {
            return Err("its forms are nested too deeply".into());
        }
        let complete = syntax::operations(data)?;
        let content = Content::decode(data).map_err(|_| "its content is damaged")?;
        if content.operations.len() != complete {
            return Err("its content has an error".into());
        }
        let mut used = Used::default();
        let mut kept = Vec::with_capacity(content.operations.len());
        let mut state = TextState::default();
        let mut saved = Vec::new();
        // For each open mark: whether it is copied.
        let mut marks = Vec::new();
        for mut operation in content.operations {
            for operand in &operation.operands {
                self.limits(operand)?;
            }
            match operation.operator.as_str() {
                "q" => {
                    saved.push(state.clone());
                    if saved.len() + depth > DEEPEST_STATE {
                        return Err("its graphics states are nested too deeply".into());
                    }
                }
                "Q" => state = saved.pop().ok_or("its graphics states are not balanced")?,
                "BDC" | "BMC" => {
                    let text = self.spoken_text(&operation, resources)?;
                    let text = text.filter(|_| state.mode != 3);
                    marks.push(text.is_some());
                    match text {
                        Some(text) => operation.operands = vec!["Span".into(), text.into()],
                        None => continue,
                    }
                }
                "EMC" => {
                    if !marks.pop().ok_or("its marks are not balanced")? {
                        continue;
                    }
                }
                // These marks belong to a structure that is not copied.
                "MP" | "DP" => continue,
                _ => self.operation(&operation, resources, &mut used, &mut state)?,
            }
            if state.hidden_now {
                // The next line begins also when its text is not copied.
                state.hidden_now = false;
                let operands = std::mem::take(&mut operation.operands);
                if operation.operator == "\"" {
                    let mut operands = operands.into_iter();
                    for spacing in ["Tw", "Tc"] {
                        let value = operands.next().ok_or("its content is damaged")?;
                        kept.push(Operation::new(spacing, vec![value]));
                    }
                }
                if matches!(operation.operator.as_str(), "'" | "\"") {
                    kept.push(Operation::new("T*", vec![]));
                }
                continue;
            }
            kept.push(operation);
        }
        if !saved.is_empty() {
            return Err("its graphics states are not balanced".into());
        }
        if !marks.is_empty() {
            return Err("its marks are not balanced".into());
        }
        // A font that only invisible text used is not copied.
        kept.retain(|operation| {
            let font = operation
                .operands
                .first()
                .and_then(|name| name.as_name().ok());
            operation.operator != "Tf"
                || font.is_some_and(|name| used.names.contains(&("Font", name.to_vec())))
        });
        *invisible |= used.invisible_text;
        let content = Content { operations: kept }
            .encode()
            .map_err(|error| error.to_string())?;
        let resources = self.resources(resources, &used, target, depth, invisible)?;
        Ok((content, resources))
    }

    fn operation(
        &mut self,
        operation: &Operation,
        resources: &Dictionary,
        used: &mut Used,
        state: &mut TextState,
    ) -> Checked<()> {
        let operands = &operation.operands;
        let name = |index: usize| -> Checked<Vec<u8>> {
            let name = operands
                .get(index)
                .and_then(|operand| operand.as_name().ok());
            name.map(<[u8]>::to_vec)
                .ok_or_else(|| "its content is damaged".into())
        };
        match operation.operator.as_str() {
            "cm" | "w" | "J" | "j" | "M" | "d" | "i" | "m" | "l" | "c" | "v" | "y" | "h" | "re"
            | "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" | "W" | "W*" | "ET"
            | "Tc" | "Tw" | "Tz" | "TL" | "Ts" | "g" | "G" | "rg" | "RG" | "sc" | "SC" => {}
            "BT" | "Td" | "TD" | "Tm" | "T*" => state.moved_by_hidden_text = false,
            "ri" => intent(&name(0)?)?,
            "k" | "K" => used.cmyk = true,
            "cs" | "CS" => match name(0)?.as_slice() {
                b"DeviceGray" | b"DeviceRGB" | b"Pattern" => {}
                b"DeviceCMYK" => used.cmyk = true,
                name => _ = used.names.insert(("ColorSpace", name.to_vec())),
            },
            "scn" | "SCN" => {
                if let Some(Object::Name(name)) = operands.last() {
                    used.names.insert(("Pattern", name.clone()));
                }
            }
            "sh" => _ = used.names.insert(("Shading", name(0)?)),
            "gs" => _ = used.names.insert(("ExtGState", name(0)?)),
            "Do" => _ = used.names.insert(("XObject", name(0)?)),
            "Tf" => {
                let name = name(0)?;
                let fonts =
                    self.dictionary(resources.get(b"Font").map_err(|_| "it has no fonts")?)?;
                let font = fonts.get(&name).and_then(Object::as_reference);
                state.font = Some((name, font.map_err(|_| "a font is missing")?));
            }
            "Tr" => {
                state.mode = operands
                    .first()
                    .and_then(|mode| mode.as_i64().ok())
                    .unwrap_or(0)
            }
            "Tj" | "'" | "\"" | "TJ" if state.mode == 3 => {
                used.invisible_text = true;
                state.hidden_now = true;
                state.moved_by_hidden_text = true;
            }
            "Tj" | "'" | "\"" => {
                if operation.operator != "Tj" {
                    state.moved_by_hidden_text = false;
                }
                let text = operands.last().and_then(|text| text.as_str().ok());
                self.text(text.ok_or("its content is damaged")?, state, used)?;
            }
            "TJ" => {
                let pieces = operands.first().and_then(|pieces| pieces.as_array().ok());
                for piece in pieces.ok_or("its content is damaged")? {
                    if let Ok(text) = piece.as_str() {
                        self.text(text, state, used)?;
                    }
                }
            }
            other => return Err(format!("it uses the operator {other}")),
        }
        Ok(())
    }

    fn text(&mut self, text: &[u8], state: &TextState, used: &mut Used) -> Checked<()> {
        if state.moved_by_hidden_text {
            return Err("the place of its text depends on invisible text".into());
        }
        let (name, id) = state.font.as_ref().ok_or("it has text without a font")?;
        if !self.fonts.contains_key(id) {
            let check = FontCheck::new(self.source, *id);
            self.fonts.insert(*id, check);
        }
        self.fonts
            .get_mut(id)
            .ok_or("a font is missing")?
            .shows(text)?;
        used.names.insert(("Font", name.clone()));
        Ok(())
    }

    fn resources(
        &mut self,
        resources: &Dictionary,
        used: &Used,
        target: &mut Document,
        depth: usize,
        invisible: &mut bool,
    ) -> Checked<Dictionary> {
        let mut result = Dictionary::new();
        let mut cmyk = used.cmyk;
        for (kind, name) in &used.names {
            let entries = self.dictionary(
                resources
                    .get(kind.as_bytes())
                    .map_err(|_| "a resource is missing")?,
            )?;
            let entry = entries.get(name).map_err(|_| "a resource is missing")?;
            self.limits(&Object::Name(name.clone()))?;
            let copy = match *kind {
                "Font" => {
                    let copy = self.copy(entry, target)?;
                    if self.part == Part::One {
                        fonts::list_characters(target, &copy).ok_or("a font is damaged")?;
                    }
                    copy
                }
                "ColorSpace" => {
                    self.color_space(entry, &mut cmyk)?;
                    self.copy(entry, target)?
                }
                "ExtGState" => {
                    self.graphics_state(entry)?;
                    self.copy(entry, target)?
                }
                "XObject" => {
                    self.x_object(entry, resources, target, depth, &mut cmyk, invisible)?
                }
                "Shading" => {
                    let shading = self.resolve(entry)?;
                    let dictionary = shading
                        .as_dict()
                        .or_else(|_| shading.as_stream().map(|s| &s.dict));
                    let dictionary = dictionary.map_err(|_| "a shading is damaged")?;
                    self.color_space(
                        dictionary
                            .get(b"ColorSpace")
                            .map_err(|_| "a shading is damaged")?,
                        &mut cmyk,
                    )?;
                    self.copy(entry, target)?
                }
                _ => return Err("it uses a pattern".into()),
            };
            if !result.has(kind.as_bytes()) {
                result.set(*kind, Dictionary::new());
            }
            let entries = result
                .get_mut(kind.as_bytes())
                .and_then(Object::as_dict_mut);
            entries
                .map_err(|error| error.to_string())?
                .set(name.clone(), copy);
        }
        // A page can say what its simple colors mean.
        if let Ok(spaces) = resources.get(b"ColorSpace") {
            let spaces = self.dictionary(spaces)?.clone();
            for name in ["DefaultGray", "DefaultRGB", "DefaultCMYK"] {
                let Ok(space) = spaces.get(name.as_bytes()) else {
                    continue;
                };
                if self.resolve(space)?.as_name().is_ok() {
                    continue;
                }
                self.color_space(space, &mut false)?;
                if !result.has(b"ColorSpace") {
                    result.set("ColorSpace", Dictionary::new());
                }
                let copy = self.copy(space, target)?;
                let spaces = result.get_mut(b"ColorSpace").and_then(Object::as_dict_mut);
                spaces.map_err(|error| error.to_string())?.set(name, copy);
                cmyk &= name != "DefaultCMYK";
            }
        }
        if cmyk {
            // The colors stay as they are, and the profile says what they mean.
            let profile = self.cmyk_profile(target);
            if !result.has(b"ColorSpace") {
                result.set("ColorSpace", Dictionary::new());
            }
            let spaces = result.get_mut(b"ColorSpace").and_then(Object::as_dict_mut);
            spaces.map_err(|error| error.to_string())?.set(
                "DefaultCMYK",
                vec![Object::from("ICCBased"), profile.into()],
            );
        }
        Ok(result)
    }

    fn cmyk_profile(&mut self, target: &mut Document) -> ObjectId {
        *self.cmyk.get_or_insert_with(|| {
            let mut dictionary = Dictionary::new();
            dictionary.set("N", 4);
            let data = include_bytes!("../profiles/CGATS001Compat-v2-micro.icc");
            target.add_object(Stream::new(dictionary, data.to_vec()))
        })
    }

    fn x_object(
        &mut self,
        object: &Object,
        outer: &Dictionary,
        target: &mut Document,
        depth: usize,
        cmyk: &mut bool,
        invisible: &mut bool,
    ) -> Checked<Object> {
        let stream = self
            .resolve(object)?
            .as_stream()
            .map_err(|_| "a drawing is damaged")?;
        match stream.dict.get(b"Subtype").and_then(Object::as_name) {
            Ok(b"Image") => {
                only_known(&stream.dict, &IMAGE, "a picture")?;
                self.image(stream, cmyk)?;
                self.copy(object, target)
            }
            Ok(b"Form") => {
                let form = stream.clone();
                only_known(&form.dict, &FORM, "a drawing")?;
                let data = form
                    .decompressed_content_with_limit(LARGEST_CONTENT)
                    .map_err(|_| "a form is damaged")?;
                let resources = match form.dict.get(b"Resources") {
                    Ok(resources) => self.dictionary(resources)?.clone(),
                    // An old way to say that it uses those of its page.
                    Err(_) => outer.clone(),
                };
                let (data, resources) =
                    self.content(&data, &resources, target, depth + 1, invisible)?;
                let mut dictionary = Dictionary::new();
                dictionary.set("Type", "XObject");
                dictionary.set("Subtype", "Form");
                for key in ["BBox", "Matrix"] {
                    if let Ok(value) = form.dict.get(key.as_bytes()) {
                        dictionary.set(key, self.copy(value, target)?);
                    }
                }
                if let (Ok(group), true) =
                    (form.dict.get(b"Group"), self.part.allows_transparency())
                {
                    dictionary.set("Group", self.group(group, target)?);
                }
                dictionary.set("Resources", resources);
                Ok(target.add_object(Stream::new(dictionary, data)).into())
            }
            _ => Err("a drawing is damaged".into()),
        }
    }

    fn group(&mut self, group: &Object, target: &mut Document) -> Checked<Dictionary> {
        let group = self.dictionary(group)?.clone();
        let mut copy = Dictionary::new();
        copy.set("S", "Transparency");
        if let Ok(space) = group.get(b"CS") {
            let mut cmyk = false;
            self.color_space(space, &mut cmyk)?;
            let space = if cmyk {
                Object::Array(vec!["ICCBased".into(), self.cmyk_profile(target).into()])
            } else {
                self.copy(space, target)?
            };
            copy.set("CS", space);
        }
        for flag in ["I", "K"] {
            if let Ok(value) = group.get(flag.as_bytes()).and_then(Object::as_bool) {
                copy.set(flag, value);
            }
        }
        Ok(copy)
    }

    /// The text that a mark gives for reading and searching, instead of the
    /// letters that are drawn. All other marks belong to a structure that is
    /// not copied.
    fn spoken_text(&self, mark: &Operation, resources: &Dictionary) -> Checked<Option<Dictionary>> {
        let is_layer = |tag: &Object| tag.as_name().is_ok_and(|name| name == b"OC");
        if mark.operands.first().is_some_and(is_layer) {
            return Err("it has layers that can be switched off".into());
        }
        let entries = match mark.operands.get(1) {
            Some(Object::Dictionary(entries)) => entries,
            Some(Object::Name(name)) => {
                let lists = resources.get(b"Properties");
                let lists = self.dictionary(lists.map_err(|_| "a mark is damaged")?)?;
                self.dictionary(lists.get(name).map_err(|_| "a mark is damaged")?)?
            }
            _ => return Ok(None),
        };
        let Ok(text) = entries.get(b"ActualText") else {
            return Ok(None);
        };
        let text = self.resolve(text)?.clone();
        self.limits(&text)?;
        let mut copy = Dictionary::new();
        copy.set("ActualText", text);
        Ok(Some(copy))
    }

    fn image(&self, image: &Stream, cmyk: &mut bool) -> Checked<()> {
        for filter in image.filters().unwrap_or_default() {
            match filter {
                b"FlateDecode" | b"DCTDecode" | b"CCITTFaxDecode" | b"JBIG2Decode"
                | b"RunLengthDecode" => {}
                other => {
                    let other = String::from_utf8_lossy(other).into_owned();
                    return Err(format!("it has a picture with {other}"));
                }
            }
        }
        if let Ok(value) = image.dict.get(b"Intent").and_then(Object::as_name) {
            intent(value)?;
        }
        if let Ok(mask) = image.dict.get(b"SMask") {
            if !self.part.allows_transparency() {
                return Err("it is transparent, which PDF/A-1 does not allow".into());
            }
            let mask = self
                .resolve(mask)?
                .as_stream()
                .map_err(|_| "a picture is damaged")?;
            self.image(mask, cmyk)?;
        }
        if let Ok(Object::Reference(mask)) = image.dict.get(b"Mask") {
            let mask = self.source.get_object(*mask).and_then(Object::as_stream);
            self.image(mask.map_err(|_| "a picture is damaged")?, cmyk)?;
        }
        match image.dict.get(b"ColorSpace") {
            Ok(space) => self.color_space(space, cmyk),
            Err(_) => Ok(()),
        }
    }

    fn color_space(&self, space: &Object, cmyk: &mut bool) -> Checked<()> {
        let damaged = || Reason::from("a color space is damaged");
        let space = self.resolve(space)?;
        if let Ok(name) = space.as_name() {
            return match name {
                b"DeviceGray" | b"DeviceRGB" | b"Pattern" => Ok(()),
                b"DeviceCMYK" => {
                    *cmyk = true;
                    Ok(())
                }
                _ => Err(damaged()),
            };
        }
        let parts = space.as_array().map_err(|_| damaged())?;
        let kind = parts
            .first()
            .and_then(|kind| kind.as_name().ok())
            .ok_or_else(damaged)?;
        match kind {
            b"CalGray" | b"CalRGB" | b"Lab" => Ok(()),
            b"ICCBased" => {
                let profile = self.resolve(parts.get(1).ok_or_else(damaged)?)?;
                self.profile(profile.as_stream().map_err(|_| damaged())?)
            }
            b"Indexed" => {
                let base = self.resolve(parts.get(1).ok_or_else(damaged)?)?;
                if base.as_name().is_ok_and(|name| name == b"DeviceCMYK") {
                    return Err("it has a palette with CMYK colors".into());
                }
                self.color_space(base, cmyk)
            }
            other => {
                let other = String::from_utf8_lossy(other).into_owned();
                Err(format!("it uses the color space {other}"))
            }
        }
    }

    /// The head of an ICC profile: its version, class and color space.
    fn profile(&self, profile: &Stream) -> Checked<()> {
        let data = profile
            .get_plain_content()
            .map_err(|_| "a color profile is damaged")?;
        let head = data.get(..128).ok_or("a color profile is damaged")?;
        let newest = if self.part == Part::One { 2 } else { 4 };
        let class = [b"scnr", b"mntr", b"prtr", b"spac"]
            .iter()
            .any(|class| **class == head[12..16]);
        let channels = profile.dict.get(b"N").and_then(Object::as_i64).unwrap_or(0);
        let space: &[u8] = match channels {
            1 => b"GRAY",
            3 => b"RGB ",
            4 => b"CMYK",
            _ => return Err("a color profile is damaged".into()),
        };
        if &head[36..40] != b"acsp" || head[8] > newest || !class || &head[16..20] != space {
            return Err("it has a color profile that PDF/A does not allow".into());
        }
        Ok(())
    }

    fn graphics_state(&self, state: &Object) -> Checked<()> {
        for (key, value) in self.dictionary(state)?.iter() {
            let transparent = || Reason::from("it is transparent, which PDF/A-1 does not allow");
            match key.as_slice() {
                b"Type" | b"LW" | b"LC" | b"LJ" | b"ML" | b"D" | b"FL" | b"SM" | b"SA" | b"OP"
                | b"op" | b"AIS" | b"TK" => {}
                b"OPM" if value.as_i64().is_ok_and(|mode| mode == 0) => {}
                b"RI" => intent(value.as_name().unwrap_or_default())?,
                b"SMask" if value.as_name().is_ok_and(|name| name == b"None") => {}
                b"CA" | b"ca" => {
                    let opaque = value.as_float().is_ok_and(|alpha| alpha >= 1.0);
                    if !opaque && !self.part.allows_transparency() {
                        return Err(transparent());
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
                    let mode = value.as_name().unwrap_or_default();
                    let allowed = if self.part.allows_transparency() {
                        &MODES[..]
                    } else {
                        &MODES[..2]
                    };
                    if !allowed.contains(&mode) {
                        return Err(transparent());
                    }
                }
                other => {
                    let other = String::from_utf8_lossy(other).into_owned();
                    return Err(format!("it uses the graphics setting {other}"));
                }
            }
        }
        Ok(())
    }

    /// PDF/A has limits for the size of values, so that each reader can use
    /// them. The limits of PDF/A-1 are narrower.
    fn limits(&self, object: &Object) -> Checked<()> {
        let first = self.part == Part::One;
        let inside = match object {
            Object::Integer(value) => i32::try_from(*value).is_ok(),
            Object::Real(value) => {
                let largest = if first { 32767.0 } else { 3.403e38 };
                *value == 0.0 || (1.175e-38..=largest).contains(&value.abs())
            }
            Object::String(text, _) => text.len() <= 32767,
            Object::Name(name) => is_allowed_name(name),
            Object::Array(items) => {
                for item in items {
                    self.limits(item)?;
                }
                !first || items.len() <= 8191
            }
            Object::Dictionary(entries) => {
                for (key, value) in entries {
                    self.limits(&Object::Name(key.clone()))?;
                    self.limits(value)?;
                }
                !first || entries.len() <= 4095
            }
            _ => true,
        };
        if inside {
            Ok(())
        } else {
            Err("it has a value that is too large or too small".into())
        }
    }

    /// Copies an object with everything that it refers to.
    fn copy(&mut self, object: &Object, target: &mut Document) -> Checked<Object> {
        Ok(match object {
            Object::Reference(id) => {
                if let Some(copy) = self.copies.get(id) {
                    return Ok((*copy).into());
                }
                let new = target.new_object_id();
                self.copies.insert(*id, new);
                let source = self
                    .source
                    .get_object(*id)
                    .map_err(|_| "an object is missing")?;
                let copy = self.copy(source, target).inspect_err(|_| {
                    self.copies.remove(id);
                });
                target.set_object(new, copy?);
                new.into()
            }
            Object::Array(items) => {
                let items: Checked<Vec<_>> =
                    items.iter().map(|item| self.copy(item, target)).collect();
                Object::Array(items?)
            }
            Object::Dictionary(dictionary) => self.copy_dictionary(dictionary, target)?.into(),
            Object::Stream(stream) => {
                let mut copy = stream.clone();
                if copy.dict.has(b"F") {
                    return Err("it refers to another file".into());
                }
                copy.dict = self.copy_dictionary(&stream.dict, target)?;
                copy.into()
            }
            other => {
                self.limits(other)?;
                other.clone()
            }
        })
    }

    fn copy_dictionary(
        &mut self,
        dictionary: &Dictionary,
        target: &mut Document,
    ) -> Checked<Dictionary> {
        let mut copy = Dictionary::new();
        for (key, value) in dictionary {
            if KNOWN_ENTRIES.iter().any(|known| known.as_bytes() == key) {
                copy.set(key.clone(), self.copy(value, target)?);
            }
        }
        only_known(
            dictionary,
            &[KNOWN_ENTRIES, ENTRIES_WITHOUT_EFFECT],
            "an object",
        )?;
        Ok(copy)
    }
}

#[derive(Clone, Default)]
struct TextState {
    font: Option<(Vec<u8>, ObjectId)>,
    mode: i64,
    /// The current operation shows invisible text.
    hidden_now: bool,
    /// Text that comes next would stand at another place without it.
    moved_by_hidden_text: bool,
}

fn only_known(entries: &Dictionary, known: &[&[&str]; 2], what: &str) -> Checked<()> {
    for (key, _) in entries {
        let is_private = key.iter().any(|byte| b".:_".contains(byte));
        let is_known = |list: &&[&str]| list.iter().any(|name| name.as_bytes() == key);
        if !is_private && !known.iter().any(is_known) {
            let key = String::from_utf8_lossy(key);
            return Err(format!("{what} has the entry {key}"));
        }
    }
    Ok(())
}

fn is_allowed_name(name: &[u8]) -> bool {
    name.len() <= 127 && std::str::from_utf8(name).is_ok()
}

fn intent(name: &[u8]) -> Checked<()> {
    match name {
        b"RelativeColorimetric" | b"AbsoluteColorimetric" | b"Perceptual" | b"Saturation" => Ok(()),
        _ => Err("it has an unknown rendering intent".into()),
    }
}

/// An entry of a page that can also stand in the tree above it.
pub fn inherited<'a>(document: &'a Document, page: ObjectId, key: &[u8]) -> Option<&'a Object> {
    let mut node = document.get_dictionary(page).ok()?;
    for _ in 0..64 {
        if let Ok(value) = node.get(key) {
            return document.dereference(value).ok().map(|(_, value)| value);
        }
        let parent = node.get(b"Parent").and_then(Object::as_reference).ok()?;
        node = document.get_dictionary(parent).ok()?;
    }
    None
}
