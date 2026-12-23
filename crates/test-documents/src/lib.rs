//! Synthetic documents for tests.
//!
//! Each document is made by code from invented text, so no real letter is ever
//! needed. The same version of this crate makes the same bytes on every
//! system. The expected words and their places are known, because the crate
//! put them there.
//!
//! ```
//! let scan = depaper_test_documents::create("scan-gray.pdf").unwrap();
//! assert_eq!(scan.pages.len(), 1);
//! assert!(scan.content.starts_with(b"%PDF"));
//! ```
//!
//! `cargo run -p depaper-test-documents -- <folder>` writes all of them into a
//! folder, with the expected facts in `facts.json`.

mod images;
mod pdf;
mod raster;
mod sheet;
mod text;

use serde::{Serialize, Serializer};

use crate::images::{bmp, gif, jpeg_on_its_side, png, tiff, transparent_png, webp};
use crate::pdf::{Compression, File, Style, words_of_value};
use crate::raster::{Picture, Random};
use crate::sheet::{A4, Run, Sheet, Typeface};
use crate::text::Language::{Ara, Deu, Eng, Fra, Ita, Rus, Spa};

pub use crate::sheet::Word;
pub use crate::text::Language;

/// A file with the facts that a test can compare.
#[derive(Clone, Debug, Serialize)]
pub struct Document {
    /// The file name with its extension.
    pub name: &'static str,
    /// What is special about it, in one sentence.
    pub about: &'static str,
    pub media_type: &'static str,
    /// The pages as a reader sees them: upright, level and without the area
    /// that is cut off.
    pub pages: Vec<Page>,
    #[serde(skip)]
    pub content: Vec<u8>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Page {
    /// Size in points.
    #[serde(serialize_with = "hundredths")]
    pub width: f32,
    #[serde(serialize_with = "hundredths")]
    pub height: f32,
    pub kind: PageKind,
    /// The language of the text. An empty page has none.
    pub language: Option<Language>,
    pub words: Vec<Word>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PageKind {
    /// The file has the text of the page. It can be invisible.
    Text,
    /// The page is only a picture.
    Picture,
}

/// Places and sizes are exact to a hundredth of a point in the list of facts.
pub(crate) fn hundredths<S: Serializer>(value: &f32, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f64((f64::from(*value) * 100.0).round() / 100.0)
}

/// The names of all documents.
pub fn names() -> impl Iterator<Item = &'static str> {
    RECIPES.iter().map(|recipe| recipe.name)
}

/// Makes the document with this name.
pub fn create(name: &str) -> Option<Document> {
    let recipe = RECIPES.iter().find(|recipe| recipe.name == name)?;
    let (pages, content) = (recipe.make)();
    Some(Document {
        name: recipe.name,
        about: recipe.about,
        media_type: recipe.media_type,
        pages,
        content,
    })
}

struct Recipe {
    name: &'static str,
    about: &'static str,
    media_type: &'static str,
    make: fn() -> (Vec<Page>, Vec<u8>),
}

const PDF: &str = "application/pdf";

const fn recipe(
    name: &'static str,
    media_type: &'static str,
    make: fn() -> (Vec<Page>, Vec<u8>),
    about: &'static str,
) -> Recipe {
    Recipe {
        name,
        about,
        media_type,
        make,
    }
}

#[rustfmt::skip]
const RECIPES: &[Recipe] = &[
    recipe("text.pdf", PDF, text, "Two pages of text with embedded fonts, a bookmark and a link."),
    recipe("text-languages.pdf", PDF, text_languages, "Text in six languages, one of them Cyrillic."),
    recipe("text-base-fonts.pdf", PDF, text_base_fonts, "Helvetica and Times by name, not embedded."),
    recipe("text-cmyk.pdf", PDF, text_cmyk, "Text, a bar and a picture in CMYK without a color profile."),
    recipe("text-transparent.pdf", PDF, text_transparent, "A half transparent bar over the text."),
    recipe("text-page-sizes.pdf", PDF, text_page_sizes, "A5 across, a page with a mark to turn it, and a page with a crop box."),
    recipe("text-script.pdf", PDF, text_script, "A script that runs on opening, and an attached file."),
    recipe("form.pdf", PDF, form, "A form with filled fields. The values are only in the fields."),
    recipe("mixed.pdf", PDF, mixed, "One page of text, then two scans."),
    recipe("scan-gray.pdf", PDF, scan_gray, "A clean scan, 300 dpi, gray, JPEG."),
    recipe("scan-black-white.pdf", PDF, scan_black_white, "Three scans in English, German and French, 300 dpi, black and white, fax compression."),
    recipe("scan-low-resolution.pdf", PDF, scan_low_resolution, "A scan with only 100 dpi."),
    recipe("scan-noisy.pdf", PDF, scan_noisy, "A scan with 40,000 black dots."),
    recipe("scan-tilted.pdf", PDF, scan_tilted, "A scan that is turned clockwise by three degrees."),
    recipe("scan-turned.pdf", PDF, scan_turned, "Four scans: upright, and turned clockwise by 90, 180 and 270 degrees."),
    recipe("scan-with-text.pdf", PDF, scan_with_text, "A scan with the invisible text of an earlier recognition, in a font that is not embedded."),
    recipe("scan-long.pdf", PDF, scan_long, "Twenty scans, 200 dpi, black and white."),
    recipe("scan-empty.pdf", PDF, scan_empty, "A scan of an empty sheet."),
    recipe("producer-chrome.pdf", PDF, producer_chrome, "Printed by Chrome: TrueType fonts with Identity-H, and a sign as Type 3."),
    recipe("producer-chrome-arabic.pdf", PDF, producer_chrome_arabic, "Arabic and Hebrew, printed by Chrome. Marks in the file give the text of single letters."),
    recipe("producer-macos.pdf", PDF, producer_macos, "Printed by a program on macOS: TrueType fonts with MacRomanEncoding."),
    recipe("producer-libreoffice.pdf", PDF, producer_libreoffice, "Exported by LibreOffice: TrueType fonts, and on the second page a Type 1 font."),
    recipe("producer-latex.pdf", PDF, producer_latex, "Made by pdfTeX: Type 1 fonts with own encodings, and a formula."),
    recipe("producer-cairo.pdf", PDF, producer_cairo, "Drawn by cairo: TrueType fonts, and on the second page a Type 1C font."),
    recipe("odd-hidden-text.pdf", PDF, odd_hidden_text, "Invisible text stands before visible text and moves it."),
    recipe("odd-page-size.pdf", PDF, odd_page_size, "A page with a unit of two points, and a page with its size in the list of pages."),
    recipe("odd-layers.pdf", PDF, odd_layers, "A picture and a text in a layer that is off, and a text in a layer that is on."),
    recipe("odd-content-error.pdf", PDF, odd_content_error, "Four pages with an error between two lines. Viewers show both lines."),
    recipe("odd-default-color.pdf", PDF, odd_default_color, "The page says that its red is green."),
    recipe("odd-annotations.pdf", PDF, odd_annotations, "A note, a highlight and a free text without a drawing, and a stamp with one."),
    recipe("odd-plan.pdf", PDF, odd_plan, "An A0 plan with a font that is not embedded."),
    recipe("odd-pattern.pdf", PDF, odd_pattern, "No text, only small shapes that look like letters on their head."),
    recipe("damaged-table.pdf", PDF, damaged_table, "The table of objects at the end is wrong."),
    recipe("damaged-start.pdf", "application/octet-stream", damaged_start, "3,000 random bytes stand before the PDF."),
    recipe("damaged-end.pdf", PDF, damaged_end, "Three pages of text. The file ends in the content of the last one."),
    recipe("page.png", "image/png", page_png, "A page with 150 dpi."),
    recipe("page-no-resolution.png", "image/png", page_no_resolution, "The same page without a resolution in the file."),
    recipe("page-transparent.png", "image/png", page_transparent, "Black letters on a transparent background."),
    recipe("page.bmp", "image/bmp", page_bmp, "A page without a resolution in the file."),
    recipe("page.gif", "image/gif", page_gif, "A page without a resolution in the file."),
    recipe("page.webp", "image/webp", page_webp, "A page without a resolution in the file."),
    recipe("page.heic", "image/heic", page_heic, "The same page as a phone stores it. This file is not made by code."),
    recipe("pages.tif", "image/tiff", pages_tif, "Three frames in English, German and French, 200 dpi."),
    recipe("photo-turned.jpg", "image/jpeg", photo_turned, "Stored on its side, with the mark of a camera."),
];

fn page(sheet: &Sheet, kind: PageKind, language: Option<Language>) -> Page {
    Page {
        width: sheet.width,
        height: sheet.height,
        kind,
        language,
        words: sheet.words(),
    }
}

fn letter(language: Language) -> Sheet {
    Sheet::letter(language, A4)
}

fn text() -> (Vec<Page>, Vec<u8>) {
    let sheets = [letter(Eng), letter(Deu)];
    let mut file = File::new("Inspection report");
    file.linked_page(&sheets[0], "Inspection");
    file.text_page(&sheets[1], Style::Embedded);
    let pages = vec![
        page(&sheets[0], PageKind::Text, Some(Eng)),
        page(&sheets[1], PageKind::Text, Some(Deu)),
    ];
    (pages, file.finish())
}

fn text_languages() -> (Vec<Page>, Vec<u8>) {
    let mut file = File::new("Letters");
    let mut pages = Vec::new();
    for language in [Eng, Deu, Fra, Ita, Spa, Rus] {
        let sheet = letter(language);
        file.text_page(&sheet, Style::Embedded);
        pages.push(page(&sheet, PageKind::Text, Some(language)));
    }
    (pages, file.finish())
}

fn one_page(draw: fn(&mut File, &Sheet)) -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let mut file = File::new("Inspection report");
    draw(&mut file, &sheet);
    (vec![page(&sheet, PageKind::Text, Some(Eng))], file.finish())
}

