//! Writes the archive file: pages that are kept, pages that are pictures, the
//! invisible text, and everything that PDF/A asks for.

use std::collections::BTreeMap;
use std::io::Write;

use fax::encoder::Encoder;
use fax::{Color, VecWriter};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use lopdf::content::{Content, Operation};
use lopdf::xref::XrefType;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat, dictionary};
use sha2::{Digest, Sha256};

use crate::geometry::{Frame, Word};
use crate::keep::KeptPage;
use crate::order::{as_drawn, runs_from_right};
use crate::picture::{Picture, Pixels};
use crate::{Result, fail};

const JPEG_QUALITY: u8 = 85;

/// The part of the PDF/A standard. Conformance level B in all cases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    One,
    Two,
    Three,
}

impl Part {
    pub fn allows_transparency(self) -> bool {
        self != Self::One
    }

    fn number(self) -> u8 {
        match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Three => 3,
        }
    }
}

pub struct Archive {
    pub document: Document,
    part: Part,
    tree: ObjectId,
    pages: Vec<ObjectId>,
    layer_font: LayerFont,
}

impl Archive {
    pub fn new(part: Part) -> Self {
        let mut document = Document::new();
        document.version = if part == Part::One { "1.4" } else { "1.7" }.into();
        // The newer kind of table is not allowed in PDF/A-1.
        document.reference_table.cross_reference_type = XrefType::CrossReferenceTable;
        let tree = document.new_object_id();
        let layer_font = LayerFont {
            id: document.new_object_id(),
            codes: BTreeMap::new(),
        };
        Self {
            document,
            part,
            tree,
            pages: Vec::new(),
            layer_font,
        }
    }

    /// Adds a page of the source without a change of what it shows.
    pub fn add_kept(
        &mut self,
        page: KeptPage,
        frame: Frame,
        media: [f32; 4],
        words: &[Word],
    ) -> Result<()> {
        let mut content = b"q\n".to_vec();
        content.extend(page.content);
        content.extend(b"\nQ\n");
        content.extend(self.layer(words, frame.matrix(), frame.size().1)?);
        let crop = [frame.left, frame.bottom, frame.right, frame.top];
        let has_layer = !words.is_empty();
        let id = self.page(content, page.resources, media, crop, frame.turn, has_layer)?;
        if let Some(group) = page.group {
            let page = self.document.get_dictionary_mut(id)?;
            page.set("Group", group);
        }
        Ok(())
    }

