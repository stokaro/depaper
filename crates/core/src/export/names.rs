//! The names of the files in an export.

use std::collections::{HashMap, HashSet};

use depaper_database::folded_path;
use depaper_storage::{EXPORT_WORK, bundle_name};
use ring::digest::{SHA256, digest};

use super::Choices;
use super::written::WRITTEN;

/// In bytes, because file systems count them.
const LONGEST: usize = 255;

const THUMBNAIL: &str = "-thumbnail.webp";
const ARCHIVE: &str = "-archive.pdf";
const MANIFEST: &str = "-manifest.json";

pub(super) const MAIN_MANIFEST: &str = "manifest.json";
pub(super) const METADATA: &str = "metadata.json";
pub(super) const BUNDLES: &str = "share_link_bundles";

/// A folder that once held plain backups can still have bearer links in
/// filenames. Leave it intact, even if the caller asked for cleanup.
pub(super) fn check_bundle_names(root: &std::path::Path) -> std::io::Result<()> {
    use depaper_storage::SourceFolder;
    let folder = match SourceFolder::open(root, BUNDLES.as_ref()) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    let mut found = false;
    folder.each(|name, _| found |= name.as_encoded_bytes().ends_with(b".zip"))?;
    if found {
        return Err(std::io::Error::other(
            "a previous export may name public links. Choose a fresh folder for a protected export",
        ));
    }
    Ok(())
}
const LOGO: &str = "logo";

/// Where the name of a document comes from.
pub(super) enum Stem<'a> {
    /// Its date, its correspondent and its title.
    Name(String),
    /// The path of the original in the media folder.
    Path(&'a str),
}

/// The files of one document, relative to the export.
pub(super) struct DocumentNames {
    pub original: String,
    pub thumbnail: String,
    pub archive: String,
    pub manifest: String,
}

/// Every name that is in use. An archive can have a million files, so it keeps only a sum of
/// each name.
///
/// Many a disk takes `Rent.pdf` and `rent.pdf` for one file. In a backup, one of them would be
/// lost. So names count without regard to case, on each disk.
pub(super) struct Names {
    /// Whether the target has two files for two such names.
    tells_apart: bool,
    /// The names without an extension. The number is the next one to try.
    stems: HashMap<[u8; 16], u32>,
    files: HashSet<[u8; 16]>,
    /// The files that belong to this export.
    kept: HashSet<[u8; 16]>,
}

fn sum(name: &str) -> [u8; 16] {
    sum_of(&folded_path(name))
}

pub(super) fn sum_of(text: &str) -> [u8; 16] {
    let sum = digest(&SHA256, text.as_bytes());
    let (first, _) = sum.as_ref().split_first_chunk().expect("it has 32 bytes");
    *first
}

/// With `-p`, each kind of file has a folder.
fn within(folder: &str, choices: &Choices, name: &str) -> String {
    match choices.use_folder_prefix {
        true => format!("{folder}/{name}"),
        false => name.into(),
    }
}

/// The last part of a path so that it has at most this many bytes with an addition.
fn cut(stem: &str, addition: usize) -> &str {
    let last = stem.rfind('/').map_or(0, |slash| slash + 1);
    let longest = last + LONGEST - addition;
    &stem[..stem.floor_char_boundary(longest)]
}

/// The parts of a path of the media folder before and from the point of its extension.
fn parts(path: &str) -> (&str, &str) {
    let last = path.rfind('/').map_or(0, |slash| slash + 1);
    let point = path[last..].rfind('.').filter(|point| *point > 0);
    let (stem, extension) = path.split_at(point.map_or(path.len(), |point| last + point));
    let is_usual = |letter: char| letter.is_ascii_alphanumeric();
    // A title can have a point too.
    let is_extension =
        extension.len() <= THUMBNAIL.len() && extension.chars().skip(1).all(is_usual);
    match is_extension {
        true => (stem, extension),
        false => (path, ""),
    }
}

impl Names {
    pub fn new(tells_apart: bool) -> Self {
        let mut names = Self {
            tells_apart,
            stems: HashMap::new(),
            files: HashSet::new(),
            kept: HashSet::new(),
        };
        for name in [MAIN_MANIFEST, METADATA, WRITTEN] {
            names.files.insert(sum(name));
            names.keep(name);
        }
        names
    }

