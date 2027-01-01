//! Writes the list of the software in an image as an SPDX document, for programs
//! that look for known weaknesses. Everything comes from the files that the build
//! of the image has checked and put into it, so the list cannot name something else.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::{Result, licenses};

/// The lists of packages in the folder with the licenses. A program of the image can
/// have many packages of others in it.
const RUST: [&str; 2] = ["rust.txt", "rust-tools.txt"];
const GO: [&str; 2] = ["ptah/modules.txt", "gosu/modules.txt"];

/// The names of parts in the National Vulnerability Database, as maker and product. These
/// parts are in no registry of packages, so nothing else says which reports are about them.
/// PDFium is not here: its reports name versions of Chrome, and docs/image.md says where
/// to look.
const KNOWN_AS: [(&str, &str); 14] = [
    ("curl", "haxx:curl"),
    ("file", "file_project:file"),
    ("gosu", "gosu_project:gosu"),
    ("leptonica", "leptonica:leptonica"),
    ("libjpeg-turbo", "libjpeg-turbo:libjpeg-turbo"),
    ("musl", "musl-libc:musl"),
    ("ncurses", "gnu:ncurses"),
    ("openssl", "openssl:openssl"),
    ("pigz", "zlib:pigz"),
    ("qpdf", "qpdf_project:qpdf"),
    ("stb", "nothings:stb"),
    ("tesseract", "tesseract_project:tesseract"),
    ("toybox", "landley:toybox"),
    ("zlib", "zlib:zlib"),
];

/// A package in one of the lists.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Package {
    name: String,
    version: String,
    /// As an SPDX expression. Without one, the list does not say it.
    license: Option<String>,
    /// What is known about the license of a library that is only inside of a program.
    inside: Option<String>,
    /// Where the source is.
    place: String,
    /// The name for programs that look for weaknesses, as a package URL.
    locator: String,
    /// The same for the National Vulnerability Database.
    known_as: Option<String>,
}

/// `folder` is the folder `usr/share/licenses/depaper` of the image, and `web` the
/// file `packages.md` of the web interface. `name` is the one of the image.
pub fn write(root: &Path, folder: &Path, web: &Path, name: &str, file: &Path) -> Result<()> {
    let alpine = alpine(&fs::read_to_string(root.join("image/Dockerfile"))?)?;
    let read = |name: &str| {
        let path = folder.join(name);
        fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let mut packages = parts(&read("versions.txt")?, &read("files.txt")?, &alpine)?;
    for list in RUST {
        packages.extend(rust(&read(list)?).map_err(|error| format!("{list}: {error}"))?);
    }
    for list in GO {
        packages.extend(go(&read(list)?).map_err(|error| format!("{list}: {error}"))?);
    }
    packages.insert(sqlite(root)?);
    packages.extend(web_packages(&fs::read_to_string(web)?)?);
    let now = OffsetDateTime::now_utc().replace_nanosecond(0)?;
    let document = document(name, &packages, &now.format(&Rfc3339)?)?;
    fs::write(file, serde_json::to_string_pretty(&document)? + "\n")?;
    println!("{} packages are in {}", packages.len(), file.display());
    Ok(())
}

/// The version of Alpine Linux whose packages the build takes, for example `3.25`.
fn alpine(dockerfile: &str) -> Result<String> {
    let mut lines = dockerfile.lines();
    let image = lines.find_map(|line| line.strip_prefix("ARG ALPINE=alpine:"));
    let version = image.and_then(|image| image.split('@').next());
    let version = version.ok_or("image/Dockerfile does not name the image of Alpine Linux")?;
    // The reports of Alpine are for a series.
    Ok(version.splitn(3, '.').take(2).collect::<Vec<_>>().join("."))
}

/// Whether the version is one of a package of Alpine, which ends with the count of its
/// builds. The reports of Alpine know in which build a weakness was repaired.
fn is_from_alpine(version: &str) -> bool {
    let build = version.rsplit_once("-r").map(|(_, build)| build);
    build.is_some_and(|build| !build.is_empty() && build.bytes().all(|b| b.is_ascii_digit()))
}

/// The parts of the image, from `versions.txt`. Their licenses are in `files.txt`. A line
/// there names the part that a file belongs to, then the libraries inside of it, and the
/// licenses of all of them together. So a program has the licenses of its file, and nobody
/// can say here which of them belongs to a library.
fn parts(versions: &str, files: &str, alpine: &str) -> Result<BTreeSet<Package>> {
    let mut licenses: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut programs: BTreeMap<&str, BTreeSet<(&str, &str)>> = BTreeMap::new();
    for line in files.lines() {
        let mut fields = line.split('\t');
        let (Some(_), Some(parts), Some(license), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(format!("files.txt has the line {line:?}").into());
        };
        let mut names = parts.split(" + ").filter_map(|one| one.split(' ').next());
        let part = names.next().unwrap_or_default();
        for library in names {
            programs.entry(library).or_default().insert((part, license));
        }
        licenses
            .entry(part)
            .or_default()
            .extend(license.split(" AND "));
    }
    let mut packages = BTreeSet::new();
    for line in versions.lines().filter(|line| !line.is_empty()) {
        let mut words = line.split(' ');
        let (Some(name), Some(version), Some(place), None) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            return Err(format!("versions.txt has the line {line:?}").into());
        };
        let license = licenses.get(name).map(|all| {
            let all: Vec<_> = all.iter().copied().collect();
            all.join(" AND ")
        });
        let inside = programs.get(name).filter(|_| license.is_none());
        let inside = inside.map(|programs| {
            let programs = programs.iter().map(|(program, license)| {
                format!("It is inside of {program}, whose file is under {license}.")
            });
            programs.collect::<Vec<_>>().join(" ")
        });
        let repository = place.strip_prefix("https://github.com/");
        // A path below the repository names a part of it.
        let repository = repository.filter(|path| path.split('/').count() == 2);
        packages.insert(Package {
            name: name.into(),
            version: version.into(),
            license,
            inside,
            place: place.into(),
            locator: match repository {
                _ if is_from_alpine(version) => {
                    format!("pkg:apk/alpine/{name}@{version}?distro=alpine-{alpine}")
                }
                Some(path) => format!("pkg:github/{}@{version}", path.to_lowercase()),
                // Without this, a scanner takes a package of any registry with this name.
                None => format!("pkg:generic/{name}@{}", version.replace(':', "%3A")),
            },
            known_as: KNOWN_AS
                .iter()
                .find(|(part, _)| *part == name)
                .map(|(_, product)| {
                    // Alpine adds the count of its builds, and ncurses the day of a patch.
                    let number = version.split(['-', '_']).next().unwrap_or(version);
                    format!("cpe:2.3:a:{product}:{number}:*:*:*:*:*:*:*")
                }),
        });
    }
    if packages.is_empty() {
        return Err("versions.txt has no part".into());
    }
    Ok(packages)
}

