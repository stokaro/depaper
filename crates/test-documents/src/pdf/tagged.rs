//! Files with a structure tree, as word processors write them.

use pdf_writer::types::{BlendMode, FontFlags, ProcSet, StructRole, TabOrder};
use pdf_writer::writers::{StructTreeRoot, ViewerPreferences};
use pdf_writer::{Content, Filter, Finish, Name, Rect, Ref, Str, TextStr};

use super::{File, area, show_picture};
use crate::sheet::{Run, Sheet, Typeface};

/// The resources of a page have these names in a file of Microsoft Word.
const SIMPLE_FONT: Name = Name(b"F1");
const WIDE_FONT: Name = Name(b"F2");
const FILL: Name = Name(b"GS7");
const STROKE: Name = Name(b"GS8");
const PICTURE: &str = "Image9";

/// The first and the last code that the simple font describes.
const CODES: std::ops::RangeInclusive<u8> = b' '..=u8::MAX;

/// A JPEG picture, and the place where the page shows it.
pub(crate) struct Photo {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub place: Rect,
    /// The text for people who do not see it.
    pub description: &'static str,
}

impl File {
    /// Says that the file is tagged. The structure tree stays empty.
    pub fn claim_tags(&mut self) {
        let root = self.id();
        self.pdf.indirect(root).start::<StructTreeRoot>();
        self.entries.push((b"StructTreeRoot", root));
        self.is_tagged = true;
    }

    /// Adds a tagged page with the constructs of Microsoft Word. The sheet has
    /// a heading, a paragraph before the picture, a paragraph after it, and a
    /// footer that is not a part of the structure.
    pub fn word_page(&mut self, sheet: &Sheet, photo: &Photo) {
        let [heading, before, after, footer] = sheet.runs.as_slice() else {
            panic!("the page has four lines");
        };
        let ids = [(); 6].map(|()| self.id());
        let [page, content_id, font, fill, stroke, picture] = ids;
        self.write_simple_font(font);
        self.pdf
            .ext_graphics(fill)
            .blend_mode(BlendMode::Normal)
            .non_stroking_alpha(1.0);
        self.pdf
            .ext_graphics(stroke)
            .blend_mode(BlendMode::Normal)
            .stroking_alpha(1.0);
        let mut image = self.pdf.image_xobject(picture, &photo.data);
        image.width(photo.width as i32).height(photo.height as i32);
        image.color_space().device_rgb();
        image.bits_per_component(8).filter(Filter::DctDecode);
        image.interpolate(true);
        image.finish();

        let mut content = Content::new();
        content.begin_marked_content(Name(b"Artifact"));
        content.set_fill_rgb(0.1, 0.35, 0.4);
        for [left, top, width, height] in &sheet.bars {
            content.rect(*left, sheet.height - top - height, *width, *height);
            content.fill_nonzero();
        }
        content.end_marked_content();
        begin_mark(&mut content, b"H1", 0);
        self.draw_in_two_fonts(&mut content, sheet, heading);
        content.end_marked_content();
        begin_mark(&mut content, b"P", 1);
        self.draw_in_two_fonts(&mut content, sheet, before);
        content.end_marked_content();
        begin_mark(&mut content, b"Figure", 2);
        show_picture(&mut content, PICTURE, photo.place);
        content.end_marked_content();
        begin_mark(&mut content, b"P", 3);
        self.draw_in_two_fonts(&mut content, sheet, after);
        content.end_marked_content();
        let mut mark = content.begin_marked_content_with_properties(Name(b"Artifact"));
        let mut list = mark.properties();
        list.pair(Name(b"Type"), Name(b"Pagination"));
        list.pair(Name(b"Subtype"), Name(b"Footer"));
        list.insert(Name(b"Attached")).array().item(Name(b"Bottom"));
        list.finish();
        mark.finish();
        self.draw_in_two_fonts(&mut content, sheet, footer);
        content.end_marked_content();
        self.pdf.stream(content_id, &content.finish());

        let mut writer = self.pdf.page(page);
        writer.parent(self.tree).media_box(area(sheet));
        writer.contents(content_id);
        writer.struct_parents(0).tab_order(TabOrder::StructureOrder);
        writer.group().transparency().color_space().device_rgb();
        let mut resources = writer.resources();
        resources
            .ext_g_states()
            .pair(FILL, fill)
            .pair(STROKE, stroke);
        resources
            .fonts()
            .pair(SIMPLE_FONT, font)
            .pair(WIDE_FONT, self.embedded[0].id);
        resources
            .x_objects()
            .pair(Name(PICTURE.as_bytes()), picture);
        resources.proc_sets([
            ProcSet::Pdf,
            ProcSet::Text,
            ProcSet::ImageGrayscale,
            ProcSet::ImageColor,
            ProcSet::ImageIndexed,
        ]);
        resources.finish();
        writer.finish();
        self.pages.push(page);
        self.write_structure(page, photo.description);
        self.write_preferences_and_metadata();
    }

