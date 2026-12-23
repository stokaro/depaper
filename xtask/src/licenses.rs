//! Collects the license texts of the packages that are in the program. The
//! licenses ask everybody who passes the program on to include them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::Result;

/// The beginnings of the file names, in upper case.
const NAMES: [&str; 6] = [
    "LICENSE",
    "LICENCE",
    "COPYING",
    "COPYRIGHT",
    "NOTICE",
    "UNLICENSE",
];

pub fn write(root: &Path, file: &Path) -> Result<()> {
    let program = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let version = Command::new("rustc").arg("-vV").output()?.stdout;
    let version = String::from_utf8(version)?;
    let platform = version.lines().find_map(|line| line.strip_prefix("host: "));
    let platform = platform.ok_or("rustc does not name its platform")?;
    let output = Command::new(program)
        .args(["metadata", "--format-version", "1", "--locked"])
        .args(["--filter-platform", platform])
        .current_dir(root)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let packages = packages(&metadata)?;
    let own: Vec<_> = packages.iter().map(Package::texts).collect::<Result<_>>()?;
    // Some projects write their name into the last lines of this license.
    let is_apache = |text: &&String| {
        text.trim_start().starts_with("Apache License")
            && text.contains("[name of copyright owner]")
    };
    let apache = own.iter().flatten().find(is_apache);

    let mut list = String::new();
    let mut texts: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (package, found) in packages.iter().zip(&own) {
        let Package { title, license, .. } = package;
        writeln!(list, "{title}, {license}")?;
        let mut found: Vec<_> = found.iter().collect();
        // Some packages leave the text to another one of the same project.
        for (other, texts) in packages.iter().zip(&own) {
            if found.is_empty() && other.repository == package.repository {
                found.extend(texts);
            }
        }
        // A project without any text. This license is the same for all, and it
        // is enough if there is a choice.
        if license.contains("Apache-2.0") && !license.contains("AND") && found.is_empty() {
            found.extend(apache);
        }
        if found.is_empty() {
            return Err(format!("{title} has no license text, and its project neither").into());
        }
        for text in found {
            texts.entry(text).or_default().insert(title);
        }
    }
    let mut content = format!("The Rust packages in the program depaper\n\n{list}");
    for (text, titles) in texts {
        let titles: Vec<_> = titles.into_iter().collect();
        let line = "=".repeat(78);
        write!(
            content,
            "\n{line}\n{}\n{line}\n\n{}\n",
            titles.join("\n"),
            text.trim_end()
        )?;
    }
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(file, content)?;
    println!("{} packages", packages.len());
    Ok(())
}

struct Package<'a> {
    /// The name and the version.
    title: String,
    license: &'a str,
    repository: &'a str,
    source: &'a str,
    folder: &'a Path,
}

impl Package<'_> {
    fn texts(&self) -> Result<Vec<String>> {
        // A repository with several packages often has one text for all.
        let is_from_git = self.source.starts_with("git+");
        let mut folder = self.folder;
        let mut found = texts_in(folder)?;
        while found.is_empty() && is_from_git && !folder.join(".git").exists() {
            folder = folder.parent().ok_or("a git checkout has a root")?;
            found = texts_in(folder)?;
        }
        Ok(found)
    }
}

fn texts_in(folder: &Path) -> Result<Vec<String>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_uppercase();
        if NAMES.iter().any(|start| name.starts_with(start)) && entry.path().is_file() {
            files.push(entry.path());
        }
        // The folder of the REUSE rules.
        if name == "LICENSES" && entry.path().is_dir() {
            for file in fs::read_dir(entry.path())? {
                files.push(file?.path());
            }
        }
    }
    let mut texts = BTreeMap::new();
    for file in files {
        let text = String::from_utf8_lossy(&fs::read(&file)?).replace("\r\n", "\n");
        texts.insert(file, text);
    }
    Ok(texts.into_values().collect())
}

/// All packages that the program `depaper` consists of, without those that only
/// its build or its tests need, and without the ones of this repository.
fn packages(metadata: &Value) -> Result<Vec<Package<'_>>> {
    let packages: BTreeMap<_, _> = items(metadata, "packages")?
        .iter()
        .map(|package| (text(package, "id"), package))
        .collect();
    let nodes: BTreeMap<_, _> = items(&metadata["resolve"], "nodes")?
        .iter()
        .map(|node| (text(node, "id"), node))
        .collect();
    let start = packages
        .iter()
        .find(|(_, package)| text(package, "name") == "depaper")
        .map(|(id, _)| *id)
        .ok_or("there is no package depaper")?;

    let mut found = BTreeSet::from([start]);
    let mut open = vec![start];
    while let Some(id) = open.pop() {
        for dependency in items(nodes[id], "deps")? {
            // A normal dependency has no kind.
            let kinds = items(dependency, "dep_kinds")?;
            let id = text(dependency, "pkg");
            if kinds.iter().any(|kind| kind["kind"].is_null()) && found.insert(id) {
                open.push(id);
            }
        }
    }
    let mut packages: Vec<_> = found
        .into_iter()
        .map(|id| packages[id])
        .filter(|package| !package["source"].is_null())
        .map(|package| Package {
            title: format!("{} {}", text(package, "name"), text(package, "version")),
            license: text(package, "license"),
            repository: text(package, "repository"),
            source: text(package, "source"),
            folder: Path::new(text(package, "manifest_path"))
                .parent()
                .unwrap_or(Path::new("/")),
        })
        .collect();
    packages.sort_by(|a, b| a.title.cmp(&b.title));
    Ok(packages)
}

fn items<'a>(of: &'a Value, name: &str) -> Result<&'a Vec<Value>> {
    Ok(of[name]
        .as_array()
        .ok_or_else(|| format!("cargo metadata has no {name}"))?)
}

fn text<'a>(of: &'a Value, name: &str) -> &'a str {
    of[name].as_str().unwrap_or_default()
}
