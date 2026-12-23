//! Fonts that stand only with their name in the file. A viewer has to find
//! similar ones.

use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content, Finish, Name, Rect, Ref, Str};

use super::{Compression, File, Parts, Style, area, show_picture};
use crate::raster::Picture;
use crate::sheet::{Run, Sheet, Typeface, width_of};

/// How a file names the fonts and the letters of a page.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Naming {
    /// Arial and Times New Roman as TrueType, with a list of the letters.
    TrueType,
    /// The same without a list. The fonts say that they have symbols.
    Symbolic,
    /// Helvetica and Times as Type 1, without a list of the letters.
    Type1,
}

/// The codes of one font: the first ones are ASCII, and the other letters
/// follow from 128 on.
struct Codes(Vec<char>);

impl Codes {
    fn of(sheet: &Sheet, typeface: Typeface) -> Self {
        let runs = sheet.runs.iter().filter(|run| run.typeface == typeface);
        let mut others = Vec::new();
        for letter in runs.flat_map(|run| run.text.chars()) {
            if !letter.is_ascii() && !others.contains(&letter) {
                others.push(letter);
            }
        }
        assert!(others.len() <= 128, "a font has only 256 codes");
        Self(others)
    }

    fn text(&self, text: &str) -> Vec<u8> {
        let code = |letter| match self.0.iter().position(|other| *other == letter) {
            Some(place) => 128 + place as u8,
            None => letter as u8,
        };
        text.chars().map(code).collect()
    }

    /// Each code with its letter.
    fn all(&self) -> impl Iterator<Item = (u8, char)> {
        (' '..='~')
            .map(|letter| (letter as u8, letter))
            .chain((128..).zip(self.0.iter().copied()))
    }
}

impl File {
    pub fn named_page(&mut self, sheet: &Sheet, naming: Naming) {
        let fonts = [Typeface::Sans, Typeface::Serif].map(|typeface| {
            let codes = Codes::of(sheet, typeface);
            (self.write_named_font(typeface, naming, &codes), codes)
        });
        let mut content = Content::new();
        self.draw_bars(&mut content, sheet, Style::BaseFonts);
        for run in &sheet.runs {
            let index = usize::from(run.typeface == Typeface::Serif);
            let text = fonts[index].1.text(&run.text);
            show(
                &mut content,
                sheet,
                run,
                ["NamedSans", "NamedSerif"][index],
                &text,
            );
        }
        let named = fonts.map(|(id, _)| id);
        let parts = Parts {
            named: vec![("NamedSans", named[0]), ("NamedSerif", named[1])],
            ..Parts::default()
        };
        self.page(area(sheet), content, parts);
    }

    fn write_named_font(&mut self, typeface: Typeface, naming: Naming, codes: &Codes) -> Ref {
        let [id, descriptor, list] = [(); 3].map(|()| self.id());
        let is_sans = typeface == Typeface::Sans;
        let (kind, name) = match (naming, is_sans) {
            (Naming::Type1, true) => ("Type1", "Helvetica"),
            (Naming::Type1, false) => ("Type1", "Times-Roman"),
            (_, true) => ("TrueType", "ArialMT"),
            (_, false) => ("TrueType", "TimesNewRomanPSMT"),
        };
        let has_list = matches!(naming, Naming::TrueType);
        let mut font = self.pdf.indirect(id).dict();
        font.pair(Name(b"Type"), Name(b"Font"));
        font.pair(Name(b"Subtype"), Name(kind.as_bytes()));
        font.pair(Name(b"BaseFont"), Name(name.as_bytes()));
        font.pair(Name(b"FirstChar"), 32);
        font.pair(Name(b"LastChar"), 127 + codes.0.len() as i32);
        let mut widths = [0.0; 256];
        for (code, letter) in codes.all() {
            let width = width_of(letter.encode_utf8(&mut [0; 4]), typeface, 1000.0);
            widths[usize::from(code)] = width.round();
        }
        let widths = widths[32..128 + codes.0.len()].iter().copied();
        font.insert(Name(b"Widths")).array().items(widths);
        let mut encoding = font.insert(Name(b"Encoding")).dict();
        encoding.pair(Name(b"Type"), Name(b"Encoding"));
        encoding.pair(Name(b"BaseEncoding"), Name(b"WinAnsiEncoding"));
        let mut differences = encoding.insert(Name(b"Differences")).array();
        differences.item(128);
        for letter in &codes.0 {
            differences.item(Name(letter_name(*letter).as_bytes()));
        }
        differences.finish();
        encoding.finish();
        font.pair(Name(b"FontDescriptor"), descriptor);
        if has_list {
            font.pair(Name(b"ToUnicode"), list);
        }
        font.finish();
        let serif = if is_sans {
            FontFlags::empty()
        } else {
            FontFlags::SERIF
        };
        self.pdf
            .font_descriptor(descriptor)
            .name(Name(name.as_bytes()))
            .flags(match naming {
                Naming::Symbolic => FontFlags::SYMBOLIC | serif,
                _ => FontFlags::NON_SYMBOLIC | serif,
            })
            .bbox(Rect::new(-665.0, -325.0, 2000.0, 1006.0))
            .italic_angle(0.0)
            .ascent(905.0)
            .descent(-212.0)
            .cap_height(716.0)
            .stem_v(80.0);
        if has_list {
            let mut map = UnicodeCmap::new(Name(b"Letters"), system("Identity"));
            for (code, letter) in codes.all() {
                map.pair(code, letter);
            }
            self.pdf.cmap(list, &map.finish());
        }
        id
    }

