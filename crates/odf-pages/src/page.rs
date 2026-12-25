//! Pages and master pages.

use std::sync::Arc;

use craft_xml::El;
use deckcraft_model::defaults::blank_presentation;
use deckcraft_model::style::Fill;
use deckcraft_model::theme::Theme;
use deckcraft_model::{
    Background, Geom, Layout, LayoutId, Line, MediaItem, Presentation, Shape, ShapeKind, Size,
    Slide, SlideId, TextBody,
};
use deckcraft_text::datetime::{DateTime, field_text};
use kurbo::Rect;

use crate::fit::fit;
use crate::letters::Letters;
use crate::shape::{Canvas, Setup, Shown, hidden_layers, xfrm};
use crate::store::{Files, Lost, Store};
use crate::styles::{Layers, Styles};
use crate::text::{Fields, written};
use crate::values::length;
use crate::xml::read;

const DRAWING_PAGE: &str = "style:drawing-page-properties";
/// The size of a file that names none, in points: a screen for a talk, and a
/// sheet of the format A4 for a drawing.
const SCREEN: (f64, f64) = (793.7, 446.5);
const SHEET: (f64, f64) = (595.3, 841.9);
/// A PDF for the archive allows no page with shorter or longer sides.
const SHORTEST_SIDE: f64 = 3.0;
const LONGEST_SIDE: f64 = 14_400.0;

/// The pages of a file, in parts. All pages of a part have the same size.
#[derive(Debug, Default)]
pub struct Pages {
    pub parts: Vec<Presentation>,
    pub lost: Lost,
}

/// One page as DeckCraft wants it.
struct Page {
    size: Size,
    slide: Slide,
    /// What it has from its master page.
    below: Vec<Shape>,
    background: Option<Background>,
}

/// The master page of a page, and how it looks.
struct Master<'a> {
    element: Option<&'a El>,
    size: Size,
    /// The page without its margins, if it has some.
    inside: Option<Rect>,
    /// The page is longer than a PDF allows, and its end is missing.
    is_cut: bool,
    format: &'a str,
}

impl Master<'_> {
    /// The name of the style that older files have for the ground.
    fn ground(&self) -> String {
        let name = self.element.and_then(|master| master.attr("style:name"));
        format!("{}-background", name.unwrap_or_default())
    }
}

/// Nothing if the file has no presentation and no drawing.
pub fn pages(files: &mut dyn Files) -> Option<Pages> {
    let mut store = Store::new(files);
    let content = read(&store.part("content.xml")?);
    let common = store.part("styles.xml").map(|part| read(&part));
    let meta = store.part("meta.xml").and_then(|part| read(&part).root);
    store.lost.is_cut = content.is_cut || common.as_ref().is_some_and(|part| part.is_cut);
    let content = content.root?;
    let common = common.and_then(|part| part.root);
    let common = common.as_ref();
    let body = content.child("office:body")?;
    let talk = body.child("office:presentation");
    let usual_size = if talk.is_some() { SCREEN } else { SHEET };
    let body = talk.or(body.child("office:drawing"))?;

    let elements: Vec<_> = body.children("draw:page").collect();
    let names = elements
        .iter()
        .enumerate()
        .filter_map(|(at, page)| Some((page.attr("draw:name")?, slide_id(at))));
    let setup = Setup {
        pages: names.collect(),
        hidden_layers: hidden_layers(common),
        has_tenths: has_tenths(&content, meta.as_ref()),
    };
    let reader = Reader {
        own: Styles::new(common, Some(&content)),
        shared: Styles::new(common, common),
        masters: common.and_then(|part| part.child("office:master-styles")),
        body,
        setup,
        usual_size,
        count: elements.len(),
        saved: meta.as_ref().and_then(last_day),
    };
    let mut parts: Vec<Presentation> = Vec::new();
    for (at, element) in elements.into_iter().enumerate() {
        let page = reader.page(at, element, &mut store);
        let is_same = |part: &Presentation| {
            let size = part.slide_size;
            (size.width - page.size.width).abs() < 0.5
                && (size.height - page.size.height).abs() < 0.5
        };
        if !parts.last().is_some_and(is_same) {
            parts.push(empty(page.size, at));
        }
        if let Some(part) = parts.last_mut() {
            add(part, page);
        }
    }
    let media: Vec<MediaItem> = store.media;
    for part in &mut parts {
        fit(part, &store.sides);
        part.media.clone_from(&media);
        part.fix_next_id();
    }
    Some(Pages {
        parts,
        lost: store.lost,
    })
}

