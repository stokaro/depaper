//! The properties inside a PDF, for a user who looks at the details of a file.
//!
//! They are an XMP packet: a text in the format RDF/XML. qpdf finds it in every
//! kind of PDF. It only reads, and does not write the whole file again.

use std::path::Path;

use resvg::usvg::roxmltree::{Document, Node, ParsingOptions};
use serde::{Deserialize, Serialize};

use super::context::Context;
use super::qpdf;
use crate::error::{Error, Result};
use crate::pdf::{Object, Parser, Token};

const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// Real packets have some kilobytes, a few with a long history more.
pub const LARGEST_PACKET: usize = 1 << 20;

/// The reader of XML compares each attribute of an element with all others of it,
/// and looks through all names of namespaces for each element. Without these
/// limits, a small file can keep it busy for many seconds.
const MOST_ATTRIBUTES: usize = 500;
const MOST_NAMESPACES: usize = 500;
const MOST_NODES: u32 = 200_000;

/// Each property has the address of its namespace, so a short packet can become
/// a very long list. What does not fit into this many bytes is left out.
const LARGEST_LIST: usize = 1 << 20;
const MOST: usize = 2000;

/// One entry, for example `dc:title`. A value that has parts itself is empty.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Property {
    pub namespace: String,
    pub prefix: String,
    pub key: String,
    pub value: String,
}

/// A file without properties has an empty list.
pub fn read(context: &Context<'_>, input: &Path) -> Result<Vec<Property>> {
    let trailer = qpdf::object(context, input, "trailer")?;
    let Some(root) = reference(&trailer, "Root") else {
        return Ok(Vec::new());
    };
    let catalog = qpdf::object(context, input, &root)?;
    let Some(metadata) = reference(&catalog, "Metadata") else {
        return Ok(Vec::new());
    };
    let packet = qpdf::content(context, input, &metadata)?;
    let packet = std::str::from_utf8(&packet);
    let packet = packet.map_err(|_| Error::damaged("its properties are not a text in UTF-8"))?;
    of_packet(packet)
}

/// The number of the object in this entry of a dictionary, as qpdf wants it.
fn reference(dictionary: &[u8], key: &str) -> Option<String> {
    let token = Parser::of_file(dictionary).next_token().ok()??;
    let Token::Object(Object::Dictionary(dictionary)) = token else {
        return None;
    };
    let id = dictionary.get(key)?.as_reference()?;
    Some(id.to_string())
}

fn of_packet(packet: &str) -> Result<Vec<Property>> {
    if packet.len() > LARGEST_PACKET {
        return Err(Error::damaged("its properties are too long"));
    }
    let options = ParsingOptions {
        // A packet has no entities of its own.
        allow_dtd: false,
        nodes_limit: MOST_NODES,
        ..ParsingOptions::default()
    };
    // The error would have a part of the file in it, and it goes to the log.
    let unreadable = |_| Error::damaged("its properties are no XML");
    // Some programs fill the place behind the packet with zeros.
    let packet = packet.trim_end_matches('\0');
    if is_slow(packet) {
        return Err(Error::damaged("its properties have too many attributes"));
    }
    let document = Document::parse_with_options(packet, options).map_err(unreadable)?;
    let mut list = List::default();
    let tops = document.descendants();
    for top in tops.filter(|node| node.has_tag_name((RDF, "RDF"))) {
        for part in top.children().filter(Node::is_element) {
            for attribute in part.attributes() {
                let namespace = attribute.namespace().unwrap_or_default();
                list.add(part, namespace, attribute.name(), attribute.value());
            }
            for node in part.children().filter(Node::is_element) {
                let name = node.tag_name();
                list.add(
                    node,
                    name.namespace().unwrap_or_default(),
                    name.name(),
                    &value(node),
                );
            }
        }
    }
    Ok(list.properties)
}

/// No value of an attribute has a `<` in it, so all attributes of an element are
/// before the next one. The signs in a text have no quotes behind them.
fn is_slow(packet: &str) -> bool {
    let is_value = |part: &&str| part.trim_start().starts_with(['"', '\'']);
    let attributes = |element: &str| element.split('=').skip(1).filter(is_value).count();
    packet.matches("xmlns").count() > MOST_NAMESPACES
        || packet
            .split('<')
            .any(|element| attributes(element) > MOST_ATTRIBUTES)
}

#[derive(Default)]
struct List {
    properties: Vec<Property>,
    size: usize,
}

