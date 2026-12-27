//! Whether bytes of a PDF are missing.
//!
//! Many programs write small mistakes into their files, and qpdf repairs them without any
//! loss. It says what it did only in sentences, and a new version can have other ones. So
//! this module looks at the bytes for what only a loss explains:
//!
//! - The file stops before its table of objects. A program writes this table last. If only
//!   a part of the table is missing, all objects are there, and a reader makes it again. But
//!   a file with saved changes has the table before them too, and a reader takes that one. And
//!   a protected file names the key for its content only behind the table.
//! - A stream ends at another place than it says, and not only a few bytes beside it.
//! - The table stands before the place that the file names for it.
//!
//! The other way does not hold: a part of the file that has the right length and wrong
//! bytes looks complete here.

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom};

use aho_corasick::{AhoCorasick, MatchKind};

/// What is missing in a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gaps {
    /// Everything after some place, and somebody would miss it.
    pub end: bool,
    /// Something in the middle.
    pub inside: bool,
    /// How many pages the file names in its list, if this list is there and not packed.
    pub pages: Option<u64>,
}

/// Some programs count the line breaks around a stream in another way, or write a wrong
/// number for a short one. The place of the table can be wrong in the same way. A loss is
/// nearly never that small.
const FEW: u64 = 64;
/// The place for the first and the last words of a PDF. Other bytes can be around them.
const MARGIN: u64 = 1024;
/// The part of a file that is in memory.
const WINDOW: u64 = 1 << 18;
/// No word that this module looks for is longer, together with the numbers beside it.
const LONGEST_WORD: u64 = 64;
/// The most of an object that is read before its stream. A dictionary is much shorter.
const LONGEST_HEAD: u64 = 1 << 16;
/// The lengths that are objects of their own. More of them would need too much memory.
const MOST_LENGTHS: usize = 1 << 18;
/// The numbers of one object that count, which are the last ones. Each saved change can have
/// another one.
const MOST_NUMBERS: usize = 4;

/// Reads the whole file once, but not the content of streams that are in order.
pub fn look(file: impl Read + Seek) -> io::Result<Gaps> {
    Look::new(file)?.whole_file()
}

struct Look<F> {
    bytes: Bytes<F>,
    /// The words between objects.
    words: AhoCorasick,
    /// The words that end the head of an object.
    heads: AhoCorasick,
    end_of_stream: AhoCorasick,
    protection: AhoCorasick,
    last: Last,
    /// How often the file names the place of a table.
    ends: u64,
    has_hole: bool,
    /// An object has the key for the content.
    is_protected: bool,
    /// The objects before the first table. A file for the web has one.
    objects: u64,
    is_for_the_web: bool,
    pages: Option<u64>,
    first_table: Option<u64>,
    /// Where the last table of objects begins, and where the file says that it does.
    table: Option<u64>,
    said: Option<u64>,
    /// Nobody has to look for it again.
    no_stream_ends: bool,
    lengths: Vec<Late>,
    /// The objects that are only a number. After a change there can be several with one ID.
    numbers: HashMap<u64, Vec<u64>>,
}

/// A stream whose length is an object of its own.
struct Late {
    /// The number of this object.
    id: u64,
    start: u64,
    /// Up to the first word that can be its end.
    length: u64,
}

/// What stands at the end of the file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Last {
    /// The place of the table. Behind it, only `%%EOF` can be missing.
    Place,
    Object,
    Table,
}

/// The places of the words in their lists.
const OBJECT: usize = 0;
const END: usize = 1;
const STREAM: usize = 0;
const NEXT_OBJECT: usize = 2;

