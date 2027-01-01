//! Writes the guide as static HTML, for a web server or GitHub Pages. The pages come from
//! Git objects, as those of the offline guide. `tests/documentation.rs` checks the links of
//! the result.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::Path;

use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd, html};

use super::Result;
use super::guide::{Revision, is_page, resolve};

/// The entries at the top of each page.
const MAIN: [(&str, &str); 9] = [
    ("Start", "docs/README.md"),
    ("First steps", "docs/first-steps.md"),
    ("Daily use", "docs/daily-use.md"),
    ("Administration", "docs/administration.md"),
    ("Settings", "docs/settings.md"),
    ("API", "docs/api.md"),
    ("Migration", "docs/migration.md"),
    ("Troubleshooting", "docs/troubleshooting.md"),
    ("Questions", "docs/questions.md"),
];

/// Pages for the people who maintain Depaper. They stand at the end of each page, if the
/// commit has them.
const MAINTENANCE: [(&str, &str); 2] = [
    ("Publish a release", "docs/releasing.md"),
    ("Check for copies", "docs/copy-check.md"),
];

pub(super) fn write(folder: &Path, version: &str) -> Result<()> {
    let revision = Revision::head()?;
    for (_, page) in MAIN {
        if !revision.has(page) {
            return Err(format!("the site has no page {page} for its navigation").into());
        }
    }
    let mut maintenance = MAINTENANCE.to_vec();
    maintenance.retain(|(_, page)| revision.has(page));
    let mut output = BTreeMap::new();
    let mut images = BTreeSet::new();
    let mut add = |place: String, content: Vec<u8>| match output.insert(place.clone(), content) {
        Some(_) => Err(format!("two pages have the address {place}")),
        None => Ok(()),
    };
    for name in revision.pages() {
        let markdown = revision.page(name, &mut images)?;
        let page = page(name, &markdown, &maintenance, version, revision.id())?;
        add(place(name), page.into_bytes())?;
    }
    for image in images {
        add(place(&image), revision.read(&image)?)?;
    }
    add("site.css".into(), include_bytes!("site.css").to_vec())?;

    fs::create_dir(folder)?;
    let count = output.len();
    for (name, content) in output {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().ok_or("a file without a folder")?)?;
        fs::File::create_new(path)?.write_all(&content)?;
    }
    println!("Built {count} files of the site in {}", folder.display());
    Ok(())
}

/// The address of a file of the repository. The guide is the top of the site.
fn place(name: &str) -> String {
    let name = name.strip_prefix("docs/").unwrap_or(name);
    match name.strip_suffix(".md") {
        Some(name) if name.ends_with("README") => {
            format!(
                "{}index.html",
                name.strip_suffix("README").unwrap_or_default()
            )
        }
        Some(name) => format!("{name}.html"),
        None => name.to_owned(),
    }
}

/// The way from one page of the site to another file of it.
fn relative(from: &str, to: &str) -> String {
    let folder: Vec<_> = from.split('/').rev().skip(1).collect();
    let folder: Vec<_> = folder.into_iter().rev().collect();
    let target: Vec<_> = to.split('/').collect();
    let pairs = folder.iter().zip(&target);
    let common = pairs.take_while(|(one, other)| one == other).count();
    "../".repeat(folder.len() - common) + &target[common..].join("/")
}

