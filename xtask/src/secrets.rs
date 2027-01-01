//! Looks for the secrets of a test run in everything that the run has written.
//!
//! The crate `depaper-test-records` keeps the texts. A secret counts as found in each form
//! in which a program could write it: as it is, and in base 64, base 32 or hexadecimal,
//! also in the middle of a longer text.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use depaper_test_records::{PLANTED, Place, SECRETS, SHORTEST};

use crate::Result;

/// Each form is at least as long as this, and a part of this length leads to it.
const KEY: usize = 8;

/// How many hits a failure shows.
const SHOWN: usize = 20;

/// Searches the records in the folder, and these files. Fails if a secret is there, or if
/// the search itself does not work.
pub fn check(folder: &Path, others: &[PathBuf]) -> Result<()> {
    let read = |start: &str| -> Result<String> {
        let mut texts = String::new();
        for file in files(folder)? {
            if name(&file).starts_with(start) {
                texts += &fs::read_to_string(file)?;
            }
        }
        Ok(texts)
    };
    let noted = read(SECRETS)?;
    let planted = read(PLANTED)?;
    let planted: BTreeMap<&str, &str> = planted
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(place, text)| (text, place))
        .collect();
    let mut search = Search::default();
    for text in noted.lines().chain(planted.keys().copied()) {
        search.add(text);
    }
    let texts = files(folder)?.into_iter().filter(|file| {
        let places = Place::ALL.iter();
        places
            .map(|place| place.name())
            .any(|place| name(file).starts_with(place))
    });
    let (mut size, mut hits, mut missing) = (0, Vec::new(), planted.clone());
    for file in texts.chain(others.iter().cloned()) {
        let text = fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
        size += text.len();
        for hit in search.hits(&text) {
            if let Some(place) = planted.get(hit.wanted) {
                if name(&file).starts_with(place) {
                    missing.remove(hit.wanted);
                }
                continue;
            }
            let line = text[..hit.start].iter().filter(|sign| **sign == b'\n');
            hits.push(format!(
                "{}:{}: a secret {}: {}",
                file.display(),
                line.count() + 1,
                hit.form,
                hit.surroundings(&text)
            ));
        }
    }
    let count = search.wanted.len() - planted.len();
    println!(
        "looked for {count} secrets of the tests in {} MB of logs and answers",
        size / 1_000_000
    );
    if count == 0 || size == 0 {
        return Err("the tests have noted no secrets, or kept no logs".into());
    }
    if let Some(place) = missing.values().next() {
        let problem = format!("the search does not find what a test has put into {place}*.txt");
        return Err(problem.into());
    }
    if hits.is_empty() {
        return Ok(());
    }
    let count = hits.len();
    hits.truncate(SHOWN);
    Err(format!(
        "{count} places have a password, a token or a key of a test. Nobody may find one in a \
         log or in an answer, so correct the code that writes it. The texts stay in {}.\n{}",
        folder.display(),
        hits.join("\n")
    )
    .into())
}

fn files(folder: &Path) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(folder)
        .map_err(|error| format!("there are no records of the tests: {error}"))?;
    let mut files = entries
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<Vec<_>>>()?;
    files.sort();
    Ok(files)
}

fn name(file: &Path) -> &str {
    let name = file.file_name().and_then(|name| name.to_str());
    name.unwrap_or_default()
}

#[derive(Default)]
struct Search<'a> {
    /// The passwords, tokens and keys, as the tests have noted them.
    wanted: Vec<&'a str>,
    forms: Vec<(usize, &'static str, Vec<u8>)>,
    /// The forms by their first characters.
    starts: HashMap<[u8; KEY], Vec<usize>>,
}

struct Hit<'a> {
    wanted: &'a str,
    form: &'static str,
    start: usize,
    end: usize,
}

impl Hit<'_> {
    /// The line around the secret, without the secret itself.
    fn surroundings(&self, text: &[u8]) -> String {
        const MOST: usize = 160;
        let before = &text[self.start.saturating_sub(MOST)..self.start];
        let after = &text[self.end..text.len().min(self.end + MOST / 4)];
        let before = before.rsplit(|sign| *sign == b'\n').next();
        let after = after.split(|sign| *sign == b'\n').next();
        let text =
            |part: Option<&[u8]>| String::from_utf8_lossy(part.unwrap_or_default()).into_owned();
        format!("{}[...]{}", text(before), text(after))
    }
}

