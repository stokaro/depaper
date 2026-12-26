//! The parts of a file as trees of elements.

use craft_odf::NAMESPACES;
use craft_xml::{Canonical, El, Limits, Node, Options};

use crate::values::saved;

/// A tree needs about 300 bytes for each element, and the process has 1 GB.
const LIMITS: Limits = Limits {
    max_nodes: 1_500_000,
    max_attrs_total: 3_000_000,
    ..Limits::DEFAULT
};

/// A part up to its first mistake. Nothing if there is not even a first element.
pub struct Part {
    pub root: Option<El>,
    /// The part goes on, but it is too large or too deep to read more of it.
    pub is_cut: bool,
    /// False if a limit or a mistake in the part ends it early.
    pub is_whole: bool,
}

/// The names have the usual prefixes, whatever the file has.
pub fn read(content: &[u8]) -> Part {
    let names = Canonical::new(NAMESPACES);
    let read = |strict_end_tags: bool| {
        let options = Options {
            strict_end_tags,
            ..Options::canonical(&names).with_limits(LIMITS)
        };
        options.parse_streaming_partial(content, &[], |_| Ok::<(), craft_xml::Error>(()))
    };
    let (mut root, mut error) = read(true);
    // A wrong end of an element is no reason to lose what follows. The mistake counts
    // all the same.
    if matches!(&error, Some(error) if !error.is_limit()) {
        let again = read(false);
        root = again.0;
        error = again.1.or(error);
    }
    if let Some(root) = &mut root {
        complete(root);
    }
    Part {
        root,
        is_whole: error.is_none(),
        is_cut: error.is_some_and(|error| error.is_limit()),
    }
}

/// Gives a text to the cells and fields that have only a value.
fn complete(element: &mut El) {
    let is_cell = matches!(
        element.name.as_str(),
        "table:table-cell" | "table:covered-table-cell"
    );
    let is_field = element.name.starts_with("text:")
        && !element.name.ends_with("-decl")
        && element.attr("text:display") != Some("none");
    if (is_cell || is_field)
        && element.deep_text().trim().is_empty()
        && element.elements().next().is_none()
        && let Some(text) = saved(element)
    {
        let text = Node::Text(text);
        element.children = if is_cell {
            vec![Node::El(El {
                name: "text:p".into(),
                attrs: Vec::new(),
                children: vec![text],
            })]
        } else {
            vec![text]
        };
        return;
    }
    for child in &mut element.children {
        if let Node::El(child) = child {
            complete(child);
        }
    }
}

/// A tree from the text of a test, which has no declarations of prefixes.
#[cfg(test)]
pub fn parse(content: &[u8]) -> Option<El> {
    craft_xml::parse(content).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_without_its_end_is_not_whole() {
        for (text, is_whole) in [
            ("<a><b/><c>1</c></a>", true),
            ("<a><b/><c>1</c></a> ", true),
            ("<a><b/><c>1</c>", false),
            ("<a><b/><c>1", false),
            ("<a><b/><c>1</c", false),
            ("<a><b/><c></d>1</a>", false),
        ] {
            let part = read(text.as_bytes());
            assert_eq!((part.is_whole, part.is_cut), (is_whole, false), "{text}");
            let root = part.root.unwrap();
            assert_eq!(root.elements().count(), 2, "{text}");
            assert_eq!(root.deep_text(), "1", "{text}");
        }
    }

    #[test]
    fn a_value_without_a_text_gets_one() {
        let names = NAMESPACES.iter();
        let names: String = names
            .map(|(name, address)| format!(r#" xmlns:{name}="{address}""#))
            .collect();
        for (element, text) in [
            (
                r#"table:table-cell office:value-type="float" office:value="12.5""#,
                "12.5",
            ),
            (
                r#"table:table-cell office:value-type="percentage" office:value="0.5""#,
                "50%",
            ),
            (
                r#"table:table-cell office:value-type="currency" office:value="3" office:currency="EUR""#,
                "3 EUR",
            ),
            (
                r#"table:table-cell office:value-type="string" office:string-value="One""#,
                "One",
            ),
            (
                r#"table:table-cell office:date-value="2024-02-03T10:15:00""#,
                "2024-02-03 10:15:00",
            ),
            (
                r#"table:table-cell office:time-value="PT01H05M00S""#,
                "01:05:00",
            ),
            (
                r#"text:date text:date-value="2024-02-03T10:15:00""#,
                "2024-02-03",
            ),
            (
                r#"text:time text:time-value="2024-02-03T10:15:00""#,
                "10:15:00",
            ),
            (r#"text:expression office:value="7""#, "7"),
            (
                r#"text:variable-set text:display="none" office:value="7""#,
                "",
            ),
            (r#"text:user-field-decl office:value="7""#, ""),
            ("table:table-cell", ""),
        ] {
            let part = read(format!("<x{names}><{element}/></x>").as_bytes());
            assert_eq!(part.root.unwrap().deep_text(), text, "{element}");
        }
        let cell =
            r#"<table:table-cell office:value="1.234"><text:p>1.23</text:p></table:table-cell>"#;
        let part = read(format!("<x{names}>{cell}</x>").as_bytes());
        assert_eq!(part.root.unwrap().deep_text(), "1.23");
    }
}
