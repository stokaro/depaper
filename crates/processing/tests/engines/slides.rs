//! Presentations: the pages look as DeckCraft draws them, and a long file needs
//! little memory.

use std::io::Cursor;
use std::path::Path;

use depaper_processing::{Missing, OfficeFile, Stop};
use depaper_test_documents::office::{self, Parts, pack};
use depaper_test_documents::open;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

use crate::common::*;
use crate::office::{
    PPTX, add, assert_archive_has, change, convert_file, fonts, missing_fonts, pictures,
};
use crate::pages::ODP;

const FIRST: &str = "ppt/slides/slide1.xml";
const SECOND: &str = "ppt/slides/slide2.xml";
const OWN_PHOTO: &str = "ppt/media/photo.jpg";

/// More points beside each other that differ are something that a person can see.
/// The edge of a letter or a photo has up to two on another place.
const MOST_WRONG: usize = 3;

/// The number of the shape, its place in points, and its XML.
fn shape(id: u32, [x, y, wide, high]: [u32; 4], turn: &str, form: &str, text: &str) -> String {
    let [x, y, wide, high] = [x, y, wide, high].map(|points| points * 12_700);
    let (geometry, rest) = form.split_once('|').unwrap_or((form, ""));
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Shape {id}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>\
         <p:spPr><a:xfrm {turn}><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{wide}\" cy=\"{high}\"/>\
         </a:xfrm><a:prstGeom prst=\"{geometry}\"><a:avLst/></a:prstGeom>{rest}</p:spPr>\
         <p:txBody><a:bodyPr/><a:p>{text}</a:p></p:txBody></p:sp>"
    )
}

fn picture(id: u32, [x, y, wide, high]: [u32; 4], turn: &str, crop: &str, rest: &str) -> String {
    let [x, y, wide, high] = [x, y, wide, high].map(|points| points * 12_700);
    format!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"Photo\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>\
         <p:blipFill><a:blip r:embed=\"rId9\"/>{crop}<a:stretch><a:fillRect/></a:stretch>\
         </p:blipFill><p:spPr><a:xfrm {turn}><a:off x=\"{x}\" y=\"{y}\"/>\
         <a:ext cx=\"{wide}\" cy=\"{high}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/>\
         </a:prstGeom>{rest}</p:spPr></p:pic>"
    )
}

fn fill(color: &str) -> String {
    format!("<a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill>")
}

fn line(points: f64, color: &str, rest: &str) -> String {
    let width = points * 12_700.0;
    format!("<a:ln w=\"{width:.0}\">{}{rest}</a:ln>", fill(color))
}

fn run(attributes: &str, inside: &str, text: &str) -> String {
    format!(
        "<a:r><a:rPr lang=\"en-US\" sz=\"1400\" {attributes}>{inside}</a:rPr><a:t>{text}</a:t></a:r>"
    )
}

/// A photo with colors that say which part of it is where.
fn photo(wide: u32, high: u32, seed: u32) -> Vec<u8> {
    let color = |at: u32, side: u32| (at * 255 / side) as u8;
    let photo = RgbImage::from_fn(wide, high, |x, y| {
        let dots = (x * 7919 + y * 104_729 + seed * 31) % 23;
        Rgb([color(x, wide), color(y, high), (seed * 40 + dots) as u8])
    });
    let mut file = Cursor::new(Vec::new());
    photo.write_to(&mut file, ImageFormat::Jpeg).unwrap();
    file.into_inner()
}

/// The same photo with the note that a viewer has to turn it to the right.
fn turned(photo: &[u8]) -> Vec<u8> {
    // One entry in the first list: the orientation 6.
    let list = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    let length = (2 + 6 + list.len() as u16).to_be_bytes();
    let note = [b"\xff\xe1", &length[..], b"Exif\0\0", list].concat();
    [&photo[..2], &note, &photo[2..]].concat()
}

/// The invented talk with more shapes on one slide, and a photo for them.
fn talk(slide: &str, shapes: &str) -> Parts {
    let mut parts = office::pptx().parts;
    let shapes = format!("{shapes}</p:spTree>");
    change(&mut parts, slide, "</p:spTree>", &shapes);
    let link = [slide, "rId9", "image", "image/jpeg"];
    let photo = photo(400, 300, 1);
    // As high as wide, so that its size does not show whether somebody turned it.
    let turned = turned(&self::photo(300, 300, 2));
    add(&mut parts, OWN_PHOTO, photo, link);
    let link = [slide, "rId8", "image", "image/jpeg"];
    add(&mut parts, "ppt/media/turned.jpg", turned, link);
    parts
}

/// Everything here is known to look the same without a picture of it.
fn plain_shapes() -> String {
    let border = line(3.0, "203060", "");
    let glass =
        "<a:solidFill><a:srgbClr val=\"FF0000\"><a:alpha val=\"50000\"/></a:srgbClr></a:solidFill>";
    let none = "<a:ln><a:noFill/></a:ln>";
    let words = [
        run("u=\"sng\"", "", "Lineword "),
        run("strike=\"sngStrike\"", "", "Strikeword "),
        run("b=\"1\" i=\"1\"", "", "Boldword "),
        run("baseline=\"30000\"", "", "Raisedword "),
        run("u=\"wavy\"", "", "Waveword "),
        run(
            "",
            &(line(0.5, "00A000", "") + &fill("FFFF00")),
            "Edgeword ",
        ),
        run(
            "",
            "<a:highlight><a:srgbClr val=\"FFFF00\"/></a:highlight>",
            "Markword",
        ),
    ];
    let group = format!(
        "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"40\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr><a:xfrm rot=\"600000\"><a:off x=\"6350000\" y=\"2540000\"/>\
         <a:ext cx=\"2540000\" cy=\"1270000\"/><a:chOff x=\"0\" y=\"0\"/>\
         <a:chExt cx=\"1270000\" cy=\"1270000\"/></a:xfrm></p:grpSpPr>{}{}</p:grpSp>",
        shape(
            41,
            [10, 10, 40, 60],
            "",
            &format!("roundRect|{}{border}", fill("C0E0C0")),
            ""
        ),
        shape(
            42,
            [55, 10, 40, 60],
            "",
            &format!("ellipse|{}", fill("E0C0E0")),
            &run("", "", "Group")
        ),
    );
    [
        shape(
            10,
            [20, 230, 120, 50],
            "",
            &format!("rect|{}{border}", fill("D0E0FF")),
            &run("", "", "Boxedword"),
        ),
        shape(
            11,
            [100, 210, 90, 60],
            "",
            &format!("ellipse|{glass}{none}"),
            "",
        ),
        shape(
            12,
            [210, 220, 70, 60],
            "rot=\"1200000\"",
            &format!("triangle|{}{border}", fill("FFD070")),
            "",
        ),
        shape(
            13,
            [300, 220, 60, 60],
            "",
            &format!("donut|{}{none}", fill("40A080")),
            "",
        ),
        shape(
            14,
            [380, 220, 50, 60],
            "",
            &format!("can|{}{}", fill("8080C0"), line(1.0, "000000", "")),
            "",
        ),
        shape(
            15,
            [440, 300, 60, 0],
            "",
            &format!("line|{}", line(5.0, "A02020", "")),
            "",
        ),
        shape(
            16,
            [20, 290, 480, 30],
            "",
            "rect|<a:noFill/>",
            &words.concat(),
        ),
        shape(
            17,
            [510, 40, 40, 130],
            "vert=\"1\"",
            "rect|<a:noFill/>",
            &run("", "", "Sideword"),
        )
        .replace(" vert=\"1\"", "")
        .replace("<a:bodyPr/>", "<a:bodyPr vert=\"vert270\"/>"),
        shape(
            18,
            [560, 40, 150, 60],
            "",
            "rect|<a:noFill/>",
            &run("", glass, "Paleword").replace("sz=\"1400\"", "sz=\"2800\""),
        ),
        picture(20, [20, 330, 80, 60], "", "", &border),
        picture(
            21,
            [120, 330, 60, 60],
            "",
            "<a:srcRect l=\"40000\" t=\"10000\" r=\"20000\"/>",
            "",
        ),
        picture(
            22,
            [210, 330, 80, 50],
            "rot=\"1500000\" flipH=\"1\"",
            "",
            "",
        ),
        group,
    ]
    .concat()
}

