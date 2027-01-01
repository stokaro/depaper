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

pub mod barcodes;
pub mod contract;
pub mod growing;
mod images;
pub mod letters;
pub mod mail;
pub mod office;
pub mod old_sheet;
pub mod open;
pub mod page_samples;
mod pdf;
mod profile;
mod raster;
pub mod rich_text;
mod sheet;
pub mod signed;
mod text;

use pdf_writer::{Date, Rect};
use serde::{Serialize, Serializer};

use crate::images::{
    bmp, boat, deep_png, fax_tiff, gif, jpeg_on_its_side, jpeg_with_profile, palette_png, png,
    tiff, transparent_png, webp,
};
pub use crate::pdf::{BROKEN_PROPERTIES, PROPERTIES};
use crate::pdf::{Compression, File, Information, Naming, Photo, Style, words_of_value};
use crate::raster::{Picture, Random};
use crate::sheet::{A4, Run, Sheet, Typeface};
use crate::text::Language::{
    Ara, Ces, ChiSim, Deu, Ell, Eng, Fra, Heb, Ita, Jpn, Kat, Pol, Rus, Spa,
};

pub use crate::sheet::Word;
pub use crate::text::Language;

/// A scanner label with four empty modules on each side.
pub fn barcode_label() -> Vec<u8> {
    use qrcode::{Color, EcLevel, QrCode};

    let code = QrCode::with_error_correction_level("Marlowe 40713", EcLevel::M).unwrap();
    let side = (code.width() + 8) * 8;
    let mut pixels = vec![255; side * side];
    for (offset, pixel) in pixels.iter_mut().enumerate() {
        let x = offset % side / 8;
        let y = offset / side / 8;
        let inside = 4..code.width() + 4;
        if inside.contains(&x) && inside.contains(&y) && code[(x - 4, y - 4)] == Color::Dark {
            *pixel = 0;
        }
    }
    let width = u32::try_from(side).unwrap();
    png(
        &Picture {
            width,
            height: width,
            dpi: 300,
            pixels,
        },
        true,
    )
}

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
    /// Invisible words of an earlier recognition that are not on the page. A
    /// program that trusts them returns a wrong text.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wrong_words: Vec<Word>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PageKind {
    /// The file has the text of the page. It can be invisible.
    Text,
    /// The page is only a picture.
    Picture,
    /// The file has a part of the text. The other part is only in a picture.
    Both,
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
    recipe("text-links.pdf", PDF, text_links, "Five kinds of links, bookmarks in three levels, page labels, and names with rare letters."),
    recipe("text-tagged.pdf", PDF, text_tagged, "A tagged page with the constructs of Microsoft Word. The word Łódź changes the font in its middle."),
    recipe("text-properties.pdf", PDF, text_properties, "Properties in each form of XMP: lists, languages, attributes, groups, and a name of nobody."),
    recipe("text-properties-broken.pdf", PDF, text_properties_broken, "The XML of the properties stops in its middle."),
    recipe("text-50-letters.pdf", PDF, text_50_letters, "One line. The text of the file has 50 characters."),
    recipe("text-51-letters.pdf", PDF, text_51_letters, "One line. The text of the file has 51 characters."),
    recipe("named-cyrillic.pdf", PDF, named_cyrillic, "Arial and Times New Roman by name, not embedded: a page with a list of the letters, a page without one, and the same page with embedded fonts."),
    recipe("named-polish.pdf", PDF, named_polish, "Helvetica and Times by name, with the names of Polish letters, and the same page with embedded fonts."),
    recipe("named-greek.pdf", PDF, named_greek, "Helvetica and Times by name, with the names of Greek letters, and the same page with embedded fonts."),
    recipe("named-czech-short.pdf", PDF, named_czech_short, "One line of Czech in Helvetica, not embedded. The text of the file has fewer than 50 characters."),
    recipe("named-japanese.pdf", PDF, named_japanese, "MS Mincho by name, with codes from a public list. Each line is one word."),
    recipe("named-georgian.pdf", PDF, named_georgian, "A line of Georgian in Sylfaen, not embedded, over a scan in English. No free font of Depaper has these letters."),
    recipe("form.pdf", PDF, form, "A form with filled fields. The values are only in the fields."),
    recipe("mixed.pdf", PDF, mixed, "One page of text, then two scans."),
    recipe("scan-gray.pdf", PDF, scan_gray, "A clean scan, 300 dpi, gray, JPEG."),
    recipe("scan-black-white.pdf", PDF, scan_black_white, "Three scans in English, German and French, 300 dpi, black and white, fax compression."),
    recipe("scan-low-resolution.pdf", PDF, scan_low_resolution, "A scan with only 100 dpi."),
    recipe("scan-noisy.pdf", PDF, scan_noisy, "A scan with 40,000 black dots."),
    recipe("scan-tilted.pdf", PDF, scan_tilted, "A scan that is turned clockwise by three degrees."),
    recipe("scan-tilted-pages.pdf", PDF, scan_tilted_pages, "The same page as three scans: with 100 dpi, turned by three and by six degrees, and with 300 dpi, turned by six degrees."),
    recipe("scan-tilted-slip.pdf", PDF, scan_tilted_slip, "Four small lines, 100 dpi, turned clockwise by six degrees. Tesseract finds no text before the page is level."),
    recipe("scan-turned-tilted.pdf", PDF, scan_turned_tilted, "Three scans that are turned by six degrees, and then by 90, 180 and 270 degrees."),
    recipe("scan-turned.pdf", PDF, scan_turned, "Four scans: upright, and turned clockwise by 90, 180 and 270 degrees."),
    recipe("scan-with-text.pdf", PDF, scan_with_text, "A scan with the invisible text of an earlier recognition, in a font that is not embedded."),
    recipe("scan-old-text.pdf", PDF, scan_old_text, "A line of text, and a scan below it with the invisible and wrong text of an earlier recognition."),
    recipe("scan-tagged.pdf", PDF, scan_tagged, "The scan of scan-gray.pdf. The file says that it is tagged, but the structure is empty."),
    recipe("scan-long.pdf", PDF, scan_long, "Twenty scans, 200 dpi, black and white."),
    recipe("scan-borders.pdf", PDF, scan_borders, "Three scans: with the dark lid of the scanner at the right and at the bottom, tilted with the lid on all sides and a shadow at the left, and with light words on a dark bar that is a part of the page."),
    recipe("scan-dark-bars.pdf", PDF, scan_dark_bars, "Eight small scans with a dark bar at the top and at the bottom. The bars are 4 to 7 mm high, black or gray, with white words of 9 or 11 points."),
    recipe("scan-short-turned.pdf", PDF, scan_short_turned, "Six short lines that stand on their head."),
    recipe("scan-empty.pdf", PDF, scan_empty, "A scan of an empty sheet."),
    recipe("producer-chrome.pdf", PDF, producer_chrome, "Printed by Chrome: TrueType fonts with Identity-H, and a sign as Type 3."),
    recipe("producer-chrome-arabic.pdf", PDF, producer_chrome_arabic, "Arabic and Hebrew, printed by Chrome. Marks in the file give the text of single letters."),
    recipe("producer-chrome-hebrew.pdf", PDF, producer_chrome_hebrew, "Hebrew, printed by Chromium. Each line has numbers, brackets or a Latin name inside."),
    recipe("producer-macos.pdf", PDF, producer_macos, "Printed by a program on macOS: TrueType fonts with MacRomanEncoding."),
    recipe("producer-libreoffice.pdf", PDF, producer_libreoffice, "Exported by LibreOffice: TrueType fonts, and on the second page a Type 1 font."),
    recipe("producer-latex.pdf", PDF, producer_latex, "Made by pdfTeX: Type 1 fonts with own encodings, and a formula."),
    recipe("producer-xelatex.pdf", PDF, producer_xelatex, "Made by XeTeX: OpenType fonts with CFF outlines and Identity-H, and ligatures."),
    recipe("producer-cairo.pdf", PDF, producer_cairo, "Drawn by cairo: TrueType fonts, and on the second page a Type 1C font."),
    recipe("odd-hidden-text.pdf", PDF, odd_hidden_text, "Invisible text stands before visible text and moves it."),
    recipe("odd-page-size.pdf", PDF, odd_page_size, "A page with a unit of two points, and a page with its size in the list of pages."),
    recipe("odd-layers.pdf", PDF, odd_layers, "A picture and a text in a layer that is off, and a text in a layer that is on."),
    recipe("odd-content-error.pdf", PDF, odd_content_error, "Four pages with an error between two lines. Viewers show both lines."),
    recipe("odd-default-color.pdf", PDF, odd_default_color, "The page says that its red is green."),
    recipe("odd-annotations.pdf", PDF, odd_annotations, "A note, a highlight and a free text without a drawing, and a stamp with one."),
    recipe("odd-plan.pdf", PDF, odd_plan, "An A0 plan with a font that is not embedded."),
    recipe("odd-huge-page.pdf", PDF, odd_huge_page, "A page of 20,000 x 600 points. Some viewers stop at 14,400."),
    recipe("odd-pattern.pdf", PDF, odd_pattern, "No text, only small shapes that look like letters on their head."),
    recipe("odd-slanted-lines.pdf", PDF, odd_slanted_lines, "No text, only a drawing of slanted lines."),
    recipe("damaged-table.pdf", PDF, damaged_table, "The table of objects at the end is wrong."),
    recipe("damaged-start.pdf", "application/octet-stream", damaged_start, "3,000 random bytes stand before the PDF."),
    recipe("damaged-end.pdf", PDF, damaged_end, "Three pages of text. The file ends in the content of the last one."),
    recipe("page.png", "image/png", page_png, "A page with 150 dpi."),
    recipe("page-no-resolution.png", "image/png", page_no_resolution, "The same page without a resolution in the file."),
    recipe("page-transparent.png", "image/png", page_transparent, "Black letters on a transparent background."),
    recipe("page-palette.png", "image/png", page_palette, "Sixteen colors. The background is transparent, and its color in the file is black."),
    recipe("page-16-bit.png", "image/png", page_16_bit, "Gray with 16 bits for each pixel."),
    recipe("page-arabic.png", "image/png", page_arabic, "Arabic, 200 dpi. This file is not made by code of this crate."),
    recipe("page-hebrew.png", "image/png", page_hebrew, "Hebrew, 200 dpi. This file is not made by code of this crate."),
    recipe("page-chinese.png", "image/png", page_chinese, "Simplified Chinese, 200 dpi. Each line is one word. This file is not made by code of this crate."),
    recipe("page-japanese.png", "image/png", page_japanese, "Japanese, 200 dpi. Each line is one word. This file is not made by code of this crate."),
    recipe("page.bmp", "image/bmp", page_bmp, "A page without a resolution in the file."),
    recipe("page.gif", "image/gif", page_gif, "A page without a resolution in the file."),
    recipe("page.webp", "image/webp", page_webp, "A page without a resolution in the file."),
    recipe("page.heic", "image/heic", page_heic, "The same page as a phone stores it. This file is not made by code."),
    recipe("pages.tif", "image/tiff", pages_tif, "Three frames in English, German and French, 200 dpi."),
    recipe("pages-fax.tif", "image/tiff", pages_fax, "Two frames in English and German, black and white, fax compression, with a resolution in centimeters."),
    recipe("photo-turned.jpg", "image/jpeg", photo_turned, "Stored on its side, with the mark of a camera."),
    recipe("photo-profile.jpg", "image/jpeg", photo_profile, "200 dpi, with a color profile that shows a red box in green."),
    recipe("photo-profile.heic", "image/heic", photo_profile_heic, "The same photo and profile as a phone stores them. This file is not made by code."),
    recipe("picture-cmyk.jpg", "image/jpeg", picture_cmyk, "The page of page.png and a red box in the colors of a printing press, without a color profile. This file is not made by code of this crate."),
];

