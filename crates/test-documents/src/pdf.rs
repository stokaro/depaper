//! PDF files with real text, with scans, and with both.

mod links;
mod named;
mod odd;
mod properties;
mod tagged;

use std::collections::VecDeque;

use ab_glyph::Font;
use fax::encoder::Encoder;
use fax::{Color, VecWriter};
use pdf_writer::types::{
    ActionType, AnnotationFlags, AnnotationType, CidFontType, FieldType, FontFlags, SystemInfo,
    TextRenderingMode, UnicodeCmap,
};
use pdf_writer::writers::{Action, WMode};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use subsetter::GlyphRemapper;

pub use self::properties::{BROKEN_PROPERTIES, PROPERTIES};
use crate::images::jpeg;
use crate::raster::Picture;
use crate::sheet::{Run, Sheet, Typeface, Word, width_of};

pub(crate) use self::links::Information;
pub(crate) use self::named::Naming;
pub(crate) use self::tagged::Photo;

const TYPEFACES: [Typeface; 2] = [Typeface::Sans, Typeface::Serif];

/// How a page writes its text.
#[derive(Clone, Copy)]
pub(crate) enum Style {
    Embedded,
    /// Helvetica and Times by name, without a font in the file.
    BaseFonts,
    /// Embedded fonts, and the colors of a printing press.
    Cmyk,
}

#[derive(Clone, Copy)]
pub(crate) enum Compression {
    Jpeg,
    /// CCITT group 4, for pictures in black and white.
    Fax,
}

struct EmbeddedFont {
    typeface: Typeface,
    id: Ref,
    glyphs: GlyphRemapper,
    /// For each glyph of the subset: its letter and its width.
    letters: Vec<(char, f32)>,
}

