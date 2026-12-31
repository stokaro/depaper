//! Office Open XML. Follow internal relationship IDs used by the source
//! XML. Old parts left in a ZIP after editing are not document content.
use super::{Directory, Path, Reader, Result};
use roxmltree::{Document, ParsingOptions};
use std::collections::{BTreeMap, BTreeSet};

const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const STRICT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";
const WORD: [&str; 2] = [
    "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
    "http://purl.oclc.org/ooxml/wordprocessingml/main",
];

fn xml(bytes: &[u8]) -> Option<Document<'_>> {
    let options = ParsingOptions {
        nodes_limit: 500_000,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(std::str::from_utf8(bytes).ok()?, options).ok()
}

// URI paths within the package. A target never reaches the file system.
fn target(folder: &str, name: &str) -> Option<String> {
    if name.contains([':', '\\', '?', '#']) {
        return None;
    }
    let mut path = Vec::new();
    if !folder.is_empty() && !name.starts_with('/') {
        path.extend(folder.split('/'))
    }
    for piece in name.split('/') {
        match piece {
            "" | "." => {}
            ".." => {
                path.pop()?;
            }
            _ => path.push(piece),
        }
    }
    Some(path.join("/"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Via {
    // Only the package root can name the main part.
    Main,
    // These parts belong to their parent even without an explicit ID.
    Implicit,
    Layout,
    Master,
    Reference,
    Attachment,
}

struct Link {
    id: String,
    to: String,
    via: Via,
}

fn links(folder: &str, data: &[u8]) -> Vec<Link> {
    let Some(doc) = xml(data) else {
        return Vec::new();
    };
    doc.root_element()
        .children()
        .filter_map(|node| {
            if !node.has_tag_name("Relationship")
                || !matches!(node.attribute("TargetMode"), None | Some("Internal"))
            {
                return None;
            }
            let (space, kind) = node.attribute("Type")?.rsplit_once('/')?;
            if !matches!(space, OFFICE | STRICT) {
                return None;
            }
            let via = match kind {
                "officeDocument" => Via::Main,
                "package" | "oleObject" => Via::Attachment,
                "notesSlide" | "footnotes" | "endnotes" | "comments" => Via::Implicit,
                "slideLayout" => Via::Layout,
                "slideMaster" => Via::Master,
                "slide" | "worksheet" | "chartsheet" | "drawing" | "chart" | "header"
                | "footer" => Via::Reference,
                _ => return None,
            };
            Some(Link {
                id: node.attribute("Id")?.to_owned(),
                to: target(folder, node.attribute("Target")?)?,
                via,
            })
        })
        .collect()
}

// A part, and even its relationship, can outlive removal of a slide,
// a sheet or a run of text. Use only references still in the live XML.
fn retain_used(data: &[u8], links: &mut Vec<Link>) -> bool {
    let Some(doc) = xml(data) else { return false };
    let mut objects = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        let Some(id) = n
            .attribute((OFFICE, "id"))
            .or_else(|| n.attribute((STRICT, "id")))
        else {
            continue;
        };
        if n.ancestors()
            .any(|a| matches!(a.tag_name().name(), "del" | "moveFrom"))
        {
            continue;
        }
        let embedded = match n.tag_name().name() {
            "OLEObject" | "oleObject" | "oleObj" | "externalData" => true,
            "objectEmbed" => WORD.iter().any(|&ns| {
                n.has_tag_name((ns, "objectEmbed"))
                    && n.parent_element()
                        .is_some_and(|p| p.has_tag_name((ns, "object")))
            }),
            _ => false,
        };
        if embedded && n.attribute("Type") != Some("Link") {
            objects.insert(id);
        }
        ids.insert(id);
    }
    let owner = doc.root_element().tag_name().name();
    links.retain(|link| match link.via {
        // The presentation lists masters and the master lists layouts.
        // In the other direction a slide inherits its layout and a layout
        // inherits its master without naming the relationship in the XML.
        Via::Layout => owner == "sld" || (owner == "sldMaster" && ids.contains(link.id.as_str())),
        Via::Master => {
            owner == "sldLayout" || (owner == "presentation" && ids.contains(link.id.as_str()))
        }
        Via::Reference => ids.contains(link.id.as_str()),
        Via::Attachment => objects.contains(link.id.as_str()),
        Via::Implicit => true,
        Via::Main => false,
    });
    true
}

pub(super) fn scan(reader: &mut Reader<'_, '_>, path: &Path, depth: usize) -> Result<()> {
    let Some(dir) = Directory::for_objects(path)? else {
        return Ok(());
    };
    let mut parts = BTreeMap::new();
    for (id, name, _) in dir.files() {
        if parts.insert(name, Some(id)).is_some() {
            parts.insert(name, None);
        }
    }

    let mut graph = BTreeMap::new();
    let mut pending = Vec::new();
    for (&name, &entry) in &parts {
        let Some(entry) = entry else { continue };
        if name == "_rels/.rels" {
            if let Some(data) = reader.part(&dir, entry)? {
                pending.extend(
                    links("", &data)
                        .into_iter()
                        .filter(|link| link.via == Via::Main)
                        .map(|link| link.to),
                );
            }
            continue;
        }
        let Some((folder, source)) = name
            .strip_suffix(".rels")
            .and_then(|name| name.rsplit_once("/_rels/"))
        else {
            continue;
        };
        let owner = format!("{folder}/{source}");
        if !parts.contains_key(owner.as_str()) {
            continue;
        }
        let Some(data) = reader.part(&dir, entry)? else {
            continue;
        };
        graph.insert(owner, links(folder, &data));
    }
    if !graph.values().flatten().any(|l| l.via == Via::Attachment) {
        return Ok(());
    }
    let mut seen = BTreeSet::new();
    while let Some(owner) = pending.pop() {
        // Remove before following links to handle layout and notes cycles.
        let Some(mut links) = graph.remove(&owner) else {
            continue;
        };
        let Some(&Some(id)) = parts.get(owner.as_str()) else {
            continue;
        };
        if links
            .iter()
            .any(|l| !matches!(l.via, Via::Main | Via::Implicit))
        {
            let Some(data) = reader.part(&dir, id)? else {
                continue;
            };
            if !retain_used(&data, &mut links) {
                reader.unread += 1;
                continue;
            }
        }
        for link in links {
            if link.via != Via::Attachment {
                if link.via != Via::Main {
                    pending.push(link.to);
                }
                continue;
            }
            let Some(&Some(id)) = parts.get(link.to.as_str()) else {
                reader.unread += 1;
                continue;
            };
            if seen.insert(id)
                && let Some(data) = reader.part(&dir, id)?
            {
                reader.file(&link.to, &data, depth)?;
            }
        }
    }
    Ok(())
}
