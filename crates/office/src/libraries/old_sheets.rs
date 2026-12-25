//! The parts of an Excel 97 to 2003 file that GridCraft does not read. They go
//! into its workbook here, so that the pages and the text have them.

use std::io::Cursor;
use std::sync::Arc;

use depaper_old_sheets::{
    self as old, Book, Cell, Color, Fill, Form, Format, Formulas, Kind, Link, Page, Picture, Place,
    Shape, Value,
};
use gridcraft_core::color::INDEXED;
use gridcraft_core::{CellRef, Value as Result};
use gridcraft_model::{
    self as model, Anchor, Comment, Hyperlink, Image, Orientation, PageOrder, PrintSettings,
    ShapeFormat, ShapeKind, ShapeTextAlign, ShapeTextAnchor, Sheet, Workbook,
};
use image::codecs::bmp::BmpDecoder;
use image::{DynamicImage, ImageDecoder, ImageFormat};

use super::pictures::{self, Cut, Pictures};
use super::sheet::widening;
use crate::{Missing, Names};

/// A link can be for a whole column.
const MOST_LINKS: usize = 10_000;
/// Each of them is a step in the drawing of each page.
const MOST_SHAPES: usize = 10_000;

/// The sizes of paper that GridCraft knows, by their number in a file.
const PAPERS: [(u16, &str); 27] = [
    (1, "Letter"),
    (2, "Letter"),
    (3, "Tabloid"),
    (4, "Ledger"),
    (5, "Legal"),
    (6, "Statement"),
    (7, "Executive"),
    (8, "A3"),
    (9, "A4"),
    (10, "A4"),
    (11, "A5"),
    (12, "B4"),
    (13, "B5"),
    (20, "Envelope #10"),
    (27, "Envelope DL"),
    (34, "B5 (ISO)"),
    (42, "B4 (ISO)"),
    (43, "Japanese Postcard"),
    (66, "A2"),
    (69, "Japanese Double Postcard"),
    (70, "A6"),
    (71, "Japanese Envelope Kaku #2"),
    (72, "Japanese Envelope Kaku #3"),
    (73, "Japanese Envelope #3"),
    (74, "Japanese Envelope #4"),
    (88, "B6"),
    (17, "Tabloid"),
];

/// What the workbook has no place for.
#[derive(Default)]
pub struct Rest {
    pub missing: Vec<Missing>,
    /// Texts that no page shows, with the number of their sheet. The words of a
    /// sheet without cells have the number behind the last one.
    pub texts: Vec<(usize, String)>,
}

#[derive(Default)]
struct Lost {
    charts: u64,
    shapes: u64,
    /// The places of pictures that nobody can draw.
    pictures: Vec<String>,
    has_controls: bool,
}

/// Whether a sentence of GridCraft is about something that is no loss, or that
/// this module looks for itself.
pub fn is_known(sentence: &str) -> bool {
    const KNOWN: [&str; 14] = [
        "Imported from an Excel 97-2003 (.xls) workbook: ",
        // Read here.
        "Chart sheets in .xls files are not imported yet",
        "Charts in .xls files are not imported yet",
        "Dialog sheets and unreadable sheets were skipped",
        "Excel 4.0 macro sheets were skipped",
        "VBA modules and other non-worksheet sheets were skipped",
        "Some pictures in .xls files were skipped",
        "Hyperlinks in .xls files are not imported yet",
        // The cells have the values.
        "their saved results were kept as values",
        "their values were kept",
        // For somebody who changes the file.
        "Some data validation r",
        "Some defined names use",
        "Macro names were skipped",
        "iterati",
    ];
    KNOWN.iter().any(|part| sentence.contains(part))
}

