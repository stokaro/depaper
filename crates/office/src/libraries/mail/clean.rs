//! Writes the HTML of a mail new, with nothing but what this file lists.
//!
//! The result has no script, no form, no frame, and no address that a program
//! would load. Nothing is cut out of the original: each element, attribute and
//! value of the result is written here, and all text is escaped here.

use std::fmt::Write as _;

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use craft_html::{Lexer, Options, Tag, Token, escape, unescape};

use super::letter::Picture;

/// Elements whose content is no text for a reader.
const DROPPED: &[&str] = &["iframe", "script", "template"];

/// Elements whose content the tokenizer gives as one text.
const RAW: &[&str] = &["listing", "plaintext", "style", "xmp"];

/// Elements that begin and end a line.
const BLOCKS: &[&str] = &[
    "address",
    "article",
    "aside",
    "body",
    "caption",
    "center",
    "dd",
    "details",
    "dir",
    "div",
    "dl",
    "dt",
    "figcaption",
    "figure",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "legend",
    "li",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

/// Elements inside a line.
const INLINE: &[&str] = &[
    "a", "b", "big", "cite", "code", "del", "dfn", "em", "font", "i", "ins", "kbd", "mark", "s",
    "samp", "small", "span", "strike", "strong", "sub", "sup", "tt", "u", "var",
];

/// Elements between two words that are in neither list. An unknown element is
/// none of them: many programs write their own ones, or `wbr`, into a word.
const BORDERS: &[&str] = &[
    "audio", "br", "button", "dialog", "hr", "input", "marquee", "noframes", "noscript", "object",
    "optgroup", "select", "text", "title", "video",
];

/// Elements without an end.
const EMPTY: &[&str] = &["br", "col", "hr", "img"];

/// Attributes for the look, which all elements can have. The library reads each
/// of them only where it has a meaning.
const ATTRIBUTES: &[&str] = &[
    "align", "bgcolor", "border", "class", "color", "colspan", "face", "height", "rowspan", "size",
    "span", "start", "type", "valign", "width",
];

const STYLES: &[&str] = &[
    "background",
    "background-color",
    "border",
    "border-bottom",
    "border-collapse",
    "border-color",
    "border-left",
    "border-right",
    "border-style",
    "border-top",
    "border-width",
    "break-after",
    "break-before",
    "color",
    "font-family",
    "font-size",
    "font-style",
    "font-weight",
    "height",
    "line-height",
    "margin",
    "margin-bottom",
    "margin-left",
    "margin-right",
    "margin-top",
    "page-break-after",
    "page-break-before",
    "text-align",
    "text-decoration",
    "text-decoration-line",
    "text-indent",
    "vertical-align",
    "white-space",
    "width",
];

/// The only functions that a value can have.
const COLORS: &[&str] = &["hsl", "hsla", "rgb", "rgba"];

/// The sizes of a font that are no number.
const SIZES: &[&str] = &[
    "large", "larger", "medium", "small", "smaller", "x-large", "x-small", "xx-large", "xx-small",
];

const LONGEST_VALUE: usize = 500;

#[derive(Debug, Default)]
pub struct Cleaned {
    /// The elements between `<body>` and `</body>`, and the style sheets.
    pub html: String,
    /// The words in the order of the original.
    pub text: String,
    /// The title is in the text, and no page shows it.
    pub shown: String,
    /// Pictures that a mail program would load from a server.
    pub on_servers: u64,
    /// Other pictures that the pages do not have, with the names that the mail
    /// has for them.
    pub lost: Vec<String>,
    /// Pictures that are in the HTML itself. Their numbers follow the ones of the parts.
    pub inside: Vec<Picture>,
    /// How many quotes are open, one inside the other.
    quotes: usize,
}

/// More quotes inside each other would leave no place for their words.
const DEEPEST_QUOTE: usize = 5;

/// The address of a picture in the new HTML. Only this program knows it.
pub fn address(picture: usize) -> String {
    format!("part-{picture}")
}

impl Cleaned {
    pub fn add(&mut self, html: &str, pictures: &[Picture]) {
        let options = Options {
            drop: DROPPED,
            raw_text: RAW,
            ..Options::default()
        };
        let mut around = String::new();
        let mut drawings = 0_usize;
        self.space();
        for token in Lexer::with_html_text(html, options) {
            match token {
                Token::Text(text) => match around.as_str() {
                    "style" => self.sheet(text),
                    "title" if drawings == 0 => self.text.push_str(&unescape(text)),
                    "listing" | "plaintext" | "xmp" => self.words(text),
                    _ => self.words(&unescape(text)),
                },
                Token::Start(tag) => {
                    if tag.name == "svg" {
                        self.lost.extend((drawings == 0).then(String::new));
                        drawings += usize::from(!tag.self_close);
                    }
                    self.start(&tag, pictures);
                    around = tag.name;
                }
                Token::End(name) => {
                    if name == "svg" {
                        drawings = drawings.saturating_sub(1);
                    }
                    self.end(&name);
                    around.clear();
                }
            }
        }
        self.space();
    }

    fn words(&mut self, text: &str) {
        self.text.push_str(text);
        self.shown.push_str(text);
        self.html.push_str(&escape(text));
    }

    fn space(&mut self) {
        self.text.push(' ');
        self.shown.push(' ');
    }

    fn start(&mut self, tag: &Tag<'_>, pictures: &[Picture]) {
        let name = own_name(&tag.name);
        let is_empty = EMPTY.contains(&name);
        if is_border(name) {
            self.space();
        }
        if !(is_empty || BLOCKS.contains(&name) || INLINE.contains(&name)) {
            return;
        }
        let is_quote = tag.name == "blockquote";
        self.quotes += usize::from(is_quote);
        let mut attributes = own_attributes(tag, is_quote.then_some(self.quotes));
        if name == "a" {
            attributes.extend(
                tag.attr("href")
                    .and_then(link)
                    .map(|link| ("href".into(), link)),
            );
        }
        if name == "img" {
            let alternative = tag.attr("alt").unwrap_or_default();
            attributes.push(("alt".into(), alternative));
            let source = tag.attr("src").unwrap_or_default();
            attributes.extend(
                self.picture(&source, pictures)
                    .map(|own| ("src".into(), own)),
            );
        }
        write_tag(&mut self.html, name, &attributes);
    }

    fn end(&mut self, name: &str) {
        if name == "blockquote" {
            self.quotes = self.quotes.saturating_sub(1);
        }
        let name = own_name(name);
        if is_border(name) {
            self.space();
        }
        if BLOCKS.contains(&name) || INLINE.contains(&name) {
            let _ = write!(self.html, "</{name}>");
        }
    }

    fn picture(&mut self, source: &str, pictures: &[Picture]) -> Option<String> {
        let source = source.trim();
        let scheme = source
            .split_once(':')
            .map(|(scheme, _)| scheme.to_ascii_lowercase());
        // Some programs name a part of the mail by the address that its picture had.
        let place = |picture: &Picture| !picture.place.is_empty() && picture.place == source;
        let is_part = |place: &usize| pictures.get(*place).is_some_and(Picture::is_drawn);
        if let Some(found) = pictures.iter().position(place).filter(is_part) {
            return Some(address(found));
        }
        let inside = (scheme.as_deref() == Some("data")).then(|| data(source));
        if let Some(picture) = inside.flatten().filter(Picture::is_drawn) {
            self.inside.push(picture);
            return Some(address(pictures.len() + self.inside.len() - 1));
        }
        let Some(id) = source.get(4..).filter(|_| scheme.as_deref() == Some("cid")) else {
            match scheme.as_deref() {
                None if source.is_empty() => {}
                // It is a name on the page that the mail was copied from.
                None if !source.starts_with("//") => self.lost.push(source.into()),
                Some("data" | "file") => self.lost.push(String::new()),
                _ => self.on_servers += 1,
            }
            return None;
        };
        let id = percent_decoded(id);
        let found = pictures.iter().position(|picture| picture.id == id);
        let found = found.filter(is_part);
        if found.is_none() {
            self.lost.push(id);
        }
        found.map(address)
    }

    /// The library reads rules for an element, for classes, and for both.
    fn sheet(&mut self, css: &str) {
        let css = without_comments(css);
        let mut rules = String::new();
        for (selectors, declared) in flat_rules(&css) {
            let is_simple = |selector: &&str| {
                let name = |sign: char| sign.is_alphanumeric() || "-_.*".contains(sign);
                !selector.is_empty() && selector.chars().all(name)
            };
            let selectors: Vec<_> = selectors
                .split(',')
                .map(str::trim)
                .filter(is_simple)
                .collect();
            let declared = declarations(declared);
            if !selectors.is_empty() && !declared.is_empty() {
                let _ = write!(rules, "{}{{{declared}}}", selectors.join(","));
            }
        }
        if !rules.is_empty() {
            let _ = write!(self.html, "<style>{rules}</style>");
        }
    }
}

/// Whether the letters before and after it are two words.
fn is_border(name: &str) -> bool {
    BLOCKS.contains(&name) || BORDERS.contains(&name)
}

/// `data:image/png;base64,...`
fn data(source: &str) -> Option<Picture> {
    let (kind, content) = source.split_once(',')?;
    if !kind.trim_end().to_ascii_lowercase().ends_with(";base64") {
        return None;
    }
    let mut content = percent_decoded(content);
    content.retain(|sign| !sign.is_ascii_whitespace());
    let padding = DecodePaddingMode::Indifferent;
    let config = GeneralPurposeConfig::new().with_decode_padding_mode(padding);
    let content = GeneralPurpose::new(&alphabet::STANDARD, config).decode(content);
    Some(Picture {
        id: String::new(),
        place: String::new(),
        content: content.ok()?,
    })
}

/// `quote` is the number of open quotes if this is one. The library would center it and make
/// it italic, and it does not add the margins of boxes inside each other.
fn own_attributes(tag: &Tag<'_>, quote: Option<usize>) -> Vec<(String, String)> {
    let mut own: Vec<(String, String)> = Vec::new();
    let mut style = String::new();
    for (name, value) in tag.attributes() {
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "style" => style.push_str(&declarations(&value)),
            // The style of the element itself comes later, so it wins.
            "text" if tag.name == "body" => {
                let color = plain(&value).map(|value| format!("color:{};", color(value)));
                style.insert_str(0, &color.unwrap_or_default());
            }
            known if ATTRIBUTES.contains(&known) => {
                let value = plain(&value).filter(|value| !value.is_empty());
                let is_color = ["bgcolor", "color"].contains(&known);
                own.extend(value.map(|value| (name, if is_color { color(value) } else { value })));
            }
            _ => {}
        }
    }
    if let Some(depth) = quote {
        let _ = write!(style, "margin-left:{}pt;", 20 * depth.min(DEEPEST_QUOTE));
    }
    own.extend((!style.is_empty()).then(|| ("style".into(), style)));
    own
}

