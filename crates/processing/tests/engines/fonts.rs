//! Fonts that a PDF names and does not contain. No letter may vanish without a
//! word, neither from the page nor from the text.

use std::path::{Path, PathBuf};

use depaper_processing::{
    ArchiveFiles, Mode, Output, PagePicture, Preview, Processed, Settings, Source, Stop,
    ThumbnailSettings,
};

use crate::common::*;

fn picture(name: &'static str, page: usize) -> PagePicture {
    let preview = Preview {
        page,
        width: 2400,
        height: 3400,
        pixels: None,
    };
    let file = &sample(name).file;
    let drawn = PROCESSING.picture(file, Source::Pdf, preview, &Stop::default());
    drawn.unwrap()
}

fn gray(picture: &PagePicture) -> image::GrayImage {
    let read = image::load_from_memory(&picture.webp).unwrap();
    read.into_luma8()
}

/// The dark points in the box of each word.
fn ink(picture: &image::GrayImage, facts: &depaper_test_documents::Page) -> Vec<usize> {
    let scale = picture.width() as f32 / facts.width;
    let count = |word: &depaper_test_documents::Word| {
        let across = (word.left * scale) as u32..(word.right * scale) as u32;
        let down = (word.top * scale) as u32..(word.bottom * scale) as u32;
        let points = down.flat_map(|y| across.clone().map(move |x| (x, y)));
        let is_dark = |(x, y): &(u32, u32)| picture.get_pixel(*x, *y).0[0] < 128;
        points.filter(is_dark).count()
    };
    facts.words.iter().map(count).collect()
}

/// The last page of these files has the fonts, and the other ones only name
/// them.
#[test]
fn letters_outside_of_western_europe_look_as_with_the_font() {
    for name in ["named-cyrillic.pdf", "named-polish.pdf", "named-greek.pdf"] {
        let pages = &sample(name).facts.pages;
        let last = pages.len() - 1;
        let right = gray(&picture(name, last));
        let wanted = ink(&right, &pages[last]);
        for (page, facts) in pages[..last].iter().enumerate() {
            let drawn = gray(&picture(name, page));
            assert_eq!(drawn.dimensions(), right.dimensions());
            let there = ink(&drawn, facts);
            for ((there, wanted), word) in there.iter().zip(&wanted).zip(&facts.words) {
                let difference = there.abs_diff(*wanted);
                assert!(
                    difference * 5 <= *wanted + 25,
                    "{name}: {word:?} {there} {wanted}"
                );
            }
        }
    }
}

#[test]
fn such_a_page_gets_an_archive_file_with_all_words() {
    for name in ["named-cyrillic.pdf", "named-polish.pdf", "named-greek.pdf"] {
        let processed = process(name, always);
        let archive = assert_archive(&processed, Output::PdfA2);
        let facts = &sample(name).facts;
        assert_near(found(words(facts), &see(&archive).text), 1.0, 0.0);
        assert_near(found(words(facts), &processed.text), 1.0, 0.0);
        let pages = &processed.report.pages;
        let is_picture = |page: &depaper_processing::PageReport| page.picture.is_some();
        assert!(is_picture(&pages[0]) && !is_picture(pages.last().unwrap()));
    }
}

#[test]
fn japanese_letters_can_be_read_from_the_picture() {
    let processed = process("named-japanese.pdf", |settings| {
        settings.mode = Mode::Force;
        always(settings);
    });
    assert_archive(&processed, Output::PdfA2);
    let facts = &sample("named-japanese.pdf").facts;
    let read: String = processed.text.split_whitespace().collect();
    let wanted: String = words(facts).concat();
    let there = wanted.chars().filter(|letter| read.contains(*letter));
    let part = there.count() as f64 / wanted.chars().count() as f64;
    assert!(part > 0.95, "{part}: {read}");
}

/// The recognition does not know Czech here, and reads "castka".
#[test]
fn a_short_text_is_not_replaced_by_a_worse_reading() {
    let name = "named-czech-short.pdf";
    let wanted = words(&sample(name).facts).join(" ");
    for mode in [Mode::Auto, Mode::Redo] {
        let processed = process(name, |settings| settings.mode = mode);
        assert_eq!(processed.text, wanted, "{mode:?}");
        let archive = assert_archive(&processed, Output::PdfA2);
        assert_eq!(see(&archive).text.trim(), wanted);
    }
}

/// No free font of Depaper has Georgian letters. The scan below them is read.
#[test]
fn a_page_with_missing_letters_gets_no_archive_file() {
    let name = "named-georgian.pdf";
    let facts = &sample(name).facts;
    for mode in [Mode::Auto, Mode::Off, Mode::Redo, Mode::Force] {
        for output in [Output::PdfA2, Output::Pdf] {
            let processed = process(name, |settings| {
                settings.mode = mode;
                settings.archive_files = ArchiveFiles::Always;
                settings.output = output;
            });
            let case = format!("{mode:?} {output:?}: {}", processed.report);
            let least = if mode == Mode::Off { 0.08 } else { 1.0 };
            assert!(found(words(facts), &processed.text) >= least, "{case}");
            assert!(processed.text.starts_with("მიღებულია"), "{case}");
            // A normal PDF can keep the page with the name of the font.
            if output == Output::Pdf {
                assert!(processed.archive.is_some(), "{case}");
                continue;
            }
            assert!(processed.archive.is_none(), "{case}");
            assert!(case.contains("page 1: 18 letters are missing"), "{case}");
            assert!(case.contains("Sylfaen"), "{case}");
        }
    }
}

#[test]
fn without_the_free_fonts_no_letter_vanishes_in_silence() {
    let poor = processing(|programs, _| programs.fonts.clear());
    let read = |name, change: fn(&mut depaper_processing::Settings)| {
        let file = &sample(name).file;
        let processed = poor.process(file, Source::Pdf, &settings(change), &Stop::default());
        processed.unwrap()
    };
    for name in [
        "named-cyrillic.pdf",
        "named-polish.pdf",
        "named-greek.pdf",
        "named-japanese.pdf",
    ] {
        let processed = read(name, always);
        assert!(processed.archive.is_none(), "{name}");
        let report = processed.report.to_string();
        assert!(
            report.contains("there is no archive file"),
            "{name}: {report}"
        );
        let facts = &sample(name).facts;
        assert_near(found(words(facts), &processed.text), 1.0, 0.0);
    }
    let short = read("named-czech-short.pdf", |_| {});
    assert_eq!(short.text, "Příloha č. 7, částka za běžné zboží");
    assert!(short.archive.is_none());
    // The own fonts of PDFium are enough for English.
    assert!(read("text-base-fonts.pdf", always).archive.is_some());
}

/// A piece of a line, and the font that shows it.
type Piece<'a> = (&'a str, &'a [u8]);

/// One font of a page. `entries` are those that make the difference.
struct Named<'a> {
    entries: &'a str,
    /// The entry `Flags`, or no descriptor at all.
    flags: Option<u32>,
    /// The table for the text.
    table: &'a [(u8, &'a str)],
}

impl Named<'_> {
    fn copy(&self) -> Named<'_> {
        Named { ..*self }
    }
}

const PLAIN: &str = "H";

/// A PDF with one page. No font is in the file. The font `H` is Helvetica, and
/// the other ones have the names `A`, `B` and so on.
fn page_of(folder: &Path, name: &str, fonts: &[Named<'_>], lines: &[&[Piece<'_>]]) -> PathBuf {
    let mut content = String::from("BT 16 TL 40 780 Td\n");
    for line in lines {
        for (font, codes) in *line {
            let codes: String = codes.iter().map(|code| format!("{code:02X}")).collect();
            content += &format!("/{font} 12 Tf <{codes}> Tj\n");
        }
        content += "T*\n";
    }
    let stream = |content: &str| {
        let length = content.len();
        format!("<</Length {length}>>stream\n{content}\nendstream")
    };
    let content = stream(&(content + "ET"));
    let helvetica = "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>";
    let mut objects = vec![
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>".to_owned(),
        String::new(),
        content,
        helvetica.to_owned(),
    ];
    let mut list = String::from("/H 5 0 R");
    for (index, font) in fonts.iter().enumerate() {
        let mut entries = format!("/Type/Font{}", font.entries);
        if let Some(flags) = font.flags {
            objects.push(format!(
                "<</Type/FontDescriptor/FontName/Missing/Flags {flags}/FontBBox[0 -200 1000 900]\
                 /ItalicAngle 0/Ascent 900/Descent -200/CapHeight 700/StemV 80>>"
            ));
            entries += &format!("/FontDescriptor {} 0 R", objects.len());
        }
        let is_long = font.entries.contains("/Type0");
        if !font.table.is_empty() {
            let digits = if is_long { 4 } else { 2 };
            let units = |text: &str| -> String {
                let units = text.encode_utf16().map(|unit| format!("{unit:04X}"));
                units.collect()
            };
            let pairs = font.table.iter();
            let pairs: String = pairs
                .map(|(code, text)| format!("<{code:0digits$X}><{}>\n", units(text)))
                .collect();
            objects.push(stream(&format!(
                "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /A def \
                 /CMapType 2 def 1 begincodespacerange <{}><{}> endcodespacerange \
                 {} beginbfchar\n{pairs}endbfchar endcmap end end",
                "0".repeat(digits),
                "F".repeat(digits),
                font.table.len()
            )));
            entries += &format!("/ToUnicode {} 0 R", objects.len());
        }
        if !is_long {
            entries += &format!("/FirstChar 0/LastChar 255/Widths[{}]", "600 ".repeat(256));
        }
        objects.push(format!("<<{entries}>>"));
        let letter = char::from(b'A' + index as u8);
        list += &format!("/{letter} {} 0 R", objects.len());
    }
    objects[2] = format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<<{list}>>>>>>");
    let file = folder.join(name);
    std::fs::write(&file, crate::archive::pdf_of(&objects)).unwrap();
    file
}

fn read(file: &Path, change: impl FnOnce(&mut Settings)) -> Processed {
    let processed = PROCESSING.process(file, Source::Pdf, &settings(change), &Stop::default());
    processed.unwrap()
}

fn drawn(file: &Path) -> image::GrayImage {
    let preview = Preview {
        page: 0,
        width: 2480,
        height: 3508,
        pixels: None,
    };
    let drawn = PROCESSING.picture(file, Source::Pdf, preview, &Stop::default());
    gray(&drawn.unwrap())
}

const DOSE: [Piece<'_>; 5] = [
    (PLAIN, b"Dose: 5 "),
    ("A", b"m"),
    (PLAIN, b"g, not more than "),
    ("A", b"\xa3"),
    (PLAIN, b" 3 times"),
];