/// Reads the file a second time, and gives the workbook what it does not have.
pub fn complete(content: &[u8], workbook: &mut Workbook) -> Rest {
    let mut rest = Rest::default();
    let Ok(book) = old::read(content) else {
        // GridCraft knows the password that Excel uses for protected sheets.
        rest.missing.push(Missing::Other);
        return rest;
    };
    let mut lost = Lost::default();
    let mut pictures = Pictures::new(widening(workbook));
    let last = workbook.sheets.len();
    let mut names = Vec::new();
    for sheet in &book.sheets {
        match sheet.kind {
            Kind::Table => {}
            Kind::Chart => {
                lost.charts += 1;
                let shapes = sheet.shapes.iter().map(|shape| shape.text.trim());
                let words = sheet.words.iter().map(|words| words.trim());
                let mut text = sheet.name.clone();
                for words in words.chain(shapes).filter(|words| !words.is_empty()) {
                    text.push('\n');
                    text += words;
                }
                rest.texts.push((last, text));
                continue;
            }
            Kind::Dialog | Kind::Macro => continue,
        }
        let index = workbook.sheet_index(&sheet.allowed_name);
        let Some((index, own)) = index.and_then(|it| Some((it, workbook.sheet_mut(it)?))) else {
            rest.missing.push(Missing::Other);
            continue;
        };
        names.push((index, sheet.name.as_str()));
        let (texts, less) = add(sheet, &book, own, &mut pictures);
        rest.texts
            .extend(texts.into_iter().map(|text| (index, text)));
        lost.charts += less.charts;
        lost.shapes += less.shapes;
        lost.has_controls |= less.has_controls;
        let places = less.pictures.iter();
        lost.pictures
            .extend(places.map(|cell| format!("{}!{cell}", sheet.name)));
    }
    // From here on, nobody looks for a sheet by its name.
    for (index, name) in names {
        if let Some(sheet) = workbook.sheet_mut(index) {
            name.clone_into(&mut sheet.name);
        }
    }
    let missing = &mut rest.missing;
    if book.has_macros {
        missing.push(Missing::Macros);
    }
    if lost.has_controls || book.has_objects {
        missing.push(Missing::Controls);
    }
    if book.sheets.iter().any(|sheet| sheet.has_header_pictures) {
        missing.push(Missing::HeaderPictures);
    }
    let dialogs = book.sheets.iter().filter(|it| it.kind == Kind::Dialog);
    let formulas = formulas(&book);
    for (count, part) in [
        (
            lost.charts,
            (|count| Missing::Charts { count }) as fn(_) -> _,
        ),
        (lost.shapes, |count| Missing::Shapes { count }),
        (dialogs.count() as u64, |count| Missing::OtherSheets {
            count,
        }),
        (formulas.lost, |count| Missing::Formulas { count }),
        (formulas.empty, |count| Missing::EmptyResults { count }),
        (formulas.old, |count| Missing::OldResults { count }),
    ] {
        if count > 0 {
            missing.push(part(count));
        }
    }
    if !lost.pictures.is_empty() {
        missing.push(Missing::Pictures(Names {
            count: lost.pictures.len() as u64,
            names: lost.pictures,
        }));
    }
    if book.is_damaged {
        missing.push(Missing::Other);
    }
    rest
}

/// The numbers of formulas whose cells can lack something or be wrong.
///
/// Some programs do not calculate. They write 0 or an empty text as the result of
/// each formula, and not all of them say so in the file.
fn formulas(book: &Book) -> Formulas {
    let mut formulas = Formulas::default();
    for sheet in book.sheets.iter().filter(|it| it.kind == Kind::Table) {
        let found = sheet.formulas;
        let is_old = book.is_old || sheet.is_old;
        formulas.all += found.all;
        formulas.old += if is_old { found.all } else { found.old };
        formulas.empty += found.empty;
        formulas.lost += found.lost;
    }
    if formulas.old == formulas.all || formulas.empty + formulas.lost < formulas.all {
        formulas.empty = 0;
    }
    formulas
}

