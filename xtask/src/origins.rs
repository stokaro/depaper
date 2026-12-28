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
const READ: [(&str, &str); 19] = [
    ("arcforge-core", "wimlib"),
    ("arcforge-core", "when an image is based on it. A WIM of"),
    ("craft-cms", "`.gpl`"),
    (
        "craft-odf",
        "otherwise the style it is based on would show through",
    ),
    ("craft-odf", "never a file or text taken from LibreOffice"),
    ("craft-odf", "headings and index headings are based on"),
    ("craft-odf", "is based on the bold"),
    ("craft-odf", "style based on Heading 2"),
    ("craft-odf", "A style based on a numbered heading"),
    ("craft-odf", "derived from the Graphics style"),
    ("craft-proof", "the upstream file is GPL-licensed"),
    ("craft-rtf", "Heading 2 is based on Heading"),
    (
        "getrandom",
        "Adapted from Linux's test in arch/x86/kernel/cpu/rdrand.c",
    ),
    ("gridcraft-engine", "copied from Excel for the web"),
    ("libc", "Mirrors `_STATVFSBUF_F_UNUSED` in the header"),
    (
        "libc",
        "adapted from https://github.com/torvalds/linux/blob/",
    ),
    (
        "portable-atomic",
        "Consider atomic operations based on disabling interrupts on single-core",
    ),
    (
        "pulldown-cmark",
        "Its author authorized the use of this GPL code",
    ),
    ("subsetter", "based on what ghostscript seems to keep"),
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
    let comments = comments(content);
    let mut found = Vec::new();
    for (index, (number, line)) in comments.iter().enumerate() {
        // A sentence often goes over two lines.
        let next = comments.get(index + 1);
        let next = next.filter(|(next, _)| *next == number + 1);
        let next = next.map(|(_, line)| words(line)).unwrap_or_default();
        let line_words = words(line);
        let both = format!("{line_words} {next}");
        // What begins in the next line is found there.
        let begins_here = |words: &str| {
            let mut places = both.match_indices(words);
            places.any(|(at, _)| at < line_words.len())
        };
        let is_taken = TAKEN.into_iter().any(begins_here)
            && PROGRAMS.iter().any(|program| both.contains(program));
        if is_taken || begins_here("general public license") || names_gpl(&line_words) {
            found.push((*number, *line));
        }
    }
    found
}

/// The lines with a comment, and their numbers. The inner lines of a long
/// comment in C often have no sign of their own.
fn comments(content: &str) -> Vec<(usize, &str)> {
    let mut is_open = false;
    let mut found = Vec::new();
    for (index, line) in content.lines().enumerate() {
        let has_sign = line.trim_start().starts_with(['*', '#', ';'])
            || line.contains("//")
            || line.contains("/*");
        if is_open || has_sign {
            found.push((index + 1, line));
        }
        // In a comment of one line these characters are a part of a path.
        let start = line.split("//").next().unwrap_or_default().rfind("/*");
        let end = line.rfind("*/");
        is_open = match (start, end) {
            (Some(start), Some(end)) => start > end,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => is_open,
        };
    }
    found
}

/// The text of a line in lower case, without the signs of the comment.
fn words(line: &str) -> String {
    let is_sign = |letter: char| letter.is_whitespace() || "/*!#;".contains(letter);
    line.trim_matches(is_sign).to_lowercase()
}

/// GPL, LGPL and AGPL as words, also with a version, as in `LGPLv2.1+`.
fn names_gpl(line: &str) -> bool {
    line.split(|letter: char| !letter.is_ascii_alphabetic())
        .map(|word| word.strip_suffix('v').unwrap_or(word))
        .any(|word| ["gpl", "lgpl", "agpl"].contains(&word))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(content: &str) -> Vec<usize> {
        let found = questions(content);
        found.iter().map(|(number, _)| *number).collect()
    }

    #[test]
    fn a_license_is_a_question_in_each_spelling() {
        let names = [
            "GPL",
            "the GPL-3.0",
            "GPLv2 or later",
            "GPLv3",
            "GPL3",
            "LGPLv2.1+",
            "AGPLv3",
            "GNU General Public License",
        ];
        for name in names {
            let line = format!("// This file is under the {name}.\n");
            assert_eq!(numbers(&line), [1], "{name}");
        }
        assert!(numbers("// The gplay format and a gplvalue.\n").is_empty());
    }

    #[test]
    fn a_long_comment_needs_no_sign_in_each_line() {
        let content = "/*\n\
                       Ported from FFmpeg.\n\
                       */\n\
                       let text = \"ported from FFmpeg\";\n\
                       /* One line. */\n\
                       let text = \"ported from FFmpeg\";\n\
                       // All files in src/*\n\
                       let text = \"ported from FFmpeg\";\n\
                       ; Adapted from x264\n";
        assert_eq!(numbers(content), [2, 9]);
    }

    #[test]
    fn a_sentence_can_go_over_two_lines() {
        let content = "// A Rust port\n\
                       // of the decoder in FFmpeg.\n\
                       let one = 1;\n\
                       /* This is under the GNU General\n \
                       * Public License. */\n\
                       let two = 2;\n\
                       // A port\n\
                       let three = 3;\n\
                       // of FFmpeg.\n";
        assert_eq!(numbers(content), [1, 4]);
    }

    #[test]
    fn a_port_of_a_copyleft_program_is_a_question() {
        let content = "// The filter of the standard, clause 8.7.\n\
                       /// Ported from the function in\n\
                       /// FFmpeg that reads the picture sets.\n\
                       let ffmpeg = \"ported from\";\n\
                       // The answers are the same as those of FFmpeg.\n\
                       //! This file is under the LGPL-2.1.\n";
        assert_eq!(numbers(content), [2, 6]);
    }

    #[test]
    fn only_the_reviewed_base_image_line_passes() {
        let line = "/// A file is selected when an image is based on it. A WIM of";
        let comment = format!("{line}\n/// wimlib-imagex capture --delta-from.");
        assert_eq!(numbers(&comment), [1]);
        assert!(was_read("arcforge-core", line));
        assert!(!was_read("another", line));
        assert!(!was_read("arcforge-core", "/// The decoder is based on"));
    }

    #[test]
    fn a_place_that_was_read_passes_only_in_its_package() {
        let line = "    // Adapted from Linux's test in arch/x86/kernel/cpu/rdrand.c";
        assert!(was_read("getrandom", line));
        assert!(!was_read("another", line));
        assert!(!was_read("getrandom", "// Ported from Linux's test"));
    }
}
