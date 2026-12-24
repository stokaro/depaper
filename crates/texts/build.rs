//! Puts the catalogs of `locales/` into the program.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{env, fs, io};

use unic_langid::LanguageIdentifier;

#[path = "src/catalog.rs"]
mod catalog;

const FOLDER: &str = "locales";

/// The language of the source. The others are translations of it.
const SOURCE: &str = "en";

fn main() -> ExitCode {
    println!("cargo::rerun-if-changed={FOLDER}");
    match write() {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            for line in problem.lines() {
                println!("cargo::error={line}");
            }
            ExitCode::FAILURE
        }
    }
}

fn write() -> Result<(), String> {
    let mut catalogs = Vec::new();
    for path in files().map_err(|error| format!("cannot read {FOLDER}: {error}"))? {
        let code = code(&path)?;
        let source = fs::read_to_string(&path);
        let source = source.map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let texts = catalog::prepare(&path.display().to_string(), &source, code == SOURCE)?;
        catalogs.push((code, texts));
    }
    // The language of the source comes first, and then the others by their code.
    catalogs.sort_by_key(|(code, _)| (code != SOURCE, code.clone()));
    if catalogs.first().is_none_or(|(code, _)| code != SOURCE) {
        return Err(format!("{FOLDER}/{}.ftl is missing", SOURCE));
    }
    let folder = env::var_os("OUT_DIR").ok_or("cargo has named no OUT_DIR")?;
    let written = fs::write(
        Path::new(&folder).join("catalogs.rs"),
        format!("&{catalogs:?}"),
    );
    written.map_err(|error| format!("cannot write the catalogs: {error}"))
}

fn files() -> io::Result<Vec<PathBuf>> {
    let entries = fs::read_dir(FOLDER)?;
    let paths: io::Result<Vec<_>> = entries.map(|entry| Ok(entry?.path())).collect();
    let is_catalog = |path: &PathBuf| path.extension().is_some_and(|ending| ending == "ftl");
    Ok(paths?.into_iter().filter(is_catalog).collect())
}

/// The language of a file, from its name.
fn code(path: &Path) -> Result<String, String> {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    match name.parse::<LanguageIdentifier>() {
        Ok(language) if language.to_string() == name => Ok(name.into_owned()),
        Ok(language) => Err(format!(
            "{}: the name must be {language}.ftl",
            path.display()
        )),
        Err(_) => Err(format!(
            "{}: the name must be the code of a language, such as de.ftl or pt-BR.ftl",
            path.display()
        )),
    }
}