/// Old programs left out the first sign of a number.
fn color(value: String) -> String {
    let is_number = value.len() == 6 && value.bytes().all(|sign| sign.is_ascii_hexdigit());
    if is_number {
        format!("#{value}")
    } else {
        value
    }
}

/// Some elements only have another name here.
fn own_name(name: &str) -> &str {
    match name {
        "listing" | "plaintext" | "textarea" | "xmp" => "pre",
        "blockquote" | "fieldset" | "form" | "option" => "div",
        "q" | "abbr" | "acronym" | "label" => "span",
        name => name,
    }
}

pub fn write_tag(html: &mut String, name: &str, attributes: &[(String, String)]) {
    let _ = write!(html, "<{name}");
    for (name, value) in attributes {
        let _ = write!(html, " {name}=\"{}\"", escape(value));
    }
    html.push('>');
}

/// A value without a sign that could begin an address, a function or a command.
fn plain(value: &str) -> Option<String> {
    let is_plain = |sign: char| sign.is_alphanumeric() || " #%.,-+_'\"".contains(sign);
    let value = value.trim();
    (value.len() <= LONGEST_VALUE && value.chars().all(is_plain)).then(|| value.into())
}

/// Writes the declarations new that are in the list.
fn declarations(css: &str) -> String {
    let mut kept = String::new();
    for declaration in css.split(';') {
        let Some((name, value)) = declaration.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        if value.len() > LONGEST_VALUE {
            continue;
        }
        if name == "font" {
            kept.push_str(&declarations(&font(value)));
        }
        if !STYLES.contains(&name.as_str()) {
            continue;
        }
        let words: Vec<_> = words(value).into_iter().map(own_word).collect();
        // A background can have a picture and a color.
        let value: Vec<_> = if name == "background" {
            words.into_iter().flatten().collect()
        } else {
            words.into_iter().collect::<Option<_>>().unwrap_or_default()
        };
        if !value.is_empty() {
            let _ = write!(kept, "{name}:{};", value.join(" "));
        }
    }
    kept
}

