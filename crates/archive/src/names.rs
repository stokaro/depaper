//! The names of the files in a ZIP file.
//!
//! A program that unpacks it gives a file its name on the disk of a stranger. So a
//! name never leaves the folder there, and two names are never one file, also on a
//! disk that ignores the case.

use std::collections::{HashMap, HashSet};

use depaper_database::folded_path;

/// In bytes, because file systems count them.
const LONGEST_FILE_NAME: usize = 255;

/// Windows gives these names to devices, also with an extension.
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];

/// The same with one of these behind `com` or `lpt`.
const PORTS: &str = "0123456789\u{b9}\u{b2}\u{b3}";

/// The names that are taken, in the form in which equal ones can be one file.
#[derive(Default)]
pub(crate) struct Names {
    files: HashSet<String>,
    folders: HashSet<String>,
    /// The next number for a name that comes again. Otherwise 10,000 documents with
    /// one title would try 50 million names.
    next: HashMap<String, u32>,
}

impl Names {
    /// The name for one more file, in a [`portable`] form. If the name is taken, it gets
    /// `_01`, `_02` and so on before its extension.
    pub fn take(&mut self, path: &str) -> String {
        let path = self.beside_files(&portable(path));
        let (folder, file) = path.split_at(path.rfind('/').map_or(0, |place| place + 1));
        let dot = file.rfind('.').filter(|place| *place > 0);
        let (stem, extension) = file.split_at(dot.unwrap_or(file.len()));
        let first = folded_path(&path);
        let mut number = self.next.get(&first).copied().unwrap_or(0);
        loop {
            let name = match number {
                0 => path.clone(),
                _ => {
                    let ending = format!("_{number:02}{extension}");
                    let longest = LONGEST_FILE_NAME.saturating_sub(ending.len());
                    let stem = &stem[..stem.floor_char_boundary(longest)];
                    format!("{folder}{stem}{ending}")
                }
            };
            number += 1;
            let form = folded_path(&name);
            if !self.files.contains(&form) && !self.folders.contains(&form) {
                self.next.insert(first, number);
                self.folders.extend(folders(&form).map(str::to_owned));
                self.files.insert(form);
                return name;
            }
        }
    }

    /// The same path, with a number behind each folder whose name a file has already.
    fn beside_files(&self, path: &str) -> String {
        let mut parts = path.split('/').peekable();
        let mut found = String::new();
        while let Some(part) = parts.next() {
            let start = found.len();
            found += part;
            if parts.peek().is_none() {
                break;
            }
            let mut number = 0;
            while self.files.contains(&folded_path(&found)) {
                number += 1;
                found.truncate(start);
                found += &format!("{part}_{number:02}");
            }
            found.push('/');
        }
        found
    }
}

/// `a` and `a/b` for `a/b/c`.
fn folders(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(place, _)| &path[..place])
}

/// The path in a form that each system can write, and without a way out of its folder.
/// One name that Windows refuses can keep a program there from unpacking all the
/// others.
pub fn portable(path: &str) -> String {
    let parts = path.split('/').map(part).filter(|part| !part.is_empty());
    let parts: Vec<_> = parts.collect();
    match parts.is_empty() {
        true => "_".into(),
        false => parts.join("/"),
    }
}

