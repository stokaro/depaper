//! Writes a PDF, one object after the other, so that only one is in memory.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use sha2::{Digest, Sha256};

use super::file::Part;
use super::{Data, Dictionary, Object, Stream};

pub struct Writer {
    output: BufWriter<File>,
    position: u64,
    hash: Sha256,
    /// The place of each object, or nothing if it is not written yet.
    offsets: Vec<Option<u64>>,
}

impl Writer {
    pub fn create(path: &Path, version: &str) -> io::Result<Self> {
        let mut writer = Self {
            output: BufWriter::with_capacity(1 << 16, File::create(path)?),
            position: 0,
            hash: Sha256::new(),
            // Number 0 is not an object.
            offsets: vec![None],
        };
        // The bytes above 127 say that this is not a text file.
        writer.put(format!("%PDF-{version}\n%").as_bytes())?;
        writer.put(b"\xe2\xe3\xcf\xd3\n")?;
        Ok(writer)
    }

    /// The number of an object that is written later.
    pub fn reserve(&mut self) -> u32 {
        self.offsets.push(None);
        self.offsets.len() as u32 - 1
    }

    /// The number that the next call of `reserve` returns.
    pub fn mark(&self) -> usize {
        self.offsets.len()
    }

    /// Takes back all numbers since the mark. None of them was written.
    pub fn go_back(&mut self, mark: usize) {
        debug_assert!(self.offsets[mark..].iter().all(Option::is_none));
        self.offsets.truncate(mark);
    }

    pub fn add(&mut self, object: impl Into<Object>) -> io::Result<u32> {
        let id = self.reserve();
        self.write(id, &object.into())?;
        Ok(id)
    }

    pub fn write(&mut self, id: u32, object: &Object) -> io::Result<()> {
        let mut data = Vec::new();
        write_object(&mut data, object);
        self.start(id)?;
        self.put(&data)?;
        self.put(b"\nendobj\n")
    }

    pub fn add_stream(&mut self, stream: &Stream) -> io::Result<u32> {
        let id = self.reserve();
        self.write_stream(id, stream)?;
        Ok(id)
    }

    pub fn write_stream(&mut self, id: u32, stream: &Stream) -> io::Result<()> {
        let mut entries = stream.dictionary.clone();
        entries.set("Length", stream.data.length() as i64);
        let mut head = Vec::new();
        write_object(&mut head, &entries.into());
        self.start(id)?;
        self.put(&head)?;
        self.put(b"\nstream\n")?;
        match &stream.data {
            Data::Bytes(bytes) => self.put(bytes)?,
            Data::Part {
                file,
                start,
                length,
            } => {
                let mut part = Part {
                    file,
                    at: *start,
                    end: start + length,
                };
                let mut buffer = vec![0; 1 << 16];
                let mut left = *length;
                while left > 0 {
                    let count = io::Read::read(&mut part, &mut buffer)?;
                    if count == 0 {
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    self.put(&buffer[..count])?;
                    left -= count as u64;
                }
            }
        }
        self.put(b"\nendstream\nendobj\n")
    }

    /// Writes the table of objects. The name of the file comes from its
    /// content, so the same input gives the same file.
    pub fn finish(mut self, mut trailer: Dictionary) -> io::Result<()> {
        let table = self.position;
        let count = self.offsets.len();
        let mut rows = format!("xref\n0 {count}\n");
        for (id, offset) in self.offsets.iter().enumerate() {
            rows += &match offset {
                Some(offset) => format!("{offset:010} 00000 n \n"),
                None => {
                    debug_assert_eq!(id, 0, "an object was reserved and not written");
                    "0000000000 65535 f \n".to_owned()
                }
            };
        }
        let hash = self.hash.clone().finalize();
        let name = Object::Text(hash[..16].to_vec());
        trailer.set("ID", vec![name.clone(), name]);
        trailer.set("Size", count as i64);
        self.put(rows.as_bytes())?;
        self.put(b"trailer\n")?;
        let mut data = Vec::new();
        write_object(&mut data, &trailer.into());
        self.put(&data)?;
        self.put(format!("\nstartxref\n{table}\n%%EOF\n").as_bytes())?;
        self.output.flush()
    }

    fn start(&mut self, id: u32) -> io::Result<()> {
        self.offsets[id as usize] = Some(self.position);
        self.put(format!("{id} 0 obj\n").as_bytes())
    }

    fn put(&mut self, data: &[u8]) -> io::Result<()> {
        self.hash.update(data);
        self.position += data.len() as u64;
        self.output.write_all(data)
    }
}

/// A stream with the usual compression.
pub fn compressed(mut dictionary: Dictionary, data: &[u8]) -> io::Result<Stream> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data)?;
    dictionary.set("Filter", Object::name("FlateDecode"));
    Ok(Stream {
        dictionary,
        data: Data::Bytes(encoder.finish()?),
    })
}