/// DeckCraft draws at least one part of each of these.
fn other_shapes(point: &str) -> String {
    let shadow = "<a:effectLst><a:outerShdw blurRad=\"60000\" dist=\"80000\" dir=\"2700000\">\
                  <a:srgbClr val=\"000000\"><a:alpha val=\"60000\"/></a:srgbClr></a:outerShdw></a:effectLst>";
    let gradient = "<a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FFFFFF\"/></a:gs>\
                    <a:gs pos=\"100000\"><a:srgbClr val=\"2050A0\"/></a:gs></a:gsLst>\
                    <a:lin ang=\"5400000\"/></a:gradFill>";
    let arrow = line(2.0, "303030", "<a:tailEnd type=\"triangle\"/>");
    let dashes = line(2.0, "803030", "<a:prstDash val=\"dash\"/>");
    let bubble = format!("wedgeRectCallout|{}{shadow}", fill("FFF0B0"));
    [
        picture(16, [390, 300, 80, 60], "", "", shadow).replace("prst=\"rect\"", "prst=\"roundRect\""),
        shape(10, [560, 60, 130, 60], "", &format!("rect|{gradient}"), &run("", "", "Deepword")),
        shape(11, [570, 80, 120, 50], "", &format!("ellipse|{}", fill("40C0A0")), &run("", "", "Frontword")),
        shape(12, [560, 170, 90, 40], "", &bubble, &run("", "", "Saidword"))
            .replace("<a:avLst/>", &format!("<a:avLst><a:gd name=\"adj1\" fmla=\"val {point}\"/><a:gd name=\"adj2\" fmla=\"val 180000\"/></a:avLst>")),
        shape(13, [560, 340, 120, 0], "", &format!("line|{arrow}"), ""),
        shape(14, [560, 360, 120, 20], "", &format!("rect|<a:noFill/>{dashes}"), ""),
        picture(15, [480, 300, 60, 80], "", "", "").replace("rId9", "rId8"),
    ]
    .concat()
}

/// A slide with all these shapes and photos, for the test that breaks files.
pub fn full_talk() -> Parts {
    let shapes = [plain_shapes(), other_shapes("-150000")].concat();
    talk(SECOND, &shapes)
}

/// A page in the size of 100 points for an inch, drawn three times as large.
struct Page {
    wide: usize,
    high: usize,
    points: Vec<[f32; 3]>,
}

impl Page {
    fn new(wide: usize, high: usize, pixels: &[u8], bytes: usize) -> Self {
        let (small_wide, small_high) = (wide / 3, high / 3);
        let mean = |x: usize, y: usize, color: usize| {
            let inside = (0..9).map(|it| (3 * y + it / 3) * wide + 3 * x + it % 3);
            inside
                .map(|at| f32::from(pixels[at * bytes + color]))
                .sum::<f32>()
                / 9.0
        };
        let places = (0..small_high).flat_map(|y| (0..small_wide).map(move |x| (x, y)));
        let page = Self {
            wide: small_wide,
            high: small_high,
            points: places
                .map(|(x, y)| [0, 1, 2].map(|color| mean(x, y, color)))
                .collect(),
        };
        page.soft()
    }

    fn near(&self, x: usize, y: usize) -> impl Iterator<Item = (usize, [f32; 3])> {
        (0..9).map(move |number| {
            let x = (x + number % 3).saturating_sub(1).min(self.wide - 1);
            let y = (y + number / 3).saturating_sub(1).min(self.high - 1);
            (number, self.points[y * self.wide + x])
        })
    }

    /// Two programs draw the edge of a letter in different ways.
    fn soft(self) -> Self {
        const WEIGHTS: [f32; 9] = [1.0, 2.0, 1.0, 2.0, 4.0, 2.0, 1.0, 2.0, 1.0];
        let places = (0..self.high).flat_map(|y| (0..self.wide).map(move |x| (x, y)));
        let points = places.map(|(x, y)| {
            self.near(x, y).fold([0.0; 3], |sum, (number, point)| {
                [0, 1, 2].map(|color| sum[color] + point[color] * WEIGHTS[number] / 16.0)
            })
        });
        Self {
            points: points.collect(),
            ..self
        }
    }

    /// How far the most similar point of the other page beside this place is.
    fn distance(&self, other: &Self, x: usize, y: usize) -> f32 {
        let own = self.points[y * self.wide + x];
        let far = |(_, point): (usize, [f32; 3])| {
            let far = [0, 1, 2].map(|color| (own[color] - point[color]).abs());
            far.into_iter().fold(0.0, f32::max)
        };
        other.near(x, y).map(far).fold(f32::MAX, f32::min)
    }

    /// The number of points in the largest group that is different: beside each other
    /// with a strong difference, or an area with a weak one. The mean of a page would
    /// hide a small part that is missing.
    fn largest_difference(&self, other: &Self) -> usize {
        const STRONG: f32 = 55.0;
        const WEAK: f32 = 12.0;
        const SIDE: usize = 7;
        assert_eq!((self.wide, self.high), (other.wide, other.high));
        let places = (0..self.high).flat_map(|y| (0..self.wide).map(move |x| (x, y)));
        let far = places.map(|(x, y)| self.distance(other, x, y).max(other.distance(self, x, y)));
        let far: Vec<f32> = far.collect();
        let mut wrong: Vec<bool> = far.iter().map(|far| *far > STRONG).collect();
        for top in 0..self.high.saturating_sub(SIDE) {
            for left in 0..self.wide.saturating_sub(SIDE) {
                let rows = (top..top + SIDE).map(|y| y * self.wide + left);
                let rows = rows.map(|start| start..start + SIDE);
                if rows
                    .clone()
                    .all(|row| far[row].iter().all(|far| *far > WEAK))
                {
                    rows.for_each(|row| wrong[row].fill(true));
                }
            }
        }
        let mut largest = 0;
        for start in 0..wrong.len() {
            let mut open = vec![start];
            let mut size = 0;
            while let Some(at) = open.pop() {
                if !std::mem::take(&mut wrong[at]) {
                    continue;
                }
                size += 1;
                let (x, y) = (at % self.wide, at / self.wide);
                let near = (0..9).map(|number| (x + number % 3, y + number / 3));
                let inside =
                    near.filter(|(x, y)| *x > 0 && *y > 0 && *x <= self.wide && *y <= self.high);
                open.extend(inside.map(|(x, y)| (y - 1) * self.wide + x - 1));
            }
            largest = largest.max(size);
        }
        largest
    }
}

/// The pages of the PDF, as poppler draws them.
fn pages(pdf: &Path) -> Vec<Page> {
    let pages = draw(pdf, 300, false).into_iter();
    pages
        .map(|page| Page::new(page.width, page.height, &page.pixels, 3))
        .collect()
}