fn part(name: &str) -> String {
    let is_bad = |c: char| c.is_control() || r#"\:*?"<>|"#.contains(c);
    let mut name = name.replace(is_bad, "-");
    // The download contract also rules out two dots within a name.
    let mut after_dot = false;
    name.retain(|c| {
        let keep = c != '.' || !after_dot;
        after_dot = c == '.';
        keep
    });
    // Windows leaves these out at the end, so `..` is nothing too.
    let name = name.trim_end_matches(['.', ' ']);
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_lowercase();
    let is_port = ["com", "lpt"].iter().any(|port| {
        let mut number = stem.strip_prefix(port).unwrap_or_default().chars();
        number.next().is_some_and(|sign| PORTS.contains(sign)) && number.next().is_none()
    });
    match is_port || DEVICES.contains(&&*stem) {
        true => format!("_{name}"),
        false => name.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(paths: &[&str]) -> Vec<String> {
        let mut names = Names::default();
        paths.iter().map(|path| names.take(path)).collect()
    }

    #[test]
    fn a_name_works_on_each_system() {
        for (path, expected) in [
            ("2026/Rent.pdf", "2026/Rent.pdf"),
            ("a:b*c?/d\"e<f>g|h\\i.pdf", "a-b-c-/d-e-f-g-h-i.pdf"),
            ("Company Inc./ a. ./b.", "Company Inc/ a/b"),
            ("line\r\nend\0.txt", "line--end-.txt"),
            ("\u{fc} \u{65e5}\u{672c}.pdf", "\u{fc} \u{65e5}\u{672c}.pdf"),
            ("nul.pdf", "_nul.pdf"),
            ("Con/Bill.pdf", "_Con/Bill.pdf"),
            ("a/COM1.tar.gz", "a/_COM1.tar.gz"),
            ("lpt\u{b2}.pdf", "_lpt\u{b2}.pdf"),
            ("common.pdf", "common.pdf"),
            ("com10.pdf", "com10.pdf"),
        ] {
            assert_eq!(portable(path), expected);
        }
    }

    #[test]
    fn a_name_never_leaves_its_folder() {
        for (path, expected) in [
            ("/etc/passwd", "etc/passwd"),
            ("../../a.pdf", "a.pdf"),
            ("a/../b.pdf", "a/b.pdf"),
            ("a/./b//c.pdf", "a/b/c.pdf"),
            (r"..\..\a.pdf", ".-.-a.pdf"),
            ("Bills..2026/Rent...pdf", "Bills.2026/Rent.pdf"),
            ("Report....April.pdf", "Report.April.pdf"),
            (r"C:\a.pdf", "C--a.pdf"),
            ("..", "_"),
            ("", "_"),
        ] {
            assert_eq!(portable(path), expected);
        }
    }

    #[test]
    fn no_two_files_get_the_same_name() {
        for (paths, expected) in [
            (
                &[
                    "a.pdf", "a.pdf", "A.PDF", "a.txt", "a_03.pdf", "a.pdf", "a_01.pdf",
                ][..],
                &[
                    "a.pdf",
                    "a_01.pdf",
                    "A_02.PDF",
                    "a.txt",
                    "a_03.pdf",
                    "a_04.pdf",
                    "a_01_01.pdf",
                ][..],
            ),
            (
                &["b/a.pdf", "a.pdf", "b.c/a", "b.c/a", ".hidden", ".hidden"],
                &[
                    "b/a.pdf",
                    "a.pdf",
                    "b.c/a",
                    "b.c/a_01",
                    ".hidden",
                    ".hidden_01",
                ],
            ),
            // Some disks take these for one: another form in Unicode, `ss` for `ß`, and a
            // character that nobody sees.
            (
                &[
                    "\u{fc}.txt",
                    "u\u{308}.txt",
                    "Stra\u{df}e",
                    "STRASSE",
                    "a\u{200b}b",
                    "ab",
                ],
                &[
                    "\u{fc}.txt",
                    "u\u{308}_01.txt",
                    "Stra\u{df}e",
                    "STRASSE_01",
                    "a\u{200b}b",
                    "ab_01",
                ],
            ),
            // A file never has the name of a folder.
            (
                &[
                    "2024/a.pdf",
                    "2024",
                    "Tax",
                    "tax/b.pdf",
                    "tax/b.pdf",
                    "a:b",
                    "a-b/c",
                ],
                &[
                    "2024/a.pdf",
                    "2024_01",
                    "Tax",
                    "tax_01/b.pdf",
                    "tax_01/b_01.pdf",
                    "a-b",
                    "a-b_01/c",
                ],
            ),
        ] {
            assert_eq!(all(paths), expected);
        }
        let long = format!("{}.pdf", "\u{fc}".repeat(125));
        let taken = all(&[&long, &long]);
        assert_eq!(taken[0], long);
        assert!(taken[1].len() <= 255 && taken[1].ends_with("\u{fc}_01.pdf"));
    }

    #[test]
    fn many_equal_names_take_no_time() {
        let mut names = Names::default();
        for number in 0..200_000 {
            let name = names.take("a.pdf");
            assert!(number == 0 || name == format!("a_{number:02}.pdf"));
        }
    }
}
