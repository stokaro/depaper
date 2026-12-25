//! The objects on a page.

use std::collections::HashSet;

use craft_xml::El;
use deckcraft_model::style::{Fill, PictureAdjust, PictureFill, PictureMode};
use deckcraft_model::text::{Action, Align, Anchor, AutoFit, BodyProps, Hyperlink, TextDir};
use deckcraft_model::{
    Comment, Geom, MediaId, Paragraph, Run, Shape, ShapeId, ShapeKind, SlideId, TextBody, Xfrm,
};
use kurbo::{Affine, Arc, BezPath, Point, Rect, RoundedRect, Shape as _, Vec2};

use crate::ends::with_ends;
use crate::fit::Across;
use crate::geometry::{Outline, outline};
use crate::paint::{Paint, Stroke, effects, is_dark};
use crate::path::{
    bounds, custom, fit, is_closed, polygon, regular, svg, transform, turned, view_box,
};
use crate::store::Store;
use crate::styles::{Layers, Styles};
use crate::text::{Base, Fields, Reader, World, link};
use crate::values::{length, number, percent};

const GRAPHIC: &str = "style:graphic-properties";
/// The usual distance between a text and the sides of its box.
const BESIDE: f64 = 0.25 * 72.0 / 2.54;
const ABOVE: f64 = 0.125 * 72.0 / 2.54;
/// One hundredth of a millimeter.
const HUNDREDTH: f64 = 72.0 / 2540.0;
/// LibreOffice has no more levels of an outline.
const OUTLINE_LEVELS: usize = 9;
/// The forms of a bent text, as files of LibreOffice and as DrawingML name them.
/// Only the ones that we have a file for are here.
const FORMS: [(&str, &str); 5] = [
    ("fontwork-plain-text", "textPlain"),
    ("fontwork-wave", "textWave1"),
    ("fontwork-triangle-down", "textTriangleInverted"),
    ("fontwork-chevron-down", "textChevronInverted"),
    ("fontwork-arch-up-curve", "textArchUp"),
];

/// Which parts of a master page a page shows.
#[derive(Clone, Copy)]
pub struct Shown {
    pub header: bool,
    pub footer: bool,
    pub date: bool,
    pub number: bool,
}

/// What all pages have in common.
pub struct Setup<'a> {
    /// The names of the pages, for links.
    pub pages: Vec<(&'a str, SlideId)>,
    /// The layers that are not on paper.
    pub hidden_layers: HashSet<&'a str>,
    pub has_tenths: bool,
}

/// The part of the canvas that a text can change.
struct Around<'a, 'r, 'f> {
    store: &'r mut Store<'f>,
    setup: &'r Setup<'a>,
    comments: Vec<Comment>,
    /// Words that the author hid.
    hidden: Vec<String>,
}

/// Collects the shapes of one page or master page.
pub struct Canvas<'a, 'r, 'f> {
    pub styles: &'r Styles<'a>,
    fields: &'r Fields,
    /// Nothing for the page itself.
    shown: Option<Shown>,
    around: Around<'a, 'r, 'f>,
    shapes: Vec<Shape>,
    link: Option<Hyperlink>,
    /// The form fields of the page.
    forms: Option<&'a El>,
    /// Whether the page has a dark ground.
    is_dark: bool,
}

/// Where a box stands.
pub struct Place {
    pub rect: Rect,
    /// To the right, in degrees.
    pub turn: f64,
    /// Brings the outline of the box into `rect`, if a turn is not enough.
    bent: Option<Affine>,
}

impl World for Around<'_, '_, '_> {
    fn picture(&mut self, image: &El) -> Option<MediaId> {
        let picture = self.store.picture_or_line(image);
        picture.map(|picture| picture.media)
    }

    fn page(&self, name: &str) -> Option<SlideId> {
        let mut pages = self.setup.pages.iter();
        pages.find(|(known, _)| *known == name).map(|(_, id)| *id)
    }

    fn comment(&mut self, annotation: &El) {
        let text = |name: &str| annotation.child(name).map(El::deep_text);
        let lines = annotation.descendants().filter(|it| it.name == "text:p");
        let lines: Vec<_> = lines.map(El::deep_text).collect();
        self.comments.push(Comment {
            author: text("dc:creator").unwrap_or_default(),
            initials: String::new(),
            text: lines.join("\n"),
            date: text("dc:date").unwrap_or_default(),
            x: 0.0,
            y: 0.0,
            resolved: false,
            replies: Vec::new(),
            shape: None,
        });
    }

    fn inserted(&mut self, _: &El) {
        self.store.lost.objects += 1;
    }

    fn empty_field(&mut self) {
        self.store.lost.fields += 1;
    }

    fn other_number(&mut self) {
        self.store.lost.has_other_numbers = true;
    }

    fn hidden(&mut self, words: String) {
        self.hidden.push(words);
    }
}

impl<'a, 'r, 'f> Canvas<'a, 'r, 'f> {
    pub fn new(
        styles: &'r Styles<'a>,
        fields: &'r Fields,
        store: &'r mut Store<'f>,
        setup: &'r Setup<'a>,
        shown: Option<Shown>,
        forms: Option<&'a El>,
        ground: Option<&Fill>,
    ) -> Self {
        let color = |media| store.color(media);
        let is_dark = ground
            .and_then(|ground| is_dark(ground, color))
            .unwrap_or(false);
        Self {
            styles,
            fields,
            shown,
            around: Around {
                store,
                setup,
                comments: Vec::new(),
                hidden: Vec::new(),
            },
            shapes: Vec::new(),
            link: None,
            forms,
            is_dark,
        }
    }

    pub fn done(self) -> (Vec<Shape>, Vec<Comment>) {
        (self.shapes, self.around.comments)
    }

    pub fn paint(&self) -> Paint<'a, 'r> {
        Paint {
            styles: self.styles,
            has_tenths: self.around.setup.has_tenths,
        }
    }

    pub fn push(&mut self, shape: Shape) {
        self.shapes.push(shape);
    }

    pub fn keep(&mut self, comments: Vec<Comment>) {
        self.around.comments.extend(comments);
    }

    pub fn has_tenths(&self) -> bool {
        self.around.setup.has_tenths
    }