fn text_base_fonts() -> (Vec<Page>, Vec<u8>) {
    one_page(|file, sheet| file.text_page(sheet, Style::BaseFonts))
}

fn text_cmyk() -> (Vec<Page>, Vec<u8>) {
    one_page(File::cmyk_page)
}

fn text_transparent() -> (Vec<Page>, Vec<u8>) {
    one_page(File::transparent_page)
}

fn text_script() -> (Vec<Page>, Vec<u8>) {
    one_page(|file, sheet| {
        file.text_page(sheet, Style::Embedded);
        file.add_script_and_attachment();
    })
}

fn text_page_sizes() -> (Vec<Page>, Vec<u8>) {
    let mut small = Sheet::blank((A4.0, A4.1 / 2.0));
    small.add(Typeface::Sans, 14.0, 60.0, 70.0, "Delivery note 5521");
    small.add(
        Typeface::Serif,
        12.0,
        60.0,
        100.0,
        "Four boxes of candles, one ladder and nine clay pots.",
    );
    let us_letter = (612.0, 792.0);
    let (turned, cropped) = (Sheet::letter(Eng, us_letter), Sheet::letter(Spa, us_letter));
    let mut file = File::new("Page sizes");
    file.text_page(&small, Style::Embedded);
    file.turned_page(&turned);
    file.cropped_page(&cropped, 36.0);
    let pages = vec![
        page(&small, PageKind::Text, Some(Eng)),
        page(&turned, PageKind::Text, Some(Eng)),
        page(&cropped, PageKind::Text, Some(Spa)),
    ];
    (pages, file.finish())
}

