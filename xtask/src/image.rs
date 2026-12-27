//! Checks the files of the container image. Each one belongs to a part with a
//! known license, and no part is under the GPL, the LGPL or the AGPL. The table
//! `image/parts.txt` is what protects the image: nothing gets in without a line,
//! and a program needs a line of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use spdx::{Expression, LicenseItem, LicenseReq};

use crate::Result;

/// The licenses that the image may have. `LicenseRef-` is a name of our own,
/// and `image/parts.txt` explains it.
const ALLOWED: [&str; 24] = [
    "0BSD",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-2-Clause-Darwin",
    "BSD-3-Clause",
    "BSL-1.0",
    "CC0-1.0",
    "FTL",
    "IJG",
    "ISC",
    "LicenseRef-AGG",
    "LicenseRef-Lucent",
    "LicenseRef-Public-Domain",
    "MIT",
    "MIT-0",
    "MIT-Modern-Variant",
    "MPL-2.0",
    "OFL-1.1",
    "Python-2.0",
    "Unicode-3.0",
    "X11-distribute-modifications-variant",
    "Zlib",
    "bzip2-1.0.6",
    "curl",
];

/// Where the image has the texts of the licenses.
const LICENSES: &str = "usr/share/licenses/depaper/";

/// The compiler puts parts of these libraries into each program in C or C++.
/// The exception allows that for a program under any license.
const RUNTIME: &str = "GCC-exception-3.1";

/// Many programs under these licenses say so in their text for `--version`, and
/// scripts in their first lines. Others do not, so this is only a help for whoever
/// adds a line to the table.
const COPYLEFT: [&[u8]; 8] = [
    // Also in the short names of the LGPL and the AGPL.
    b"GPLv2",
    b"GPLv3",
    b"gnu.org/licenses/gpl",
    b"gnu.org/licenses/lgpl",
    b"gnu.org/licenses/agpl",
    b"GNU General Public License",
    b"GNU Lesser General Public License",
    // Version 1 of the Liberation fonts, which PDF.js has.
    b"LiberationFontLicense",
];

/// How programs and libraries begin: those for Linux, scripts, and libraries for a
/// linker. An archive (ZIP, xz, Zstandard, bzip2) can hold any of them.
const PROGRAMS: [&[u8]; 7] = [
    b"\x7fELF",
    b"#!",
    b"!<arch>\n",
    b"PK\x03\x04",
    b"\xfd7zXZ",
    b"\x28\xb5\x2f\xfd",
    b"BZh",
];

/// Each program must contain the version of its part, so another one under the same
/// name is found. These two do not have it, but these words.
const NO_VERSION: [(&str, &str); 2] = [
    ("dash", "a tracked alias for"),
    ("pdfium", "FPDF_LoadDocument"),
];

/// How a file begins that gzip has packed.
const PACKED: &[u8] = b"\x1f\x8b";

/// The web interface, and the kinds of files that its build makes.
const WEB_FOLDER: &str = "usr/local/lib/depaper/web/";
const WEB: [&str; 13] = [
    "bcmap", "css", "html", "icc", "js", "md", "mjs", "pfb", "svg", "ttf", "txt", "wasm", "woff2",
];
/// Only the icons for a home screen are PNG files. Such a file at another place, for
/// example of a package, does not belong into the image.
const WEB_ICONS: &str = "/web/icons/";
/// Only the texts of the interface are JSON. Such a file at another place, for
/// example of a package, does not belong into the image.
const WEB_TEXTS: &str = "/assets/texts/";

/// Says why a license is not allowed.
pub fn check_license(text: &str) -> Result<()> {
    let expression = Expression::parse(text).map_err(|error| format!("{text:?}: {error}"))?;
    let refused = expression.evaluate_with_failures(is_allowed).err();
    let Some(refused) = refused else {
        return Ok(());
    };
    let names: BTreeSet<_> = refused.iter().map(|one| one.req.to_string()).collect();
    let names: Vec<_> = names.into_iter().collect();
    Err(format!("{} is not allowed", names.join(" or ")).into())
}

fn is_allowed(required: &LicenseReq) -> bool {
    if let Some(addition) = &required.addition {
        let addition = addition.to_string();
        return addition == RUNTIME || addition == "LLVM-exception";
    }
    let name = match &required.license {
        LicenseItem::Spdx { id, .. } => id.name.to_owned(),
        other => other.to_string(),
    };
    ALLOWED.contains(&name.as_str())
}