    pub fn store(&mut self) -> &mut Store<'f> {
        self.around.store
    }

    /// All objects inside of a page or a group. A higher number at an object
    /// means that it stands above the others.
    pub fn draw_all(&mut self, parent: &'a El) {
        let mut objects: Vec<_> = parent.elements().collect();
        objects.sort_by_key(|object| {
            let index = object.attr("draw:z-index");
            index.and_then(|index| index.parse().ok()).unwrap_or(0_i64)
        });
        for (at, object) in objects.iter().enumerate() {
            if !self.around.store.has_space() {
                self.around.store.lost.is_cut = true;
                // A master page comes again for each page, so its words would
                // have no end.
                if self.shown.is_none() {
                    self.only_text(objects[at..].iter().map(|it| it.deep_text()).collect());
                }
                return;
            }
            self.draw(object);
        }
    }

    pub fn draw(&mut self, object: &'a El) {
        if !self.is_shown(object) {
            if self.shown.is_none() {
                self.empty_field(object);
            }
            return;
        }
        let before = self.shapes.len();
        match object.name.as_str() {
            "draw:g" => self.draw_all(object),
            "draw:a" => {
                let outer = self.link.clone();
                self.link = object
                    .attr("xlink:href")
                    .and_then(|link| self.link_to(link));
                self.draw_all(object);
                self.link = outer;
            }
            "draw:frame" => self.frame(object),
            "draw:custom-shape" => self.custom_shape(object),
            "draw:rect" | "draw:caption" => self.rect(object),
            "draw:ellipse" | "draw:circle" => self.ellipse(object),
            "draw:line" | "draw:connector" | "draw:measure" => self.line(object),
            "draw:polyline" | "draw:polygon" | "draw:path" | "draw:regular-polygon" => {
                self.path(object);
            }
            "office:annotation" => self.around.comment(object),
            "draw:control" => {
                self.around.store.lost.objects += 1;
                let id = object.attr("draw:control").or(object.attr("xml:id"));
                let control = id.and_then(|id| {
                    let mut controls = self.forms?.descendants();
                    controls.find(|control| {
                        ["form:id", "xml:id"]
                            .iter()
                            .any(|name| control.attr(name) == Some(id))
                    })
                });
                if let Some(control) = control {
                    let words = ["form:label", "form:current-value", "form:value"];
                    let words = words.iter().find_map(|name| control.attr(name));
                    let lines = control.descendants().filter(|it| it.name == "text:p");
                    let lines = lines.map(El::deep_text);
                    self.only_text(words.map(str::to_owned).into_iter().chain(lines).collect());
                }
            }
            "dr3d:scene" | "draw:page-thumbnail" => self.around.store.lost.objects += 1,
            _ => {}
        }
        self.hide(object, before);
        let own = self.click(object);
        for shape in &mut self.shapes[before..] {
            if shape.click.is_none() {
                shape.click = own.clone().or_else(|| self.link.clone());
            }
        }
    }

    /// Takes an object off the page that LibreOffice does not print. Its shapes
    /// begin at `first`. Their words stay in the text.
    fn hide(&mut self, object: &El, first: usize) {
        let display = object.attr("draw:display");
        let display = display.or_else(|| object.attr("drawooo:display"));
        let layer = object.attr("draw:layer");
        let is_hidden = matches!(display, Some("none" | "printer"))
            || layer.is_some_and(|layer| self.around.setup.hidden_layers.contains(layer));
        if !is_hidden {
            return;
        }
        let shapes = &mut self.shapes[first..];
        let has_words = |shape: &Shape| {
            let text = shape.text.as_ref().map(TextBody::text);
            text.is_some_and(|text| !text.trim().is_empty())
                || matches!(shape.kind, ShapeKind::Table(_) | ShapeKind::Chart(_))
        };
        // The report names the words that are not on a page.
        if !shapes.iter().any(has_words) && shapes.iter().any(|shape| !shape.hidden) {
            self.around.store.hide(object);
        }
        for shape in shapes {
            shape.hidden = true;
        }
    }

    /// A field that nobody filled out can have a ground all the same.
    fn empty_field(&mut self, object: &'a El) {
        let layers = self.look(object);
        let place = self.place(object);
        let (mut shape, _) = self.painted(&layers, (place.rect.width(), place.rect.height()));
        let has_line = shape
            .line
            .as_ref()
            .is_some_and(|line| *line != deckcraft_model::Line::none());
        if has_line || shape.fill != Some(Fill::None) {
            shape.xfrm = Some(xfrm(place.rect, place.turn));
            shape.geom = Geom::preset("rect");
            self.shapes.push(shape);
        }
    }

    /// Whether an object of a master page is on this page.
    fn is_shown(&self, object: &El) -> bool {
        let Some(shown) = self.shown else {
            // An empty field of a page has a text that asks for one.
            return object.attr("presentation:placeholder") != Some("true");
        };
        match object.attr("presentation:class") {
            Some("header") => shown.header,
            Some("footer") => shown.footer,
            Some("date-time") => shown.date,
            Some("page-number") => shown.number,
            // The place for a title or an outline, with words such as "Click to
            // edit the title". LibreOffice knows it by this kind of style.
            Some(_) if object.attr("presentation:style-name").is_some() => false,
            _ => object.attr("presentation:placeholder") != Some("true"),
        }
    }

    fn link_to(&self, target: &str) -> Option<Hyperlink> {
        Some(link(match target.strip_prefix('#') {
            Some(name) => Action::Slide {
                slide: self.around.page(name)?,
            },
            None => Action::Url { url: target.into() },
        }))
    }

    /// What a click on the object opens.
    fn click(&self, object: &El) -> Option<Hyperlink> {
        let events = object.child("office:event-listeners")?;
        let mut events = events.children("presentation:event-listener");
        events.find_map(|event| {
            let is_link = matches!(
                event.attr("presentation:action"),
                Some("show" | "none") | None
            );
            is_link.then(|| self.link_to(event.attr("xlink:href")?))?
        })
    }

    /// Words that belong to the page, but that nobody draws.
    pub fn only_text(&mut self, lines: Vec<String>) {
        let lines: Vec<_> = lines
            .into_iter()
            .filter(|line| !line.trim().is_empty())
            .collect();
        if !lines.is_empty() {
            // One paragraph for all. A paragraph for each of 100,000 cells of a chart
            // needs 300 MB.
            let id = self.around.store.id();
            self.shapes.push(Shape {
                id,
                hidden: true,
                text: Some(TextBody {
                    paragraphs: vec![plain(lines.join("\n"))],
                    ..TextBody::default()
                }),
                ..Shape::default()
            });
        }
    }

    /// The styles of an object, the most general one first.
    /// `draw:text-style-name` is for a text that somebody adds later.
    pub fn look(&self, object: &El) -> Layers<'a> {
        let mut layers = Layers::default();
        layers.extend(self.styles.default_style("graphic"));
        for (attribute, family) in [
            ("presentation:style-name", "presentation"),
            ("draw:style-name", "graphic"),
        ] {
            if let Some(name) = object.attr(attribute) {
                layers.extend(self.styles.chain(family, name));
            }
        }
        layers
    }

    /// The look of the texts in an object. An outline has a style for each
    /// level, and only the first one is the style of the object.
    fn base(&self, object: &El, layers: &Layers<'a>, ground: Option<&Fill>) -> Base<'a> {
        let mut levels = Vec::new();
        if let Some(name) = object.attr("presentation:style-name") {
            let chain = self.styles.chain("presentation", name);
            let first = chain.iter().rposition(|style| {
                let name = style.attr("style:name");
                name.is_some_and(|name| name.ends_with("-outline1"))
            });
            if let Some(first) = first
                && let Some(name) = chain[first].attr("style:name")
            {
                let start = name.trim_end_matches('1');
                for level in 2..=OUTLINE_LEVELS {
                    let mut own = Layers::default();
                    own.extend(self.styles.default_style("graphic"));
                    own.extend(
                        self.styles
                            .chain("presentation", &format!("{start}{level}")),
                    );
                    own.extend(chain[first + 1..].iter().copied());
                    levels.push(own);
                }
            }
        }
        Base {
            layers: layers.clone(),
            levels,
            is_dark: self.is_on_dark(ground),
        }
    }

    /// An object without a ground of its own stands on the page.
    pub fn is_on_dark(&self, ground: Option<&Fill>) -> bool {
        let color = |media| self.around.store.color(media);
        let own = ground.and_then(|ground| is_dark(ground, color));
        own.unwrap_or(self.is_dark)
    }

    /// The paragraphs in an element that belongs to an object.
    fn paragraphs(
        &mut self,
        object: &El,
        layers: &Layers<'a>,
        ground: Option<&Fill>,
        parent: &'a El,
    ) -> Vec<Paragraph> {
        let base = self.base(object, layers, ground);
        self.read(&base, parent)
    }

    pub fn read(&mut self, base: &Base<'a>, parent: &'a El) -> Vec<Paragraph> {
        let text = Reader::new(self.styles, self.fields, &mut self.around, base).read(parent);
        let hidden = std::mem::take(&mut self.around.hidden);
        self.only_text(hidden);
        text
    }

    /// Where an object stands that has a box.
    fn place(&self, object: &El) -> Place {
        self.place_of(object, (0.0, 0.0))
    }

    /// `own` is the size of a picture or a chart itself. It counts if the file
    /// leaves out a side, so that nothing changes its form.
    fn place_of(&self, object: &El, own: (f64, f64)) -> Place {
        let get = |name: &str| object.attr(name).and_then(length);
        let (width, height) = (get("svg:width"), get("svg:height"));
        let ratio = |side: f64, other: f64| if side > 0.0 { other / side } else { 0.0 };
        let mut width = match (width, height) {
            (Some(width), _) => width.abs(),
            (None, Some(height)) => height.abs() * ratio(own.1, own.0),
            (None, None) => own.0,
        };
        let mut height = height.map_or(width * ratio(own.0, own.1), f64::abs);
        let mut x = get("svg:x").unwrap_or(0.0);
        let mut y = get("svg:y").unwrap_or(0.0);
        if let (Some(middle_x), Some(middle_y)) = (get("svg:cx"), get("svg:cy")) {
            let radius = get("svg:r").unwrap_or(0.0);
            let (across, down) = (get("svg:rx"), get("svg:ry"));
            let (across, down) = (across.unwrap_or(radius), down.unwrap_or(radius));
            (width, height) = (across * 2.0, down * 2.0);
            (x, y) = (middle_x - across, middle_y - down);
        }
        let plain = Rect::new(x, y, x + width, y + height);
        let Some(steps) = object.attr("draw:transform") else {
            return Place {
                rect: plain,
                turn: 0.0,
                bent: None,
            };
        };
        let steps = transform(steps) * Affine::translate((x, y));
        if let Some((rect, turn)) = turned(steps, width, height) {
            return Place {
                rect,
                turn,
                bent: None,
            };
        }
        let rect = steps.transform_rect_bbox(Rect::new(0.0, 0.0, width, height));
        if !rect.is_finite() {
            return Place {
                rect: plain,
                turn: 0.0,
                bent: None,
            };
        }
        Place {
            rect,
            turn: 0.0,
            bent: Some(Affine::translate(-rect.origin().to_vec2()) * steps),
        }
    }

    /// Fill, line and shadow, and what the ends of the line look like.
    fn painted(&mut self, layers: &Layers<'a>, size: (f64, f64)) -> (Shape, Option<Stroke>) {
        let paint = self.paint();
        // A color is enough for LibreOffice.
        let get = |name: &str| {
            let color = match name {
                "draw:fill" => "draw:fill-color",
                "draw:stroke" => "svg:stroke-color",
                _ => return layers.graphic(name),
            };
            let kind = layers.graphic(name);
            kind.or_else(|| layers.graphic(color).map(|_| "solid"))
        };
        let store = &mut *self.around.store;
        let fill = paint.fill(&get, &mut |image| store.picture_or_line(image), size);
        let stroke = paint.stroke(&get);
        let shape = Shape {
            id: store.id(),
            fill: Some(fill.unwrap_or(Fill::None)),
            line: stroke.as_ref().map(|stroke| stroke.line.clone()),
            effects: effects(&get),
            ..Shape::default()
        };
        (shape, stroke)
    }

    /// Puts an outline on the page, in points from the corner of its box, and
    /// the text of the object into it.
    fn add(&mut self, object: &'a El, place: &Place, mut outline: Outline) {
        let layers = self.look(object);
        let (width, height) = (place.rect.width(), place.rect.height());
        let (mut shape, _) = self.painted(&layers, (width, height));
        if let Some(bent) = place.bent {
            for path in &mut outline.paths {
                let mut moved = svg(&path.d);
                moved.apply_affine(bent);
                let (fill, stroke) = (path.fill, path.stroke);
                *path = custom(&moved, width, height);
                (path.fill, path.stroke) = (fill, stroke);
            }
            outline.text = outline.text.map(|text| bent.transform_rect_bbox(text));
        }
        let paragraphs = self.paragraphs(object, &layers, shape.fill.as_ref(), object);
        shape.xfrm = Some(xfrm(place.rect, place.turn));
        shape.geom = Geom::Custom {
            paths: outline.paths,
        };
        self.named(object, &mut shape);
        self.shapes.push(shape);
        self.text(object, &layers, place, outline.text, paragraphs);
    }

    /// The text of an object in a box of its own. A shape has no other place
    /// for it than all of its box.
    fn text(
        &mut self,
        object: &El,
        layers: &Layers<'a>,
        place: &Place,
        area: Option<Rect>,
        paragraphs: Vec<Paragraph>,
    ) {
        if paragraphs.iter().all(|paragraph| paragraph.runs.is_empty()) {
            return;
        }
        let area = area.unwrap_or(Rect::new(0.0, 0.0, place.rect.width(), place.rect.height()));
        let middle = Vec2::new(place.rect.width(), place.rect.height()) / 2.0;
        let turn = Affine::rotate(place.turn.to_radians());
        let center = place.rect.center() + (turn * (area.center() - middle)).to_vec2();
        let rect = Rect::from_center_size(center, area.size());
        let is_custom = object.name == "draw:custom-shape";
        let kind = if is_custom {
            Kind::CustomShape
        } else {
            Kind::Plain
        };
        let mut body = body(layers, paragraphs, kind);
        let geometry = object.child("draw:enhanced-geometry");
        let angle = geometry.and_then(|it| number(it.attr("draw:text-rotate-angle")?));
        if let Some(angle) = angle.filter(|angle| *angle != 0.0) {
            body.body.rot = Some(-angle.rem_euclid(360.0));
        }
        let id = self.around.store.id();
        self.keep_side(id, layers);
        self.shapes.push(Shape {
            id,
            xfrm: Some(xfrm(rect, place.turn)),
            geom: Geom::preset("rect"),
            fill: Some(Fill::None),
            line: Some(deckcraft_model::Line::none()),
            text: Some(body),
            text_box: true,
            ..Shape::default()
        });
    }

    fn named(&self, object: &El, shape: &mut Shape) {
        let text = |name: &str| object.child(name).map(El::deep_text);
        shape.name = object.attr("draw:name").unwrap_or_default().to_owned();
        shape.title = text("svg:title").unwrap_or_default();
        shape.descr = text("svg:desc").unwrap_or_default();
    }

    fn frame(&mut self, frame: &'a El) {
        let place = self.place(frame);
        if let Some(text) = frame.child("draw:text-box") {
            return self.text_box(frame, text, place);
        }
        if let Some(table) = frame.child("table:table") {
            let layers = self.look(frame);
            let base = self.base(frame, &layers, None);
            let table = self.table(table, &base, (place.rect.width(), place.rect.height()));
            let id = self.around.store.id();
            let mut shape = Shape {
                id,
                xfrm: Some(xfrm(place.rect, 0.0)),
                kind: ShapeKind::Table(table),
                effects: effects(&|name| layers.graphic(name)),
                ..Shape::default()
            };
            self.named(frame, &mut shape);
            self.shapes.push(shape);
            return;
        }
        for object in frame.elements() {
            if object.name == "draw:object" && self.object(frame, object) {
                return;
            }
        }
        // Different forms of the same picture, the best one first.
        let images: Vec<_> = frame.children("draw:image").collect();
        let found = images.iter().find_map(|image| {
            let picture = self.around.store.picture(image)?;
            Some((*image, picture))
        });
        let other = frame.elements().find(|element| {
            let name = element.name.as_str();
            name.starts_with("draw:object")
                || matches!(name, "draw:plugin" | "draw:applet" | "draw:floating-frame")
        });
        if let Some(object) = other {
            let is_document = object.name.starts_with("draw:object");
            if found.is_none() {
                self.around.store.lost.objects += 1;
                if !is_document || !self.document(object, &place) {
                    self.words_of(object);
                }
            } else if is_document {
                self.words_of(object);
            }
        }
        let Some((image, mut picture)) = found else {
            if other.is_none()
                && let Some(image) = images.first()
            {
                self.around.store.lose_picture(image);
            }
            return;
        };
        let place = self.place_of(frame, (picture.width, picture.height));
        let layers = self.look(frame);
        let get = |name: &str| layers.graphic(name);
        let (mut shape, _) = self.painted(&layers, (place.rect.width(), place.rect.height()));
        if other.is_some() {
            // LibreOffice gives an inserted object neither a ground nor a frame.
            shape.fill = Some(Fill::None);
            shape.line = Some(deckcraft_model::Line::none());
        }
        // A color alone is not enough for a picture.
        if get("draw:fill").is_none() {
            shape.fill = Some(Fill::None);
        }
        if get("draw:stroke").is_none() {
            shape.line = Some(deckcraft_model::Line::none());
        }
        shape.xfrm = Some(xfrm(place.rect, place.turn));
        shape.geom = Geom::preset("rect");
        if let Some(mirror) = get("style:mirror")
            && let Some(xfrm) = &mut shape.xfrm
        {
            xfrm.flip_h = mirror.contains("horizontal");
            xfrm.flip_v = mirror.contains("vertical");
        }
        let clip = get("fo:clip").and_then(|clip| {
            let sides = clip.strip_prefix("rect(")?.strip_suffix(')')?;
            let sides = sides.split([',', ' ']).filter(|side| !side.is_empty());
            let sides: Vec<_> = sides.map(|side| length(side).unwrap_or(0.0)).collect();
            let &[top, right, bottom, left] = sides.as_slice() else {
                return None;
            };
            let (across, down) = (picture.width.max(1e-3), picture.height.max(1e-3));
            Some([left / across, top / down, right / across, bottom / down])
        });
        let clip =
            clip.filter(|[left, top, right, bottom]| left + right < 1.0 && top + bottom < 1.0);
        let mut crop = clip.unwrap_or_default();
        if let Some(bent) = place.bent {
            let (width, height) = self.size(frame, &place);
            let mut outline = Rect::new(0.0, 0.0, width, height).to_path(0.01);
            outline.apply_affine(bent);
            let (across, down) = (place.rect.width(), place.rect.height());
            shape.geom = Geom::Custom {
                paths: vec![custom(&outline, across, down)],
            };
            let mut own = bent * Affine::scale_non_uniform(width, height);
            if let Some(xfrm) = &mut shape.xfrm {
                // The picture has it before it is bent, and not the shape.
                if std::mem::take(&mut xfrm.flip_h) {
                    own *= Affine::new([-1.0, 0.0, 0.0, 1.0, 1.0, 0.0]);
                }
                if std::mem::take(&mut xfrm.flip_v) {
                    own *= Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, 1.0]);
                }
            }
            match self.around.store.bend(&picture, own, (across, down), crop) {
                Some(bent) => (picture, crop) = (bent, [0.0; 4]),
                None => self.around.store.lost.objects += 1,
            }
        }
        let has_colors = ["draw:red", "draw:green", "draw:blue"]
            .iter()
            .any(|name| get(name).and_then(percent).is_some_and(|part| part != 0.0));
        let gamma = get("draw:gamma").and_then(percent).unwrap_or(1.0);
        if has_colors || (gamma - 1.0).abs() > 1e-3 {
            // DeckCraft cannot change them.
            self.around.store.lost.objects += 1;
        }
        let opacity = get("draw:image-opacity").or(get("draw:opacity"));
        let opacity = opacity.and_then(percent).filter(|opacity| *opacity < 1.0);
        shape.kind = ShapeKind::Picture {
            fill: PictureFill {
                media: picture.media,
                crop,
                mode: PictureMode::default(),
                alpha: opacity.map(|opacity| opacity.max(0.0)),
                adjust: adjusted(&get),
                upright: false,
                artistic: None,
            },
        };
        self.named(frame, &mut shape);
        self.shapes.push(shape);
        let paragraphs = self.paragraphs(frame, &layers, None, image);
        self.text(frame, &layers, &place, None, paragraphs);
    }

    fn text_box(&mut self, frame: &'a El, text: &'a El, mut place: Place) {
        let layers = self.look(frame);
        let least = |name: &str| text.attr(name).and_then(length).unwrap_or(0.0);
        let get = |name: &str| layers.graphic(name).and_then(length).unwrap_or(0.0);
        let width = least("fo:min-width").max(get("fo:min-width"));
        let height = least("fo:min-height").max(get("fo:min-height"));
        // A box that grows with its text has only its least size in the file.
        if place.rect.width() <= 0.0 {
            place.rect.x1 = place.rect.x0 + width;
        }
        if place.rect.height() <= 0.0 {
            place.rect.y1 = place.rect.y0 + height;
        }
        let (mut shape, _) = self.painted(&layers, (place.rect.width(), place.rect.height()));
        shape.xfrm = Some(xfrm(place.rect, place.turn));
        shape.geom = match text.attr("draw:corner-radius").and_then(length) {
            Some(radius) if radius > 0.0 => rounded(&place, radius),
            _ => Geom::preset("rect"),
        };
        shape.text_box = true;
        let paragraphs = self.paragraphs(frame, &layers, shape.fill.as_ref(), text);
        shape.text = Some(body(&layers, paragraphs, Kind::Frame));
        if frame.attr("presentation:class") == Some("title") {
            shape.ph = Some(deckcraft_model::Placeholder {
                kind: deckcraft_model::PhType::Title,
                ..Default::default()
            });
        }
        self.named(frame, &mut shape);
        self.keep_side(shape.id, &layers);
        self.shapes.push(shape);
    }

    fn keep_side(&mut self, id: ShapeId, layers: &Layers<'_>) {
        let side = match layers.graphic("draw:textarea-horizontal-align") {
            _ if is_stretched(layers) => Across::Stretched,
            Some("center") => return,
            Some("left") => Across::Left,
            Some("right") => Across::Right,
            _ => Across::All,
        };
        self.around.store.sides.insert(id, side);
    }

    fn custom_shape(&mut self, object: &'a El) {
        let place = self.place(object);
        let (width, height) = self.size(object, &place);
        let own = object.child("draw:enhanced-geometry");
        let is_on = |name: &str| own.and_then(|own| own.attr(name)) == Some("true");
        let is_bent = is_on("draw:text-path");
        let kind = own.and_then(|own| own.attr("draw:type"));
        let form = FORMS
            .iter()
            .find(|(name, _)| kind == Some(name))
            .map(|(_, form)| *form);
        if is_on("draw:extrusion") || is_bent && form.is_none() {
            // The page has only the front, or a text without its form.
            self.around.store.lost.objects += 1;
        }
        if is_bent && self.bent_text(object, &place, form.unwrap_or("textPlain")) {
            return;
        }
        let own = own.and_then(|geometry| outline(geometry, width, height));
        self.around.store.lost.is_cut |= own.as_ref().is_some_and(|own| own.is_cut);
        let own = own.unwrap_or_else(|| {
            // Only the text and a box for it are left.
            self.around.store.lost.objects += u64::from(kind != Some("rectangle"));
            boxed(width, height, 0.0)
        });
        self.add(object, &place, own);
    }

    /// A text that is bent into a form, which LibreOffice calls Fontwork. The
    /// outline of the shape only says how, and its look is that of the letters.
    /// False without a text.
    fn bent_text(&mut self, object: &'a El, place: &Place, form: &str) -> bool {
        let layers = self.look(object);
        let size = (place.rect.width(), place.rect.height());
        let (shape, _) = self.painted(&layers, size);
        let mut paragraphs = self.paragraphs(object, &layers, None, object);
        if paragraphs.iter().all(|paragraph| paragraph.runs.is_empty()) {
            return false;
        }
        for run in paragraphs
            .iter_mut()
            .flat_map(|paragraph| &mut paragraph.runs)
        {
            run.props.fill.clone_from(&shape.fill);
            run.props.outline.clone_from(&shape.line);
        }
        let mut text = body(&layers, paragraphs, Kind::Plain);
        text.body.wrap = Some(false);
        text.body.autofit = Some(AutoFit::None);
        text.body.warp = Some(form.to_owned());
        let mut shape = Shape {
            xfrm: Some(xfrm(place.rect, place.turn)),
            geom: Geom::preset("rect"),
            fill: Some(Fill::None),
            line: Some(deckcraft_model::Line::none()),
            text: Some(text),
            text_box: true,
            ..shape
        };
        self.named(object, &mut shape);
        self.shapes.push(shape);
        true
    }

    /// The size before a transformation.
    fn size(&self, object: &El, place: &Place) -> (f64, f64) {
        let get = |name: &str| object.attr(name).and_then(length).map(f64::abs);
        let (width, height) = (get("svg:width"), get("svg:height"));
        (
            width.unwrap_or(place.rect.width()),
            height.unwrap_or(place.rect.height()),
        )
    }

    fn rect(&mut self, object: &'a El) {
        let place = self.place(object);
        let (width, height) = self.size(object, &place);
        let radius = ["draw:corner-radius", "svg:rx", "svg:ry"];
        let radius = radius.iter().find_map(|name| length(object.attr(name)?));
        let mut outline = boxed(width, height, radius.unwrap_or(0.0));
        if object.name == "draw:caption" {
            let get = |name: &str| object.attr(name).and_then(length);
            let (x, y) = (get("draw:caption-point-x"), get("draw:caption-point-y"));
            if let (Some(x), Some(y)) = (x, y) {
                let to = Point::new(x, y);
                // From the nearest side of the box to the point.
                let from = Point::new(
                    if x < 0.0 {
                        0.0
                    } else if x > width {
                        width
                    } else {
                        width / 2.0
                    },
                    if y < 0.0 {
                        0.0
                    } else if y > height {
                        height
                    } else {
                        height / 2.0
                    },
                );
                let from = if x < 0.0 || x > width {
                    Point::new(from.x, height / 2.0)
                } else {
                    from
                };
                let mut line = BezPath::new();
                line.move_to(from);
                line.line_to(to);
                let mut line = custom(&line, width, height);
                line.fill = deckcraft_geom::preset::FillMode::None;
                outline.paths.push(line);
            }
        }
        self.add(object, &place, outline);
    }

    fn ellipse(&mut self, object: &'a El) {
        let place = self.place(object);
        let (mut width, mut height) = self.size(object, &place);
        if width <= 0.0 || height <= 0.0 {
            (width, height) = (place.rect.width(), place.rect.height());
        }
        let radii = Vec2::new(width / 2.0, height / 2.0);
        let middle = radii.to_point();
        let kind = object.attr("draw:kind").unwrap_or("full");
        // To the left, from the middle of the right side.
        let angle = |name: &str| object.attr(name).and_then(craft_odf::units::angle_deg);
        let start = angle("draw:start-angle").unwrap_or(0.0);
        let end = angle("draw:end-angle").unwrap_or(360.0);
        let turn = (end - start).rem_euclid(360.0);
        let turn = if kind == "full" || turn == 0.0 {
            360.0
        } else {
            turn
        };
        let arc = Arc::new(middle, radii, -start.to_radians(), -turn.to_radians(), 0.0);
        let mut path = arc.to_path(0.01);
        match kind {
            "arc" => {}
            "section" => {
                path.line_to(middle);
                path.close_path();
            }
            _ => path.close_path(),
        }
        if kind == "arc" {
            // An open path can have arrows, as a line has.
            let place = Affine::translate(place.rect.origin().to_vec2())
                * place.bent.unwrap_or(Affine::IDENTITY);
            return self.open(object, place * path);
        }
        let outline = Outline {
            paths: vec![custom(&path, width, height)],
            text: None,
            is_cut: false,
        };
        self.add(object, &place, outline);
    }

    fn path(&mut self, object: &'a El) {
        let place = self.place(object);
        let (width, height) = self.size(object, &place);
        let points = object.attr("draw:points");
        let mut path = match object.name.as_str() {
            "draw:polyline" => points.map(|points| polygon(points, false)),
            "draw:polygon" => points.map(|points| polygon(points, true)),
            "draw:regular-polygon" => {
                let corners = object.attr("draw:corners").and_then(|it| it.parse().ok());
                let is_star = object.attr("draw:concave") == Some("true");
                let sharpness = object.attr("draw:sharpness").and_then(percent);
                let sharpness = is_star.then_some(sharpness.unwrap_or(0.5));
                let mut path = regular(corners.unwrap_or(5), sharpness);
                path.apply_affine(Affine::scale_non_uniform(width, height));
                Some(path)
            }
            _ => object.attr("svg:d").map(svg),
        }
        .unwrap_or_default();
        let Some(own) = bounds(&path) else {
            self.around.store.lost.objects += 1;
            let lines = object.descendants().filter(|it| it.name == "text:p");
            return self.only_text(lines.map(El::deep_text).collect());
        };
        if object.name != "draw:regular-polygon" {
            let view = view_box(object).unwrap_or(own);
            path.apply_affine(fit(view, width, height));
        }
        if !is_closed(&path) {
            let turn = Affine::rotate_about(place.turn.to_radians(), place.rect.center());
            let origin = Affine::translate(place.rect.origin().to_vec2());
            let moved = match place.bent {
                Some(bent) => origin * bent,
                None => turn * origin,
            };
            return self.open(object, moved * path);
        }
        let outline = Outline {
            paths: vec![custom(&path, width, height)],
            text: None,
            is_cut: false,
        };
        self.add(object, &place, outline);
    }

    /// A line, a connection or a measured distance, from one point to another.
    fn line(&mut self, object: &'a El) {
        let get = |name: &str| object.attr(name).and_then(length).unwrap_or(0.0);
        // A connector can name only the two shapes at its ends.
        let has_place = ["svg:x1", "svg:x2", "svg:y1", "svg:y2"].map(|name| object.attr(name));
        self.around.store.lost.objects += u64::from(has_place.iter().all(Option::is_none));
        let from = Point::new(get("svg:x1"), get("svg:y1"));
        let to = Point::new(get("svg:x2"), get("svg:y2"));
        let mut path = BezPath::new();
        path.move_to(from);
        let kind = object.attr("draw:type").unwrap_or("standard");
        if object.name == "draw:measure" {
            let layers = self.look(object);
            let distance = layers.graphic("draw:line-distance").and_then(length);
            let away = Vec2::new((to - from).y, -(to - from).x);
            let away = if away.hypot() > 0.0 {
                away.normalize()
            } else {
                away
            };
            let away = away * distance.unwrap_or(0.0);
            path = BezPath::new();
            path.move_to(from + away);
            path.line_to(to + away);
            self.guides(&layers, &[(from, from + away), (to, to + away)]);
        } else if object.name != "draw:connector" || kind == "line" {
            path.line_to(to);
        } else if let Some(way) = object
            .attr("svg:d")
            .and_then(|way| connection(way, from, to))
        {
            path = way;
        } else {
            let middle = from.midpoint(to);
            let (first, last) = (Point::new(middle.x, from.y), Point::new(middle.x, to.y));
            if kind == "curve" {
                path.quad_to(first, middle);
                path.quad_to(last, to);
            } else {
                path.line_to(first);
                path.line_to(last);
                path.line_to(to);
            }
        }
        if let Some(steps) = object.attr("draw:transform") {
            path.apply_affine(transform(steps));
        }
        self.open(object, path);
    }

    /// The lines from a measured object to the line with the measure.
    fn guides(&mut self, layers: &Layers<'a>, lines: &[(Point, Point)]) {
        for (from, to) in lines {
            let mut path = BezPath::new();
            path.move_to(*from);
            path.line_to(*to);
            if (*to - *from).hypot() > 0.0 {
                let (mut shape, _) = self.painted(layers, (1.0, 1.0));
                shape.fill = Some(Fill::None);
                stand(&mut shape, &path);
                self.shapes.push(shape);
            }
        }
    }

    /// An open path on the page, with arrows and with the text in its middle.
    fn open(&mut self, object: &'a El, path: BezPath) {
        let Some(area) = bounds(&path) else {
            return;
        };
        let layers = self.look(object);
        let (mut shape, stroke) = self.painted(&layers, (area.width(), area.height()));
        shape.fill = Some(Fill::None);
        let mut drawn = path;
        if let Some(stroke) = stroke {
            let ends;
            (drawn, ends) = with_ends(&drawn, stroke.start, stroke.end);
            if let Some(area) = bounds(&ends) {
                let id = self.around.store.id();
                let mut arrows = Shape {
                    id,
                    fill: Some(Fill::solid(stroke.color)),
                    line: Some(deckcraft_model::Line::none()),
                    ..Shape::default()
                };
                let moved = Affine::translate(-area.origin().to_vec2()) * ends;
                arrows.xfrm = Some(xfrm(area, 0.0));
                arrows.geom = Geom::Custom {
                    paths: vec![custom(&moved, area.width(), area.height())],
                };
                self.shapes.push(arrows);
            }
        }
        stand(&mut shape, &drawn);
        self.named(object, &mut shape);
        self.shapes.push(shape);
        let mut paragraphs = self.paragraphs(object, &layers, None, object);
        for paragraph in &mut paragraphs {
            if paragraph.props.align == Some(Align::Left) {
                paragraph.props.align = Some(Align::Center);
            }
        }
        // The text stands on the middle of the line, and can be wider.
        let place = Place {
            rect: area,
            turn: 0.0,
            bent: None,
        };
        let before = self.shapes.len();
        self.text(object, &layers, &place, None, paragraphs);
        for shape in &mut self.shapes[before..] {
            if let Some(text) = &mut shape.text {
                text.body.anchor = Some(Anchor::Middle);
                text.body.anchor_ctr = Some(true);
                text.body.wrap = Some(false);
                text.body.autofit = Some(AutoFit::None);
            }
        }
    }

    /// A drawn form of an inserted object. False if only its picture can show it.
    fn object(&mut self, frame: &'a El, object: &'a El) -> bool {
        let place = self.place(frame);
        let Some(content) = self.inside(object, "content.xml") else {
            return false;
        };
        let part = crate::xml::read(&content);
        if let Some(root) = &part.root
            && root.child("office:body").is_some()
        {
            let common = self.inside(object, "styles.xml");
            let common = common.and_then(|common| crate::xml::read(&common).root);
            let chart = crate::chart::chart(
                root,
                common.as_ref(),
                self.around.setup.has_tenths,
                &|_, _| None,
            );
            let Some(drawn) = chart else {
                return false;
            };
            self.around.store.lost.is_cut |= !part.is_whole || drawn.is_cut;
            self.around.store.lost.objects += u64::from(drawn.is_simpler);
            let place = self.place_of(frame, drawn.size);
            let id = self.around.store.id();
            let mut shape = Shape {
                id,
                xfrm: Some(xfrm(place.rect, place.turn)),
                kind: ShapeKind::Chart(Box::new(drawn.chart)),
                ..Shape::default()
            };
            self.named(frame, &mut shape);
            self.shapes.push(shape);
            self.only_text(drawn.others);
            return true;
        }
        let Some(line) = crate::equation::line(&content) else {
            return false;
        };
        self.around.store.lost.equations += 1;
        let layers = self.look(frame);
        let mut paragraph = plain(line);
        paragraph.props.align = Some(Align::Center);
        let id = self.around.store.id();
        let mut body = TextBody {
            paragraphs: vec![paragraph],
            ..TextBody::default()
        };
        body.body.wrap = Some(false);
        body.body.anchor = Some(Anchor::Middle);
        body.body.anchor_ctr = Some(true);
        self.shapes.push(Shape {
            id,
            xfrm: Some(xfrm(place.rect, place.turn)),
            geom: Geom::preset("rect"),
            fill: layers.graphic("draw:fill").is_none().then_some(Fill::None),
            line: Some(deckcraft_model::Line::none()),
            text: Some(body),
            text_box: true,
            ..Shape::default()
        });
        true
    }

    /// A part of an inserted object.
    pub fn inside(&mut self, object: &El, part: &str) -> Option<Vec<u8>> {
        let name = object.attr("xlink:href").and_then(crate::store::local)?;
        let name = name.trim_end_matches('/');
        self.around.store.part(&format!("{name}/{part}"))
    }

    /// The text of an inserted document. Its picture shows only a part of it.
    fn words_of(&mut self, object: &El) {
        let root = self.inside(object, "content.xml").and_then(|content| {
            let part = crate::xml::read(&content);
            self.around.store.lost.is_cut |= !part.is_whole;
            part.root
        });
        // An object can also stand inside of the element.
        let lines = root.as_ref().unwrap_or(object).descendants();
        let lines = lines.filter(|it| matches!(it.name.as_str(), "text:p" | "text:h"));
        self.only_text(lines.map(El::deep_text).collect());
    }
}

