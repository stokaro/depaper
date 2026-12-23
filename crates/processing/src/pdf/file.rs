//! Reads a file that qpdf wrote. An object is loaded when somebody needs it.

use std::cell::OnceCell;
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::rc::Rc;

use flate2::read::ZlibDecoder;

use crate::error::{Error, Result};

use super::{Checked, Data, Dictionary, Object, Parser, Stream, Token};

/// The largest object without its stream. Real ones have some kilobytes.
const LARGEST_OBJECT: u64 = 64 << 20;
/// More objects than this do not fit into the memory of one process.
const MOST_OBJECTS: usize = 8_000_000;
/// References that point to references.
const LONGEST_CHAIN: usize = 16;

pub struct PdfFile {
    file: Rc<File>,
    length: u64,
    objects: Vec<Slot>,
    trailer: Dictionary,
}

struct Slot {
    offset: Option<u64>,
    loaded: OnceCell<Option<Loaded>>,
}

struct Loaded {
    object: Object,
    /// Start and length, if the object is a stream.
    stream: Option<(u64, u64)>,
}

/// A stream of the file.
#[derive(Clone, Copy)]
pub struct StoredStream<'a> {
    pub dictionary: &'a Dictionary,
    file: &'a PdfFile,
    start: u64,
    length: u64,
}

fn damaged() -> String {
    "the table of its objects is damaged".into()
}

