//! The programs and libraries that this crate starts.

use std::env;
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
        Self {
            file: search(&own, "file"),
            qpdf: search(&own, "qpdf"),
            tesseract: search(&own, "tesseract"),
            pdfium: match path("DEPAPER_PDFIUM") {
                Some(library) => absolute(library),
                None => search(&own, &library),
            },
            language_data: path("TESSDATA_PREFIX").map(absolute),
            own,
        }
    }
}

fn search(own: &Path, name: &str) -> PathBuf {
    let beside = own.parent().map(Path::to_owned);
    let search_path = env::var_os("PATH").unwrap_or_default();
    let mut places = beside.into_iter().chain(env::split_paths(&search_path));
    let found = places.find_map(|folder| {
        let file = folder.join(name);
        file.is_file()
            .then(|| std::path::absolute(&file).unwrap_or(file))
    });
    // The error for a program that is not there names it.
    found.unwrap_or_else(|| name.into())
}
