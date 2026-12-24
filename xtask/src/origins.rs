//! Finds comments in packages that name a program under a copyleft license as
//! the origin of the code, or such a license itself. The license in the
//! description of a package does not show that. One decoder for pictures had
//! "MIT OR Apache-2.0" there, and its comments call parts of it a port of
//! `FFmpeg`.
//!
//! Such a comment is a question and no answer. Somebody reads the place, and
//! writes it into [`READ`] or does not use the package. A package without
//! comments about its origin passes, so somebody still has to look at a new
//! package. `xtask/origins.md` has what was read so far.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::Result;

/// How comments say that code comes from somewhere else, in lower case.
const TAKEN: [&str; 14] = [
    "ported from",
    "port of",
    "translated from",
    "translation of",
    "transcribed from",
    "adapted from",
    "copied from",
    "taken from",
    "borrowed from",
    "derived from",
    "based on",
    "line by line",
    "line-by-line",
    "mirrors",
];

/// Programs and libraries under a copyleft license that do what Depaper and its
/// packages do.
const PROGRAMS: [&str; 29] = [
    "abiword",
    "antiword",
    "busybox",
    "catdoc",
    "ffmpeg",
    "ghostscript",
    "gimp",
    "glibc",
    "gnumeric",
    "itext",
    "jbig2dec",
    "kvazaar",
    "libav",
    "libde265",
    "libheif",
    "libmspack",
    "libreoffice",
    "linux kernel",
    "linux's",
    "mupdf",
    "openoffice",
    "p7zip",
    "paperless",
    "poppler",
    "torvalds/linux",
    "wimlib",
    "x264",
    "x265",
    "xpdf",
];

/// The places that somebody read: the package, and a part of the line. A new
/// version of the package passes as long as the line stays.
const READ: [(&str, &str); 3] = [
    (
        "getrandom",
        "Adapted from Linux's test in arch/x86/kernel/cpu/rdrand.c",
    ),
    ("libc", "Mirrors `_STATVFSBUF_F_UNUSED` in the header"),
    (
        "libc",
        "adapted from https://github.com/torvalds/linux/blob/",
    ),
];

/// Fails with all places that nobody read.
pub fn check<'a>(packages: impl Iterator<Item = (&'a str, &'a Path)>) -> Result<()> {
    let mut found = String::new();
    for (package, folder) in packages {
        in_folder(package, folder, &mut found)?;
    }
    if found.is_empty() {
        return Ok(());
    }
    Err(format!(
        "comments name a copyleft program or license as the origin of code:\n{found}\
         Read the places. If the code is free to use, add them to READ in \
         xtask/src/origins.rs and to xtask/origins.md. If not, do not use the package."
    )
    .into())
}

fn in_folder(package: &str, folder: &Path, found: &mut String) -> Result<()> {
    let mut entries = fs::read_dir(folder)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            // These are not in the program.
            let left_out = ["tests", "test", "benches", "examples", "target"];
            if !left_out.iter().any(|name| entry.file_name() == *name) {
                in_folder(package, &path, found)?;
            }
            continue;
        }
        let kinds = ["rs", "c", "h", "cc", "cpp", "S", "s", "asm"];
        let kind = path.extension().unwrap_or_default();
        if !kinds.iter().any(|of| kind == *of) {
            continue;
        }
        let content = fs::read(&path)?;
        for (number, line) in questions(&String::from_utf8_lossy(&content)) {
            if !was_read(package, line) {
                let path = path.display();
                writeln!(found, "  {package}, {path}:{number}\n    {}", line.trim())?;
            }
        }
    }
    Ok(())
}

fn was_read(package: &str, line: &str) -> bool {
    let line = line.to_lowercase();
    READ.iter()
        .any(|(of, part)| *of == package && line.contains(&part.to_lowercase()))
}

/// The lines, with their numbers, that name such an origin or license.
fn questions(content: &str) -> Vec<(usize, &str)> {
    let lines: Vec<_> = content.lines().collect();
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if !is_comment(line) {
            continue;
        }
        let lower = line.to_lowercase();
        // A sentence often goes on in the next line.
        let next = lines.get(index + 1).filter(|next| is_comment(next));
        let both = lower.clone() + &next.map(|next| next.to_lowercase()).unwrap_or_default();
        let is_taken = TAKEN.iter().any(|words| lower.contains(words))
            && PROGRAMS.iter().any(|name| both.contains(name));
        if is_taken || lower.contains("general public license") || names_gpl(&lower) {
            found.push((index + 1, *line));
        }
    }
    found
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with(['*', '#']) || line.contains("//") || line.contains("/*")
}

/// GPL, LGPL and AGPL as words.
fn names_gpl(line: &str) -> bool {
    line.split(|letter: char| !letter.is_ascii_alphabetic())
        .any(|word| ["gpl", "lgpl", "agpl"].contains(&word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_of_a_copyleft_program_is_a_question() {
        let content = "// The filter of the standard, clause 8.7.\n\
                       /// Ported from the function in\n\
                       /// FFmpeg that reads the picture sets.\n\
                       let ffmpeg = \"ported from\";\n\
                       // The answers are the same as those of FFmpeg.\n\
                       //! This file is under the LGPL-2.1.\n";
        let found: Vec<_> = questions(content)
            .iter()
            .map(|(number, _)| *number)
            .collect();
        assert_eq!(found, [2, 6]);
    }

    #[test]
    fn a_place_that_was_read_passes_only_in_its_package() {
        let line = "    // Adapted from Linux's test in arch/x86/kernel/cpu/rdrand.c";
        assert!(was_read("getrandom", line));
        assert!(!was_read("another", line));
        assert!(!was_read("getrandom", "// Ported from Linux's test"));
    }
}