impl PdfFile {
    /// # Errors
    ///
    /// A file that cannot be opened is not a damaged one.
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        Self::with_table(file, length).map_err(Error::damaged)
    }

    fn with_table(file: File, length: u64) -> Checked<Self> {
        let mut result = Self {
            file: Rc::new(file),
            length,
            objects: Vec::new(),
            trailer: Dictionary::new(),
        };
        let start = result.start_of_table()?;
        result.read_table(start)?;
        Ok(result)
    }

    pub fn trailer(&self) -> &Dictionary {
        &self.trailer
    }

    pub fn catalog(&self) -> Option<&Dictionary> {
        self.entry(&self.trailer, "Root")?.as_dictionary()
    }

    /// The numbers of all objects.
    pub fn ids(&self) -> impl Iterator<Item = u32> {
        let slots = self.objects.iter().enumerate();
        slots
            .filter(|(_, slot)| slot.offset.is_some())
            .map(|(id, _)| id as u32)
    }

    /// Follows a reference. What is missing counts as `null`, as the standard
    /// says.
    pub fn resolve<'a>(&'a self, object: &'a Object) -> &'a Object {
        let mut object = object;
        for _ in 0..LONGEST_CHAIN {
            let Object::Reference(id) = object else {
                return object;
            };
            object = self.object(*id);
        }
        &Object::Null
    }

    pub fn object(&self, id: u32) -> &Object {
        self.loaded(id)
            .map_or(&Object::Null, |loaded| &loaded.object)
    }

    /// An entry of a dictionary, without a reference in between.
    pub fn entry<'a>(&'a self, entries: &'a Dictionary, key: &str) -> Option<&'a Object> {
        let value = self.resolve(entries.get(key)?);
        (*value != Object::Null).then_some(value)
    }

    pub fn dictionary<'a>(&'a self, entries: &'a Dictionary, key: &str) -> Option<&'a Dictionary> {
        self.entry(entries, key)?.as_dictionary()
    }

    pub fn array<'a>(&'a self, entries: &'a Dictionary, key: &str) -> Option<&'a [Object]> {
        self.entry(entries, key)?.as_array()
    }

    pub fn number(&self, entries: &Dictionary, key: &str) -> Option<f64> {
        self.entry(entries, key)?.as_number()
    }

    pub fn stream<'a>(&'a self, object: &Object) -> Option<StoredStream<'a>> {
        let mut id = object.as_reference()?;
        for _ in 0..LONGEST_CHAIN {
            let loaded = self.loaded(id)?;
            if let Object::Reference(next) = loaded.object {
                id = next;
                continue;
            }
            let (start, length) = loaded.stream?;
            return Some(StoredStream {
                dictionary: loaded.object.as_dictionary()?,
                file: self,
                start,
                length,
            });
        }
        None
    }

    fn loaded(&self, id: u32) -> Option<&Loaded> {
        let slot = self.objects.get(id as usize)?;
        let offset = slot.offset?;
        // The length of a stream can be another object, but never an object
        // that needs this one: a cell that is being filled is not read.
        slot.loaded.get_or_init(|| self.load(id, offset)).as_ref()
    }

    fn load(&self, id: u32, offset: u64) -> Option<Loaded> {
        let mut size = 4096;
        loop {
            let window = self.read(offset, size).ok()?;
            let is_all = offset + size >= self.length || size >= LARGEST_OBJECT;
            match object_at(&window, id) {
                Ok((object, None)) => {
                    return Some(Loaded {
                        object,
                        stream: None,
                    });
                }
                Ok((object, Some(start))) => {
                    let length = object.as_dictionary()?.get("Length")?;
                    let length = match length {
                        Object::Integer(length) => *length,
                        Object::Reference(other) if *other != id => {
                            self.length_of_stream(*other)?
                        }
                        _ => return None,
                    };
                    let start = offset + start as u64;
                    let length = u64::try_from(length).ok()?;
                    let is_inside = start.checked_add(length)? <= self.length;
                    return is_inside.then_some(Loaded {
                        object,
                        stream: Some((start, length)),
                    });
                }
                Err(_) if is_all => return None,
                // The object can be longer than the window.
                Err(_) => size *= 4,
            }
        }
    }

    /// The object of a length is a number. It is read without the cells, so
    /// that a stream which refers to itself cannot wait for itself.
    fn length_of_stream(&self, id: u32) -> Option<i64> {
        let offset = self.objects.get(id as usize)?.offset?;
        let window = self.read(offset, 64).ok()?;
        object_at(&window, id).ok()?.0.as_integer()
    }

    fn read(&self, offset: u64, size: u64) -> io::Result<Vec<u8>> {
        let size = size.min(self.length.saturating_sub(offset));
        let mut data = vec![0; size as usize];
        self.file.read_exact_at(&mut data, offset)?;
        Ok(data)
    }

    fn start_of_table(&self) -> Checked<u64> {
        const END: u64 = 1024;
        let start = self.length.saturating_sub(END);
        let end = self.read(start, END).map_err(|_| damaged())?;
        let word = b"startxref";
        let mut places = end.windows(word.len());
        let at = places.rposition(|part| part == word).ok_or_else(damaged)?;
        let mut parser = Parser::of_file(&end[at + word.len()..]);
        match parser.next_token()? {
            Some(Token::Object(Object::Integer(at))) => u64::try_from(at).map_err(|_| damaged()),
            _ => Err(damaged()),
        }
    }

    /// The table has a head and then 20 bytes for each object.
    fn read_table(&mut self, start: u64) -> Checked<()> {
        let head = self.read(start, 64).map_err(|_| damaged())?;
        let mut parser = Parser::of_file(&head);
        let mut next = || parser.next_token().ok().flatten().ok_or_else(damaged);
        let (Token::Word(b"xref"), Token::Object(first), Token::Object(count)) =
            (next()?, next()?, next()?)
        else {
            return Err(damaged());
        };
        let count = count
            .as_integer()
            .and_then(|count| usize::try_from(count).ok());
        let count = count.filter(|count| *count <= MOST_OBJECTS);
        let count = count.filter(|_| first == Object::Integer(0));
        let count = count.ok_or_else(damaged)?;
        let rows_start = start + parser.position() as u64 + 1;
        let rows = self
            .read(rows_start, count as u64 * 20)
            .map_err(|_| damaged())?;
        let (rows, _) = rows.as_chunks::<20>();
        if rows.len() != count {
            return Err(damaged());
        }
        self.objects = Vec::with_capacity(count);
        for row in rows {
            let offset = std::str::from_utf8(&row[..10])
                .ok()
                .and_then(|n| n.parse().ok());
            let is_used = match row[17] {
                b'n' => true,
                b'f' => false,
                _ => return Err(damaged()),
            };
            self.objects.push(Slot {
                offset: offset.filter(|offset| is_used && *offset < self.length),
                loaded: OnceCell::new(),
            });
        }
        let after = rows_start + count as u64 * 20;
        let rest = self.read(after, LARGEST_OBJECT).map_err(|_| damaged())?;
        let mut parser = Parser::of_file(&rest);
        match (parser.next_token()?, parser.next_token()?) {
            (Some(Token::Word(b"trailer")), Some(Token::Object(Object::Dictionary(trailer)))) => {
                self.trailer = trailer;
                Ok(())
            }
            _ => Err(damaged()),
        }
    }
}