    /// Text in a font of Windows for Japanese. A viewer knows its codes from a
    /// public list with the name `UniJIS-UTF16-H`, so the file has no own one.
    pub fn japanese_page(&mut self, sheet: &Sheet) {
        let codes = |text: &str| text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let font = self.write_wide_font("MS-Mincho", "UniJIS-UTF16-H", "Japan1", 1000.0, None);
        self.wide_page(sheet, font, codes, None);
    }

    /// Text in a font of Windows for the Georgian script. The codes have a
    /// meaning only in this file. The scan begins below the text, at `top`.
    pub fn georgian_page(&mut self, sheet: &Sheet, scan: &Picture, top: f32) {
        const FIRST: u16 = 3;
        let mut letters: Vec<char> = Vec::new();
        for letter in sheet.runs.iter().flat_map(|run| run.text.chars()) {
            if !letters.contains(&letter) {
                letters.push(letter);
            }
        }
        let codes = |text: &str| {
            let code = |letter| letters.iter().position(|other| *other == letter);
            let codes = text.chars().filter_map(code);
            let codes = codes.map(|place| FIRST + place as u16);
            codes.flat_map(u16::to_be_bytes).collect()
        };
        let list = (FIRST..).zip(letters.iter().copied()).collect::<Vec<_>>();
        let font = self.write_wide_font("Sylfaen", "Identity-H", "Identity", 500.0, Some(&list));
        let image = self.scan_object(scan, Compression::Jpeg);
        let (width, height) = scan.size_in_points();
        let above = sheet.height - top;
        let place = Rect::new(0.0, above - height, width, above);
        self.wide_page(sheet, font, codes, Some((image, place)));
    }

    fn wide_page(
        &mut self,
        sheet: &Sheet,
        font: Ref,
        codes: impl Fn(&str) -> Vec<u8>,
        scan: Option<(Ref, Rect)>,
    ) {
        let mut content = Content::new();
        if let Some((_, place)) = scan {
            show_picture(&mut content, "Scan", place);
        }
        for run in &sheet.runs {
            show(&mut content, sheet, run, "Named", &codes(&run.text));
        }
        let parts = Parts {
            named: vec![("Named", font)],
            pictures: scan.iter().map(|(id, _)| ("Scan", *id)).collect(),
            ..Parts::default()
        };
        self.page(area(sheet), content, parts);
    }