/// The parts of the short form `font: bold 12px/1.4 Arial`, which the library does not
/// read. A part that is not there gets its usual value.
fn font(value: &str) -> String {
    let value = value.replace(" /", "/").replace("/ ", "/");
    let (value, end) = match value.trim_end().strip_suffix("!important") {
        Some(value) => (value, " !important"),
        None => (&*value, ""),
    };
    let words = words(value);
    let is_size = |word: &&str| {
        let size = word.split('/').next().unwrap_or_default();
        let is_number = size.starts_with(|sign: char| sign.is_ascii_digit() || sign == '.');
        is_number && size.ends_with(|sign: char| sign.is_ascii_alphabetic() || sign == '%')
            || SIZES.contains(&size.to_ascii_lowercase().as_str())
    };
    let mut parts = words.splitn(2, is_size);
    let (Some(before), Some(family)) = (parts.next(), parts.next()) else {
        // It is a name such as `menu`.
        return String::new();
    };
    let size = words.get(before.len()).copied().unwrap_or_default();
    let (size, height) = size.split_once('/').unwrap_or((size, "normal"));
    let mut style = "normal";
    let mut weight = "normal";
    for word in before {
        match word.to_ascii_lowercase().as_str() {
            "italic" | "oblique" => style = word,
            "normal" | "small-caps" => {}
            _ => weight = word,
        }
    }
    let family = family.join(" ");
    format!(
        "font-style:{style}{end};font-weight:{weight}{end};font-size:{size}{end};\
         line-height:{height}{end};font-family:{family}{end}"
    )
}