/// One line of `image/parts.txt`.
struct Part<'a> {
    /// A file, or a folder if it ends with `/`. The last name of a file can have
    /// one `*`.
    place: &'a str,
    /// Its own name, and those of the libraries inside of it.
    names: Vec<&'a str>,
    license: &'a str,
}

impl Part<'_> {
    fn has(&self, file: &str) -> bool {
        if self.place.ends_with('/') {
            return file.starts_with(self.place);
        }
        let Some((start, end)) = self.place.split_once('*') else {
            return self.place == file;
        };
        file.strip_prefix(start)
            .and_then(|rest| rest.strip_suffix(end))
            .is_some_and(|middle| !middle.contains('/'))
    }

    /// Whether the line can stand for a program: it names one file, or a library
    /// with the kind of the processor in its name.
    fn is_for_a_program(&self) -> bool {
        !self.place.ends_with('/') && (!self.place.contains('*') || self.place.contains(".so"))
    }
}

/// The lines of a table without its comments, in columns.
fn lines(table: &str) -> impl Iterator<Item = &str> {
    let lines = table.lines().map(str::trim);
    lines.filter(|line| !line.is_empty() && !line.starts_with('#'))
}

fn parts(table: &str) -> Result<Vec<Part<'_>>> {
    let part = |line| {
        let columns: Vec<_> = str::split(line, '|').map(str::trim).collect();
        match columns[..] {
            [place, names, license] => Ok(Part {
                place,
                names: names.split('+').map(str::trim).collect(),
                license,
            }),
            _ => Err(format!("a line needs three columns: {line}").into()),
        }
    };
    lines(table).map(part).collect()
}

/// Looks at all files below `image`, and writes a list of them. `texts` says where
/// the license of each part is, and `versions` has a line with the name, the version
/// and the source of each part.
pub fn write_list([table, texts, versions]: [&Path; 3], image: &Path, output: &Path) -> Result<()> {
    let list = list(
        &fs::read_to_string(table)?,
        &fs::read_to_string(texts)?,
        &fs::read_to_string(versions)?,
        image,
    );
    fs::write(output, list?)?;
    Ok(())
}

fn list(table: &str, texts: &str, versions: &str, image: &Path) -> Result<String> {
    let parts = parts(table)?;
    let versions: BTreeMap<_, _> = lines(versions)
        .filter_map(|line| line.split_once(' '))
        .collect();
    let mut files = Vec::new();
    collect(image, image, &mut files)?;
    let mut problems = Vec::new();
    for part in &parts {
        if let Err(error) = check_license(part.license) {
            problems.push(format!("{}: {error}", part.place));
        }
    }
    let names: BTreeSet<_> = parts.iter().flat_map(|part| part.names.clone()).collect();
    check_texts(texts, &names, &files, image, &mut problems);
    for name in &names {
        let version = versions.get(name).unwrap_or(&"");
        // A package manager can give a name in place of a number.
        if !version.starts_with(|first: char| first.is_ascii_digit()) {
            problems.push(format!("{name} has no version, only {version:?}"));
        }
    }
    for name in versions.keys().filter(|name| !names.contains(*name)) {
        problems.push(format!(
            "{name} has a version, but is in no line of the table"
        ));
    }

    let mut used = BTreeSet::new();
    let mut list = String::new();
    for (name, path) in &files {
        if let Ok(target) = fs::read_link(path) {
            let place = match target.strip_prefix("/") {
                Ok(target) => image.join(target),
                Err(_) => path.with_file_name(&target),
            };
            // A link in the way leads out of the folder if it is absolute.
            if place.symlink_metadata().is_err() {
                problems.push(format!("{name} leads to {target:?}, which does not exist"));
            }
            continue;
        }
        // The longest place is the most exact one.
        let found = parts.iter().enumerate().filter(|(_, part)| part.has(name));
        let Some((index, part)) = found.max_by_key(|(_, part)| part.place.len()) else {
            problems.push(format!("{name} is in no line of the table"));
            continue;
        };
        used.insert(index);
        let content = fs::read(path)?;
        let is_program = PROGRAMS.iter().any(|start| content.starts_with(start));
        if is_program && !part.is_for_a_program() {
            problems.push(format!("{name} is a program, and needs its own line"));
        }
        let own_name = part.names[0];
        let version = versions.get(own_name).copied().unwrap_or_default();
        // The number of a package has "-r" and the count of its builds at the end.
        let version = version.split([' ', '-']).next().unwrap_or_default();
        let words = NO_VERSION.iter().find(|(name, _)| *name == own_name);
        let words = words.map_or(version, |(_, words)| words);
        if content.starts_with(PROGRAMS[0]) && !has(&content, words.as_bytes()) {
            problems.push(format!(
                "{name} is not {own_name}, because it does not contain \"{words}\""
            ));
        }
        if name.starts_with(WEB_FOLDER) && !is_for_the_web(path) {
            problems.push(format!("{name} is no file that the web interface can have"));
        }
        if content.starts_with(PACKED) && !is_copy(path, &content) {
            problems.push(format!(
                "{name} is packed, and no copy of the file beside it"
            ));
        }
        // The texts of the licenses are not under them.
        let is_text = name.starts_with("usr/share/licenses/") || name.ends_with(".LICENSE.txt");
        let found = COPYLEFT.iter().find(|text| has(&content, text));
        if let Some(text) = found.filter(|_| !is_text) {
            let text = String::from_utf8_lossy(text);
            problems.push(format!("{name} contains \"{text}\""));
        }
        let version = |name: &&str| {
            let version = versions.get(name).and_then(|text| text.split(' ').next());
            format!("{name} {}", version.unwrap_or_default())
        };
        let names: Vec<_> = part.names.iter().map(version).collect();
        writeln!(list, "{name}\t{}\t{}", names.join(" + "), part.license)?;
    }
    for (index, part) in parts.iter().enumerate() {
        if !used.contains(&index) {
            problems.push(format!(
                "the table has {}, but no such file is there",
                part.place
            ));
        }
    }
    if problems.is_empty() {
        Ok(list)
    } else {
        Err(format!("the files of the image:\n{}", problems.join("\n")).into())
    }
}

