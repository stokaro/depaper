//! Reads `content.xml` in one pass. A table can have a million rows, so only one
//! row at a time is a tree of elements.

use craft_odf::NAMESPACES;
use craft_xml::{Canonical, El, Error, Event, Events, Node, Options, to_utf8};

/// The elements and texts of one row, or of another part that is a tree.
const MOST_NODES: usize = 1_000_000;

/// How far a part of the file was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Whole,
    /// There is a mistake, or the file ends too early.
    Damaged,
    /// There is more behind a limit.
    TooLarge,
    UnsupportedEncoding,
}

impl From<Error> for End {
    fn from(error: Error) -> Self {
        if error.is_limit() {
            Self::TooLarge
        } else {
            Self::Damaged
        }
    }
}

/// The parts of the document, in the order of the file.
pub enum Part {
    /// Fonts and styles, before the first table.
    Styles(El),
    /// A table, or a group of rows or columns begins. The element has no children.
    Start(El),
    End(String),
    /// A row, a column or another part of a table, complete.
    Whole(El),
}

/// These have parts that come one by one.
const OPEN: [&str; 11] = [
    "office:document-content",
    "office:document",
    "office:body",
    "office:spreadsheet",
    "table:table",
    "table:table-rows",
    "table:table-row-group",
    "table:table-header-rows",
    "table:table-columns",
    "table:table-column-group",
    "table:table-header-columns",
];

/// Gives each part to `each`, up to the end, a mistake or a limit.
pub fn read(content: &[u8], mut each: impl FnMut(Part)) -> End {
    let names = Canonical::new(NAMESPACES);
    let options = Options::canonical(&names);
    let text = to_utf8(content);
    if !supported_encoding(&text) {
        return End::UnsupportedEncoding;
    }
    let mut events = options.events(&text);
    let mut has_root = false;
    let mut depth = 0_usize;
    loop {
        match events.next() {
            Ok(Some(Event::Start { name, attrs })) => {
                has_root = true;
                let element = El {
                    name,
                    attrs,
                    children: Vec::new(),
                };
                if OPEN.contains(&element.name.as_str()) {
                    depth += 1;
                    each(Part::Start(element));
                    continue;
                }
                let is_style = matches!(
                    element.name.as_str(),
                    "office:font-face-decls" | "office:automatic-styles"
                );
                let whole = match tree(&mut events, element) {
                    Ok(whole) => whole,
                    Err(end) => return end,
                };
                each(if is_style {
                    Part::Styles(whole)
                } else {
                    Part::Whole(whole)
                });
            }
            Ok(Some(Event::End { name })) => {
                depth = depth.saturating_sub(1);
                each(Part::End(name));
            }
            Ok(Some(_)) => {}
            Ok(None) if has_root && depth == 0 => return End::Whole,
            Ok(None) => return End::Damaged,
            Err(error) => return error.into(),
        }
    }
}

/// The XML reader handles UTF-8 and converts UTF-16 before it reads the declaration.
fn supported_encoding(text: &[u8]) -> bool {
    if std::str::from_utf8(text).is_err() {
        return false;
    }
    let mut reader = quick_xml::Reader::from_reader(text);
    let Ok(quick_xml::events::Event::Decl(declaration)) = reader.read_event() else {
        return true;
    };
    declaration.encoding().is_none_or(|encoding| {
        encoding.is_ok_and(|encoding| {
            let names = ["UTF-8", "UTF-16", "UTF-16BE", "UTF-16LE"];
            names.iter().any(|name| encoding.eq_ignore_ascii_case(name))
                || (encoding.eq_ignore_ascii_case("US-ASCII") && text.is_ascii())
        })
    })
}

/// The rest of an element.
fn tree(events: &mut Events<'_, '_>, root: El) -> Result<El, End> {
    let mut open = vec![root];
    let mut nodes = 0;
    loop {
        nodes += 1;
        if nodes > MOST_NODES {
            return Err(End::TooLarge);
        }
        match events.next()?.ok_or(End::Damaged)? {
            Event::Start { name, attrs } => open.push(El {
                name,
                attrs,
                children: Vec::new(),
            }),
            Event::End { .. } => {
                let done = open.pop().ok_or(End::Damaged)?;
                match open.last_mut() {
                    Some(parent) => parent.children.push(Node::El(done)),
                    None => return Ok(done),
                }
            }
            Event::Text(text) | Event::CData(text) => {
                let last = open.last_mut().ok_or(End::Damaged)?;
                last.children.push(Node::Text(text));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_a_tree_and_a_table_is_not() {
        let names: String = NAMESPACES
            .iter()
            .map(|(name, address)| format!(r#" xmlns:{name}="{address}""#))
            .collect();
        let whole = format!(
            "<office:document-content{names}><office:body><office:spreadsheet>\
             <table:table table:name=\"a\"><table:table-header-rows><table:table-row>\
             <table:table-cell><text:p>x</text:p></table:table-cell></table:table-row>\
             </table:table-header-rows></table:table></office:spreadsheet></office:body>\
             </office:document-content>"
        );
        let parts = |content: &str| {
            let mut parts = Vec::new();
            let end = read(content.as_bytes(), |part| {
                parts.push(match part {
                    Part::Styles(it) => format!("styles {}", it.name),
                    Part::Start(it) => format!("+{}", it.name),
                    Part::End(name) => format!("-{name}"),
                    Part::Whole(it) => format!("{} {}", it.name, it.deep_text()),
                });
            });
            (parts, end)
        };
        let (found, end) = parts(&whole);
        assert_eq!(end, End::Whole);
        assert_eq!(
            found[3..7],
            [
                "+table:table",
                "+table:table-header-rows",
                "table:table-row x",
                "-table:table-header-rows"
            ]
        );
        let half = &whole[..whole.find("</table:table-row>").unwrap()];
        let (found, end) = parts(half);
        assert_eq!(end, End::Damaged);
        assert_eq!(found.last().unwrap(), "+table:table-header-rows");
    }
}