/// The words of a value. What is in brackets belongs to the word before them.
fn words(value: &str) -> Vec<&str> {
    let mut depth = 0_usize;
    let is_end = |sign: char| {
        match sign {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && sign.is_whitespace()
    };
    value
        .split(is_end)
        .filter(|word| !word.is_empty())
        .collect()
}

fn own_word(word: &str) -> Option<String> {
    let Some((function, rest)) = word.split_once('(') else {
        // `!important` is the only one with this sign.
        let own = plain(word.trim_start_matches('!'));
        return own.map(|own| {
            if word.starts_with('!') {
                format!("!{own}")
            } else {
                own
            }
        });
    };
    let function = function.to_ascii_lowercase();
    let numbers = rest.strip_suffix(')')?;
    let is_number = |sign: char| sign.is_ascii_alphanumeric() || " .,%/-+".contains(sign);
    let is_color = COLORS.contains(&function.as_str()) && numbers.chars().all(is_number);
    is_color.then(|| format!("{function}({numbers})"))
}

fn without_comments(css: &str) -> String {
    let mut parts = css.split("/*");
    let mut kept = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        kept.push(' ');
        kept.push_str(part.split_once("*/").map_or("", |(_, rest)| rest));
    }
    // Old programs hide a sheet like this from older ones.
    kept.replace("<!--", " ").replace("-->", " ")
}

