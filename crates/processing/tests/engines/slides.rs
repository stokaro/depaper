//! Presentations: the pages look as DeckCraft draws them, and a long file needs
//! little memory.

use std::io::Cursor;
use std::path::Path;

use depaper_processing::{OfficeFile, Stop};
use depaper_test_documents::office::{self, Parts, pack};
use depaper_test_documents::open;
use image::{ImageFormat, Rgb, RgbImage};

use crate::common::*;
use crate::office::{
    PPTX, add, assert_archive_has, change, convert_file, fonts, missing_fonts, pictures,
};
use crate::pages::ODP;

const FIRST: &str = "ppt/slides/slide1.xml";
const SECOND: &str = "ppt/slides/slide2.xml";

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
    let turned = turned(&photo);
    add(&mut parts, "ppt/media/photo.jpg", photo, link);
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

/// A talk with so many slides, each with a photo behind a text.
fn long_talk(slides: u32, photos: &[Vec<u8>], effect: &str) -> Vec<u8> {
    let mut parts = talk(SECOND, "");
    let text = |name: &str| {
        let part = parts.iter().find(|(part, _)| part == name).unwrap();
        String::from_utf8(part.1.clone()).unwrap()
    };
    let slide = text(SECOND);
    let links = text("ppt/slides/_rels/slide2.xml.rels");
    let types = "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
    let photo = picture(30, [0, 0, 720, 405], "", "", "");
    let blip = "<a:blip r:embed=\"rId9\"";
    let photo = photo.replace(&format!("{blip}/>"), &format!("{blip}>{effect}</a:blip>"));
    let slide = slide.replacen("<p:grpSpPr/>", &format!("<p:grpSpPr/>{photo}"), 1);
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
    let content = long_talk(200, std::slice::from_ref(&photo), "");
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
    let content = long_talk(60, &photos, "");
    let office = convert_file(&folder("slides-photos"), "talk.pptx", PPTX, &content);
    assert_eq!(see(&office.pdf).pages.len(), 62);
    let size = std::fs::metadata(&office.pdf).unwrap().len();
    let all: usize = photos.iter().map(Vec::len).sum();
    assert!(size < all as u64 + 1_000_000, "{size} and {all}");
}

/// DeckCraft draws a photo without its colors. A picture without loss of each one
/// would need more memory and make a much larger file.
#[test]
fn a_long_talk_of_changed_photos_needs_little_memory() {
    let photos: Vec<_> = (0..20).map(|seed| photo(1920, 1080, seed)).collect();
    let file = folder("slides-pictures").join("talk.pptx");
    std::fs::write(&file, long_talk(20, &photos, "<a:grayscl/>")).unwrap();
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
    let (old, new) = (wide("Liberation Sans"), wide("Restricted Sans"));
    for at in 0..font.len() - old.len() {
        if font[at..].starts_with(&old) {
            font[at..at + old.len()].copy_from_slice(&new);
        }
    }
    // The list of tables has the place of each one after its name and its sum.
    let entry = font.windows(4).position(|name| name == b"OS/2").unwrap();
    let place = u32::from_be_bytes(font[entry + 8..entry + 12].try_into().unwrap());
    let rights = place as usize + 8;
    font[rights..rights + 2].copy_from_slice(&2_u16.to_be_bytes());
    assert!(deckcraft_fonts::FontDb::global().add_font(font) > 0);

    let mut parts = office::pptx().parts;
    let theme = "ppt/theme/theme1.xml";
    let minor = "<a:minorFont><a:latin typeface=\"Arial\"/>";
    change(
        &mut parts,
        theme,
        minor,
        &minor.replace("Arial", "Restricted Sans"),
    );
    let content = pack(&parts);
    let (presentation, ..) = deckcraft_pptx::import_report(&content).unwrap();
    let pdf = folder("slides-font").join("talk.pdf");
    std::fs::write(&pdf, depaper_slide_pdf::export(&presentation).unwrap()).unwrap();
    let fonts = fonts(&pdf);
    assert!(!fonts.contains("Restricted"), "{fonts}");
    assert_once(&pdf, &["Boxword", "Cellone"]);
    let differences = largest_differences(&pdf, &content);
    assert!(
        differences.iter().all(|it| *it <= MOST_WRONG),
        "{differences:?}"
    );
}
