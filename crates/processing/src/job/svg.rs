//! Draws a logo in the format SVG. A browser runs scripts in such a file, loads
//! what it names, and draws a part again for each reference to it. So no browser
//! ever gets the file: Depaper draws it here, with the limits for time and memory
//! of this process, and keeps only the picture.

use data_url::DataUrl;
use image::{DynamicImage, RgbaImage};
use roxmltree::{Document, Node, ParsingOptions};
use std::path::PathBuf;
use uturis_base::{Limits, NotShown, Stop};
use uturis_picture::{DrawRequest, Drawing, Fonts, UsualFont};

use super::logo;
use super::text_picture::BUILT_IN;
use crate::error::{Error, FileError, Result};

/// The pixels on the longest side of the picture.
const LONGEST_SIDE: u32 = 2000;

const SVG: &str = "http://www.w3.org/2000/svg";
const XHTML: &str = "http://www.w3.org/1999/xhtml";

/// The free fonts with the widths of the fonts that most drawings name.
const SAME_WIDTHS: [(&str, &[&str]); 3] = [
    ("Liberation Sans", &["Arial", "Helvetica"]),
    ("Liberation Serif", &["Times New Roman", "Times"]),
    ("Liberation Mono", &["Courier New", "Courier"]),
];

/// Whether the file can be a drawing in the format SVG.
pub fn is_xml(data: &[u8]) -> bool {
    let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
    data.trim_ascii_start().starts_with(b"<")
}

/// The drawing as a picture with a transparent background. `pixels` is the limit
/// for each picture inside the drawing.
pub fn draw(data: &[u8], pixels: Option<u64>, fonts: &[PathBuf]) -> Result<DynamicImage> {
    let text = std::str::from_utf8(data).map_err(|_| refused("it is not a text in UTF-8"))?;
    let options = ParsingOptions {
        // Drawing programs write the names of their formats as entities.
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options).map_err(refused)?;
    check(&document, pixels)?;
    let fitted = fit_viewport(text, document.root_element());
    let data = fitted.as_deref().map_or(data, str::as_bytes);
    drop(document);

    let stop = Stop::new();
    let drawing = Drawing::open(data, |_| load(fonts), &Limits::none(), &stop).map_err(refused)?;
    if drawing
        .not_shown()
        .iter()
        .any(|part| matches!(part, NotShown::Images { .. }))
    {
        return Err(refused("a picture inside the drawing cannot be read"));
    }
    let request = DrawRequest::with_longest_side(LONGEST_SIDE);
    let picture = drawing.draw(&request, &stop).map_err(refused)?;
    RgbaImage::from_raw(picture.width, picture.height, picture.pixels.into_rgba())
        .map(DynamicImage::ImageRgba8)
        .ok_or_else(|| refused("its size cannot be used"))
}

/// Keep the largest viewport Uturis accepts, so that a small absolute length
/// still takes up very little space even when the file has no viewBox.
fn fit_viewport(text: &str, root: Node) -> Option<String> {
    let dimension = |name: &str| {
        let attr = root.attribute_node(name)?;
        let value = attr.value().parse::<f64>().ok()?;
        (value.is_finite() && value > 0.0).then_some((attr.range_value(), value))
    };
    let (width, w) = dimension("width")?;
    let (height, h) = dimension("height")?;
    if w.max(h) <= 1e9 {
        return None;
    }
    let scale = 1e9 / w.max(h);
    let mut fitted = text.to_owned();
    let mut sizes = [(width, w), (height, h)];
    sizes.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    for (range, value) in sizes {
        fitted.replace_range(range, &(value * scale).to_string());
    }
    Some(fitted)
}

/// Tells the user about content that Depaper would leave out. It protects
/// nobody, because only the picture reaches a browser.
fn check(document: &Document, pixels: Option<u64>) -> Result<()> {
    let root = document.root_element();
    if !root.has_tag_name((SVG, "svg")) {
        return Err(refused(format!(
            "it does not begin with the element svg of {SVG}"
        )));
    }
    for node in document.root().descendants() {
        if node.pi().is_some_and(|pi| pi.target == "xml-stylesheet") {
            return Err(refused("it uses a style sheet in another file"));
        }
        if node.is_element() {
            check_element(node, pixels)?;
        }
    }
    Ok(())
}