/// Give the test font just two signs in a Windows symbol table. The numbers
/// and advances are those of µ and ≤ in the bundled Liberation Sans.
fn embedded_signs(
    folder: &Path,
    name: &str,
    descriptor: &str,
    subset: bool,
    table: bool,
    graphics: bool,
) -> PathBuf {
    use read_fonts::{FontRef, TableProvider, types::GlyphId};
    let original = include_bytes!("../../../test-documents/fonts/LiberationSans-Regular.ttf");
    let mut font = original.to_vec();
    let face = FontRef::new(original).unwrap();
    let metrics = face.hmtx().unwrap();
    let em = u32::from(face.head().unwrap().units_per_em());
    let width = |id| {
        let advance = metrics.advance(GlyphId::new(id)).unwrap();
        ((u32::from(advance) * 1000 + em / 2) / em).to_string()
    };
    // The regular text is embedded too. No page needs to become a picture.
    let latin: Vec<_> = (3..=97).map(width).collect();
    let mut records = font[12..].as_chunks::<16>().0.iter();
    let cmap = records.find(|row| row.starts_with(b"cmap")).unwrap();
    let at = u32::from_be_bytes(cmap[8..12].try_into().unwrap()) as usize;
    let (a, b) = if subset { (1, 2) } else { (109, 163) };
    // One subtable in format 6.
    let mut words = vec![0_u16, 1, 3, 0, 0, 12, 6, 522, 0, 0xf000, 256];
    words.resize(11 + 256, 0);
    words[11 + a] = 119;
    words[11 + b] = 2140;
    let bytes = words
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .collect::<Vec<_>>();
    font[at..at + bytes.len()].copy_from_slice(&bytes);
    let stream = |data: &[u8]| {
        let mut bytes = format!("<</Length {}>>stream\n", data.len()).into_bytes();
        bytes.extend(data);
        bytes.extend(b"\nendstream");
        bytes
    };
    let line = format!(
        "BT 40 780 Td /H 12 Tf (Dose: 5 ) Tj /A 12 Tf <{a:02X}> Tj \
                        /H 12 Tf (g, not more than ) Tj /A 12 Tf <{b:02X}> Tj /H 12 Tf ( 3 times) Tj ET"
    );
    let line = if graphics {
        "BT 40 780 Td /H 12 Tf (Dose: 5 ) Tj /S gs (m) Tj /H 12 Tf (g) Tj ET".to_string()
    } else {
        line
    };
    let mut widths = vec![String::from("0"); 256];
    widths[a] = width(119);
    widths[b] = width(2140);
    let mapped = if table { "/ToUnicode 8 0 R" } else { "" };
    let objects = [
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</ExtGState<</S<</Font[5 0 R 12]>>>>/Font<</H 9 0 R/A 5 0 R>>>>>>"
            .to_vec(),
        stream(line.as_bytes()),
        format!(
            "<</Type/Font/Subtype/TrueType/BaseFont/{name}/FirstChar 0/LastChar 255\
                  /Widths[{}]/FontDescriptor 6 0 R{mapped}>>",
            widths.join(" ")
        )
        .into_bytes(),
        format!(
            "<</Type/FontDescriptor/FontName/{descriptor}/Flags 4/FontBBox[0 -200 1000 900]\
                  /ItalicAngle 0/Ascent 900/Descent -200/CapHeight 700/StemV 80/FontFile2 7 0 R>>"
        )
        .into_bytes(),
        stream(&font),
        stream(
            b"begincmap 1 begincodespacerange <00><FF> endcodespacerange \
                 2 beginbfchar <6D><03BC> <A3><2264> endbfchar endcmap",
        ),
        format!(
            "<</Type/Font/Subtype/TrueType/BaseFont/LiberationSans/Encoding/WinAnsiEncoding\
                  /FirstChar 32/LastChar 126/Widths[{}]/FontDescriptor 10 0 R>>",
            latin.join(" ")
        )
        .into_bytes(),
        b"<</Type/FontDescriptor/FontName/LiberationSans/Flags 32/FontBBox[-544 -303 1301 980]\
             /ItalicAngle 0/Ascent 905/Descent -212/CapHeight 688/StemV 80/FontFile2 11 0 R>>"
            .to_vec(),
        stream(original),
    ];
    let file = folder.join(format!("{name}-{subset}-{table}.pdf"));
    std::fs::write(&file, crate::archive::pdf_of(&objects)).unwrap();
    file
}

#[test]
fn private_codes_in_an_embedded_font_do_not_change_a_dose() {
    let folder = folder("embedded-signs");
    for (name, subset, table, signs) in [
        ("SymbolMT", false, true, "μ≤"),
        ("SymbolMT", false, false, "µ≤"),
        ("Plates", false, false, "��"),
        ("ABCDEF+SymbolMT", true, false, "��"),
    ] {
        let file = embedded_signs(&folder, name, name, subset, table, false);
        let result = read(&file, always);
        let report = result.report.to_string();
        let mut signs = signs.chars();
        let line = format!(
            "Dose: 5 {}g, not more than {} 3 times",
            signs.next().unwrap(),
            signs.next().unwrap()
        );
        assert_eq!(result.text, line, "{name} {table}: {report}");
        if line.contains('�') {
            assert!(
                report.contains("page 1: 2 letters have no known meaning")
                    && report.contains(name.split('+').next_back().unwrap()),
                "{report}"
            );
        }
        assert!(result.report.pages[0].picture.is_none(), "{report}");
        let archive = assert_archive(&result, Output::PdfA2);
        assert!(drawn(&file) == drawn(&archive), "{report}");
        assert_eq!(see(&archive).text.trim(), line);
        let text_only = read(&file, |settings| {
            settings.archive_files = ArchiveFiles::Never
        });
        assert_eq!(text_only.text, line, "{}", text_only.report);
    }
}