fn page(
    name: &str,
    markdown: &str,
    maintenance: &[(&str, &str)],
    version: &str,
    revision: &str,
) -> Result<String> {
    let here = place(name);
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let mut headings = headings(Parser::new_ext(markdown, options));
    let title = headings.first().map_or("Guide", |one| &one.text).to_owned();
    let contents: Vec<_> = headings
        .iter()
        .filter(|one| one.level == 2)
        .cloned()
        .collect();
    headings.reverse();

    let mut events = Vec::new();
    for event in Parser::new_ext(markdown, options) {
        let event = match event {
            Event::Start(Tag::Heading {
                level,
                classes,
                attrs,
                ..
            }) => {
                let heading = headings.pop().ok_or("a heading is missing")?;
                Event::Start(Tag::Heading {
                    level,
                    id: Some(CowStr::from(heading.anchor)),
                    classes,
                    attrs,
                })
            }
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => Event::Start(Tag::Link {
                link_type,
                dest_url: address(name, &here, &dest_url)?.into(),
                title,
                id,
            }),
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => Event::Start(Tag::Image {
                link_type,
                dest_url: address(name, &here, &dest_url)?.into(),
                title,
                id,
            }),
            // A wide table scrolls alone, and not together with the page.
            Event::Start(Tag::Table(columns)) => {
                events.push(Event::Html("<div class=\"table\">".into()));
                Event::Start(Tag::Table(columns))
            }
            Event::End(TagEnd::Table) => {
                events.push(Event::End(TagEnd::Table));
                Event::Html("</div>\n".into())
            }
            Event::Html(html) | Event::InlineHtml(html) if !html.trim().starts_with("<!--") => {
                return Err(format!("{name}: write Markdown in place of {html}").into());
            }
            event => event,
        };
        events.push(event);
    }
    let mut body = String::new();
    html::push_html(&mut body, events.into_iter());

    let navigation = entries(&MAIN, name);
    let maintenance = match maintenance {
        [] => String::new(),
        pages => format!(
            "<nav aria-label=\"Maintenance of Depaper\">\n<ul>\n{}</ul>\n</nav>\n",
            entries(pages, name)
        ),
    };
    let mut outline = String::new();
    if contents.len() > 2 {
        outline +=
            "<nav class=\"outline\" aria-label=\"On this page\">\n<h2>On this page</h2>\n<ul>\n";
        for Heading { text, anchor, .. } in contents {
            outline += &format!("<li><a href=\"#{anchor}\">{}</a></li>\n", escaped(&text));
        }
        outline += "</ul>\n</nav>\n";
    }
    Ok(format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title} – Depaper</title>\n<link rel=\"stylesheet\" href=\"{style}\">\n</head>\n\
         <body>\n<a class=\"skip\" href=\"#content\">Skip to the content</a>\n\
         <header>\n<p class=\"name\">Depaper</p>\n\
         <nav aria-label=\"Guide\">\n<ul>\n{navigation}</ul>\n</nav>\n</header>\n\
         <div class=\"page\">\n{outline}<main id=\"content\">\n{body}</main>\n</div>\n\
         <footer>\n{maintenance}<p>Guide for Depaper {version}, from \
         <a href=\"{repository}/tree/{revision}/docs\">revision {short}</a>. \
         <a href=\"{repository}/blob/{revision}/LICENSE\">MIT License</a>.</p>\n</footer>\n\
         </body>\n</html>\n",
        title = escaped(&title),
        style = relative(&here, "site.css"),
        version = escaped(version),
        repository = env!("CARGO_PKG_REPOSITORY"),
        short = &revision[..9],
    ))
}

/// The entries of a navigation on the page `name`.
fn entries(pages: &[(&str, &str)], name: &str) -> String {
    let here = place(name);
    let entries = pages.iter().map(|(label, page)| {
        let current = if *page == name {
            " aria-current=\"page\""
        } else {
            ""
        };
        let address = relative(&here, &place(page));
        format!("<li><a href=\"{address}\"{current}>{label}</a></li>\n")
    });
    entries.collect()
}

/// The address of a link in the HTML. `Revision::page` has checked its target, and has
/// replaced everything that the site does not have by an address on GitHub.
fn address(name: &str, here: &str, link: &str) -> Result<String> {
    if link.starts_with('#') || link.starts_with("https://") || link.starts_with("http://") {
        return Ok(link.into());
    }
    let (path, rest) = link.split_at(link.find(['?', '#']).unwrap_or(link.len()));
    let target = resolve(name, path)?;
    if !is_page(&target) && !target.starts_with("screenshots/") {
        return Err(format!("{name}: {link} is not in the site").into());
    }
    Ok(relative(here, &place(&target)) + rest)
}