/// `2014-01-07T08:30:00`, and sometimes a part of a second or a time zone.
fn last_day(meta: &El) -> Option<DateTime> {
    let meta = meta.child("office:meta")?;
    let day = meta.child("dc:date").or(meta.child("meta:creation-date"))?;
    let day = day.deep_text();
    let mut parts = day
        .split(|letter: char| !letter.is_ascii_digit())
        .map(|part| part.parse::<u32>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    let is_day = (1..=9999).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
    let mut time = || parts.next().flatten().unwrap_or(0).min(59);
    let (hour, minute, second) = (time().min(23), time(), time());
    is_day.then(|| DateTime::new(year.cast_signed(), month, day, hour, minute, second))
}

fn slide_id(at: usize) -> SlideId {
    SlideId(u32::try_from(at).unwrap_or(u32::MAX - 1) + 1)
}

/// A presentation with a master that has nothing on it.
pub fn empty(size: Size, first: usize) -> Presentation {
    let mut part = blank_presentation(size, Theme::default(), false);
    part.first_slide_number = u32::try_from(first + 1).unwrap_or(1);
    for master in &mut part.masters {
        let master = Arc::make_mut(master);
        master.shapes.clear();
        master.layouts.clear();
        master.background = None;
    }
    part
}

/// Pages that show the same of their master page share it.
fn add(part: &mut Presentation, page: Page) {
    let Some(master) = part.masters.first_mut().map(Arc::make_mut) else {
        return;
    };
    let same = |layout: &&Layout| {
        layout.background == page.background
            && layout.shapes.len() == page.below.len()
            && layout.shapes.iter().zip(&page.below).all(|(one, other)| {
                // Only the numbers of the shapes differ.
                let other = Shape {
                    id: one.id,
                    ..other.clone()
                };
                *one == other
            })
    };
    let known = master.layouts.iter().rev().take(20).find(same);
    let layout = if let Some(known) = known {
        known.id
    } else {
        let id = LayoutId(500_000 + u32::try_from(master.layouts.len()).unwrap_or(0));
        master.layouts.push(Layout {
            id,
            shapes: page.below,
            background: page.background,
            ..Layout::default()
        });
        id
    };
    part.slides.push(Arc::new(Slide {
        layout,
        ..page.slide
    }));
}

/// Before version 1.3, these two programs wrote an angle without a unit in
/// tenths of a degree. The standard says degrees.
fn has_tenths(content: &El, meta: Option<&El>) -> bool {
    let version = content.attr("office:version").unwrap_or_default();
    let generator = meta.and_then(|meta| meta.child("office:meta")?.child("meta:generator"));
    let generator = generator.map(El::deep_text).unwrap_or_default();
    let is_theirs = ["OpenOffice", "LibreOffice", "StarOffice", "StarSuite"];
    matches!(version, "" | "1.0" | "1.1" | "1.2")
        && is_theirs.iter().any(|name| generator.contains(name))
}

struct Reader<'a> {
    /// The styles for the pages, and those for the master pages.
    own: Styles<'a>,
    shared: Styles<'a>,
    masters: Option<&'a El>,
    body: &'a El,
    setup: Setup<'a>,
    usual_size: (f64, f64),
    count: usize,
    /// When the author saved the file.
    saved: Option<DateTime>,
}

impl<'a> Reader<'a> {
    /// LibreOffice writes `page3` for a page without a name, and shows a better
    /// one.
    fn shown_name(&self, name: &str) -> String {
        let number = name.strip_prefix("page").unwrap_or_default();
        let is_number = !number.is_empty() && number.bytes().all(|it| it.is_ascii_digit());
        let is_talk = self.body.name == "office:presentation";
        match (is_number, is_talk) {
            (false, _) => name.to_owned(),
            (true, true) => format!("Slide {number}"),
            (true, false) => format!("Page {number}"),
        }
    }