impl<F: Read + Seek> Look<F> {
    fn new(file: F) -> io::Result<Self> {
        let words = |words: &[&str]| {
            let words = AhoCorasick::builder()
                .match_kind(MatchKind::LeftmostFirst)
                .build(words);
            words.map_err(io::Error::other)
        };
        Ok(Self {
            bytes: Bytes::new(file)?,
            words: words(&["obj", "startxref", "xref"])?,
            heads: words(&["stream", "endobj", "obj"])?,
            end_of_stream: words(&["endstream"])?,
            protection: words(&["/Encrypt"])?,
            last: Last::Object,
            ends: 0,
            has_hole: false,
            is_protected: false,
            objects: 0,
            is_for_the_web: false,
            pages: None,
            first_table: None,
            table: None,
            said: None,
            no_stream_ends: false,
            lengths: Vec::new(),
            numbers: HashMap::new(),
        })
    }

    fn whole_file(mut self) -> io::Result<Gaps> {
        let mut place = 0;
        while let Some((at, word)) = self.bytes.find(&self.words, place, u64::MAX)? {
            place = match word {
                OBJECT => self.object(at)?,
                END => self.end(at + 9)?,
                _ => {
                    // It is also a part of other words.
                    if at == 0 || self.bytes.at(at - 1, 1)?[0].is_ascii_whitespace() {
                        self.table(at);
                    }
                    at + 4
                }
            };
        }
        let start = self.bytes.at(0, MARGIN)?;
        let start = position(start, b"%PDF-").unwrap_or(0) as u64;
        Ok(Gaps {
            end: self.lacks_end()?,
            inside: self.has_hole || self.has_wrong_length()? || self.has_early_table(start)?,
            pages: self.pages,
        })
    }

    fn table(&mut self, at: u64) {
        if self.first_table.is_none() {
            self.first_table = Some(at);
            self.is_for_the_web = self.objects == 1;
        }
        (self.last, self.table) = (Last::Table, Some(at));
    }

    fn lacks_end(&mut self) -> io::Result<bool> {
        // Such a file has a table near its start too. Some programs write it in the usual
        // form, and leave the old length in it.
        let length = match self.is_for_the_web {
            true => self.length_for_the_web()?,
            false => None,
        };
        Ok(match self.last {
            Last::Object => true,
            // The place that such a file names first is of no use alone, so a reader makes
            // the table again.
            Last::Table if length.is_some() => self.ends != 1,
            Last::Table => self.ends > 0 || self.lacks_key()?,
            // Some programs take the empty lines at the end away.
            Last::Place => length.is_some_and(|length| length > self.bytes.size + FEW),
        })
    }

    /// Whether the content is protected, and the words that name its key are gone.
    fn lacks_key(&mut self) -> io::Result<bool> {
        let (true, Some(table)) = (self.is_protected, self.first_table) else {
            return Ok(false);
        };
        let Some((at, _)) = self.bytes.find(&self.protection, table, u64::MAX)? else {
            return Ok(true);
        };
        let rest = self.bytes.at(at, MARGIN)?;
        Ok(position(rest, b">>").is_none())
    }

    /// The length that a file for the web names at its start.
    fn length_for_the_web(&mut self) -> io::Result<Option<u64>> {
        let start = self.bytes.at(0, 4 * MARGIN)?;
        let entries = position(start, b"/Linearized").map(|place| &start[place..]);
        let entries = entries.map(|rest| &rest[..position(rest, b"endobj").unwrap_or(rest.len())]);
        Ok(entries.and_then(|entries| match value(entries, b"/L")? {
            Value::Number(length) => Some(length),
            Value::Object(_) => None,
        }))
    }

