//! Offline checks for the links that readers follow inside a checkout.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

#[derive(Default)]
struct Page {
    anchors: BTreeSet<String>,
    links: Vec<(usize, String)>,
}

fn parse(markdown: &str) -> Page {
    let mut page = Page::default();
    let mut heading = None;
    let parser = Parser::new_ext(
        markdown,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    );
    for (event, range) in parser.into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { .. }) => heading = Some(String::new()),
            Event::Text(text) | Event::Code(text) => {
                if let Some(title) = &mut heading {
                    title.push_str(&text);
                }
            }
            Event::End(TagEnd::Heading(_)) => {
                // GitHub drops punctuation, leaves one dash per space and numbers repeated headings.
                let mut name = heading.take().unwrap().to_lowercase();
                name.retain(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
                let base = name.replace(' ', "-");
                let mut anchor = base.clone();
                let mut number = 0;
                while !page.anchors.insert(anchor) {
                    number += 1;
                    anchor = format!("{base}-{number}");
                }
            }
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. })
                if !dest_url.starts_with("//")
                    && !dest_url
                        .split(['/', '?', '#'])
                        .next()
                        .unwrap()
                        .contains(':') =>
            {
                let line = 1 + markdown.as_bytes()[..range.start]
                    .iter()
                    .filter(|&&b| b == b'\n')
                    .count();
                page.links.push((line, dest_url.into_string()));
            }
            _ => {}
        }
    }
    page
}

fn read_pages(folder: &Path, pages: &mut BTreeMap<PathBuf, Page>, recursive: bool) {
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let kind = entry.file_type().unwrap();
        let path = entry.path();
        if recursive && kind.is_dir() {
            read_pages(&path, pages, true);
        } else if kind.is_file() && path.extension().is_some_and(|s| s == "md") {
            pages.insert(path.clone(), parse(&fs::read_to_string(path).unwrap()));
        }
    }
}

fn resolves(root: &Path, pages: &BTreeMap<PathBuf, Page>, source: &Path, link: &str) -> bool {
    let (path, fragment) = link.split_once('#').unwrap_or((link, ""));
    let path = path.split('?').next().unwrap();
    let (Ok(path), Ok(fragment)) = (
        percent_decode_str(path).decode_utf8(),
        percent_decode_str(fragment).decode_utf8(),
    ) else {
        return false;
    };
    if path.starts_with('/') || path.contains('\\') {
        return false;
    }
    let target = if path.is_empty() {
        source.to_owned()
    } else {
        source.parent().unwrap().join(path.as_ref())
    };
    let Ok(target) = target.canonicalize() else {
        return false;
    };
    if !target.starts_with(root) {
        return false;
    }
    fragment.is_empty()
        || target.extension().is_none_or(|ext| ext != "md")
        || pages
            .get(&target)
            .is_some_and(|page| page.anchors.contains(fragment.as_ref()))
}

#[test]
fn documentation_links_reach_their_targets() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .canonicalize()
        .unwrap();
    let mut pages = BTreeMap::new();
    for dir in ["", "web"] {
        read_pages(&root.join(dir), &mut pages, false);
    }
    for dir in ["docs", "crates", "screenshots", "trials", "xtask"] {
        read_pages(&root.join(dir), &mut pages, true);
    }
    let mut failures = Vec::new();
    let mut checked = 0;
    for (source, page) in &pages {
        for (line, link) in &page.links {
            checked += 1;
            if !resolves(&root, &pages, source, link) {
                let name = source.strip_prefix(&root).unwrap().display();
                failures.push(format!("{name}:{line} -> {link}"));
            }
        }
    }
    println!("Checked {checked} local links on {} pages", pages.len());
    assert!(
        failures.is_empty(),
        "Broken links:\n{}",
        failures.join("\n")
    );
}

#[test]
fn references_and_images_count_but_examples_and_external_addresses_do_not() {
    let page = parse(
        "# An *API* for `a_b`!\n# An API for a_b\n\n[one][guide]\n\n[guide]: page.md#where\n\n![scan](scan.png)\n\n`[sample](missing)` [site](https://example.org)\n\n~~~\n[x](missing)\n~~~",
    );
    assert_eq!(
        page.anchors,
        BTreeSet::from(["an-api-for-a_b".into(), "an-api-for-a_b-1".into()])
    );
    assert_eq!(
        page.links,
        [(4, "page.md#where".into()), (8, "scan.png".into())]
    );
}

#[test]
fn links_resolve_from_the_page_and_stay_inside_the_checkout() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .canonicalize()
        .unwrap();
    let source = root.join("tests/documentation.rs");
    let guide = root.join("origins.md");
    let pages = BTreeMap::from([(guide.clone(), parse("# Guide\n# Guide\n"))]);
    assert!(resolves(&root, &pages, &guide, "#guide-1"));
    assert!(resolves(
        &root,
        &pages,
        &source,
        "../%6Frigins.md?view=1#guide"
    ));
    assert!(!resolves(&root, &pages, &source, "../origins.md#gone"));
    assert!(!resolves(&root, &pages, &source, "missing.png"));
    assert!(!resolves(&root, &pages, &source, "../../README.md"));
}
