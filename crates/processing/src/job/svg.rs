//! Checks a drawing in the format SVG. A browser runs scripts in such a file and
//! loads what it names, so only elements and attributes are allowed that draw.
//! An element can refer to another one of the same file, and a browser draws that
//! one again each time. So the limit for the size counts all copies.
//!
//! The file is refused and not repaired: a program that takes parts out of a
//! drawing has to understand it exactly as each browser does.

use std::collections::HashMap;
use std::ops::Range;

use quick_xml::events::attributes::Attributes;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::picture_file::unreadable;
use crate::child::plain;
use crate::error::{Error, FileError, Result};

/// A drawing with more bytes is no logo. The copies count too, because ten levels
/// with ten copies each would draw ten thousand million times, and stop every
/// browser.
const LARGEST: usize = 1 << 20;

/// Each element can have the color of a gradient without a reference of its own,
/// and a browser computes it again each time. So this is the limit for the size of
/// the drawing times the size of its largest gradient.
const MOST_WITH_GRADIENT: usize = 1000 * LARGEST;

/// So many references can lead from one element to the next one.
const LONGEST_CHAIN: usize = 5;

/// More levels are no drawing by a person or a program.
const DEEPEST: usize = 100;

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";

/// Without `script`, `foreignObject`, `a`, the animations and the filters. A
/// `pattern` or a `marker` is drawn many times for one reference, and an `image`
/// can have very many pixels in a few bytes.
const ELEMENTS: &[&str] = &[
    "circle",
    "clipPath",
    "defs",
    "desc",
    "ellipse",
    "g",
    "line",
    "linearGradient",
    "mask",
    "metadata",
    "path",
    "polygon",
    "polyline",
    "radialGradient",
    "rect",
    "stop",
    "style",
    "svg",
    "switch",
    "symbol",
    "text",
    "textPath",
    "title",
    "tspan",
    "use",
];

const ATTRIBUTES: &[&str] = &[
    "alignment-baseline",
    "baseProfile",
    "baseline-shift",
    "class",
    "clip",
    "clip-path",
    "clip-rule",
    "clipPathUnits",
    "color",
    "color-interpolation",
    "color-rendering",
    "cx",
    "cy",
    "d",
    "direction",
    "display",
    "dominant-baseline",
    "dx",
    "dy",
    "enable-background",
    "fill",
    "fill-opacity",
    "fill-rule",
    "font-family",
    "font-size",
    "font-size-adjust",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "fr",
    "fx",
    "fy",
    "gradientTransform",
    "gradientUnits",
    "height",
    "href",
    "id",
    "image-rendering",
    "kerning",
    "lang",
    "lengthAdjust",
    "letter-spacing",
    "marker-end",
    "marker-mid",
    "marker-start",
    "mask",
    "mask-type",
    "maskContentUnits",
    "maskUnits",
    "method",
    "mix-blend-mode",
    "offset",
    "opacity",
    "orient",
    "overflow",
    "paint-order",
    "pathLength",
    "points",
    "preserveAspectRatio",
    "r",
    "refX",
    "refY",
    "requiredFeatures",
    "role",
    "rotate",
    "rx",
    "ry",
    "shape-rendering",
    "side",
    "spacing",
    "spreadMethod",
    "startOffset",
    "stop-color",
    "stop-opacity",
    "stroke",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke-width",
    "style",
    "systemLanguage",
    "text-anchor",
    "text-decoration",
    "text-rendering",
    "textLength",
    "transform",
    "transform-origin",
    "type",
    "unicode-bidi",
    "vector-effect",
    "version",
    "viewBox",
    "visibility",
    "width",
    "word-spacing",
    "writing-mode",
    "x",
    "x1",
    "x2",
    "xlink:href",
    "xlink:title",
    "xlink:type",
    "xml:lang",
    "xml:space",
    "y",
    "y1",
    "y2",
];

/// Whether the file can be a drawing in the format SVG.
pub fn is_xml(data: &[u8]) -> bool {
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    data.trim_ascii_start().starts_with(b"<")
}

