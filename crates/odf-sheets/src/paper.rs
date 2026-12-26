//! The paper, its margins, headers and footers, and the way of a sheet onto pages.

use craft_odf::style::Styles;
use craft_odf::units;
use craft_xml::El;
use gridcraft_core::RangeRef;
use gridcraft_engine::cmd::print::{
    MAX_PAGES, PrintOptions, SheetLayout, layout_sheet, print_range,
};
use gridcraft_model::{Orientation, PageOrder, PrintSettings, Visibility, Workbook};

use crate::empty;
use crate::values::{Fields, words};

/// Papers that GridCraft knows, the smallest one first.
const PAPERS: [(&str, f64, f64); 5] = [
    ("A4", 595.28, 841.89),
    ("A3", 841.89, 1190.55),
    ("A2", 1190.55, 1683.78),
    ("A1", 1683.78, 2383.94),
    ("A0", 2383.94, 3370.39),
];
const A4: (f64, f64) = (595.28, 841.89);
/// The usual margin of LibreOffice.
const USUAL_MARGIN: f64 = 56.69;
/// GridCraft leaves at least half of this.
const SMALLEST: f64 = 72.0;
/// The height of a line, for letters with a height of 1.
const LINE: f64 = 1.2;

/// How the pages of a sheet look.
#[derive(Clone, Debug, PartialEq)]
pub struct Print {
    /// The width and the height of the paper, in points.
    pub size: (f64, f64),
    /// Left, right, top, bottom, and the space above the header and below the footer.
    pub margins: [f64; 6],
    /// Without any, the page shows all cells that have something in them.
    pub ranges: Vec<RangeRef>,
    /// The sheet is on no page if another one is.
    pub is_left_out: bool,
    /// The cells become smaller until the sheet has no more pages than this.
    pub most_pages: Option<u16>,
}

impl Default for Print {
    fn default() -> Self {
        Self {
            size: A4,
            margins: [USUAL_MARGIN; 6],
            ranges: Vec::new(),
            is_left_out: false,
            most_pages: None,
        }
    }
}

/// The pages of all sheets.
pub struct Pages {
    pub layouts: Vec<SheetLayout>,
    /// The sheets have more of them.
    pub is_cut: bool,
}

/// Puts all sheets on pages. GridCraft knows only papers with a name, so it gets
/// a larger one with wide margins, and the real size goes into the result.
pub fn layouts(workbook: &mut Workbook, prints: &[Print]) -> Pages {
    let mut all: Vec<SheetLayout> = Vec::new();
    let mut is_cut = false;
    let mut pages = 0;
    let is_left_out = |print: &Print| print.is_left_out && print.ranges.is_empty();
    let mut sheets = workbook.sheets.iter().zip(prints);
    let has_others =
        sheets.any(|(sheet, print)| sheet.visibility == Visibility::Visible && !is_left_out(print));
    for (number, print) in prints.iter().enumerate() {
        let Some(sheet) = workbook.sheet(number) else {
            break;
        };
        if sheet.visibility != Visibility::Visible || has_others && is_left_out(print) {
            continue;
        }
        let mut ranges: Vec<_> = print.ranges.iter().copied().map(Some).collect();
        if ranges.is_empty() {
            if print_range(sheet).is_none() {
                continue;
            }
            ranges.push(None);
        }
        if let Some(most) = print.most_pages {
            shrink(workbook, number, &ranges, most.into());
        }
        let first = pages;
        for range in ranges {
            let mut next = Some(range);
            while let Some(range) = next.take() {
                let left = MAX_PAGES - pages;
                if left == 0 {
                    is_cut = true;
                    break;
                }
                let Some(sheet) = workbook.sheet(number) else {
                    break;
                };
                let Some(mut layout) = layout(workbook, number, print, range) else {
                    break;
                };
                is_cut |= empty::leave_out(sheet, &workbook.styles, &mut layout, left);
                next = empty::rest(sheet, &layout).map(Some);
                if layout.pages.is_empty() {
                    continue;
                }
                count_from(&mut layout, first);
                pages += layout.pages.len();
                all.push(layout);
            }
        }
    }
    if all.is_empty() {
        // An empty page is better than no page.
        let mut sheets = workbook.sheets.iter();
        let first = sheets.position(|sheet| sheet.visibility == Visibility::Visible);
        let first = first.unwrap_or(0);
        let print = prints.get(first).cloned().unwrap_or_default();
        let mut layout = layout(workbook, first, &print, None);
        if let Some(layout) = &mut layout {
            layout.pages.truncate(1);
        }
        all.extend(layout);
    }
    for layout in &all {
        let Some(sheet) = workbook.sheet(layout.sheet) else {
            continue;
        };
        let long = empty::long_texts(sheet, &workbook.styles, layout);
        if let Some(sheet) = workbook
            .sheet_mut(layout.sheet)
            .filter(|_| !long.is_empty())
        {
            sheet.merges.extend(long);
        }
    }
    Pages {
        layouts: all,
        is_cut,
    }
}

