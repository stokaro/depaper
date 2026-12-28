//! The programs and libraries that this crate starts.

use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Where the programs are. A path that does not exist is an error only when
/// the program is needed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Programs {
    /// Depaper itself, or another program that calls
    /// [`child_process`](crate::child_process).
    pub own: PathBuf,
    pub file: PathBuf,
    pub qpdf: PathBuf,
    pub tesseract: PathBuf,
    pub zxing: PathBuf,
    /// The library file of PDFium.
    pub pdfium: PathBuf,
    /// The folder with the languages of Tesseract, if it is not the usual one.
    pub language_data: Option<PathBuf>,
    /// The folders with the free fonts that stand in for the fonts which a PDF
    /// names and does not contain. [`docs/decisions/document-engines.md`][1]
    /// has the list. A folder that does not exist is no error: then letters
    /// are missing on such pages, and the result says so.
    ///
    /// [1]: https://github.com/stokaro/depaper/blob/main/docs/decisions/document-engines.md
    pub fonts: Vec<PathBuf>,
    /// Other files and folders that the programs need, for example the program behind a
    /// script. A child process can read and start nothing that has no place here.
    pub others: Vec<PathBuf>,
}

impl Programs {
    /// The version of PDFium that `tools/install-pdfium.sh` installs.
    pub const PDFIUM_VERSION: &'static str = "161.0.8218";

    /// Looks beside this program and in the search path. `DEPAPER_PDFIUM` and
    /// `TESSDATA_PREFIX` can say where PDFium and the languages are.
    pub fn find() -> Self {
        let own = env::current_exe().unwrap_or_else(|_| "depaper".into());
        let library = format!(
            "{}pdfium{}",
            env::consts::DLL_PREFIX,
            env::consts::DLL_SUFFIX
        );
        let path = |name| {
            env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let absolute = |path: PathBuf| std::path::absolute(&path).unwrap_or(path);
        let search_path = env::var_os("PATH");
        let search = |name| search(&own, name, search_path.as_deref());
        Self {
            file: search("file"),
            qpdf: search("qpdf"),
            tesseract: search("tesseract"),
            zxing: search("ZXingReader"),
            pdfium: match path("DEPAPER_PDFIUM") {
                Some(library) => absolute(library),
                None => search(&library),
            },
            language_data: path("TESSDATA_PREFIX").map(absolute),
            fonts: font_folders(),
            others: Vec::new(),
            own,
        }
    }

    /// What each child process may read, beside the system and its own document. An
    /// administrator can put fonts and languages at another place and leave a link, and
    /// the system asks for the right at that place.
    pub(crate) fn places(&self) -> Vec<PathBuf> {
        let programs = [
            &self.own,
            &self.file,
            &self.qpdf,
            &self.tesseract,
            &self.zxing,
            &self.pdfium,
        ];
        let data = self.language_data.iter().chain(&self.fonts);
        let mut places: Vec<_> = programs.into_iter().chain(data.clone()).cloned().collect();
        places.extend(self.others.iter().cloned());
        for folder in data {
            find_links(folder, DEEPEST, &mut places);
        }
        places
    }

    /// The programs and libraries that are not there.
    pub fn missing(&self) -> Vec<MissingProgram<'_>> {
        let all = [
            ("file", &self.file, "no document can be imported"),
            (
                "qpdf",
                &self.qpdf,
                "damaged PDF files and some forms cannot be imported",
            ),
            (
                "tesseract",
                &self.tesseract,
                "scans and pictures cannot be imported",
            ),
            (
                "ZXingReader",
                &self.zxing,
                "barcodes in OCR zones cannot be read",
            ),
            (
                "pdfium",
                &self.pdfium,
                "PDF files cannot be imported and have no thumbnails",
            ),
        ];
        let missing = all.into_iter().filter(|(_, path, _)| !path.is_file());
        let missing = missing.map(|(name, path, loss)| MissingProgram { name, path, loss });
        missing.collect()
    }
}

/// A program or a library that is not there.
#[derive(Clone, Copy, Debug)]
pub struct MissingProgram<'a> {
    pub name: &'static str,
    /// Where it should be.
    pub path: &'a Path,
    /// What does not work without it, for the log.
    pub loss: &'static str,
}

/// How many folders inside each other are searched for links.
const DEEPEST: usize = 8;
/// Nobody has more fonts and languages at other places.
const MOST_LINKS: usize = 5_000;

/// Adds the places where the links in a folder lead.
fn find_links(folder: &Path, depth: usize, places: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
        if is_link && places.len() < MOST_LINKS {
            places.extend(path.canonicalize());
        }
        if depth > 0 && path.is_dir() {
            find_links(&path, depth - 1, places);
        }
    }
}

fn font_folders() -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        let own = env::home_dir().map(|home| home.join("Library/Fonts"));
        return own.into_iter().chain(["/Library/Fonts".into()]).collect();
    }
    let folders = [
        "/usr/share/fonts",
        // The package of Debian puts the font for Korean only here.
        "/usr/share/fonts-droid-fallback",
        "/usr/local/share/fonts",
    ];
    folders.map(PathBuf::from).into()
}

fn search(own: &Path, name: &str, search_path: Option<&OsStr>) -> PathBuf {
    let beside = own.parent().map(Path::to_owned);
    // Without the variable, the system starts the programs in these folders.
    let search_path = search_path.unwrap_or(OsStr::new("/bin:/usr/bin"));
    let mut places = beside.into_iter().chain(env::split_paths(search_path));
    let found = places.find_map(|folder| {
        let file = folder.join(name);
        file.is_file()
            .then(|| std::path::absolute(&file).unwrap_or(file))
    });
    // The error for a program that is not there names it.
    found.unwrap_or_else(|| name.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_behind_links_can_be_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        for name in ["fonts/latin", "own/more"] {
            std::fs::create_dir_all(path(name)).unwrap();
        }
        for name in ["own/a.ttf", "own/more/b.ttf", "c.ttf"] {
            std::fs::write(path(name), "").unwrap();
        }
        let link = |from: &str, to: &str| std::os::unix::fs::symlink(path(from), path(to)).unwrap();
        link("own/a.ttf", "fonts/latin/a.ttf");
        link("own/more", "fonts/more");
        link("c.ttf", "own/more/c.ttf");
        link("nowhere", "fonts/broken");
        let mut places = Vec::new();
        find_links(&path("fonts"), DEEPEST, &mut places);
        places.sort();
        let wanted =
            ["c.ttf", "own/a.ttf", "own/more"].map(|name| path(name).canonicalize().unwrap());
        assert_eq!(places, wanted);
    }

    #[test]
    fn a_program_is_found_without_a_search_path() {
        let own = Path::new("/does/not/exist/depaper");
        assert!(search(own, "sh", None).is_absolute());
        assert_eq!(search(own, "sh", Some(OsStr::new("/dev"))), Path::new("sh"));
    }
}