fn form() -> (Vec<Page>, Vec<u8>) {
    let mut sheet = Sheet::blank(A4);
    sheet.add(
        Typeface::Sans,
        16.0,
        60.0,
        80.0,
        "Application for a garden plot",
    );
    sheet.add(
        Typeface::Serif,
        11.5,
        60.0,
        112.0,
        "Please fill in all three fields and return this form before the end of April.",
    );
    let mut fields = Vec::new();
    for (index, (name, label, value)) in [
        ("applicant", "Name of the applicant", "Philippa Thistlewood"),
        ("plot", "Wanted plot", "Number 27 beside the pond"),
        ("since", "Member since", "9 June 2011"),
    ]
    .into_iter()
    .enumerate()
    {
        let baseline = 160.0 + 40.0 * index as f32;
        sheet.add(Typeface::Serif, 11.5, 60.0, baseline, label);
        let value = Run {
            typeface: Typeface::Sans,
            size: 11.0,
            left: 220.0,
            baseline,
            text: value.to_owned(),
        };
        fields.push((name, value));
    }
    let mut file = File::new("Garden plot");
    file.form_page(&sheet, &fields);
    let mut facts = page(&sheet, PageKind::Text, Some(Eng));
    for (_, value) in &fields {
        facts.words.extend(words_of_value(value));
    }
    (vec![facts], file.finish())
}