/// The slides that are not hidden, as DeckCraft draws them.
fn slides(file: &[u8]) -> Vec<Page> {
    let (presentation, ..) = deckcraft_pptx::import_report(file).unwrap();
    let options = deckcraft_render::RenderOpts {
        scale: 300.0 / 72.0,
        ..Default::default()
    };
    let shown = presentation
        .slides
        .iter()
        .enumerate()
        .filter(|(_, slide)| !slide.hidden);
    let drawn =
        shown.map(|(number, _)| deckcraft_render::render_slide(&presentation, number, &options));
    drawn
        .map(|it| Page::new(it.width as usize, it.height as usize, &it.pixels, 4))
        .collect()
}

fn largest_differences(pdf: &Path, file: &[u8]) -> Vec<usize> {
    let (pages, slides) = (pages(pdf), slides(file));
    assert_eq!(pages.len(), slides.len());
    let pairs = pages.iter().zip(&slides);
    pairs
        .map(|(page, slide)| page.largest_difference(slide))
        .collect()
}

fn office(test: &str, parts: &Parts) -> (OfficeFile, Vec<u8>) {
    let content = pack(parts);
    let office = convert_file(&folder(test), "talk.pptx", PPTX, &content);
    (office, content)
}

/// How often each word is on the pages.
fn assert_once(pdf: &Path, words: &[&str]) {
    let seen = see(pdf);
    let all: Vec<_> = seen
        .pages
        .iter()
        .flat_map(|page| texts(&page.words))
        .collect();
    for word in words {
        let count = all.iter().filter(|it| it.contains(word)).count();
        assert_eq!(count, 1, "{word}: {all:?}");
    }
}

#[test]
fn plain_shapes_are_no_pictures_and_look_the_same() {
    let (office, content) = office("slides-plain", &talk(SECOND, &plain_shapes()));
    let differences = largest_differences(&office.pdf, &content);
    assert!(
        differences.iter().all(|it| *it <= MOST_WRONG),
        "{differences:?}"
    );
    let words = [
        "Lineword",
        "Strikeword",
        "Boldword",
        "Raisedword",
        "Waveword",
        "Edgeword",
        "Markword",
        "Boxedword",
        "Group",
        "Sideword",
        "Paleword",
    ];
    assert_once(&office.pdf, &words);
    assert_eq!(missing_fonts(&office.pdf), [""; 0]);
    // On the first slide the table and the photo. On the second one the photo, and
    // the part of it that is left.
    assert_eq!(pictures(&office.pdf), 2 + 3);
    // Small letters of a table need more points.
    assert_eq!(embedded(&office.pdf, "1")[0].points, "300");
    assert_archive_has(&office, &words, 2);
}

#[test]
fn other_shapes_are_pictures_at_the_right_place_of_the_order() {
    let (office, content) = office("slides-other", &talk(FIRST, &other_shapes("-150000")));
    let differences = largest_differences(&office.pdf, &content);
    assert!(
        differences.iter().all(|it| *it <= MOST_WRONG),
        "{differences:?}"
    );
    let words = ["Deepword", "Frontword", "Saidword"];
    assert_once(&office.pdf, &words);
    assert_archive_has(&office, &words, 2);
}

/// DeckCraft draws the whole slide for each of them, so a slide with hundreds would
/// need minutes.
#[test]
fn many_pictures_of_a_slide_are_one() {
    let dashes = line(2.0, "803030", "<a:prstDash val=\"dash\"/>");
    let shapes = (0..24).map(|number| {
        let place = [20 + number * 25, 230 + number * 2, 60, 60];
        let form = if number % 2 == 0 {
            format!("rect|{dashes}")
        } else {
            format!("ellipse|{}", fill("40C0A0"))
        };
        shape(100 + number, place, "", &form, "")
    });
    let parts = talk(SECOND, &shapes.collect::<String>());
    let (office, content) = office("slides-many", &parts);
    assert!(embedded(&office.pdf, "2").len() <= 4);
    let differences = largest_differences(&office.pdf, &content);
    assert!(differences[1] <= MOST_WRONG, "{differences:?}");
}

/// A picture of the shape alone would have other colors.
#[test]
fn colors_mix_with_those_behind_them() {
    let half = "<a:solidFill><a:srgbClr val=\"FFE000\"><a:alpha val=\"50000\"/></a:srgbClr>\
                </a:solidFill><a:effectLst><a:fillOverlay blend=\"mult\"><a:solidFill>\
                <a:srgbClr val=\"60C0C0\"/></a:solidFill></a:fillOverlay></a:effectLst>";
    let shapes = [
        shape(
            10,
            [100, 60, 200, 150],
            "",
            &format!("rect|{}", fill("3060C0")),
            "",
        ),
        shape(11, [200, 100, 200, 150], "", &format!("ellipse|{half}"), ""),
    ];
    let (office, content) = office("slides-mixed", &talk(SECOND, &shapes.concat()));
    let differences = largest_differences(&office.pdf, &content);
    assert!(differences[1] <= MOST_WRONG, "{differences:?}");
}

/// A link that opens a file or starts a program is only its words.
#[test]
fn links_lead_to_the_web_and_to_other_slides() {
    let targets = [
        (
            "rId20",
            "hyperlink\" TargetMode=\"External",
            "https://example.org/a",
            "",
        ),
        (
            "rId21",
            "slide",
            "slide2.xml",
            "action=\"ppaction://hlinksldjump\"",
        ),
        (
            "rId22",
            "hyperlink\" TargetMode=\"External",
            "file:///etc/passwd",
            "",
        ),
        (
            "rId23",
            "hyperlink\" TargetMode=\"External",
            "run.exe",
            "action=\"ppaction://program\"",
        ),
    ];
    let mut shapes = String::new();
    let mut links = String::new();
    for (number, (id, kind, target, action)) in targets.into_iter().enumerate() {
        let link = format!("<a:hlinkClick r:id=\"{id}\" {action}/>");
        let place = [560, 60 + 60 * number as u32, 120, 40];
        let words = run("", &link, &format!("Linkword{number}"));
        shapes += &shape(10 + number as u32, place, "", "rect|<a:noFill/>", &words);
        links += &format!(
            "<Relationship Id=\"{id}\" Target=\"{target}\" Type=\"http://schemas.openxmlformats.org/\
             officeDocument/2006/relationships/{kind}\"/>"
        );
    }
    let mut parts = talk(FIRST, &shapes);
    let end = "</Relationships>";
    let links = format!("{links}{end}");
    change(&mut parts, "ppt/slides/_rels/slide1.xml.rels", end, &links);
    let (office, _) = office("slides-links", &parts);
    let pdf = office.pdf.to_str().unwrap();
    let plain = [pdf, "--qdf", "--object-streams=disable", "-"];
    let content = String::from_utf8_lossy(&crate::common::run("qpdf", &plain)).into_owned();
    assert_eq!(content.matches("/Subtype /Link").count(), 2);
    assert_eq!(content.matches("/URI (https://example.org/a)").count(), 1);
    assert!(!content.contains("passwd") && !content.contains("run.exe"));
    // The bookmarks have the titles of the slides.
    assert!(content.contains("/Title (1. Headingword)"));
    assert!(content.contains("/Title (2. Secondslide)"));
}