pub fn check(data: &[u8]) -> Result<()> {
    if data.len() > LARGEST {
        return Err(refused(format!("it has more than {LARGEST} bytes")));
    }
    // Another encoding could hide something from this check.
    let text = std::str::from_utf8(data).map_err(|_| refused("it is not a text in UTF-8"))?;
    if text.contains(|c: char| c.is_control() && !"\t\n\r".contains(c)) {
        return Err(refused("it has a control character"));
    }
    let mut reader = Reader::from_str(text);
    let config = reader.config_mut();
    config.enable_all_checks(true);
    config.expand_empty_elements = true;
    let mut drawing = Drawing::default();
    loop {
        let start = position(&reader);
        match reader.read_event().map_err(unreadable)? {
            Event::Eof => return drawing.end(data.len()),
            event => drawing.add(event, start..position(&reader))?,
        }
    }
}

fn position(reader: &Reader<&[u8]>) -> usize {
    usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX)
}

#[derive(Default)]
struct Drawing {
    has_root: bool,
    /// The open elements, each with its name and its ID.
    open: Vec<(String, Option<String>)>,
    /// The text of the open `style`.
    style: String,
    /// The elements with an ID. If two have the same one, the first one counts.
    named: HashMap<String, Named>,
    /// In the order of the file.
    references: Vec<Reference>,
}

struct Named {
    /// Its place in the file, with everything in it.
    place: Range<usize>,
    is_gradient: bool,
}

struct Reference {
    /// Where it is in the file.
    from: usize,
    to: String,
    /// A rule there can apply to every element.
    is_in_sheet: bool,
}

/// What a browser draws for a part of the file.
#[derive(Clone, Copy)]
struct Drawn {
    bytes: usize,
    /// The longest chain of references that begins there.
    chain: usize,
    /// The bytes of the largest gradient.
    gradient: usize,
}

impl Drawing {
    fn add(&mut self, event: Event<'_>, place: Range<usize>) -> Result<()> {
        match event {
            Event::Start(element) => self.start(&element, place)?,
            Event::End(_) => {
                if self.is_in_style() {
                    let style = std::mem::take(&mut self.style);
                    self.refer(references(&style)?, place.start, true);
                }
                let id = self.open.pop().and_then(|(_, id)| id);
                if let Some(named) = id.and_then(|id| self.named.get_mut(&id)) {
                    named.place.end = place.end;
                }
            }
            Event::Text(text) => self.text(&text.decode().map_err(unreadable)?)?,
            Event::CData(text) => self.text(&text.decode().map_err(unreadable)?)?,
            Event::GeneralRef(reference) => {
                let sign = match reference.resolve_char_ref().map_err(unreadable)? {
                    Some(sign) => sign.to_string(),
                    None => {
                        let name = reference.decode().map_err(unreadable)?;
                        let known = quick_xml::escape::resolve_xml_entity(&name);
                        known.ok_or_else(|| refused("it has an entity"))?.into()
                    }
                };
                self.text(&sign)?;
            }
            Event::Decl(declaration) => {
                let text = std::str::from_utf8(&declaration).map_err(unreadable)?;
                // Two attributes with one name are an error here.
                for attribute in Attributes::new(text, "xml".len()) {
                    let attribute = attribute.map_err(unreadable)?;
                    let value = attribute.value.to_ascii_lowercase();
                    match (attribute.key.as_ref(), &*value) {
                        (b"version", b"1.0") | (b"encoding", b"utf-8" | b"us-ascii") => {}
                        (b"standalone", _) => {}
                        _ => {
                            return Err(refused(
                                "its first line is not the one of a text in UTF-8",
                            ));
                        }
                    }
                }
            }
            Event::DocType(kind) => {
                if kind.decode().map_err(unreadable)?.contains('[') {
                    return Err(refused("it has definitions of its own"));
                }
            }
            Event::PI(_) => return Err(refused("it has an instruction for a program")),
            Event::Comment(_) => {}
            // The reader makes two events of an empty element.
            Event::Empty(_) | Event::Eof => {}
        }
        Ok(())
    }