impl<'a> Search<'a> {
    fn add(&mut self, wanted: &'a str) {
        let number = self.wanted.len();
        self.wanted.push(wanted);
        for (form, text) in forms(wanted) {
            let Some(start) = text.first_chunk() else {
                continue;
            };
            self.starts
                .entry(*start)
                .or_default()
                .push(self.forms.len());
            self.forms.push((number, form, text));
        }
    }

    fn hits<'b>(&'b self, text: &'b [u8]) -> impl Iterator<Item = Hit<'a>> + 'b {
        // Nearly all places end here, without a look into the large table.
        let mut firsts = vec![false; 1 << 16];
        for start in self.starts.keys() {
            firsts[usize::from(u16::from_ne_bytes([start[0], start[1]]))] = true;
        }
        let windows = text.array_windows::<KEY>().enumerate();
        let places = windows.filter(move |(_, window)| {
            firsts[usize::from(u16::from_ne_bytes([window[0], window[1]]))]
        });
        places.flat_map(move |(start, window)| {
            let forms = self.starts.get(window).into_iter().flatten();
            let forms = forms.map(|form| &self.forms[*form]);
            let here = forms.filter(move |(.., form)| text[start..].starts_with(form));
            here.map(move |(number, form, content)| Hit {
                wanted: self.wanted[*number],
                form,
                start,
                end: start + content.len(),
            })
        })
    }
}

/// The part of a secret that looks the same in an address, in JSON, in SQL and in a page.
/// The passwords of the tests begin with 32 letters and digits, and then have each special
/// character.
fn plain_part(text: &str) -> &str {
    let is_plain = |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '-' | '_');
    let parts = text.split(|sign| !is_plain(sign));
    let longest = parts.max_by_key(|part| part.len()).unwrap_or_default();
    if longest.len() >= SHORTEST {
        longest
    } else {
        text
    }
}

fn forms(text: &str) -> Vec<(&'static str, Vec<u8>)> {
    const BASE_64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const BASE_32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let part = plain_part(text).as_bytes();
    let hexadecimal = |digits: &[u8; 16]| -> Vec<u8> {
        let both = |byte: &u8| {
            [
                digits[usize::from(byte >> 4)],
                digits[usize::from(byte & 15)],
            ]
        };
        part.iter().flat_map(both).collect()
    };
    let mut forms = vec![
        ("as it is", part.to_vec()),
        ("in hexadecimal", hexadecimal(b"0123456789abcdef")),
        ("in hexadecimal", hexadecimal(b"0123456789ABCDEF")),
    ];
    // The text before the secret moves it to another place in the groups of bits, for example
    // the name of the user in `name:password`.
    for before in 0..3 {
        let text = inside(part, before, 6, BASE_64);
        let for_address: Vec<u8> = text
            .iter()
            .map(|sign| match sign {
                b'+' => b'-',
                b'/' => b'_',
                other => *other,
            })
            .collect();
        if for_address != text {
            forms.push(("in base 64 for an address", for_address));
        }
        forms.push(("in base 64", text));
    }
    for before in 0..5 {
        forms.push(("in base 32", inside(part, before, 5, BASE_32)));
    }
    forms
}