/// A person can cut a photo because nobody shall see the rest.
#[test]
fn what_is_cut_away_from_a_photo_is_not_in_the_file() {
    let crop = "<a:srcRect l=\"40000\" t=\"10000\" r=\"20000\"/>";
    let cut = picture(21, [120, 330, 60, 60], "", crop, "");
    // Half of this one is beside the page.
    let beside = picture(22, [640, 300, 160, 60], "", "", "");
    for (name, shape, size) in [
        ("cut", cut, ["160", "270"]),
        ("beside", beside, ["200", "300"]),
    ] {
        let (office, _) = office(&format!("slides-{name}"), &talk(SECOND, &shape));
        let sizes: Vec<_> = embedded(&office.pdf, "2")
            .into_iter()
            .map(|it| it.size)
            .collect();
        assert_eq!(sizes, [size], "{name}");
    }
}

/// A gray photo with a red number at 200 to 300 x 150 to 200 points of its place.
fn photo_with_a_number() -> RgbImage {
    RgbImage::from_fn(800, 600, |x, y| {
        let gray = 90 + ((x / 40 + y / 40) % 2) as u8 * 60;
        let is_number = (200..400).contains(&x) && (200..300).contains(&y) && x / 8 % 2 == 0;
        Rgb(if is_number { [230, 0, 0] } else { [gray; 3] })
    })
}

fn jpeg_with_a_number() -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    let photo = photo_with_a_number();
    photo.write_to(&mut file, ImageFormat::Jpeg).unwrap();
    file.into_inner()
}

/// How many red points the pictures of the second page have. Nobody sees some of them.
fn red_points(folder: &Path, pdf: &Path) -> usize {
    let start = folder.join("picture");
    let names = [pdf.to_str().unwrap(), start.to_str().unwrap()];
    crate::common::run(
        "pdfimages",
        &["-png", "-f", "2", "-l", "2", names[0], names[1]],
    );
    let files = std::fs::read_dir(folder)
        .unwrap()
        .map(|file| file.unwrap().path());
    let pictures = files.filter(|file| file.extension().is_some_and(|it| it == "png"));
    let red = pictures.map(|file| {
        let picture = image::open(file).unwrap().to_rgb8();
        let is_red = |it: &&Rgb<u8>| it.0[0] > 150 && it.0[1] < 70 && it.0[2] < 70;
        picture.pixels().filter(is_red).count()
    });
    red.sum()
}

/// The second slide with a photo at 100 x 50 points and something in front of it.
fn covered(photo: &[u8], cover: &str) -> Parts {
    let own = picture(21, [100, 50, 400, 300], "", "", "");
    let mut parts = talk(SECOND, &format!("{own}{cover}"));
    let medium = parts
        .iter_mut()
        .find(|(name, _)| name == OWN_PHOTO)
        .unwrap();
    medium.1 = photo.to_vec();
    parts
}

/// Every program can take the pictures out of a PDF file.
#[test]
fn what_is_covered_of_a_photo_is_not_in_the_file() {
    let photo = jpeg_with_a_number();
    let black = fill("000000");
    let number = [195, 145, 110, 60];
    let shadow = "<a:effectLst><a:outerShdw blurRad=\"50800\" dist=\"38100\">\
                  <a:srgbClr val=\"404040\"/></a:outerShdw></a:effectLst>";
    let half = "<a:solidFill><a:srgbClr val=\"000000\"><a:alpha val=\"50000\"/></a:srgbClr>\
                </a:solidFill>";
    let box_of = |rest: &str| shape(22, number, "", &format!("rect|{rest}"), "");
    let blip = "<a:blip r:embed=\"rId9\"/>";
    let blip_with = |change: &str| format!("<a:blip r:embed=\"rId9\">{change}</a:blip>");
    let two = |id, x| shape(id, [x, 145, 60, 60], "", &format!("rect|{black}"), "");
    let group = format!(
        "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"40\" name=\"Group\"/><p:cNvGrpSpPr/><p:nvPr/>\
         </p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"2476500\" y=\"1841500\"/>\
         <a:ext cx=\"1397000\" cy=\"762000\"/><a:chOff x=\"0\" y=\"0\"/>\
         <a:chExt cx=\"254000\" cy=\"254000\"/></a:xfrm></p:grpSpPr>{}</p:grpSp>",
        shape(41, [0, 0, 20, 20], "", &format!("rect|{black}"), "")
    );
    let thick = |place, form: &str, points, end: &str, corner: &str| {
        let line = line(points, "000000", corner).replace("<a:ln ", &format!("<a:ln {end} "));
        shape(22, place, "", &format!("{form}|<a:noFill/>{line}"), "")
    };
    // Up and down over the number, as somebody does it with a pen.
    let pen = |strokes: u32| {
        let points = (0..=strokes * 3).map(|at| {
            let (stroke, step) = (at / 3, at % 3);
            let y = if stroke.is_multiple_of(2) {
                step
            } else {
                3 - step
            } * 330;
            let (x, y) = (at * 10_000 / (strokes * 3), y + at * 7 % 23);
            format!("<a:lnTo><a:pt x=\"{x}\" y=\"{y}\"/></a:lnTo>")
        });
        let way = points.collect::<String>().replacen("lnTo", "moveTo", 2);
        let own = shape(
            22,
            [190, 145, 120, 60],
            "",
            &format!("rect|<a:noFill/>{}", line(12.0, "000000", "<a:round/>")),
            "",
        );
        own.replace("<a:ln ", "<a:ln cap=\"rnd\" ").replace(
            "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>",
            &format!("<a:custGeom><a:avLst/><a:pathLst><a:path w=\"10000\" h=\"1000\" fill=\"none\">{way}</a:path></a:pathLst></a:custGeom>"),
        )
    };
    let covers = [
        ("pen", pen(20), 0),
        ("much-pen", pen(400), 0),
        // The strokes of one line do not make each other darker. The line is wider than
        // its parts are long, so the PDF has its outline.
        (
            "pale-pen",
            pen(100).replace("w=\"152400\"", "w=\"304800\"").replace(
                "<a:srgbClr val=\"000000\"/>",
                "<a:srgbClr val=\"000000\"><a:alpha val=\"40000\"/></a:srgbClr>",
            ),
            1_000,
        ),
        // A line without length.
        (
            "dot",
            thick([250, 175, 0, 0], "line", 140.0, "cap=\"rnd\"", ""),
            0,
        ),
        ("box", box_of(&black), 0),
        ("two", two(22, 195) + &two(23, 245), 0),
        ("group", group, 0),
        (
            "round",
            shape(
                22,
                [150, 100, 200, 150],
                "",
                &format!("ellipse|{black}"),
                "",
            ),
            0,
        ),
        (
            "turned",
            shape(
                22,
                [170, 95, 160, 160],
                "rot=\"2700000\"",
                &format!("rect|{black}"),
                "",
            ),
            0,
        ),
        ("shadow", box_of(&format!("{black}{shadow}")), 0),
        (
            "line",
            shape(
                22,
                [190, 175, 120, 0],
                "",
                &format!("line|{}", line(64.0, "000000", "")),
                "",
            ),
            0,
        ),
        (
            "round end",
            thick([230, 175, 40, 0], "line", 140.0, "cap=\"rnd\"", ""),
            0,
        ),
        (
            "square end",
            thick([245, 175, 10, 0], "line", 120.0, "cap=\"sq\"", ""),
            0,
        ),
        (
            "corner",
            thick(
                [230, 180, 200, 150],
                "rect",
                70.0,
                "",
                "<a:miter lim=\"800000\"/>",
            ),
            0,
        ),
        // It is around the photo.
        (
            "border",
            picture(
                22,
                [200, 205, 100, 60],
                "",
                "<a:srcRect l=\"60000\" t=\"60000\"/>",
                &line(64.0, "000000", ""),
            ),
            0,
        ),
        (
            "photo",
            picture(22, number, "", "<a:srcRect l=\"60000\" t=\"60000\"/>", ""),
            0,
        ),
        // Somebody sees the number.
        (
            "soft",
            box_of(&format!(
                "{black}<a:effectLst><a:softEdge rad=\"508000\"/></a:effectLst>"
            )),
            100,
        ),
        ("nearly", box_of(&half.replace("50000", "90000")), 1_000),
        ("half", box_of(half), 1_000),
        (
            "glass",
            picture(22, number, "", "<a:srcRect l=\"60000\" t=\"60000\"/>", "")
                .replace(blip, &blip_with("<a:alphaModFix amt=\"50000\"/>")),
            1_000,
        ),
        (
            "beside",
            shape(22, [320, 145, 110, 60], "", &format!("rect|{black}"), ""),
            1_000,
        ),
    ];
    for (name, cover, least) in covers {
        let folder = folder(&format!("slides-covered-{name}"));
        let (office, content) = office(&format!("slides-cover-{name}"), &covered(&photo, &cover));
        let red = red_points(&folder, &office.pdf);
        assert!(
            red >= least && (least > 0 || red == 0),
            "{name}: {red} red points"
        );
        let differences = largest_differences(&office.pdf, &content);
        assert!(differences[1] <= MOST_WRONG, "{name}: {differences:?}");
        let sizes = embedded(&office.pdf, "2");
        assert!(sizes.iter().any(|it| it.size == ["800", "600"]), "{name}");
    }
}