    fn is_in_style(&self) -> bool {
        self.open.last().is_some_and(|(name, _)| name == "style")
    }

    fn text(&mut self, text: &str) -> Result<()> {
        if self.is_in_style() {
            self.style += text;
        } else if self.open.is_empty() && !text.trim().is_empty() {
            return Err(unreadable("it has a text outside the drawing"));
        }
        Ok(())
    }

    fn start(&mut self, element: &BytesStart<'_>, place: Range<usize>) -> Result<()> {
        let name = element.name();
        let name = std::str::from_utf8(name.as_ref()).map_err(unreadable)?;
        if self.open.is_empty() {
            if name != "svg" {
                return Err(FileError::NoLogo.into());
            }
            if self.has_root {
                return Err(unreadable("it has more than one drawing"));
            }
        }
        if !ELEMENTS.contains(&name) || self.is_in_style() {
            return Err(refused(format!("the element {name} is not allowed")));
        }
        if self.open.len() == DEEPEST {
            return Err(refused("it has too many levels"));
        }
        let mut id = None;
        let mut has_space = false;
        for attribute in element.attributes() {
            let attribute = attribute.map_err(unreadable)?;
            let key = std::str::from_utf8(attribute.key.as_ref()).map_err(unreadable)?;
            let value = attribute.normalized_value(XmlVersion::Explicit1_0);
            let value = value.map_err(unreadable)?;
            match key {
                // Another meaning of the names would lead around the lists.
                "xmlns" if value != SVG => return Err(refused("it is not only a drawing")),
                "xmlns" => has_space = true,
                "xmlns:xlink" if value != XLINK => {
                    return Err(refused("it is not only a drawing"));
                }
                _ if key.starts_with("xmlns:") => {}
                _ if !ATTRIBUTES.contains(&key) => {
                    return Err(refused(format!("the attribute {key} is not allowed")));
                }
                "href" | "xlink:href" => {
                    self.refer(vec![reference(&value)?], place.start, false);
                }
                "id" => id = Some(value.into_owned()),
                "class" => {}
                // Rules belong into a style sheet.
                _ if value.contains('{') => return Err(refused("an attribute has a rule")),
                _ => self.refer(references(&value)?, place.start, false),
            }
        }
        if !self.has_root && !has_space {
            return Err(unreadable("its first element does not name the format SVG"));
        }
        self.has_root = true;
        // Only the first element with an ID remembers it, so that the end of
        // another one changes nothing.
        let id = id.filter(|id| !self.named.contains_key(id));
        if let Some(id) = &id {
            let named = Named {
                place,
                is_gradient: name.ends_with("Gradient"),
            };
            self.named.insert(id.clone(), named);
        }
        self.open.push((name.into(), id));
        Ok(())
    }

    fn refer(&mut self, targets: Vec<String>, from: usize, is_in_sheet: bool) {
        self.references
            .extend(targets.into_iter().map(|to| Reference {
                from,
                to,
                is_in_sheet,
            }));
    }

    fn end(self, length: usize) -> Result<()> {
        if !self.has_root {
            return Err(FileError::NoLogo.into());
        }
        if !self.open.is_empty() {
            return Err(unreadable("it ends too early"));
        }
        let drawn = self.drawn(0..length, 0, &mut HashMap::new())?;
        if drawn.bytes > LARGEST {
            return Err(refused("it draws too many copies of its parts"));
        }
        if drawn.gradient.saturating_mul(drawn.bytes) > MOST_WITH_GRADIENT {
            return Err(refused("it has a gradient with too many steps"));
        }
        Ok(())
    }

