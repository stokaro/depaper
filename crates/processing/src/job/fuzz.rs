//! Changed files for the own reader and writer of PDFs.
//!
//! qpdf repairs a file before the reader gets it, so real files never look like
//! these. But a hostile file can lead to any objects, and the reader must not
//! trust them. The changes come from a generator with a fixed start, so each
//! failure can be repeated. `DEPAPER_FUZZ_ROUNDS` sets the number of files.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::time::{Duration, Instant};

use super::archive::{Archive, PageParts, Whole};
use super::content::without_hidden_text;
use super::keep::{Keeper, page_content};
use super::links::Goals;
use super::losses;
use super::metadata::Metadata;
use super::source;
use crate::pdf::PdfFile;
use crate::settings::Output;

pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit.max(1) as u64) as usize
    }

    fn one<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }
}

/// Values that are allowed somewhere and wrong here.
const VALUES: [&str; 28] = [
    "0",
    "1",
    "-1",
    "2147483648",
    "-9223372036854775808",
    "9223372036854775807",
    "1e9",
    "0.00001",
    "99999999999999999999999999999999999999999999",
    "null",
    "true",
    "(a)",
    "()",
    "<00FF>",
    "<0",
    "[]",
    "[[[[[[]]]]]]",
    "<<>>",
    "<</Length 9>>",
    "/Name",
    "/",
    "/#00#ff",
    "1 0 R",
    "3 0 R",
    "99999 0 R",
    "q",
    "]",
    ">>",
];

/// Exchanges values and keeps the length of the file, so that most objects can
/// still be found.
fn change(content: &mut [u8], random: &mut Random) {
    let start = random.below(content.len());
    // The next number, name or reference after this place.
    let starts_value =
        |byte: &u8| byte.is_ascii_digit() || matches!(byte, b'/' | b'(' | b'<' | b'[' | b'-');
    let Some(at) = content[start..].iter().position(starts_value) else {
        return;
    };
    let at = start + at;
    let is_end = |byte: &u8| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>' | b']');
    let length = content[at + 1..]
        .iter()
        .take(60)
        .position(is_end)
        .map_or(1, |end| end + 1);
    match random.below(5) {
        0 => content[at + random.below(length)] = random.below(256) as u8,
        1 => {
            // Another number of the same length.
            for byte in content[at..at + length]
                .iter_mut()
                .filter(|byte| byte.is_ascii_digit())
            {
                *byte = b'0' + random.below(10) as u8;
            }
        }
        2 => {
            // A piece of another place.
            let from = random.below(content.len() - length);
            content.copy_within(from..from + length, at);
        }
        _ => {
            let value = random.one(&VALUES).as_bytes();
            let length = value.len().min(content.len() - at);
            content[at..at + length].copy_from_slice(&value[..length]);
        }
    }
}

/// The way of a file through the own code. An error is a good result.
fn read_and_write(input: &Path, output: &Path, part: Output) -> Result<usize, String> {
    let text = |error: crate::error::Error| error.to_string();
    let file = PdfFile::open(input).map_err(text)?;
    let pages = source::pages(&file).map_err(text)?;
    if pages.len() > 100 {
        return Err("too many pages for a test".into());
    }
    let mut archive = Archive::new(output, part, vec![1.0; pages.len()]).map_err(text)?;
    let mut keeper = Keeper::new(&file, part);
    let goals = Goals::new(&file, &pages);
    let mut count = 0;
    for page in &pages {
        let (media, frame) = source::frame(&file, *page).map_err(text)?;
        let entries = file.object(*page).as_dictionary().ok_or("no page")?;
        if let Ok(content) = page_content(&file, entries) {
            let _ = without_hidden_text(&content, 0);
        }
        losses::of_page(&file, *page);
        let kept = keeper.page(*page, &mut archive.target).map_err(text)?;
        if let Ok(kept) = kept {
            let parts = PageParts {
                index: count,
                media,
                frame,
                words: &[],
                links: &goals.links(*page).items,
            };
            archive.add_kept(kept, &parts).map_err(text)?;
            count += 1;
        }
    }
    if count < pages.len() {
        return Err("not all pages can stay".into());
    }
    losses::of_document(&file);
    let bookmarks = goals.bookmarks().items;
    let metadata = Metadata::of(&file).0;
    let view = losses::view(&file);
    let whole = Whole {
        metadata,
        bookmarks,
        view,
    };
    archive.finish(&whole).map_err(text)?;
    Ok(count)
}

#[test]
fn no_file_surprises_the_reader_or_the_writer() {
    const LONGEST: Duration = Duration::from_secs(5);
    let rounds = std::env::var("DEPAPER_FUZZ_ROUNDS").ok();
    let rounds = rounds.map_or(2000, |rounds| rounds.parse().expect("a number"));
    let folder = tempfile::tempdir().unwrap();
    let (input, output) = (folder.path().join("in.pdf"), folder.path().join("out.pdf"));
    let mut files = Vec::new();
    for name in depaper_test_documents::names().filter(|name| name.ends_with(".pdf")) {
        let content = depaper_test_documents::create(name).unwrap().content;
        std::fs::write(&input, &content).unwrap();
        // Large pictures would only make the test slow.
        if content.len() < 200_000 && PdfFile::open(&input).is_ok() {
            // An archive file is another good start.
            if read_and_write(&input, &output, Output::PdfA2).is_ok() {
                files.push((name, std::fs::read(&output).unwrap()));
            }
            files.push((name, content));
        }
    }
    assert!(files.len() > 20, "{}", files.len());
    let mut written = 0;
    for round in 1..=rounds {
        let mut random = Random((round as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let (name, content) = &files[random.below(files.len())];
        let mut content = content.clone();
        for _ in 0..=random.below(4) {
            change(&mut content, &mut random);
        }
        std::fs::write(&input, &content).unwrap();
        let part = if random.below(4) == 0 {
            Output::PdfA1
        } else {
            Output::PdfA2
        };
        let start = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| read_and_write(&input, &output, part)));
        let result = result.unwrap_or_else(|_| panic!("round {round} with {name}"));
        assert!(
            start.elapsed() < LONGEST,
            "round {round} with {name}: {:?}",
            start.elapsed()
        );
        if let Ok(count) = result {
            written += 1;
            // What the writer writes, the reader can read.
            let file =
                PdfFile::open(&output).unwrap_or_else(|error| panic!("round {round}: {error}"));
            assert_eq!(
                source::pages(&file).unwrap().len(),
                count,
                "round {round} with {name}"
            );
        }
    }
    // Most changes must not break the file, or this test says nothing.
    assert!(written > rounds / 4, "{written} of {rounds}");
}