    /// Shows a line. Letters without a place in the encoding of the simple
    /// font are in the other one, so a word can change the font in its middle.
    fn draw_in_two_fonts(&mut self, content: &mut Content, sheet: &Sheet, run: &Run) {
        assert_eq!(run.typeface, Typeface::Sans);
        content.save_state();
        content.rect(0.0, 0.0, sheet.width, sheet.height);
        content.clip_even_odd().end_path();
        let mut left = run.left;
        // A paragraph ends with a space.
        let letters: Vec<char> = run.text.chars().chain([' ']).collect();
        for part in letters.chunk_by(|a, b| code(*a).is_some() == code(*b).is_some()) {
            let is_simple = code(part[0]).is_some();
            content.begin_text();
            content.set_font(if is_simple { SIMPLE_FONT } else { WIDE_FONT }, run.size);
            content.set_text_matrix([1.0, 0.0, 0.0, 1.0, left, sheet.height - run.baseline]);
            content.set_fill_gray(0.0).set_parameters(FILL);
            content.set_stroke_gray(0.0).set_parameters(STROKE);
            let mut line = content.show_positioned();
            let mut items = line.items();
            if is_simple {
                // The font has rounded widths. Numbers between the letters
                // take the differences back.
                let (mut bytes, mut surplus) = (Vec::new(), 0.0);
                for letter in part {
                    bytes.extend(code(*letter));
                    let width = width_in_font(*letter);
                    surplus += width.round() - width;
                    if surplus.abs() >= 1.0 {
                        items.show(Str(&bytes)).adjust(surplus.round());
                        surplus -= surplus.round();
                        bytes.clear();
                    }
                }
                items.show(Str(&bytes));
            } else {
                let text: String = part.iter().collect();
                items.show(Str(&self.embedded[0].codes(&text)));
            }
            items.finish();
            line.finish();
            content.end_text();
            let width: f32 = part.iter().map(|letter| width_in_font(*letter)).sum();
            left += width * run.size / 1000.0;
        }
        content.restore_state();
    }

    /// A font with one byte for each letter and no list of its letters. The
    /// whole font file is embedded, because a subset would lose the table that
    /// leads from a letter to its shape.
    fn write_simple_font(&mut self, id: Ref) {
        const NAME: Name = Name(b"LiberationSans");
        let (descriptor, data) = (self.id(), self.id());
        let widths = CODES.map(|code| letter(code).map_or(0.0, width_in_font).round());
        let mut font = self.pdf.indirect(id).dict();
        font.pair(Name(b"Type"), Name(b"Font"));
        font.pair(Name(b"Subtype"), Name(b"TrueType"));
        font.pair(Name(b"BaseFont"), NAME);
        font.pair(Name(b"Encoding"), Name(b"WinAnsiEncoding"));
        font.pair(Name(b"FontDescriptor"), descriptor);
        font.pair(Name(b"FirstChar"), i32::from(*CODES.start()));
        font.pair(Name(b"LastChar"), i32::from(*CODES.end()));
        font.insert(Name(b"Widths")).array().items(widths);
        font.finish();
        self.pdf
            .font_descriptor(descriptor)
            .name(NAME)
            .flags(FontFlags::NON_SYMBOLIC)
            .bbox(Rect::new(-544.0, -303.0, 1302.0, 980.0))
            .italic_angle(0.0)
            .ascent(905.0)
            .descent(-212.0)
            .cap_height(729.0)
            .stem_v(80.0)
            .font_file2(data);
        let file = Typeface::Sans.data();
        self.pdf
            .stream(data, file)
            .pair(Name(b"Length1"), file.len() as i32);
    }