/// The rules outside of blocks such as `@media`, which are for other screens.
fn flat_rules(css: &str) -> Vec<(&str, &str)> {
    let mut rules = Vec::new();
    let mut depth = 0_usize;
    let mut outside = 0;
    let mut inside = 0;
    for (place, sign) in css.char_indices() {
        match sign {
            '{' => {
                depth += 1;
                if depth == 1 {
                    inside = place + 1;
                }
            }
            '}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    let selectors = css
                        .get(outside..inside.saturating_sub(1))
                        .unwrap_or_default();
                    let selectors = selectors.rsplit(';').next().unwrap_or_default().trim();
                    let declared = css.get(inside..place).unwrap_or_default();
                    if !selectors.starts_with('@') && !declared.contains('{') {
                        rules.push((selectors, declared));
                    }
                    outside = place + 1;
                }
            }
            _ => {}
        }
    }
    rules
}

/// A person can click on it, and nothing loads it.
pub fn link(address: String) -> Option<String> {
    let address = address.trim();
    let (scheme, _) = address.split_once(':')?;
    let scheme = scheme.to_ascii_lowercase();
    let is_clean = !address
        .chars()
        .any(|sign| sign.is_control() || sign.is_whitespace());
    (is_clean && ["http", "https", "mailto"].contains(&scheme.as_str())).then(|| address.into())
}