    /// Finds free names for a document. The stem is the name without the extension, and no two
    /// documents have the same one, also with different extensions.
    pub fn document(
        &mut self,
        stem: &Stem<'_>,
        extension: &str,
        choices: &Choices,
    ) -> DocumentNames {
        let (stem, extension) = match stem {
            Stem::Name(name) => (name.as_str(), extension),
            // The extension in the media folder can be another one than the usual one.
            Stem::Path(path) => parts(path),
        };
        // A media directory can have the same name as our private scratch
        // directory. Reserve it before choosing the names for the manifest.
        let safe;
        let top = stem.split('/').next().unwrap_or_default();
        let stem = if !choices.use_folder_prefix && folded_path(top) == EXPORT_WORK {
            safe = format!("_{stem}");
            &safe
        } else {
            stem
        };
        let first = sum(stem);
        let longest = extension.len().max(THUMBNAIL.len());
        loop {
            let next = self.stems.entry(first).or_default();
            let more = match *next {
                0 => String::new(),
                number => format!("_{number:02}"),
            };
            *next += 1;
            let stem = format!("{}{more}", cut(stem, longest + more.len()));
            // Another document can have this very name.
            if !more.is_empty() {
                let is_free = !self.stems.contains_key(&sum(&stem));
                if !is_free {
                    continue;
                }
            }
            let names = DocumentNames {
                original: within("originals", choices, &format!("{stem}{extension}")),
                thumbnail: within("thumbnails", choices, &format!("{stem}{THUMBNAIL}")),
                archive: within("archive", choices, &format!("{stem}{ARCHIVE}")),
                manifest: within("json", choices, &format!("{stem}{MANIFEST}")),
            };
            let all = [
                &names.original,
                &names.thumbnail,
                &names.archive,
                &names.manifest,
            ];
            let all = all.map(|name| sum(name));
            if all.iter().all(|name| !self.files.contains(name)) {
                self.stems.entry(sum(&stem)).or_insert(1);
                self.files.extend(all);
                return names;
            }
        }
    }

    /// The place of a bundle. Its slug is unique.
    pub fn bundle(slug: &str) -> String {
        format!("{BUNDLES}/{}", bundle_name(slug))
    }

    /// `name` is the name in the folder of the logos. It comes before the names of the
    /// documents, because a path of a document can be the same.
    pub fn logo(&mut self, name: &str) -> String {
        let name = format!("{LOGO}/{name}");
        self.files.insert(sum(&name));
        name
    }

    /// This file belongs to the export.
    pub fn keep(&mut self, name: &str) {
        let sum = self.sum_here(name);
        self.kept.insert(sum);
    }

    /// Whether the export has a file of this name. Everything else can be deleted.
    pub fn has(&self, name: &str) -> bool {
        self.kept.contains(&self.sum_here(name))
    }

    /// Two names of the same file in the target have the same key.
    pub fn key(&self, name: &str) -> [u8; 16] {
        self.sum_here(name)
    }

    /// On a disk that takes two names for one file, the list of the folder can have another
    /// form of the name than the one that was written.
    fn sum_here(&self, name: &str) -> [u8; 16] {
        match self.tells_apart {
            true => sum_of(name),
            false => sum(name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(stems: &[Stem<'_>], extensions: &[&str], choices: &Choices) -> Vec<String> {
        let mut names = Names::new(true);
        let all = stems.iter().zip(extensions);
        let all = all.map(|(stem, extension)| names.document(stem, extension, choices).original);
        all.collect()
    }

    fn name(text: &str) -> Stem<'_> {
        Stem::Name(text.into())
    }

    #[test]
    fn each_document_has_its_own_name() {
        let stems = [
            name("Same"),
            name("Same"),
            name("same"),
            name("Same_01"),
            name("Same"),
            // The thumbnail of the first one has this name.
            name("Same-thumbnail"),
        ];
        let extensions = [".pdf", ".png", ".pdf", ".pdf", ".pdf", ".webp"];
        let found = names(&stems, &extensions, &Choices::default());
        let expected = [
            "Same.pdf",
            "Same_01.png",
            "same_02.pdf",
            "Same_01_01.pdf",
            "Same_03.pdf",
            "Same-thumbnail_01.webp",
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn a_path_of_the_media_folder_keeps_its_folders() {
        let choices = Choices {
            use_folder_prefix: true,
            ..Choices::default()
        };
        let stems = [
            Stem::Path("2024/Acme Inc./Rent.pdf"),
            Stem::Path("2024/Acme Inc./Rent.jpg"),
            Stem::Path("0000012"),
            Stem::Path("a.b/Meeting. With all"),
            Stem::Path(".pdf"),
        ];
        let expected = [
            "originals/2024/Acme Inc./Rent.pdf",
            "originals/2024/Acme Inc./Rent_01.jpg",
            "originals/0000012",
            "originals/a.b/Meeting. With all",
            "originals/.pdf",
        ];
        assert_eq!(names(&stems, &[""; 5], &choices), expected);
    }

    #[test]
    fn a_long_name_has_place_for_each_addition() {
        let title = "ü".repeat(127);
        let folder = "f".repeat(200);
        let path = format!("{folder}/{title}.pdf");
        let mut all = Names::new(true);
        for _ in 0..200 {
            for stem in [Stem::Name(title.clone()), Stem::Path(&path)] {
                let names = all.document(&stem, ".pdf", &Choices::default());
                for name in [
                    names.original,
                    names.thumbnail,
                    names.archive,
                    names.manifest,
                ] {
                    let last = name.rsplit('/').next().unwrap();
                    assert!(last.len() <= LONGEST, "{name}");
                    assert_eq!(name.starts_with(&folder), name.contains('/'));
                }
            }
        }
    }

    #[test]
    fn an_other_form_of_a_name_is_the_same_file_on_some_disks() {
        for (tells_apart, is_known) in [(true, false), (false, true)] {
            let mut names = Names::new(tells_apart);
            names.keep("Büro/Rent.pdf");
            assert!(names.has("Büro/Rent.pdf") && names.has(MAIN_MANIFEST));
            assert_eq!(names.has("Bu\u{308}ro/rent.pdf"), is_known);
            assert!(!names.has("Rent.pdf"));
        }
    }
}
