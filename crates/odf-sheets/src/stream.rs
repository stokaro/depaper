//! Reads `content.xml` in one pass. A table can have a million rows, so only one
//! row at a time is a tree of elements.

use craft_odf::NAMESPACES;
use craft_xml::{Canonical, El, Event, Events, Node, Options, to_utf8};

/// The elements and texts of one row, or of another part that is a tree.
const MOST_NODES: usize = 1_000_000;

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

/// Gives each part to `each`. False if the file ends too early, or goes on
/// behind a mistake or a limit.
pub fn read(content: &[u8], mut each: impl FnMut(Part)) -> bool {
    let names = Canonical::new(NAMESPACES);
    let options = Options::canonical(&names);
    let text = to_utf8(content);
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
                let Some(whole) = tree(&mut events, element) else {
                    return false;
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
            Ok(None) => return has_root && depth == 0,
            Err(_) => return false,
        }
    }
}

/// The rest of an element. Nothing if it does not end, or is too large.
fn tree(events: &mut Events<'_, '_>, root: El) -> Option<El> {
    let mut open = vec![root];
    let mut nodes = 0;
    loop {
        nodes += 1;
        if nodes > MOST_NODES {
            return None;
        }
        match events.next().ok()?? {
            Event::Start { name, attrs } => open.push(El {
                name,
                attrs,
                children: Vec::new(),
            }),
            Event::End { .. } => {
                let done = open.pop()?;
                match open.last_mut() {
                    Some(parent) => parent.children.push(Node::El(done)),
                    None => return Some(done),
                }
            }
            Event::Text(text) | Event::CData(text) => {
                open.last_mut()?.children.push(Node::Text(text));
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
            let is_whole = read(content.as_bytes(), |part| {
                parts.push(match part {
                    Part::Styles(it) => format!("styles {}", it.name),
                    Part::Start(it) => format!("+{}", it.name),
                    Part::End(name) => format!("-{name}"),
                    Part::Whole(it) => format!("{} {}", it.name, it.deep_text()),
                });
            });
            (parts, is_whole)
        };
        let (found, is_whole) = parts(&whole);
        assert!(is_whole);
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
        let (found, is_whole) = parts(half);
        assert!(!is_whole);
        assert_eq!(found.last().unwrap(), "+table:table-header-rows");
    }
}