    fn has_wrong_length(&mut self) -> io::Result<bool> {
        for Late { id, start, length } in std::mem::take(&mut self.lengths) {
            let Some(said) = self.numbers.get(&id).cloned() else {
                continue;
            };
            let mut is_right = said.iter().any(|said| said.abs_diff(length) <= FEW);
            // An attached file can have the same words, and then it goes on behind them.
            for said in said {
                is_right = is_right || self.has_end_of_stream(start.saturating_add(said))?;
            }
            if !is_right {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn has_end_of_stream(&mut self, at: u64) -> io::Result<bool> {
        let word = self.bytes.word(at)?;
        let word = word.trim_ascii_start();
        // Some programs forget the first one.
        Ok(word.starts_with(b"endstream") || word.starts_with(b"endobj"))
    }

    /// Whether the table is not where the file says, but before it. Behind it, something was
    /// added, for example by a program that changed the line breaks.
    fn has_early_table(&mut self, start: u64) -> io::Result<bool> {
        let (Some(table), Some(said)) = (self.table, self.said) else {
            return Ok(false);
        };
        // Some programs count from the first byte, and others from the first word.
        for place in [said, said.saturating_add(start)] {
            let there = self.bytes.word(place)?;
            let there = there.trim_ascii_start();
            let (_, rest) = digits(there);
            let (_, rest) = digits(rest.trim_ascii_start());
            let is_object = rest.trim_ascii_start().starts_with(b"obj");
            if there.starts_with(b"xref") || is_object {
                return Ok(false);
            }
        }
        Ok(table.saturating_add(FEW) < said.saturating_add(start))
    }

    /// `startxref` and a place. `%%EOF` alone says nothing, because the table for the letters
    /// of a font has it too. Returns where to go on.
    fn end(&mut self, after: u64) -> io::Result<u64> {
        let rest = self.bytes.at(after, LONGEST_WORD)?;
        if let (Some(place), _) = digits(rest.trim_ascii_start()) {
            self.said = Some(place);
            self.ends += 1;
            self.last = Last::Place;
        }
        Ok(after)
    }

    /// The number of the object that begins with the word `obj` at this place.
    fn id_before(&mut self, at: u64) -> io::Result<Option<u64>> {
        let start = at.saturating_sub(LONGEST_WORD);
        Ok(number_of_object(self.bytes.at(start, at - start)?))
    }

    /// `at` is the place of the word `obj`. Returns where to go on.
    fn object(&mut self, at: u64) -> io::Result<u64> {
        let after = at + 3;
        let Some(id) = self.id_before(at)? else {
            return Ok(after);
        };
        let mut from = after;
        let end = loop {
            let most = (after + LONGEST_HEAD).saturating_sub(from);
            let Some((at, word)) = self.bytes.find(&self.heads, from, most)? else {
                break None;
            };
            // A title can have these words too.
            let is_word = match word {
                STREAM => {
                    let before = self.bytes.at(after, at - after)?;
                    before.trim_ascii_end().ends_with(b">>")
                }
                NEXT_OBJECT => self.id_before(at)?.is_some(),
                _ => true,
            };
            if is_word {
                break Some((at, word));
            }
            from = at + 3;
        };
        let length = end.map_or(LONGEST_HEAD, |(end, _)| end - after);
        let head = self.bytes.at(after, length)?;
        let is_table = position(head, b"/XRef").is_some();
        let said = value(head, b"/Length");
        // A part of the list has another part above it.
        let is_list = position(head, b"/Kids").is_some() && position(head, b"/Parent").is_none();
        if is_list && let Some(Value::Number(count)) = value(head, b"/Count") {
            self.pages = Some(count);
        }
        let (number, rest) = digits(head.trim_ascii());
        let number = number.filter(|_| rest.is_empty());
        self.is_protected |= position(head, b"/Standard").is_some()
            && [b"/O".as_slice(), b"/U"]
                .iter()
                .all(|key| has_text(head, key));
        if is_table {
            self.table(at);
        } else {
            self.last = Last::Object;
            self.objects += 1;
        }
        if let Some(number) = number {
            let has_place = self.numbers.len() < MOST_LENGTHS;
            let numbers = match has_place {
                true => Some(self.numbers.entry(id).or_default()),
                false => self.numbers.get_mut(&id),
            };
            if let Some(numbers) = numbers {
                if numbers.len() == MOST_NUMBERS {
                    numbers.remove(0);
                }
                numbers.push(number);
            }
        }
        match end {
            Some((end, STREAM)) => self.stream(end + 6, said),
            Some((next, NEXT_OBJECT)) => Ok(next),
            Some((end, _)) => Ok(end + 6),
            None => Ok(after),
        }
    }

    /// `after` is the place behind the word `stream`. Returns where to go on.
    fn stream(&mut self, after: u64, said: Option<Value>) -> io::Result<u64> {
        let start = match self.bytes.at(after, 2)? {
            [b'\r', b'\n'] => after + 2,
            [b'\r' | b'\n', ..] => after + 1,
            _ => after,
        };
        let known = match said {
            Some(Value::Number(length)) => Some(length),
            Some(Value::Object(id)) => self.numbers.get(&id).and_then(|all| all.last().copied()),
            None => None,
        };
        if let Some(end) = known.and_then(|length| start.checked_add(length))
            && self.has_end_of_stream(end)?
        {
            return Ok(end);
        }
        let end = match self.no_stream_ends {
            true => None,
            false => self.bytes.find(&self.end_of_stream, start, u64::MAX)?,
        };
        let Some((end, _)) = end else {
            (self.no_stream_ends, self.has_hole) = (true, true);
            return Ok(start);
        };
        let length = end - start;
        match said {
            // Some programs write 0 and never the length.
            Some(Value::Number(0)) | None => {}
            Some(Value::Number(said)) => self.has_hole |= said.abs_diff(length) > FEW,
            Some(Value::Object(id)) => {
                if self.lengths.len() < MOST_LENGTHS {
                    self.lengths.push(Late { id, start, length });
                }
            }
        }
        Ok(end + 9)
    }
}

/// A part of a file at a time.
struct Bytes<F> {
    file: F,
    size: u64,
    part: Vec<u8>,
    from: u64,
}

impl<F: Read + Seek> Bytes<F> {
    fn new(mut file: F) -> io::Result<Self> {
        let size = file.seek(SeekFrom::End(0))?;
        Ok(Self {
            file,
            size,
            part: Vec::new(),
            from: 0,
        })
    }

    /// The bytes at this place, or fewer at the end of the file.
    fn at(&mut self, place: u64, length: u64) -> io::Result<&[u8]> {
        let place = place.min(self.size);
        let end = place.saturating_add(length).min(self.size);
        if place < self.from || end > self.from + self.part.len() as u64 {
            self.part.clear();
            self.file.seek(SeekFrom::Start(place))?;
            let most = WINDOW.max(end - place);
            (&mut self.file).take(most).read_to_end(&mut self.part)?;
            self.from = place;
        }
        // Somebody can have made the file shorter in the meantime.
        let [start, end] = [place, end].map(|place| place.saturating_sub(self.from) as usize);
        let end = end.min(self.part.len());
        Ok(&self.part[start.min(end)..end])
    }

    /// The bytes of a word at any place. The part in memory stays, because the work can go
    /// on there.
    fn word(&mut self, place: u64) -> io::Result<Vec<u8>> {
        let is_in_memory = place >= self.from
            && place.saturating_add(LONGEST_WORD) <= self.from + self.part.len() as u64;
        if is_in_memory {
            return Ok(self.at(place, LONGEST_WORD)?.to_vec());
        }
        let mut word = Vec::new();
        self.file.seek(SeekFrom::Start(place.min(self.size)))?;
        (&mut self.file).take(LONGEST_WORD).read_to_end(&mut word)?;
        Ok(word)
    }

    /// The first of these words behind a place, and which one it is.
    fn find(
        &mut self,
        words: &AhoCorasick,
        from: u64,
        most: u64,
    ) -> io::Result<Option<(u64, usize)>> {
        let end = from.saturating_add(most).min(self.size);
        let mut place = from;
        while place < end {
            // First what is in memory already. Otherwise each word would load it again.
            let loaded = match place >= self.from {
                true => (self.from + self.part.len() as u64).saturating_sub(place),
                false => 0,
            };
            let length = if loaded > LONGEST_WORD {
                loaded
            } else {
                WINDOW
            };
            let part = self.at(place, length.min(end - place))?;
            if let Some(found) = words.find(part) {
                let word = found.pattern().as_usize();
                return Ok(Some((place + found.start() as u64, word)));
            }
            let read = part.len() as u64;
            if read <= LONGEST_WORD {
                break;
            }
            // A word can stand across the border.
            place += read - LONGEST_WORD;
            if place + LONGEST_WORD >= end {
                break;
            }
        }
        Ok(None)
    }
}

/// The value of an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    Number(u64),
    /// It stands in the object with this number.
    Object(u64),
}

fn value(entries: &[u8], key: &[u8]) -> Option<Value> {
    let mut rest = entries;
    loop {
        rest = &rest[position(rest, key)? + key.len()..];
        // `/Length1` is another key.
        if rest.first()?.is_ascii_whitespace() {
            break;
        }
    }
    let (number, rest) = digits(rest.trim_ascii_start());
    let number = number?;
    let (generation, rest) = digits(rest.trim_ascii_start());
    let is_object = generation.is_some() && rest.trim_ascii_start().starts_with(b"R");
    Some(match is_object {
        true => Value::Object(number),
        false => Value::Number(number),
    })
}

/// Whether an entry with this key is a text, as `/O(...)` or `/O <...>`.
fn has_text(entries: &[u8], key: &[u8]) -> bool {
    let mut rest = entries;
    while let Some(place) = position(rest, key) {
        rest = &rest[place + key.len()..];
        if rest.trim_ascii_start().starts_with(b"(") || rest.trim_ascii_start().starts_with(b"<") {
            return true;
        }
    }
    false
}

/// The number before the word `obj`, as in `12 0 obj`.
fn number_of_object(before: &[u8]) -> Option<u64> {
    let last = |bytes: &[u8]| {
        let count = bytes.iter().rev().take_while(|byte| byte.is_ascii_digit());
        bytes.len() - count.count()
    };
    let before = before.trim_ascii_end();
    let generation = last(before);
    let id = before[..generation].trim_ascii_end();
    if generation == before.len() || id.len() == generation {
        return None;
    }
    digits(&id[last(id)..]).0
}

/// The number at the start, and what comes behind it.
fn digits(bytes: &[u8]) -> (Option<u64>, &[u8]) {
    let count = bytes.iter().take_while(|byte| byte.is_ascii_digit());
    let (digits, rest) = bytes.split_at(count.count());
    let number = str::from_utf8(digits).ok();
    (number.and_then(|digits| digits.parse().ok()), rest)
}

fn position(bytes: &[u8], word: &[u8]) -> Option<usize> {
    bytes.windows(word.len()).position(|part| part == word)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::super::fuzz::Random;
    use super::*;

    const WHOLE: Gaps = Gaps {
        end: false,
        inside: false,
        pages: None,
    };

    fn gaps(file: &[u8]) -> Gaps {
        let found = look(Cursor::new(file)).unwrap();
        // Another test is about this one.
        Gaps {
            pages: None,
            ..found
        }
    }

    /// A file with these objects and a table. `table` says where it is, for a place.
    fn file(objects: &[Vec<u8>], table: impl Fn(usize) -> usize) -> Vec<u8> {
        let mut file = b"%PDF-1.7\n".to_vec();
        for (index, object) in objects.iter().enumerate() {
            file.extend(format!("{} 0 obj\n", index + 1).bytes());
            file.extend(object);
            file.extend(b"\nendobj\n");
        }
        let place = table(file.len());
        let count = objects.len() + 1;
        let end = format!("xref\n0 {count}\ntrailer\n<</Root 1 0 R>>\nstartxref\n{place}\n%%EOF\n");
        file.extend(end.bytes());
        file
    }

    fn stream(said: &str, content: &[u8]) -> Vec<u8> {
        let head = format!("<</Length {said}>>\nstream\n");
        [head.as_bytes(), content, b"\nendstream"].concat()
    }

    /// Bytes as they stand in a picture.
    fn noise(length: usize) -> Vec<u8> {
        let mut random = Random(7);
        (0..length).map(|_| random.below(256) as u8).collect()
    }

    fn objects() -> Vec<Vec<u8>> {
        vec![
            b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
            b"<</Type/Pages/Kids[]/Count 0>>".to_vec(),
            stream("300000", &noise(300_000)),
            stream("5 0 R", &noise(5000)),
            b"5000".to_vec(),
            // The table for the letters of a font has an end mark of its own.
            stream("30", b"endcmap\n%%EndResource\n%%EOF\n  "),
        ]
    }

    #[test]
    fn a_whole_file_has_no_gap() {
        let good = file(&objects(), |place| place);
        assert_eq!(gaps(&good), WHOLE);
        for (what, other) in [
            ("bytes before it", [b"\r\n\r\n".as_slice(), &good].concat()),
            ("bytes behind it", [good.as_slice(), &[0; 9000]].concat()),
            ("no line break at its end", good.trim_ascii_end().to_vec()),
            ("no end mark", good[..good.len() - 6].to_vec()),
            (
                "a table behind its place",
                file(&objects(), |place| place - 5),
            ),
            (
                "a table before its place",
                file(&objects(), |place| place + 5),
            ),
        ] {
            assert_eq!(gaps(&other), WHOLE, "{what}");
        }
    }

    #[test]
    fn words_in_a_title_are_no_objects() {
        let mut all = objects();
        for title in [
            "the content stream of a page",
            "12 obj, an endstream, a stream",
        ] {
            all.push(format!("<</Title({title})/Count 1>>").into_bytes());
        }
        assert_eq!(gaps(&file(&all, |place| place)), WHOLE);
    }

    #[test]
    fn the_list_says_how_many_pages_there_are() {
        let pages = |list: &str| {
            let mut all = objects();
            all[1] = list.as_bytes().to_vec();
            // A part of the list, and the bookmarks, which have a number too.
            all.push(b"<</Type/Pages/Parent 2 0 R/Kids[9 0 R]/Count 1>>".to_vec());
            all.push(b"<</Type/Outlines/First 9 0 R/Count 7>>".to_vec());
            let file = file(&all, |place| place);
            look(Cursor::new(&file[..file.len() - 200])).unwrap().pages
        };
        assert_eq!(pages("<</Type/Pages/Kids[7 0 R]/Count 12>>"), Some(12));
        assert_eq!(pages("<< /Count 3 /Kids [ 7 0 R ] >>"), Some(3));
        assert_eq!(pages("<</Type/Pages/Kids[7 0 R]>>"), None);
        assert_eq!(pages("null"), None);
    }

    /// The table comes last. A program can make it again from the objects.
    #[test]
    fn only_a_cut_before_the_table_loses_something() {
        let good = file(&objects(), |place| place);
        let table = position(&good, b"\nxref\n").unwrap() + 1;
        let first = position(&good, b"2 0 obj").unwrap();
        let places = (first..table).step_by(4999).chain(table - 60..table);
        for place in places {
            assert!(gaps(&good[..place]).end, "{place} of {table}");
        }
        for place in table + 4..good.len() {
            assert_eq!(gaps(&good[..place]), WHOLE, "{place} after {table}");
        }
    }

    #[test]
    fn a_table_in_a_stream_is_a_table_too() {
        let mut all = objects();
        all.push(b"<</Type /XRef/Length 40>>\nstream\n".to_vec());
        all[6].extend(noise(40));
        all[6].extend(b"\nendstream");
        let good = file(&all, |place| place);
        let table = position(&good, b"/XRef").unwrap();
        let end = position(&good, b"xref\n0").unwrap();
        for place in table + 8..end {
            assert!(!gaps(&good[..place]).end, "{place}");
        }
        assert!(gaps(&good[..table - 20]).end);
    }

    /// Somebody added a note, and the file with it is cut. A reader takes the table before the
    /// change then, and does not say so.
    #[test]
    fn a_change_without_its_end_is_a_gap() {
        let good = file(&objects(), |place| place);
        let change = b"2 0 obj\n<</Type/Pages/Kids[7 0 R]/Count 1>>\nendobj\n";
        let table = good.len() + change.len();
        let end = format!("xref\n0 0\ntrailer\n<<>>\nstartxref\n{table}\n%%EOF\n");
        let changed = [good.as_slice(), change, end.as_bytes()].concat();
        let place = changed.len() - format!("{table}\n%%EOF\n").len();
        for cut in good.len() + 20..place {
            assert!(gaps(&changed[..cut]).end, "{cut} of {place}");
        }
        for cut in place + 1..=changed.len() {
            assert_eq!(gaps(&changed[..cut]), WHOLE, "{cut} of {place}");
        }
    }

    /// Only the words behind the table name the key for the content.
    #[test]
    fn a_protected_file_needs_all_of_its_end() {
        let mut all = objects();
        all.push(b"<</Filter/Standard/V 5/R 6/O<00>/U (0)/P -4>>".to_vec());
        // This is not a key.
        let mut other = objects();
        other.push(b"<</Encoding/StandardEncoding/Order 1/UseCMap(a)>>".to_vec());
        let whole = |all: &[Vec<u8>]| {
            let mut file = file(all, |place| place);
            let entries = position(&file, b"<</Root").unwrap() + 2;
            file.splice(entries..entries, *b"/Encrypt 7 0 R/ID[<00><00>]");
            file
        };
        let (good, other) = (whole(&all), whole(&other));
        let table = position(&good, b"\nxref\n").unwrap() + 5;
        let end = position(&good, b"\nstartxref").unwrap();
        for cut in table..end {
            assert!(gaps(&good[..cut]).end, "{cut} of {end}");
        }
        for cut in end..=good.len() {
            assert_eq!(gaps(&good[..cut]), WHOLE, "{cut} of {end}");
        }
        let table = position(&other, b"\nxref\n").unwrap() + 5;
        assert_eq!(gaps(&other[..table + 9]), WHOLE);
    }

    /// It has a table and an end mark for the first page, before all other pages.
    #[test]
    fn a_file_for_the_web_says_how_long_it_is() {
        let of_length = |length: usize| {
            let first = format!("%PDF-1.7\n9 0 obj\n<</Linearized 1/L {length:06}/N 3>>\nendobj\n");
            let table = "xref\n0 1\ntrailer\n<<>>\nstartxref\n0\n%%EOF\n";
            [
                first.as_bytes(),
                table.as_bytes(),
                &file(&objects(), |_| 49),
            ]
            .concat()
        };
        let good = of_length(of_length(0).len());
        assert!(!gaps(&good).end);
        let first = position(&good, b"%%EOF").unwrap();
        for place in [first - 5, first + 6, first + 40, first + 90_000] {
            assert!(gaps(&good[..place]).end, "{place}");
        }
        let last = position(&good[first + 5..], b"\nxref\n").unwrap() + first + 10;
        for place in last..=good.len() {
            assert!(!gaps(&good[..place]).end, "{place}");
        }
        let change = b"2 0 obj\n<<>>\nendobj\nxref\n0 1\n";
        assert!(gaps(&[good.as_slice(), change].concat()).end);
        // Another program has written it in the usual form, and has kept the old length.
        let mut all = objects();
        all.insert(0, b"<</Linearized 1/L 900000/N 3>>".to_vec());
        assert_eq!(gaps(&file(&all, |place| place)), WHOLE);
    }

    /// A program that never goes back writes the length behind the stream.
    #[test]
    fn an_attached_file_with_the_same_words_is_no_gap() {
        let attached = file(&objects(), |place| place);
        let mut all = objects();
        all.push(stream("8 0 R", &attached));
        all.push(attached.len().to_string().into_bytes());
        assert_eq!(gaps(&file(&all, |place| place)), WHOLE);
        all[7] = (attached.len() + 500).to_string().into_bytes();
        assert!(gaps(&file(&all, |place| place)).inside);
    }

    #[test]
    fn missing_bytes_in_the_middle_are_a_gap() {
        let good = file(&objects(), |place| place);
        let large = 30_000;
        let small = position(&good, b"4 0 obj").unwrap() + 1000;
        for place in [large, small] {
            let without = [&good[..place], &good[place + 512..]].concat();
            let expected = Gaps {
                inside: true,
                ..WHOLE
            };
            assert_eq!(gaps(&without), expected, "{place}");
        }
        // The end of the stream and the head of the next object are gone.
        let end = position(&good, b"endstream").unwrap();
        let mut wrong = good.clone();
        wrong[end - 200..end + 60].fill(0);
        assert!(gaps(&wrong).inside);
        // Nobody can see this without an engine for the content.
        let mut wrong = good;
        wrong[large..large + 512].fill(0);
        assert_eq!(gaps(&wrong), WHOLE);
    }

    #[test]
    fn small_mistakes_of_a_program_are_no_gap() {
        for said in ["297", "302", "0"] {
            let mut all = objects();
            all.push(stream(said, &noise(300)));
            assert_eq!(gaps(&file(&all, |place| place)), WHOLE, "{said}");
            // The table can be behind the place that the file names.
            assert_eq!(gaps(&file(&all, |place| place - 20)), WHOLE, "{said}");
        }
        let mut all = objects();
        all.push(stream("90 0 R", &noise(300)));
        all.push(b"<</Length 300>>\nstream\n".to_vec());
        all[7].extend(noise(300));
        assert_eq!(gaps(&file(&all, |place| place)), WHOLE, "words are missing");
    }

    /// The time grows with the length, also for a file that somebody made to need long.
    #[test]
    fn a_hostile_file_ends_soon() {
        let start = std::time::Instant::now();
        for part in [
            b"1 0 obj<</Length 9>>stream\n".as_slice(),
            b"1 0 obj 5 ",
            b"startxref 0 ",
            b"9 9 obj",
            b"xref ",
            // The end of each stream seems to be far away.
            b"1 0 obj<</Length 400000>>stream\nendstream\n",
            b"1 0 obj obj obj obj obj obj obj obj obj ",
        ] {
            gaps(&part.repeat((2 << 20) / part.len()));
        }
        // Each stream has the length of many objects with the same number.
        let streams = b"8 0 obj<</Length 7 0 R>>stream\nendstream endobj\n".repeat(40_000);
        let numbers = b"7 0 obj 9999999 endobj\n".repeat(80_000);
        gaps(&[streams.as_slice(), &numbers, b"7 0 obj 0 endobj\n"].concat());
        gaps(&[numbers.as_slice(), b"7 0 obj 0 endobj\n", &streams].concat());
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    #[test]
    fn any_bytes_are_read_to_their_end() {
        let good = file(&objects(), |place| place);
        let mut random = Random(11);
        for _ in 0..300 {
            let mut wrong = good[299_000..].to_vec();
            for _ in 0..20 {
                let place = random.below(wrong.len());
                wrong[place] = random.below(256) as u8;
            }
            gaps(&wrong);
        }
        for file in [
            b"".as_slice(),
            b"obj",
            b"0 obj",
            b"startxref",
            b"stream",
            b"1 1 obj",
        ] {
            gaps(file);
        }
    }
}