/// "5 µg" must not become "5 mg", neither in the picture nor in the text.
#[test]
fn the_signs_of_symbol_are_right_for_all_spellings_of_its_name() {
    let folder = folder("symbol");
    let right = page_of(
        &folder,
        "right.pdf",
        &[Named {
            entries: "/Subtype/Type1/BaseFont/Symbol",
            flags: None,
            table: &[],
        }],
        &[&DOSE],
    );
    let right = drawn(&right);
    for (index, (kind, name, more, flags, table)) in [
        ("TrueType", "SymbolMT", "", Some(4), &[][..]),
        ("TrueType", "ABCDEF+SymbolMT", "", Some(4), &[]),
        ("TrueType", "Symbol", "", Some(4), &[]),
        ("TrueType", "SymbolMT,Bold", "", Some(4), &[]),
        (
            "TrueType",
            "SymbolMT",
            "/Encoding/WinAnsiEncoding",
            Some(32),
            &[],
        ),
        // The letters of the keys, and codes for the use of the font alone.
        (
            "TrueType",
            "SymbolMT",
            "",
            Some(4),
            &[(0x6d, "m"), (0xa3, "\u{f0a3}")],
        ),
        (
            "TrueType",
            "SymbolMT",
            "",
            Some(4),
            &[(0x6d, "\u{3bc}"), (0xa3, "≤")],
        ),
        ("Type1", "SymbolMT", "", None, &[]),
        ("Type1", "Symbol,Bold", "", Some(4), &[]),
        ("Type1", "Symbol-Regular", "", Some(4), &[]),
        ("Type1", "ABCDEF+Symbol", "", Some(4), &[]),
        (
            "Type1",
            "Symbol",
            "/Encoding<</Differences[109/mu]>>",
            Some(4),
            &[],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let case = format!("{kind} {name} {more} {table:?}");
        let font = Named {
            entries: &format!("/Subtype/{kind}/BaseFont/{name}{more}"),
            flags,
            table,
        };
        let file = page_of(&folder, &format!("{index}.pdf"), &[font], &[&DOSE]);
        assert!(drawn(&file) == right, "{case}");
        let wanted = "Dose: 5 µg, not more than ≤ 3 times";
        for change in [|_: &mut Settings| {}, always] {
            let processed = read(&file, change);
            let text = processed.text.replace('\u{3bc}', "µ");
            assert_eq!(text, wanted, "{case}: {}", processed.report);
            assert_eq!(processed.report.warnings, [""; 0], "{case}");
        }
        let processed = read(&file, always);
        let archive = assert_archive(&processed, Output::PdfA2);
        let text = see(&archive).text.replace('\u{3bc}', "µ");
        assert_eq!(text.trim(), wanted, "{case}");
    }
}

/// The ink of one sign, stretched to a square of the same size for all signs.
fn shape(picture: &image::GrayImage, row: u32, column: u32) -> Vec<u8> {
    const SIDE: u32 = 24;
    let scale = picture.width() as f32 / 595.0;
    // The places of `page_of`, with a width of 600 for each code.
    let left = ((40.0 + 7.2 * 2.0 * column as f32 - 2.0) * scale) as u32;
    let top = ((842.0 - 780.0 + 16.0 * row as f32 - 11.0) * scale) as u32;
    let (width, height) = ((13.0 * scale) as u32, (15.5 * scale) as u32);
    let is_dark = |x: u32, y: u32| picture.get_pixel(left + x, top + y).0[0] < 128;
    let points = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let points: Vec<_> = points.filter(|(x, y)| is_dark(*x, *y)).collect();
    assert!(!points.is_empty(), "nothing at {row}, {column}");
    let bounds = |values: &mut dyn Iterator<Item = u32>| {
        let (least, most) = values.fold((u32::MAX, 0), |(a, b), v| (a.min(v), b.max(v)));
        (least, most - least + 1)
    };
    let (x, wide) = bounds(&mut points.iter().map(|point| point.0));
    let (y, high) = bounds(&mut points.iter().map(|point| point.1));
    let cut = image::imageops::crop_imm(picture, left + x, top + y, wide, high).to_image();
    // The ratio of width and height is not a part of the shape.
    let filter = image::imageops::FilterType::Triangle;
    let small = image::imageops::resize(&cut, SIDE, SIDE, filter);
    // Thin lines at nearly the same place count as the same.
    image::imageops::blur(&small, 1.0).into_raw()
}

/// Liberation Serif has some signs of the font Symbol too. The sign that PDFium
/// draws for a code looks more like the right one than like all others.
#[test]
fn the_picture_shows_the_right_sign_for_each_code() {
    const SIGNS: [(u8, char); 30] = [
        (0x44, 'Δ'),
        (0x46, 'Φ'),
        (0x47, 'Γ'),
        (0x50, 'Π'),
        (0x51, 'Θ'),
        (0x53, 'Σ'),
        (0x57, 'Ω'),
        (0x58, 'Ξ'),
        (0x59, 'Ψ'),
        (0x61, 'α'),
        (0x62, 'β'),
        (0x64, 'δ'),
        (0x65, 'ε'),
        (0x67, 'γ'),
        (0x6c, 'λ'),
        (0x6d, 'µ'),
        (0x70, 'π'),
        (0x71, 'θ'),
        (0x73, 'σ'),
        (0x77, 'ω'),
        (0xa3, '≤'),
        (0xa5, '∞'),
        (0xb1, '±'),
        (0xb3, '≥'),
        (0xb4, '×'),
        (0xb8, '÷'),
        (0xb9, '≠'),
        (0xbb, '≈'),
        (0xd6, '√'),
        (0xf2, '∫'),
    ];
    let folder = folder("signs");
    let first = b'!';
    let names = SIGNS.map(|(_, sign)| format!("/uni{:04X}", u32::from(sign)));
    let letters = format!(
        "/Subtype/Type1/BaseFont/Times-Roman/Encoding<</Differences[{first}{}]>>",
        names.concat()
    );
    let spaced = |codes: &mut dyn Iterator<Item = u8>| -> Vec<u8> {
        codes.flat_map(|code| [code, b' ']).collect()
    };
    let known = spaced(&mut (first..).take(SIGNS.len()));
    let signs = spaced(&mut SIGNS.iter().map(|(code, _)| *code));
    let fonts = [
        Named {
            entries: &letters,
            flags: Some(32),
            table: &[],
        },
        Named {
            entries: "/Subtype/TrueType/BaseFont/SymbolMT",
            flags: Some(4),
            table: &[],
        },
    ];
    let lines: [&[Piece<'_>]; 2] = [&[("A", &known)], &[("B", &signs)]];
    let picture = drawn(&page_of(&folder, "signs.pdf", &fonts, &lines));
    let shapes = |row| (0..SIGNS.len() as u32).map(move |column| (row, column));
    let known: Vec<_> = shapes(0)
        .map(|(row, column)| shape(&picture, row, column))
        .collect();
    for ((row, column), (code, sign)) in shapes(1).zip(SIGNS) {
        let there = shape(&picture, row, column);
        let distance = |known: &Vec<u8>| -> u64 {
            let pairs = known.iter().zip(&there);
            pairs.map(|(a, b)| u64::from(a.abs_diff(*b)).pow(2)).sum()
        };
        let nearest = (0..SIGNS.len()).min_by_key(|index| distance(&known[*index]));
        let nearest = SIGNS[nearest.unwrap()].1;
        assert_eq!(nearest, sign, "{code:x}");
    }
}

#[test]
fn the_signs_of_zapf_dingbats_are_right_for_all_spellings_of_its_name() {
    let folder = folder("dingbats");
    let codes = b"3 l n s";
    let line: [Piece<'_>; 2] = [(PLAIN, b"Paid "), ("A", codes)];
    let mut pictures = Vec::new();
    for (index, (kind, name, more, flags)) in [
        ("Type1", "ZapfDingbats", "", None),
        (
            "TrueType",
            "ZapfDingbats",
            "/Encoding/WinAnsiEncoding",
            Some(32),
        ),
        ("Type1", "ITCZapfDingbats", "", Some(4)),
        ("Type1", "ABCDEF+ZapfDingbats", "", Some(4)),
        ("Type1", "ZapfDingbats,Bold", "", Some(4)),
    ]
    .into_iter()
    .enumerate()
    {
        let font = Named {
            entries: &format!("/Subtype/{kind}/BaseFont/{name}{more}"),
            flags,
            table: &[],
        };
        let file = page_of(&folder, &format!("{index}.pdf"), &[font], &[&line]);
        let processed = read(&file, always);
        assert_eq!(
            processed.text, "Paid ✓ ● ■ ▲",
            "{name}: {}",
            processed.report
        );
        assert_archive(&processed, Output::PdfA2);
        pictures.push(drawn(&file));
    }
    assert!(pictures.iter().all(|picture| *picture == pictures[0]));
    // A disk, a square and a triangle fill different parts of their frame.
    let line: [Piece<'_>; 1] = [("A", b"l n s")];
    let font = Named {
        entries: "/Subtype/TrueType/BaseFont/ZapfDingbats",
        flags: Some(4),
        table: &[],
    };
    let picture = drawn(&page_of(&folder, "shapes.pdf", &[font], &[&line]));
    for (column, wanted) in [(0, 0.785), (1, 1.0), (2, 0.5)] {
        let shape = shape(&picture, 0, column);
        let dark = shape.iter().filter(|point| **point < 128).count();
        assert_near(dark as f64 / shape.len() as f64, wanted, 0.06);
    }
}

/// Nobody knows which signs these are. A viewer shows the letters of the keys.
#[test]
fn a_sign_without_a_meaning_is_named_and_makes_no_archive_file() {
    let folder = folder("unknown-signs");
    let wingdings = "/Subtype/TrueType/BaseFont/Wingdings-Regular/Encoding/WinAnsiEncoding";
    for (index, (entries, flags, table)) in [
        ("/Subtype/TrueType/BaseFont/Wingdings", Some(4), &[][..]),
        (wingdings, Some(32), &[]),
        // The letter of the key, and not the sign.
        (wingdings, Some(32), &[(0x6d, "m"), (0xa3, "£")]),
        ("/Subtype/TrueType/BaseFont/ABCDEF+Webdings", Some(4), &[]),
        ("/Subtype/TrueType/BaseFont/Plates", Some(4), &[]),
        ("/Subtype/Type1/BaseFont/Plates", Some(4), &[]),
        ("/Subtype/Type1/BaseFont/Plates", None, &[]),
        (
            "/Subtype/Type1/BaseFont/Plates/Encoding<</Differences[109/g1 163/g2]>>",
            Some(4),
            &[],
        ),
        (
            "/Subtype/TrueType/BaseFont/Plates/Encoding/MacExpertEncoding",
            Some(4),
            &[],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let font = |table| Named {
            entries,
            flags,
            table,
        };
        let name = entries.rsplit_once("/BaseFont/").unwrap().1;
        let name = name
            .split('/')
            .next()
            .unwrap()
            .trim_start_matches("ABCDEF+");
        // One sign in a line is enough.
        let short: [Piece<'_>; 2] = [(PLAIN, b"Size "), ("A", b"m")];
        for (line, wanted, count) in [
            (
                &DOSE[..],
                "Dose: 5 \u{fffd}g, not more than \u{fffd} 3 times",
                2,
            ),
            (&short[..], "Size \u{fffd}", 1),
        ] {
            let file = page_of(
                &folder,
                &format!("{index}-{count}.pdf"),
                &[font(table)],
                &[line],
            );
            let modes = [Mode::Auto, Mode::Off, Mode::Redo, Mode::Force];
            let modes = if index == 0 { &modes[..] } else { &modes[..1] };
            for &mode in modes {
                for archive_files in [ArchiveFiles::Always, ArchiveFiles::Never] {
                    let processed = read(&file, |settings| {
                        settings.mode = mode;
                        settings.archive_files = archive_files;
                    });
                    let report = processed.report.to_string();
                    let case = format!("{entries} {table:?} {mode:?} {archive_files:?}: {report}");
                    assert_eq!(processed.text, wanted, "{case}");
                    assert!(processed.archive.is_none(), "{case}");
                    let unknown = format!("page 1: {count} letters have no known meaning");
                    assert!(report.contains(&unknown), "{case}");
                    assert!(report.contains(name), "{case}");
                    if archive_files == ArchiveFiles::Always {
                        let missing = format!("page 1: {count} letters are missing");
                        assert!(report.contains(&missing), "{case}");
                    }
                }
            }
        }
    }
}

/// The table for the text says what the codes mean, so the page shows these
/// letters and not those of the keys.
#[test]
fn own_codes_with_a_table_are_drawn_as_the_table_says() {
    let folder = folder("own-codes");
    let table: &[(u8, &str)] = &[(0x6d, "µ"), (0xa3, "≤")];
    let names = "/Encoding<</Differences[109/mu 163/lessequal]>>";
    let right = Named {
        entries: &format!("/Subtype/Type1/BaseFont/Plates{names}"),
        flags: Some(32),
        table: &[],
    };
    let right = drawn(&page_of(&folder, "right.pdf", &[right], &[&DOSE]));
    for (index, entries) in [
        "/Subtype/TrueType/BaseFont/Plates",
        "/Subtype/Type1/BaseFont/Plates",
        "/Subtype/Type1/BaseFont/Plates/Encoding<</Differences[109/g1 163/g2]>>",
    ]
    .into_iter()
    .enumerate()
    {
        let font = Named {
            entries,
            flags: Some(4),
            table,
        };
        let file = page_of(&folder, &format!("{index}.pdf"), &[font], &[&DOSE]);
        assert!(drawn(&file) == right, "{entries}");
        let processed = read(&file, always);
        assert_eq!(processed.text, "Dose: 5 µg, not more than ≤ 3 times");
        assert_archive(&processed, Output::PdfA2);
    }
}

/// One line of figures in each common Windows face. Each pitch is in the
/// PDF. No font program is embedded in the input.
fn figures_in_windows_fonts(folder: &Path, change: impl FnOnce(&mut Vec<String>)) -> PathBuf {
    let mut objects = vec![
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>".to_owned(),
        String::new(),
        String::new(),
    ];
    let mut fonts = String::new();
    let mut text = String::new();
    let mut y = 780;
    for (name, space, pitch, flags) in [
        ("Arial", 278, 556, 32),
        ("TimesNewRomanPS", 250, 500, 34),
        ("CourierNewPS", 600, 600, 33),
    ] {
        for style in ["", "-Bold", "-Italic", "-BoldItalic"] {
            let face = format!("{name}{style}MT");
            let angle = if style.contains("Italic") { -12 } else { 0 };
            let flags = flags | if angle == 0 { 0 } else { 64 };
            let weight = if style.contains("Bold") { 700 } else { 400 };
            let descriptor = objects.len() + 1;
            objects.push(format!(
                "<</Type/FontDescriptor/FontName/{face}/Flags {flags}/FontWeight {weight}\
                 /FontBBox[-600 -300 1500 1000]/ItalicAngle {angle}/Ascent 900/Descent -200\
                 /CapHeight 700/StemV 80>>"
            ));
            let widths = format!(
                "{space} {}{}",
                "0 ".repeat(15),
                format!("{pitch} ").repeat(10)
            );
            objects.push(format!(
                "<</Type/Font/Subtype/TrueType/BaseFont/{face}/Encoding/WinAnsiEncoding\
                 /FontDescriptor {descriptor} 0 R/FirstChar 32/LastChar 57/Widths[{widths}]>>"
            ));
            let id = objects.len();
            fonts.push_str(&format!("/F{id} {id} 0 R "));
            text.push_str(&format!("BT /F{id} 14 Tf 50 {y} Td (01234 56789) Tj ET\n"));
            y -= 36;
        }
    }
    objects[2] =
        format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<<{fonts}>>>>>>");
    objects[3] = format!("<</Length {}>>stream\n{text}endstream", text.len());
    change(&mut objects);
    let file = folder.join("figures.pdf");
    std::fs::write(&file, crate::archive::pdf_of(&objects)).unwrap();
    file
}

#[test]
fn the_figures_of_missing_windows_fonts_stay_at_their_places() {
    let folder = folder("windows-figures");
    let file = figures_in_windows_fonts(&folder, |_| {});
    let source = std::fs::read(&file).unwrap();
    let preview = drawn(&file);
    let before = see(&file);
    assert_eq!(before.pages[0].words.len(), 24);
    for output in [Output::PdfA1, Output::PdfA2, Output::PdfA3] {
        let processed = read(&file, |settings| {
            always(settings);
            settings.output = output;
        });
        let report = processed.report.to_string();
        assert_eq!(std::fs::read(&file).unwrap(), source);
        assert!(processed.report.pages[0].picture.is_none(), "{report}");
        let archive = assert_archive(&processed, output);
        assert!(drawn(&archive) == preview, "{output:?}");
        let after = see(&archive);
        assert_eq!(after.text, before.text);
        assert_eq!(after.pages[0].words.len(), 24);
        for (i, (now, old)) in after.pages[0]
            .words
            .iter()
            .zip(&before.pages[0].words)
            .enumerate()
        {
            assert_eq!(now.text, old.text);
            assert_near(f64::from(now.left), f64::from(old.left), 0.01);
            assert_near(f64::from(now.right), f64::from(old.right), 0.01);
            // Poppler uses its own ascent and descent for an absent font.
            // The embedded one has the metrics in the descriptor of the PDF.
            let baseline = 842.0 - 780.0 + (i / 2) as f64 * 36.0;
            assert!(f64::from(old.top) < baseline && baseline < f64::from(old.bottom));
            assert_near(f64::from(now.top), baseline - 14.0 * 0.9, 0.01);
            assert_near(f64::from(now.bottom), baseline + 14.0 * 0.2, 0.01);
        }
        for name in ["Arial", "TimesNewRomanPS", "CourierNewPS"] {
            for style in ["", "-Bold", "-Italic", "-BoldItalic"] {
                assert!(
                    report.contains(&format!("in place of {name}{style}MT")),
                    "{report}"
                );
            }
        }
        // Twelve subsets for ten digits and a space. Keeping the whole
        // WinAnsi repertoire instead takes more than 300 kB.
        let bytes = std::fs::metadata(&archive).unwrap().len();
        assert!(bytes < 150_000, "{bytes}");
    }
}

#[test]
fn missing_windows_fonts_still_need_the_expected_face_and_widths() {
    let folder = folder("windows-wrong");
    for (index, from, to) in [
        (4, "/FontName/ArialMT", "/FontName/Arial-BoldMT"),
        (5, "556 556", "650 556"),
        (
            5,
            "/Encoding/WinAnsiEncoding",
            "/Encoding<</BaseEncoding/WinAnsiEncoding>>",
        ),
    ] {
        let file = figures_in_windows_fonts(&folder, |objects| {
            assert!(objects[index].contains(from));
            objects[index] = objects[index].replacen(from, to, 1);
        });
        let processed = read(&file, always);
        let report = processed.report.to_string();
        assert!(processed.report.pages[0].picture.is_some(), "{to} {report}");
        assert!(!report.contains("in place of"), "{to} {report}");
        assert_archive(&processed, Output::PdfA2);
    }
}

#[test]
fn missing_windows_fonts_do_not_mix_simple_and_composite_entries() {
    let folder = folder("windows-child");
    let file = figures_in_windows_fonts(&folder, |objects| {
        objects[5] = objects[5].replace(
            "/FirstChar",
            "/DescendantFonts [<</FontDescriptor 5 0 R>>]/FirstChar",
        );
    });
    let processed = read(&file, always);
    assert!(
        processed.report.pages[0].picture.is_some(),
        "{}",
        processed.report
    );
    assert_archive(&processed, Output::PdfA2);
}

#[test]
fn missing_windows_fonts_need_a_text_for_the_family() {
    let folder = folder("windows-family");
    let file = figures_in_windows_fonts(&folder, |objects| {
        objects[4] = objects[4].replace("/Flags", "/FontFamily 8 0 R/Flags");
    });
    let processed = read(&file, always);
    assert!(
        processed.report.pages[0].picture.is_some(),
        "{}",
        processed.report
    );
    assert_archive(&processed, Output::PdfA2);
}

#[test]
fn missing_windows_fonts_draw_alternate_hyphens_and_spaces() {
    let folder = folder("windows-spaces");
    let file = figures_in_windows_fonts(&folder, |objects| {
        objects.truncate(6);
        objects[2] =
            "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<</A 6 0 R>>>>>>".into();
        let text = "BT /A 14 Tf 50 780 Td (A\\255B\\240C) Tj ET\n";
        objects[3] = format!("<</Length {}>>stream\n{text}endstream", text.len());
        let mut widths = vec!["0"; 174 - 32];
        for (code, pitch) in [
            (65, "667"),
            (66, "667"),
            (67, "722"),
            (160, "278"),
            (173, "333"),
        ] {
            widths[code - 32] = pitch;
        }
        objects[5] = format!(
            "<</Type/Font/Subtype/TrueType/BaseFont/ArialMT/Encoding/WinAnsiEncoding/FontDescriptor 5 0 R/FirstChar 32/LastChar 173/Widths[{}]>>",
            widths.join(" ")
        );
    });
    let processed = read(&file, always);
    assert!(
        processed.report.pages[0].picture.is_none(),
        "{}",
        processed.report
    );
    let archive = assert_archive(&processed, Output::PdfA2);
    assert_eq!(see(&file).text, see(&archive).text);
    assert!(drawn(&file) == drawn(&archive));
}

#[test]
fn missing_windows_fonts_are_shared_only_by_pages_that_stay() {
    let folder = folder("windows-shared");
    let file = figures_in_windows_fonts(&folder, |objects| {
        objects.truncate(8);
        objects[1] = objects[1].replace("3 0 R]/Count 1", "3 0 R 9 0 R 11 0 R]/Count 3");
        let page = |id, font, group| {
            format!(
                "<</Type/Page/Parent 2 0 R/Contents {id} 0 R/Resources<</Font<</A {font} 0 R>>>>{group}>>"
            )
        };
        let stream = |words| {
            let text = format!("BT /A 14 Tf 50 780 Td ({words}) Tj ET\n");
            format!("<</Length {}>>stream\n{text}endstream", text.len())
        };
        // The group fails after copying the resource dictionary. No bold
        // subset or reference to it should survive the rollback.
        objects[2] = page(4, 8, "/Group<</S/Transparency/CS/Unknown>>");
        objects[3] = stream("01234");
        objects.push(page(10, 6, ""));
        objects.push(stream("12345"));
        objects.push(page(12, 13, ""));
        objects.push(stream("67890 Caf\\351"));
        // A second dictionary for the same face adds letters on a later page.
        let mut widths = vec!["0"; 234 - 58];
        for (code, pitch) in [(67, "722"), (97, "556"), (102, "278"), (233, "556")] {
            widths[code - 58] = pitch;
        }
        objects.push(
            objects[5]
                .replace("LastChar 57", "LastChar 233")
                .replace("]>>", &format!(" {}]>>", widths.join(" "))),
        );
    });
    let processed = read(&file, always);
    let report = processed.report.to_string();
    assert!(report.contains("a color space is damaged"), "{report}");
    assert!(!report.contains("in place of Arial-BoldMT"), "{report}");
    assert_eq!(report.matches("in place of ArialMT").count(), 1, "{report}");
    assert!(processed.report.pages[0].picture.is_some());
    assert!(
        processed.report.pages[1..]
            .iter()
            .all(|page| page.picture.is_none()),
        "{report}"
    );
    let archive = assert_archive(&processed, Output::PdfA2);
    let seen = see(&archive);
    assert_eq!(seen.pages.len(), 3);
    assert_eq!(seen.pages[1].words[0].text, "12345");
    assert_eq!(seen.pages[2].words[0].text, "67890");
    assert_eq!(seen.pages[2].words[1].text, "Café");
}

#[test]
fn the_name_of_an_installed_font_is_not_permission_to_embed_it() {
    let folder = folder("windows-local");
    let mut font =
        include_bytes!("../../../test-documents/fonts/LiberationSans-Regular.ttf").to_vec();
    font.extend_from_slice(b"local build");
    std::fs::write(folder.join("LiberationSans-Regular.ttf"), font).unwrap();
    let file = figures_in_windows_fonts(&folder, |_| {});
    let local = processing(|programs, _| programs.fonts.insert(0, folder));
    let processed = local
        .process(&file, Source::Pdf, &settings(always), &Stop::default())
        .unwrap();
    let report = processed.report.to_string();
    assert!(report.contains("ArialMT is not embedded"), "{report}");
    assert!(!report.contains("in place of"), "{report}");
    assert_archive(&processed, Output::PdfA2);
}

/// The table for the text and the encoding do not agree, so nobody knows which
/// letter the page shows with the real font.
#[test]
fn a_file_that_contradicts_itself_gets_no_archive_file() {
    // PDFium has another name for the second one.
    for kind in ["TrueType", "Type1"] {
        let font = Named {
            entries: &format!("/Subtype/{kind}/BaseFont/ArialMT/Encoding/WinAnsiEncoding"),
            flags: Some(32),
            table: &[(0x6d, "µ"), (0xa3, "≤")],
        };
        let file = page_of(&folder("contradiction"), "a.pdf", &[font], &[&DOSE]);
        let processed = read(&file, always);
        assert_eq!(processed.text, "Dose: 5 µg, not more than ≤ 3 times");
        let report = processed.report.to_string();
        assert!(processed.archive.is_none(), "{report}");
        assert!(report.contains("does not contain ArialMT"), "{report}");
    }
}

/// A font for codes of two bytes, as many programs write it today.
fn long(name: &str, encoding: &str, order: &str) -> String {
    let widths = if encoding == "Identity-H" {
        "/W[80[600]132[600]]"
    } else {
        ""
    };
    format!(
        "/Subtype/Type0/BaseFont/{name}/Encoding/{encoding}/DescendantFonts[<</Type/Font\
         /Subtype/CIDFontType2/BaseFont/{name}/CIDSystemInfo<</Registry(Adobe)/Ordering({order})\
         /Supplement 0>>/DW 1000{widths}/FontDescriptor<</Type/FontDescriptor\
         /FontName/{name}/Flags 4/FontBBox[0 -140 1000 860]/ItalicAngle 0/Ascent 860\
         /Descent -140/CapHeight 700/StemV 80>>>>]"
    )
}

#[test]
fn only_checked_numbers_in_a_missing_font_stand_for_letters() {
    let folder = folder("checked-numbers");
    let arial = long("ArialMT", "Identity-H", "Identity");
    let letters =
        |text: &str| -> Vec<u8> { text.bytes().flat_map(|code| [0, code - 29]).collect() };
    let read_codes = |entries: &str, table: &[(u8, &str)], codes: &[u8]| {
        let font = Named {
            entries,
            flags: None,
            table,
        };
        let file = page_of(&folder, "numbers.pdf", &[font], &[&[("A", codes)]]);
        read(&file, always)
    };
    let line = "Die Kosten betragen 25 EUR!";
    for name in [
        "ArialMT",
        "CourierNewPS-BoldMT",
        "TimesNewRomanPSMT",
        "Tahoma",
        "Verdana-Italic",
    ] {
        let font = long(name, "Identity-H", "Identity");
        let page = read_codes(&font, &[], &letters(line));
        assert_eq!(page.text, line, "{name}: {}", page.report);
        assert_archive(&page, Output::PdfA2);
    }
    let mut codes = letters("Bezahlt am 2. M");
    codes.extend([0, 98]);
    codes.extend(letters("rz"));
    let page = read_codes(&arial, &[], &codes);
    assert_eq!(page.text, "Bezahlt am 2. M\u{fffd}rz", "{}", page.report);
    assert!(page.archive.is_none());
    // A table supplied by the file takes precedence, even if it is incomplete.
    let page = read_codes(&arial, &[(36, "Q")], &letters("AB"));
    assert_eq!(page.text, "Q\u{fffd}", "{}", page.report);
    for other in [
        arial.replace("ArialMT", "ABCDEF+ArialMT"),
        arial.replace("ArialMT", "Plates"),
        arial.replacen("ArialMT", "Tahoma", 1),
        arial.replace("/DW", "/CIDToGIDMap/Custom/DW"),
        arial.replace("(Identity)", "(Private)"),
        arial.replace("(Adobe)", "(Private)"),
        arial.replace("/Supplement 0", "/Supplement 1"),
        arial.replace("/FontName/ArialMT", "/FontName/Tahoma"),
    ] {
        let page = read_codes(&other, &[], &letters("AB"));
        assert_eq!(page.text, "\u{fffd}\u{fffd}", "{other}: {}", page.report);
        assert!(page.archive.is_none());
    }
}

/// The codes are numbers in the missing font, so only the table can explain
/// them.
#[test]
fn signs_with_codes_of_two_bytes_need_a_table() {
    let folder = folder("long-codes");
    let line: [Piece<'_>; 5] = [
        (PLAIN, b"Dose: 5 "),
        ("A", b"\0\x50"),
        (PLAIN, b"g, not more than "),
        ("A", b"\0\x84"),
        (PLAIN, b" 3 times"),
    ];
    let right = Named {
        entries: "/Subtype/Type1/BaseFont/Symbol",
        flags: None,
        table: &[],
    };
    let right = drawn(&page_of(&folder, "right.pdf", &[right], &[&DOSE]));
    let known = "Dose: 5 µg, not more than ≤ 3 times";
    let unknown = "Dose: 5 \u{fffd}g, not more than \u{fffd} 3 times";
    for (index, (name, table, text, is_drawn)) in [
        ("SymbolMT", &[(0x50, "µ"), (0x84, "≤")][..], known, true),
        // The places of the signs in the font for Windows.
        (
            "ABCDEF+SymbolMT",
            &[(0x50, "\u{f06d}"), (0x84, "\u{f0a3}")],
            known,
            true,
        ),
        // The letters of the keys.
        ("SymbolMT", &[(0x50, "m"), (0x84, "£")], unknown, false),
        ("SymbolMT", &[], unknown, false),
        ("Wingdings", &[(0x50, "m"), (0x84, "£")], unknown, false),
        (
            "Wingdings",
            &[(0x50, "✓"), (0x84, "☐")],
            "Dose: 5 ✓g, not more than ☐ 3 times",
            false,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let font = Named {
            entries: &long(name, "Identity-H", "Identity"),
            flags: None,
            table,
        };
        let file = page_of(&folder, &format!("{index}.pdf"), &[font], &[&line]);
        let processed = read(&file, always);
        let report = processed.report.to_string();
        assert_eq!(processed.text, text, "{name} {table:?}: {report}");
        if is_drawn {
            assert_archive(&processed, Output::PdfA2);
            assert!(drawn(&file) == right, "{name} {table:?}");
        } else {
            assert!(processed.archive.is_none(), "{name} {table:?}: {report}");
            assert!(report.contains(name), "{report}");
        }
    }
}

/// PDFium draws a letter that the Chinese font does not have from another font.
/// If it stands alone, PDFium does not have it in its text.
#[test]
fn a_single_letter_from_another_font_is_not_lost() {
    let folder = folder("single-letters");
    let codes = |text: &str| -> Vec<u8> {
        let units = text.encode_utf16();
        units.flat_map(u16::to_be_bytes).collect()
    };
    let parts = ["第", "1", "页", " ", "共", "12", "页", "A", "é"].map(codes);
    let line: Vec<Piece<'_>> = parts.iter().map(|codes| ("A", &codes[..])).collect();
    let font = Named {
        entries: &long("STSong-Light", "UniGB-UTF16-H", "GB1"),
        flags: None,
        table: &[],
    };
    let file = page_of(&folder, "page.pdf", &[font], &[&line]);
    let processed = read(&file, always);
    assert_archive(&processed, Output::PdfA2);
    assert_eq!(processed.text, "第1页 共12页Aé");
    // The same letters in a drawing on a page that is turned.
    let mut left = 0;
    let letters: String = parts
        .iter()
        .map(|codes| {
            let place = left;
            left += 3 * codes.len();
            let codes: String = codes.iter().map(|code| format!("{code:02X}")).collect();
            format!("BT /A 6 Tf {place} 5 Td <{codes}> Tj ET\n")
        })
        .collect();
    let stream = |entries: &str, content: &str| {
        let length = content.len();
        format!("<<{entries}/Length {length}>>stream\n{content}\nendstream")
    };
    let resources = "/Resources<</Font<</A 6 0 R>>/XObject<</D 5 0 R>>>>";
    let form = format!("/Type/XObject/Subtype/Form/BBox[0 0 60 20]/Matrix[2 0 0 2 0 0]{resources}");
    let content = crate::archive::pdf_of(&[
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>".to_owned(),
        format!("<</Type/Page/Parent 2 0 R/Rotate 90/Contents 4 0 R{resources}>>"),
        stream("", "q 0 1 -1 0 300 100 cm /D Do Q"),
        stream(&form, &letters),
        format!(
            "<</Type/Font{}>>",
            long("STSong-Light", "UniGB-UTF16-H", "GB1")
        ),
    ]);
    let file = folder.join("drawing.pdf");
    std::fs::write(&file, content).unwrap();
    let processed = read(&file, always);
    assert_eq!(processed.text, "第1页 共12页Aé");
}

/// PDFium has a sign of its own for a hyphen at the end of a line, and no font
/// has this sign.
#[test]
fn a_word_with_a_hyphen_at_the_end_of_a_line_is_complete() {
    let font = Named {
        entries: "/Subtype/TrueType/BaseFont/ArialMT/Encoding/WinAnsiEncoding",
        flags: Some(32),
        table: &[],
    };
    let lines: [&[Piece<'_>]; 2] = [
        &[("A", b"The invoice of the electric-")],
        &[("A", b"ity company is paid")],
    ];
    let file = page_of(&folder("hyphen"), "a.pdf", &[font], &lines);
    let processed = read(&file, always);
    assert_archive(&processed, Output::PdfA2);
    let wanted = "The invoice of the electric-ity company is paid";
    assert_eq!(processed.text, wanted);
}

/// The encoding and the table for the text name the same letters in different
/// ways.
#[test]
fn two_ways_to_name_a_letter_are_no_contradiction() {
    let font = Named {
        entries: "/Subtype/Type1/BaseFont/Helvetica/Encoding<</BaseEncoding/WinAnsiEncoding\
                  /Differences[1/space/bullet/hyphen]>>",
        flags: None,
        table: &[(1, "\u{2003}"), (2, "\u{b7}"), (3, "\u{2010}")],
    };
    let line: &[Piece<'_>] = &[("A", b"\x02\x01A first\x03class ticket")];
    let file = page_of(&folder("two-ways"), "a.pdf", &[font], &[line]);
    let processed = read(&file, always);
    assert_archive(&processed, Output::PdfA2);
    assert_eq!(processed.text, "\u{b7} A first\u{2010}class ticket");
}

/// Old Chinese programs write the names of fonts in GBK. This is SimHei.
#[test]
fn a_font_with_a_name_in_an_old_encoding_has_a_replacement() {
    let folder = folder("old-names");
    let text = [0xbb_u8, 0xb6, 0xd3, 0xad];
    let line: &[Piece<'_>] = &[(PLAIN, b"Welcome "), ("A", &text)];
    for name in ["#ba#da#cc#e5", "#ba#da#cc#e5,Bold"] {
        let font = Named {
            entries: &long(name, "GBK-EUC-H", "GB1"),
            flags: None,
            table: &[],
        };
        let file = page_of(&folder, &format!("{}.pdf", name.len()), &[font], &[line]);
        let processed = read(&file, always);
        assert_archive(&processed, Output::PdfA2);
        assert_eq!(processed.text, "Welcome 欢迎");
    }
}

/// Names of people have signs that few fonts have.
#[test]
fn a_rare_sign_in_a_chinese_name_is_drawn() {
    let font = Named {
        entries: &long("SimSun", "UniGB-UTF16-H", "GB1"),
        flags: None,
        table: &[],
    };
    let name = utf16("王㛃");
    let line: &[Piece<'_>] = &[(PLAIN, b"Name: "), ("A", &name)];
    let file = page_of(&folder("rare-sign"), "a.pdf", &[font], &[line]);
    let processed = read(&file, always);
    assert_archive(&processed, Output::PdfA2);
    assert_eq!(processed.text, "Name: 王㛃");
}

/// The font inside of Depaper has no Chinese, Japanese or Korean.
#[test]
fn the_thumbnail_of_a_text_has_asian_letters() {
    let file = folder("asian-text").join("a.txt");
    let draw = |text: &str| {
        std::fs::write(&file, text).unwrap();
        let settings = ThumbnailSettings::default();
        let drawn = PROCESSING.thumbnail(&file, Source::Text, &settings, &Stop::default());
        gray(&drawn.unwrap())
    };
    // No font has a letter with this code.
    let mut pictures = vec![draw("\u{e000}\u{e000}")];
    for name in ["王㛃", "請求", "한국"] {
        let picture = draw(name);
        assert!(!pictures.contains(&picture), "{name}");
        pictures.push(picture);
    }
}

/// The encoding can put the signs of `Symbol` at other codes.
#[test]
fn signs_of_symbol_can_have_other_codes() {
    let folder = folder("moved-signs");
    let usual = Named {
        entries: "/Subtype/Type1/BaseFont/Symbol",
        flags: None,
        table: &[],
    };
    let usual = drawn(&page_of(&folder, "usual.pdf", &[usual], &[&DOSE]));
    let line = DOSE.map(|(font, codes)| match codes {
        b"m" => (font, &b"\x01"[..]),
        b"\xa3" => (font, &b"\x02"[..]),
        codes => (font, codes),
    });
    for (index, (name, table)) in [
        ("Type1/BaseFont/Symbol", &[][..]),
        ("Type1/BaseFont/Symbol", &[(1, "\u{b5}"), (2, "≤")]),
        ("TrueType/BaseFont/SymbolMT", &[]),
    ]
    .into_iter()
    .enumerate()
    {
        let font = Named {
            entries: &format!("/Subtype/{name}/Encoding<</Differences[1/mu/lessequal]>>"),
            flags: Some(4),
            table,
        };
        let file = page_of(&folder, &format!("{index}.pdf"), &[font], &[&line]);
        let processed = read(&file, always);
        assert_archive(&processed, Output::PdfA2);
        let text = processed.text.replace('\u{3bc}', "µ");
        assert_eq!(text, "Dose: 5 µg, not more than ≤ 3 times", "{name}");
        assert!(drawn(&file) == usual, "{name}");
    }
}

/// Two fonts with the same name have different replacements.
#[test]
fn one_name_for_latin_and_chinese_letters_is_no_problem() {
    let folder = folder("one-name");
    let latin = Named {
        entries: "/Subtype/TrueType/BaseFont/SimSun/Encoding/WinAnsiEncoding",
        flags: Some(32),
        table: &[],
    };
    let chinese = Named {
        entries: "/Subtype/Type0/BaseFont/SimSun/Encoding/UniGB-UTF16-H/DescendantFonts[<<\
                  /Type/Font/Subtype/CIDFontType2/BaseFont/SimSun/CIDSystemInfo<<\
                  /Registry(Adobe)/Ordering(GB1)/Supplement 4>>/DW 1000/FontDescriptor<<\
                  /Type/FontDescriptor/FontName/SimSun/Flags 4/FontBBox[0 -140 1000 860]\
                  /ItalicAngle 0/Ascent 860/Descent -140/CapHeight 700/StemV 80>>>>]",
        flags: None,
        table: &[],
    };
    let chinese_text: Vec<u8> = "修理已经完成"
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect();
    let latin_line: &[Piece<'_>] = &[("A", b"Invoice 42 for the repair")];
    let chinese_line: &[Piece<'_>] = &[("B", &chinese_text)];
    for (name, lines, wanted) in [
        (
            "latin.pdf",
            [latin_line, chinese_line],
            "Invoice 42 for the repair\n修理已经完成",
        ),
        (
            "chinese.pdf",
            [chinese_line, latin_line],
            "修理已经完成\nInvoice 42 for the repair",
        ),
    ] {
        let file = page_of(&folder, name, &[&latin, &chinese].map(Named::copy), &lines);
        let processed = read(&file, always);
        assert_archive(&processed, Output::PdfA2);
        assert_eq!(processed.text, wanted);
    }
}

/// Two fonts with own codes for their letters, whose files are not there. The
/// table for the text says which letters they are, and a picture shows these
/// letters. Without the table nobody knows them.
#[test]
fn codes_without_their_font_need_a_table() {
    let sentence = "The letters of this page have own numbers which only the missing font knows";
    let mut letters: Vec<char> = sentence.chars().collect();
    letters.sort_unstable();
    letters.dedup();
    let code = |letter: char| letters.iter().position(|other| *other == letter).unwrap() + 33;
    for (is_long, has_table) in [(true, true), (false, true), (true, false), (false, false)] {
        let digits = if is_long { 4 } else { 2 };
        let hex = |letter: char| format!("{:0digits$X}", code(letter));
        let shown: String = sentence.chars().map(hex).collect();
        let pairs: String = letters
            .iter()
            .map(|letter| format!("<{}><{:04X}>\n", hex(*letter), u32::from(*letter)))
            .collect();
        let table = format!(
            "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /A def \
             /CMapType 2 def 1 begincodespacerange <{}><{}> endcodespacerange {} beginbfchar\n\
             {pairs}endbfchar endcmap end end",
            "0".repeat(digits),
            "F".repeat(digits),
            letters.len(),
        );
        let (first, last) = (33, 32 + letters.len());
        let entry = if has_table { "/ToUnicode 7 0 R" } else { "" };
        let font = if is_long {
            format!(
                "<</Type/Font/Subtype/Type0/BaseFont/ABCDEF+Lost/Encoding/Identity-H\
                 /DescendantFonts[6 0 R]{entry}>>"
            )
        } else {
            let names: String = (first..=last).map(|code| format!("/g{code}")).collect();
            format!(
                "<</Type/Font/Subtype/Type1/BaseFont/ABCDEF+Lost/FirstChar {first}/LastChar {last}\
                 /Widths[{}]/Encoding<</Differences[{first}{names}]>>/FontDescriptor 8 0 R\
                 {entry}>>",
                "500 ".repeat(letters.len()),
            )
        };
        let stream = |entries: &str, content: &str| {
            let length = content.len();
            format!("<<{entries}/Length {length}>>stream\n{content}\nendstream")
        };
        let file = folder("lost-font").join(format!("{is_long}-{has_table}.pdf"));
        let content = crate::archive::pdf_of(&[
            "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
            "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>".to_owned(),
            "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>>>".to_owned(),
            stream("", &format!("BT /F 11 Tf 50 700 Td <{shown}> Tj ET")),
            font,
            "<</Type/Font/Subtype/CIDFontType2/BaseFont/ABCDEF+Lost/CIDSystemInfo<<\
             /Registry(Adobe)/Ordering(Identity)/Supplement 0>>/DW 500/FontDescriptor 8 0 R\
             /CIDToGIDMap 9 0 R>>"
                .to_owned(),
            stream("", &table),
            "<</Type/FontDescriptor/FontName/ABCDEF+Lost/Flags 4/FontBBox[0 -200 1000 900]\
             /ItalicAngle 0/Ascent 900/Descent -200/CapHeight 700/StemV 80>>"
                .to_owned(),
            stream("", &"\0A".repeat(200)),
        ]);
        std::fs::write(&file, content).unwrap();
        for change in [
            always as fn(&mut depaper_processing::Settings),
            |settings| {
                always(settings);
                settings.mode = Mode::Force;
            },
        ] {
            let settings = settings(change);
            let processed = PROCESSING.process(&file, Source::Pdf, &settings, &Stop::default());
            let processed = processed.unwrap();
            let report = processed.report.to_string();
            if has_table {
                // With `Force`, Tesseract reads this from the picture.
                assert_eq!(processed.text, sentence, "{report}");
                assert_archive(&processed, Output::PdfA2);
            } else {
                let unknown = "\u{fffd}".repeat(sentence.chars().count());
                assert_eq!(processed.text, unknown, "{report}");
                assert!(processed.archive.is_none(), "{report}");
                assert!(report.contains("does not contain Lost"), "{report}");
            }
        }
    }
}

/// A page with drawings of single letters, each at its own place. The fonts are
/// `H`, which is Helvetica, and `A` with the given entries.
fn page_with(folder: &Path, name: &str, font: &str, content: &str) -> PathBuf {
    let content = format!("<</Length {}>>stream\n{content}\nendstream", content.len());
    let objects = [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>",
        "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<</H 5 0 R/A 6 0 R>>>>>>",
        &content,
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>",
        &format!("<</Type/Font{font}>>"),
    ];
    let file = folder.join(name);
    std::fs::write(&file, crate::archive::pdf_of(&objects)).unwrap();
    file
}

fn shown(font: &str, size: f32, x: f32, y: f32, codes: &[u8]) -> String {
    let codes: String = codes.iter().map(|code| format!("{code:02X}")).collect();
    format!("BT /{font} {size} Tf {x} {y} Td <{codes}> Tj ET\n")
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

/// A viewer without the font shows what the codes say, and 1250 is not 9874.
/// So the page and the text follow the codes, and there is no archive file.
#[test]
fn a_public_encoding_and_a_table_can_contradict_each_other() {
    let folder = folder("public-contradiction");
    for (index, (encoding, list, codes)) in [
        ("UniGB-UTF16-H", "GB1", &b"\x001\x002\x005\x000"[..]),
        // Here the codes are numbers in the list.
        ("Identity-H", "Japan1", b"\0\x12\0\x13\0\x16\0\x11"),
        ("GBK-EUC-H", "GB1", b"\xa3\xb1\xa3\xb2\xa3\xb5\xa3\xb0"),
        ("90ms-RKSJ-H", "Japan1", b"\x82\x50\x82\x51\x82\x54\x82\x4f"),
    ]
    .into_iter()
    .enumerate()
    {
        let line: &[Piece<'_>] = &[(PLAIN, b"Total "), ("A", codes)];
        let page = |name: &str, digits: Option<&str>| {
            let codes = codes
                .chunks(2)
                .map(|code| u16::from_be_bytes([code[0], code[1]]));
            let pairs = codes.zip(digits.unwrap_or_default().chars());
            let pairs: String = pairs
                .map(|(code, digit)| format!("<{code:04X}><{:04X}>", u32::from(digit)))
                .collect();
            let table = format!(
                "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /A def \
                 /CMapType 2 def 1 begincodespacerange <0000><FFFF> endcodespacerange \
                 4 beginbfchar {pairs} endbfchar endcmap end end"
            );
            let entry = if digits.is_some() {
                "/ToUnicode 7 0 R"
            } else {
                ""
            };
            let content: String = line
                .iter()
                .zip([50.0, 120.0])
                .map(|((font, codes), x)| shown(font, 20.0, x, 700.0, codes))
                .collect();
            let stream = |content: &str| {
                format!("<</Length {}>>stream\n{content}\nendstream", content.len())
            };
            let file = folder.join(format!("{index}-{name}.pdf"));
            let objects = [
                "<</Type/Catalog/Pages 2 0 R>>",
                "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>",
                "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<</H 5 0 R/A 6 0 R>>>>>>",
                &stream(&content),
                "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>",
                &format!("<</Type/Font{}{entry}>>", long("SimSun", encoding, list)),
                &stream(&table),
            ];
            std::fs::write(&file, crate::archive::pdf_of(&objects)).unwrap();
            file
        };
        let plain = page("plain", None);
        let without = read(&plain, always);
        let case = format!("{encoding} {list}");
        assert_archive(&without, Output::PdfA2);
        let digits: String = without.text.chars().skip("Total ".len()).collect();
        // These two have the wide digits.
        let wanted = if codes[0] >= 0x80 {
            "１２５０"
        } else {
            "1250"
        };
        assert_eq!(digits, wanted, "{case}");
        // Both forms of a digit are the same one.
        let same = if index % 2 == 0 {
            "1250"
        } else {
            "１２５０"
        };
        let processed = read(&page("same", Some(same)), always);
        assert_archive(&processed, Output::PdfA2);
        assert_eq!(processed.text, format!("Total {same}"), "{case}");
        let other = page("other", Some("9874"));
        let processed = read(&other, always);
        let report = processed.report.to_string();
        assert_eq!(
            processed.text,
            format!("Total {wanted}"),
            "{case}: {report}"
        );
        assert!(processed.archive.is_none(), "{case}: {report}");
        assert!(
            report.contains("does not contain SimSun"),
            "{case}: {report}"
        );
        assert!(drawn(&other) == drawn(&plain), "{case}");
    }
}

/// Old Chinese programs draw each digit on its own, and their encoding is the
/// only thing that says which digit it is.
#[test]
fn single_letters_of_a_public_encoding_need_no_table() {
    let folder = folder("public-letters");
    for (index, (encoding, list, codes, wanted)) in [
        (
            "GBK-EUC-H",
            "GB1",
            &[&b"\xb5\xda"[..], b"7", b"\xd2\xb3"][..],
            "第7页",
        ),
        ("GBK-EUC-V", "GB1", &[b"7"], "7"),
        (
            "90ms-RKSJ-H",
            "Japan1",
            &[b"\x91\xe6", b"7", b"\xb1"],
            "第7ｱ",
        ),
        ("KSCms-UHC-H", "Korea1", &[b"\xc1\xa6", b"7"], "제7"),
        ("ETen-B5-H", "CNS1", &[b"\xb2\xc4", b"7"], "第7"),
        ("Identity-H", "GB1", &[b"\0\x18"], "7"),
    ]
    .into_iter()
    .enumerate()
    {
        let letters = (0_u8..).zip(codes);
        let letters = letters
            .map(|(place, code)| shown("A", 20.0, 50.0 + 20.0 * f32::from(place), 700.0, code));
        let content: String = letters.collect();
        let file = page_with(
            &folder,
            &format!("{index}.pdf"),
            &long("SimSun", encoding, list),
            &content,
        );
        let processed = read(&file, always);
        let report = processed.report.to_string();
        assert_eq!(processed.text, wanted, "{encoding}: {report}");
        assert_archive(&processed, Output::PdfA2);
    }
}

/// Programs draw a letter twice to make it bold, or for a shadow.
#[test]
fn a_letter_that_is_drawn_twice_is_in_the_text_once() {
    let folder = folder("twice");
    let font = long("SimSun", "UniGB-UTF16-H", "GB1");
    let letters: Vec<_> = (0_u8..).zip("本月总额4711元请付款".chars()).collect();
    let line = |right: f32, down: f32| -> Vec<String> {
        let letters = letters.iter().map(|(place, letter)| {
            let left = 50.0 + 10.0 * f32::from(*place) + right;
            let codes = utf16(&letter.to_string());
            shown("A", 10.0, left, 700.0 - down, &codes)
        });
        letters.collect()
    };
    let pairs = |other: Vec<String>| -> String {
        let pairs = line(0.0, 0.0).into_iter().zip(other);
        pairs.map(|(one, other)| one + &other).collect()
    };
    for (name, content) in [
        ("once", line(0.0, 0.0).concat()),
        ("bold", pairs(line(0.2, 0.0))),
        ("same", pairs(line(0.0, 0.0))),
        (
            "bold-line",
            line(0.0, 0.0).concat() + &line(0.2, 0.0).concat(),
        ),
        ("shadow", line(0.5, 0.5).concat() + &line(0.0, 0.0).concat()),
    ] {
        let file = page_with(&folder, &format!("{name}.pdf"), &font, &content);
        let processed = read(&file, always);
        assert_eq!(processed.text, "本月总额4711元请付款", "{name}");
        let archive = assert_archive(&processed, Output::PdfA2);
        let text: String = see(&archive).text.split_whitespace().collect();
        assert_eq!(text, "本月总额4711元请付款", "{name}");
    }
    // The next line is not a shadow of this one.
    let content = line(0.0, 0.0).concat() + &line(0.0, 12.0).concat();
    let file = page_with(&folder, "lines.pdf", &font, &content);
    assert_eq!(
        read(&file, always).text,
        "本月总额4711元请付款\n本月总额4711元请付款"
    );
}

#[test]
fn a_single_exponent_belongs_to_its_line() {
    let folder = folder("exponent");
    let content = shown("H", 12.0, 50.0, 700.0, b"area 25 m")
        + &shown("A", 7.0, 103.0, 705.0, &utf16("2"))
        + &shown("H", 12.0, 115.0, 700.0, b"in total");
    let font = long("SimSun", "UniGB-UTF16-H", "GB1");
    let file = page_with(&folder, "a.pdf", &font, &content);
    let processed = read(&file, always);
    assert_eq!(processed.text, "area 25 m2 in total");
}

#[test]
fn the_name_of_a_font_for_text_can_contain_the_name_of_signs() {
    let folder = folder("names");
    let table: Vec<(u8, String)> = (b' '..=b'z')
        .map(|code| (code, char::from(code).to_string()))
        .collect();
    let table: Vec<(u8, &str)> = table.iter().map(|(code, text)| (*code, &**text)).collect();
    let line: &[Piece<'_>] = &[(PLAIN, b"Total "), ("A", b"1250 for Mr. Li")];
    let windows = "/Encoding/WinAnsiEncoding";
    for (index, (name, is_bars, more, flags, table)) in [
        ("Lexicon-Regular", false, windows, 32, &[][..]),
        ("Lexicon-Regular", false, windows, 32, &table[..]),
        // The flags say that the font has own signs. Two sources against it are
        // enough.
        ("Lexicon-Regular", false, windows, 4, &table),
        ("Lexicon-Regular", false, "", 4, &table),
        ("Helicon", false, windows, 32, &[]),
        ("SiliconSans", false, windows, 32, &[]),
        ("Headings-Bold", false, windows, 32, &[]),
        ("GillSansMT-ExtraCondensedBold", false, windows, 32, &[]),
        ("NotoSansSymbols-Regular", false, windows, 32, &[]),
        // The text is right, but a picture would show no bars.
        ("Code39", true, windows, 32, &[]),
        ("IDAutomationHC39M", true, "", 4, &table),
    ]
    .into_iter()
    .enumerate()
    {
        let font = Named {
            entries: &format!("/Subtype/TrueType/BaseFont/{name}{more}"),
            flags: Some(flags),
            table,
        };
        let file = page_of(&folder, &format!("{index}.pdf"), &[font], &[line]);
        let processed = read(&file, always);
        let case = format!("{name} {index}: {}", processed.report);
        assert_eq!(processed.text, "Total 1250 for Mr. Li", "{case}");
        assert_eq!(processed.archive.is_none(), is_bars, "{case}");
        assert_eq!(case.contains("12 letters are missing"), is_bars, "{case}");
    }
}

/// LibreOffice numbers the letters of a font from 1, and says what they are only
/// in the table. That these are other letters than usual is no contradiction.
#[test]
fn a_font_without_an_encoding_follows_its_table() {
    let folder = folder("no-encoding");
    let sentence = "Rent for the flat: 850,00 Euro, to be paid on the 3rd day of a month";
    let mut letters: Vec<char> = sentence.chars().collect();
    letters.sort_unstable();
    letters.dedup();
    let known: Vec<String> = letters.iter().map(char::to_string).collect();
    // The second one has the codes of other letters.
    for first in [1, b'"'] {
        let codes = sentence.chars().map(|letter| {
            let place = letters.iter().position(|other| *other == letter);
            first + place.unwrap() as u8
        });
        let codes: Vec<u8> = codes.collect();
        let table: Vec<(u8, &str)> = (first..).zip(known.iter().map(String::as_str)).collect();
        for kind in ["TrueType", "Type1"] {
            let page = |name: &str, entries: &str, flags, table, codes: &[u8]| {
                let font = Named {
                    entries,
                    flags: Some(flags),
                    table,
                };
                let name = format!("{kind}-{first}-{name}.pdf");
                page_of(&folder, &name, &[font], &[&[("A", codes)]])
            };
            let entries = format!("/Subtype/{kind}/BaseFont/ABCDEF+LiberationSerif");
            let file = page("own", &entries, 4, &table[..], &codes);
            let usual = format!("{entries}/Encoding/WinAnsiEncoding");
            let usual = page("usual", &usual, 32, &[], sentence.as_bytes());
            let processed = read(&file, always);
            assert_eq!(processed.text, sentence, "{kind}: {}", processed.report);
            assert_archive(&processed, Output::PdfA2);
            assert!(drawn(&file) == drawn(&usual), "{kind} {first}");
            // Without the table, the usual letters for these codes are a guess.
            let processed = read(&page("none", &entries, 4, &[], &codes), always);
            assert!(processed.archive.is_none(), "{kind} {first}");
        }
    }
}

/// Some fonts have one sign for two or three letters. PDFium has all of them in
/// its text, but shows the first one only, or nothing.
#[test]
fn a_sign_for_several_letters_is_drawn_or_missed() {
    let folder = folder("joined");
    let right = page_of(
        &folder,
        "right.pdf",
        &[Named {
            entries: "/Subtype/TrueType/BaseFont/Calibri/Encoding<</Differences[1/A/fi/n]>>",
            flags: Some(32),
            table: &[],
        }],
        &[&[("A", b"\x02\x03")]],
    );
    let right = drawn(&right);
    for (text, wanted, is_drawn) in [
        ("fi", "fin", true),
        ("ﬁ", "fin", true),
        ("ti", "tin", false),
        ("ffi", "ffin", false),
        ("ﬃ", "ffin", false),
        ("a\u{301}", "án", true),
    ] {
        for (index, (entries, codes)) in [
            ("/Subtype/TrueType/BaseFont/Calibri", &b"\x02\x03"[..]),
            (&*long("Calibri", "Identity-H", "Identity"), b"\0\x02\0\x03"),
        ]
        .into_iter()
        .enumerate()
        {
            let font = Named {
                entries,
                flags: (index == 0).then_some(4),
                table: &[(2, text), (3, "n")],
            };
            let name = format!("{index}-{}.pdf", text.len());
            let file = page_of(&folder, &name, &[font], &[&[("A", codes)]]);
            let processed = read(&file, always);
            let case = format!("{text} {index}: {}", processed.report);
            let found = processed.text.replace("a\u{301}", "á");
            assert_eq!(found, wanted, "{case}");
            assert_eq!(processed.archive.is_some(), is_drawn, "{case}");
            assert_eq!(case.contains("1 letters are missing"), !is_drawn, "{case}");
            if wanted == "fin" && index == 0 {
                assert!(drawn(&file) == right, "{case}");
            }
        }
    }
    // The names in the encoding can stand for such signs too.
    let font = Named {
        entries: "/Subtype/Type1/BaseFont/Minion/Encoding<</BaseEncoding/WinAnsiEncoding\
                  /Differences[1/fi/ffi]>>",
        flags: Some(32),
        table: &[],
    };
    for (codes, is_drawn) in [(&b"\x01nal"[..], true), (b"o\x02ce", false)] {
        let name = format!("names-{is_drawn}.pdf");
        let file = page_of(&folder, &name, &[font.copy()], &[&[("A", codes)]]);
        let processed = read(&file, always);
        let case = format!("{}: {}", processed.text, processed.report);
        assert_eq!(processed.archive.is_some(), is_drawn, "{case}");
        let wanted = if is_drawn { "final" } else { "office" };
        assert_eq!(processed.text, wanted, "{case}");
    }
}

#[test]
fn conflicting_names_do_not_assign_units_to_private_codes() {
    let folder = folder("different-symbol-names");
    let file = embedded_signs(&folder, "SymbolMT", "ABCDEF+Plates", false, false, false);
    let processed = read(&file, always);
    assert_eq!(processed.text, "Dose: 5 �g, not more than � 3 times");
    assert!(
        processed
            .report
            .to_string()
            .contains("2 letters have no known meaning")
    );
}

#[test]
fn a_repaired_file_keeps_the_corrected_symbols() {
    let folder = folder("repaired-signs");
    let file = embedded_signs(&folder, "SymbolMT", "SymbolMT", false, false, false);
    let mut bytes = std::fs::read(&file).unwrap();
    let offset = bytes.windows(9).rposition(|w| w == b"startxref").unwrap() + 9;
    bytes.truncate(offset);
    bytes.extend_from_slice(b"\n1\n%%EOF\n");
    std::fs::write(&file, &bytes).unwrap();
    for mode in [ArchiveFiles::Never, ArchiveFiles::Always] {
        let result = read(&file, |s| s.archive_files = mode);
        assert_eq!(
            result.text, "Dose: 5 µg, not more than ≤ 3 times",
            "{}",
            result.report
        );
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
    }
}

#[test]
fn graphics_state_after_an_embedded_face_is_checked_without_an_archive() {
    let folder = folder("embedded-graphics-state");
    let file = embedded_signs(&folder, "SymbolMT", "SymbolMT", false, false, true);
    let facts = PROCESSING.facts(&file, &Stop::default()).unwrap();
    assert_eq!(facts.text().trim(), "Dose: 5 �g");
    for mode in [ArchiveFiles::Never, ArchiveFiles::Always] {
        let result = read(&file, |s| s.archive_files = mode);
        assert_eq!(result.text, "Dose: 5 �g", "{}", result.report);
        assert!(result.report.to_string().contains("SymbolMT"));
    }
}

#[test]
fn graphics_state_applies_to_more_than_32_spans() {
    let action = format!("/S gs (m) Tj {}", "0 -15 Td (m) Tj ".repeat(32));
    check_indirect(
        "many-graphics-spans",
        "SymbolMT",
        "/ExtGState<</S<</Font[5 0 R 12]>>>>",
        &action,
        "(X)",
    );
}

#[test]
fn a_font_in_a_graphics_state_does_not_change_a_dose() {
    check_indirect(
        "graphics-font",
        "SymbolMT",
        "/ExtGState<</S<</Font[5 0 R 12]>>>>",
        "/S gs (m) Tj",
        "(X)",
    );
}

#[test]
fn a_painted_pattern_reports_unknown_codes_even_below_32() {
    for sign in ["(X)", "<01>"] {
        check_indirect(
            "pattern-font",
            "Wingdings",
            "/Pattern<</P 6 0 R>>",
            "ET /Pattern cs /P scn 10 20 60 60 re f BT",
            sign,
        );
    }
}

#[test]
fn a_reused_form_paints_the_current_pattern() {
    check_indirect(
        "form-pattern-font",
        "Wingdings",
        "/Pattern<</P 6 0 R>>/XObject<</Box 8 0 R>>",
        "ET /Box Do /Pattern cs /P scn /Box Do 0 g BT",
        "(X)",
    );
}

fn check_indirect(test: &str, name: &str, resource: &str, action: &str, sign: &str) {
    let folder = folder(test);
    for used in [true, false] {
        // A later Tf supersedes the graphics state. Filled text
        // cannot paint a pattern selected only for strokes.
        let action = match (used, name) {
            (true, _) => action,
            (false, "SymbolMT") => "/S gs",
            (false, _) => "ET /Pattern cs /P scn BT () Tj [10] TJ ET 0 g /Pattern CS /P SCN BT",
        };
        let line = format!("BT /H 12 Tf 40 780 Td (Dose: 5 ) Tj {action} /H 12 Tf (g) Tj ET");
        let tile = format!("BT /A 12 Tf 0 4 Td {sign} Tj ET");
        let rect = "10 20 60 60 re f";
        let objects = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>".into(),
            format!(
                "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<</H\
                          <</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>{resource}>>>>"
            ),
            format!("<</Length {}>>stream\n{line}\nendstream", line.len()),
            format!(
                "<</Type/Font/Subtype/TrueType/BaseFont/{name}/FirstChar 0/LastChar 255\
                          /Widths[{}]/FontDescriptor 7 0 R>>",
                "600 ".repeat(256)
            ),
            format!(
                "<</Type/Pattern/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 16 16]\
                          /XStep 16/YStep 16/Resources<</Font<</A 5 0 R>>>>/Length {}>>stream\n\
                          {tile}\nendstream",
                tile.len()
            ),
            format!(
                "<</Type/FontDescriptor/FontName/{name}/Flags 4/FontBBox[0 -200 1000 900]\
                          /ItalicAngle 0/Ascent 900/Descent -200/CapHeight 700/StemV 80>>"
            ),
            format!(
                "<</Type/XObject/Subtype/Form/BBox[0 0 90 90]/Resources<<>>/Length {}>>stream\n{rect}\nendstream",
                rect.len()
            ),
        ];
        let file = folder.join(format!("{name}-{used}.pdf"));
        std::fs::write(&file, crate::archive::pdf_of(&objects)).unwrap();
        let result = read(&file, always);
        let report = result.report.to_string();
        assert_eq!(
            report.contains(name),
            used,
            "{name} {sign} {action}: {report}"
        );
        if used {
            assert!(report.contains("page 1"), "{report}");
            assert!(result.archive.is_none(), "{report}");
            if test == "many-graphics-spans" {
                assert_eq!(result.text.matches('�').count(), 33, "{}", result.text);
                assert!(result.text.starts_with("Dose: 5 "), "{}", result.text);
                assert!(!result.text.contains('m'));
            } else if name == "SymbolMT" {
                assert_eq!(result.text, "Dose: 5 �g", "{report}");
            }
        } else {
            assert_archive(&result, Output::PdfA2);
        }
    }
}

/// Many programs write the text with a font inside and the values of a form with
/// the name of the same font. Only the first one has own codes.
#[test]
fn a_font_inside_and_a_named_one_can_have_the_same_name() {
    let folder = folder("same-name");
    let mut folders = depaper_processing::Programs::find().fonts;
    let mut program = None;
    while let Some(folder) = folders.pop() {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        for path in entries.map(|entry| entry.path()) {
            if path.ends_with("LiberationSans-Regular.ttf") {
                program = Some(path);
            } else if path.is_dir() {
                folders.push(path);
            }
        }
    }
    let program = std::fs::read(program.unwrap()).unwrap();
    let content = shown("B", 12.0, 50.0, 740.0, b"Letters of the font inside")
        + &shown("A", 12.0, 50.0, 700.0, b"A value in the named font");
    for (name, length) in [("whole", program.len()), ("damaged", 900)] {
        let program = &program[..length];
        let stream = |data: &[u8]| {
            let mut stream = format!("<</Length {}>>stream\n", data.len()).into_bytes();
            stream.extend(data);
            stream.extend(b"\nendstream");
            stream
        };
        let widths = "600 ".repeat(256);
        let font = format!(
            "<</Type/Font/Subtype/TrueType/BaseFont/ArialMT/FirstChar 0/LastChar 255\
             /Widths[{widths}]"
        );
        let descriptor = "/Type/FontDescriptor/FontName/ArialMT/FontBBox[0 -200 1000 900]\
                          /ItalicAngle 0/Ascent 900/Descent -200/CapHeight 700/StemV 80";
        let objects = [
            b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
            b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 595 842]>>".to_vec(),
            b"<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<</A 5 0 R/B 7 0 R>>>>>>"
                .to_vec(),
            stream(content.as_bytes()),
            format!("{font}/Encoding/WinAnsiEncoding/FontDescriptor 6 0 R>>").into_bytes(),
            format!("<<{descriptor}/Flags 32>>").into_bytes(),
            format!("{font}/FontDescriptor 8 0 R>>").into_bytes(),
            format!("<<{descriptor}/Flags 4/FontFile2 9 0 R>>").into_bytes(),
            stream(program),
        ];
        let file = folder.join(format!("{name}.pdf"));
        std::fs::write(&file, crate::archive::pdf_of(&objects)).unwrap();
        let processed = read(&file, always);
        let case = format!("{name}: {}", processed.report);
        assert!(
            processed.text.ends_with("A value in the named font"),
            "{case}"
        );
        if name == "whole" {
            assert_archive(&processed, Output::PdfA2);
            assert!(processed.text.starts_with("Letters of the"), "{case}");
        } else {
            // Nobody knows the letters of a damaged font with own codes.
            assert!(processed.archive.is_none(), "{case}");
            assert!(case.contains("does not contain ArialMT"), "{case}");
        }
    }
}
