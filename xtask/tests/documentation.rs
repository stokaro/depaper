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
fn the_task_uses_the_package_directory_from_cargo() {
    // Emulate a second checkout without any skills. Only the child sees it.
    let package = std::env::current_dir().unwrap().join("tests/xtask");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("skills")
        .env("CARGO_PKG_NAME", "xtask")
        .env("CARGO_MANIFEST_DIR", package)
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{error}");
    assert!(error.contains(".agents/skills has no skills"), "{error}");
}

#[test]
fn documentation_links_reach_their_targets() {
    let root = std::env::current_dir()
        .unwrap()
        .parent()
        .unwrap()
        .canonicalize()
        .unwrap();
    let mut pages = BTreeMap::new();
    for dir in ["", "web"] {
        read_pages(&root.join(dir), &mut pages, false);
    }
    for dir in [
        "docs",
        "crates",
        "install",
        "screenshots",
        "trials",
        "xtask",
    ] {
        read_pages(&root.join(dir), &mut pages, true);
    }
    check_links(&root, &pages);
    if let Some(path) = std::env::var_os("DEPAPER_GUIDE_DIR") {
        check_guide(&Path::new(&path).canonicalize().unwrap());
    }
}

/// Each entry names the issue with the decision. So a person who moves to Depaper finds
/// the difference in the guide, and the reason behind the link.
#[test]
fn the_migration_guide_has_each_deliberate_difference() {
    let root = std::env::current_dir().unwrap();
    let root = root.parent().unwrap();
    let read = |path: &str| fs::read_to_string(root.join(path)).unwrap();
    let guide = read("docs/migration.md") + &read("docs/migration-api.md");
    let differences = read("comparison/differences.yaml");
    let issues: BTreeSet<_> = differences
        .lines()
        .filter_map(|line| line.trim().strip_prefix("issue: "))
        .collect();
    assert!(issues.len() > 50, "{issues:?}");
    let missing: Vec<_> = issues
        .iter()
        .filter(|issue| !guide.contains(&format!("/depaper/issues/{issue})")))
        .collect();
    assert!(
        missing.is_empty(),
        "docs/migration-api.md says nothing about the differences of these issues: {missing:?}"
    );
}

/// Somebody who begins at the start page finds every other page by its links.
#[test]
fn each_page_of_the_guide_is_reachable_from_its_start() {
    let root = std::env::current_dir().unwrap();
    let docs = root.parent().unwrap().join("docs").canonicalize().unwrap();
    let mut pages = BTreeMap::new();
    read_pages(&docs, &mut pages, true);
    let mut waiting = vec![docs.join("README.md")];
    let mut reached = BTreeSet::new();
    while let Some(path) = waiting.pop() {
        let Some(page) = pages.get(&path) else {
            continue;
        };
        if !reached.insert(path.clone()) {
            continue;
        }
        let targets = page.links.iter().filter_map(|(_, link)| {
            let link = link.split(['?', '#']).next().unwrap();
            path.parent().unwrap().join(link).canonicalize().ok()
        });
        waiting.extend(targets);
    }
    let lost: Vec<_> = pages
        .keys()
        .filter(|path| !reached.contains(*path))
        .map(|path| path.strip_prefix(&docs).unwrap().display().to_string())
        .collect();
    assert!(
        lost.is_empty(),
        "No link leads to these pages of docs: {lost:?}"
    );
}

/// A reader looks for the exact words of a message. The first column of the tables has them
/// in quotes.
#[test]
fn the_messages_in_troubleshooting_are_those_of_the_interface() {
    let root = std::env::current_dir().unwrap();
    let root = root.parent().unwrap();
    let read = |path: &str| fs::read_to_string(root.join(path)).unwrap();
    let texts = read("web/locales/en.ftl");
    let page = read("docs/troubleshooting.md");
    let messages: Vec<_> = page
        .lines()
        .filter_map(|line| line.strip_prefix("| \"")?.split_once('"'))
        .map(|(message, _)| message)
        .collect();
    assert!(messages.len() > 5, "{messages:?}");
    let unknown: Vec<_> = messages
        .iter()
        .filter(|message| !texts.contains(&format!("= {message}")))
        .collect();
    assert!(
        unknown.is_empty(),
        "web/locales/en.ftl does not have these messages of docs/troubleshooting.md: {unknown:?}"
    );
}

fn check_guide(root: &Path) {
    let mut pages = BTreeMap::new();
    read_pages(root, &mut pages, true);
    assert!(pages.contains_key(&root.join("README.md")));
    assert!(pages.contains_key(&root.join("docs/README.md")));
    check_links(root, &pages);
}

