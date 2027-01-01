//! Files that get very large when somebody reads them. Each one is a hundred kilobytes to
//! ten megabytes on the disk, and nothing ever writes the large content. So a test makes
//! them when it needs them, and none is in the repository.

use flate2::{Compress, Compression, Crc, FlushCompress};
use pdf_writer::{Finish, Name, Pdf, Rect, Ref};

use crate::office::{Parts, docx, xlsx};
use crate::{mail, open};

/// How much content each file has, in bytes: a bit more than ten gigabytes.
pub const SIZE: u64 = 10 * (1 << 30);

/// The content is this block again and again.
const BLOCK: usize = 1 << 20;

/// Compressed content, and what a reader checks after it.
struct Packed {
    content: Vec<u8>,
    size: u64,
    crc: Crc,
    adler: (u64, u64),
}

impl Packed {
    /// `start`, then `part` as often as it fits into `size`, and `end`.
    fn new(start: &[u8], part: &[u8], size: u64, end: &[u8]) -> Self {
        let mut packed = Self {
            content: Vec::new(),
            size: 0,
            crc: Crc::new(),
            adler: adler(b""),
        };
        let in_block = BLOCK / part.len();
        let count = size / part.len() as u64;
        let rest = usize::try_from(count % in_block as u64).expect("less than a block");
        packed.add(start, 1);
        packed.add(&part.repeat(in_block), count / in_block as u64);
        packed.add(&part.repeat(rest), 1);
        packed.add(end, 1);
        // An empty block that is the last one.
        packed.content.extend([3, 0]);
        packed
    }

    fn add(&mut self, part: &[u8], times: u64) {
        let mut compressed = Vec::with_capacity(part.len() + 1024);
        // After a full flush, nothing refers to what was before. So the same bytes can
        // follow again, and each of them means the whole part.
        Compress::new(Compression::best(), false)
            .compress_vec(part, &mut compressed, FlushCompress::Full)
            .expect("a part in the memory");
        let (crc, adler, length) = (crc_of(part), adler(part), part.len() as u64);
        for _ in 0..times {
            self.content.extend_from_slice(&compressed);
            self.crc.combine(&crc);
            self.adler = joined(self.adler, adler, length);
        }
        self.size += length * times;
    }

    /// With the start and the checksum that PDF and PNG files have.
    fn zlib(&self) -> Vec<u8> {
        let adler = u32::try_from(self.adler.1 << 16 | self.adler.0).expect("two halves");
        [&[0x78, 0xda], &*self.content, &adler.to_be_bytes()].concat()
    }
}

const ADLER: u64 = 65_521;

/// The checksum of a text alone, as two sums.
fn adler(part: &[u8]) -> (u64, u64) {
    part.iter().fold((1, 0), |(low, high), byte| {
        let low = (low + u64::from(*byte)) % ADLER;
        (low, (high + low) % ADLER)
    })
}

/// The checksum of two texts, one after the other. The second one has this length.
fn joined(one: (u64, u64), other: (u64, u64), length: u64) -> (u64, u64) {
    let low = one.0 + other.0 + ADLER - 1;
    let high = one.1 + other.1 + length % ADLER * (one.0 + ADLER - 1);
    (low % ADLER, high % ADLER)
}