/// Nobody draws that by hand, but the import must end, and say what it did not do.
#[test]
fn a_form_that_is_too_wild_gets_a_line_in_the_report() {
    let way = |at: u32| {
        let (x, y) = (
            at * 7919 % 10_007,
            if at.is_multiple_of(2) { 0 } else { 10_007 },
        );
        format!("<a:lnTo><a:pt x=\"{x}\" y=\"{y}\"/></a:lnTo>")
    };
    let way = (0..6_000).map(way).collect::<String>();
    let way = way.replacen("lnTo", "moveTo", 2);
    let wild = |shape: String| {
        shape.replace(
            "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>",
            &format!("<a:custGeom><a:avLst/><a:pathLst><a:path w=\"10007\" h=\"10007\">{way}<a:close/></a:path></a:pathLst></a:custGeom>"),
        )
    };
    // A photo in such a form can still have what is outside of it.
    let mut parts = talk(SECOND, &wild(picture(21, [100, 50, 400, 300], "", "", "")));
    let medium = parts.iter_mut().find(|(name, _)| name == OWN_PHOTO);
    medium.unwrap().1 = jpeg_with_a_number();
    let missing = office("slides-wild-photo", &parts).0.missing;
    assert!(missing.contains(&Missing::CoveredParts), "{missing:?}");
    let black = format!("rect|{}", fill("000000"));
    let wild = wild(shape(22, [100, 50, 400, 300], "", &black, ""));
    let photo = jpeg_with_a_number();
    let (office, _) = office("slides-wild", &covered(&photo, &wild));
    assert!(
        office.missing.contains(&Missing::CoveredParts),
        "{:?}",
        office.missing
    );
    let number = shape(23, [195, 145, 110, 60], "", &black, "");
    // A box is still a cover, although the wild form in front of it needed too much.
    let folder = folder("slides-wild-pictures");
    let (office, _) = self::office("slides-wild-box", &covered(&photo, &(number + &wild)));
    assert_eq!(red_points(&folder, &office.pdf), 0);
}

/// A photo with a soft edge is a picture that DeckCraft draws.
#[test]
fn what_is_covered_of_a_drawn_photo_is_not_in_the_file() {
    let photo = jpeg_with_a_number();
    let soft = "<a:effectLst><a:softEdge rad=\"25400\"/></a:effectLst>";
    let box_at = |x| {
        shape(
            22,
            [x, 145, 110, 60],
            "",
            &format!("rect|{}", fill("000000")),
            "",
        )
    };
    for (name, x, is_covered) in [("over", 195, true), ("beside", 320, false)] {
        let mut parts = covered(&photo, &box_at(x));
        let end = "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>";
        let new = end.replace("</p:spPr>", &format!("{soft}</p:spPr>"));
        change(&mut parts, SECOND, end, &new);
        let folder = folder(&format!("slides-drawn-pictures-{name}"));
        let (office, _) = office(&format!("slides-drawn-{name}"), &parts);
        assert_eq!(embedded(&office.pdf, "2")[0].kind, "image", "{name}");
        let red = red_points(&folder, &office.pdf);
        assert!(
            if is_covered { red == 0 } else { red > 1_000 },
            "{name}: {red}"
        );
    }
}

#[test]
fn a_photo_that_nobody_sees_is_not_in_the_file() {
    let photo = jpeg_with_a_number();
    let same = [100, 50, 400, 300];
    let behind = shape(22, same, "", &format!("rect|{}", fill("336699")), "");
    let mut invisible = covered(&photo, "");
    let blip = "<a:blip r:embed=\"rId9\"/>";
    let none = "<a:blip r:embed=\"rId9\"><a:alphaModFix amt=\"0\"/></a:blip>";
    change(&mut invisible, SECOND, blip, none);
    let talks = [
        ("behind", covered(&photo, &behind)),
        ("invisible", invisible),
    ];
    for (name, parts) in talks {
        let (office, content) = office(&format!("slides-{name}"), &parts);
        assert_eq!(embedded(&office.pdf, "2").len(), 0, "{name}");
        let differences = largest_differences(&office.pdf, &content);
        assert!(differences[1] <= MOST_WRONG, "{name}: {differences:?}");
    }
}

/// The same photo is on two slides, and somebody covers another part of it on each.
/// It has more points than a page needs, but it is compressed again only if a part of it
/// is covered.
#[test]
fn each_slide_has_its_own_cover() {
    let photo = photo_with_a_number();
    let photo = image::imageops::resize(&photo, 2400, 1800, FilterType::Nearest);
    let mut file = Cursor::new(Vec::new());
    photo.write_to(&mut file, ImageFormat::Jpeg).unwrap();
    let file = file.into_inner();
    let own = picture(21, [100, 50, 400, 300], "", "", "");
    let cover = |x| {
        let form = format!("rect|{}", fill("000000"));
        shape(22, [x, 145, 110, 60], "", &form, "")
    };
    for (name, first, sizes) in [
        ("whole", String::new(), ["2400", "1800"]),
        ("covered", cover(340), ["1666", "1250"]),
    ] {
        let mut parts = covered(&file, &cover(195));
        change(
            &mut parts,
            FIRST,
            "</p:spTree>",
            &format!("{own}{first}</p:spTree>"),
        );
        let link = "<Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/\
                    officeDocument/2006/relationships/image\" \
                    Target=\"/ppt/media/photo.jpg\"/></Relationships>";
        change(
            &mut parts,
            "ppt/slides/_rels/slide1.xml.rels",
            "</Relationships>",
            link,
        );
        let folder = folder(&format!("slides-pictures-{name}"));
        let (office, _) = office(&format!("slides-two-{name}"), &parts);
        assert_eq!(red_points(&folder, &office.pdf), 0, "{name}");
        let first = embedded(&office.pdf, "1");
        assert!(first.iter().any(|it| it.size == sizes), "{name}");
        let second = embedded(&office.pdf, "2");
        assert_eq!(second[0].size, ["1666", "1250"], "{name}");
    }
}