/// Appends the text form of an object. Objects are not nested deeply, because
/// the parser has a limit.
pub fn write_object(out: &mut Vec<u8>, object: &Object) {
    match object {
        Object::Null => out.extend(b"null"),
        Object::Boolean(true) => out.extend(b"true"),
        Object::Boolean(false) => out.extend(b"false"),
        Object::Integer(value) => out.extend(value.to_string().bytes()),
        Object::Real(value) => {
            // Without an exponent, and with all digits that the value has.
            let text = value.to_string();
            out.extend(text.bytes());
            if !text.contains('.') {
                out.extend(b".0");
            }
        }
        Object::Text(text) => write_text(out, text),
        Object::Name(name) => write_name(out, name),
        Object::Array(items) => {
            out.push(b'[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(b' ');
                }
                write_object(out, item);
            }
            out.push(b']');
        }
        Object::Dictionary(entries) => {
            out.extend(b"<<");
            for (key, value) in entries.iter() {
                write_name(out, key);
                out.push(b' ');
                write_object(out, value);
            }
            out.extend(b">>");
        }
        Object::Reference(id) => out.extend(format!("{id} 0 R").bytes()),
    }
}

fn write_text(out: &mut Vec<u8>, text: &[u8]) {
    let is_readable = |byte: &u8| matches!(byte, b' '..=b'~');
    if !text.iter().all(is_readable) {
        out.push(b'<');
        for byte in text {
            out.extend(format!("{byte:02X}").bytes());
        }
        out.push(b'>');
        return;
    }
    out.push(b'(');
    for byte in text {
        if matches!(byte, b'(' | b')' | b'\\') {
            out.push(b'\\');
        }
        out.push(*byte);
    }
    out.push(b')');
}

fn write_name(out: &mut Vec<u8>, name: &[u8]) {
    out.push(b'/');
    for byte in name {
        if matches!(byte, b'!'..=b'~') && !b"()<>[]{}/%#".contains(byte) {
            out.push(*byte);
        } else {
            out.extend(format!("#{byte:02X}").bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Parser, PdfFile, Token};
    use super::*;

    fn sample() -> Object {
        let inner = Dictionary::new()
            .with(
                "A B/(",
                vec![Object::Null, true.into(), Object::Reference(7)],
            )
            .with("Text", Object::Text(b"(\\) \x00\xff".to_vec()));
        Object::Array(vec![
            inner.into(),
            Object::Text(b"plain ( text )".to_vec()),
            (-0.000_000_012).into(),
            1e20.into(),
            3.0.into(),
            (-5).into(),
        ])
    }

    #[test]
    fn an_object_survives_the_way_to_its_text_and_back() {
        let mut text = Vec::new();
        write_object(&mut text, &sample());
        let token = Parser::of_file(&text).next_token().unwrap();
        assert_eq!(token, Some(Token::Object(sample())));
    }

    #[test]
    fn a_written_file_can_be_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.pdf");
        let mut writer = Writer::create(&path, "1.7").unwrap();
        let first = writer.reserve();
        let long = Object::Array(vec![sample(); 5000]);
        let second = writer.add(long.clone()).unwrap();
        let mark = writer.mark();
        writer.reserve();
        writer.go_back(mark);
        let content = b"stream endstream".repeat(1000);
        let stream = compressed(Dictionary::new(), &content).unwrap();
        writer.write_stream(first, &stream).unwrap();
        let trailer = Dictionary::new().with("Root", Object::Reference(second));
        writer.finish(trailer).unwrap();

        let file = PdfFile::open(&path).unwrap();
        assert_eq!(file.ids().collect::<Vec<_>>(), [1, 2]);
        assert_eq!(file.entry(file.trailer(), "Root"), Some(&long));
        let stream = file.stream(&Object::Reference(first)).unwrap();
        assert_eq!(stream.decoded(content.len()).unwrap(), content);
        assert!(stream.decoded(content.len() - 1).is_err());
        assert_eq!(file.object(99), &Object::Null);
    }
}