    fn page(&self, at: usize, element: &'a El, store: &mut Store<'_>) -> Page {
        store.start_page();
        let master = self.master(element);
        store.lost.is_cut |= master.is_cut;
        // The page says what is different from its master page.
        let mut look = self.look(&self.shared, master.element);
        look.join(&self.look(&self.own, Some(element)));
        let get = |name: &str| look.get(DRAWING_PAGE, name);
        let is_on = |name: &str| get(name) != Some("false");

        let name = element.attr("draw:name").unwrap_or_default();
        let fields = Fields {
            number: written(at + 1, master.format),
            count: self.count.to_string(),
            name: self.shown_name(name),
            header: self.declared(element, "header"),
            footer: self.declared(element, "footer"),
            date: self.date(element),
        };
        let shown = Shown {
            header: is_on("presentation:display-header"),
            footer: is_on("presentation:display-footer"),
            date: is_on("presentation:display-date-time"),
            number: is_on("presentation:display-page-number"),
        };
        let own = self.background(&self.own, Some(element), None, master.size, store);
        let below = self.shared.chain("presentation", &master.ground());
        let below = self.background(
            &self.shared,
            master.element,
            Some(below),
            master.size,
            store,
        );
        let background = own.or(below.filter(|_| is_on("presentation:background-visible")));

        let has_objects = is_on("presentation:background-objects-visible");
        let ground = background.as_ref();
        let shapes = master.element.filter(|_| has_objects).map(|master| {
            let forms = master.child("office:forms");
            let mut canvas = Canvas::new(
                &self.shared,
                &fields,
                store,
                &self.setup,
                Some(shown),
                forms,
                ground,
            );
            canvas.draw_all(master);
            canvas.done().0
        });
        let forms = element.child("office:forms");
        let mut canvas = Canvas::new(&self.own, &fields, store, &self.setup, None, forms, ground);
        canvas.draw_all(element);
        let (own, comments) = canvas.done();
        let notes = self.notes(element, &fields, store);
        let mut below = shapes.unwrap_or_default();
        let mut whole = background;
        if get("draw:background-size") == Some("border")
            && let Some(inside) = master.inside
            && let Some(fill) = whole.take()
        {
            below.insert(
                0,
                Shape {
                    id: store.id(),
                    xfrm: Some(xfrm(inside, 0.0)),
                    geom: Geom::preset("rect"),
                    fill: Some(fill),
                    line: Some(Line::none()),
                    ..Shape::default()
                },
            );
        }
        Page {
            size: master.size,
            slide: Slide {
                id: slide_id(at),
                name: name.to_owned(),
                shapes: own,
                hidden: get("presentation:visibility") == Some("hidden"),
                show_master_shapes: true,
                has_notes_slide: !notes.paragraphs.is_empty(),
                notes,
                comments,
                ..Slide::default()
            },
            below,
            background: whole.map(|fill| Background::Fill { fill }),
        }
    }

    fn master(&self, page: &El) -> Master<'a> {
        let name = page.attr("draw:master-page-name").unwrap_or_default();
        let masters = self.masters.into_iter();
        let masters = masters.flat_map(|part| part.children("style:master-page"));
        let masters: Vec<_> = masters.collect();
        let element = masters
            .iter()
            .find(|master| master.attr("style:name") == Some(name));
        let element = element.or(masters.first()).copied();
        let layout = element.and_then(|master| master.attr("style:page-layout-name"));
        let layout = layout.and_then(|name| self.shared.other("style:page-layout", name));
        let layout = layout.and_then(|layout| layout.child("style:page-layout-properties"));
        let side = |name: &str, usual: f64| {
            let side = layout.and_then(|layout| length(layout.attr(name)?));
            side.filter(|side| *side >= 1.0)
                .unwrap_or(usual)
                .max(SHORTEST_SIDE)
        };
        let width = side("fo:page-width", self.usual_size.0);
        let height = side("fo:page-height", self.usual_size.1);
        let margin = |name: &str| {
            let margin = layout
                .and_then(|layout| length(layout.attr(name).or_else(|| layout.attr("fo:margin"))?));
            margin.unwrap_or(0.0).max(0.0)
        };
        let inside = Rect::new(
            margin("fo:margin-left"),
            margin("fo:margin-top"),
            width - margin("fo:margin-right"),
            height - margin("fo:margin-bottom"),
        );
        let has_margins = inside != Rect::new(0.0, 0.0, width, height);
        Master {
            element,
            inside: Some(inside)
                .filter(|inside| has_margins && inside.width() > 0.0 && inside.height() > 0.0),
            size: Size::new(width.min(LONGEST_SIDE), height.min(LONGEST_SIDE)),
            is_cut: width.max(height) > LONGEST_SIDE,
            format: layout
                .and_then(|layout| layout.attr("style:num-format"))
                .unwrap_or("1"),
        }
    }

    fn look(&self, styles: &Styles<'a>, page: Option<&'a El>) -> Layers<'a> {
        let mut layers = Layers::default();
        if let Some(name) = page.and_then(|page| page.attr("draw:style-name")) {
            layers.extend(styles.chain("drawing-page", name));
        }
        layers
    }

    /// Nothing if the page does not say how its ground looks. `usual` is an
    /// older place for the ground of a master page.
    fn background(
        &self,
        styles: &Styles<'a>,
        page: Option<&'a El>,
        usual: Option<Vec<&'a El>>,
        size: Size,
        store: &mut Store<'_>,
    ) -> Option<Fill> {
        let look = self.look(styles, page);
        let fields = Fields::default();
        let mut canvas = Canvas::new(styles, &fields, store, &self.setup, None, None, None);
        let paint = canvas.paint();
        let mut older = Layers::default();
        older.extend(usual.unwrap_or_default());
        let is_older = look.get(DRAWING_PAGE, "draw:fill").is_none();
        let get = |name: &str| {
            if is_older {
                older.graphic(name)
            } else {
                look.get(DRAWING_PAGE, name)
            }
        };
        let fill = paint.fill(
            &get,
            &mut |image| canvas.store().picture_or_line(image),
            (size.width, size.height),
        );
        fill.filter(|fill| *fill != Fill::None)
    }

    /// The text that a page has for a field of its master page.
    fn declared(&self, page: &El, kind: &str) -> String {
        let name = page.attr(&format!("presentation:use-{kind}-name"));
        let element = format!("presentation:{kind}-decl");
        let texts = name.and_then(|name| {
            let mut all = self.body.children(&element);
            all.find(|text| text.attr("presentation:name") == Some(name))
        });
        texts
            .map(El::deep_text)
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    /// Some pages show the date of the day, and the file has no text for it. Then
    /// they get the day of the last save, because the author saw that one.
    fn date(&self, page: &El) -> Option<String> {
        let name = page.attr("presentation:use-date-time-name");
        let mut all = self.body.children("presentation:date-time-decl");
        let own = all.find(|it| it.attr("presentation:name") == name);
        let text = self.declared(page, "date-time");
        let source = own.and_then(|own| own.attr("presentation:source"));
        if source != Some("current-date") || !text.is_empty() {
            return Some(text);
        }
        let mut letters = Letters::default();
        let look = self.own.default_style("graphic");
        letters.apply_all(
            look.into_iter()
                .filter_map(|look| look.child("style:text-properties")),
            &self.own,
        );
        let language = letters.props("").lang;
        field_text("datetime", language.as_deref(), self.saved?)
    }

    /// The notes below a slide. The page with them has also a small picture of
    /// the slide, and the fields of the master page for notes.
    fn notes(&self, page: &'a El, fields: &Fields, store: &mut Store<'_>) -> TextBody {
        let Some(notes) = page.child("presentation:notes") else {
            return TextBody::default();
        };
        let mut canvas = Canvas::new(&self.own, fields, store, &self.setup, None, None, None);
        for object in notes.elements() {
            let class = object.attr("presentation:class");
            let is_field = matches!(
                class,
                Some("header" | "footer" | "date-time" | "page-number" | "page" | "handout")
            );
            if !is_field && object.name != "draw:page-thumbnail" {
                canvas.draw(object);
            }
        }
        let (shapes, _) = canvas.done();
        let mut text = TextBody::default();
        for shape in shapes {
            add_note(shape, &mut text, store);
        }
        text
    }
}