fn plain(line: String) -> Paragraph {
    Paragraph {
        runs: vec![Run::new(line)],
        ..Paragraph::default()
    }
}

pub fn xfrm(rect: Rect, turn: f64) -> Xfrm {
    Xfrm {
        rot: turn,
        ..Xfrm::new(rect.x0, rect.y0, rect.width(), rect.height())
    }
}

/// Gives a shape the outline of a path that stands on the page.
fn stand(shape: &mut Shape, path: &BezPath) {
    let area = bounds(path).unwrap_or_default();
    let moved = Affine::translate(-area.origin().to_vec2()) * path.clone();
    let mut line = custom(&moved, area.width(), area.height());
    line.fill = deckcraft_geom::preset::FillMode::None;
    shape.xfrm = Some(xfrm(area, 0.0));
    shape.geom = Geom::Custom { paths: vec![line] };
}

fn boxed(width: f64, height: f64, radius: f64) -> Outline {
    let all = Rect::new(0.0, 0.0, width, height);
    let radius = radius.clamp(0.0, width.min(height) / 2.0);
    let path = if radius > 0.0 {
        RoundedRect::from_rect(all, radius).to_path(0.01)
    } else {
        all.to_path(0.01)
    };
    Outline {
        paths: vec![custom(&path, width, height)],
        text: None,
        is_cut: false,
    }
}