/// The lines `name version, license` up to the first text of a license.
fn rust(list: &str) -> Result<BTreeSet<Package>> {
    let mut lines = list.lines().skip_while(|line| !line.is_empty()).skip(1);
    let lines = lines.by_ref().take_while(|line| !line.is_empty());
    let mut packages = BTreeSet::new();
    for line in lines {
        let found = line.split_once(", ");
        let found = found.and_then(|(title, license)| Some((title.split_once(' ')?, license)));
        let Some(((name, version), license)) = found else {
            return Err(format!("the line {line:?} is no package").into());
        };
        packages.insert(Package {
            name: name.into(),
            version: version.into(),
            // Old packages have a slash for a choice.
            license: Some(license.replace('/', " OR ")),
            place: format!("https://crates.io/crates/{name}/{version}"),
            locator: format!("pkg:cargo/{name}@{version}"),
            inside: None,
            known_as: None,
        });
    }
    not_empty(packages)
}

/// A list of `tools/go-licenses.sh`. A title, how to get the source, and the modules are its
/// first three blocks. The title of a text below names the version of the standard library.
fn go(list: &str) -> Result<BTreeSet<Package>> {
    let package = |name: &str, version: &str, license: Option<String>| Package {
        name: name.into(),
        version: version.into(),
        license,
        inside: None,
        place: format!("https://pkg.go.dev/{name}@{version}"),
        locator: format!("pkg:golang/{name}@{version}"),
        known_as: None,
    };
    let modules = list.split("\n\n").nth(2).unwrap_or_default();
    let mut packages = BTreeSet::new();
    for line in modules.lines() {
        let found = line.rsplit_once('@').filter(|(name, version)| {
            !name.is_empty() && version.starts_with('v') && !line.contains(' ')
        });
        let (name, version) = found.ok_or_else(|| format!("the line {line:?} is no module"))?;
        packages.insert(package(name, version, None));
    }
    let packages = not_empty(packages)?;
    let mut lines = list.lines();
    let library = lines.find_map(|line| line.strip_prefix("the standard library of Go "));
    let library = library.ok_or("the list has no version of the standard library")?;
    let library = package("stdlib", library, Some("BSD-3-Clause".into()));
    Ok(packages.into_iter().chain([library]).collect())
}