/// Compares the texts in the image with `image/license-texts.txt`.
fn check_texts(
    table: &str,
    parts: &BTreeSet<&str>,
    files: &[(String, PathBuf)],
    image: &Path,
    problems: &mut Vec<String>,
) {
    let mut listed = Vec::new();
    let mut named = BTreeSet::new();
    for line in lines(table) {
        let (part, texts) = line.split_once('|').unwrap_or((line, ""));
        let part = part.trim();
        named.insert(part);
        if !parts.contains(part) {
            problems.push(format!("{part} has a license text, but no file"));
        }
        for text in texts.split(',').map(str::trim) {
            // It would stand for the whole folder.
            if text.is_empty() {
                problems.push(format!("{part} has an empty place for its license text"));
                continue;
            }
            let (place, word) = text.split_once(": ").unwrap_or((text, ""));
            let place = match place.strip_prefix('/') {
                Some(place) => place.to_owned(),
                None => format!("{LICENSES}{place}"),
            };
            let is_there = if place.ends_with('/') {
                files.iter().any(|(file, _)| file.starts_with(&place))
            } else {
                // Some old texts are not in UTF-8.
                let content = fs::read(image.join(&place)).unwrap_or_default();
                let content = String::from_utf8_lossy(&content);
                let begins = |line: &str| {
                    let rest = line.strip_prefix(word);
                    rest.is_some_and(|rest| word.is_empty() || rest.starts_with([' ', '@']))
                };
                !content.trim().is_empty() && content.lines().any(begins)
            };
            if !is_there {
                problems.push(format!("{part} has no license text {text}"));
            }
            listed.push(place);
        }
    }
    for part in parts.difference(&named) {
        problems.push(format!("{part} has no line for its license text"));
    }
    let overview = format!("{LICENSES}README.txt");
    for (file, path) in files {
        let is_listed = |place: &String| {
            place == file || (place.ends_with('/') && file.starts_with(place.as_str()))
        };
        let is_text = file.starts_with(LICENSES) && *file != overview && !path.is_symlink();
        if is_text && !listed.iter().any(is_listed) {
            problems.push(format!("{file} is a license text of no part"));
        }
    }
}

