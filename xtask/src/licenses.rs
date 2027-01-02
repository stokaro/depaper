//! Collects the license texts of the packages that are in the program, or in
//! the other Rust programs of the image. The licenses ask everybody who passes
//! a program on to include them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::image::check_license;
use crate::{Result, origins};

/// The beginnings of the file names, in upper case.
const NAMES: [&str; 7] = [
    "LICENSE",
    "LICENCE",
    "COPYING",
    "COPYRIGHT",
    "NOTICE",
    "UNLICENSE",
    // The license of most fonts.
    "OFL",
];

/// Files with these ends can have such a name, and are something else.
const CODE: [&str; 7] = [".C", ".H", ".JSON", ".PM", ".PY", ".RS", ".TOML"];

/// Packages without a text, and the texts from the repositories of their projects.
const MISSING: [(&str, &str); 14] = [
    ("blake2b_simd", BLAKE2),
    ("blake2s_simd", BLAKE2),
    ("difflib", include_str!("licenses/difflib.txt")),
    ("objc2", OBJC2),
    ("objc2-encode", OBJC2),
    ("objc2-foundation", OBJC2),
    ("ratex-font", RATEX),
    ("ratex-layout", RATEX),
    ("ratex-lexer", RATEX),
    ("ratex-parser", RATEX),
    ("ratex-types", RATEX),
    ("vsimd", include_str!("licenses/vsimd.txt")),
    ("whatlang", include_str!("licenses/whatlang.txt")),
    ("wuff", include_str!("licenses/wuff.txt")),
];
const BLAKE2: &str = include_str!("licenses/blake2_simd.txt");
const OBJC2: &str = include_str!("licenses/objc2.txt");
const RATEX: &str = include_str!("licenses/ratex.txt");

/// Packages that perhaps have code of another project and do not say so.
/// `origins.md` has the reasons.
const PERHAPS: [(&str, &str); 1] = [("heic-rs", include_str!("licenses/HM.txt"))];

/// For a build of `depaper` that leaves out what its default features add.
pub const PLAIN: &str = "--no-default-features";

/// Writes the texts for `depaper`, or for the packages in `programs`: each one
/// is the folder of a package, or `<folder>:<features>`.
pub fn write(root: &Path, file: &Path, programs: &[&str]) -> Result<()> {
    let platform = platform()?;
    let mut all = Vec::new();
    let (is_plain, programs) = match programs {
        [PLAIN] => (true, &[][..]),
        programs => (false, programs),
    };
    if programs.is_empty() {
        let features = is_plain.then_some(PLAIN);
        all.push((metadata(root, &platform, features)?, Start::Depaper));
    }
    for program in programs {
        let (folder, features) = match program.split_once(':') {
            Some((folder, features)) => (folder, Some(format!("--features={features}"))),
            None => (*program, None),
        };
        all.push((
            metadata(Path::new(folder), &platform, features.as_deref())?,
            Start::Root,
        ));
    }
    // Two programs often have the same package.
    let mut packages = BTreeMap::new();
    for (metadata, start) in &all {
        for package in self::packages(metadata, *start)? {
            packages.insert(package.title.clone(), package);
        }
    }
    let packages: Vec<_> = packages.into_values().collect();
    origins::check(packages.iter().map(|of| (of.name, of.folder)))?;
    let own: Vec<_> = packages.iter().map(Package::texts).collect::<Result<_>>()?;
    let inner: Vec<_> = packages
        .iter()
        .map(|package| texts_below(package.folder))
        .collect::<Result<_>>()?;
    // Some projects write their name into the last lines of this license.
    let is_apache = |text: &&String| {
        text.trim_start().starts_with("Apache License")
            && text.contains("[name of copyright owner]")
    };
    let apache = own.iter().flatten().find(is_apache);

    let mut list = String::new();
    let mut refused = Vec::new();
    let mut texts: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for ((package, found), inner) in packages.iter().zip(&own).zip(&inner) {
        let Package { title, license, .. } = package;
        writeln!(list, "{title}, {license}")?;
        // Old packages have a slash for a choice.
        if let Err(error) = check_license(&license.replace('/', " OR ")) {
            refused.push(format!("{title}: {error}"));
        }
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
            refused.push(format!(
                "{title} ({license}) has no license text, and its project neither"
            ));
        }
        found.extend(inner);
        for text in found {
            texts.entry(text).or_default().insert(title);
        }
    }
    if !refused.is_empty() {
        return Err(refused.join("\n").into());
    }
    let title = match programs {
        [] => "The Rust packages in the program depaper",
        _ => "The Rust packages in the shell and the small tools",
    };
    let mut content = format!("{title}\n\n{list}");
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

/// The name that Rust has for this computer.
pub fn platform() -> Result<String> {
    let version = Command::new("rustc").arg("-vV").output()?.stdout;
    let version = String::from_utf8(version)?;
    let platform = version.lines().find_map(|line| line.strip_prefix("host: "));
    Ok(platform.ok_or("rustc does not name its platform")?.into())
}