fn rounded(place: &Place, radius: f64) -> Geom {
    let outline = boxed(place.rect.width(), place.rect.height(), radius);
    Geom::Custom {
        paths: outline.paths,
    }
}

/// The way of a connection, in hundredths of a millimeter. Old files have it in
/// other units, and then it does not end where the connection does.
fn connection(way: &str, from: Point, to: Point) -> Option<BezPath> {
    let mut path = svg(way);
    let start = path.elements().first()?.end_point()?;
    path.apply_affine(
        Affine::translate(from.to_vec2())
            * Affine::scale(HUNDREDTH)
            * Affine::translate(-start.to_vec2()),
    );
    let end = path.elements().last()?.end_point()?;
    ((end - to).hypot() < 3.0).then_some(path)
}

fn adjusted<'a>(get: &dyn Fn(&str) -> Option<&'a str>) -> PictureAdjust {
    let part = |name: &str| get(name).and_then(percent).unwrap_or(0.0).clamp(-1.0, 1.0);
    let mut adjust = PictureAdjust {
        brightness: part("draw:luminance"),
        contrast: part("draw:contrast"),
        ..PictureAdjust::default()
    };
    match get("draw:color-mode") {
        Some("greyscale") => adjust.grayscale = true,
        Some("mono") => adjust.bilevel = Some(0.5),
        Some("watermark") => {
            adjust.brightness = (adjust.brightness + 0.5).min(1.0);
            adjust.contrast = (adjust.contrast - 0.7).max(-1.0);
        }
        _ => {}
    }
    adjust
}