    /// Adds a page that shows only a picture. Its size is in points.
    pub fn add_picture(
        &mut self,
        (width, height): (f32, f32),
        stream: Stream,
        words: &[Word],
    ) -> Result<()> {
        let mut content = format!("q\n{width} 0 0 {height} 0 0 cm\n/Page Do\nQ\n").into_bytes();
        content.extend(self.layer(words, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], height)?);
        let image = self.document.add_object(stream);
        let resources = dictionary! { "XObject" => dictionary! { "Page" => image } };
        let area = [0.0, 0.0, width, height];
        self.page(content, resources, area, area, 0, !words.is_empty())?;
        Ok(())
    }

    fn page(
        &mut self,
        content: Vec<u8>,
        mut resources: Dictionary,
        media: [f32; 4],
        crop: [f32; 4],
        turn: i64,
        has_layer: bool,
    ) -> Result<ObjectId> {
        for [left, bottom, right, top] in [media, crop] {
            let sides = [right - left, top - bottom];
            if !sides.iter().all(|side| (3.0..=14400.0).contains(side)) {
                return Err(fail("PDF/A does not allow a page of this size"));
            }
        }
        if has_layer {
            if !resources.has(b"Font") {
                resources.set("Font", Dictionary::new());
            }
            let fonts = resources.get_mut(b"Font").and_then(Object::as_dict_mut)?;
            fonts.set("DepaperLayer", self.layer_font.id);
        }
        let area =
            |area: [f32; 4]| Object::Array(area.map(|v| Object::Real(f64::from(v))).to_vec());
        let content = self
            .document
            .add_object(flate(Dictionary::new(), &content)?);
        let mut page = dictionary! {
            "Type" => "Page",
            "Parent" => self.tree,
            "MediaBox" => area(media),
            "Resources" => resources,
            "Contents" => content,
        };
        if crop != media {
            page.set("CropBox", area(crop));
        }
        if turn != 0 {
            page.set("Rotate", turn);
        }
        let page = self.document.add_object(page);
        self.pages.push(page);
        Ok(page)
    }

    /// The invisible text over the page. Each word is stretched to the width
    /// that it has in the picture.
    fn layer(&mut self, words: &[Word], matrix: [f32; 6], height: f32) -> Result<Vec<u8>> {
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let number = |value: f32| Object::Real((f64::from(value) * 1000.0).round() / 1000.0);
        let mut operations = vec![
            Operation::new("q", vec![]),
            Operation::new("cm", matrix.map(number).to_vec()),
            Operation::new("BT", vec![]),
            Operation::new("Tr", vec![3.into()]),
        ];
        let words = in_drawing_order(words);
        for (index, (word, signs)) in words.iter().enumerate() {
            let size = (word.bottom - word.top).max(1.0);
            let count = signs.len() as f32;
            let stretch = 100.0 * (word.right - word.left) / (count * size * LETTER_WIDTH);
            let baseline = height - word.bottom + size * BELOW_THE_LINE;
            operations.extend([
                Operation::new("Tf", vec!["DepaperLayer".into(), number(size)]),
                Operation::new("Tz", vec![number(stretch)]),
                Operation::new(
                    "Tm",
                    [1.0, 0.0, 0.0, 1.0, word.left, baseline]
                        .map(number)
                        .to_vec(),
                ),
            ]);
            operations.extend(self.layer_font.show(signs));
            // The space reaches to the next word, so that a selection has no gaps.
            let next = words.get(index + 1);
            let gap = next.map_or(0.0, |(next, _)| next.left - word.right);
            if next.is_some_and(|(next, _)| share_line(word, next)) && gap > 0.0 {
                let stretch = 100.0 * gap / (size * LETTER_WIDTH);
                operations.push(Operation::new("Tz", vec![number(stretch)]));
                operations.extend(self.layer_font.show(&[" ".into()]));
            }
        }
        operations.push(Operation::new("ET", vec![]));
        operations.push(Operation::new("Q", vec![]));
        Ok(Content { operations }.encode()?)
    }

    /// Writes the file. `facts` are the title, the author and similar entries
    /// of the source.
    pub fn finish(mut self, facts: &Facts) -> Result<Vec<u8>> {
        let pages = self
            .pages
            .iter()
            .map(|id| Object::Reference(*id))
            .collect::<Vec<_>>();
        let tree = dictionary! {
            "Type" => "Pages",
            "Count" => pages.len() as i64,
            "Kids" => pages,
        };
        self.document.set_object(self.tree, tree);
        if !self.layer_font.codes.is_empty() {
            self.layer_font.write(&mut self.document)?;
        }
        let profile = include_bytes!("../profiles/sRGB-v2-micro.icc");
        let profile = flate(dictionary! { "N" => 3 }, profile)?;
        let profile = self.document.add_object(profile);
        let intent = dictionary! {
            "Type" => "OutputIntent",
            "S" => "GTS_PDFA1",
            "OutputConditionIdentifier" => Object::string_literal("sRGB"),
            "Info" => Object::string_literal("sRGB IEC61966-2.1"),
            "DestOutputProfile" => profile,
        };
        let metadata = dictionary! { "Type" => "Metadata", "Subtype" => "XML" };
        let metadata = Stream::new(metadata, facts.xmp(self.part)).with_compression(false);
        let metadata = self.document.add_object(metadata);
        let catalog = dictionary! {
            "Type" => "Catalog",
            "Pages" => self.tree,
            "Metadata" => metadata,
            "OutputIntents" => vec![intent.into()],
        };
        let catalog = self.document.add_object(catalog);
        self.document.trailer.set("Root", catalog);
        let info = self.document.add_object(facts.info());
        self.document.trailer.set("Info", info);
        self.document.prune_objects();
        self.document.renumber_objects();
        // The name of the file comes from its content, so that the same input
        // gives the same output.
        let mut hash = Sha256::new();
        for (id, object) in &self.document.objects {
            hash.update(id.0.to_be_bytes());
            hash.update(format!("{object:?}"));
            if let Object::Stream(stream) = object {
                hash.update(&stream.content);
            }
        }
        let id = Object::String(hash.finalize()[..16].to_vec(), StringFormat::Hexadecimal);
        self.document.trailer.set("ID", vec![id.clone(), id]);
        let mut data = Vec::new();
        self.document.save_to(&mut data)?;
        Ok(data)
    }
}