    /// Follows all references in a part of the file. `known` has the parts that
    /// were done before, so the work is small also for many copies.
    fn drawn<'a>(
        &'a self,
        part: Range<usize>,
        depth: usize,
        known: &mut HashMap<&'a str, Drawn>,
    ) -> Result<Drawn> {
        let mut all = Drawn {
            bytes: part.len(),
            chain: 0,
            gradient: 0,
        };
        let first = self.references.partition_point(|one| one.from < part.start);
        let references = self.references[first..].iter();
        for reference in references.take_while(|one| one.from < part.end) {
            let Some(named) = self.named.get(&reference.to) else {
                continue;
            };
            if reference.is_in_sheet && !named.is_gradient {
                return Err(refused(
                    "its style sheet refers to something other than a gradient",
                ));
            }
            let one = match known.get(&*reference.to) {
                Some(one) => *one,
                // An element that refers to itself comes here too.
                None if depth == LONGEST_CHAIN => return Err(too_long()),
                None => self.drawn(named.place.clone(), depth + 1, known)?,
            };
            known.insert(&reference.to, one);
            let gradient = if named.is_gradient { one.bytes } else { 0 };
            all.gradient = all.gradient.max(one.gradient).max(gradient);
            all.bytes = all.bytes.saturating_add(one.bytes);
            all.chain = all.chain.max(one.chain + 1);
        }
        if all.chain > LONGEST_CHAIN {
            return Err(too_long());
        }
        Ok(all)
    }
}

fn too_long() -> Error {
    refused("its references lead from one to the next too many times")
}

/// The ID in an address such as `#logo`. Browsers accept more forms, and each one
/// could hide something from this check.
fn reference(address: &str) -> Result<String> {
    let id = address.trim().strip_prefix('#');
    let is_allowed = |c: char| c.is_alphanumeric() || "-_.".contains(c);
    id.filter(|id| !id.is_empty() && id.chars().all(is_allowed))
        .map(Into::into)
        .ok_or_else(|| refused("it has an address that is no simple name in this file"))
}

/// The IDs in a style, or in an attribute that can have the same content as one.
fn references(style: &str) -> Result<Vec<String>> {
    // The change of the case keeps the length of each letter.
    let words = style.to_ascii_lowercase();
    // With a backslash, `@import` has many other forms. With `var` and
    // `inherit`, one reference can count for many elements. A filter can take
    // very long for one element.
    let refused_words = [
        "\\",
        "@import",
        "@keyframes",
        "://",
        "javascript:",
        "expression(",
        "image(",
        "image-set(",
        "src(",
        "element(",
        "var(",
        "inherit",
        "filter",
    ];
    if let Some(word) = refused_words.iter().find(|word| words.contains(**word)) {
        return Err(refused(format!("a style with {word} is not allowed")));
    }
    let addresses = words.match_indices("url(").map(|(start, begin)| {
        let rest = &style[start + begin.len()..];
        let (address, _) = rest.split_once(')').unwrap_or((rest, ""));
        let address = address.trim();
        let quoted = ['"', '\''].iter().find_map(|quote| {
            let inner = address.strip_prefix(*quote)?;
            inner.strip_suffix(*quote)
        });
        reference(quoted.unwrap_or(address))
    });
    addresses.collect()
}