/// Whether the build of the web interface makes such files. It also packs them for
/// the server, and then this looks at the name without `.gz`.
fn is_for_the_web(path: &Path) -> bool {
    let path = match path.extension() {
        Some(kind) if kind == "gz" => &path.with_extension(""),
        _ => path,
    };
    match path.extension().and_then(|kind| kind.to_str()) {
        Some("png") => path.to_string_lossy().contains(WEB_ICONS),
        Some("json") => path.to_string_lossy().contains(WEB_TEXTS),
        Some(kind) => WEB.contains(&kind),
        None => {
            let name = path.file_name().and_then(|name| name.to_str());
            name.is_some_and(|name| name.starts_with("LICENSE"))
        }
    }
}

/// Whether a file that gzip has packed is a copy of the file beside it, which has
/// its own check.
fn is_copy(path: &Path, packed: &[u8]) -> bool {
    let mut content = Vec::new();
    let read = flate2::read::MultiGzDecoder::new(packed).read_to_end(&mut content);
    let is_packed = path.extension().is_some_and(|kind| kind == "gz") && read.is_ok();
    is_packed && fs::read(path.with_extension("")).is_ok_and(|other| other == content)
}

/// All files and links with their names in the image, in the order of the names.
fn collect(image: &Path, folder: &Path, files: &mut Vec<(String, PathBuf)>) -> Result<()> {
    let entries: std::io::Result<BTreeMap<_, _>> = fs::read_dir(folder)?
        .map(|entry| entry.and_then(|entry| Ok((entry.path(), entry.file_type()?))))
        .collect();
    for (path, kind) in entries? {
        if kind.is_dir() {
            collect(image, &path, files)?;
            continue;
        }
        let name = path.strip_prefix(image)?.to_str();
        let name = name.ok_or_else(|| format!("{path:?} is not UTF-8"))?;
        files.push((name.to_owned(), path));
    }
    Ok(())
}