/// The addresses and the anchors in a page of the site. They only count inside of a tag: in
/// the text, each `<` is written as `&lt;`.
fn parse_html(html: &str) -> Page {
    let mut page = Page::default();
    for (line, text) in (1..).zip(html.lines()) {
        for tag in text.split('<').skip(1) {
            let tag = tag.split('>').next().unwrap();
            let parts: Vec<_> = tag.split('"').collect();
            for (place, name) in parts.iter().enumerate().step_by(2) {
                let Some(value) = parts.get(place + 1) else {
                    continue;
                };
                let value = value.replace("&amp;", "&");
                if name.ends_with(" id=") {
                    assert!(page.anchors.insert(value), "{tag} is there twice");
                } else if name.ends_with(" href=") || name.ends_with(" src=") {
                    page.links.push((line, value));
                }
            }
        }
    }
    page
}

/// What a reader of the site follows: links to pages, to headings, to pictures and to the
/// style. Returns the broken ones and the number of the checked ones.
fn broken_in_site(root: &Path) -> (Vec<String>, usize) {
    let mut files = Vec::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => folders.push(path),
                false => files.push(path),
            }
        }
    }
    let pages: BTreeMap<_, _> = files
        .iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "html")
        })
        .map(|path| (path, parse_html(&fs::read_to_string(path).unwrap())))
        .collect();
    let (mut broken, mut checked) = (Vec::new(), 0);
    for (path, page) in &pages {
        for (line, link) in &page.links {
            if link.starts_with("https://") || link.starts_with("http://") {
                continue;
            }
            checked += 1;
            let (file, anchor) = link.split_once('#').unwrap_or((link, ""));
            let target = match file {
                "" => (*path).clone(),
                file => path.parent().unwrap().join(file),
            };
            let target = target.canonicalize().ok().filter(|file| file.is_file());
            let is_there = target.is_some_and(|file| {
                file.starts_with(root)
                    && (anchor.is_empty()
                        || pages
                            .get(&file)
                            .is_some_and(|page| page.anchors.contains(anchor)))
            });
            if !is_there {
                let name = path.strip_prefix(root).unwrap().display();
                broken.push(format!("{name}:{line} -> {link}"));
            }
        }
    }
    (broken, checked)
}

/// The action of the site sets the variable, after it has built the pages.
#[test]
fn the_links_in_the_site_reach_their_targets() {
    let Some(folder) = std::env::var_os("DEPAPER_SITE_DIR") else {
        println!("not tested, because DEPAPER_SITE_DIR names no site");
        return;
    };
    let root = Path::new(&folder).canonicalize().unwrap();
    assert!(root.join("index.html").is_file());
    let (broken, checked) = broken_in_site(&root);
    println!("Checked {checked} links in the site");
    assert!(checked > 1000, "{checked}");
    assert!(broken.is_empty(), "Broken links:\n{}", broken.join("\n"));
}

#[test]
fn a_broken_link_in_the_site_is_found() {
    let folder = empty_folder("site-links");
    fs::create_dir(folder.join("deep")).unwrap();
    let write = |name: &str, text: &str| fs::write(folder.join(name), text).unwrap();
    write(
        "index.html",
        "<h1 id=\"top\">a</h1><a href=\"deep/b.html#here\">b</a> <a href=\"#top\">c</a>\n\
         <a class=\"x\" href=\"deep/b.html#gone\">d</a><img src=\"no.png\" alt=\"\">\n\
         <code>&lt;a href=\"x\"&gt;</code><a href=\"https://example.org/\">e</a>",
    );
    write(
        "deep/b.html",
        "<h2 id=\"here\">b</h2><a href=\"../index.html\">a</a>",
    );
    let (broken, checked) = broken_in_site(&folder);
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(
        broken,
        ["index.html:2 -> deep/b.html#gone", "index.html:2 -> no.png"]
    );
    assert_eq!(checked, 5);
}

/// An empty folder for one test.
fn empty_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("depaper-{name}-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    folder.canonicalize().unwrap()
}