fn check_element(node: Node, pixels: Option<u64>) -> Result<()> {
    let name = node.tag_name();
    match name.name() {
        "script" => return Err(refused("it has a script")),
        "foreignObject" => return Err(refused("it has a foreignObject")),
        _ if name.namespace() == Some(XHTML) => {
            return Err(refused(format!("it has the HTML element {}", name.name())));
        }
        "style" => {
            let texts = node.children().filter_map(|child| child.text());
            check_style(&texts.collect::<String>())?;
        }
        _ => {}
    }
    for attribute in node.attributes() {
        let (name, value) = (attribute.name(), attribute.value());
        let is_own = attribute.namespace().is_none();
        if is_own && name.to_ascii_lowercase().starts_with("on") {
            return Err(refused(format!("it has the event handler {name}")));
        }
        if name == "href" {
            check_address(value)?;
            if matches!(node.tag_name().name(), "image" | "feImage")
                && !value.trim().starts_with('#')
            {
                embedded(value, pixels)?;
            }
        } else if is_own {
            check_style(value)?;
        }
    }
    Ok(())
}

/// The value of an attribute, or a style sheet.
fn check_style(text: &str) -> Result<()> {
    let text = text.to_ascii_lowercase();
    if text.contains("@import") {
        return Err(refused("it uses a style sheet in another file"));
    }
    for part in text.split("url(").skip(1) {
        let end = part.find(')').unwrap_or(part.len());
        check_address(part[..end].trim().trim_matches(['"', '\'']))?;
    }
    Ok(())
}

fn check_address(address: &str) -> Result<()> {
    let address = address.trim();
    let starts_with = |start: &str| {
        let part = address.get(..start.len());
        part.is_some_and(|part| part.eq_ignore_ascii_case(start))
    };
    if address.is_empty() || starts_with("#") || starts_with("data:") {
        Ok(())
    } else if starts_with("javascript:") {
        Err(refused("it has a link with javascript:"))
    } else {
        Err(refused("it has a link to another file or server"))
    }
}

/// Keep the same formats, size limit and error messages as for a separate logo.
fn embedded(value: &str, pixels: Option<u64>) -> Result<()> {
    let bad = || refused("it has a picture in it that is not a PNG, JPEG, GIF or WebP file");
    let url = DataUrl::process(value).map_err(|_| bad())?;
    let (data, _) = url.decode_to_vec().map_err(|_| bad())?;
    let format = image::guess_format(&data).map_err(|_| bad())?;
    logo::decode(&data, format, pixels)?;
    Ok(())
}

/// The installed fonts, and the built-in one for a computer without fonts.
fn load(folders: &[PathBuf]) -> Fonts {
    let mut installed = fontdb::Database::new();
    for folder in folders {
        installed.load_fonts_dir(folder);
    }
    let mut fonts = Fonts::new();
    let mut seen = std::collections::HashSet::new();
    for face in installed.faces() {
        if let fontdb::Source::File(path) = &face.source
            && seen.insert(path)
        {
            fonts.add_file(path);
        }
    }
    fonts.add_bytes(BUILT_IN);
    for (free, names) in SAME_WIDTHS {
        for name in names {
            fonts.add_name(*name, free);
        }
    }
    fonts.set_usual(UsualFont::Serif, "Liberation Serif");
    fonts.set_usual(UsualFont::SansSerif, "Liberation Sans");
    fonts.set_usual(UsualFont::Monospace, "Liberation Mono");
    fonts
}

fn refused(reason: impl ToString) -> Error {
    let reason = reason.to_string();
    FileError::SvgNotAllowed { reason }.into()
}

#[cfg(test)]
mod tests {
    use base64::prelude::{BASE64_STANDARD, Engine};
    use image::{ImageFormat, Rgba};

    use super::*;

    const XLINK: &str = "http://www.w3.org/1999/xlink";
    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
    const NOTHING: Rgba<u8> = Rgba([0, 0, 0, 0]);