fn has(content: &[u8], text: &[u8]) -> bool {
    content.windows(text.len()).any(|part| part == text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "
        # place | parts | license
        usr/bin/tool    | tool + musl | MIT
        usr/lib/ld-*.so | musl  | MIT AND GPL-3.0-or-later WITH GCC-exception-3.1
        usr/share/zone/ | zones | LicenseRef-Public-Domain
        usr/share/fonts/*.ttf | zones | MIT
        usr/share/licenses/ | musl | MIT
    ";
    const TEXTS: &str = "
        # part | texts
        tool  | rust-tools.txt: uu_tool
        musl  | musl/
        zones | zones.txt
    ";
    const VERSIONS: &str = "tool 1.2 https://example.org\nmusl 1.0 -\nzones 2026f -\n";

    /// An image with the files of the table and these.
    fn problems(name: &str, more: &[(&str, &str)]) -> Result<String> {
        let folder = std::env::temp_dir().join(format!("xtask-{}-{name}", std::process::id()));
        let usual = [
            ("usr/bin/tool", "MIT"),
            ("usr/lib/ld-x.so", ""),
            ("usr/share/zone/Europe/Berlin", ""),
            ("usr/share/fonts/sans.ttf", ""),
            ("usr/share/licenses/depaper/musl/COPYING", ""),
            ("usr/share/licenses/depaper/zones.txt", "Free"),
            (
                "usr/share/licenses/depaper/rust-tools.txt",
                "uu_tool 1.2, MIT",
            ),
        ];
        for (file, content) in usual.iter().chain(more) {
            let file = folder.join(file);
            fs::create_dir_all(file.parent().ok_or("no folder")?)?;
            fs::write(file, content)?;
        }
        std::os::unix::fs::symlink("tool", folder.join("usr/bin/other"))?;
        let list = list(TABLE, TEXTS, VERSIONS, &folder);
        fs::remove_dir_all(&folder)?;
        list
    }

    /// CI allows the Rust packages only the licenses in `deny.toml`, so a new one
    /// in that list is new in the program too.
    #[test]
    fn the_line_of_the_program_has_the_licenses_of_the_rust_packages() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let deny = fs::read_to_string(root.join("deny.toml"))?;
        let allowed = deny.lines().find(|line| line.starts_with("allow = ["));
        let table = fs::read_to_string(root.join("image/parts.txt"))?;
        let program = lines(&table).find(|line| line.starts_with("usr/local/lib/depaper/depaper "));
        let program: Vec<_> = program.ok_or("no line")?.split_whitespace().collect();
        for license in allowed.ok_or("no list")?.split('"').skip(1).step_by(2) {
            assert!(program.contains(&license), "{license} is missing");
        }
        Ok(())
    }

    #[test]
    fn each_file_has_its_part() {
        let list = problems("usual", &[]).unwrap();
        assert_eq!(
            list.lines().collect::<Vec<_>>(),
            [
                "usr/bin/tool\ttool 1.2 + musl 1.0\tMIT",
                "usr/lib/ld-x.so\tmusl 1.0\tMIT AND GPL-3.0-or-later WITH GCC-exception-3.1",
                "usr/share/fonts/sans.ttf\tzones 2026f\tMIT",
                "usr/share/licenses/depaper/musl/COPYING\tmusl 1.0\tMIT",
                "usr/share/licenses/depaper/rust-tools.txt\tmusl 1.0\tMIT",
                "usr/share/licenses/depaper/zones.txt\tmusl 1.0\tMIT",
                "usr/share/zone/Europe/Berlin\tzones 2026f\tLicenseRef-Public-Domain",
            ]
        );
    }

    /// The build of the image takes long, and this finds a mistake earlier.
    #[test]
    fn the_table_of_the_image_has_only_allowed_licenses() {
        for part in parts(include_str!("../../image/parts.txt")).unwrap() {
            check_license(part.license).unwrap();
        }
    }

    #[test]
    fn a_file_without_a_part_is_a_mistake() {
        let error = problems("unknown", &[("usr/bin/bash", "")]).unwrap_err();
        assert!(
            error.to_string().contains("usr/bin/bash is in no line"),
            "{error}"
        );
    }

    #[test]
    fn each_part_needs_its_text() {
        let table = TABLE.replace("tool + musl", "tool + musl + zlib");
        let versions = format!("{VERSIONS}zlib 1.4 -\nother 1.0 -\n");
        let folder = std::env::temp_dir().join(format!("xtask-{}-text", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let problems = |texts| {
            list(&table, texts, &versions, &folder)
                .unwrap_err()
                .to_string()
        };
        let (without, empty) = (problems(TEXTS), problems(&format!("{TEXTS}zlib |")));
        fs::remove_dir_all(&folder).unwrap();
        for problem in [
            "zlib has no line for its license",
            "other has a version, but",
        ] {
            assert!(without.contains(problem), "{without}");
        }
        assert!(empty.contains("zlib has an empty place"), "{empty}");
    }

    #[test]
    fn each_text_must_be_there() {
        let place = |file| format!("usr/share/licenses/depaper/{file}");
        for (file, content, problem) in [
            ("zones.txt", " \n", "zones has no license text zones.txt"),
            (
                "rust-tools.txt",
                "uu_toolbox 1.2, MIT",
                "tool has no license text rust-tools.txt: uu_tool",
            ),
            (
                "pdf/zones.txt",
                "Free",
                "pdf/zones.txt is a license text of no part",
            ),
        ] {
            let error = problems("texts", &[(&place(file), content)]).unwrap_err();
            assert!(error.to_string().contains(problem), "{error}");
        }
    }

    /// The build of the image takes long, and this finds a mistake earlier.
    #[test]
    fn each_part_of_the_image_has_a_line_for_its_texts() {
        let parts = parts(include_str!("../../image/parts.txt")).unwrap();
        let names: BTreeSet<_> = parts.iter().flat_map(|part| part.names.clone()).collect();
        let texts = lines(include_str!("../../image/license-texts.txt"));
        let texts = texts.filter_map(|line| Some(line.split_once('|')?.0.trim()));
        assert_eq!(texts.collect::<BTreeSet<_>>(), names);
    }

    #[test]
    fn the_web_interface_has_only_files_of_its_build() {
        for (name, is_allowed) in [
            ("assets/index-1.js", true),
            ("assets/index-1.js.gz", true),
            ("pdf/cmaps/LICENSE", true),
            ("pdf/wasm/LICENSE_QCMS", true),
            ("bash", false),
            ("bash.gz", false),
            ("pdf/cmaps/LICENSE.gz", true),
            ("tool.so", false),
            ("lib/web/icons/192.png", true),
            ("lib/web/assets/192.png", false),
            ("web/assets/texts/1/de/start.json", true),
            ("web/assets/texts/1/de/start.json.gz", true),
            ("web/package.json", false),
        ] {
            assert_eq!(is_for_the_web(Path::new(name)), is_allowed, "{name}");
        }
    }

    #[test]
    fn a_packed_file_is_a_copy_of_the_one_beside_it() {
        let pack = |content: &[u8]| {
            let level = flate2::Compression::default();
            let mut packed = flate2::write::GzEncoder::new(Vec::new(), level);
            std::io::Write::write_all(&mut packed, content).unwrap();
            packed.finish().unwrap()
        };
        let folder = std::env::temp_dir().join(format!("xtask-{}-packed", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.js"), "a").unwrap();
        assert!(is_copy(&folder.join("a.js.gz"), &pack(b"a")));
        for (name, content) in [("a.js.gz", b"b"), ("a.js", b"a"), ("tool.gz", b"a")] {
            assert!(!is_copy(&folder.join(name), &pack(content)), "{name}");
        }
        assert!(!is_copy(&folder.join("a.js.gz"), PACKED));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_name_is_no_version() {
        let versions = VERSIONS.replace("musl 1.0", "musl musl");
        let folder = std::env::temp_dir().join(format!("xtask-{}-name", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let error = list(TABLE, TEXTS, &versions, &folder)
            .unwrap_err()
            .to_string();
        fs::remove_dir_all(&folder).unwrap();
        assert!(error.contains("musl has no version"), "{error}");
    }

    #[test]
    fn a_program_under_the_gpl_is_found_under_the_name_of_another() {
        for text in [
            "License GPLv3+: <http://gnu.org/licenses/gpl.html>",
            // BusyBox
            "Licensed under GPLv2. See source distribution for details.",
        ] {
            let error = problems("hidden", &[("usr/bin/tool", text)]).unwrap_err();
            let error = error.to_string();
            assert!(error.contains("usr/bin/tool contains"), "{error}");
        }
    }

    #[test]
    fn a_program_contains_the_version_of_its_part() {
        problems("version", &[("usr/bin/tool", "\x7fELF tool 1.2")]).unwrap();
        let error = problems("version", &[("usr/bin/tool", "\x7fELF other 1.3")]).unwrap_err();
        let expected = "usr/bin/tool is not tool, because it does not contain \"1.2\"";
        assert!(error.to_string().contains(expected), "{error}");
    }

    #[test]
    fn a_program_in_a_folder_of_data_is_found() {
        for (start, name) in [
            ("\x7fELF", "zone/tool"),
            ("#!/bin/sh", "zone/tool"),
            ("!<arch>\n", "zone/tool"),
            ("\x7fELF", "fonts/tool.ttf"),
            ("PK\x03\x04", "zone/tool.zip"),
        ] {
            let name = format!("usr/share/{name}");
            let error = problems("program", &[(&name, start)]).unwrap_err();
            let expected = format!("{name} is a program");
            assert!(error.to_string().contains(&expected), "{error}");
        }
    }

    /// Not on every computer: a Mac has an old version, and some systems none.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_bash_of_gnu_is_found_under_each_name() {
        let is_gnu = std::process::Command::new("/bin/bash")
            .arg("--version")
            .output()
            .is_ok_and(|answer| answer.stdout.starts_with(b"GNU bash"));
        if !is_gnu {
            return;
        }
        let folder = std::env::temp_dir().join(format!("xtask-{}-gnu", std::process::id()));
        fs::create_dir_all(folder.join("usr/bin")).unwrap();
        fs::copy("/bin/bash", folder.join("usr/bin/tool")).unwrap();
        let error = list(TABLE, TEXTS, VERSIONS, &folder)
            .unwrap_err()
            .to_string();
        fs::remove_dir_all(&folder).unwrap();
        assert!(error.contains("usr/bin/tool contains"), "{error}");
    }

    #[test]
    fn copyleft_is_allowed_only_for_the_libraries_of_the_compiler() {
        for allowed in [
            "MIT",
            "GPL-2.0-only OR BSD-3-Clause",
            "Apache-2.0 WITH LLVM-exception",
            "GPL-3.0-or-later WITH GCC-exception-3.1",
        ] {
            assert!(check_license(allowed).is_ok(), "{allowed}");
        }
        for refused in [
            "GPL-2.0-only",
            "GPL-3.0-or-later",
            "LGPL-2.1-or-later",
            "AGPL-3.0-only",
            "MIT AND LGPL-3.0-or-later",
            "GPL-2.0-only WITH Classpath-exception-2.0",
            "Made-Up",
            "",
        ] {
            assert!(check_license(refused).is_err(), "{refused}");
        }
    }
}