fn add(
    sheet: &old::Sheet,
    book: &Book,
    own: &mut Sheet,
    pictures: &mut Pictures,
) -> (Vec<String>, Lost) {
    print(&sheet.page, &mut own.print);
    widths(sheet, own);
    for (cell, value) in &sheet.results {
        let place = place_of(*cell);
        if own.value_ref(place).is_none_or(Result::is_empty) {
            own.set_value(place, result(value));
        }
    }
    for comment in &sheet.comments {
        let new = Comment {
            uid: Default::default(),
            author: comment.author.clone(),
            text: comment.text.clone(),
            replies: Vec::new(),
            other_threads: Vec::new(),
            threaded: false,
            resolved: false,
            visible: false,
            dates: Vec::new(),
            note_box: None,
            preserved_note_text: None,
        };
        own.comments.insert(place_of(comment.cell), new);
    }
    for link in &sheet.links {
        add_link(link, own);
    }
    let mut texts = sheet.words.clone();
    let mut lost = Lost::default();
    if sheet.shapes.is_empty() {
        return (texts, lost);
    }
    let grid = Grid::new(own);
    for shape in &sheet.shapes {
        let has_room = own.shapes.len() + own.images.len() < MOST_SHAPES;
        let anchor = shape.place.filter(|_| has_room);
        let is_drawn = if shape.is_hidden {
            // Nobody sees it in Excel, but it can have words.
            false
        } else if let Some(place) = anchor {
            draw(shape, grid.anchor(&place), book, own, &mut lost, pictures)
        } else {
            match shape.form {
                Form::Group => {}
                Form::Chart => lost.charts += 1,
                Form::Control => lost.has_controls = true,
                _ => lost.shapes += 1,
            }
            false
        };
        if !is_drawn && !shape.text.trim().is_empty() {
            texts.push(shape.text.trim().to_owned());
        }
    }
    (texts, lost)
}

/// The result says whether the text of the shape is on the page.
fn draw(
    shape: &Shape,
    anchor: Anchor,
    book: &Book,
    own: &mut Sheet,
    lost: &mut Lost,
    pictures: &mut Pictures,
) -> bool {
    if let Some(picture) = &shape.picture {
        let most = pictures.size(&anchor, &own.print);
        if let Some((mime, data)) = drawable(picture, shape.cut, most, pictures) {
            own.images.push(Image {
                id: own.images.len() as u32 + 1,
                anchor,
                data,
                mime: mime.into(),
                alt: String::new(),
            });
        } else {
            lost.pictures.push(anchor.cell.a1());
        }
        return false;
    }
    let is_flat = anchor.width < 1.0 || anchor.height < 1.0;
    let kind = match shape.form {
        Form::Group => return false,
        Form::Chart => {
            lost.charts += 1;
            return false;
        }
        Form::Picture => {
            lost.pictures.push(anchor.cell.a1());
            return false;
        }
        Form::Control => {
            lost.has_controls = true;
            ShapeKind::TextBox
        }
        Form::Rectangle => ShapeKind::Rectangle,
        Form::RoundRectangle => ShapeKind::RoundedRectangle,
        Form::Ellipse => ShapeKind::Ellipse,
        Form::Triangle => ShapeKind::Triangle,
        Form::Line if is_flat || !shape.is_mirrored => ShapeKind::Line,
        Form::TextBox => ShapeKind::TextBox,
        Form::Line | Form::Other => {
            lost.shapes += 1;
            ShapeKind::TextBox
        }
    };
    let has_text = !shape.text.trim().is_empty();
    // Only the text of these is on the page.
    let is_bare = matches!(shape.form, Form::Control | Form::Other)
        || (shape.form == Form::Line && kind != ShapeKind::Line);
    if is_bare && !has_text {
        return false;
    }
    let color = |color: Option<Color>| match color.filter(|_| !is_bare) {
        Some(color) => model::Color::Rgb(rgb(color, &book.palette)),
        None => model::Color::Auto,
    };
    let (fill, is_fill_drawn) = match shape.fill {
        Fill::None => (None, true),
        Fill::Color(color) => (Some(color), true),
        Fill::Picture => {
            lost.pictures.push(anchor.cell.a1());
            (None, false)
        }
        Fill::Other => (None, false),
    };
    let letters = &shape.letters;
    let format = ShapeFormat {
        no_fill: fill.is_none() || is_bare,
        no_line: shape.line.is_none() || is_bare,
        font_size: letters.size.map(|size| size as f32),
        bold: letters.is_bold,
        italic: letters.is_italic,
        font: letters.name.clone(),
        // White letters need the dark area that they stand on.
        text_color: letters
            .color
            .filter(|_| !is_bare && is_fill_drawn)
            .map(|color| model::Color::Rgb(rgb(color, &book.palette))),
        align: Some(match letters.side {
            2 => ShapeTextAlign::Center,
            3 => ShapeTextAlign::Right,
            _ => ShapeTextAlign::Left,
        }),
        anchor: Some(match letters.height {
            2 => ShapeTextAnchor::Middle,
            3 => ShapeTextAnchor::Bottom,
            _ => ShapeTextAnchor::Top,
        }),
        ..ShapeFormat::default()
    };
    own.shapes.push(model::Shape {
        id: own.shapes.len() as u32 + 1,
        kind,
        anchor,
        fill: color(fill),
        line: color(shape.line),
        text: shape.text.trim_end().to_owned(),
        format,
        rotation: shape.turn.rem_euclid(360.0) as f32,
        math: Default::default(),
    });
    has_text
}