/// The template is no secret, and one photo of it is enough for all slides. The
/// background of a single slide is a part of the slide.
#[test]
fn a_photo_of_the_layout_stays_as_it_is() {
    const LAYOUT: &str = "ppt/slideLayouts/slideLayout1.xml";
    let cover = shape(
        22,
        [170, 125, 200, 90],
        "",
        &format!("rect|{}", fill("000000")),
        "",
    );
    let background = "<p:bg><p:bgPr><a:blipFill><a:blip r:embed=\"rId9\"/><a:stretch>\
                      <a:fillRect/></a:stretch></a:blipFill><a:effectLst/></p:bgPr></p:bg>\
                      <p:spTree>";
    for (name, owner, is_there) in [("layout", LAYOUT, true), ("slide", SECOND, false)] {
        let mut parts = office::pptx().parts;
        change(
            &mut parts,
            SECOND,
            "</p:spTree>",
            &format!("{cover}</p:spTree>"),
        );
        change(&mut parts, owner, "<p:spTree>", background);
        let link = [owner, "rId9", "image", "image/jpeg"];
        add(&mut parts, OWN_PHOTO, jpeg_with_a_number(), link);
        let folder = folder(&format!("slides-pictures-{name}"));
        let (office, content) = office(&format!("slides-background-{name}"), &parts);
        assert_eq!(red_points(&folder, &office.pdf) > 1_000, is_there, "{name}");
        let differences = largest_differences(&office.pdf, &content);
        assert!(differences[1] <= MOST_WRONG, "{name}: {differences:?}");
    }
}

/// A program that takes the background away often leaves its colors there.
#[test]
fn the_transparent_part_of_a_picture_has_no_colors() {
    let points = DynamicImage::ImageRgb8(photo_with_a_number()).to_rgba8();
    let picture = RgbaImage::from_fn(800, 600, |x, y| {
        let is_visible = !(180..420).contains(&x) || !(180..320).contains(&y);
        let [red, green, blue, _] = points.get_pixel(x, y).0;
        Rgba([red, green, blue, if is_visible { 255 } else { 0 }])
    });
    let mut file = Cursor::new(Vec::new());
    picture.write_to(&mut file, ImageFormat::Png).unwrap();
    let folder = folder("slides-transparent-pictures");
    let parts = covered(&file.into_inner(), "");
    let (office, content) = office("slides-transparent", &parts);
    assert_eq!(red_points(&folder, &office.pdf), 0);
    let differences = largest_differences(&office.pdf, &content);
    assert!(differences[1] <= MOST_WRONG, "{differences:?}");
}

const SHADOW: &str = "<a:outerShdw blurRad=\"60000\" dist=\"80000\" dir=\"2700000\">\
                      <a:srgbClr val=\"000000\"><a:alpha val=\"60000\"/></a:srgbClr></a:outerShdw>";

/// A photo in a shape.
const FILL: &str =
    "<a:blipFill><a:blip r:embed=\"rId9\"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>";

fn effects(inside: &str) -> String {
    format!("<a:effectLst>{inside}</a:effectLst>")
}

/// A gray photo of 800 x 600 points with a red part.
fn photo_with_red(is_red: impl Fn(u32, u32) -> bool) -> Vec<u8> {
    let photo = RgbImage::from_fn(800, 600, |x, y| {
        let gray = 90 + ((x / 40 + y / 40) % 2) as u8 * 60;
        Rgb(if is_red(x, y) { [230, 0, 0] } else { [gray; 3] })
    });
    let mut file = Cursor::new(Vec::new());
    photo.write_to(&mut file, ImageFormat::Jpeg).unwrap();
    file.into_inner()
}

/// The corner that the form cuts away must not be in the file, also not in the picture
/// of a reflection.
#[test]
fn a_photo_with_another_form_or_a_shadow_stays_a_photo() {
    // Yellow would be red where it is nearly transparent.
    let glow = "<a:glow rad=\"150000\"><a:srgbClr val=\"0040FF\"><a:alpha val=\"60000\"/>\
                </a:srgbClr></a:glow>";
    let reflection = "<a:reflection blurRad=\"12700\" stA=\"50000\" endPos=\"75000\" \
                      dist=\"60000\" dir=\"5400000\" sy=\"-100000\" algn=\"bl\"/>";
    let all = [glow, SHADOW, reflection].concat();
    let border = line(3.0, "FFFFFF", "");
    let framed = [border.clone(), effects(SHADOW)].concat();
    // It must not be there twice.
    let pale = line(12.0, "0000C0", "").replace(
        "/></a:solidFill>",
        "><a:alpha val=\"50000\"/></a:srgbClr></a:solidFill>",
    );
    let pale = [pale, effects(SHADOW)].concat();
    let free = "<a:custGeom><a:avLst/><a:pathLst><a:path w=\"100\" h=\"100\">\
                <a:moveTo><a:pt x=\"20\" y=\"0\"/></a:moveTo><a:lnTo><a:pt x=\"100\" y=\"30\"/></a:lnTo>\
                <a:lnTo><a:pt x=\"60\" y=\"100\"/></a:lnTo><a:lnTo><a:pt x=\"0\" y=\"40\"/></a:lnTo>\
                <a:close/></a:path></a:pathLst></a:custGeom>";
    let turned = "rot=\"900000\"";
    let form = ["jpeg"].as_slice();
    // The points and the transparent part of the picture behind the photo.
    let effect = ["image", "image", "jpeg"].as_slice();
    let drawn = ["image", "image"].as_slice();
    let photos = [
        ("round", "roundRect", "", "", form),
        ("ellipse", "ellipse", turned, &border, form),
        ("free", free, "", "", form),
        ("shadow", "roundRect", "", &effects(SHADOW), effect),
        ("framed", "roundRect", turned, &framed, effect),
        (
            "mirrored",
            "ellipse",
            "flipH=\"1\"",
            &effects(SHADOW),
            effect,
        ),
        ("glow", "ellipse", "", &effects(glow), effect),
        ("reflection", "roundRect", "", &effects(reflection), effect),
        ("all", "roundRect", turned, &effects(&all), effect),
        ("box", "rect", "", &effects(SHADOW), effect),
        ("pale-border", "roundRect", "", &pale, effect),
        ("shape-pale-border", "roundRect", "", &pale, drawn),
        // DeckCraft draws all of it, because its shadow would be visible in the hole.
        ("ring", "donut", "", &effects(SHADOW), drawn),
        // A shape that is filled with a photo, as in OpenDocument files.
        ("shape", "roundRect", "", &effects(SHADOW), effect),
        ("shape-all", "roundRect", turned, &effects(&all), effect),
        ("shape-ring", "donut", "", &effects(SHADOW), effect),
    ];
    for (name, form, turn, rest, kinds) in photos {
        let place = [200, 40, 300, 225];
        let own = if name.starts_with("shape") {
            shape(21, place, turn, &format!("rect|{FILL}{rest}"), "")
        } else {
            picture(21, place, turn, "", rest)
        };
        let usual = "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>";
        let own = if form.starts_with('<') {
            own.replace(usual, form)
        } else {
            own.replace(usual, &usual.replace("rect", form))
        };
        let folder = folder(&format!("slides-form-pictures-{name}"));
        let mut parts = talk(SECOND, &own);
        let medium = parts.iter_mut().find(|(part, _)| part == OWN_PHOTO);
        medium.unwrap().1 = photo_with_red(|x, y| x + y < 36);
        let (office, content) = office(&format!("slides-form-{name}"), &parts);
        let differences = largest_differences(&office.pdf, &content);
        assert!(differences[1] <= MOST_WRONG, "{name}: {differences:?}");
        let embedded = embedded(&office.pdf, "2");
        let seen: Vec<_> = embedded.iter().map(|it| it.kind.as_str()).collect();
        assert_eq!(seen, kinds, "{name}");
        let red = red_points(&folder, &office.pdf);
        assert_eq!(red > 0, name == "box", "{name}: {red}");
        if ["ellipse", "all", "shape-ring"].contains(&name) {
            assert_archive_has(&office, &["Secondslide"], 2);
        }
    }
}