/// The signs that depend only on this part, if so many bytes stand before it.
fn inside(part: &[u8], before: usize, bits: usize, signs: &[u8]) -> Vec<u8> {
    let first = (before * 8).div_ceil(bits);
    let end = (before + part.len()) * 8 / bits;
    let sign = |number: usize| {
        let value = (number * bits..(number + 1) * bits).fold(0, |value, bit| {
            let byte = part[bit / 8 - before];
            value << 1 | usize::from(byte >> (7 - bit % 8) & 1)
        });
        signs[value]
    };
    (first..end).map(sign).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "0a1b2c3d4e5f60718293a4b5c6d7e8f9!#$%&'()*+,-./:;<=>?@[\\]^_`{|}~\"";

    fn found(secret: &str, text: &str) -> Vec<&'static str> {
        let mut search = Search::default();
        search.add(secret);
        let hits = search.hits(text.as_bytes());
        hits.map(|hit| {
            assert!(!hit.surroundings(text.as_bytes()).contains(&secret[..8]));
            hit.form
        })
        .collect()
    }

    /// The texts come from other programs: `printf ... | base64`, `base32` and `xxd`.
    #[test]
    fn a_secret_is_found_in_each_form() {
        let secret = "correct-horse-battery-staple";
        for (form, text) in [
            ("as it is", "a=correct-horse-battery-staple&b"),
            (
                "in base 64",
                "Basic Y29ycmVjdC1ob3JzZS1iYXR0ZXJ5LXN0YXBsZQ==",
            ),
            (
                "in base 64",
                "Basic YTpjb3JyZWN0LWhvcnNlLWJhdHRlcnktc3RhcGxl",
            ),
            (
                "in base 64",
                "Basic YWI6Y29ycmVjdC1ob3JzZS1iYXR0ZXJ5LXN0YXBsZQ==",
            ),
            (
                "in base 64",
                "Basic YWRhOmNvcnJlY3QtaG9yc2UtYmF0dGVyeS1zdGFwbGU=",
            ),
            (
                "in base 32",
                "MNXXE4TFMN2C22DPOJZWKLLCMF2HIZLSPEWXG5DBOBWGK===",
            ),
            (
                "in hexadecimal",
                "636f72726563742d686f7273652d626174746572792d737461706c65",
            ),
            (
                "in hexadecimal",
                "636F72726563742D686F7273652D626174746572792D737461706C65",
            ),
        ] {
            assert_eq!(found(secret, text), [form], "{text}");
        }
        assert!(found(secret, "correct-horse-battery").is_empty());
    }

    #[test]
    fn special_characters_hide_no_password() {
        let in_address = "password=0a1b2c3d4e5f60718293a4b5c6d7e8f9%21%23%24";
        let in_json =
            r#"{"a": "0a1b2c3d4e5f60718293a4b5c6d7e8f9!#$%&'()*+,-./:;<=>?@[\\]^_`{|}~\""}"#;
        for text in [in_address, in_json, SECRET] {
            assert_eq!(found(SECRET, text), ["as it is"], "{text}");
        }
    }

    /// The records of a run in a folder of their own.
    fn run(files: &[(&str, &str)], others: &[(&str, &str)]) -> std::result::Result<(), String> {
        static NUMBER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let number = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = format!("depaper-secrets-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("records")).unwrap();
        for (name, text) in files {
            fs::write(folder.join("records").join(name), text).unwrap();
        }
        let others: Vec<_> = others
            .iter()
            .map(|(name, text)| {
                fs::write(folder.join(name), text).unwrap();
                folder.join(name)
            })
            .collect();
        let result = check(&folder.join("records"), &others).map_err(|error| error.to_string());
        fs::remove_dir_all(folder).unwrap();
        result
    }

    #[test]
    fn a_secret_in_any_text_is_a_failure_that_does_not_show_it() {
        let secrets = format!("another-secret-of-this-run\n{SECRET}\n");
        let secrets = ("secrets-1.txt", &*secrets);
        assert_eq!(run(&[secrets, ("messages-1.txt", "quiet")], &[]), Ok(()));
        let line = format!("a line\nsign-in of ada with {SECRET} failed\n");
        for (files, others) in [
            (vec![secrets, ("messages-2.txt", &*line)], vec![]),
            (vec![secrets, ("answers-7.txt", &*line)], vec![]),
            (vec![secrets], vec![("depaper.log", &*line)]),
        ] {
            let problem = run(&files, &others).unwrap_err();
            assert!(
                problem.contains(".txt:2: ") || problem.contains(".log:2: "),
                "{problem}"
            );
            assert!(problem.contains("sign-in of ada with [...]"), "{problem}");
            assert!(!problem.contains(&SECRET[..8]), "{problem}");
        }
    }

    #[test]
    fn a_search_that_reads_nothing_is_a_failure() {
        let secrets = ("secrets-1.txt", "another-secret-of-this-run\n");
        let planted = ("planted-1.txt", "messages-\ta-secret-in-a-message\n");
        let message = ("messages-1.txt", "no such user: a-secret-in-a-message\n");
        let console = ("console-1.txt", "no such user: a-secret-in-a-message\n");
        assert_eq!(run(&[secrets, planted, message], &[]), Ok(()));
        for files in [
            vec![secrets],
            vec![message],
            vec![secrets, planted, ("messages-1.txt", "quiet")],
            // It is there, but not where the test has put it.
            vec![secrets, planted, console],
        ] {
            assert!(run(&files, &[]).is_err(), "{files:?}");
        }
    }
}