/// What a page needs apart from its content.
#[derive(Default)]
struct Parts {
    crop: Option<Rect>,
    rotation: i32,
    pictures: Vec<(&'static str, Ref)>,
    /// Fonts that are not in the file.
    named: Vec<(&'static str, Ref)>,
    transparency: Option<Ref>,
    annotations: Vec<Ref>,
    /// The length of a unit in points.
    unit: Option<f32>,
    /// The size stands in the list of pages.
    has_no_size: bool,
    has_exchanged_colors: bool,
    pattern: Option<Ref>,
    /// The layer that is on, and the one that is off.
    layers: Option<[Ref; 2]>,
}

pub(crate) struct File {
    pdf: Pdf,
    title: &'static str,
    last_id: i32,
    catalog: Ref,
    tree: Ref,
    pages: Vec<Ref>,
    embedded: Vec<EmbeddedFont>,
    base_fonts: [Ref; 2],
    fields: Vec<Ref>,
    bookmark: Option<&'static str>,
    script_and_attachment: bool,
    /// The size of the pages that have none of their own.
    common_size: Option<Rect>,
    layers: Option<[Ref; 2]>,
    /// The names of pages that a list at the start already has.
    reserved: VecDeque<Ref>,
    /// More entries of the catalog, and the object of each.
    entries: Vec<(&'static [u8], Ref)>,
    is_tagged: bool,
    /// Some programs write the direction of the lines also into the table with
    /// the letters of a font.
    pub names_direction: bool,
    language: Option<&'static str>,
    pub information: Option<Information>,
}

impl File {
    pub fn new(title: &'static str) -> Self {
        let mut last_id = 0;
        let mut id = || {
            last_id += 1;
            Ref::new(last_id)
        };
        let (catalog, tree, base_fonts) = (id(), id(), [id(), id()]);
        let embedded = TYPEFACES.map(|typeface| EmbeddedFont {
            typeface,
            id: id(),
            glyphs: GlyphRemapper::new(),
            letters: vec![('\0', 0.0)],
        });
        Self {
            pdf: Pdf::new(),
            title,
            last_id,
            catalog,
            tree,
            pages: Vec::new(),
            embedded: embedded.into(),
            base_fonts,
            fields: Vec::new(),
            bookmark: None,
            script_and_attachment: false,
            common_size: None,
            layers: None,
            reserved: VecDeque::new(),
            entries: Vec::new(),
            is_tagged: false,
            names_direction: false,
            language: None,
            information: None,
        }
    }

    fn id(&mut self) -> Ref {
        self.last_id += 1;
        Ref::new(self.last_id)
    }

    /// Adds a page with real text.
    pub fn text_page(&mut self, sheet: &Sheet, style: Style) {
        let mut content = Content::new();
        self.draw(&mut content, sheet, style);
        self.page(area(sheet), content, Parts::default());
    }

    /// Adds a page that shows only a picture.
    pub fn scanned_page(&mut self, picture: &Picture, compression: Compression) {
        self.scan(picture, compression, None);
    }

    /// Adds a scan with invisible text over it, as a scanner with text
    /// recognition writes it. The font of the text is not embedded.
    pub fn recognized_page(&mut self, picture: &Picture, sheet: &Sheet) {
        self.scan(picture, Compression::Jpeg, Some(sheet));
    }

    /// Adds a page with a line of visible text, a picture below `top`, and the
    /// invisible text of an earlier recognition over the picture.
    pub fn partly_scanned_page(
        &mut self,
        visible: &Sheet,
        picture: &Picture,
        top: f32,
        recognized: &Sheet,
    ) {
        let image = self.scan_object(picture, Compression::Jpeg);
        let (width, height) = picture.size_in_points();
        let above = visible.height - top;
        let mut content = Content::new();
        self.draw(&mut content, visible, Style::Embedded);
        show_picture(
            &mut content,
            "Scan",
            Rect::new(0.0, above - height, width, above),
        );
        content.set_text_rendering_mode(TextRenderingMode::Invisible);
        self.draw_text(&mut content, recognized, Style::BaseFonts);
        let parts = Parts {
            pictures: vec![("Scan", image)],
            ..Parts::default()
        };
        self.page(area(visible), content, parts);
    }

    fn scan(&mut self, picture: &Picture, compression: Compression, text: Option<&Sheet>) {
        let image = self.scan_object(picture, compression);
        let (width, height) = picture.size_in_points();
        let mut content = Content::new();
        show_picture(&mut content, "Scan", Rect::new(0.0, 0.0, width, height));
        if let Some(sheet) = text {
            content.set_text_rendering_mode(TextRenderingMode::Invisible);
            self.draw_text(&mut content, sheet, Style::BaseFonts);
        }
        let parts = Parts {
            pictures: vec![("Scan", image)],
            ..Parts::default()
        };
        self.page(Rect::new(0.0, 0.0, width, height), content, parts);
    }

    /// Writes the picture without a page that shows it.
    fn scan_object(&mut self, picture: &Picture, compression: Compression) -> Ref {
        let image = self.id();
        let data = match compression {
            Compression::Jpeg => jpeg(picture),
            Compression::Fax => fax(picture),
        };
        let mut writer = self.pdf.image_xobject(image, &data);
        writer.width(picture.width as i32);
        writer.height(picture.height as i32);
        writer.color_space().device_gray();
        match compression {
            Compression::Jpeg => {
                writer.filter(Filter::DctDecode);
                writer.bits_per_component(8);
            }
            Compression::Fax => {
                writer.filter(Filter::CcittFaxDecode);
                writer.bits_per_component(1);
                writer
                    .decode_parms()
                    .k(-1)
                    .columns(picture.width as i32)
                    .rows(picture.height as i32);
            }
        }
        writer.finish();
        image
    }

    /// Adds a page that is stored on its side and has a mark to turn it.
    pub fn turned_page(&mut self, sheet: &Sheet) {
        let mut content = Content::new();
        content.transform([0.0, 1.0, -1.0, 0.0, sheet.height, 0.0]);
        self.draw(&mut content, sheet, Style::Embedded);
        let parts = Parts {
            rotation: 90,
            ..Parts::default()
        };
        self.page(
            Rect::new(0.0, 0.0, sheet.height, sheet.width),
            content,
            parts,
        );
    }

    /// Adds a page with a border that viewers cut off.
    pub fn cropped_page(&mut self, sheet: &Sheet, border: f32) {
        let mut content = Content::new();
        content.set_fill_rgb(0.9, 0.2, 0.2);
        content.rect(0.0, 0.0, border / 2.0, border / 2.0);
        content.fill_nonzero();
        content.transform([1.0, 0.0, 0.0, 1.0, border, border]);
        self.draw(&mut content, sheet, Style::Embedded);
        let (right, top) = (sheet.width + border, sheet.height + border);
        let parts = Parts {
            crop: Some(Rect::new(border, border, right, top)),
            ..Parts::default()
        };
        self.page(
            Rect::new(0.0, 0.0, right + border, top + border),
            content,
            parts,
        );
    }

    /// Adds a page with a half transparent bar over its text.
    pub fn transparent_page(&mut self, sheet: &Sheet) {
        let state = self.id();
        self.pdf.ext_graphics(state).non_stroking_alpha(0.5);
        let mut content = Content::new();
        self.draw(&mut content, sheet, Style::Embedded);
        content.set_parameters(Name(b"Half"));
        content.set_fill_rgb(1.0, 0.85, 0.1);
        content.rect(60.0, sheet.height - 260.0, 300.0, 60.0);
        content.fill_nonzero();
        let parts = Parts {
            transparency: Some(state),
            ..Parts::default()
        };
        self.page(area(sheet), content, parts);
    }

    /// Adds a page with text and a picture in the colors of a printing press.
    pub fn cmyk_page(&mut self, sheet: &Sheet) {
        const SIDE: i32 = 64;
        let image = self.id();
        let pixels: Vec<u8> = (0..SIDE * SIDE)
            .flat_map(|at| [(at % SIDE * 4) as u8, (at / SIDE * 4) as u8, 40, 0])
            .collect();
        let mut writer = self.pdf.image_xobject(image, &pixels);
        writer.width(SIDE).height(SIDE).bits_per_component(8);
        writer.color_space().device_cmyk();
        writer.finish();
        let mut content = Content::new();
        self.draw(&mut content, sheet, Style::Cmyk);
        show_picture(&mut content, "Press", Rect::new(60.0, 60.0, 150.0, 150.0));
        let parts = Parts {
            pictures: vec![("Press", image)],
            ..Parts::default()
        };
        self.page(area(sheet), content, parts);
    }

    /// Adds a page with a bookmark and a link to a web page.
    pub fn linked_page(&mut self, sheet: &Sheet, bookmark: &'static str) {
        self.bookmark = Some(bookmark);
        let link = self.id();
        let mut annotation = self.pdf.annotation(link);
        annotation
            .subtype(AnnotationType::Link)
            .flags(AnnotationFlags::PRINT)
            .border(0.0, 0.0, 0.0, None)
            .rect(Rect::new(
                60.0,
                sheet.height - 80.0,
                300.0,
                sheet.height - 60.0,
            ));
        annotation
            .action()
            .action_type(ActionType::Uri)
            .uri(Str(b"https://example.org/boiler"));
        annotation.finish();
        let mut content = Content::new();
        self.draw(&mut content, sheet, Style::Embedded);
        let parts = Parts {
            annotations: vec![link],
            ..Parts::default()
        };
        self.page(area(sheet), content, parts);
    }

    /// Adds a page with form fields. Each one has a name, a value and the
    /// place of the value.
    pub fn form_page(&mut self, sheet: &Sheet, fields: &[(&'static str, Run)]) {
        let mut annotations = Vec::new();
        for (name, value) in fields {
            let (id, appearance) = (self.id(), self.id());
            let (width, height) = (260.0, value.size * 1.6);
            let mut content = Content::new();
            content.begin_marked_content(Name(b"Tx"));
            content.save_state();
            content.begin_text();
            content.set_fill_gray(0.0);
            content.set_font(Name(b"Helv"), value.size);
            content.next_line(2.0, value.size * 0.45);
            content.show(Str(&latin(&value.text)));
            content.end_text();
            content.restore_state();
            content.end_marked_content();
            let content = content.finish();
            let mut form = self.pdf.form_xobject(appearance, &content);
            form.bbox(Rect::new(0.0, 0.0, width, height));
            form.resources()
                .fonts()
                .pair(Name(b"Helv"), self.base_fonts[0]);
            form.finish();
            let mut field = self.pdf.form_field(id);
            field
                .partial_name(TextStr(name))
                .field_type(FieldType::Text)
                .text_value(TextStr(&value.text))
                .vartext_default_appearance(Str(b"/Helv 11 Tf 0 g"));
            let left = value.left - 2.0;
            let bottom = sheet.height - value.baseline - value.size * 0.45;
            let mut annotation = field.into_annotation();
            annotation
                .rect(Rect::new(left, bottom, left + width, bottom + height))
                .flags(AnnotationFlags::PRINT);
            annotation.appearance().normal().stream(appearance);
            annotation.finish();
            annotations.push(id);
        }
        self.fields.extend(&annotations);
        let mut content = Content::new();
        self.draw(&mut content, sheet, Style::Embedded);
        let parts = Parts {
            annotations,
            ..Parts::default()
        };
        self.page(area(sheet), content, parts);
    }

    /// Adds a script that runs when the file is opened, and an attached file.
    /// An archive file must not have the script.
    pub fn add_script_and_attachment(&mut self) {
        self.script_and_attachment = true;
    }

    fn draw(&mut self, content: &mut Content, sheet: &Sheet, style: Style) {
        self.draw_bars(content, sheet, style);
        self.draw_text(content, sheet, style);
    }

    /// Leaves the color for the text behind.
    fn draw_bars(&self, content: &mut Content, sheet: &Sheet, style: Style) {
        match style {
            Style::Cmyk => content.set_fill_cmyk(0.9, 0.3, 0.0, 0.2),
            _ => content.set_fill_rgb(0.1, 0.35, 0.4),
        };
        for [left, top, width, height] in &sheet.bars {
            content.rect(*left, sheet.height - top - height, *width, *height);
            content.fill_nonzero();
        }
        match style {
            Style::Cmyk => content.set_fill_cmyk(0.0, 0.0, 0.0, 1.0),
            _ => content.set_fill_gray(0.0),
        };
    }

    fn draw_text(&mut self, content: &mut Content, sheet: &Sheet, style: Style) {
        for run in &sheet.runs {
            let index = usize::from(run.typeface == Typeface::Serif);
            let (font, text) = match style {
                Style::BaseFonts => (["BaseSans", "BaseSerif"][index], latin(&run.text)),
                _ => (
                    ["Sans", "Serif"][index],
                    self.embedded[index].codes(&run.text),
                ),
            };
            content.begin_text();
            content.set_font(Name(font.as_bytes()), run.size);
            content.next_line(run.left, sheet.height - run.baseline);
            content.show(Str(&text));
            content.end_text();
        }
    }

    fn page(&mut self, media: Rect, content: Content, parts: Parts) {
        self.page_of_bytes(media, &content.finish(), parts);
    }

    fn page_of_bytes(&mut self, media: Rect, content: &[u8], parts: Parts) {
        let id = self.reserved.pop_front().unwrap_or_else(|| self.id());
        let content_id = self.id();
        let mut page = self.pdf.page(id);
        if !parts.has_no_size {
            page.media_box(media);
        }
        page.parent(self.tree).contents(content_id);
        if let Some(unit) = parts.unit {
            page.user_unit(unit);
        }
        if let Some(crop) = parts.crop {
            page.crop_box(crop);
        }
        if parts.rotation != 0 {
            page.rotate(parts.rotation);
        }
        if !parts.annotations.is_empty() {
            page.annotations(parts.annotations);
        }
        let mut resources = page.resources();
        let mut fonts = resources.fonts();
        fonts.pair(Name(b"Sans"), self.embedded[0].id);
        fonts.pair(Name(b"Serif"), self.embedded[1].id);
        fonts.pair(Name(b"BaseSans"), self.base_fonts[0]);
        fonts.pair(Name(b"BaseSerif"), self.base_fonts[1]);
        for (name, font) in parts.named {
            fonts.pair(Name(name.as_bytes()), font);
        }
        fonts.finish();
        if !parts.pictures.is_empty() {
            let mut pictures = resources.x_objects();
            for (name, picture) in parts.pictures {
                pictures.pair(Name(name.as_bytes()), picture);
            }
        }
        if let Some(state) = parts.transparency {
            resources.ext_g_states().pair(Name(b"Half"), state);
        }
        if parts.has_exchanged_colors {
            let mut spaces = resources.color_spaces();
            odd::exchanged_colors(spaces.insert(Name(b"DefaultRGB")).start());
        }
        if let Some(pattern) = parts.pattern {
            resources.patterns().pair(Name(b"Shapes"), pattern);
        }
        if let Some([shown, hidden]) = parts.layers {
            let mut lists = resources.insert(Name(b"Properties")).dict();
            lists.pair(Name(b"Shown"), shown);
            lists.pair(Name(b"Hidden"), hidden);
        }
        resources.finish();
        page.finish();
        self.pdf.stream(content_id, content);
        self.pages.push(id);
    }

    /// The file without its fonts and lists, up to the middle of the content
    /// of the last page.
    pub fn cut_off(self) -> Vec<u8> {
        let mut data = self.pdf.finish();
        let is_end = |bytes: &[u8]| bytes == b"endstream";
        let end = data.windows(9).rposition(is_end);
        data.truncate(end.expect("the file has a page") - 1000);
        data
    }

    pub fn finish(mut self) -> Vec<u8> {
        for index in 0..self.embedded.len() {
            self.write_embedded_font(index);
        }
        for (id, name) in self
            .base_fonts
            .into_iter()
            .zip(["Helvetica", "Times-Roman"])
        {
            self.pdf
                .type1_font(id)
                .base_font(Name(name.as_bytes()))
                .encoding_predefined(Name(b"WinAnsiEncoding"));
        }
        let mut tree = self.pdf.pages(self.tree);
        tree.count(self.pages.len() as i32);
        tree.kids(self.pages.iter().copied());
        if let Some(size) = self.common_size {
            tree.media_box(size);
        }
        tree.finish();
        let outline = self.bookmark.map(|title| self.write_bookmark(title));
        let attachment = self.script_and_attachment.then(|| self.write_attachment());
        let mut catalog = self.pdf.catalog(self.catalog);
        catalog.pages(self.tree);
        if let Some(outline) = outline {
            catalog.outlines(outline);
        }
        if !self.fields.is_empty() {
            let mut form = catalog.form();
            form.fields(self.fields.iter().copied());
            form.default_resources()
                .fonts()
                .pair(Name(b"Helv"), self.base_fonts[0]);
        }
        if let Some([shown, hidden]) = self.layers {
            let mut layers = catalog.insert(Name(b"OCProperties")).dict();
            layers.insert(Name(b"OCGs")).array().items([shown, hidden]);
            let mut start = layers.insert(Name(b"D")).dict();
            start.insert(Name(b"ON")).array().item(shown);
            start.insert(Name(b"OFF")).array().item(hidden);
            start.insert(Name(b"Order")).array().items([shown, hidden]);
        }
        if let Some(attachment) = attachment {
            catalog
                .insert(Name(b"OpenAction"))
                .start::<Action>()
                .action_type(ActionType::JavaScript)
                .js_string(TextStr("app.alert('Hello');"));
            catalog
                .names()
                .embedded_files()
                .names()
                .insert(Str(b"readings.csv"), attachment);
        }
        for (name, object) in &self.entries {
            catalog.pair(Name(name), *object);
        }
        if self.is_tagged {
            catalog.mark_info().marked(true);
        }
        if let Some(language) = self.language {
            catalog.lang(TextStr(language));
        }
        catalog.finish();
        let info = self.id();
        let mut info = self.pdf.document_info(info);
        info.title(TextStr(self.title));
        if let Some(known) = &self.information {
            info.author(TextStr(known.author));
            info.subject(TextStr(known.subject));
            info.keywords(TextStr(known.keywords));
            info.creator(TextStr(known.creator));
            info.creation_date(known.created);
        } else {
            info.author(TextStr("Depaper test documents"));
        }
        info.finish();
        let id = self.title.as_bytes().to_vec();
        self.pdf.set_file_id((id.clone(), id));
        self.pdf.finish()
    }

    fn write_bookmark(&mut self, title: &str) -> Ref {
        let (outline, item) = (self.id(), self.id());
        self.pdf.outline(outline).first(item).last(item).count(1);
        let mut entry = self.pdf.outline_item(item);
        entry.parent(outline).title(TextStr(title));
        entry.dest().page(self.pages[0]).fit();
        outline
    }

    fn write_attachment(&mut self) -> Ref {
        let (file, description) = (self.id(), self.id());
        self.pdf
            .embedded_file(file, b"radiator;bar\nkitchen;1.6\n")
            .subtype(Name(b"text/csv"));
        self.pdf
            .file_spec(description)
            .path(Str(b"readings.csv"))
            .embedded_file(file);
        description
    }

    fn write_embedded_font(&mut self, index: usize) {
        let [cid_font, descriptor, data, to_unicode] = [(); 4].map(|()| self.id());
        let embedded = &self.embedded[index];
        let font = embedded.typeface.font();
        let em = font.units_per_em().expect("the font has a size");
        let name = match embedded.typeface {
            Typeface::Sans => Name(b"DEPAPR+LiberationSans"),
            Typeface::Serif => Name(b"DEPAPR+LiberationSerif"),
        };
        let system = SystemInfo {
            registry: Str(b"Adobe"),
            ordering: Str(b"Identity"),
            supplement: 0,
        };
        self.pdf
            .type0_font(embedded.id)
            .base_font(name)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(cid_font)
            .to_unicode(to_unicode);
        let mut writer = self.pdf.cid_font(cid_font);
        writer
            .subtype(CidFontType::Type2)
            .base_font(name)
            .system_info(system)
            .font_descriptor(descriptor)
            .cid_to_gid_map_predefined(Name(b"Identity"));
        writer
            .widths()
            .consecutive(0, embedded.letters.iter().map(|(_, width)| *width));
        writer.finish();
        let scale = |units: f32| units * 1000.0 / em;
        self.pdf
            .font_descriptor(descriptor)
            .name(name)
            .flags(FontFlags::SYMBOLIC)
            .bbox(Rect::new(-600.0, -350.0, 2100.0, 1100.0))
            .italic_angle(0.0)
            .ascent(scale(font.ascent_unscaled()))
            .descent(scale(font.descent_unscaled()))
            .cap_height(700.0)
            .stem_v(80.0)
            .font_file2(data);
        let subset = subsetter::subset(embedded.typeface.data(), 0, &embedded.glyphs)
            .expect("the font of this crate can be reduced");
        self.pdf.stream(data, &subset);
        let mut map = UnicodeCmap::new(Name(b"Letters"), system);
        for (code, (letter, _)) in (0_u16..).zip(&embedded.letters).skip(1) {
            map.pair(code, *letter);
        }
        let map = map.finish();
        let mut map = self.pdf.cmap(to_unicode, &map);
        if self.names_direction {
            map.writing_mode(WMode::Horizontal);
        }
    }
}

impl EmbeddedFont {
    /// The bytes that show the text. New letters are added to the subset.
    fn codes(&mut self, text: &str) -> Vec<u8> {
        let font = self.typeface.font();
        let em = font.units_per_em().expect("the font has a size");
        let mut bytes = Vec::new();
        for letter in text.chars() {
            let glyph = font.glyph_id(letter);
            assert_ne!(glyph.0, 0, "the font has no {letter:?}");
            let code = self.glyphs.remap(glyph.0);
            if usize::from(code) == self.letters.len() {
                let width = font.h_advance_unscaled(glyph) * 1000.0 / em;
                self.letters.push((letter, width));
            }
            bytes.extend(code.to_be_bytes());
        }
        bytes
    }
}

/// The words of a value in a form field, at the place where it is drawn.
pub(crate) fn words_of_value(value: &Run) -> Vec<Word> {
    let mut sheet = Sheet::blank((0.0, 0.0));
    sheet.runs.push(value.clone());
    debug_assert!(width_of(&value.text, value.typeface, value.size) < 256.0);
    sheet.words()
}

fn area(sheet: &Sheet) -> Rect {
    Rect::new(0.0, 0.0, sheet.width, sheet.height)
}

fn show_picture(content: &mut Content, name: &str, place: Rect) {
    let (width, height) = (place.x2 - place.x1, place.y2 - place.y1);
    content.save_state();
    content.transform([width, 0.0, 0.0, height, place.x1, place.y1]);
    content.x_object(Name(name.as_bytes()));
    content.restore_state();
}

/// The base fonts of a PDF have one byte for each letter.
fn latin(text: &str) -> Vec<u8> {
    text.chars()
        .map(|letter| u8::try_from(letter).expect("a base font has only Latin letters"))
        .collect()
}

/// The picture in the compression CCITT group 4.
pub(crate) fn fax(picture: &Picture) -> Vec<u8> {
    let mut encoder = Encoder::new(VecWriter::new());
    for line in picture.pixels.chunks_exact(picture.width as usize) {
        let colors = line.iter().map(|pixel| {
            if *pixel < 128 {
                Color::Black
            } else {
                Color::White
            }
        });
        let Ok(()) = encoder.encode_line(colors, picture.width);
    }
    let Ok(writer) = encoder.finish();
    writer.finish()
}