#[test]
fn the_same_photo_can_have_two_forms() {
    let forms = [(21, 60, "roundRect"), (22, 380, "ellipse")];
    let photos = forms.map(|(id, left, form)| {
        let form = format!("prst=\"{form}\"");
        picture(id, [left, 60, 300, 225], "", "", "").replace("prst=\"rect\"", &form)
    });
    let (office, content) = office("slides-two-forms", &talk(SECOND, &photos.concat()));
    let differences = largest_differences(&office.pdf, &content);
    assert!(differences[1] <= MOST_WRONG, "{differences:?}");
    assert_eq!(embedded(&office.pdf, "2").len(), 2);
}

/// Somebody sees what is behind the hole of a ring. DeckCraft fills it for a photo, but
/// not for a shape with a photo in it, so only that one is compared.
#[test]
fn a_photo_in_the_form_of_a_ring_has_a_hole() {
    let place = [200, 40, 300, 225];
    let photo = picture(21, place, "", "", "").replace("prst=\"rect\"", "prst=\"donut\"");
    let shape = shape(21, place, "", &format!("donut|{FILL}"), "");
    let middle = |pdf: &Path| {
        let page = &pages(pdf)[1];
        // In the size of 100 points for an inch.
        page.points[152 * 100 / 72 * page.wide + 350 * 100 / 72]
    };
    let (plain, _) = office("slides-no-ring", &talk(SECOND, ""));
    let behind = middle(&plain.pdf);
    for (name, ring) in [("photo", photo), ("shape", shape)] {
        let mut parts = talk(SECOND, &ring);
        let medium = parts.iter_mut().find(|(part, _)| part == OWN_PHOTO);
        medium.unwrap().1 = photo_with_red(|x, y| x.abs_diff(400) + y.abs_diff(300) < 60);
        let folder = folder(&format!("slides-ring-pictures-{name}"));
        let (office, content) = office(&format!("slides-ring-{name}"), &parts);
        assert_eq!(embedded(&office.pdf, "2")[0].kind, "jpeg", "{name}");
        assert_eq!(red_points(&folder, &office.pdf), 0, "{name}");
        let seen = middle(&office.pdf);
        let is_same = seen.iter().zip(behind).all(|(a, b)| (a - b).abs() < 2.0);
        assert!(is_same, "{name}: {seen:?} and {behind:?}");
        if name == "shape" {
            let differences = largest_differences(&office.pdf, &content);
            assert!(differences[1] <= MOST_WRONG, "{differences:?}");
        }
    }
}

struct Embedded {
    /// The width and the height.
    size: [String; 2],
    kind: String,
    /// The points for an inch.
    points: String,
}

/// The pictures on this page.
fn embedded(pdf: &Path, page: &str) -> Vec<Embedded> {
    let pages = ["-list", "-f", page, "-l", page, pdf.to_str().unwrap()];
    let list = String::from_utf8(crate::common::run("pdfimages", &pages)).unwrap();
    let pictures = list.lines().skip(2).map(|line| {
        let columns: Vec<_> = line.split_whitespace().collect();
        Embedded {
            size: [columns[3], columns[4]].map(str::to_owned),
            kind: columns[8].to_owned(),
            points: columns[12].to_owned(),
        }
    });
    pictures.collect()
}

/// The point of the bubble is outside of the frame of the shape.
#[test]
fn the_comparison_sees_that_the_point_of_a_bubble_is_elsewhere() {
    let (office, _) = office("slides-point", &talk(FIRST, &other_shapes("-150000")));
    let other = pack(&talk(FIRST, &other_shapes("-120000")));
    let differences = largest_differences(&office.pdf, &other);
    assert!(differences[0] > MOST_WRONG, "{differences:?}");
    assert!(differences[1] <= MOST_WRONG, "{differences:?}");
}

/// The photo behind the text of each slide of a long talk.
fn behind(rest: &str) -> String {
    picture(30, [0, 0, 720, 405], "", "", rest)
}

/// A talk with so many slides, each with this picture of another photo.
fn long_talk(slides: u32, photos: &[Vec<u8>], picture: &str) -> Vec<u8> {
    let mut parts = talk(SECOND, "");
    let text = |name: &str| {
        let part = parts.iter().find(|(part, _)| part == name).unwrap();
        String::from_utf8(part.1.clone()).unwrap()
    };
    let slide = text(SECOND);
    let links = text("ppt/slides/_rels/slide2.xml.rels");
    let types = "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
    let slide = slide.replacen("<p:grpSpPr/>", &format!("<p:grpSpPr/>{picture}"), 1);
    for (number, photo) in photos.iter().enumerate() {
        parts.push((format!("ppt/media/large{number}.jpg"), photo.clone()));
    }
    let png = "<Default Extension=\"png\"";
    let jpg = format!("<Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>{png}");
    change(&mut parts, "[Content_Types].xml", png, &jpg);
    for number in 0..slides {
        let name = format!("ppt/slides/long{number}.xml");
        let id = format!("rId{}", 100 + number);
        let own = slide.replace("Secondslide", &format!("Longslide{number}"));
        let link = ["ppt/presentation.xml", &id, "slide", types];
        add(&mut parts, &name, own.into_bytes(), link);
        let entry = format!(
            "<p:sldId id=\"{}\" r:id=\"{id}\"/></p:sldIdLst>",
            1000 + number
        );
        change(&mut parts, "ppt/presentation.xml", "</p:sldIdLst>", &entry);
        let photo = format!("/ppt/media/large{}.jpg", number as usize % photos.len());
        let links = links.replace("/ppt/media/photo.jpg", &photo);
        parts.push((
            format!("ppt/slides/_rels/long{number}.xml.rels"),
            links.into_bytes(),
        ));
    }
    pack(&parts)
}

pub(super) fn photo_talk(pictures: &[Vec<u8>]) -> Vec<u8> {
    long_talk(pictures.len() as u32, pictures, &behind(""))
}

/// The same talk in the format OpenDocument.
fn long_open_talk(slides: u32, photo: Vec<u8>) -> Vec<u8> {
    let mut parts = open::odp().parts;
    let pages = (0..slides).map(|number| {
        format!(
            "<draw:page draw:name=\"Long {number}\" draw:style-name=\"shown\" \
             draw:master-page-name=\"Plain\"><draw:frame draw:style-name=\"box\" svg:x=\"0cm\" \
             svg:y=\"0cm\" svg:width=\"25.4cm\" svg:height=\"14.288cm\"><draw:image \
             xlink:href=\"Pictures/photo.jpg\"/></draw:frame><draw:frame draw:style-name=\"box\" \
             svg:x=\"2cm\" svg:y=\"2cm\" svg:width=\"15cm\" svg:height=\"2cm\"><draw:text-box>\
             <text:p>Longslide{number}</text:p></draw:text-box></draw:frame></draw:page>"
        )
    });
    let end = "</office:presentation>";
    let pages = pages.chain([end.to_owned()]).collect::<String>();
    change(&mut parts, "content.xml", end, &pages);
    parts.push(("Pictures/photo.jpg".into(), photo));
    pack(&parts)
}