/// Only the words of the notes are kept, so a picture there is lost.
fn add_note(shape: Shape, text: &mut TextBody, store: &mut Store<'_>) {
    if let Some(own) = shape.text {
        text.paragraphs.extend(own.paragraphs);
    }
    match shape.kind {
        ShapeKind::Picture { fill, .. } => store.lose_drawn(fill.media),
        ShapeKind::Group { children, .. } => {
            for shape in children {
                add_note(shape, text, store);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Parts(Vec<(&'static str, String)>);

    impl Files for Parts {
        fn read(&mut self, name: &str) -> Option<Vec<u8>> {
            let part = self.0.iter().find(|(part, _)| *part == name)?;
            Some(part.1.clone().into_bytes())
        }
    }

    fn drawing(own: &str, count: usize, of_master: &str) -> Pages {
        let page = format!(r#"<draw:page draw:master-page-name="m">{own}</draw:page>"#);
        let pages = page.repeat(count);
        let content =
            format!("<x><office:body><office:drawing>{pages}</office:drawing></office:body></x>");
        let master =
            format!(r#"<style:master-page style:name="m">{of_master}</style:master-page>"#);
        let styles = format!("<x><office:master-styles>{master}</office:master-styles></x>");
        pages_of(vec![("content.xml", content), ("styles.xml", styles)])
    }

    /// Adds the names that every file declares at its start.
    fn pages_of(mut parts: Vec<(&'static str, String)>) -> Pages {
        let names = craft_odf::NAMESPACES.iter();
        let names: String = names
            .map(|(name, address)| format!(r#" xmlns:{name}="{address}""#))
            .collect();
        for (_, part) in &mut parts {
            *part = part.replacen("<x>", &format!("<x{names}>"), 1);
        }
        pages(&mut Parts(parts)).unwrap()
    }

    #[test]
    fn a_page_can_have_only_so_many_objects() {
        let ellipse = r#"<draw:ellipse svg:width="1cm" svg:height="1cm"/>"#;
        let last =
            r#"<draw:rect svg:width="1cm" svg:height="1cm"><text:p>Lastword</text:p></draw:rect>"#;
        let small = drawing(&format!("{ellipse}{last}"), 1, "");
        assert!(!small.lost.is_cut);

        let large = drawing(&format!("{}{last}", ellipse.repeat(40_000)), 1, "");
        assert!(large.lost.is_cut);
        let shapes = &large.parts[0].slides[0].shapes;
        assert_eq!(shapes.len(), 40_001);
        // The words of the rest are still in the text.
        let rest = shapes.last().unwrap();
        assert!(rest.hidden);
        let words = rest.text.as_ref().unwrap();
        assert!(format!("{words:?}").contains("Lastword"));
    }

    /// One page with a frame, and the parts that it names.
    fn framed(size: &str, content: &str, parts: Vec<(&'static str, String)>) -> Pages {
        let frame = format!("<draw:frame {size}>{content}</draw:frame>");
        let mut all = vec![(
            "content.xml",
            format!(
                "<x><office:body><office:drawing><draw:page>{frame}</draw:page></office:drawing></office:body></x>"
            ),
        )];
        all.extend(parts);
        pages_of(all)
    }

    fn sizes(pages: &Pages) -> Vec<(f64, f64)> {
        let shapes = &pages.parts[0].slides[0].shapes;
        let shapes = shapes.iter().filter_map(|shape| shape.xfrm.as_ref());
        shapes
            .map(|xfrm| (xfrm.w.round(), xfrm.h.round()))
            .collect()
    }

    /// A red picture of 2 by 1 points.
    const WIDE: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGM4YWMDRAAJ3wKBms6QkAAAAABJRU5ErkJggg==";

    #[test]
    fn a_picture_without_a_width_or_a_height_keeps_its_form() {
        let picture =
            format!("<draw:image><office:binary-data>{WIDE}</office:binary-data></draw:image>");
        let found = |size: &str| sizes(&framed(size, &picture, Vec::new()));
        assert_eq!(found(r#"svg:width="200pt""#), [(200.0, 100.0)]);
        assert_eq!(found(r#"svg:height="200pt""#), [(400.0, 200.0)]);
        assert_eq!(
            found(r#"svg:width="90pt" svg:height="80pt""#),
            [(90.0, 80.0)]
        );
    }

    #[test]
    fn an_object_that_nobody_prints_is_only_in_the_text() {
        let place = r#"svg:width="90pt" svg:height="90pt""#;
        let word = "<draw:text-box><text:p>Hiddenword</text:p></draw:text-box>";
        let is_hidden = |attributes: &str| {
            let pages = framed(&format!("{place} {attributes}"), word, Vec::new());
            assert_eq!(pages.lost, Lost::default(), "the report names the word");
            let shape = pages.parts[0].slides[0].shapes[0].clone();
            assert_eq!(shape.text.unwrap().text(), "Hiddenword");
            shape.hidden
        };
        assert!(!is_hidden(""));
        for name in ["draw:display", "drawooo:display"] {
            assert!(is_hidden(&format!(r#"{name}="none""#)));
            assert!(is_hidden(&format!(r#"{name}="printer""#)));
            assert!(!is_hidden(&format!(r#"{name}="screen""#)));
            assert!(!is_hidden(&format!(r#"{name}="always""#)));
        }
        // Without words, it has a line of its own.
        let picture =
            format!("<draw:image><office:binary-data>{WIDE}</office:binary-data></draw:image>");
        let size = format!(r#"{place} draw:display="none""#);
        assert_eq!(framed(&size, &picture, Vec::new()).lost.objects, 1);
        let line =
            format!(r#"<draw:line {size} svg:x1="0" svg:y1="0" svg:x2="9pt" svg:y2="9pt"/>"#);
        assert_eq!(drawing("", 5, &line).lost.objects, 1, "of a master page");
    }

    #[test]
    fn hidden_words_are_only_in_the_text() {
        let shown = |text: &str| {
            let text = format!("<draw:text-box><text:p>Seen {text}</text:p></draw:text-box>");
            let pages = framed(r#"svg:width="90pt" svg:height="90pt""#, &text, Vec::new());
            let shapes = pages.parts[0].slides[0].shapes.iter();
            let words = |is_hidden: bool| {
                let shapes = shapes.clone().filter(|shape| shape.hidden == is_hidden);
                let words = shapes.filter_map(|shape| Some(shape.text.as_ref()?.text()));
                words.collect::<String>()
            };
            (words(false), words(true))
        };
        let own = |shown: &str, hidden: &str| (shown.to_owned(), hidden.to_owned());
        let part = r#"<text:hidden-text text:is-hidden="true">Secret</text:hidden-text>"#;
        assert_eq!(shown(part), own("Seen ", "Secret"));
        let part = r#"<text:hidden-text text:condition="1==1" text:string-value="Secret"/>"#;
        assert_eq!(shown(part), own("Seen ", "Secret"));
        let part = r#"<text:hidden-text text:is-hidden="false">Open</text:hidden-text>"#;
        assert_eq!(shown(part), own("Seen Open", ""));
        let part = r#"<text:hidden-paragraph text:is-hidden="true"/>Secret"#;
        assert_eq!(shown(part), own("", "Seen Secret"));
    }

    #[test]
    fn a_text_that_gets_smaller_ends_its_lines_at_the_box() {
        let wraps = |name: &str, look: &str| {
            let style = format!(
                r#"<office:automatic-styles><style:style style:name="g" style:family="graphic"><style:graphic-properties {look}/></style:style></office:automatic-styles>"#
            );
            let page = format!(
                r#"<office:body><office:drawing><draw:page><{name} draw:style-name="g" svg:width="200pt" svg:height="20pt"><text:p>one two three</text:p></{name}></draw:page></office:drawing></office:body>"#
            );
            let pages = pages_of(vec![("content.xml", format!("<x>{style}{page}</x>"))]);
            let mut shapes = pages.parts[0].slides[0].shapes.iter();
            let text = shapes.find_map(|shape| shape.text.as_ref()).unwrap();
            text.body.wrap.unwrap()
        };
        for name in ["draw:rect", "draw:ellipse"] {
            assert!(!wraps(name, r#"fo:wrap-option="wrap""#));
            assert!(wraps(name, r#"style:shrink-to-fit="true""#));
            assert!(wraps(name, r#"draw:fit-to-size="shrink-to-fit""#));
        }
        let name = "draw:custom-shape";
        assert!(wraps(name, r#"draw:auto-grow-width="true""#));
        assert!(!wraps(name, r#"fo:wrap-option="no-wrap""#));
        // The size of the box counts only if it cannot grow.
        let small = r#"fo:wrap-option="no-wrap" style:shrink-to-fit="true""#;
        assert!(!wraps(name, small));
        assert!(wraps(
            name,
            &format!(r#"{small} draw:auto-grow-height="false""#)
        ));
    }

    #[test]
    fn a_picture_with_other_colors_has_a_line() {
        let picture =
            format!("<draw:image><office:binary-data>{WIDE}</office:binary-data></draw:image>");
        let lost = |look: &str| {
            let style = format!(
                r#"<office:automatic-styles><style:style style:name="g" style:family="graphic"><style:graphic-properties {look}/></style:style></office:automatic-styles>"#
            );
            let page = format!(
                r#"<office:body><office:drawing><draw:page><draw:frame draw:style-name="g" svg:width="90pt" svg:height="90pt">{picture}</draw:frame></draw:page></office:drawing></office:body>"#
            );
            pages_of(vec![("content.xml", format!("<x>{style}{page}</x>"))])
                .lost
                .objects
        };
        assert_eq!(
            lost(r#"draw:red="0%" draw:gamma="100%" draw:luminance="20%""#),
            0
        );
        assert_eq!(lost(r#"draw:red="20%""#), 1);
        assert_eq!(lost(r#"draw:gamma="150%""#), 1);
    }

    #[test]
    fn a_master_page_shows_all_objects_that_are_no_fields() {
        let of_master = |attributes: &str| {
            let object = format!(
                r#"<draw:rect svg:width="9pt" svg:height="9pt" {attributes}><text:p>Word</text:p></draw:rect>"#
            );
            let pages = drawing("", 1, &object);
            format!("{:?}", pages.parts[0]).contains("Word")
        };
        assert!(of_master(""));
        assert!(of_master(r#"presentation:class="graphic""#));
        assert!(of_master(r#"presentation:class="subtitle""#));
        let empty = r#"presentation:class="title" presentation:placeholder="true""#;
        assert!(!of_master(empty));
        // It says how to fill it out.
        let field = r#"presentation:class="outline" presentation:style-name="p""#;
        assert!(!of_master(field));
    }

    #[test]
    fn a_sheared_picture_is_no_rectangle() {
        let picture =
            format!("<draw:image><office:binary-data>{WIDE}</office:binary-data></draw:image>");
        let steps = r#"svg:width="40pt" svg:height="20pt" draw:transform="skewX (0.5)""#;
        let pages = framed(steps, &picture, Vec::new());
        assert_eq!(pages.lost, Lost::default());
        let part = &pages.parts[0];
        let shape = &part.slides[0].shapes[0];
        assert!(matches!(shape.geom, deckcraft_model::Geom::Custom { .. }));
        let xfrm = shape.xfrm.as_ref().unwrap();
        assert_eq!((xfrm.w.round(), xfrm.h.round()), (51.0, 20.0));
        assert_eq!(part.media.len(), 2, "the picture and its bent form");
        // As large as a wall, it needs no more points than the picture has.
        let large = steps.replace("40pt", "9000pt").replace("20pt", "9000pt");
        assert_eq!(framed(&large, &picture, Vec::new()).lost, Lost::default());
    }

    #[test]
    fn a_text_can_be_as_large_as_its_box() {
        let size = |saved: &str| {
            let style = format!(
                r#"<office:automatic-styles><style:style style:name="g" style:family="graphic"><style:graphic-properties draw:fit-to-size="true" draw:auto-grow-height="false"/><style:paragraph-properties/><style:text-properties fo:font-size="{saved}"/></style:style></office:automatic-styles>"#
            );
            let page = r#"<office:body><office:drawing><draw:page><draw:frame draw:style-name="g" svg:width="200pt" svg:height="20pt"><draw:text-box><text:p>one two three</text:p></draw:text-box></draw:frame></draw:page></office:drawing></office:body>"#;
            let pages = pages_of(vec![("content.xml", format!("<x>{style}{page}</x>"))]);
            let slide = &pages.parts[0].slides[0];
            let text = slide.shapes[0].text.as_ref().unwrap();
            text.paragraphs[0].runs[0].props.size.unwrap()
        };
        let (large, small) = (size("999pt"), size("4pt"));
        assert!((8.0..20.0).contains(&large), "{large}");
        assert!((large - small).abs() < 1.0, "{large} and {small}");
    }

    #[test]
    fn a_picture_in_the_notes_has_a_line_with_its_name() {
        let frame = |link: &str| {
            format!(
                r#"<draw:frame svg:width="9pt" svg:height="9pt"><draw:image xlink:href="Pictures/{link}"/></draw:frame>"#
            )
        };
        let box_of = |word: &str| {
            format!(
                r#"<draw:frame svg:width="90pt" svg:height="90pt"><draw:text-box><text:p>{word}</text:p></draw:text-box></draw:frame>"#
            )
        };
        let content = format!(
            "<x><office:body><office:presentation><draw:page><presentation:notes>{}<draw:g>{}{}</draw:g></presentation:notes></draw:page></office:presentation></office:body></x>",
            box_of("Noteword"),
            frame("wide.svg") + &frame("red.bmp"),
            box_of("Groupword"),
        );
        // One red point.
        let numbers = [
            58,
            0,
            54,
            40,
            1,
            1,
            1 | 24 << 16,
            0,
            4,
            0,
            0,
            0,
            0,
            127 << 16,
        ];
        let numbers = numbers.iter().flat_map(|number: &u32| number.to_le_bytes());
        let red = std::iter::once(b"BM".to_vec()).chain([numbers.collect()]);
        let red = String::from_utf8(red.flatten().collect()).unwrap();
        let pages = pages_of(vec![("content.xml", content), ("Pictures/red.bmp", red)]);
        assert_eq!(pages.lost.pictures, ["wide.svg", "red.bmp"]);
        assert_eq!(pages.parts[0].media.len(), 1, "the picture can be drawn");
        let notes = pages.parts[0].slides[0].notes_text();
        assert!(notes.contains("Noteword") && notes.contains("Groupword"));
    }

    const OBJECT: &str = r#"<draw:object xlink:href="./Object 1"/>"#;

    fn chart(address: &str) -> Pages {
        let content = format!(
            r#"<x><office:body><office:chart><chart:chart chart:class="chart:bar" svg:width="16cm" svg:height="9cm">
            <chart:plot-area><chart:series chart:values-cell-range-address="local-table.$B$1:.$B$2"/>
            <chart:series chart:values-cell-range-address="{address}"/></chart:plot-area>
            <table:table table:name="local-table"><table:table-row><table:table-cell/><table:table-cell office:value="1"/><table:table-cell office:value="2"/></table:table-row></table:table>
            </chart:chart></office:chart></office:body></x>"#
        );
        let size = r#"svg:width="320pt""#;
        framed(size, OBJECT, vec![("Object 1/content.xml", content)])
    }

    #[test]
    fn a_chart_with_numbers_in_another_file_has_a_line() {
        let whole = chart("local-table.$C$1:.$C$1");
        assert_eq!(whole.lost.objects, 0);
        // The file has only the width, and the chart says the rest.
        assert_eq!(sizes(&whole), [(320.0, 180.0)]);
        for other in ["Sheet1.$F$1:.$F$2", "local-table.$F$1:.$F$2", "nothing"] {
            assert_eq!(chart(other).lost.objects, 1, "{other}");
        }
        // The name of another table can stay from the file that the chart comes from.
        assert_eq!(chart("Sheet1.$B$1:.$B$2").lost.objects, 0);
    }

    #[test]
    fn a_chart_without_any_number_is_not_drawn() {
        let content = r#"<x><office:body><office:chart><chart:chart chart:class="chart:bar"><chart:plot-area>
            <chart:series chart:values-cell-range-address="Sheet1.B1:.B2"/></chart:plot-area></chart:chart></office:chart></office:body></x>"#;
        let size = r#"svg:width="9cm" svg:height="9cm""#;
        let parts = vec![("Object 1/content.xml", content.to_owned())];
        let found = framed(size, OBJECT, parts);
        assert_eq!(found.lost.objects, 1);
        assert_eq!(sizes(&found), []);
    }

    #[test]
    fn an_inserted_table_keeps_the_form_of_its_cells() {
        let cell = "<table:table-cell><text:p>One</text:p></table:table-cell>";
        let row = format!(r#"<table:table-row table:style-name="r">{cell}</table:table-row>"#);
        let content = format!(
            r#"<x><office:automatic-styles>
            <style:style style:name="r" style:family="table-row"><style:table-row-properties style:row-height="50pt"/></style:style>
            <style:style style:name="c" style:family="table-column"><style:table-column-properties style:column-width="100pt"/></style:style>
            </office:automatic-styles><office:body><office:spreadsheet><table:table><table:table-column table:style-name="c"/>{row}</table:table></office:spreadsheet></office:body></x>"#
        );
        let size = r#"svg:width="400pt" svg:height="100pt""#;
        let found = framed(size, OBJECT, vec![("Object 1/content.xml", content)]);
        assert_eq!(sizes(&found), [(200.0, 100.0)]);
    }

    #[test]
    fn a_field_without_a_result_has_a_line() {
        let fields = |fields: &str| {
            let text = format!("<draw:text-box><text:p>{fields}</text:p></draw:text-box>");
            let found = framed(r#"svg:width="9cm" svg:height="9cm""#, &text, Vec::new());
            found.lost.fields
        };
        assert_eq!(
            fields("<text:date>3 May</text:date><text:page-count/><text:s/><text:bookmark/>"),
            0
        );
        assert_eq!(fields(r#"<text:date text:date-value="2024-02-03"/>"#), 0);
        assert_eq!(fields("<text:date/><text:file-name/><text:expression/>"), 3);
        let line = |kind: &str| format!(r#"<text:measure text:kind="{kind}"/>"#);
        assert_eq!(fields(&(line("gap") + &line("value") + &line("unit"))), 1);
    }

    #[test]
    fn a_date_of_the_day_is_the_day_of_the_last_save() {
        let talk = |meta: &str| {
            let field = r#"<draw:frame svg:width="9cm" svg:height="1cm"><draw:text-box><text:p><presentation:date-time/></text:p></draw:text-box></draw:frame>"#;
            let content = format!(
                r#"<x><office:body><office:presentation><presentation:date-time-decl presentation:name="d" presentation:source="current-date"/>
                <draw:page presentation:use-date-time-name="d">{field}</draw:page></office:presentation></office:body></x>"#
            );
            let meta = format!("<x><office:meta>{meta}</office:meta></x>");
            pages_of(vec![("content.xml", content), ("meta.xml", meta)])
        };
        let found = talk("<dc:date>2014-01-07T08:30:00.12</dc:date>");
        assert_eq!(found.lost.fields, 0);
        let text = format!("{:?}", found.parts[0].slides[0].shapes);
        assert!(text.contains("2014"), "{text}");
        for unknown in [
            "",
            "<dc:date>today</dc:date>",
            "<dc:date>2014-13-07</dc:date>",
        ] {
            assert_eq!(talk(unknown).lost.fields, 1, "{unknown}");
        }
    }

    #[test]
    fn a_shape_that_nobody_can_read_has_a_line() {
        for (object, count) in [
            (
                r#"<draw:polygon svg:width="1cm" svg:height="1cm"><text:p>One</text:p></draw:polygon>"#,
                1,
            ),
            (
                r##"<draw:connector draw:start-shape="a" draw:end-shape="b"/>"##,
                1,
            ),
            (
                r#"<draw:custom-shape svg:width="1cm" svg:height="1cm"/>"#,
                1,
            ),
            (
                r#"<draw:line svg:x1="1cm" svg:y1="1cm" svg:x2="2cm" svg:y2="1cm"/>"#,
                0,
            ),
        ] {
            assert_eq!(drawing(object, 1, "").lost.objects, count, "{object}");
        }
    }

    #[test]
    fn the_rest_of_a_damaged_object_is_missing() {
        let letter = "<x><office:body><office:text><text:p>One</text:p>";
        let end = "</office:text></office:body></x>";
        let lost = |letter: String| {
            let object = r#"<draw:frame svg:width="9cm" svg:height="9cm"><draw:object xlink:href="./Object 1"/></draw:frame>"#;
            let content = format!(
                "<x><office:body><office:drawing><draw:page>{object}</draw:page></office:drawing></office:body></x>"
            );
            let parts = vec![("content.xml", content), ("Object 1/content.xml", letter)];
            pages_of(parts).lost
        };
        assert!(!lost(format!("{letter}{end}")).is_cut);
        // The XML reader repairs most mistakes, but not this one.
        assert!(lost(format!("{letter}<!-- No end {end}")).is_cut);
    }

    #[test]
    fn a_master_page_with_many_objects_does_not_fill_the_memory() {
        let ellipse = r#"<draw:ellipse svg:width="1cm" svg:height="1cm"/>"#;
        let found = drawing("", 1_000, &ellipse.repeat(1_000));
        assert!(found.lost.is_cut);
        let slides: usize = found.parts.iter().map(|part| part.slides.len()).sum();
        assert_eq!(slides, 1_000);
    }
}