/// The program contains SQLite, and the version of its package says nothing about that.
fn sqlite(root: &Path) -> Result<Package> {
    let metadata = licenses::metadata(root, &licenses::platform()?, None)?;
    let packages = metadata["packages"].as_array().ok_or("no packages")?;
    let package = packages.iter().find(|one| one["name"] == "libsqlite3-sys");
    let manifest = package.and_then(|one| one["manifest_path"].as_str());
    let manifest = Path::new(manifest.ok_or("the package libsqlite3-sys is not there")?);
    let header = fs::read_to_string(manifest.with_file_name("sqlite3").join("sqlite3.h"))?;
    let version = sqlite_version(&header).ok_or("sqlite3.h has no version")?;
    Ok(Package {
        name: "sqlite".into(),
        version: version.into(),
        // It is in the public domain, and the list of SPDX has this name for its notice.
        license: Some("blessing".into()),
        inside: None,
        place: "https://www.sqlite.org".into(),
        locator: format!("pkg:generic/sqlite@{version}"),
        known_as: Some(format!("cpe:2.3:a:sqlite:sqlite:{version}:*:*:*:*:*:*:*")),
    })
}

fn sqlite_version(header: &str) -> Option<&str> {
    let mut lines = header.lines();
    let value = lines.find_map(|line| line.strip_prefix("#define SQLITE_VERSION "))?;
    Some(value.trim().trim_matches('"'))
}

/// The headings `## name - version (license)`.
fn web_packages(list: &str) -> Result<BTreeSet<Package>> {
    let mut packages = BTreeSet::new();
    for line in list.lines().filter_map(|line| line.strip_prefix("## ")) {
        let found = line.strip_suffix(')').and_then(|line| {
            let (title, license) = line.rsplit_once(" (")?;
            let (name, version) = title.rsplit_once(" - ")?;
            Some((name, version, license))
        });
        // The text of a license can have a heading too.
        let Some((name, version, license)) = found else {
            continue;
        };
        packages.insert(Package {
            name: name.into(),
            version: version.into(),
            license: Some(license.into()),
            place: format!("https://www.npmjs.com/package/{name}/v/{version}"),
            locator: format!("pkg:npm/{}@{version}", name.replace('@', "%40")),
            inside: None,
            known_as: None,
        });
    }
    not_empty(packages)
}

fn not_empty(packages: BTreeSet<Package>) -> Result<BTreeSet<Package>> {
    match packages.is_empty() {
        true => Err("the list has no package".into()),
        false => Ok(packages),
    }
}