fn percent_decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let code = after.get(..2).filter(|_| *first == b'%');
        let code = code.and_then(|code| std::str::from_utf8(code).ok());
        let code = code.and_then(|code| u8::from_str_radix(code, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() {
            after.get(2..).unwrap_or_default()
        } else {
            after
        };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleaned(html: &str, pictures: &[Picture]) -> Cleaned {
        let mut cleaned = Cleaned::default();
        cleaned.add(html, pictures);
        cleaned
    }

    fn words(text: &str) -> String {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn the_look_of_a_message_stays() {
        for html in [
            "<p align=\"center\">One <b>two</b> <font color=\"#ff0000\" size=\"2\">three</font></p>",
            "<table width=\"600\" border=\"1\"><tr><td colspan=\"2\" bgcolor=\"white\">x</td></tr></table>",
            "<ol start=\"3\"><li>x</li></ol><hr>",
            "<p style=\"color:rgb(1, 2, 3);font-family:&quot;Segoe UI&quot;, Arial;margin:0 auto;\">x</p>",
            "<p style=\"color:red !important;\">5 &lt; 6 &amp; 7</p>",
            "<a href=\"https://a.test/x?a=1&amp;b=2\">x</a><a href=\"mailto:a@b.test\">y</a>",
        ] {
            assert_eq!(cleaned(html, &[]).html, html);
        }
    }

    #[test]
    fn what_is_not_in_the_list_is_left_out_and_its_words_stay() {
        for (html, wanted) in [
            (
                "<abbr title=\"x\">a</abbr><custom-tag>b</custom-tag>",
                "<span>a</span>b",
            ),
            ("<p data-id=\"7\" lang=\"en\">a</p><!-- b -->", "<p>a</p>"),
            (
                "<p style=\"position:fixed;color:red;top:0\">a</p>",
                "<p style=\"color:red;\">a</p>",
            ),
            ("<a href=\"ftp://a.test\">a</a>", "<a>a</a>"),
            (
                "<body text=\"FFFFFF\" bgcolor=\"000000\" style=\"margin:0\">a</body>",
                "<body bgcolor=\"#000000\" style=\"color:#FFFFFF;margin:0;\">a</body>",
            ),
            ("<xmp>a <b></xmp>", "<pre>a &lt;b&gt;</pre>"),
        ] {
            assert_eq!(cleaned(html, &[]).html, wanted, "{html}");
        }
    }

    /// Word sets the space after each point of a list like this. In the font of the point,
    /// a space without a break is another sign.
    #[test]
    fn the_short_form_of_a_font_is_written_out() {
        for (short, long) in [
            (
                "7.0pt \"Times New Roman\"",
                "font-style:normal;font-weight:normal;font-size:7.0pt;line-height:normal;\
                 font-family:\"Times New Roman\";",
            ),
            (
                "italic small-caps bold 12px / 1.4 Arial, sans-serif !important",
                "font-style:italic !important;font-weight:bold !important;\
                 font-size:12px !important;line-height:1.4 !important;\
                 font-family:Arial, sans-serif !important;",
            ),
            (
                "600 Large x",
                "font-style:normal;font-weight:600;font-size:Large;line-height:normal;\
                 font-family:x;",
            ),
            ("menu", ""),
            (
                "url(x) 12px url(y)",
                "font-style:normal;font-size:12px;line-height:normal;",
            ),
        ] {
            assert_eq!(declarations(&format!("font:{short}")), long, "{short}");
        }
        let sheet = cleaned("<style>p{font:9pt x;color:red}</style>", &[]).html;
        assert!(sheet.contains("font-size:9pt;"), "{sheet}");
        assert!(
            sheet.ends_with("font-family:x;color:red;}</style>"),
            "{sheet}"
        );
    }

    /// The library would center it and make it italic.
    #[test]
    fn a_quote_is_a_box_with_a_margin() {
        let quote = "<blockquote style=\"margin:0 0 0 .8ex;border-left:1px solid\">a</blockquote>";
        assert_eq!(
            cleaned(quote, &[]).html,
            "<div style=\"margin:0 0 0 .8ex;border-left:1px solid;margin-left:20pt;\">a</div>"
        );
        let deep = cleaned(&"<blockquote>".repeat(9), &[]).html;
        let step = |size: usize| deep.matches(&format!("margin-left:{size}pt")).count();
        assert_eq!(
            [step(20), step(40), step(100), step(120)],
            [1, 1, 5, 0],
            "{deep}"
        );
        let after = cleaned(&"<blockquote>a</blockquote>".repeat(9), &[]).html;
        assert_eq!(after.matches("margin-left:20pt").count(), 9, "{after}");
    }

    #[test]
    fn a_picture_can_be_in_the_html_or_have_its_old_address() {
        let picture = Picture {
            id: String::new(),
            place: "http://a.test/a.png".into(),
            content: b"GIF89a".to_vec(),
        };
        let cleaned = cleaned(
            "<img src=\" http://a.test/a.png\"><img src=\"http://a.test/b.png\">\
             <img src=\"data:image/gif;base64,R0lG\n ODlh%41A\"><img src=\"DATA:;BASE64,R0lGODk=\">\
             <img src=\"data:image/svg+xml;base64,PHN2Zz4=\"><img src=\"data:image/gif,GIF89a\">\
             <img src=\"data:image/gif;base64,***\">",
            &[picture],
        );
        let sources: Vec<_> = cleaned.html.split("part-").skip(1).collect();
        assert_eq!(
            sources,
            [
                "0\"><img alt=\"\"><img alt=\"\" src=\"",
                "1\"><img alt=\"\" src=\"",
                "2\"><img alt=\"\"><img alt=\"\"><img alt=\"\">"
            ]
        );
        assert_eq!(cleaned.inside.len(), 2);
        assert_eq!(cleaned.inside[0].content, b"GIF89a\0");
        assert_eq!((cleaned.on_servers, cleaned.lost.len()), (1, 3));
    }

    #[test]
    fn only_a_border_divides_words() {
        for (html, wanted) in [
            ("00340<wbr>434161094<wbr>023501", "00340434161094023501"),
            (
                "<nobr>AB-12</nobr>34 <time>5</time>6<bdi>7</bdi>",
                "AB-1234 567",
            ),
            (
                "<st1:City w:st=\"on\">Köln</st1:City>, <o:p></o:p>x",
                "Köln, x",
            ),
            ("a<img alt=\"b\">c<!-- d -->e<unknown>f", "acef"),
            ("a<br>b<hr>c<p>d</p>e<td>f<li>g", "a b c d e f g"),
            ("<option>a</option><option>b<title>c</title>d", "a b c d"),
            (
                "<button>Yes</button><button>No</button>x<noscript>y</noscript>",
                "Yes No x y",
            ),
        ] {
            assert_eq!(words(&cleaned(html, &[]).text), wanted, "{html}");
        }
    }

    /// Reads the new HTML by strict rules of its own: a name, attributes in quotes, and no
    /// sign in a text or a value that could begin something.
    fn check(html: &str) {
        let known = |name: &str| {
            [BLOCKS, INLINE, EMPTY]
                .iter()
                .any(|list| list.contains(&name))
                || name == "style"
        };
        let mut parts = html.split('<');
        assert!(!parts.next().unwrap().contains('>'), "{html}");
        for part in parts {
            let (tag, text) = part.split_once('>').expect("a tag ends");
            assert!(!text.contains('>'), "{part}");
            if let Some(name) = tag.strip_prefix('/') {
                assert!(known(name), "{part}");
                continue;
            }
            let (name, mut rest) = tag.split_once(' ').unwrap_or((tag, ""));
            assert!(known(name), "{part}");
            while !rest.is_empty() {
                let (name, after) = rest.split_once("=\"").expect("an attribute has a value");
                let (value, after) = after.split_once('"').expect("a value ends");
                let value = unescape(value);
                let is_known = match name {
                    "href" => ["http:", "https:", "mailto:"]
                        .iter()
                        .any(|scheme| value.to_ascii_lowercase().starts_with(scheme)),
                    "src" => value
                        .strip_prefix("part-")
                        .is_some_and(|number| number.parse::<usize>().is_ok()),
                    "style" => is_simple(&value),
                    "alt" => true,
                    name => ATTRIBUTES.contains(&name) && is_simple(&value),
                };
                assert!(is_known, "{part}");
                rest = after.strip_prefix(' ').unwrap_or(after);
            }
            if name == "style" {
                assert!(is_simple(text), "{part}");
            }
        }
    }

    /// Brackets are there only for colors.
    fn is_simple(css: &str) -> bool {
        let mut before = css.split('(');
        before.next_back();
        !css.contains(['<', '>', '@', '\\', '/'])
            && before.all(|text| COLORS.iter().any(|color| text.ends_with(color)))
    }

    /// Invented mails that try to load or to start something. The addresses lead nowhere.
    const HOSTILE: &[&str] = &[
        "<script>x('http://a.test/1')</script><script src=//a.test/2></script><p onclick=\"x()\">a</p>",
        "<img src='http://a.test/3'><img srcset='http://a.test/4 1x'><input type=image src='/5'>",
        "<video poster='http://a.test/6'><audio src=x><embed src=x><object data='http://a.test/7'>",
        "<body background='http://a.test/8'><td background=\"http://a.test/9\"><image src=x>",
        "<img src='ht&#x09;tp://a.test/x'><img src='&#104;ttp://a.test/x'><img src='//a.test/x'>",
        "<link rel=stylesheet href='http://a.test/a.css'><base href='http://a.test/'>",
        "<meta http-equiv=refresh content='0;url=http://a.test/'><iframe srcdoc='<img src=x>'>",
        "<style>@import url(http://a.test/b.css); p{background:url(http://a.test/c)} \
         @font-face{src:url(d)} p:before{content:url(e)} a{b:c}</style\n><p>a",
        "<p style=\"background:url(http://a.test/f) red;width:expression(x())\">a</p>",
        "<p style=\"background:u\\72l(x);color:rgb(url(x));behavior:url(x)\">a</p>",
        "<p style='background:url/**/(x);font:12px url(x)'>a</p><style></style><script>x</script>",
        "<img src='file:///etc/passwd'><img src='/etc/passwd'><img src='part-0'><img src='cid:part-0'>",
        "<a href='javascript:x()'>a</a><a href=' jAvA&#10;script:x()'>b</a><a href='data:x,y'>c</a>",
        "<a href='https://a.test/&quot;&gt;&lt;script&gt;'>a</a><a href='file:///etc/passwd'>b</a>",
        "<p title='></p><script>x</script>'>a</p><scr<script>ipt>b</scr</script>ipt>",
        "<!--><script>a</script>--><!-- --!><script>b</script>--><![CDATA[<script>c</script>]]>",
        "<svg><style><img src=x onerror=1></style><image href='file:///x'/><foreignObject><p>a",
        "<math><mtext><table><mglyph><style><!--</style><img title='--&gt;&lt;img src=1&gt;'>",
        "<xmp></xmp><script>a</script></xmp><textarea></textarea><script>b</script></textarea>",
        "<title><script>a</script></title><template><p>b</p></template><noembed><script>c",
        "<p a='\"' b=\"'\" class='\"><script>a</script>'>b</p><p/onclick=x>c</p><p style='color:red",
        "<img alt='\"><script>x</script>' src=cid:own@x><font face='\"><img src=x>' color=\"'>\">",
        "<P STYLE=COLOR:RED CLASS=\"a{}</style><script>\">a</P><plaintext><script>x</script>",
        "a\0b<im\0g src=x><\0script>x</script\0><p\u{b}onclick=x>\u{202e}c</p><%3Cscript%3E>",
    ];

    /// Pieces of these mails, cut anywhere and joined, find more than somebody can write.
    #[test]
    fn nothing_but_the_lists_gets_through() {
        let pictures = [Picture {
            id: "own@x".into(),
            place: "http://a.test/3".into(),
            content: b"GIF89a".to_vec(),
        }];
        for html in HOSTILE {
            check(&cleaned(html, &pictures).html);
        }
        // The same numbers in each run.
        let mut state = 4711_u64;
        let mut below = |end: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(state >> 33).unwrap() % end
        };
        for _ in 0..20_000 {
            let mut html = String::new();
            for _ in 0..3 {
                let signs: Vec<char> = HOSTILE[below(HOSTILE.len())].chars().collect();
                let start = below(signs.len());
                let end = start + below(signs.len() - start) + 1;
                html.extend(&signs[start..end]);
            }
            let result = std::panic::catch_unwind(|| check(&cleaned(&html, &pictures).html));
            assert!(result.is_ok(), "{html}");
        }
    }

    #[test]
    fn a_style_sheet_keeps_its_simple_rules() {
        let html = "<style><!-- p, td.price, .a > .b { color: red; top: 0 } /* a note */\n\
            @media print { p { color: blue } } @charset \"x\"; .c { background: #fff } --></style>";
        assert_eq!(
            cleaned(html, &[]).html,
            "<style>p,td.price{color:red;}.c{background:#fff;}</style>"
        );
    }

    #[test]
    fn the_text_has_each_word_once_and_no_signs_of_the_html() {
        let html = "<html><head><title>The &amp; title</title><style>p { color: red }</style></head>\
            <body><h1>Head</h1><p>inter<b>nal</b><br>next&nbsp;&euro;</p><table><tr><td>c1</td>\
            <td>c2</td></tr></table><img src=\"cid:x\" alt=\"A box\"><div>last</div></body></html>";
        let cleaned = cleaned(html, &[]);
        assert_eq!(
            words(&cleaned.text),
            "The & title Head internal next € c1 c2 last"
        );
        assert_eq!(words(&cleaned.shown), "Head internal next € c1 c2 last");
    }

    #[test]
    fn a_picture_comes_only_from_the_mail() {
        let picture = |id: &str, content: &[u8]| Picture {
            place: String::new(),
            id: id.into(),
            content: content.into(),
        };
        let pictures = [
            picture("text@b.test", b"Only words"),
            picture("a box@b.test", b"\x89PNG\r\n\x1a\n and more"),
        ];
        let html = "<img src=\"cid:a%20box@b.test\"><img src=\"cid:text@b.test\">\
            <img src=\"CID:other@b.test\"><img src=\"images/logo.png\">\
            <img src=\"https://a.test/logo.png\"><img src=\"//a.test/logo.png\"><img>";
        let cleaned = cleaned(html, &pictures);
        assert_eq!(
            cleaned.html,
            format!(
                "<img alt=\"\" src=\"part-1\">{}",
                "<img alt=\"\">".repeat(6)
            )
        );
        assert_eq!(
            cleaned.lost,
            ["text@b.test", "other@b.test", "images/logo.png"]
        );
        assert_eq!(cleaned.on_servers, 2);
    }
}