/// A picture that GridCraft can draw, with its type.
fn drawable(
    picture: &Picture,
    cut: Cut,
    most: [u32; 2],
    pictures: &mut Pictures,
) -> Option<(&'static str, Arc<Vec<u8>>)> {
    let content = &picture.content;
    let mime = match picture.format {
        Format::Png => "image/png",
        Format::Jpeg => "image/jpeg",
        Format::Bitmap => {
            let decoder = BmpDecoder::new_without_file_header(Cursor::new(content)).ok()?;
            pictures::is_small(decoder.dimensions()).then_some(())?;
            let picture = DynamicImage::from_decoder(decoder).ok()?;
            let picture = pictures.rest(&picture, ImageFormat::Png, cut, most)?;
            return Some(("image/png", picture));
        }
        Format::Tiff | Format::Other => return None,
    };
    let content = pictures.shown(Arc::new(content.to_vec()), cut, most)?;
    Some((mime, content))
}

fn rgb(color: Color, palette: &[[u8; 3]]) -> u32 {
    let [red, green, blue] = match color {
        Color::Rgb(color) => color,
        // Colors of the system: the usual ones of a window and of a chart.
        Color::Palette(65 | 78) => [0xff; 3],
        Color::Palette(64 | 77 | 79) => [0; 3],
        // Small notes that a program shows.
        Color::Palette(80) => [0xff, 0xff, 0xe1],
        Color::Palette(81) => [0; 3],
        // A button.
        Color::Palette(67) => [0xf0; 3],
        Color::Palette(number) => {
            let index = usize::from(number);
            let own = index.checked_sub(8).and_then(|index| palette.get(index));
            match own {
                Some(color) => *color,
                None => return INDEXED.get(index).copied().unwrap_or_default(),
            }
        }
    };
    u32::from_be_bytes([0, red, green, blue])
}

/// The places of rows and columns on a sheet, in points of a screen.
struct Grid {
    columns: Vec<f64>,
    rows: Vec<f64>,
}

impl Grid {
    fn new(sheet: &Sheet) -> Self {
        let edges = |sizes: &mut dyn Iterator<Item = f32>| {
            let mut edge = 0.0;
            let mut edges = vec![edge];
            edges.extend(sizes.map(|size| {
                edge += f64::from(size);
                edge
            }));
            edges
        };
        Self {
            columns: edges(&mut (0..=256).map(|column| sheet.col_width(column))),
            rows: edges(&mut (0..=65_536).map(|row| sheet.row_height(row))),
        }
    }

    fn anchor(&self, place: &Place) -> Anchor {
        let edge = |edges: &[f64], number: u16, part: f64| {
            let index = usize::from(number).min(edges.len() - 2);
            edges[index] + (edges[index + 1] - edges[index]) * part
        };
        let [left, right] =
            [place.start, place.end].map(|corner| edge(&self.columns, corner.column, corner.right));
        let [top, bottom] =
            [place.start, place.end].map(|corner| edge(&self.rows, corner.row, corner.down));
        let across = |part: f64| left + (right - left) * part;
        let down = |part: f64| top + (bottom - top) * part;
        let [from_x, from_y, to_x, to_y] = place.part;
        let cell = place_of((place.start.row, place.start.column.min(255)));
        Anchor {
            cell,
            dx: (across(from_x) - self.columns[cell.col as usize]) as f32,
            dy: (down(from_y) - self.rows[cell.row as usize]) as f32,
            width: (across(to_x) - across(from_x)).abs() as f32,
            height: (down(to_y) - down(from_y)).abs() as f32,
            mode: Default::default(),
        }
    }
}