fn options() -> PrintOptions {
    PrintOptions {
        all_sheets: true,
        ..PrintOptions::default()
    }
}

/// Finds the largest scale for a number of pages.
fn shrink(workbook: &mut Workbook, sheet: usize, ranges: &[Option<RangeRef>], most: usize) {
    let (mut low, mut high) = (10, 101);
    while high - low > 1 {
        let scale = low + (high - low) / 2;
        if let Some(sheet) = workbook.sheet_mut(sheet) {
            sheet.print.scale = scale;
        }
        let ranges = ranges.iter();
        let layouts = ranges.filter_map(|range| layout_sheet(workbook, sheet, &options(), *range));
        if layouts.map(|layout| layout.pages.len()).sum::<usize>() <= most {
            low = scale;
        } else {
            high = scale;
        }
    }
    if let Some(sheet) = workbook.sheet_mut(sheet) {
        sheet.print.scale = low;
    }
}

/// The file can give the first page of a sheet a number. GridCraft counts through
/// all sheets, but it can add to its number.
fn count_from(layout: &mut SheetLayout, before: usize) {
    let settings = &mut layout.settings;
    let Some(number) = settings.first_page_number else {
        return;
    };
    let change = i64::from(number) - before as i64 - 1;
    if change == 0 {
        return;
    }
    for text in [
        &mut settings.header,
        &mut settings.footer,
        &mut settings.even_header,
        &mut settings.even_footer,
        &mut settings.first_header,
        &mut settings.first_footer,
    ] {
        let parts = text.split("&&");
        let parts = parts.map(|part| part.replace("&P", &format!("&P{change:+}")));
        *text = parts.collect::<Vec<_>>().join("&&");
    }
}

fn layout(
    workbook: &Workbook,
    sheet: usize,
    print: &Print,
    range: Option<RangeRef>,
) -> Option<SheetLayout> {
    let mut layout = layout_sheet(workbook, sheet, &options(), range)?;
    (layout.page_w, layout.page_h) = (print.size.0 as f32, print.size.1 as f32);
    layout.margins = print.margins.map(|margin| margin as f32);
    Some(layout)
}

/// What stands for a field in the header of GridCraft.
struct Codes;

impl Fields for Codes {
    fn field(&self, element: &El) -> Option<String> {
        let code = match element.name.as_str() {
            "text:page-number" => "&P",
            "text:page-count" => "&N",
            "text:sheet-name" => "&A",
            "text:date" | "text:time" => {
                let is_real = |text: &str| text.contains(|sign| matches!(sign, '1'..='9'));
                if is_real(&element.deep_text()) {
                    return None;
                }
                // LibreOffice writes `00/00/0000`, and the day of the last change as the value.
                let saved = depaper_odf_pages::saved(element).filter(|text| is_real(text));
                let is_day = element.name == "text:date";
                // The time of the import beside an older day would be wrong.
                let usual = if is_day { "&D" } else { "" };
                return Some(saved.map_or(usual.to_owned(), |text| text.replace('&', "&&")));
            }
            // The name of the file on the computer of its author.
            "text:file-name" => "",
            _ => return None,
        };
        Some(code.to_owned())
    }
}