/// Whether the text fills its box, and does not only get smaller to fit.
fn is_stretched(layers: &Layers<'_>) -> bool {
    layers.graphic("draw:fit-to-size") == Some("true")
        && layers.graphic("style:shrink-to-fit") != Some("true")
}

/// LibreOffice ends the lines of a text at the side of its box, or only where the
/// text says so. That is not the same for each kind of object.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Frame,
    CustomShape,
    /// Rectangles, circles, lines and so on.
    Plain,
}

/// The box of a text, with the words in it.
fn body(layers: &Layers<'_>, paragraphs: Vec<Paragraph>, kind: Kind) -> TextBody {
    let get = |name: &str| layers.graphic(name);
    let side = |side: &str, usual: f64| {
        let space = layers.side(GRAPHIC, "fo:padding", side).and_then(length);
        Some(space.unwrap_or(usual).max(0.0))
    };
    let across = get("draw:textarea-horizontal-align").unwrap_or("justify");
    let is_line = get("fo:wrap-option") == Some("no-wrap");
    let is_wide = get("draw:auto-grow-width") == Some("true")
        && (kind == Kind::Frame || kind == Kind::CustomShape && is_line);
    let can_grow = get("draw:auto-grow-height") != Some("false");
    let is_smaller = get("style:shrink-to-fit") == Some("true")
        || get("draw:fit-to-size") == Some("shrink-to-fit");
    let is_smaller = is_smaller && (kind == Kind::Plain || !can_grow);
    let has_lines = match kind {
        Kind::Frame => !is_wide,
        Kind::CustomShape => is_smaller || !is_line,
        Kind::Plain => is_smaller,
    };
    let direction = get("loext:writing-mode").or(get("style:writing-mode"));
    let direction =
        direction.or_else(|| layers.get("style:paragraph-properties", "style:writing-mode"));
    let columns = layers
        .groups(GRAPHIC)
        .rev()
        .find_map(|group| group.child("style:columns"));
    let count = columns.and_then(|it| it.attr("fo:column-count")?.parse().ok());
    let shrink = AutoFit::Shrink {
        font_scale: Some(1.0),
        line_reduction: 0.0,
    };
    TextBody {
        body: BodyProps {
            inset_l: side("left", BESIDE),
            inset_t: side("top", ABOVE),
            inset_r: side("right", BESIDE),
            inset_b: side("bottom", ABOVE),
            anchor: Some(match get("draw:textarea-vertical-align") {
                Some("middle") => Anchor::Middle,
                Some("bottom") => Anchor::Bottom,
                _ => Anchor::Top,
            }),
            anchor_ctr: Some(across == "center" || is_wide && across == "justify"),
            wrap: Some(has_lines),
            autofit: Some(match get("draw:fit-to-size") {
                _ if is_smaller => shrink,
                Some("true" | "all" | "proportional") => shrink,
                _ if can_grow => AutoFit::Shape,
                _ => AutoFit::None,
            }),
            vert: Some(match direction {
                Some("tb-rl" | "tb") => TextDir::EaVertical,
                Some("tb-rl90") => TextDir::Vertical,
                Some("bt-lr") => TextDir::Vertical270,
                Some("tb-lr") => TextDir::MongolianVertical,
                _ => TextDir::Horizontal,
            }),
            columns: count.filter(|count| (2..=16).contains(count)),
            col_spacing: columns.and_then(|it| length(it.attr("fo:column-gap")?)),
            ..BodyProps::default()
        },
        paragraphs,
        ..TextBody::default()
    }
}

/// The names of layers that nobody prints.
pub fn hidden_layers(part: Option<&El>) -> HashSet<&str> {
    let layers = part.and_then(|part| part.child("office:master-styles")?.child("draw:layer-set"));
    let layers = layers
        .into_iter()
        .flat_map(|layers| layers.children("draw:layer"));
    let layers = layers.filter(|layer| {
        matches!(
            layer.attr("draw:display"),
            Some("none" | "screen" | "printer")
        )
    });
    layers.filter_map(|layer| layer.attr("draw:name")).collect()
}