    fn drawing(content: &str) -> String {
        format!(r#"<svg xmlns="{SVG}" xmlns:xlink="{XLINK}" viewBox="0 0 20 10">{content}</svg>"#)
    }

    #[track_caller]
    fn picture(file: &str) -> RgbaImage {
        match draw(file.as_bytes(), None, &[]) {
            Ok(picture) => picture.into_rgba8(),
            Err(error) => panic!("{error}: {file}"),
        }
    }

    #[track_caller]
    fn reason(file: &str) -> String {
        match draw(file.as_bytes(), None, &[]) {
            Err(Error::File(FileError::SvgNotAllowed { reason })) => reason,
            other => panic!("{:?}: {file}", other.map(|_| "a picture")),
        }
    }

    fn data(format: ImageFormat) -> String {
        let picture = RgbaImage::from_pixel(4, 4, RED);
        let picture = DynamicImage::ImageRgba8(picture);
        let picture = match format {
            ImageFormat::Jpeg => picture.into_rgb8().into(),
            _ => picture,
        };
        let mut file = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut file, format).unwrap();
        BASE64_STANDARD.encode(file.into_inner())
    }

    #[test]
    fn the_picture_is_large_and_has_no_background() {
        let picture = picture(&drawing(r#"<path fill="red" d="M0 0h10v10h-10z"/>"#));
        assert_eq!(picture.dimensions(), (2000, 1000));
        assert_eq!(*picture.get_pixel(10, 990), RED);
        assert_eq!(*picture.get_pixel(1990, 10), NOTHING);
    }

    #[test]
    fn a_small_shape_stays_small_on_an_enormous_page() {
        let file = format!(
            r#"<svg xmlns="{SVG}" width="1e30" height="1e30">
                <rect width="1000" height="1000"/>
            </svg>"#
        );
        assert_eq!(*picture(&file).get_pixel(500, 500), NOTHING);
    }

    #[test]
    fn each_size_becomes_a_usual_one() {
        let rect = r#"<rect width="100%" height="100%"/></svg>"#;
        for (size, expected) in [
            (r#"width="30mm" height="60mm""#, (1000, 2000)),
            (r#"width="1" height="1""#, (2000, 2000)),
            (
                r#"width="100%" height="100%" viewBox="-5 -5 30 10""#,
                (2000, 667),
            ),
            (r#"width="500" viewBox="0 0 10 20""#, (1000, 2000)),
            (r#"viewBox="0 0 1000000 1""#, (2000, 1)),
            (r#"width="1e30" height="1e30""#, (2000, 2000)),
            ("", (2000, 2000)),
        ] {
            let file = format!(r#"<svg xmlns="{SVG}" {size}>{rect}"#);
            assert_eq!(picture(&file).dimensions(), expected, "{size}");
        }
        for size in [r#"width="0" height="5""#, r#"width="-1" height="5""#] {
            reason(&format!(r#"<svg xmlns="{SVG}" {size}>{rect}"#));
        }
        // Without any size, the picture ends where the content ends.
        let file = format!(r#"<svg xmlns="{SVG}"><path d="M0 0h40v10h-40z"/></svg>"#);
        assert_eq!(picture(&file).dimensions(), (2000, 500));
    }

    #[test]
    fn exports_of_drawing_programs_are_drawn() {
        let illustrator = format!(
            r##"<?xml version="1.0" encoding="utf-8"?>
            <!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [
                <!ENTITY ns_example "http://ns.example.test/program/">
            ]>
            <svg id="Layer_1" data-name="Layer 1" version="1.1" xmlns="{SVG}" xmlns:x="&ns_example;"
                viewBox="0 0 20 10" style="enable-background:new 0 0 20 10;" xml:space="preserve">
              <defs>
                <style>.cls-1{{fill:none;}}.cls-2{{clip-path:url(#clip-path);}}.cls-3{{fill:url(#g);}}</style>
                <clipPath id="clip-path"><rect class="cls-1" width="10" height="10"/></clipPath>
                <linearGradient id="g"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="red"/></linearGradient>
              </defs>
              <g class="cls-2"><rect class="cls-3" width="20" height="10"/></g>
            </svg>"##
        );
        let inkscape = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
            <svg width="20mm" height="10mm" viewBox="0 0 20 10" version="1.1" id="svg5"
                inkscape:version="1.4" sodipodi:docname="logo.svg"
                xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
                xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
                xmlns="{SVG}" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
                xmlns:cc="http://creativecommons.org/ns#">
              <sodipodi:namedview id="namedview7" pagecolor="white" inkscape:zoom="0.7"/>
              <metadata><rdf:RDF><cc:Work rdf:about=""><cc:license
                rdf:resource="http://creativecommons.org/licenses/by/4.0/"/></cc:Work></rdf:RDF></metadata>
              <g inkscape:label="Layer 1" inkscape:groupmode="layer" id="layer1">
                <path style="fill:red;stroke:none" d="M 0,0 H 10 V 10 H 0 Z" sodipodi:nodetypes="ccccc"/>
              </g>
            </svg>"#
        );
        for file in [illustrator, inkscape] {
            let picture = picture(&file);
            assert_eq!(picture.dimensions(), (2000, 1000));
            assert_eq!(*picture.get_pixel(10, 10), RED);
            assert_eq!(*picture.get_pixel(1990, 990), NOTHING);
        }
    }

    #[test]
    fn a_text_is_drawn_without_its_font() {
        for font in ["Arial", "No Such Font", "monospace"] {
            let text = r#"<text x="1" y="8" font-family="FONT">Aя</text>"#;
            picture(&drawing(&text.replace("FONT", font)));
        }
    }

    #[test]
    fn a_picture_inside_the_drawing_is_drawn() {
        let image = |data: &str| {
            let place = r#"width="10" height="10""#;
            drawing(&format!(
                r#"<image {place} xlink:href="data:image/png;base64,{data}"/>"#
            ))
        };
        use ImageFormat::{Gif, Jpeg, Png};
        for format in [Gif, Jpeg, Png] {
            let picture = picture(&image(&data(format)));
            let pixel = picture.get_pixel(500, 500).0;
            assert!(
                pixel[0] > 250 && pixel[1] < 5 && pixel[3] == 255,
                "{format:?}: {pixel:?}"
            );
        }
        let error = draw(image(&data(Png)).as_bytes(), Some(15), &[]).unwrap_err();
        let expected = FileError::LogoTooLarge {
            pixels: 16,
            limit: 15,
        };
        assert_eq!(error, expected.into());
        reason(&image(&BASE64_STANDARD.encode(drawing("<rect/>"))));
        // A damaged picture must not disappear without a word.
        let damaged = image(&data(Png)[..60]);
        assert!(draw(damaged.as_bytes(), None, &[]).is_err());
    }

    #[test]
    fn a_file_that_can_act_or_load_something_is_refused() {
        let rect = r#"<rect width="20" height="10"/>"#;
        let server = "another file or server";
        for (content, expected) in [
            ("<script>alert(1)</script>", "script"),
            (
                "<metadata><h:script xmlns:h='http://www.w3.org/1999/xhtml'/></metadata>",
                "script",
            ),
            (r#"<path onclick="alert(1)"/>"#, "onclick"),
            (r#"<g OnLoad="alert(1)"/>"#, "OnLoad"),
            ("<foreignObject/>", "foreignObject"),
            (
                r#"<g xmlns="http://www.w3.org/1999/xhtml"/>"#,
                "HTML element g",
            ),
            (r#"<a href="https://example.test/"/>"#, server),
            (r#"<a xlink:href=" JavaScript:alert(1)"/>"#, "javascript:"),
            (r#"<image href="//example.test/a.png"/>"#, server),
            (r#"<image href="a.png"/>"#, server),
            (r#"<use href="a.svg#a"/>"#, server),
            (
                r#"<filter><feImage href="file:///a.png"/></filter>"#,
                server,
            ),
            (r#"<rect fill="URL('//example.test/#a')"/>"#, server),
            (
                r##"<rect style="fill: url(#a); mask: url( //example.test/a )"/>"##,
                server,
            ),
            (
                r#"<style>@font-face { src: url("https://example.test/a") }</style>"#,
                server,
            ),
            (
                r#"<style>@IMPORT "//example.test/a.css";</style>"#,
                "style sheet",
            ),
            (
                r#"<style>@im<![CDATA[port "a.css";]]></style>"#,
                "style sheet",
            ),
            (
                r#"<?xml-stylesheet href="https://example.test/a.css"?>"#,
                "style sheet",
            ),
        ] {
            let reason = reason(&drawing(&format!("{rect}{content}")));
            assert!(reason.contains(expected), "{reason}: {content}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_drawn_is_refused() {
        for file in [
            drawing("<g>"),
            drawing("&own;"),
            r#"<svg><path d="M0 0h9v9z"/></svg>"#.into(),
            "<html/>".into(),
        ] {
            reason(&file);
        }
        assert!(draw(b"<svg>\xff</svg>", None, &[]).is_err());
        let deep = |levels: usize| drawing(&("<g>".repeat(levels) + &"</g>".repeat(levels)));
        picture(&deep(100));
        assert!(reason(&deep(300)).contains("levels"));
    }
}