/// What a reader finds in the properties of the file.
#[derive(Debug, Default)]
pub struct Facts {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
}

impl Facts {
    pub fn of(source: &Document) -> Self {
        let info = source
            .trailer
            .get_deref(b"Info", source)
            .and_then(Object::as_dict);
        let text = |key: &[u8]| {
            let value = info.as_ref().ok()?.get_deref(key, source).ok()?;
            let text = lopdf::decode_text_string(value).ok()?;
            // XML 1.0 has no place for control characters.
            let text: String = text.chars().filter(|c| !c.is_control()).collect();
            (!text.is_empty()).then_some(text)
        };
        Self {
            title: text(b"Title"),
            author: text(b"Author"),
            subject: text(b"Subject"),
        }
    }

    fn info(&self) -> Dictionary {
        let mut info = Dictionary::new();
        for (key, value) in [
            ("Title", &self.title),
            ("Author", &self.author),
            ("Subject", &self.subject),
        ] {
            if let Some(value) = value {
                info.set(key, lopdf::text_string(value));
            }
        }
        info.set("Producer", Object::string_literal("Depaper trial"));
        info
    }

    fn xmp(&self, part: Part) -> Vec<u8> {
        let escape = |text: &str| {
            text.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        let mut entries = String::new();
        let mut entry = |value: &Option<String>, before: &str, after: &str| {
            if let Some(value) = value {
                entries += &format!("{before}{}{after}\n", escape(value));
            }
        };
        entry(
            &self.title,
            "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">",
            "</rdf:li></rdf:Alt></dc:title>",
        );
        entry(
            &self.author,
            "<dc:creator><rdf:Seq><rdf:li>",
            "</rdf:li></rdf:Seq></dc:creator>",
        );
        entry(
            &self.subject,
            "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">",
            "</rdf:li></rdf:Alt></dc:description>",
        );
        format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
             <x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n\
             <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
             <rdf:Description rdf:about=\"\"\n\
             \x20 xmlns:dc=\"http://purl.org/dc/elements/1.1/\"\n\
             \x20 xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\"\n\
             \x20 xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\">\n\
             <pdfaid:part>{}</pdfaid:part>\n\
             <pdfaid:conformance>B</pdfaid:conformance>\n\
             <pdf:Producer>Depaper trial</pdf:Producer>\n\
             {entries}</rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>",
            part.number()
        )
        .into_bytes()
    }
}

/// Encodes a picture for a page. Black and white uses fax compression. Other
/// pictures use JPEG, unless they are smaller without loss.
pub fn encode(picture: &Picture, lossless: bool) -> Result<Stream> {
    let (width, height) = (i64::from(picture.width()), i64::from(picture.height()));
    let mut dictionary = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Image",
        "Width" => width,
        "Height" => height,
        "BitsPerComponent" => 8,
    };
    if picture.is_black_and_white() {
        dictionary.set("ColorSpace", "DeviceGray");
        dictionary.set("BitsPerComponent", 1);
        dictionary.set("Filter", "CCITTFaxDecode");
        dictionary.set(
            "DecodeParms",
            dictionary! { "K" => -1, "Columns" => width, "Rows" => height },
        );
        return Ok(Stream::new(dictionary, fax(&picture.gray())).with_compression(false));
    }
    let (raw, channels, space, kind) = match &picture.pixels {
        Pixels::Gray(image) => (
            image.as_raw(),
            1,
            "DeviceGray",
            image::ExtendedColorType::L8,
        ),
        Pixels::Rgb(image) => (
            image.as_raw(),
            3,
            "DeviceRGB",
            image::ExtendedColorType::Rgb8,
        ),
    };
    dictionary.set("ColorSpace", space);
    let exact = compress(&predicted(raw, width as usize * channels))?;
    let mut jpeg = Vec::new();
    if !lossless {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY).encode(
            raw,
            picture.width(),
            picture.height(),
            kind,
        )?;
    }
    if lossless || exact.len() <= jpeg.len() {
        dictionary.set("Filter", "FlateDecode");
        dictionary.set(
            "DecodeParms",
            dictionary! { "Predictor" => 15, "Colors" => channels as i64, "Columns" => width },
        );
        return Ok(Stream::new(dictionary, exact).with_compression(false));
    }
    dictionary.set("Filter", "DCTDecode");
    Ok(Stream::new(dictionary, jpeg).with_compression(false))
}