fn mixed() -> (Vec<Page>, Vec<u8>) {
    let sheets = [letter(Eng), letter(Deu), letter(Fra)];
    let mut file = File::new("Letter with two scans");
    file.text_page(&sheets[0], Style::Embedded);
    for sheet in &sheets[1..] {
        file.scanned_page(&Picture::of(sheet, 300).scanned(), Compression::Jpeg);
    }
    let pages = vec![
        page(&sheets[0], PageKind::Text, Some(Eng)),
        page(&sheets[1], PageKind::Picture, Some(Deu)),
        page(&sheets[2], PageKind::Picture, Some(Fra)),
    ];
    (pages, file.finish())
}

fn one_scan(dpi: u32, change: fn(Picture) -> Picture) -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let mut file = File::new("Scan");
    let picture = change(Picture::of(&sheet, dpi));
    file.scanned_page(&picture, Compression::Jpeg);
    (
        vec![page(&sheet, PageKind::Picture, Some(Eng))],
        file.finish(),
    )
}

fn scan_gray() -> (Vec<Page>, Vec<u8>) {
    one_scan(300, Picture::scanned)
}

fn scan_low_resolution() -> (Vec<Page>, Vec<u8>) {
    one_scan(100, Picture::scanned)
}

fn scan_noisy() -> (Vec<Page>, Vec<u8>) {
    one_scan(300, |picture| picture.scanned().with_dots(40_000))
}

fn scan_tilted() -> (Vec<Page>, Vec<u8>) {
    one_scan(300, |picture| picture.tilted().scanned())
}

fn scan_turned() -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let mut file = File::new("Turned scans");
    let mut picture = Picture::of(&sheet, 300).scanned();
    let mut pages = Vec::new();
    for _ in 0..4 {
        file.scanned_page(&picture, Compression::Jpeg);
        pages.push(page(&sheet, PageKind::Picture, Some(Eng)));
        picture = picture.turned();
    }
    (pages, file.finish())
}

fn scan_black_white() -> (Vec<Page>, Vec<u8>) {
    let mut file = File::new("Three scans");
    let mut pages = Vec::new();
    for language in [Eng, Deu, Fra] {
        let sheet = letter(language);
        let picture = Picture::of(&sheet, 300).black_and_white();
        file.scanned_page(&picture, Compression::Fax);
        pages.push(page(&sheet, PageKind::Picture, Some(language)));
    }
    (pages, file.finish())
}

fn scan_with_text() -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let mut file = File::new("Scan with text");
    file.recognized_page(&Picture::of(&sheet, 300).scanned(), &sheet);
    (vec![page(&sheet, PageKind::Text, Some(Eng))], file.finish())
}

fn scan_long() -> (Vec<Page>, Vec<u8>) {
    let mut file = File::new("Twenty scans");
    let mut pages = Vec::new();
    for number in 1..=20 {
        let language = [Eng, Deu, Fra][number % 3];
        let sheet = letter(language).with_footer(&format!("Page {number} of 20"));
        let picture = Picture::of(&sheet, 200).black_and_white();
        file.scanned_page(&picture, Compression::Fax);
        pages.push(page(&sheet, PageKind::Picture, Some(language)));
    }
    (pages, file.finish())
}

fn scan_empty() -> (Vec<Page>, Vec<u8>) {
    let sheet = Sheet::blank(A4);
    let mut file = File::new("Empty scan");
    file.scanned_page(&Picture::of(&sheet, 300).scanned(), Compression::Jpeg);
    (vec![page(&sheet, PageKind::Picture, None)], file.finish())
}

/// Every entry of the table points to a wrong place, as after a transfer that
/// changed the line ends.
fn damaged_table() -> (Vec<Page>, Vec<u8>) {
    let (pages, mut content) = text();
    let table = content
        .windows(6)
        .rposition(|bytes| bytes == b"\nxref\n")
        .expect("the file has a table");
    let mut in_table = content[table..].split_mut(|byte| *byte == b'\n');
    // An entry has ten digits for the place, and more after a space.
    for entry in in_table.by_ref().filter(|line| line.len() > 10) {
        if entry[..10].iter().all(u8::is_ascii_digit) {
            entry[7] = b'9';
        }
    }
    (pages, content)
}

fn damaged_start() -> (Vec<Page>, Vec<u8>) {
    let (pages, content) = text();
    let mut random = Random::new(3);
    let mut damaged: Vec<u8> = (0..3000).map(|_| random.next() as u8).collect();
    damaged.extend(content);
    (pages, damaged)
}