fn check_links(root: &Path, pages: &BTreeMap<PathBuf, Page>) {
    let mut failures = Vec::new();
    let mut checked = 0;
    for (source, page) in pages {
        for (line, link) in &page.links {
            checked += 1;
            if !resolves(root, pages, source, link) {
                let name = source.strip_prefix(root).unwrap().display();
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
    let root = std::env::current_dir().unwrap().canonicalize().unwrap();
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

// Use an independent checkout. The build job must see the files of the
// tested commit even if another step writes into the working directory.
#[test]
fn the_guide_keeps_local_links_and_pins_other_files_to_the_commit() {
    use std::process::Command;

    let folder = std::env::temp_dir().join(format!("depaper-guide-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    // A contributor may run the tests from a Git hook. Never use the
    // hook's index, repository or signing settings for this fixture.
    let command = |program: &str| {
        let mut cmd = Command::new(program);
        for key in std::env::vars_os().map(|(key, _)| key) {
            if key.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(key);
            }
        }
        cmd.current_dir(&folder)
            .env("HOME", &folder)
            .env("XDG_CONFIG_HOME", &folder)
            .env("GIT_CONFIG_NOSYSTEM", "1");
        cmd
    };
    let git = |args: &[&str]| {
        let output = command("git")
            .args([
                "-c",
                "user.name=Guide",
                "-c",
                "user.email=guide@example.invalid",
                "-c",
                "commit.gpgSign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    let build = || {
        command(env!("CARGO_BIN_EXE_xtask"))
            .args(["guide", "out"])
            .output()
            .unwrap()
    };
    git(&["init", "-q"]);
    fs::create_dir_all(folder.join("docs/decisions")).unwrap();
    fs::create_dir_all(folder.join("install/systemd")).unwrap();
    let service = "install/systemd/README.md";
    fs::write(
        folder.join(service),
        "# Start\n\n[Guide](../../docs/README.md) [Code](../../source.txt)",
    )
    .unwrap();
    fs::create_dir(folder.join("screenshots")).unwrap();
    fs::write(folder.join("LICENSE"), "Test license").unwrap();
    fs::write(
        folder.join("docs/README.md"),
        "[Read](decisions/use.md#first-page)\n\n![Sample](../screenshots/view.png)\n\n[Service](../install/systemd/README.md#start)",
    )
    .unwrap();
    let page = "docs/decisions/use.md";
    fs::write(folder.join(page), "# First page\n\n[Back](../README.md) [Code](../../source.txt#L1) [Folder](../../screenshots/)\n\n`[sample](missing)`").unwrap();
    fs::write(folder.join("screenshots/view.png"), b"Invented").unwrap();
    fs::write(folder.join("screenshots/other.png"), b"Unrelated").unwrap();
    fs::write(folder.join("source.txt"), "").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "test"]);
    let sha = git(&["rev-parse", "HEAD"]);
    fs::write(folder.join("screenshots/view.png"), b"Local change").unwrap();
    fs::write(folder.join("docs/notes.md"), "Untracked").unwrap();
    let result = build();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out = folder.join("out").canonicalize().unwrap();
    assert!(
        fs::read_to_string(out.join("README.md"))
            .unwrap()
            .contains(&sha)
    );
    assert_eq!(fs::read(out.join("LICENSE")).unwrap(), b"Test license");
    let index = fs::read_to_string(out.join("docs/README.md")).unwrap();
    assert!(index.contains("[Service](../install/systemd/README.md#start)"));
    let instructions = fs::read_to_string(out.join(service)).unwrap();
    assert!(instructions.contains("[Guide](../../docs/README.md)"));
    assert!(instructions.contains(&format!(
        "https://github.com/stokaro/depaper/blob/{sha}/source.txt"
    )));
    assert_eq!(
        fs::read(out.join("screenshots/view.png")).unwrap(),
        b"Invented"
    );
    for path in ["screenshots/other.png", "source.txt", "docs/notes.md"] {
        assert!(!out.join(path).exists());
    }
    let text = fs::read_to_string(out.join(page)).unwrap();
    assert!(text.contains(&format!(
        "https://github.com/stokaro/depaper/blob/{sha}/source.txt#L1"
    )));
    assert!(text.contains(&format!(
        "https://github.com/stokaro/depaper/tree/{sha}/screenshots"
    )));
    assert!(text.contains("[Back](../README.md)"));
    assert!(text.contains("`[sample](missing)`"));
    check_guide(&out);
    assert!(!build().status.success(), "reused an existing path");
    fs::rename(&out, folder.join("saved")).unwrap();
    for missing in ["screenshots/view.png", page, service] {
        git(&["rm", "--cached", missing]);
        git(&["commit", "-qm", "missing file"]);
        assert!(!build().status.success(), "accepted missing {missing}");
        assert!(!out.exists());
        git(&["add", missing]);
    }
    fs::remove_dir_all(folder).unwrap();
}