/// The object at the start of the data, and where its stream begins.
fn object_at(data: &[u8], id: u32) -> Checked<(Object, Option<usize>)> {
    let mut parser = Parser::of_file(data);
    let mut next = || parser.next_token()?.ok_or_else(damaged);
    let head = (next()?, next()?, next()?);
    let expected = (
        Token::Object(Object::Integer(id.into())),
        Token::Object(Object::Integer(0)),
        Token::Word(b"obj"),
    );
    if head != expected {
        return Err(damaged());
    }
    let mut object = match next()? {
        Token::Object(object) => object,
        Token::Word(b"endobj") => return Ok((Object::Null, None)),
        Token::Word(_) => return Err(damaged()),
    };
    match next()? {
        Token::Word(b"endobj") => Ok((object, None)),
        Token::Word(b"stream") => {
            let start = parser.position();
            let line_end = match data.get(start..) {
                Some([b'\r', b'\n', ..]) => 2,
                Some([b'\n', ..]) => 1,
                _ => return Err(damaged()),
            };
            Ok((object, Some(start + line_end)))
        }
        // An object that is only a reference to another one.
        Token::Object(Object::Integer(0)) => {
            let other = object.as_integer().and_then(|id| u32::try_from(id).ok());
            match (other, next()?, next()?) {
                (Some(other), Token::Word(b"R"), Token::Word(b"endobj")) => {
                    object = Object::Reference(other);
                    Ok((object, None))
                }
                _ => Err(damaged()),
            }
        }
        _ => Err(damaged()),
    }
}

impl StoredStream<'_> {
    /// The names of the compressions, the last one first.
    pub fn filters(&self) -> Vec<Vec<u8>> {
        let name = |filter: &Object| self.file.resolve(filter).as_name().map(<[u8]>::to_vec);
        match self.file.entry(self.dictionary, "Filter") {
            Some(Object::Array(filters)) => {
                let unknown = || b"?".to_vec();
                let names = filters
                    .iter()
                    .map(|filter| name(filter).unwrap_or_else(unknown));
                names.collect()
            }
            Some(filter) => name(filter).into_iter().collect(),
            None => Vec::new(),
        }
    }

    /// The data without its compression. qpdf already removed the rare ones.
    pub fn decoded(&self, most: usize) -> Checked<Vec<u8>> {
        let raw = Part {
            file: &self.file.file,
            at: self.start,
            end: self.start + self.length,
        };
        let mut data = Vec::new();
        let limit = most as u64 + 1;
        let read = match self.filters().as_slice() {
            // Some programs write an empty content this way.
            _ if self.length == 0 => Ok(0),
            [] => raw.take(limit).read_to_end(&mut data),
            [filter] if filter == b"FlateDecode" && !self.dictionary.has("DecodeParms") => {
                let decoder = ZlibDecoder::new(io::BufReader::new(raw));
                decoder.take(limit).read_to_end(&mut data)
            }
            _ => return Err("a part of it is compressed in an unknown way".into()),
        };
        read.map_err(|_| "a part of it is damaged")?;
        if data.len() > most {
            return Err("a part of it is too large".into());
        }
        Ok(data)
    }

    /// The data as it is in the file.
    pub fn data(&self) -> Data {
        Data::Part {
            file: Rc::clone(&self.file.file),
            start: self.start,
            length: self.length,
        }
    }

    /// The same stream for a new file. Its references still have the numbers
    /// of this file.
    pub fn to_stream(self) -> Stream {
        Stream {
            dictionary: self.dictionary.clone(),
            data: self.data(),
        }
    }
}

/// Reads a part of a file without a change of the position in it.
pub struct Part<'a> {
    pub file: &'a File,
    pub at: u64,
    pub end: u64,
}

impl Read for Part<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = (self.end - self.at).min(buffer.len() as u64) as usize;
        let count = self.file.read_at(&mut buffer[..left], self.at)?;
        self.at += count as u64;
        Ok(count)
    }
}