/// A transfer that stopped too early. The content of the last page has no end,
/// so programs that repair the file leave it out.
fn damaged_end() -> (Vec<Page>, Vec<u8>) {
    let texts = (1..=12).map(|day| {
        format!(
            "On {day} October 2023 the meter showed {}.",
            4700 + 11 * day
        )
    });
    let texts: Vec<_> = texts.collect();
    let sheet = lines(&texts.iter().map(String::as_str).collect::<Vec<_>>());
    let mut file = File::with_lists_first("Three pages", 3);
    for _ in 0..3 {
        file.text_page(&sheet, Style::BaseFonts);
    }
    let mut pages = vec![page(&sheet, PageKind::Text, Some(Eng)); 3];
    pages[2].language = None;
    pages[2].words.clear();
    (pages, file.cut_off())
}

/// A file that another program made once. `words` has the size of each page,
/// and each word after its place.
fn produced(content: &[u8], words: &'static str, language: Language) -> (Vec<Page>, Vec<u8>) {
    let mut pages: Vec<Page> = Vec::new();
    for line in words.lines() {
        let mut parts = line.splitn(5, ' ');
        let mut next = || parts.next().expect("the line is complete");
        let first = next();
        let number = |text: &str| text.parse::<f32>().expect("a place is a number");
        if first == "page" {
            pages.push(Page {
                width: number(next()),
                height: number(next()),
                kind: PageKind::Text,
                language: Some(language),
                words: Vec::new(),
            });
            continue;
        }
        let word = Word {
            left: number(first),
            top: number(next()),
            right: number(next()),
            bottom: number(next()),
            text: next().to_owned(),
        };
        let page = pages.last_mut().expect("the first line is a page");
        page.words.push(word);
    }
    (pages, content.to_vec())
}

macro_rules! produced {
    ($name:literal, $language:expr) => {
        produced(
            include_bytes!(concat!("../files/producers/", $name, ".pdf")),
            include_str!(concat!("../files/producers/", $name, ".words")),
            $language,
        )
    };
}

fn producer_chrome() -> (Vec<Page>, Vec<u8>) {
    produced!("chrome", Eng)
}

fn producer_chrome_arabic() -> (Vec<Page>, Vec<u8>) {
    produced!("chrome-arabic", Ara)
}

fn producer_macos() -> (Vec<Page>, Vec<u8>) {
    produced!("macos", Eng)
}

fn producer_libreoffice() -> (Vec<Page>, Vec<u8>) {
    produced!("libreoffice", Eng)
}

fn producer_latex() -> (Vec<Page>, Vec<u8>) {
    produced!("latex", Eng)
}

fn producer_cairo() -> (Vec<Page>, Vec<u8>) {
    produced!("cairo", Eng)
}

fn odd_hidden_text() -> (Vec<Page>, Vec<u8>) {
    const LEADING: f32 = 24.0;
    let mut sheet = Sheet::blank(A4);
    let mut pair = |typeface, size, baseline, texts: [&str; 2], is_one_line| {
        let [hidden, visible] = texts;
        let before = sheet::width_of(&format!("{hidden} "), typeface, size);
        let (left, below) = if is_one_line {
            (60.0 + before, 0.0)
        } else {
            (60.0, LEADING)
        };
        sheet.add(typeface, size, 60.0, baseline, hidden);
        sheet.add(typeface, size, left, baseline + below, visible);
    };
    let one = ["Copy for the tenant:", "the key was returned on 4 May."];
    pair(Typeface::Sans, 14.0, 90.0, one, true);
    let two = ["Line that nobody sees.", "The deposit is 640.00."];
    pair(Typeface::Serif, 14.0, 150.0, two, false);
    let mut file = File::new("Handover of a flat");
    file.hidden_text_page(&sheet, LEADING);
    (vec![page(&sheet, PageKind::Text, Some(Eng))], file.finish())
}

fn odd_page_size() -> (Vec<Page>, Vec<u8>) {
    let sheets = [letter(Eng), Sheet::letter(Spa, (612.0, 792.0))];
    let mut file = File::new("Two sizes");
    file.large_unit_page(&sheets[0]);
    file.page_without_size(&sheets[1]);
    let pages = vec![
        page(&sheets[0], PageKind::Text, Some(Eng)),
        page(&sheets[1], PageKind::Text, Some(Spa)),
    ];
    (pages, file.finish())
}