/// A file and its name.
pub type Named = (&'static str, Vec<u8>);

/// Files with about so much content. With [`SIZE`], nobody can read one of them as a whole.
/// With a few thousand bytes, each of them is a usual document.
#[must_use]
pub fn files(size: u64) -> Vec<Named> {
    vec![
        ("statement.pdf", pdf(size)),
        ("photo.png", png(size)),
        ("letter.docx", letter(size, false)),
        ("letter-with-wrong-size.docx", letter(size, true)),
        ("table.xlsx", table(size)),
        ("open-table.ods", open_table(size)),
    ]
}

/// A page whose content is mostly spaces. It is compressed twice.
fn pdf(size: u64) -> Vec<u8> {
    let start = b"BT /F 12 Tf 10 100 Td (A statement) Tj ET ";
    let content = Packed::new(start, b" ", size, b"0 0 10 10 re f").zlib();
    let content = Packed::new(&content, b" ", 0, b"").zlib();
    let [catalog, pages, page, stream, font] = [1, 2, 3, 4, 5].map(Ref::new);
    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(pages);
    pdf.pages(pages).kids([page]).count(1);
    let mut entries = pdf.page(page);
    entries.parent(pages).contents(stream);
    entries.media_box(Rect::new(0.0, 0.0, 200.0, 200.0));
    entries.resources().fonts().pair(Name(b"F"), font);
    entries.finish();
    pdf.type1_font(font).base_font(Name(b"Helvetica"));
    let mut stream = pdf.stream(stream, &content);
    let filters = [Name(b"FlateDecode"); 2];
    stream.insert(Name(b"Filter")).array().items(filters);
    stream.finish();
    pdf.finish()
}

/// A black photo. It is a square, and each point has three bytes.
fn png(size: u64) -> Vec<u8> {
    let side = u32::try_from((size / 3).isqrt() + 1).expect("the side of a photo");
    // Each row begins with a zero too.
    let size = u64::from(side) * (1 + 3 * u64::from(side));
    let content = Packed::new(b"", &[0], size, b"");
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let sides = [side.to_be_bytes(); 2].concat();
    for (kind, data) in [
        (b"IHDR", [&*sides, &[8, 2, 0, 0, 0]].concat()),
        (b"IDAT", content.zlib()),
        (b"IEND", Vec::new()),
    ] {
        let chunk = [kind, &*data].concat();
        file.extend(
            u32::try_from(data.len())
                .expect("a short part")
                .to_be_bytes(),
        );
        let crc = crc_of(&chunk).sum();
        file.extend(chunk);
        file.extend(crc.to_be_bytes());
    }
    file
}

/// A usual letter with a line that comes again and again.
fn letter(size: u64, says_wrong_size: bool) -> Vec<u8> {
    let line = "<w:p><w:r><w:t>One more line of the letter.</w:t></w:r></w:p>";
    let parts = docx().parts;
    grown(
        &parts,
        "word/document.xml",
        "<w:sectPr>",
        line,
        size,
        says_wrong_size,
    )
}

fn table(size: u64) -> Vec<u8> {
    let row = r#"<row><c t="inlineStr"><is><t>One more row</t></is></c></row>"#;
    let sheet = "xl/worksheets/sheet1.xml";
    grown(&xlsx().parts, sheet, "</sheetData>", row, size, false)
}

fn open_table(size: u64) -> Vec<u8> {
    let row = "<table:table-row><table:table-cell><text:p>One more row</text:p></table:table-cell></table:table-row>";
    grown(
        &open::ods().parts,
        "content.xml",
        "</table:table>",
        row,
        size,
        false,
    )
}

/// A mail with a picture in its text that grows, and with a letter as an attachment that
/// grows too.
#[must_use]
pub fn mail(size: u64) -> Vec<u8> {
    let usual = String::from_utf8(mail::order()).expect("a mail in ASCII");
    let lines = |content: &[u8]| mail::base64(content).replace('\n', "\r\n");
    let picture = lines(&crate::office::picture());
    assert!(usual.contains(&picture));
    let (before, after) = usual.rsplit_once("--outer--").expect("the end of the mail");
    let attachment = [
        "--outer",
        "Content-Type: application/vnd.openxmlformats-officedocument.wordprocessingml.document; name=letter.docx",
        "Content-Transfer-Encoding: base64",
        "Content-Disposition: attachment; filename=letter.docx",
        "",
        &lines(&letter(size, false)),
        "--outer--",
    ];
    let mail = format!("{before}{}{after}", attachment.join("\r\n"));
    mail.replace(&picture, &lines(&png(size))).into_bytes()
}

/// Packs the parts. In the one with this name, `line` stands before `place` until the part
/// has its size. `says_wrong_size` is for a file that promises to stay small.
fn grown(
    parts: &Parts,
    name: &str,
    place: &str,
    line: &str,
    size: u64,
    says_wrong_size: bool,
) -> Vec<u8> {
    let mut zip = Zip::default();
    for (part, content) in parts {
        if part != name {
            zip.add(part, 0, content, content.len() as u64, &crc_of(content));
            continue;
        }
        let text = std::str::from_utf8(content).expect("a part with text");
        let at = text.find(place).expect("the place for the lines");
        let (start, end) = text.split_at(at);
        let packed = Packed::new(start.as_bytes(), line.as_bytes(), size, end.as_bytes());
        let size = match says_wrong_size {
            true => packed.size.min(u16::MAX.into()),
            false => packed.size,
        };
        zip.add(part, 8, &packed.content, size, &packed.crc);
    }
    zip.finish()
}

fn crc_of(content: &[u8]) -> Crc {
    let mut crc = Crc::new();
    crc.update(content);
    crc
}

/// A ZIP file with parts of any size, after the open specification (APPNOTE.TXT, 4.3 and
/// 4.5.3). ArcForge writes only parts whose content it has read.
#[derive(Default)]
struct Zip {
    file: Vec<u8>,
    list: Vec<u8>,
    count: u16,
}

impl Zip {
    fn add(&mut self, name: &str, method: u16, content: &[u8], size: u64, crc: &Crc) {
        let place = u32::try_from(self.file.len()).expect("a small file");
        // The sizes are in an extra field with 64 bits.
        let mut extra = [1u16.to_le_bytes(), 16u16.to_le_bytes()].concat();
        extra.extend(size.to_le_bytes());
        extra.extend((content.len() as u64).to_le_bytes());
        let mut head = [45, 0, method, 0, 0x21].map(u16::to_le_bytes).concat();
        head.extend(crc.sum().to_le_bytes());
        head.extend([0xff; 8]);
        let lengths = [name.len(), extra.len()];
        let lengths = lengths.map(|length| u16::try_from(length).expect("a short name"));
        head.extend(lengths.map(u16::to_le_bytes).concat());

        self.file.extend(b"PK\x03\x04");
        self.file.extend(&head);
        self.file.extend(name.as_bytes());
        self.file.extend(&extra);
        self.file.extend(content);

        self.list.extend(b"PK\x01\x02");
        self.list.extend(45u16.to_le_bytes());
        self.list.extend(&head);
        // No comment, the first disk and no attributes.
        self.list.extend([0; 10]);
        self.list.extend(place.to_le_bytes());
        self.list.extend(name.as_bytes());
        self.list.extend(&extra);
        self.count += 1;
    }

    fn finish(self) -> Vec<u8> {
        let [length, place] = [self.list.len(), self.file.len()]
            .map(|number| u32::try_from(number).expect("a small file").to_le_bytes());
        let count = self.count.to_le_bytes();
        let end = [
            &b"PK\x05\x06"[..],
            &[0; 4],
            &count,
            &count,
            &length,
            &place,
            &[0; 2],
        ];
        [self.file, self.list, end.concat()].concat()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use flate2::read::{DeflateDecoder, ZlibDecoder};

    use super::*;

    #[test]
    fn packed_content_is_what_it_says() {
        for (start, part, end) in [("a start", "one part, ", "the end"), ("", "\0", "")] {
            let packed = Packed::new(start.as_bytes(), part.as_bytes(), 5_000_000, end.as_bytes());
            let mut content = Vec::new();
            let mut decoder = DeflateDecoder::new(&*packed.content);
            decoder.read_to_end(&mut content).unwrap();
            assert_eq!(content.len() as u64, packed.size);
            assert!(content.starts_with(start.as_bytes()) && content.ends_with(end.as_bytes()));
            assert_eq!(crc_of(&content).sum(), packed.crc.sum());
            // The decoder compares the other checksum itself.
            let mut again = Vec::new();
            ZlibDecoder::new(&*packed.zlib())
                .read_to_end(&mut again)
                .unwrap();
            assert!(content == again);
            assert!(packed.content.len() < 50_000, "{}", packed.content.len());
        }
    }

    #[test]
    fn each_file_stays_small() {
        for (name, content) in files(SIZE).into_iter().chain([("mail.eml", mail(SIZE))]) {
            let megabytes = content.len() >> 20;
            assert!(megabytes < 60, "{name} has {megabytes} MB");
        }
    }
}