/// Each line holds the difference to the line above, which compresses better.
fn predicted(raw: &[u8], line: usize) -> Vec<u8> {
    const UP: u8 = 2;
    let mut result = Vec::with_capacity(raw.len() + raw.len() / line);
    let mut above = vec![0; line];
    for current in raw.chunks_exact(line) {
        result.push(UP);
        result.extend(
            current
                .iter()
                .zip(&above)
                .map(|(now, before)| now.wrapping_sub(*before)),
        );
        above.copy_from_slice(current);
    }
    result
}

fn compress(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

fn flate(mut dictionary: Dictionary, data: &[u8]) -> Result<Stream> {
    dictionary.set("Filter", "FlateDecode");
    Ok(Stream::new(dictionary, compress(data)?))
}

fn fax(image: &image::GrayImage) -> Vec<u8> {
    let mut encoder = Encoder::new(VecWriter::new());
    for line in image.as_raw().chunks_exact(image.width() as usize) {
        let colors = line.iter().map(|pixel| {
            if *pixel < 128 {
                Color::Black
            } else {
                Color::White
            }
        });
        let Ok(()) = encoder.encode_line(colors, image.width());
    }
    let Ok(writer) = encoder.finish();
    writer.finish()
}

/// Width of each letter and the part below the line, in font sizes.
const LETTER_WIDTH: f32 = 0.5;
const BELOW_THE_LINE: f32 = 0.2;

/// The words with their letters, each line from left to right if it has
/// letters from right to left. Other lines keep their order.
fn in_drawing_order(words: &[Word]) -> Vec<(&Word, Vec<String>)> {
    let mut result = Vec::with_capacity(words.len());
    for line in words.chunk_by(share_line) {
        let from_right = runs_from_right(line.iter().flat_map(|word| word.text.chars()));
        let start = result.len();
        for word in line {
            result.push((word, as_drawn(&word.text, from_right)));
        }
        if from_right {
            result[start..].sort_by(|(a, _), (b, _)| a.left.total_cmp(&b.left));
        }
    }
    result
}

fn share_line(a: &Word, b: &Word) -> bool {
    b.top < a.bottom && b.bottom > a.top
}

/// The font of the invisible text. It has one glyph for all letters, and a
/// table that says which letter, with its marks, each code stands for. The
/// glyph is a line without a width: it paints nothing, but it has a size.
/// PDFium, and so Chrome, does not find words that have no size.
struct LayerFont {
    id: ObjectId,
    codes: BTreeMap<String, u16>,
}

impl LayerFont {
    /// The operations that show the text. PDF/A limits the length of a string,
    /// so a text without spaces can need several.
    fn show(&mut self, signs: &[String]) -> Vec<Operation> {
        const LONGEST: usize = 10_000;
        let mut bytes = Vec::with_capacity(signs.len() * 2);
        for sign in signs {
            let next = self.codes.len() as u16 + 1;
            let code = *self.codes.entry(sign.clone()).or_insert(next);
            bytes.extend(code.to_be_bytes());
        }
        let parts = bytes.chunks(LONGEST).map(|part| {
            let part = Object::String(part.to_vec(), StringFormat::Hexadecimal);
            Operation::new("Tj", vec![part])
        });
        parts.collect()
    }

    fn write(&self, document: &mut Document) -> Result<()> {
        let program = layer_font_program();
        let length = program.len() as i64;
        let program = document.add_object(flate(dictionary! { "Length1" => length }, &program)?);
        let descriptor = document.add_object(dictionary! {
            "Type" => "FontDescriptor",
            "FontName" => "DepaperLayer",
            "Flags" => 4,
            "FontBBox" => vec![0.into(), (-200).into(), 500.into(), 800.into()],
            "ItalicAngle" => 0,
            "Ascent" => 800,
            "Descent" => -200,
            "CapHeight" => 800,
            "StemV" => 80,
            "FontFile2" => program,
        });
        // Every code shows the glyph with the number 1.
        let glyphs: Vec<u8> = (0..=self.codes.len())
            .flat_map(|code| [0, u8::from(code > 0)])
            .collect();
        let glyphs = document.add_object(flate(Dictionary::new(), &glyphs)?);
        let child = document.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "CIDFontType2",
            "BaseFont" => "DepaperLayer",
            "CIDSystemInfo" => dictionary! {
                "Registry" => Object::string_literal("Adobe"),
                "Ordering" => Object::string_literal("Identity"),
                "Supplement" => 0,
            },
            "FontDescriptor" => descriptor,
            "DW" => 500,
            "CIDToGIDMap" => glyphs,
        });
        let letters = document.add_object(flate(Dictionary::new(), self.letters().as_bytes())?);
        let font = dictionary! {
            "Type" => "Font",
            "Subtype" => "Type0",
            "BaseFont" => "DepaperLayer",
            "Encoding" => "Identity-H",
            "DescendantFonts" => vec![child.into()],
            "ToUnicode" => letters,
        };
        document.set_object(self.id, font);
        Ok(())
    }

    /// The table from codes to letters.
    fn letters(&self) -> String {
        let mut pairs: Vec<_> = self
            .codes
            .iter()
            .map(|(sign, code)| (*code, sign.as_str()))
            .collect();
        pairs.sort_unstable();
        let mut map = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
             /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
             /CMapName /DepaperLetters def\n/CMapType 2 def\n\
             1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        for block in pairs.chunks(100) {
            map += &format!("{} beginbfchar\n", block.len());
            for (code, sign) in block {
                let units = sign.encode_utf16().map(|unit| format!("{unit:04X}"));
                let units: String = units.collect();
                map += &format!("<{code:04X}> <{units}>\n");
            }
            map += "endbfchar\n";
        }
        map + "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n"
    }
}