    fn write_wide_font(
        &mut self,
        name: &str,
        encoding: &str,
        ordering: &'static str,
        width: f32,
        list: Option<&[(u16, char)]>,
    ) -> Ref {
        let [id, cid_font, descriptor, to_unicode] = [(); 4].map(|()| self.id());
        let name = Name(name.as_bytes());
        let mut font = self.pdf.type0_font(id);
        font.base_font(name)
            .encoding_predefined(Name(encoding.as_bytes()))
            .descendant_font(cid_font);
        if list.is_some() {
            font.to_unicode(to_unicode);
        }
        font.finish();
        self.pdf
            .cid_font(cid_font)
            .subtype(CidFontType::Type2)
            .base_font(name)
            .system_info(system(ordering))
            .font_descriptor(descriptor)
            .default_width(width);
        self.pdf
            .font_descriptor(descriptor)
            .name(name)
            .flags(FontFlags::SYMBOLIC)
            .bbox(Rect::new(0.0, -137.0, 1000.0, 859.0))
            .italic_angle(0.0)
            .ascent(859.0)
            .descent(-140.0)
            .cap_height(709.0)
            .stem_v(78.0);
        if let Some(list) = list {
            let mut map = UnicodeCmap::new(Name(b"Letters"), system(ordering));
            for (code, letter) in list {
                map.pair(*code, *letter);
            }
            self.pdf.cmap(to_unicode, &map.finish());
        }
        id
    }
}

fn system(ordering: &'static str) -> SystemInfo<'static> {
    SystemInfo {
        registry: Str(b"Adobe"),
        ordering: Str(ordering.as_bytes()),
        supplement: 0,
    }
}

fn show(content: &mut Content, sheet: &Sheet, run: &Run, font: &str, text: &[u8]) {
    content.begin_text();
    content.set_font(Name(font.as_bytes()), run.size);
    content.next_line(run.left, sheet.height - run.baseline);
    content.show(Str(text));
    content.end_text();
}

/// The name of a letter in the public list of Adobe.
fn letter_name(letter: char) -> String {
    const NAMES: [(char, &str); 57] = [
        ('ą', "aogonek"),
        ('ć', "cacute"),
        ('ę', "eogonek"),
        ('ł', "lslash"),
        ('ń', "nacute"),
        ('ś', "sacute"),
        ('ź', "zacute"),
        ('ż', "zdotaccent"),
        ('Ł', "Lslash"),
        ('Ś', "Sacute"),
        ('Ż', "Zdotaccent"),
        ('ó', "oacute"),
        ('č', "ccaron"),
        ('ě', "ecaron"),
        ('ř', "rcaron"),
        ('š', "scaron"),
        ('ž', "zcaron"),
        ('ů', "uring"),
        ('á', "aacute"),
        ('é', "eacute"),
        ('í', "iacute"),
        ('ý', "yacute"),
        ('«', "guillemotleft"),
        ('»', "guillemotright"),
        ('α', "alpha"),
        ('β', "beta"),
        ('γ', "gamma"),
        ('δ', "delta"),
        ('ε', "epsilon"),
        ('ζ', "zeta"),
        ('η', "eta"),
        ('θ', "theta"),
        ('ι', "iota"),
        ('κ', "kappa"),
        ('λ', "lambda"),
        ('μ', "uni03BC"),
        ('ν', "nu"),
        ('ξ', "xi"),
        ('ο', "omicron"),
        ('π', "pi"),
        ('ρ', "rho"),
        ('σ', "sigma"),
        ('ς', "sigma1"),
        ('τ', "tau"),
        ('υ', "upsilon"),
        ('φ', "phi"),
        ('χ', "chi"),
        ('ψ', "psi"),
        ('ω', "omega"),
        ('ά', "alphatonos"),
        ('έ', "epsilontonos"),
        ('ή', "etatonos"),
        ('ί', "iotatonos"),
        ('ό', "omicrontonos"),
        ('ύ', "upsilontonos"),
        ('ώ', "omegatonos"),
        ('Ω', "uni03A9"),
    ];
    let number = match letter {
        'А'..='Е' => 10_017 + letter as u32 - 'А' as u32,
        'Ж'..='Я' => 10_024 + letter as u32 - 'Ж' as u32,
        'а'..='е' => 10_065 + letter as u32 - 'а' as u32,
        'ж'..='я' => 10_072 + letter as u32 - 'ж' as u32,
        'Ё' => 10_023,
        'ё' => 10_071,
        _ => {
            let known = NAMES.iter().find(|(known, _)| *known == letter);
            return known.map_or_else(
                || format!("uni{:04X}", letter as u32),
                |(_, name)| (*name).to_owned(),
            );
        }
    };
    format!("afii{number}")
}