#[test]
fn a_long_talk_has_its_photo_only_once() {
    let photo = photo(1920, 1080, 1);
    let content = long_talk(200, std::slice::from_ref(&photo), &behind(""));
    assert_long(
        &folder("slides-long"),
        ("talk.pptx", PPTX),
        &content,
        &photo,
    );
    let content = long_open_talk(200, photo.clone());
    assert_long(&folder("slides-open"), ("talk.odp", ODP), &content, &photo);
}

fn assert_long(folder: &Path, (name, media_type): (&str, &str), content: &[u8], photo: &[u8]) {
    let office = convert_file(folder, name, media_type, content);
    let seen = see(&office.pdf);
    assert_eq!(seen.pages.len(), 202);
    for number in [0, 99, 199] {
        assert!(seen.text.contains(&format!("Longslide{number}")));
    }
    let size = std::fs::metadata(&office.pdf).unwrap().len();
    let most = photo.len() as u64 + 1_000_000;
    assert!(size < most, "{size} and {most}");
}

#[test]
fn a_long_talk_with_other_photos_on_each_slide_is_imported() {
    let photos: Vec<_> = (0..60).map(|seed| photo(1920, 1080, seed)).collect();
    let content = long_talk(60, &photos, &behind(""));
    let office = convert_file(&folder("slides-photos"), "talk.pptx", PPTX, &content);
    assert_eq!(see(&office.pdf).pages.len(), 62);
    let size = std::fs::metadata(&office.pdf).unwrap().len();
    let all: usize = photos.iter().map(Vec::len).sum();
    assert!(size < all as u64 + 1_000_000, "{size} and {all}");
}

/// Photos with many details, because the converter keeps only 16 MB of those that
/// another slide could have too. The first 20 come back at the end.
#[test]
fn a_long_talk_of_photos_with_a_shadow_is_imported() {
    let photos = (0..40_u32).map(|seed| {
        let photo = RgbImage::from_fn(1920, 1080, |x, y| {
            let place = (y * 1920 + x + 1).wrapping_mul(2 * seed + 0x9e37_79b1);
            Rgb([80 + (place >> 25) as u8, (x / 8) as u8, (y / 5) as u8])
        });
        let mut file = Cursor::new(Vec::new());
        photo.write_to(&mut file, ImageFormat::Jpeg).unwrap();
        file.into_inner()
    });
    let photos: Vec<_> = photos.collect();
    let all: usize = photos.iter().map(Vec::len).sum();
    assert!(all > 32 << 20, "{all}");
    let picture = picture(30, [60, 40, 600, 320], "", "", &effects(SHADOW));
    let picture = picture.replace("prst=\"rect\"", "prst=\"roundRect\"");
    let file = folder("slides-shadows").join("talk.pptx");
    std::fs::write(&file, long_talk(60, &photos, &picture)).unwrap();
    let processing = processing(|_, limits| limits.memory = 500 << 20);
    let office = processing.office(&file, PPTX, &Stop::default()).unwrap();
    assert_eq!(see(&office.pdf).pages.len(), 62);
    let size = std::fs::metadata(&office.pdf).unwrap().len() as usize;
    assert!(size < all * 6 / 5, "{size} and {all}");
}

/// DeckCraft draws a photo without its colors. A picture without loss of each one
/// would need more memory and make a much larger file.
#[test]
fn a_long_talk_of_changed_photos_needs_little_memory() {
    let photos: Vec<_> = (0..20).map(|seed| photo(1920, 1080, seed)).collect();
    let file = folder("slides-pictures").join("talk.pptx");
    let blip = "<a:blip r:embed=\"rId9\"";
    let gray = format!("{blip}><a:grayscl/></a:blip>");
    let picture = behind("").replace(&format!("{blip}/>"), &gray);
    std::fs::write(&file, long_talk(20, &photos, &picture)).unwrap();
    let processing = processing(|_, limits| limits.memory = 300 << 20);
    let office = processing.office(&file, PPTX, &Stop::default()).unwrap();
    assert_eq!(see(&office.pdf).pages.len(), 22);
    for page in 3..=22 {
        assert_eq!(embedded(&office.pdf, &page.to_string())[0].kind, "jpeg");
    }
}

/// The maker of a font can forbid to put it into other files.
#[test]
fn a_font_that_must_not_be_in_a_file_is_drawn_as_forms() {
    let font = include_bytes!("../../../test-documents/fonts/LiberationSans-Regular.ttf");
    let wide = |text: &str| -> Vec<u8> { text.bytes().flat_map(|letter| [0, letter]).collect() };
    let mut font = font.to_vec();
    // The name in the PDF file is another one than the name for a person.
    let (old, new) = ("Liberation", "Restricted");
    for (old, new) in [(wide(old), wide(new)), (old.into(), new.into())] {
        for at in 0..font.len() - old.len() {
            if font[at..].starts_with(&old) {
                font[at..at + old.len()].copy_from_slice(&new);
            }
        }
    }
    // The list of tables has the place of each one after its name and its sum.
    let table = |name: &[u8], font: &[u8]| {
        let entry = font.windows(4).position(|it| it == name).unwrap();
        u32::from_be_bytes(font[entry + 8..entry + 12].try_into().unwrap()) as usize
    };
    let rights = table(b"OS/2", &font) + 8;
    font[rights..rights + 2].copy_from_slice(&2_u16.to_be_bytes());
    // All letters are wider than those of the other font.
    let points = table(b"head", &font) + 18;
    font[points..points + 2].copy_from_slice(&1400_u16.to_be_bytes());
    assert!(deckcraft_fonts::FontDb::global().add_font(font) > 0);

    let folder = folder("slides-font");
    let export = |name: &str, content: &[u8]| {
        let (presentation, ..) = deckcraft_pptx::import_report(content).unwrap();
        let exported = depaper_slide_pdf::export(&presentation).unwrap();
        let pdf = folder.join(name);
        std::fs::write(&pdf, exported.pdf).unwrap();
        pdf
    };
    let width = |pdf: &Path| {
        let words = see(pdf).pages.into_iter().flat_map(|page| page.words);
        let word = words
            .into_iter()
            .find(|word| word.text == "Boxword")
            .unwrap();
        word.right - word.left
    };
    let mut parts = office::pptx().parts;
    let usual = width(&export("usual.pdf", &pack(&parts)));
    let theme = "ppt/theme/theme1.xml";
    let minor = "<a:minorFont><a:latin typeface=\"Arial\"/>";
    change(
        &mut parts,
        theme,
        minor,
        &minor.replace("Arial", "Restricted Sans"),
    );
    let content = pack(&parts);
    let pdf = export("talk.pdf", &content);
    let fonts = fonts(&pdf);
    assert!(!fonts.contains("Restricted"), "{fonts}");
    assert_once(&pdf, &["Boxword", "Cellone"]);
    // Somebody who marks the hidden word marks the one that they see.
    let wider = width(&pdf) / usual;
    assert!((wider - 2048.0 / 1400.0).abs() < 0.05, "{wider}");
    let differences = largest_differences(&pdf, &content);
    assert!(
        differences.iter().all(|it| *it <= MOST_WRONG),
        "{differences:?}"
    );
}