fn page(sheet: &Sheet, kind: PageKind, language: Option<Language>) -> Page {
    Page {
        width: sheet.width,
        height: sheet.height,
        kind,
        language,
        words: sheet.words(),
        wrong_words: Vec::new(),
    }
}

fn letter(language: Language) -> Sheet {
    Sheet::letter(language, A4)
}

fn text() -> (Vec<Page>, Vec<u8>) {
    let sheets = [letter(Eng), letter(Deu)];
    let mut file = File::new("Inspection report");
    file.names_direction = true;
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

fn text_properties() -> (Vec<Page>, Vec<u8>) {
    one_page(|file, sheet| {
        file.text_page(sheet, Style::Embedded);
        file.add_properties(PROPERTIES);
    })
}

fn text_properties_broken() -> (Vec<Page>, Vec<u8>) {
    one_page(|file, sheet| {
        file.text_page(sheet, Style::Embedded);
        file.add_properties(BROKEN_PROPERTIES);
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

fn text_links() -> (Vec<Page>, Vec<u8>) {
    let sheets = [
        lines(&[
            "Handbook of the rowing club",
            "The price list is on the web.",
            "The rules are on the next page.",
            "Look up the opening hours.",
            "Say hello to the reader.",
            "See which boats we have.",
        ]),
        lines(&[
            "Always wear a life jacket on the water.",
            "The boathouse is open from 9:00 to 18:30.",
            "We have four canoes and two sailing boats.",
        ]),
    ];
    let mut file = File::new("Handbook of the Żuraw rowing club");
    file.information = Some(Information {
        author: "Zdzisława Wieśniak",
        subject: "Rules, prices and boats",
        keywords: "rowing, boats, Łódź",
        creator: "Depaper test documents",
        created: Date::new(2025)
            .month(4)
            .day(17)
            .hour(8)
            .minute(30)
            .second(15)
            .utc_offset_hour(2)
            .utc_offset_minute(0),
    });
    file.linked_pages(sheets.each_ref());
    let pages = sheets.map(|sheet| page(&sheet, PageKind::Text, Some(Eng)));
    (pages.into(), file.finish())
}

fn text_tagged() -> (Vec<Page>, Vec<u8>) {
    const LEFT: f32 = 72.0;
    let mut sheet = Sheet::blank(A4);
    for (size, baseline, text) in [
        (16.0, 90.0, "The green boat"),
        (
            11.0,
            130.0,
            "Mrs Wieśniak’s boat was built in Łódź in 1987 – it cost 4,350 €.",
        ),
        (
            11.0,
            330.0,
            "It needs new paint before the summer, and the left oar is too short.",
        ),
        (9.0, 800.0, "Page 1 of 1"),
    ] {
        sheet.add(Typeface::Sans, size, LEFT, baseline, text);
    }
    sheet.bars.push([LEFT, 98.0, A4.0 - 2.0 * LEFT, 0.8]);
    let (width, height) = (320, 200);
    let photo = Photo {
        data: boat(width, height),
        width,
        height,
        place: Rect::new(LEFT, 542.0, LEFT + 240.0, 692.0),
        description: "A green boat on a river",
    };
    let mut file = File::new("The green boat");
    file.information = Some(Information {
        author: "Rosamund Fennimore",
        subject: "Repairs",
        keywords: "boat, paint",
        creator: "Depaper test documents",
        created: Date::new(2025).month(2).day(3).hour(14).minute(5).second(9),
    });
    file.word_page(&sheet, &photo);
    (vec![page(&sheet, PageKind::Text, Some(Eng))], file.finish())
}

/// A page across with one line of large letters.
fn one_line(text: &str) -> (Vec<Page>, Vec<u8>) {
    let mut sheet = Sheet::blank((A4.1, A4.0));
    sheet.add(Typeface::Sans, 26.0, 60.0, 200.0, text);
    let mut file = File::new("One line");
    file.text_page(&sheet, Style::Embedded);
    (vec![page(&sheet, PageKind::Text, Some(Eng))], file.finish())
}

fn text_50_letters() -> (Vec<Page>, Vec<u8>) {
    one_line("The ferry to Hollow Garden leaves at seven in May.")
}

fn text_51_letters() -> (Vec<Page>, Vec<u8>) {
    one_line("The ferry to Hollow Garden leaves at seven in June.")
}

/// The last page shows the same with embedded fonts, so a test can compare.
fn named(language: Language, namings: &[Naming]) -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(language);
    let mut file = File::new("Letters");
    let mut pages = Vec::new();
    for naming in namings {
        file.named_page(&sheet, *naming);
        pages.push(page(&sheet, PageKind::Text, Some(language)));
    }
    file.text_page(&sheet, Style::Embedded);
    pages.push(page(&sheet, PageKind::Text, Some(language)));
    (pages, file.finish())
}

fn named_cyrillic() -> (Vec<Page>, Vec<u8>) {
    named(Rus, &[Naming::TrueType, Naming::Symbolic])
}

fn named_polish() -> (Vec<Page>, Vec<u8>) {
    named(Pol, &[Naming::Type1])
}

fn named_greek() -> (Vec<Page>, Vec<u8>) {
    named(Ell, &[Naming::Type1])
}

fn named_czech_short() -> (Vec<Page>, Vec<u8>) {
    let sheet = lines(&["Příloha č. 7, částka za běžné zboží"]);
    let mut file = File::new("Attachment");
    file.named_page(&sheet, Naming::Type1);
    (vec![page(&sheet, PageKind::Text, Some(Ces))], file.finish())
}

/// The facts of a page whose letters all have the same width, in thousandths
/// of the size of the font.
fn page_of_equal_letters(sheet: &Sheet, language: Language, width: f32) -> Page {
    let mut facts = page(sheet, PageKind::Text, Some(language));
    let places = sheet.runs.iter().flat_map(|run| {
        let mut left = run.left;
        run.text.split(' ').map(move |word| {
            let start = left;
            let letter = run.size * width / 1000.0;
            left += letter * (word.chars().count() + 1) as f32;
            (start, left - letter)
        })
    });
    for (word, (left, right)) in facts.words.iter_mut().zip(places) {
        (word.left, word.right) = (left, right);
    }
    facts
}

fn named_japanese() -> (Vec<Page>, Vec<u8>) {
    let sheet = lines(&[
        "修理のお知らせ",
        "時計の修理が終わりました。",
        "料金は八千円です。",
        "金曜日までに店へ来てください。",
        "受付は二階にあります。",
        "ご利用ありがとうございます。",
    ]);
    let mut file = File::new("Repair");
    file.japanese_page(&sheet);
    let facts = page_of_equal_letters(&sheet, Jpn, 1000.0);
    (vec![facts], file.finish())
}

fn named_georgian() -> (Vec<Page>, Vec<u8>) {
    const TOP: f32 = 140.0;
    let sheet = lines(&["მიღებულია ხუთშაბათს"]);
    let mut scanned = Sheet::blank((A4.0, 160.0));
    for (index, line) in [
        "We return the two lamps that you lent us in spring.",
        "One shade has a scratch, and we pay 18.40 for it.",
    ]
    .into_iter()
    .enumerate()
    {
        let baseline = 40.0 + 24.0 * index as f32;
        scanned.add(Typeface::Serif, 14.0, 60.0, baseline, line);
    }
    let mut file = File::new("Lamps");
    file.georgian_page(&sheet, &Picture::of(&scanned, 300).scanned(), TOP);
    let mut facts = page_of_equal_letters(&sheet, Kat, 500.0);
    facts.kind = PageKind::Both;
    facts.words.extend(scanned.lowered(TOP).words());
    (vec![facts], file.finish())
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

fn scan_tilted_slip() -> (Vec<Page>, Vec<u8>) {
    let mut sheet = Sheet::blank((300.0, 170.0));
    for (index, line) in [
        "Dear neighbor, the two lamps",
        "that you lent us are back.",
        "One shade has a scratch, and",
        "we pay 18.40 for it in May.",
    ]
    .into_iter()
    .enumerate()
    {
        let baseline = 60.0 + 12.0 * index as f32;
        sheet.add(Typeface::Serif, 8.0, 40.0, baseline, line);
    }
    let picture = Picture::of(&sheet, 100).tilted().tilted();
    let mut file = File::new("Slip");
    file.scanned_page(&picture.scanned(), Compression::Jpeg);
    (
        vec![page(&sheet, PageKind::Picture, Some(Eng))],
        file.finish(),
    )
}

fn scan_tilted() -> (Vec<Page>, Vec<u8>) {
    one_scan(300, |picture| picture.tilted().scanned())
}

fn scan_tilted_pages() -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let mut file = File::new("Tilted scans");
    let low = Picture::of(&sheet, 100).tilted();
    let high = Picture::of(&sheet, 300).tilted();
    for picture in [low.clone(), low.tilted(), high.tilted()] {
        file.scanned_page(&picture.scanned(), Compression::Jpeg);
    }
    let facts = || page(&sheet, PageKind::Picture, Some(Eng));
    (vec![facts(), facts(), facts()], file.finish())
}

fn scan_turned_tilted() -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let mut file = File::new("Turned and tilted scans");
    let mut picture = Picture::of(&sheet, 300).tilted().tilted().scanned();
    let mut pages = Vec::new();
    for _ in 0..3 {
        picture = picture.turned();
        file.scanned_page(&picture, Compression::Jpeg);
        pages.push(page(&sheet, PageKind::Picture, Some(Eng)));
    }
    (pages, file.finish())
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

fn scan_old_text() -> (Vec<Page>, Vec<u8>) {
    /// Where the scan begins.
    const TOP: f32 = 110.0;
    const SCAN: (f32, f32) = (A4.0, 200.0);
    let paragraph = |lines: [&str; 3]| {
        let mut sheet = Sheet::blank(SCAN);
        for (index, line) in lines.into_iter().enumerate() {
            let baseline = 40.0 + 24.0 * index as f32;
            sheet.add(Typeface::Serif, 14.0, 60.0, baseline, line);
        }
        sheet
    };
    let scanned = paragraph([
        "The roof of the boathouse leaks near the east window.",
        "Two planks and nine meters of rope are missing.",
        "The repair costs 276.30 and starts on 5 May.",
    ]);
    // Each word differs from all words of the page.
    let mut recognized = paragraph([
        "Tbc rocf cf tbc bcatbouse lcaks ncar tbc cast wlndcw.",
        "Twc plarks ard nlne rneters cf rcpe arc rnissing.",
        "Tbc repalr ccsts 2T6.3O ard slarts cn S Nay.",
    ])
    .lowered(TOP);
    recognized.height = A4.1;
    let mut visible = Sheet::blank(A4);
    let line = "Report of the harbor master, 21 April 2025";
    visible.add(Typeface::Sans, 14.0, 60.0, 80.0, line);
    let mut file = File::new("Report");
    let picture = Picture::of(&scanned, 300).scanned();
    file.partly_scanned_page(&visible, &picture, TOP, &recognized);
    let mut facts = page(&visible, PageKind::Both, Some(Eng));
    facts.words.extend(scanned.lowered(TOP).words());
    facts.wrong_words = recognized.words();
    (vec![facts], file.finish())
}

fn scan_tagged() -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let mut file = File::new("Scan");
    let picture = Picture::of(&sheet, 300).scanned();
    file.scanned_page(&picture, Compression::Jpeg);
    file.claim_tags();
    (
        vec![page(&sheet, PageKind::Picture, Some(Eng))],
        file.finish(),
    )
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

fn scan_borders() -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let clean = Picture::of(&sheet, 300);
    let mut file = File::new("Scans with borders");
    for picture in [
        clean.clone().on_dark_lid(545.0, 780.0),
        clean.clone().with_shadow(45.0).tilted_beside(0),
        clean.with_dark_bar(0.0, 90.0, 0),
    ] {
        file.scanned_page(&picture.scanned(), Compression::Jpeg);
    }
    let facts = || page(&sheet, PageKind::Picture, Some(Eng));
    (vec![facts(), facts(), facts()], file.finish())
}

fn scan_dark_bars() -> (Vec<Page>, Vec<u8>) {
    const SIZE: (f32, f32) = (298.0, 420.0);
    let mut file = File::new("Scans with dark bars");
    let mut pages = Vec::new();
    for millimeters in [4.0, 5.0, 6.0, 7.0] {
        let bar = millimeters * 72.0 / 25.4;
        // Larger words do not fit into the lowest bar.
        let large = if bar < 14.0 { 9.0 } else { 11.0 };
        for (top, bottom) in [((9.0, 20), (large, 60)), ((large, 45), (9.0, 20))] {
            let mut sheet = Sheet::blank(SIZE);
            // The words stand in the middle of the bar.
            let baseline = |size: f32| bar / 2.0 + size * 0.36;
            let height = SIZE.1 - bar;
            let head = "Boathouse Supplies Number 2031";
            sheet.add(Typeface::Sans, top.0, 30.0, baseline(top.0), head);
            for (index, line) in [
                "Dear neighbor,",
                "the two lamps are back from the workshop.",
                "One of them has a scratch on its foot.",
                "We pay 18.40 for the new cable.",
                "Thank you very much for your patience.",
            ]
            .into_iter()
            .enumerate()
            {
                let baseline = 90.0 + 20.0 * index as f32;
                sheet.add(Typeface::Serif, 12.0, 30.0, baseline, line);
            }
            let foot = "Please keep this page with the lamps";
            sheet.add(
                Typeface::Sans,
                bottom.0,
                30.0,
                height + baseline(bottom.0),
                foot,
            );
            let picture = Picture::of(&sheet, 300)
                .with_dark_bar(0.0, bar, top.1)
                .with_dark_bar(height, SIZE.1, bottom.1);
            file.scanned_page(&picture.scanned(), Compression::Jpeg);
            pages.push(page(&sheet, PageKind::Picture, Some(Eng)));
        }
    }
    (pages, file.finish())
}

fn scan_short_turned() -> (Vec<Page>, Vec<u8>) {
    let mut sheet = Sheet::blank(A4);
    for (index, line) in [
        "Dear neighbor,",
        "the two lamps are back.",
        "One has a scratch.",
        "We pay 18.40 for it.",
        "Thank you very much.",
        "The people next door",
    ]
    .into_iter()
    .enumerate()
    {
        let baseline = 90.0 + 20.0 * index as f32;
        sheet.add(Typeface::Serif, 12.0, 70.0, baseline, line);
    }
    let mut file = File::new("Short letter");
    let picture = Picture::of(&sheet, 300).scanned().turned().turned();
    file.scanned_page(&picture, Compression::Jpeg);
    (
        vec![page(&sheet, PageKind::Picture, Some(Eng))],
        file.finish(),
    )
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
fn produced(
    content: &[u8],
    words: &'static str,
    kind: PageKind,
    language: Language,
) -> (Vec<Page>, Vec<u8>) {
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
                kind,
                language: Some(language),
                words: Vec::new(),
                wrong_words: Vec::new(),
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
            PageKind::Text,
            $language,
        )
    };
}

macro_rules! drawn {
    ($name:literal, $language:expr) => {
        produced(
            include_bytes!(concat!("../files/recognition/", $name, ".png")),
            include_str!(concat!("../files/recognition/", $name, ".words")),
            PageKind::Picture,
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

fn producer_chrome_hebrew() -> (Vec<Page>, Vec<u8>) {
    produced!("chrome-hebrew", Heb)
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

fn producer_xelatex() -> (Vec<Page>, Vec<u8>) {
    produced!("xelatex", Eng)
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

fn odd_huge_page() -> (Vec<Page>, Vec<u8>) {
    let mut sheet = Sheet::blank((20_000.0, 600.0));
    for (left, text) in [
        (100.0, "The river from the spring"),
        (9_800.0, "past the old mill"),
        (19_300.0, "to the lighthouse"),
    ] {
        sheet.add(Typeface::Sans, 48.0, left, 300.0, text);
    }
    let mut file = File::new("Map of the river");
    file.text_page(&sheet, Style::Embedded);
    (vec![page(&sheet, PageKind::Text, Some(Eng))], file.finish())
}

fn odd_pattern() -> (Vec<Page>, Vec<u8>) {
    let sheet = Sheet::blank(A4);
    let mut file = File::new("Pattern");
    file.pattern_page(A4);
    (vec![page(&sheet, PageKind::Picture, None)], file.finish())
}

fn odd_slanted_lines() -> (Vec<Page>, Vec<u8>) {
    let sheet = Sheet::blank(A4);
    let mut file = File::new("Slanted lines");
    let tops = (0..12).map(|index| 100.0 + 50.0 * index as f32);
    let picture = Picture::of(&sheet, 300).with_slanted_lines(tops);
    file.scanned_page(&picture.scanned(), Compression::Jpeg);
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

fn page_palette() -> (Vec<Page>, Vec<u8>) {
    one_picture(palette_png)
}

fn page_16_bit() -> (Vec<Page>, Vec<u8>) {
    one_picture(deep_png)
}

fn page_arabic() -> (Vec<Page>, Vec<u8>) {
    drawn!("arabic", Ara)
}

fn page_hebrew() -> (Vec<Page>, Vec<u8>) {
    drawn!("hebrew", Heb)
}

fn page_chinese() -> (Vec<Page>, Vec<u8>) {
    drawn!("chinese", ChiSim)
}

fn page_japanese() -> (Vec<Page>, Vec<u8>) {
    drawn!("japanese", Jpn)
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

fn frames(languages: &[Language], encode: fn(&[Picture]) -> Vec<u8>) -> (Vec<Page>, Vec<u8>) {
    let (pages, pictures): (Vec<_>, Vec<_>) = languages
        .iter()
        .map(|language| {
            let sheet = letter(*language);
            let facts = page(&sheet, PageKind::Picture, Some(*language));
            (facts, Picture::of(&sheet, 200))
        })
        .unzip();
    (pages, encode(&pictures))
}

fn pages_tif() -> (Vec<Page>, Vec<u8>) {
    frames(&[Eng, Deu, Fra], tiff)
}

fn pages_fax() -> (Vec<Page>, Vec<u8>) {
    frames(&[Eng, Deu], fax_tiff)
}

fn photo_turned() -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let content = jpeg_on_its_side(&Picture::of(&sheet, 200).scanned());
    (vec![page(&sheet, PageKind::Picture, Some(Eng))], content)
}

fn photo_profile() -> (Vec<Page>, Vec<u8>) {
    let sheet = letter(Eng);
    let content = jpeg_with_profile(&Picture::of(&sheet, 200).scanned());
    (vec![page(&sheet, PageKind::Picture, Some(Eng))], content)
}

/// Made like `page.heic`, from `photo-profile.jpg`.
fn photo_profile_heic() -> (Vec<Page>, Vec<u8>) {
    let (pages, _) = photo_profile();
    let content = include_bytes!("../files/photo-profile.heic").to_vec();
    (pages, content)
}

/// `files/picture-cmyk.py` made it from `page.png`.
fn picture_cmyk() -> (Vec<Page>, Vec<u8>) {
    one_picture(|_| include_bytes!("../files/picture-cmyk.jpg").to_vec())
}