/// A TrueType font with the missing glyph and the glyph for the letters, each
/// half a font size wide.
fn layer_font_program() -> Vec<u8> {
    const EM: u16 = 1000;
    const BELOW: u16 = 200_u16.wrapping_neg();
    let words = |values: &[u16]| {
        values
            .iter()
            .flat_map(|v| v.to_be_bytes())
            .collect::<Vec<u8>>()
    };
    let head = words(&[
        1, 0, 1, 0, // version, revision
        0, 0, 0x5f0f, 0x3cf5, // check sum of the file (set below), magic number
        0, EM, // flags, size
        0, 0, 0, 0, 0, 0, 0, 0, // created, changed
        0, BELOW, 500, 800, // the box around all glyphs
        0, 8, 2, 0, 0, // style, smallest size, direction, short offsets, format
    ]);
    let hhea = words(&[1, 0, 800, BELOW, 0, 500, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2]);
    let maxp = words(&[1, 0, 2, 2, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    let hmtx = words(&[500, 0, 500, 0]);
    let glyf = words(&[
        1, 0, BELOW, 500, 800, // one contour and its box
        1, 0, 0x0101, // the last point, no instructions, both points are on the line
        0, 500, BELOW, EM, // the way to each point, first across, then up
    ]);
    let loca = words(&[0, 0, glyf.len() as u16 / 2]);
    let tables = [
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    let sum = |data: &[u8]| {
        data.chunks(4).fold(0_u32, |sum, part| {
            let mut word = [0; 4];
            word[..part.len()].copy_from_slice(part);
            sum.wrapping_add(u32::from_be_bytes(word))
        })
    };
    let count = tables.len() as u16;
    let mut font = words(&[1, 0, count, 64, 2, count * 16 - 64]);
    let mut offset = 12 + 16 * tables.len();
    let mut head_at = 0;
    for (name, data) in &tables {
        if *name == b"head" {
            head_at = offset;
        }
        font.extend(*name);
        font.extend(sum(data).to_be_bytes());
        font.extend((offset as u32).to_be_bytes());
        font.extend((data.len() as u32).to_be_bytes());
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        font.extend(data);
        font.resize(font.len().next_multiple_of(4), 0);
    }
    let adjustment = 0xb1b0_afba_u32.wrapping_sub(sum(&font));
    font[head_at + 8..head_at + 12].copy_from_slice(&adjustment.to_be_bytes());
    font
}

/// The area of a page in the coordinates of the PDF.
pub fn area(object: &Object, document: &Document) -> Result<[f32; 4]> {
    let numbers = object.as_array()?.iter().map(|number| {
        let (_, number) = document.dereference(number)?;
        number.as_float()
    });
    let numbers = numbers.collect::<std::result::Result<Vec<_>, _>>()?;
    let [x1, y1, x2, y2] = numbers.try_into().map_err(|_| fail("a page has no size"))?;
    Ok([x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2)])
}