/// `features` is an option of Cargo, if another one than the default counts.
pub fn metadata(folder: &Path, platform: &str, features: Option<&str>) -> Result<Value> {
    let program = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(program)
        .args(["metadata", "--format-version", "1", "--locked"])
        .args(["--filter-platform", platform])
        .args(features)
        .current_dir(folder)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// The package whose dependencies count.
#[derive(Clone, Copy, PartialEq)]
enum Start {
    /// One of the packages in this repository.
    Depaper,
    /// The package in the folder itself, which needs a text too.
    Root,
}

struct Package<'a> {
    name: &'a str,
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
        if found.is_empty() {
            let text = MISSING.iter().find(|(package, _)| *package == self.name);
            found.extend(text.map(|(_, text)| (*text).to_owned()));
        }
        // Here the projects of ArtCraft keep the fonts that they build in.
        let fonts = folder.join("assets/fonts");
        if is_from_git && fonts.is_dir() {
            found.extend(texts_in(&fonts)?);
        }
        let perhaps = PERHAPS.iter().filter(|(package, _)| *package == self.name);
        found.extend(perhaps.map(|(_, text)| (*text).to_owned()));
        Ok(found)
    }
}

fn texts_in(folder: &Path) -> Result<Vec<String>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_uppercase();
        let is_code = CODE.iter().any(|end| name.ends_with(end));
        if NAMES.iter().any(|start| name.starts_with(start)) && !is_code && entry.path().is_file() {
            files.push(entry.path());
        }
        // The folder of the REUSE rules, and of the parts that a project copied.
        if name == "LICENSES" && entry.path().is_dir() {
            all_files(&entry.path(), &mut files)?;
        }
    }
    let mut texts = BTreeMap::new();
    for file in files {
        texts.extend(as_text(&fs::read(&file)?).map(|text| (file, text)));
    }
    Ok(texts.into_values().collect())
}

/// Nothing for a packed file, which a project can have beside its texts.
fn as_text(content: &[u8]) -> Option<String> {
    let is_text = !content.contains(&0);
    is_text.then(|| String::from_utf8_lossy(content).replace("\r\n", "\n"))
}

fn all_files(folder: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            all_files(&path, files)?;
        } else {
            files.push(path);
        }
    }
    Ok(())
}

/// The texts for code of other projects inside a package, for example a library
/// in C. The package often does not name their license.
fn texts_below(folder: &Path) -> Result<Vec<String>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        // Nothing in these folders becomes a part of a program.
        let is_other = name.starts_with('.')
            || ["benches", "examples", "test", "tests"].contains(&name.as_str());
        if entry.file_type()?.is_dir() && !is_other {
            found.extend(texts_in(&entry.path())?);
            found.extend(texts_below(&entry.path())?);
        }
    }
    Ok(found)
}

/// All packages that a program consists of, without those that only its build or
/// its tests need, and without the ones of this repository.
fn packages(metadata: &Value, start: Start) -> Result<Vec<Package<'_>>> {
    let packages: BTreeMap<_, _> = items(metadata, "packages")?
        .iter()
        .map(|package| (text(package, "id"), package))
        .collect();
    let nodes: BTreeMap<_, _> = items(&metadata["resolve"], "nodes")?
        .iter()
        .map(|node| (text(node, "id"), node))
        .collect();
    let first = match start {
        Start::Root => text(&metadata["resolve"], "root"),
        Start::Depaper => packages
            .iter()
            .find(|(_, package)| text(package, "name") == "depaper")
            .map(|(id, _)| *id)
            .ok_or("there is no package depaper")?,
    };

    let mut found = BTreeSet::from([first]);
    let mut open = vec![first];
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
    let own: BTreeSet<_> = items(metadata, "workspace_members")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let packages = found
        .into_iter()
        .filter(|id| start == Start::Root || !own.contains(id))
        .map(|id| packages[id])
        .map(|package| Package {
            name: text(package, "name"),
            title: format!("{} {}", text(package, "name"), text(package, "version")),
            license: text(package, "license"),
            repository: text(package, "repository"),
            source: text(package, "source"),
            folder: Path::new(text(package, "manifest_path"))
                .parent()
                .unwrap_or(Path::new("/")),
        });
    Ok(packages.collect())
}

fn items<'a>(of: &'a Value, name: &str) -> Result<&'a Vec<Value>> {
    Ok(of[name]
        .as_array()
        .ok_or_else(|| format!("cargo metadata has no {name}"))?)
}

fn text<'a>(of: &'a Value, name: &str) -> &'a str {
    of[name].as_str().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_license_of_code_inside_a_package_is_found() {
        let folder = crate::root().join("crates/processing");
        let texts = texts_below(&folder).unwrap();
        assert!(
            texts
                .iter()
                .any(|text| text.contains("SIL OPEN FONT LICENSE"))
        );
        assert!(texts_in(&folder).unwrap().is_empty());
    }

    #[test]
    fn a_packed_file_is_not_a_license_text() {
        assert_eq!(as_text(b"\x1f\x8b\x08\0\0\0"), None);
        assert_eq!(as_text(b"MIT\r\nLicense").as_deref(), Some("MIT\nLicense"));
    }
}