    /// The tree has a heading, a paragraph, a picture and a paragraph.
    fn write_structure(&mut self, page: Ref, description: &str) {
        let [root, document, parents] = [(); 3].map(|()| self.id());
        let roles = [
            StructRole::H1,
            StructRole::P,
            StructRole::Figure,
            StructRole::P,
        ];
        let elements = roles.map(|role| (role, self.id()));
        for (mark, (role, id)) in (0..).zip(elements) {
            let mut element = self.pdf.struct_element(id);
            element.kind(role).parent(document).page(page);
            if role == StructRole::Figure {
                element.alt(TextStr(description));
            }
            element.children().marked_content_id(mark);
        }
        let elements = elements.map(|(_, id)| id);
        let mut element = self.pdf.struct_element(document);
        element.kind(StructRole::Document).parent(root);
        let mut children = element.children();
        for id in elements {
            children.struct_element(id);
        }
        children.finish();
        element.finish();
        self.pdf.indirect(parents).array().items(elements);
        let mut tree = self.pdf.indirect(root).start::<StructTreeRoot>();
        tree.child(document);
        tree.role_map()
            .insert(Name(b"Footnote"), StructRole::Note)
            .insert(Name(b"Textbox"), StructRole::Sect)
            .insert(Name(b"InlineShape"), StructRole::Sect)
            .insert(Name(b"Slide"), StructRole::Part);
        tree.parent_tree().nums().insert(0, parents);
        tree.parent_tree_next_key(1);
        tree.finish();
        self.entries.push((b"StructTreeRoot", root));
        self.is_tagged = true;
        self.language = Some("en-US");
    }

    fn write_preferences_and_metadata(&mut self) {
        let [preferences, metadata] = [(); 2].map(|()| self.id());
        self.pdf
            .indirect(preferences)
            .start::<ViewerPreferences>()
            .display_doc_title(true);
        self.entries.push((b"ViewerPreferences", preferences));
        let author = self.information.as_ref().map_or("", |known| known.author);
        let creator = self.information.as_ref().map_or("", |known| known.creator);
        let title = self.title;
        let packet = format!(
            r#"<?xpacket begin="{BYTE_ORDER_MARK}" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xmp="http://ns.adobe.com/xap/1.0/">
<dc:title><rdf:Alt><rdf:li xml:lang="x-default">{title}</rdf:li></rdf:Alt></dc:title>
<dc:creator><rdf:Seq><rdf:li>{author}</rdf:li></rdf:Seq></dc:creator>
<xmp:CreatorTool>{creator}</xmp:CreatorTool>
</rdf:Description>
</rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#
        );
        self.pdf.metadata(metadata, packet.as_bytes());
        self.entries.push((b"Metadata", metadata));
    }
}

const BYTE_ORDER_MARK: char = '\u{feff}';

fn begin_mark(content: &mut Content, tag: &[u8], number: i32) {
    content
        .begin_marked_content_with_properties(Name(tag))
        .properties()
        .identify(number);
}

/// The width of a letter in thousandths of the size of the font.
fn width_in_font(letter: char) -> f32 {
    crate::sheet::width_of(letter.encode_utf8(&mut [0; 4]), Typeface::Sans, 1000.0)
}

/// The code of a letter in `WinAnsiEncoding`, as far as the texts need it.
fn code(letter: char) -> Option<u8> {
    match letter {
        '€' => Some(0x80),
        '’' => Some(0x92),
        '–' => Some(0x96),
        ' '..='~' | '\u{a0}'..='\u{ff}' => u8::try_from(letter).ok(),
        _ => None,
    }
}

fn letter(byte: u8) -> Option<char> {
    let letters = ['€', '’', '–'].into_iter().chain(' '..='\u{ff}');
    letters
        .into_iter()
        .find(|letter| code(*letter) == Some(byte))
}