fn document(name: &str, packages: &BTreeSet<Package>, created: &str) -> Result<Value> {
    let image = "SPDXRef-Image";
    let mut entries = vec![json!({
        "SPDXID": image,
        "name": name,
        "downloadLocation": "https://github.com/stokaro/depaper",
        "filesAnalyzed": false,
        "licenseConcluded": "NOASSERTION",
        "licenseDeclared": "MIT",
        "copyrightText": "NOASSERTION",
        "primaryPackagePurpose": "CONTAINER",
    })];
    let mut relations = vec![json!({
        "spdxElementId": "SPDXRef-DOCUMENT",
        "relationshipType": "DESCRIBES",
        "relatedSpdxElement": image,
    })];
    let mut others = BTreeSet::new();
    for (number, package) in packages.iter().enumerate() {
        let id = format!("SPDXRef-Package-{number}");
        let license = match &package.license {
            None => "NOASSERTION".to_owned(),
            Some(text) => {
                let expression = spdx::Expression::parse(text).map_err(|error| {
                    format!("{} has the license {text:?}: {error}", package.name)
                })?;
                let names = expression.requirements();
                let names = names.filter_map(|one| match &one.req.license {
                    spdx::LicenseItem::Other(other) => Some(other.to_string()),
                    spdx::LicenseItem::Spdx { .. } => None,
                });
                others.extend(names);
                text.clone()
            }
        };
        let mut names = vec![json!({
            "referenceCategory": "PACKAGE-MANAGER",
            "referenceType": "purl",
            "referenceLocator": package.locator,
        })];
        names.extend(package.known_as.iter().map(|name| {
            json!({
                "referenceCategory": "SECURITY",
                "referenceType": "cpe23Type",
                "referenceLocator": name,
            })
        }));
        let mut entry = json!({
            "SPDXID": id,
            "name": package.name,
            "versionInfo": package.version,
            "downloadLocation": "NOASSERTION",
            "homepage": package.place,
            "filesAnalyzed": false,
            "licenseConcluded": "NOASSERTION",
            "licenseDeclared": license,
            "copyrightText": "NOASSERTION",
            "externalRefs": names,
        });
        if let Some(inside) = &package.inside {
            entry["licenseComments"] = json!(inside);
        }
        entries.push(entry);
        relations.push(json!({
            "spdxElementId": image,
            "relationshipType": "CONTAINS",
            "relatedSpdxElement": id,
        }));
    }
    let others: Vec<_> = others
        .iter()
        .map(|id| {
            json!({
                "licenseId": id,
                "extractedText": "The text is in /usr/share/licenses/depaper in the image.",
            })
        })
        .collect();
    // The name has to be another one for each document.
    let unique: String = name
        .chars()
        .map(|sign| {
            if sign.is_ascii_alphanumeric() || "-._".contains(sign) {
                sign
            } else {
                '-'
            }
        })
        .collect();
    let stamp: String = created.chars().filter(char::is_ascii_digit).collect();
    Ok(json!({
        "spdxVersion": "SPDX-2.3",
        "dataLicense": "CC0-1.0",
        "SPDXID": "SPDXRef-DOCUMENT",
        "name": name,
        "documentNamespace": format!("https://github.com/stokaro/depaper/sbom/{unique}-{stamp}"),
        "creationInfo": {
            "created": created,
            "creators": ["Organization: Stokaro", "Tool: depaper-xtask"],
        },
        "packages": entries,
        "relationships": relations,
        "hasExtractedLicensingInfos": others,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VERSIONS: &str = "depaper 0.1.0 https://github.com/stokaro/depaper\n\
        zxing 2.3.0 https://github.com/zxing-cpp/zxing-cpp\n\
        libzueci 1.0.1 https://github.com/zxing-cpp/zxing-cpp/tree/v2.3.0/core\n\
        musl 1.2.6-r7 https://musl.libc.org\n";
    const FILES: &str = "etc/group\tdepaper 0.1.0\tMIT\n\
        usr/bin/reader\tzxing 2.3.0 + libzueci 1.0.1 + musl 1.2.6-r7\tApache-2.0 AND MIT\n\
        usr/lib/ld-musl.so.1\tmusl 1.2.6-r7\tMIT\n\
        usr/share/zxing\tzxing 2.3.0\tLicenseRef-Lucent\n";
    const CRATES: &str = "The Rust packages in the program depaper\n\nserde 1.0.2, MIT OR Apache-2.0\n\
        old 0.1.0, MIT/Apache-2.0\n\nMIT License\n\nnot a 1.0.0, package\n";
    const MODULES: &str = "The Go modules in the program ptah\n\n\"go mod download <module>\" gets it.\n\n\
        github.com/hashicorp/yamux@v0.1.2\ngocloud.dev@v0.51.0\ngolang.org/x/net@v0.60.0\n\n\
        ===\nthe standard library of Go 1.27.5\n===\n\nMozilla Public License\n\na@v1\n";
    const WEB: &str = "# Licenses\n\n## @fluent/bundle - 0.19.1 (Apache-2.0)\n\ntext\n\n\
        ## react - 20.0.0 (MIT)\n\n## 1. Definitions\n";

    fn find<'a>(packages: &'a BTreeSet<Package>, name: &str) -> &'a Package {
        packages
            .iter()
            .find(|package| package.name == name)
            .unwrap()
    }

    #[test]
    fn a_part_has_its_version_its_source_and_its_license() {
        let parts = parts(VERSIONS, FILES, "3.25").unwrap();
        assert_eq!(parts.len(), 4);
        let zxing = find(&parts, "zxing");
        assert_eq!(zxing.version, "2.3.0");
        assert_eq!(
            zxing.license.as_deref(),
            Some("Apache-2.0 AND LicenseRef-Lucent AND MIT")
        );
        assert_eq!(zxing.locator, "pkg:github/zxing-cpp/zxing-cpp@2.3.0");
        // No file belongs to this one, and its place is no repository.
        let inner = find(&parts, "libzueci");
        assert_eq!(inner.license, None);
        assert_eq!(
            inner.inside.as_deref(),
            Some("It is inside of zxing, whose file is under Apache-2.0 AND MIT.")
        );
        assert_eq!(zxing.inside, None);
        assert_eq!(inner.locator, "pkg:generic/libzueci@1.0.1");
        let musl = find(&parts, "musl");
        assert_eq!(
            musl.locator,
            "pkg:apk/alpine/musl@1.2.6-r7?distro=alpine-3.25"
        );
        assert_eq!(
            musl.known_as.as_deref(),
            Some("cpe:2.3:a:musl-libc:musl:1.2.6:*:*:*:*:*:*:*")
        );
        for wrong in ["depaper 0.1.0\n", "depaper\n", ""] {
            assert!(super::parts(wrong, FILES, "3.25").is_err(), "{wrong:?}");
        }
        assert!(super::parts(VERSIONS, "etc/group depaper MIT\n", "3.25").is_err());
    }

    #[test]
    fn the_reports_of_alpine_are_for_its_series() {
        for version in ["3.25", "3.25.1"] {
            let dockerfile = format!("# syntax\nARG ALPINE=alpine:{version}@sha256:0\n");
            assert_eq!(alpine(&dockerfile).unwrap(), "3.25");
        }
        assert!(alpine("ARG DEBIAN=debian:trixie\n").is_err());
        assert!(is_from_alpine("6.6_p20261114-r0"));
        for other in ["1:2.1.5-3", "1.2.6", "20200211-2", "5.0-rc", "5.0-r"] {
            assert!(!is_from_alpine(other), "{other}");
        }
    }

    #[test]
    fn the_lists_end_where_the_texts_begin() {
        let crates = rust(CRATES).unwrap();
        assert_eq!(crates.len(), 2);
        assert_eq!(
            find(&crates, "old").license.as_deref(),
            Some("MIT OR Apache-2.0")
        );
        let modules = go(MODULES).unwrap();
        // The name of a module needs no slash.
        assert_eq!(modules.len(), 4);
        assert_eq!(find(&modules, "gocloud.dev").version, "v0.51.0");
        assert_eq!(find(&modules, "stdlib").locator, "pkg:golang/stdlib@1.27.5");
        for (old, new) in [
            ("gocloud.dev@v0.51.0", "gocloud.dev"),
            ("gocloud.dev@v0.51.0", "a b@v1"),
            ("library of Go 1.27.5", "library of Go"),
        ] {
            assert!(go(&MODULES.replace(old, new)).is_err(), "{old} -> {new}");
        }
        assert_eq!(find(&modules, "golang.org/x/net").version, "v0.60.0");
        let web = web_packages(WEB).unwrap();
        assert_eq!(web.len(), 2);
        assert_eq!(
            find(&web, "@fluent/bundle").locator,
            "pkg:npm/%40fluent/bundle@0.19.1"
        );
        for empty in ["", "a title\n\n\ntext\n"] {
            assert!(rust(empty).is_err() && go(empty).is_err() && web_packages(empty).is_err());
        }
    }

    #[test]
    fn the_header_names_the_version_of_sqlite() {
        let header =
            "#define SQLITE_VERSION_NUMBER 3054001\n#define SQLITE_VERSION        \"3.54.1\"\n";
        assert_eq!(sqlite_version(header), Some("3.54.1"));
        assert_eq!(
            sqlite_version("#define SQLITE_VERSION_NUMBER 3054001\n"),
            None
        );
        let found = sqlite(crate::root()).unwrap();
        assert!(found.version.starts_with("3."), "{}", found.version);
    }

    #[test]
    fn the_document_names_each_package_once() {
        let mut packages = parts(VERSIONS, FILES, "3.25").unwrap();
        packages.extend(rust(CRATES).unwrap());
        let document = document(
            "depaper 0.1.0 linux/amd64",
            &packages,
            "2027-01-01T00:00:00Z",
        );
        let document = document.unwrap();
        let entries = document["packages"].as_array().unwrap();
        assert_eq!(entries.len(), 1 + 6);
        let ids: BTreeSet<_> = entries
            .iter()
            .map(|one| one["SPDXID"].to_string())
            .collect();
        assert_eq!(ids.len(), entries.len());
        assert_eq!(document["relationships"].as_array().unwrap().len(), 1 + 6);
        // A license without a name in the list of SPDX needs an entry of its own.
        let others = document["hasExtractedLicensingInfos"].as_array().unwrap();
        assert_eq!(others.len(), 1);
        assert_eq!(others[0]["licenseId"], "LicenseRef-Lucent");
        let wrong = Package {
            license: Some("no license".into()),
            ..find(&packages, "serde").clone()
        };
        let error = super::document("image", &[wrong].into(), "").unwrap_err();
        assert!(error.to_string().contains("serde"), "{error}");
    }
}
