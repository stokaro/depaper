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
            pdfium: match path("DEPAPER_PDFIUM") {
                Some(library) => absolute(library),
                None => search(&library),
            },
            language_data: path("TESSDATA_PREFIX").map(absolute),
            fonts: font_folders(),
            own,
        }
    }

    /// The programs and libraries that are not there, and what does not work
    /// without them.
    pub fn missing(&self) -> Vec<(&Path, &'static str)> {
        let all = [
            (&self.file, "no document can be imported"),
            (
                &self.qpdf,
                "damaged PDF files and some forms cannot be imported",
            ),
            (&self.tesseract, "scans and pictures cannot be imported"),
            (
                &self.pdfium,
                "PDF files cannot be imported and have no thumbnails",
            ),
        ];
        let missing = all.into_iter().filter(|(program, _)| !program.is_file());
        missing.map(|(program, loss)| (&**program, loss)).collect()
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
    fn a_program_is_found_without_a_search_path() {
        let own = Path::new("/does/not/exist/depaper");
        assert!(search(own, "sh", None).is_absolute());
        assert_eq!(search(own, "sh", Some(OsStr::new("/dev"))), Path::new("sh"));
    }
}