impl List {
    fn add(&mut self, node: Node<'_, '_>, namespace: &str, key: &str, value: &str) {
        // These belong to the format, and not to the file.
        if ["", RDF, XML].contains(&namespace) {
            return;
        }
        self.size += [namespace, key, value].map(str::len).iter().sum::<usize>();
        if self.size > LARGEST_LIST || self.properties.len() >= MOST {
            return;
        }
        let prefix = node.lookup_prefix(namespace).unwrap_or_default();
        self.size += prefix.len();
        let [namespace, prefix, key, value] = [namespace, prefix, key, value].map(Into::into);
        self.properties.push(Property {
            namespace,
            prefix,
            key,
            value,
        });
    }
}

/// The value of a property as one text.
fn value(node: Node<'_, '_>) -> String {
    let mut parts = node.children().filter(Node::is_element);
    let Some(first) = parts.next() else {
        let address = node.attribute((RDF, "resource"));
        return address.map_or_else(|| text(node), Into::into);
    };
    let items = first
        .children()
        .filter(|item| item.has_tag_name((RDF, "li")));
    let mut texts = items.clone().map(text);
    let name = first.tag_name();
    match (name.namespace(), name.name()) {
        (Some(RDF), "Alt") => {
            let is_default =
                |item: &Node<'_, '_>| item.attribute((XML, "lang")) == Some("x-default");
            let default = items.clone().find(is_default).map(text);
            default.or_else(|| texts.next()).unwrap_or_default()
        }
        (Some(RDF), "Seq") => texts.collect::<Vec<_>>().join(" "),
        // Without an order, a space would make one sentence of the values.
        (Some(RDF), "Bag") => texts.collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

/// The text of an element without other elements.
fn text(node: Node<'_, '_>) -> String {
    if node.children().any(|child| child.is_element()) {
        return String::new();
    }
    let texts = node.children().filter(Node::is_text);
    texts.filter_map(|text| text.text()).collect()
}

#[cfg(test)]
mod tests {
    use depaper_test_documents::{BROKEN_PROPERTIES, PROPERTIES};

    use super::*;

    fn list(packet: &str) -> Vec<(String, String)> {
        let list = of_packet(packet).unwrap().into_iter();
        let entry = |found: Property| (format!("{}:{}", found.prefix, found.key), found.value);
        list.map(entry).collect()
    }

    #[test]
    fn every_form_of_a_property_becomes_a_text() {
        let expected = [
            ("pdf:Producer", "Hollow Pine Printer"),
            ("pdf:Trapped", "False"),
            ("dc:title", "The green boat"),
            ("dc:creator", "Ada Brennan Tom Marlow"),
            ("dc:subject", "boat, paint & oars"),
            ("dc:format", "application/pdf"),
            ("dc:source", ""),
            ("dc:rights", ""),
            ("xmp:CreateDate", "2019-03-17T10:20:30+01:00"),
            ("xmp:CreatorTool", "  Writer\n of letters  "),
            ("xmpMM:DerivedFrom", ""),
            ("pine:shelf", "14"),
            ("pine:shelf", "15"),
            ("pine:page", "http://hollow-pine.example/boat"),
        ];
        let expected = expected.map(|(name, value)| (name.to_owned(), value.to_owned()));
        assert_eq!(list(PROPERTIES), expected);
        let first = &of_packet(PROPERTIES).unwrap()[0];
        assert_eq!(first.namespace, "http://ns.adobe.com/pdf/1.3/");
        // Some programs leave out the element around it, or fill the place
        // behind it.
        let start = PROPERTIES.find("<rdf:RDF").unwrap();
        let end = PROPERTIES.find("</x:xmpmeta>").unwrap();
        assert_eq!(list(&PROPERTIES[start..end]), expected);
        assert_eq!(list(&format!("\u{feff}{PROPERTIES}\n \0\0")), expected);
    }

    #[test]
    fn a_text_in_other_languages_has_a_value_too() {
        let packet = format!(
            "<r:RDF xmlns:r='{RDF}' xmlns:a='urn:a'><r:Description><a:b><r:Alt>\
             <r:li xml:lang='de'>Boot</r:li><r:li xml:lang='fr'>bateau</r:li></r:Alt></a:b>\
             <a:c><r:Alt/></a:c><a:d><r:Seq><r:li><a:e>1</a:e></r:li></r:Seq></a:d>\
             <a:f><![CDATA[<g>]]> &#38; h</a:f></r:Description></r:RDF>"
        );
        let expected = [
            ("a:b", "Boot"),
            ("a:c", ""),
            ("a:d", ""),
            ("a:f", "<g> & h"),
        ];
        let expected = expected.map(|(name, value)| (name.to_owned(), value.to_owned()));
        assert_eq!(list(&packet), expected);
    }

    #[test]
    fn a_broken_packet_is_an_error() {
        let copies = "<!DOCTYPE a [<!ENTITY b 'cc'><!ENTITY d '&b;&b;'>]><a>&d;</a>";
        for packet in [
            "",
            "no XML",
            BROKEN_PROPERTIES,
            copies,
            &"<a>".repeat(100_000),
        ] {
            assert!(of_packet(packet).is_err());
        }
        assert_eq!(of_packet("<a/>").unwrap(), []);
    }

    #[test]
    fn a_short_packet_does_not_become_a_long_list() {
        let entries = "<a:b/>".repeat(100_000);
        let long = "x".repeat(100_000);
        for address in ["urn:a", &long] {
            let packet = format!(
                "<r:RDF xmlns:r='{RDF}' xmlns:a='{address}'><r:Description>{entries}\
                 </r:Description></r:RDF>"
            );
            let list = of_packet(&packet).unwrap();
            let size: usize = list.iter().map(|found| found.namespace.len()).sum();
            assert!((1..=MOST).contains(&list.len()) && size <= LARGEST_LIST);
        }
    }

    /// The reader of XML would need many seconds for some of these.
    #[test]
    fn a_packet_above_a_limit_is_not_read() {
        let packet = |names: &str, inner: &str| {
            format!("<r:RDF xmlns:r='{RDF}' xmlns:a='u'{names}><r:Description{inner}/></r:RDF>")
        };
        let many = |count: usize, make: &dyn Fn(usize) -> String| -> String {
            (0..count).map(make).collect()
        };
        let plain = |i: usize| format!(" a:b{i}='c'");
        let spaces = |i: usize| format!(" a:b{i}\n= \"d=e\"");
        let names = |i: usize| format!(" xmlns:n{i}='n{i}'");
        for make in [&plain as &dyn Fn(usize) -> String, &spaces] {
            let read = |count| of_packet(&packet("", &many(count, make)));
            assert_eq!(read(MOST_ATTRIBUTES).unwrap().len(), MOST_ATTRIBUTES);
            assert!(read(MOST_ATTRIBUTES + 1).is_err());
        }
        // Two are there already. Each one is in an element of its own, because
        // they are attributes too.
        let named = |count| {
            let elements = many(count, &|i| format!("<a:b{}/>", names(i)));
            packet("", &format!(">{elements}</r:Description><a:end"))
        };
        assert!(of_packet(&named(MOST_NAMESPACES - 2)).is_ok());
        assert!(of_packet(&named(MOST_NAMESPACES - 1)).is_err());

        let start = std::time::Instant::now();
        assert!(of_packet(&packet("", &many(60_000, &plain))).is_err());
        assert!(of_packet(&packet(&many(60_000, &names), "")).is_err());
        assert!(start.elapsed() < std::time::Duration::from_secs(2));

        // The top, its two elements and the text are nodes too.
        let nodes = |count: usize| {
            packet(
                "",
                &format!(">{}</r:Description><a:c", "<b/>".repeat(count)),
            )
        };
        let most = MOST_NODES as usize;
        assert!(of_packet(&nodes(most - 10)).is_ok());
        assert!(of_packet(&nodes(most)).is_err());

        let long = |length: usize| packet("", &format!(" a:b='{}'", "c".repeat(length)));
        let rest = long(0).len();
        assert_eq!(of_packet(&long(LARGEST_PACKET / 2)).unwrap().len(), 1);
        assert!(of_packet(&long(LARGEST_PACKET - rest)).is_ok());
        assert!(of_packet(&long(LARGEST_PACKET - rest + 1)).is_err());

        // Many elements with some attributes are right, and so is a text with a
        // line of these signs.
        let line = "=".repeat(2 * MOST_ATTRIBUTES);
        let entries = many(MOST, &|i| format!("<a:c{i} a:d='' a:e=''>==</a:c{i}>"));
        let inner = format!("><a:text>{line}</a:text>{entries}</r:Description><a:end");
        let list = of_packet(&packet("", &inner)).unwrap();
        assert_eq!(list[0].value, line);
        assert!(list.len() > 500);
    }

    #[test]
    fn an_entry_leads_to_another_object() {
        let trailer = b"<< /ID [ <31> <32> ] /Root 12 0 R /Size 40 >>\n";
        assert_eq!(reference(trailer, "Root").as_deref(), Some("12"));
        assert_eq!(reference(trailer, "Info"), None);
        assert_eq!(reference(trailer, "Size"), None);
        assert_eq!(reference(b"null\n", "Root"), None);
        assert_eq!(reference(b"", "Root"), None);
    }
}
