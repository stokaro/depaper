//! Checks a drawing in the format SVG. A browser runs scripts in such a file and
//! loads what it names, so only elements and attributes are allowed that draw,
//! and every address must be in the file itself.
//!
//! The file is refused and not repaired: a program that takes parts out of a
//! drawing has to understand it exactly as each browser does.

use std::collections::HashSet;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::picture_file::unreadable;
use crate::child::plain;
use crate::error::{Error, FileError, Result};

/// A drawing with more is no logo.
const LARGEST: usize = 2 << 20;

/// More levels are no drawing by a person or a program.
const DEEPEST: usize = 100;

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";

/// Without `script`, `foreignObject`, `a`, the animations and the filters.
const ELEMENTS: &[&str] = &[
    "circle",
    "clipPath",
    "defs",
    "desc",
    "ellipse",
    "g",
    "image",
    "line",
    "linearGradient",
    "marker",
    "mask",
    "metadata",
    "path",
    "pattern",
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
    "markerHeight",
    "markerUnits",
    "markerWidth",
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
    "patternContentUnits",
    "patternTransform",
    "patternUnits",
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
    let mut reader = Reader::from_str(text);
    let config = reader.config_mut();
    config.enable_all_checks(true);
    config.expand_empty_elements = true;
    let mut drawing = Drawing::default();
    loop {
        match reader.read_event().map_err(unreadable)? {
            Event::Eof => return drawing.end(),
            event => drawing.add(event)?,
        }
    }
}

#[derive(Default)]
struct Drawing {
    has_root: bool,
    /// The open elements, each with its name and its ID.
    open: Vec<(String, Option<String>)>,
    /// The text of the open `style`.
    style: String,
    /// The IDs of elements that `use` draws again.
    drawn_again: HashSet<String>,
    /// The IDs of elements with `use` in them.
    with_use: HashSet<String>,
}

impl Drawing {
    fn add(&mut self, event: Event<'_>) -> Result<()> {
        match event {
            Event::Start(element) => self.start(&element)?,
            Event::End(_) => {
                if self.is_in_style() {
                    check_style(&std::mem::take(&mut self.style))?;
                }
                self.open.pop();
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
                let encoding = declaration.encoding().transpose().map_err(unreadable)?;
                let is_other = |name: &[u8]| {
                    !name.eq_ignore_ascii_case(b"utf-8") && !name.eq_ignore_ascii_case(b"us-ascii")
                };
                if encoding.is_some_and(|name| is_other(&name)) {
                    return Err(refused("it is not a text in UTF-8"));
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

    fn start(&mut self, element: &BytesStart<'_>) -> Result<()> {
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
                    let is_inside = value.trim().starts_with('#');
                    if !is_inside && !(name == "image" && is_picture(&value)) {
                        return Err(refused("it has an address outside the file"));
                    }
                    if name == "use" {
                        let target = value.trim().trim_start_matches('#');
                        self.drawn_again.insert(target.into());
                    }
                }
                "id" => id = Some(value.into_owned()),
                _ => check_style(&value)?,
            }
        }
        if !self.has_root && !has_space {
            return Err(unreadable("its first element does not name the format SVG"));
        }
        self.has_root = true;
        self.open.push((name.into(), id));
        if name == "use" {
            let ids = self.open.iter().filter_map(|(_, id)| id.clone());
            self.with_use.extend(ids);
        }
        Ok(())
    }

    fn end(self) -> Result<()> {
        if !self.has_root {
            return Err(FileError::NoLogo.into());
        }
        if !self.open.is_empty() {
            return Err(unreadable("it ends too early"));
        }
        // Ten levels with ten copies each would draw ten thousand million
        // times, and stop every browser.
        if !self.drawn_again.is_disjoint(&self.with_use) {
            return Err(refused("it draws copies of copies"));
        }
        Ok(())
    }
}

/// Whether the address is a picture with pixels, which cannot do anything.
fn is_picture(address: &str) -> bool {
    let address = address.trim().to_ascii_lowercase();
    ["png", "jpeg", "jpg", "gif"]
        .iter()
        .any(|kind| address.starts_with(&format!("data:image/{kind};base64,")))
}

/// Checks a style, or an attribute that can have the same content as one.
fn check_style(style: &str) -> Result<()> {
    let style = style.to_ascii_lowercase();
    // With a backslash, `@import` has many other forms.
    let words = [
        "\\",
        "@import",
        "://",
        "javascript:",
        "expression(",
        "image(",
        "image-set(",
        "src(",
    ];
    if let Some(word) = words.iter().find(|word| style.contains(**word)) {
        return Err(refused(format!("a style with {word} is not allowed")));
    }
    let mut addresses = style.split("url(").skip(1);
    let is_inside = |address: &str| {
        let address = address.trim_start().trim_start_matches(['"', '\'']);
        address.trim_start().starts_with('#')
    };
    match addresses.all(is_inside) {
        true => Ok(()),
        false => Err(refused("it has an address outside the file")),
    }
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
            r#"<image width="1" height="1" href="data:image/png;base64,iVBORw0KGgo="/>"#,
            r#"<!-- made by hand --><g xml:space="preserve"><text x="1">one</text></g>"#,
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
            r#"<animate attributeName="href" to="javascript:alert(1)"/>"#,
            r#"<set attributeName="onclick" to="alert(1)"/>"#,
            r#"<iframe src="https://example.test/"/>"#,
            r#"<filter><feImage href="https://example.test/"/></filter>"#,
            r#"<g xml:base="https://example.test/"/>"#,
            r#"<?xml-stylesheet href="https://example.test/a.css"?>"#,
            "<text>&own;</text>",
            r##"<g id="a"><path/></g><g id="b"><use href="#a"/></g><use href="#b"/>"##,
            r##"<use id="a" href="#a"/>"##,
        ] {
            let error = check(drawing(content).as_bytes()).unwrap_err();
            let is_right = matches!(error, Error::File(FileError::SvgNotAllowed { .. }));
            assert!(is_right, "{error}: {content}");
        }
        for start in [
            r#"<!DOCTYPE svg [<!ENTITY own "text">]>"#,
            r#"<!DOCTYPE svg SYSTEM "a.dtd" [<!ENTITY % own SYSTEM "https://example.test/">]>"#,
            r#"<?xml version="1.0" encoding="UTF-7"?>"#,
            r#"<?xml-stylesheet href="https://example.test/a.css"?>"#,
        ] {
            let error = check(format!("{start}{}", drawing("")).as_bytes()).unwrap_err();
            let is_right = matches!(error, Error::File(FileError::SvgNotAllowed { .. }));
            assert!(is_right, "{error}: {start}");
        }
        assert!(check(b"<svg>\xff</svg>").is_err());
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