#[derive(Clone)]
struct Heading {
    level: u8,
    text: String,
    anchor: String,
}

/// The headings with the anchors that GitHub gives them, so that a link works there too.
fn headings<'a>(events: impl Iterator<Item = Event<'a>>) -> Vec<Heading> {
    let mut headings = Vec::new();
    let mut anchors = BTreeSet::new();
    let mut open: Option<String> = None;
    for event in events {
        match event {
            Event::Start(Tag::Heading { .. }) => open = Some(String::new()),
            Event::Text(text) | Event::Code(text) => {
                if let Some(title) = &mut open {
                    title.push_str(&text);
                }
            }
            Event::End(TagEnd::Heading(level)) => {
                let text = open.take().unwrap_or_default();
                let mut base = text.to_lowercase();
                base.retain(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
                let base = base.replace(' ', "-");
                let mut anchor = base.clone();
                let mut number = 0;
                while !anchors.insert(anchor.clone()) {
                    number += 1;
                    anchor = format!("{base}-{number}");
                }
                headings.push(Heading {
                    level: level as u8,
                    text,
                    anchor,
                });
            }
            _ => {}
        }
    }
    headings
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_is_the_top_of_the_site() {
        for (name, expected) in [
            ("docs/README.md", "index.html"),
            ("docs/api.md", "api.html"),
            ("docs/decisions/database.md", "decisions/database.html"),
            ("install/systemd/README.md", "install/systemd/index.html"),
            ("screenshots/a/b.png", "screenshots/a/b.png"),
        ] {
            assert_eq!(place(name), expected);
        }
        for (from, to, expected) in [
            ("index.html", "api.html", "api.html"),
            ("decisions/a.html", "decisions/b.html", "b.html"),
            ("decisions/a.html", "index.html", "../index.html"),
            (
                "install/systemd/index.html",
                "linux.html",
                "../../linux.html",
            ),
        ] {
            assert_eq!(relative(from, to), expected);
        }
    }

    #[test]
    fn a_page_has_the_anchors_of_github_and_no_foreign_markup() {
        let markdown = "# A `b` & c\n\n## Same\n\n## Same\n\n## Last\n\n\
            [one](../api.md#same) ![two](../../screenshots/x.png)\n\n| a |\n| - |\n| `<b>` |\n";
        let html = page(
            "docs/decisions/x.md",
            markdown,
            &MAINTENANCE,
            "1 < 2",
            "0123456789",
        )
        .unwrap();
        for part in [
            "<title>A b &amp; c – Depaper</title>",
            "<h1 id=\"a-b--c\">",
            "<h2 id=\"same-1\">",
            "<li><a href=\"#same-1\">Same</a></li>",
            "<a href=\"../api.html#same\">",
            "src=\"../screenshots/x.png\"",
            "<code>&lt;b&gt;</code>",
            "Depaper 1 &lt; 2",
            "<li><a href=\"../index.html\">Start</a></li>",
            "<nav aria-label=\"Maintenance of Depaper\">\n<ul>\n<li><a href=\"../releasing.html\">",
        ] {
            assert!(html.contains(part), "{part} is not in {html}");
        }
        let html = page("docs/api.md", "# API", &[], "1", "0123456789").unwrap();
        assert!(html.contains("<a href=\"api.html\" aria-current=\"page\">API</a>"));
        assert!(!html.contains("Maintenance"), "{html}");
        assert!(page("docs/x.md", "<script>x</script>\n", &[], "1", "0123456789").is_err());
        assert!(page("docs/x.md", "[a](../Cargo.toml)", &[], "1", "0123456789").is_err());
    }
}