fn refused(reason: impl AsRef<str>) -> Error {
    let reason = plain(reason.as_ref());
    FileError::SvgNotAllowed { reason }.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawing(content: &str) -> String {
        format!(r#"<svg xmlns="{SVG}" xmlns:xlink="{XLINK}" viewBox="0 0 9 9">{content}</svg>"#)
    }

    #[test]
    fn a_drawing_is_allowed() {
        for content in [
            r#"<title>A &amp; B&#x21;</title><path d="M0 0h9" fill="red"/>"#,
            r##"<defs><g id="a"><circle r="2"/></g></defs><use href="#a"/><use xlink:href="#a"/>"##,
            r##"<linearGradient id="g"><stop offset="0" stop-color="#fff"/></linearGradient>
                <rect width="9" height="9" fill="url(#g)" style="stroke: url('#g')"/>"##,
            r##"<style>.a { fill: url( "#g" ) } @media print { .a { fill: #000 } }</style>"##,
            r#"<style><![CDATA[ .a > .b { fill: red } ]]></style>"#,
            // As drawing programs write a logo.
            r##"<defs><path id="path-1" d="M0 0h9v9z"/><path id="b.2_я" d="M0 0h9"/></defs>
                <mask id="m"><use href="#path-1"/></mask>
                <g mask="url( '#m' )"><use fill="url(#g)" href="#path-1"/><use href="#b.2_я"/></g>
                <linearGradient id="g"/><linearGradient id="h" xlink:href="#g"/>"##,
            r##"<rect fill="url(#nobody)"/>"##,
            r#"<!-- made by hand --><g class="filter" xml:space="preserve"><text x="1">one</text></g>"#,
        ] {
            let result = check(drawing(content).as_bytes());
            assert!(result.is_ok(), "{result:?}: {content}");
        }
        for start in [
            "\u{feff}",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>"#,
            r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">"#,
            "<!-- made by a program -->\n",
        ] {
            let file = format!("{start}{}\n", drawing(""));
            assert!(is_xml(file.as_bytes()));
            let result = check(file.as_bytes());
            assert!(result.is_ok(), "{result:?}: {file}");
        }
    }

    #[test]
    fn a_file_that_can_act_or_load_something_is_refused() {
        for content in [
            "<script>alert(1)</script>",
            "<script/>",
            r#"<script href="data:,alert(1)"/>"#,
            r#"<path onclick="alert(1)"/>"#,
            r#"<g OnLoad="alert(1)"/>"#,
            r#"<foreignObject><body xmlns="http://www.w3.org/1999/xhtml"/></foreignObject>"#,
            r#"<g xmlns="http://www.w3.org/1999/xhtml"><style/></g>"#,
            r#"<h:script xmlns:h="http://www.w3.org/1999/xhtml">alert(1)</h:script>"#,
            r#"<metadata><h:script xmlns:h="http://www.w3.org/1999/xhtml"/></metadata>"#,
            r#"<g xmlns:xlink="http://example.test/"/>"#,
            r#"<a href="https://example.test/"><text>x</text></a>"#,
            r##"<a href="#a"/>"##,
            r#"<use href="https://example.test/a.svg#a"/>"#,
            r#"<use href="data:image/svg+xml;base64,PHN2Zy8+"/>"#,
            r#"<use xlink:href="javascript:alert(1)"/>"#,
            r#"<image href="https://example.test/a.png"/>"#,
            r#"<image href="//example.test/a.png"/>"#,
            r#"<image href="a.png"/>"#,
            r#"<image href="data:image/svg+xml;base64,PHN2Zy8+"/>"#,
            r#"<image href="data:text/html;base64,PHN2Zy8+"/>"#,
            r#"<rect fill="url(https://example.test/#a)"/>"#,
            r#"<rect fill="URL('//example.test/#a')"/>"#,
            r#"<rect fill="u&#114;l(//example.test/#a)"/>"#,
            r#"<rect style="fill: url(//example.test/a)"/>"#,
            r##"<rect style="fill: url(#a); mask: url(//example.test/a)"/>"##,
            r#"<rect style="fill: u\72l(//example.test/a)"/>"#,
            r#"<style>@import "//example.test/a.css";</style>"#,
            r#"<style>@IMPORT "//example.test/a.css";</style>"#,
            r#"<style>&#64;import "//example.test/a.css";</style>"#,
            r#"<style>@im<![CDATA[port "//example.test/a.css";]]></style>"#,
            r#"<style>@im<!-- -->port "//example.test/a.css";</style>"#,
            r#"<style>@font-face { src: url(//example.test/a) }</style>"#,
            r#"<style>.a { background: image-set("//example.test/a" 1x) }</style>"#,
            "<style>@keyframes a { to { fill: red } } * { animation: a 1s infinite }</style>",
            r#"<animate attributeName="href" to="javascript:alert(1)"/>"#,
            r#"<set attributeName="onclick" to="alert(1)"/>"#,
            r#"<iframe src="https://example.test/"/>"#,
            r#"<filter><feImage href="https://example.test/"/></filter>"#,
            r#"<g xml:base="https://example.test/"/>"#,
            r#"<?xml-stylesheet href="https://example.test/a.css"?>"#,
            "<text>&own;</text>",
            r#"<image href="data:image/png;base64,iVBORw0KGgo="/>"#,
            r##"<use id="a" href="#a"/>"##,
            r##"<mask id="a"><g mask="url(#b)"/></mask><mask id="b"><g mask="url(#a)"/></mask>"##,
            r##"<use href="#%61"/>"##,
            r##"<use href="#a b"/>"##,
            r##"<use href="a.svg#a"/>"##,
            r##"<use href="#"/>"##,
            r##"<rect fill="url(#%61)"/>"##,
            r##"<rect fill="url(&#34;#a')"/>"##,
            r##"<rect fill="url(#a/**/)"/>"##,
            r##"<rect fill="url(#a}b)"/>"##,
            r##"<mask id="a"/><style>.b { mask: url(#a) }</style>"##,
            r##"<rect style="--a: 1; mask: var(--a)"/>"##,
            r##"<g mask="inherit"/>"##,
            r##"<rect style="filter: blur(99px)"/>"##,
            r##"<mask id="a"/><g style="fill: red; * { mask: url(#a) }"/>"##,
            r##"<pattern id="a"/>"##,
            r##"<marker id="a"/>"##,
        ] {
            let error = check(drawing(content).as_bytes()).unwrap_err();
            let is_right = matches!(error, Error::File(FileError::SvgNotAllowed { .. }));
            assert!(is_right, "{error}: {content}");
        }
        for start in [
            r#"<!DOCTYPE svg [<!ENTITY own "text">]>"#,
            r#"<!DOCTYPE svg SYSTEM "a.dtd" [<!ENTITY % own SYSTEM "https://example.test/">]>"#,
            r#"<?xml version="1.0" encoding="UTF-7"?>"#,
            r#"<?xml version="1.0" ENCODING="UTF-7"?>"#,
            r#"<?xml version="1.1"?>"#,
            "<!-- \0 -->",
            r#"<?xml-stylesheet href="https://example.test/a.css"?>"#,
        ] {
            let error = check(format!("{start}{}", drawing("")).as_bytes()).unwrap_err();
            let is_right = matches!(error, Error::File(FileError::SvgNotAllowed { .. }));
            assert!(is_right, "{error}: {start}");
        }
        assert!(check(b"<svg>\xff</svg>").is_err());
        let twice = r#"<?xml version="1.0" encoding="UTF-8" encoding="UTF-7"?>"#;
        assert!(check(format!("{twice}{}", drawing("")).as_bytes()).is_err());
    }

    /// Such a file is small and stops a browser.
    #[test]
    fn all_copies_together_have_a_limit() {
        // Ten copies of ten copies, in each way to refer to an element.
        for copy in [
            r##"<use href="#ID"/>"##,
            r##"<use xlink:href=" #ID "/>"##,
            r##"<g mask="url(#ID)"/>"##,
            r##"<g clip-path='URL("#ID")'/>"##,
            r##"<g style="mask: url(#ID)"/>"##,
        ] {
            let levels = |count: usize| {
                let level = |level: usize| {
                    let copies = copy.replace("ID", &format!("a{}", level - 1)).repeat(10);
                    format!(r#"<mask id="a{level}">{copies}</mask>"#)
                };
                let levels: String = (1..=count).map(level).collect();
                drawing(&format!(r#"<path id="a0" d="M0 0h9v9z"/>{levels}"#))
            };
            assert!(check(levels(3).as_bytes()).is_ok(), "{copy}");
            for count in [5, 9] {
                let error = check(levels(count).as_bytes()).unwrap_err();
                let is_right = matches!(error, Error::File(FileError::SvgNotAllowed { .. }));
                assert!(is_right, "{error}: {copy}");
            }
        }
        // Ways around the count: a name that only a browser decodes, and an
        // element that draws its content again without a second reference.
        for (tag, copy) in [
            ("g", r##"<use href="#%61ID"/>"##),
            ("pattern", r##"<rect fill="url(#aID)"/>"##),
            ("marker", r##"<path marker-mid="url(#aID)"/>"##),
        ] {
            let level = |level: usize| {
                let copies = copy.replace("ID", &(level - 1).to_string()).repeat(10);
                format!(r#"<{tag} id="a{level}">{copies}</{tag}>"#)
            };
            let levels: String = (1..=8).map(level).collect();
            let error = check(drawing(&levels).as_bytes()).unwrap_err();
            let is_right = matches!(error, Error::File(FileError::SvgNotAllowed { .. }));
            assert!(is_right, "{error}: {copy}");
        }
        // One level with a large part.
        let copies = r##"<use href="#a"/>"##.repeat(1000);
        let part = |size| format!(r#"<g id="a">{}</g>{copies}"#, "<path/>".repeat(size));
        assert!(check(drawing(&part(100)).as_bytes()).is_ok());
        assert!(check(drawing(&part(400)).as_bytes()).is_err());
        // One copy for each level.
        let chain = |count: usize| {
            let one = |n: usize| format!(r##"<g id="a{n}"><use href="#a{}"/></g>"##, n - 1);
            drawing(&(1..=count).map(one).collect::<String>())
        };
        assert!(check(chain(5).as_bytes()).is_ok());
        assert!(check(chain(7).as_bytes()).is_err());
        // Browsers take the first of two elements with one ID.
        let two = format!(
            r##"<g id="a">{}<g id="a"/></g><g id="a"/>{copies}"##,
            "<path/>".repeat(400)
        );
        assert!(check(drawing(&two).as_bytes()).is_err());
        // One gradient for all elements, in a style sheet and in a group.
        for (start, end) in [
            ("<style>* { fill: url(#a) }</style>", ""),
            (r##"<g fill="url(#a)">"##, "</g>"),
        ] {
            let steps = |steps: usize, elements: usize| {
                let stops = r#"<stop offset="0"/>"#.repeat(steps);
                let paths = "<path/>".repeat(elements);
                drawing(&format!(
                    r#"<linearGradient id="a">{stops}</linearGradient>{start}{paths}{end}"#
                ))
            };
            assert!(check(steps(500, 1000).as_bytes()).is_ok());
            assert!(check(steps(10, 100_000).as_bytes()).is_ok());
            assert!(check(steps(200, 100_000).as_bytes()).is_err());
        }
    }

    #[test]
    fn a_file_that_is_no_whole_drawing_is_refused() {
        let whole = drawing("<g></g>");
        for file in [
            "<",
            "<html></html>",
            "<svg></svg>",
            "<!-- only a remark -->",
            &whole[..whole.len() - 6],
            &whole.replace("</g>", "</a>"),
            &format!("{whole}{whole}"),
            &format!("{whole} and more"),
            &drawing(r#"<path d="" d=""/>"#),
            &drawing("a & b"),
        ] {
            assert!(check(file.as_bytes()).is_err(), "{file}");
        }
        let deep = drawing(&("<g>".repeat(DEEPEST) + &"</g>".repeat(DEEPEST)));
        assert!(check(deep.as_bytes()).is_err());
        let large = drawing(&" ".repeat(LARGEST));
        assert!(check(large.as_bytes()).is_err());
        assert!(!is_xml(b"Only a text."));
    }

    #[test]
    fn a_name_in_the_reason_is_short_and_has_no_controls() {
        let file = drawing(&format!("<x{}/>", "\u{202e}a".repeat(500)));
        let error = check(file.as_bytes()).unwrap_err().to_string();
        assert!(!error.contains('\u{202e}') && error.len() < 1500, "{error}");
    }
}