fn place_of((row, column): Cell) -> CellRef {
    CellRef::new(row.into(), column.into())
}

fn result(value: &Value) -> Result {
    match value {
        Value::Number(number) => Result::Number(*number),
        Value::Text(text) => Result::Text(text.as_str().into()),
        Value::Truth(value) => Result::Bool(*value),
        // A person reads the same word.
        Value::Error(number) => Result::Text(
            match number {
                0x00 => "#NULL!",
                0x07 => "#DIV/0!",
                0x0f => "#VALUE!",
                0x17 => "#REF!",
                0x1d => "#NAME?",
                0x24 => "#NUM!",
                _ => "#N/A",
            }
            .into(),
        ),
    }
}

/// GridCraft gives each column without a width of its own the usual one.
fn widths(sheet: &old::Sheet, own: &mut Sheet) {
    let Some(width) = sheet.column_width.map(pixels).filter(|width| *width > 0.0) else {
        return;
    };
    let usual = std::mem::replace(&mut own.default_col_width, width);
    // It says nothing about a column that has the usual width.
    for (first, last, _) in sheet.columns.iter().filter(|it| pixels(it.2) == usual) {
        for column in *first..=(*last).min(255) {
            let column = own.cols.entry(column.into()).or_default();
            column.size.get_or_insert(usual);
        }
    }
}

/// The way of Excel from a width in letters to points of a screen, for a letter
/// that is 7 points wide.
fn pixels(letters: f64) -> f32 {
    ((256.0 * letters.clamp(0.0, 255.0) + 18.0) / 256.0 * 7.0).floor() as f32
}

fn add_link(link: &Link, own: &mut Sheet) {
    let (target, external) = match (&link.address, &link.place) {
        (Some(address), Some(place)) => (format!("{address}#{place}"), true),
        (Some(address), None) => (address.clone(), true),
        (None, Some(place)) => (place.clone(), false),
        (None, None) => return,
    };
    let (first, last) = (link.first, link.last);
    let rows = first.0..=last.0;
    let cells = rows.flat_map(|row| (first.1..=last.1.min(255)).map(move |column| (row, column)));
    let room = MOST_LINKS.saturating_sub(own.hyperlinks.len());
    for cell in cells.take(room) {
        let link = Hyperlink {
            target: target.clone(),
            tooltip: None,
            external,
            auto_pasted: false,
        };
        own.hyperlinks.insert(place_of(cell), link);
    }
}

fn print(page: &Page, own: &mut PrintSettings) {
    let name = page.paper.and_then(|number| {
        let mut papers = PAPERS.iter();
        papers.find(|paper| paper.0 == number).map(|paper| paper.1)
    });
    // Without a size in the file, v3.6.3 makes A4 too.
    own.paper = name.unwrap_or("A4").into();
    if page.is_landscape {
        own.orientation = Orientation::Landscape;
    }
    if page.is_right_first {
        own.page_order = PageOrder::OverThenDown;
    }
    own.scale = page.scale;
    own.fit_to = page.fit;
    own.margins = page.margins.map(|margin| margin as f32);
    [own.center_h, own.center_v] = page.is_centered;
    own.gridlines = page.has_grid;
    own.headings = page.has_headings;
    own.first_page_number = page.first_number.and_then(|number| number.try_into().ok());
    own.row_breaks = page.row_breaks.iter().map(|row| (*row).into()).collect();
    own.col_breaks = page.column_breaks.iter().map(|it| (*it).into()).collect();
    let headers = &page.headers;
    [own.header, own.footer] = headers.all.clone();
    if let Some(texts) = &headers.even {
        own.different_odd_even = true;
        [own.even_header, own.even_footer] = texts.clone();
    }
    if let Some(texts) = &headers.first {
        own.different_first = true;
        [own.first_header, own.first_footer] = texts.clone();
    }
}