/// The page setup from the master page of a sheet.
pub fn setup(
    styles: &Styles,
    master: Option<&str>,
    own: &mut PrintSettings,
    has_pictures: &mut bool,
) -> Print {
    let mut print = Print::default();
    let page = master
        .and_then(|name| styles.master_page(name))
        .or_else(|| styles.master_page("Default"));
    let name = page.and_then(|page| page.attr("style:page-layout-name"));
    let layout = name.and_then(|name| styles.page_layout(name));
    let get = |name: &str| layout.and_then(|it| it.page.as_ref()?.attr(name));
    let length = |name: &str| get(name).and_then(units::length_pt);
    let size = |name: &str, usual: f64| {
        let size = length(name).filter(|size| *size > 0.0);
        size.map_or(usual, |size| size.clamp(SMALLEST, 14_400.0))
    };
    print.size = (size("fo:page-width", A4.0), size("fo:page-height", A4.1));
    let side = |side: &str| {
        let margin = length(&format!("fo:margin-{side}")).or_else(|| length("fo:margin"));
        margin.unwrap_or(USUAL_MARGIN).clamp(0.0, 7_200.0)
    };
    let [left, right, mut top, mut bottom] = ["left", "right", "top", "bottom"].map(side);
    let (above, below) = (top, bottom);

    if let Some(page) = page {
        let part = |name: &str| {
            let part = page.child(name)?;
            (part.attr("style:display") != Some("false")).then_some(part)
        };
        let find = |names: [&str; 2]| names.iter().find_map(|name| part(name));
        let mut texts = |part: Option<&El>, styles: &Styles| {
            part.map_or_else(Default::default, |part| {
                *has_pictures |= part.find("draw:frame").is_some();
                line(part, styles)
            })
        };
        let (header, footer) = (part("style:header"), part("style:footer"));
        let mut heights = [0.0_f64; 2];
        for (at, names, box_style) in [
            (
                0,
                ["style:header", "style:header-left", "style:header-first"],
                layout.and_then(|layout| layout.header.as_ref()),
            ),
            (
                1,
                ["style:footer", "style:footer-left", "style:footer-first"],
                layout.and_then(|layout| layout.footer.as_ref()),
            ),
        ] {
            let get = |name: &str| {
                let length = box_style?.attr(name).and_then(units::length_pt)?;
                Some(length.clamp(0.0, 7_200.0))
            };
            let gap = ["fo:margin-bottom", "fo:margin-top"];
            let gap = get(gap[at]).or_else(|| get("fo:margin")).unwrap_or(0.0);
            let least = get("svg:height").or_else(|| get("fo:min-height"));
            for name in names {
                let Some(part) = part(name) else { continue };
                let (_, lines) = line(part, styles);
                heights[at] = heights[at].max(least.unwrap_or(0.0)).max(lines + gap);
            }
        }
        let [all_top, all_bottom] = heights;
        (top, bottom) = (top + all_top, bottom + all_bottom);
        (own.header, own.footer) = (texts(header, styles).0, texts(footer, styles).0);
        let even = [
            find(["style:header-left", "style:header-left"]),
            find(["style:footer-left", "style:footer-left"]),
        ];
        if even.iter().any(Option::is_some) {
            own.different_odd_even = true;
            own.even_header = texts(even[0].or(header), styles).0;
            own.even_footer = texts(even[1].or(footer), styles).0;
        }
        let first = [
            find(["style:header-first", "loext:header-first"]),
            find(["style:footer-first", "loext:footer-first"]),
        ];
        if first.iter().any(Option::is_some) {
            own.different_first = true;
            own.first_header = texts(first[0].or(header), styles).0;
            own.first_footer = texts(first[1].or(footer), styles).0;
        }
        for part in [
            layout.and_then(|layout| layout.header.as_ref()),
            layout.and_then(|layout| layout.footer.as_ref()),
        ] {
            let picture = part.and_then(|part| part.child("style:background-image"));
            *has_pictures |= picture.is_some_and(|it| it.attr("xlink:href").is_some());
        }
    }

    // GridCraft puts no less than this on a page.
    let fit = |first: f64, second: f64, size: f64| {
        let part = ((size - SMALLEST) / (first + second).max(1.0)).clamp(0.0, 1.0);
        (first * part, second * part)
    };
    let (left, right) = fit(left, right, print.size.0);
    let (top, bottom) = fit(top, bottom, print.size.1);
    print.margins = [left, right, top, bottom, above.min(top), below.min(bottom)];

    let used = (print.size.0 - left - right, print.size.1 - top - bottom);
    let (short, long) = (used.0.min(used.1), used.0.max(used.1));
    let mut papers = PAPERS.iter();
    let paper = papers.find(|(_, width, height)| *width >= short && *height >= long);
    let &(name, width, height) = paper.unwrap_or(&PAPERS[PAPERS.len() - 1]);
    own.paper = name.into();
    let (width, height) = if used.0 > used.1 {
        own.orientation = Orientation::Landscape;
        (height, width)
    } else {
        (width, height)
    };
    let half = |paper: f64, used: f64| ((paper - used).max(0.0) / 2.0 / 72.0) as f32;
    let (across, down) = (half(width, used.0), half(height, used.1));
    own.margins = [across, across, down, down, 0.0, 0.0];
    // The header stands between the margins of the page.
    own.hf_align_with_margins = true;
    own.hf_scale_with_doc = false;

    let number = |name: &str| get(name).and_then(|text| text.trim().parse::<u16>().ok());
    own.scale = get("style:scale-to")
        .and_then(units::percent)
        .map_or(100, |part| (part * 100.0).round().clamp(10.0, 400.0) as u16);
    let sides = ["X", "Y"].map(|side| {
        let own = number(&format!("style:scale-to-{side}"));
        own.or_else(|| number(&format!("loext:scale-to-{side}")))
    });
    if sides != [None, None] {
        let [across, down] = sides.map(Option::unwrap_or_default);
        own.fit_to = Some((across, down));
    }
    match number("style:scale-to-pages") {
        Some(1) if own.fit_to.is_none() => own.fit_to = Some((1, 1)),
        Some(pages) if pages > 1 => print.most_pages = Some(pages),
        _ => {}
    }
    let centered = get("style:table-centering").unwrap_or_default();
    own.center_h = matches!(centered, "horizontal" | "both");
    own.center_v = matches!(centered, "vertical" | "both");
    if get("style:print-page-order") == Some("ltr") {
        own.page_order = PageOrder::OverThenDown;
    }
    own.first_page_number = number("style:first-page-number").map(u32::from);
    let mut printed = get("style:print").unwrap_or_default().split(' ');
    own.gridlines = printed.clone().any(|part| part == "grid");
    own.headings = printed.any(|part| part == "headers");
    print
}

