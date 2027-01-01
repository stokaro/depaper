//! Assemble the Markdown guide from Git objects, including only the
//! screenshots the guide displays. A build step may have changed the checkout.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::{Component, Path};
use std::process::Command;

use pulldown_cmark::{Event, Options, Parser, Tag};

use super::Result;

fn git(args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git").args(args).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(output.stdout)
}

pub(super) fn is_page(path: &str) -> bool {
    (path.starts_with("docs/") && path.ends_with(".md")) || path == "install/systemd/README.md"
}

/// The files of one commit.
pub(super) struct Revision {
    id: String,
    files: BTreeMap<String, String>,
    folders: BTreeSet<String>,
}

impl Revision {
    pub(super) fn head() -> Result<Self> {
        let id = String::from_utf8(git(&["rev-parse", "--verify", "HEAD^{commit}"])?)?;
        let id = id.trim().to_owned();
        let tree = String::from_utf8(git(&["ls-tree", "-rtz", "--full-tree", &id])?)?;
        let mut files = BTreeMap::new();
        let mut folders = BTreeSet::new();
        for entry in tree.split_terminator('\0') {
            let (info, path) = entry.split_once('\t').ok_or("missing Git path")?;
            let (mode, object) = info.rsplit_once(' ').ok_or("missing Git object")?;
            match mode {
                "100644 blob" | "100755 blob" => {
                    files.insert(path.to_owned(), object.to_owned());
                }
                "040000 tree" => {
                    folders.insert(path.to_owned());
                }
                _ if path.starts_with("docs/") || is_page(path) => {
                    return Err(format!("unexpected file: {path}").into());
                }
                _ => {}
            }
        }
        Ok(Self { id, files, folders })
    }

    pub(super) fn id(&self) -> &str {
        &self.id
    }

    pub(super) fn has(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    /// The names of the pages of the guide.
    pub(super) fn pages(&self) -> impl Iterator<Item = &str> {
        let names = self.files.keys().map(String::as_str);
        names.filter(|name| is_page(name))
    }

    pub(super) fn read(&self, path: &str) -> Result<Vec<u8>> {
        let object = self
            .files
            .get(path)
            .ok_or_else(|| format!("missing {path}"))?;
        git(&["cat-file", "blob", object])
    }

    /// The Markdown of a page. Links to files that the guide does not have lead to GitHub.
    pub(super) fn page(&self, name: &str, images: &mut BTreeSet<String>) -> Result<String> {
        let text = String::from_utf8(self.read(name)?)?;
        let mut changes = Vec::new();
        let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
        for (event, range) in Parser::new_ext(&text, options).into_offset_iter() {
            let (link, image) = match event {
                Event::Start(Tag::Link { dest_url, .. }) => (dest_url, false),
                Event::Start(Tag::Image { dest_url, .. }) => (dest_url, true),
                _ => continue,
            };
            if !image
                && (link.starts_with("https://")
                    || link.starts_with("http://")
                    || link.starts_with('#'))
            {
                continue;
            }
            let path = link.split(['?', '#']).next().unwrap();
            let target = resolve(name, path.strip_suffix('/').unwrap_or(path))?;
            if self.files.contains_key(&target) {
                if path.ends_with('/') {
                    return Err(format!("{name}: expected a folder for {link}").into());
                }
                if image {
                    if !target.starts_with("screenshots/") || !target.ends_with(".png") {
                        return Err(format!("unexpected picture: {target}").into());
                    }
                    images.insert(target);
                    continue;
                }
                if is_page(&target) {
                    continue;
                }
            } else if image || !self.folders.contains(&target) {
                return Err(format!("{name}: missing {link}").into());
            }

            // Only replace the destination. The label can itself contain a
            // link or an image. Code samples are never Markdown links.
            let prefix = text[range.clone()]
                .strip_suffix(&format!("]({link})"))
                .ok_or_else(|| format!("{name}: use an inline link for {link}"))?;
            let kind = if self.folders.contains(&target) {
                "tree"
            } else {
                "blob"
            };
            let url = format!(
                "{}/{kind}/{}/{}{}",
                env!("CARGO_PKG_REPOSITORY"),
                self.id,
                target,
                &link[path.len()..]
            );
            changes.push((range.start + prefix.len() + 2..range.end - 1, url));
        }
        let mut page = text;
        for (range, url) in changes.into_iter().rev() {
            page.replace_range(range, &url);
        }
        Ok(page)
    }
}

// Git names use slashes on every platform. Accept the path alphabet used
// in the guide. Never interpret a parent above the top of the repository.
pub(super) fn resolve(source: &str, path: &str) -> Result<String> {
    let mut parts: Vec<_> = source.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop().ok_or("link outside the repository")?;
            }
            _ if !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b)) =>
            {
                parts.push(part)
            }
            _ => return Err(format!("{source}: unsupported path {path}").into()),
        }
    }
    Ok(parts.join("/"))
}

pub(super) fn write(folder: &Path) -> Result<()> {
    let revision = Revision::head()?;
    let mut output = BTreeMap::new();
    let mut images = BTreeSet::new();
    for name in revision.pages() {
        let page = revision.page(name, &mut images)?;
        output.insert(name.to_owned(), page.into_bytes());
    }
    if !output.contains_key("docs/README.md") {
        return Err("missing guide index".into());
    }
    for image in images {
        output.insert(image.clone(), revision.read(&image)?);
    }
    let start = format!(
        "# Depaper at `{}`\n\n[Open the guide](docs/README.md) in a Markdown reader. Keep the folders together. Links to the source code and other sites need a network connection.\n",
        revision.id
    );
    output.insert("README.md".into(), start.into_bytes());
    output.insert("LICENSE".into(), revision.read("LICENSE")?);

    fs::create_dir(folder)?;
    for (name, bytes) in output {
        let path = Path::new(&name);
        if !path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
            || name.contains('\\')
        {
            return Err(format!("invalid output path {name}").into());
        }
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::File::create_new(path)?.write_all(&bytes)?;
    }
    println!(
        "Built the guide for {} in {}",
        revision.id,
        folder.display()
    );
    Ok(())
}