fn lines(lines: &[&str]) -> Sheet {
    let mut sheet = Sheet::blank(A4);
    for (index, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let baseline = 80.0 + 60.0 * index as f32;
        sheet.add(Typeface::Sans, 14.0, 60.0, baseline, line);
    }
    sheet
}

fn odd_layers() -> (Vec<Page>, Vec<u8>) {
    let sheet = lines(&["Plan of the cellar, first version."]);
    let shown = lines(&["", "The water pipe is in this layer."]);
    let hidden = lines(&["", "", "The old pipe is in a layer that is off."]);
    let mut file = File::new("Cellar");
    file.layers_page(&sheet, &shown, &hidden);
    let mut facts = page(&sheet, PageKind::Text, Some(Eng));
    facts.words.extend(shown.words());
    (vec![facts], file.finish())
}

fn odd_content_error() -> (Vec<Page>, Vec<u8>) {
    let sheet = lines(&["This line stands before the error.", "This one follows it."]);
    let mut file = File::new("Errors");
    let errors: [&[u8]; 4] = [
        b"\x80\x81 ] >> )",
        b"1.2.3 0 0 rg 0 g",
        b"<< /A >> foo",
        b"12-5 w 1 w",
    ];
    for error in errors {
        file.page_with_error(&sheet, error);
    }
    let pages = errors.map(|_| page(&sheet, PageKind::Text, Some(Eng)));
    (pages.into(), file.finish())
}

fn odd_default_color() -> (Vec<Page>, Vec<u8>) {
    one_page(File::exchanged_colors_page)
}

fn odd_annotations() -> (Vec<Page>, Vec<u8>) {
    one_page(File::annotated_page)
}

fn odd_plan() -> (Vec<Page>, Vec<u8>) {
    let mut sheet = Sheet::blank((2383.94, 3370.39));
    for (size, baseline, text) in [
        (90.0, 300.0, "Community hall, ground floor"),
        (40.0, 420.0, "Scale one to fifty, 3 February 2022"),
        (24.0, 3200.0, "All lengths are in millimeters."),
    ] {
        sheet.add(Typeface::Sans, size, 200.0, baseline, text);
    }
    let mut file = File::new("Plan");
    file.plan_page(&sheet);
    (vec![page(&sheet, PageKind::Text, Some(Eng))], file.finish())
}

fn odd_pattern() -> (Vec<Page>, Vec<u8>) {
    let sheet = Sheet::blank(A4);
    let mut file = File::new("Pattern");
    file.pattern_page(A4);
    (vec![page(&sheet, PageKind::Picture, None)], file.finish())
}

fn one_picture(encode: fn(&Picture) -> Vec<u8>) -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let content = encode(&Picture::of(&sheet, 150));
    (vec![page(&sheet, PageKind::Picture, Some(Eng))], content)
}

fn page_png() -> (Vec<Page>, Vec<u8>) {
    one_picture(|picture| png(picture, true))
}

fn page_no_resolution() -> (Vec<Page>, Vec<u8>) {
    one_picture(|picture| png(picture, false))
}

fn page_transparent() -> (Vec<Page>, Vec<u8>) {
    one_picture(transparent_png)
}

fn page_bmp() -> (Vec<Page>, Vec<u8>) {
    one_picture(bmp)
}

fn page_gif() -> (Vec<Page>, Vec<u8>) {
    one_picture(gif)
}

fn page_webp() -> (Vec<Page>, Vec<u8>) {
    one_picture(webp)
}

/// No library with a permissive license writes this format, so the file is in
/// the repository. `README.md` says how it was made.
fn page_heic() -> (Vec<Page>, Vec<u8>) {
    one_picture(|_| include_bytes!("../files/page.heic").to_vec())
}

fn pages_tif() -> (Vec<Page>, Vec<u8>) {
    let languages = [Eng, Deu, Fra];
    let sheets = languages.map(letter);
    let pictures = sheets.each_ref().map(|sheet| Picture::of(sheet, 200));
    let pages = sheets.iter().zip(languages);
    let pages = pages.map(|(sheet, language)| page(sheet, PageKind::Picture, Some(language)));
    (pages.collect(), tiff(&pictures))
}

fn photo_turned() -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let content = jpeg_on_its_side(&Picture::of(&sheet, 200).scanned());
    (vec![page(&sheet, PageKind::Picture, Some(Eng))], content)
}