/// Whether the pages of a sheet leave out each 0.
pub fn hides_zeros(styles: &Styles, master: Option<&str>) -> bool {
    let page = master
        .and_then(|name| styles.master_page(name))
        .or_else(|| styles.master_page("Default"));
    let name = page.and_then(|page| page.attr("style:page-layout-name"));
    let layout = name.and_then(|name| styles.page_layout(name)?.page.as_ref());
    let printed = layout.and_then(|layout| layout.attr("style:print"));
    printed.is_some_and(|printed| !printed.split(' ').any(|part| part == "zero-values"))
}

/// A header in the form of GridCraft, and the height of its lines.
fn line(part: &El, styles: &Styles) -> (String, f64) {
    const SIDES: [(&str, &str); 3] = [
        ("style:region-left", "&L"),
        ("style:region-center", "&C"),
        ("style:region-right", "&R"),
    ];
    let mut text = String::new();
    let mut height = 0.0_f64;
    let has_sides = SIDES.iter().any(|(name, _)| part.child(*name).is_some());
    for (name, code) in SIDES {
        let side = match part.child(name) {
            Some(side) => side,
            // A header without sides stands in the middle.
            None if !has_sides && code == "&C" => part,
            None => continue,
        };
        let found = words(&escaped(side), &Codes);
        if found.text.trim().is_empty() {
            continue;
        }
        let (letters, size) = letters(side, found.style.as_deref(), styles);
        let lines = found.text.lines().count().max(1) as f64;
        height = height.max(lines * size * LINE);
        text += code;
        text += &letters;
        // A number behind the size would belong to it.
        if found.text.starts_with(|first: char| first.is_ascii_digit()) {
            text.push(' ');
        }
        text += &found.text;
    }
    (text, height)
}

/// The same element, with a sign that GridCraft does not take for a code.
fn escaped(element: &El) -> El {
    let mut element = element.clone();
    escape(&mut element);
    element
}

fn escape(element: &mut El) {
    for node in &mut element.children {
        match node {
            craft_xml::Node::Text(text) => *text = text.replace('&', "&&"),
            craft_xml::Node::El(child) => escape(child),
            _ => {}
        }
    }
}

/// The codes for the letters of a side, and their size.
fn letters(side: &El, span: Option<&str>, styles: &Styles) -> (String, f64) {
    let paragraph = side
        .child("text:p")
        .and_then(|it| it.attr("text:style-name"));
    let mut layers = vec![styles.resolve("paragraph", paragraph)];
    if let Some(span) = span {
        layers.push(styles.resolve("text", Some(span)));
    }
    let get = |name: &str| {
        let mut layers = layers.iter().rev();
        layers.find_map(|layer| layer.get("style:text-properties", name))
    };
    let size = get("fo:font-size").and_then(units::length_pt);
    let size = size.unwrap_or(10.0).clamp(1.0, 72.0).round();
    let mut codes = String::new();
    if get("fo:font-weight") == Some("bold") {
        codes += "&B";
    }
    if get("fo:font-style") == Some("italic") {
        codes += "&I";
    }
    codes += &format!("&{size}");
    (codes, size)
}
