//! Whether a file has its end. A scanner can make a pause while it writes, and the first
//! half of a PDF file or of a picture can look like a document.
//!
//! This only looks for the end, and reads as little as it can. The import finds out whether
//! the rest is right. A good file with something unusual behind it can seem to have no end,
//! so the answer is a reason to wait, and never one to refuse a file.

use std::io::{self, Read, Seek, SeekFrom};

/// Some programs write a few more bytes behind the end.
const TAIL: u64 = 4096;

/// A longer list of places in a TIFF file is damage, and nobody needs it in memory.
const LONGEST_LIST: u64 = 4 << 20;

/// A hostile or damaged file can lead the look around in a circle, or through a thousand
/// million parts of a few bytes. Behind these limits, the answer is that the file has its
/// end, and the import decides. A TIFF file needs about five reads for each page.
const MOST_READS: u32 = 20_000;
const MOST_BYTES: u64 = 256 << 20;

/// Why a look ends early.
enum Stop {
    /// A part that must be there is behind the end of the file.
    EndMissing,
    Limit,
    Unreadable(io::Error),
}

/// A file with the count of what was read of it.
struct Look<'a, F> {
    file: &'a mut F,
    size: u64,
    reads: u32,
    bytes: u64,
}

/// The answer is always `false` for a text, a table in CSV, a mail and an old office file,
/// because nothing tells their end.
pub fn lacks_end(file: &mut (impl Read + Seek)) -> io::Result<bool> {
    let size = file.seek(SeekFrom::End(0))?;
    let mut look = Look {
        file,
        size,
        reads: 0,
        bytes: 0,
    };
    match look.lacks_end() {
        Ok(answer) => Ok(answer),
        Err(Stop::EndMissing) => Ok(true),
        Err(Stop::Limit) => Ok(false),
        Err(Stop::Unreadable(error)) => Err(error),
    }
}

impl<F: Read + Seek> Look<'_, F> {
    fn lacks_end(&mut self) -> Result<bool, Stop> {
        let size = self.size;
        let head = self.part(0, 16)?;
        let tail = self.part(size.saturating_sub(TAIL), TAIL)?;
        let number = |at: usize| head.get(at..at + 4).map_or(0, |bytes| whole(bytes, true));
        let is_webp = head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP".as_slice());
        Ok(match &*head {
            [b'%', b'P', b'D', b'F', ..] => {
                !is_end_of_pdf(&tail) || length_of_pdf(&self.part(0, TAIL)?) > size
            }
            [0x89, b'P', b'N', b'G', ..] => !has(&tail, b"IEND"),
            [0xff, 0xd8, ..] => !is_end_of_jpeg(&tail) && self.jpeg_lacks_end()?,
            [b'G', b'I', b'F', b'8', ..] => tail.iter().rfind(|byte| **byte != 0) != Some(&b';'),
            [b'B', b'M', ..] => number(2) > size,
            // The new office files are ZIP archives, with their list of files at the end.
            [b'P', b'K', 3, 4, ..] => {
                // The mark is the first part of the last 22 bytes.
                let end = tail.windows(4).rposition(|part| part == b"PK\x05\x06");
                end.is_none_or(|end| tail.len() - end < 22)
            }
            // A HEIC picture.
            [_, _, _, _, b'f', b't', b'y', b'p', ..] => self.boxes_lack_end(0)?,
            [b'I', b'I', 42 | 43, 0, ..] | [b'M', b'M', 0, 42 | 43, ..] => self.tiff_lacks_end()?,
            _ => is_webp && number(4) + 8 > size,
        })
    }

    /// The bytes from this place on, or fewer if the file is shorter.
    fn part(&mut self, from: u64, length: u64) -> Result<Vec<u8>, Stop> {
        self.reads += 1;
        if self.reads > MOST_READS || self.bytes > MOST_BYTES {
            return Err(Stop::Limit);
        }
        let mut bytes = Vec::new();
        let file = &mut *self.file;
        let read = file.seek(SeekFrom::Start(from));
        let read = read.and_then(|_| file.take(length).read_to_end(&mut bytes));
        self.bytes += read.map_err(Stop::Unreadable)? as u64;
        Ok(bytes)
    }

    /// The bytes from this place on. They must be there.
    fn exact(&mut self, from: u64, length: u64) -> Result<Vec<u8>, Stop> {
        let bytes = self.part(from, length.min(LONGEST_LIST))?;
        match bytes.len() as u64 == length {
            true => Ok(bytes),
            false => Err(Stop::EndMissing),
        }
    }

    /// A phone can write a short film behind the picture. So the end of the picture counts if a
    /// whole film is behind it, or the mark of a Samsung phone at the end of the file.
    fn jpeg_lacks_end(&mut self) -> Result<bool, Stop> {
        // A small picture in one of the first parts has an end of its own.
        let mut at = 2;
        loop {
            match *self.part(at, 4)? {
                [0xff, JPEG_SCAN, ..] => break,
                [0xff, 0xff, ..] => at += 1,
                [0xff, _, high, low] => at += 2 + u64::from(u16::from_be_bytes([high, low])),
                _ => return Ok(true),
            }
        }
        let mut last = 0;
        loop {
            let bytes = self.part(at, 1 << 16)?;
            if bytes.is_empty() {
                return Ok(true);
            }
            // The two bytes can be in two parts.
            let mut before = std::iter::once(last).chain(bytes.iter().copied());
            let end = bytes
                .iter()
                .position(|byte| [before.next().unwrap_or(0), *byte] == JPEG_END);
            if let Some(end) = end {
                at += end as u64 + 1;
                break;
            }
            last = bytes[bytes.len() - 1];
            at += bytes.len() as u64;
        }
        let is_of_samsung = self.part(self.size.saturating_sub(4), 4)? == b"SEFT";
        Ok(!is_of_samsung && self.boxes_lack_end(at)?)
    }

    /// Whether anything else is there from this place on than the whole boxes of a film or of
    /// a HEIC picture.
    fn boxes_lack_end(&mut self, from: u64) -> Result<bool, Stop> {
        let mut at = from;
        while at < self.size {
            let head = self.part(at, 16)?;
            let is_box = head
                .get(4..8)
                .is_some_and(|name| at > from || name == b"ftyp");
            let length = match (head.get(..4), head.get(8..16)) {
                (Some([0, 0, 0, 0]), _) => self.size - at,
                (Some([0, 0, 0, 1]), Some(long)) => whole(long, false),
                (Some(short), _) => whole(short, false),
                _ => 0,
            };
            if !is_box || length < 8 {
                return Ok(true);
            }
            at = at.saturating_add(length);
        }
        Ok(at != self.size)
    }

    /// Whether a part of the file is behind its end.
    ///
    /// A program that adds one picture after the other makes a whole file with each of them, so
    /// nobody can see here that more pictures follow.
    fn tiff_lacks_end(&mut self) -> Result<bool, Stop> {
        let head = self.exact(0, 16)?;
        let is_little = head[0] == b'I';
        let number = |bytes: &[u8]| whole(bytes, is_little);
        let is_big = number(&head[2..4]) == 43;
        // The size of an entry of the list, of a number, and of the count of entries.
        let (entry, word, count) = if is_big { (20, 8, 8) } else { (12, 4, 2) };
        let mut at = match is_big {
            true => number(&head[8..16]),
            false => number(&head[4..8]),
        };
        // A program writes this place last.
        if at == 0 {
            return Ok(true);
        }
        // Lists can lead around in a circle, and then the limit of the reads ends this.
        loop {
            let entries = number(&self.exact(at, count)?);
            let list = self.exact(at + count, entries.saturating_mul(entry))?;
            let (mut places, mut sizes) = (Vec::new(), Vec::new());
            for row in list.chunks_exact(usize::try_from(entry).unwrap_or(usize::MAX)) {
                let kind = number(&row[2..4]);
                let width = match kind {
                    1 | 2 | 6 | 7 => 1,
                    3 | 8 => 2,
                    4 | 9 | 11 | 13 => 4,
                    5 | 10 | 12 | 16..=18 => 8,
                    _ => continue,
                };
                let (values, of_row) = row[4..].split_at(usize::try_from(word).unwrap_or(4));
                let length = number(values).saturating_mul(width);
                let is_inside = length <= word;
                // A color profile or a palette can be the last part of the file.
                if !is_inside && number(of_row).saturating_add(length) > self.size {
                    return Ok(true);
                }
                let wanted = match (number(&row[..2]), kind) {
                    // Strips, tiles, and an old form of JPEG.
                    (273 | 324 | 513, 3 | 4 | 16) => &mut places,
                    (279 | 325 | 514, 3 | 4 | 16) => &mut sizes,
                    _ => continue,
                };
                let values = match is_inside {
                    true => of_row[..usize::try_from(length).unwrap_or(0)].to_vec(),
                    false => self.exact(number(of_row), length)?,
                };
                let width = usize::try_from(width).unwrap_or(1);
                *wanted = values.chunks_exact(width).map(number).collect();
            }
            sizes.resize(places.len(), 0);
            let mut parts = places.iter().zip(&sizes);
            if parts.any(|(place, length)| place.saturating_add(*length) > self.size) {
                return Ok(true);
            }
            let next = at + count + entries.saturating_mul(entry);
            at = number(&self.exact(next, word)?);
            if at == 0 {
                return Ok(false);
            }
        }
    }
}

fn has(bytes: &[u8], word: &[u8]) -> bool {
    bytes.windows(word.len()).any(|part| part == word)
}

/// The mark alone is also behind a table with the letters of a font. At the end of the file,
/// the place of its last list of objects stands in front of it.
fn is_end_of_pdf(tail: &[u8]) -> bool {
    let marks = tail.windows(5).enumerate();
    let mut marks = marks.filter(|(_, part)| *part == b"%%EOF");
    marks.any(|(at, _)| {
        let before = tail[..at].trim_ascii_end();
        let digits = before.iter().rev();
        let digits = digits.take_while(|byte| byte.is_ascii_digit()).count();
        let before = before[..before.len() - digits].trim_ascii_end();
        digits > 0 && before.ends_with(b"startxref")
    })
}

/// A PDF file for the web has an end in front of its other pages too, and says at its start
/// how long it is. All others give 0.
fn length_of_pdf(start: &[u8]) -> u64 {
    let after = |bytes: &[u8], word: &[u8]| {
        let place = bytes.windows(word.len()).position(|part| part == word)?;
        Some(bytes[place + word.len()..].to_vec())
    };
    let length = after(start, b"/Linearized").and_then(|rest| after(&rest, b"/L "));
    let digits = length
        .unwrap_or_default()
        .into_iter()
        .map(|byte| byte.wrapping_sub(b'0'));
    let digits = digits.take_while(|digit| *digit < 10);
    digits.fold(0, |sum: u64, digit| {
        sum.saturating_mul(10).saturating_add(digit.into())
    })
}

const JPEG_END: [u8; 2] = [0xff, 0xd9];
/// The start of the pixels.
const JPEG_SCAN: u8 = 0xda;

/// The end of a small picture in one of the first parts comes before the pixels.
fn is_end_of_jpeg(tail: &[u8]) -> bool {
    let last = |sign| tail.windows(2).rposition(|pair| pair == [0xff, sign]);
    last(JPEG_END[1]).is_some_and(|end| last(JPEG_SCAN).is_none_or(|scan| scan < end))
}

/// A number with 2, 4 or 8 bytes.
fn whole(bytes: &[u8], is_little: bool) -> u64 {
    let add = |sum: u64, byte: &u8| sum << 8 | u64::from(*byte);
    match is_little {
        true => bytes.iter().rev().fold(0, add),
        false => bytes.iter().fold(0, add),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use depaper_test_documents::office;
    use image::{ImageFormat, RgbImage};

    use super::*;

    fn lacks(content: &[u8]) -> bool {
        lacks_end(&mut Cursor::new(content)).unwrap()
    }

    /// Noise, so that the files are longer than the part that is read first.
    fn picture(format: ImageFormat) -> Vec<u8> {
        let mut state = 1_u32;
        let picture = RgbImage::from_fn(160, 120, |_, _| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let [red, green, blue, _] = state.to_be_bytes();
            [red, green, blue].into()
        });
        let mut file = Cursor::new(Vec::new());
        picture.write_to(&mut file, format).unwrap();
        file.into_inner()
    }

    /// A TIFF file with its list in front of the pixels, as many scanners write it.
    fn tiff(is_little: bool, strips: &[&[u8]]) -> Vec<u8> {
        let bytes = |number: u32, count: usize| match is_little {
            true => number.to_le_bytes()[..count].to_vec(),
            false => number.to_be_bytes()[4 - count..].to_vec(),
        };
        let count = u32::try_from(strips.len()).unwrap();
        let lists = 8 + 2 + 2 * 12 + 4;
        let mut place = lists + 8 * count;
        let mut file = [
            if is_little { b"II" } else { b"MM" },
            &*bytes(42, 2),
            &bytes(8, 4),
        ]
        .concat();
        file.extend(bytes(2, 2));
        for (row, tag) in [(0, 273), (1, 279)] {
            file.extend([bytes(tag, 2), bytes(4, 2), bytes(count, 4)].concat());
            file.extend(bytes(lists + row * 4 * count, 4));
        }
        file.extend(bytes(0, 4));
        for strip in strips {
            file.extend(bytes(place, 4));
            place += u32::try_from(strip.len()).unwrap();
        }
        for strip in strips {
            file.extend(bytes(u32::try_from(strip.len()).unwrap(), 4));
        }
        file.extend(strips.concat());
        file
    }

    /// The place of the list is the last thing that this program writes.
    fn closed_tiff() -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        let mut encoder = tiff::encoder::TiffEncoder::new(&mut file).unwrap();
        let pixels: Vec<u8> = (0..=u8::MAX).cycle().take(100 * 100).collect();
        let gray = encoder.write_image::<tiff::encoder::colortype::Gray8>(100, 100, &pixels);
        gray.unwrap();
        file.into_inner()
    }

    #[test]
    fn each_part_of_a_file_lacks_its_end() {
        let strip = [7; 9000];
        let packed = office::pack(&office::docx().parts);
        let (first, last) = (b"%PDF-1.7\n".as_slice(), b"startxref\n0\n%%EOF\n");
        let pdf = [first, &strip, last].concat();
        let for_web = b"%PDF-1.7\n1 0 obj\n<</Linearized 1/L 9073/H[1 2]>>\n%%EOF\n".as_slice();
        let for_web = [for_web, &strip, last].concat();
        assert_eq!(for_web.len(), 9073);
        for (name, file) in [
            ("pdf", pdf),
            ("pdf for the web", for_web),
            ("office file", packed),
            ("png", picture(ImageFormat::Png)),
            ("jpeg", picture(ImageFormat::Jpeg)),
            ("gif", picture(ImageFormat::Gif)),
            ("bmp", picture(ImageFormat::Bmp)),
            ("webp", picture(ImageFormat::WebP)),
            ("tiff", tiff(true, &[&strip, &strip])),
            ("tiff of a Mac", tiff(false, &[&strip, &strip])),
            ("tiff with its list at the end", closed_tiff()),
        ] {
            assert!(!lacks(&file), "{name}");
            for part in 1..20 {
                let part = &file[..file.len() * part / 20];
                assert!(lacks(part), "{} bytes of {name}", part.len());
            }
            assert!(lacks(&file[..file.len() - 9]), "{name}");
            // Bytes without a meaning at the end are usual.
            let longer = [&*file, &[0; 40]].concat();
            assert!(!lacks(&longer), "{name}");
        }
    }

    /// Some programs write the table for the letters of a font without compression.
    #[test]
    fn the_end_of_a_font_is_not_the_end_of_a_pdf() {
        let greek = depaper_test_documents::create("named-greek.pdf").unwrap();
        let file = greek.content;
        assert!(!lacks(&file));
        let marks = file.windows(5).enumerate();
        let marks = marks.filter(|(_, part)| *part == b"%%EOF");
        let marks: Vec<_> = marks.map(|(at, _)| at).collect();
        assert!(marks.len() > 1, "{marks:?}");
        for at in &marks[..marks.len() - 1] {
            assert!(lacks(&file[..at + 100]), "{at}");
        }
        assert!(lacks(&file[..file.len() - 12]));
    }

    /// A scan with several pages can stop between two of them.
    #[test]
    fn each_page_of_a_tiff_file_has_its_end() {
        let strip = [7; 9000];
        let mut file = tiff(true, &[&strip]);
        // The place of the second list, behind the only one of the first page.
        let second = u32::try_from(file.len()).unwrap();
        file[34..38].copy_from_slice(&second.to_le_bytes());
        let place = second + 18;
        let list = [
            &1_u16.to_le_bytes()[..],
            &[273_u16, 4].map(u16::to_le_bytes).concat(),
            &[1, place, 0].map(u32::to_le_bytes).concat(),
        ];
        let first = file.len();
        file.extend(list.concat());
        assert_eq!(file.len(), usize::try_from(place).unwrap());
        assert!(!lacks(&file));
        for part in [first, first + 1, first + 12, first / 2] {
            assert!(lacks(&file[..part]), "{part}");
        }
        // A color profile with 500 bytes behind everything else, in place of the strips.
        let mut file = tiff(true, &[&strip]);
        let end = u32::try_from(file.len()).unwrap();
        file[10..14].copy_from_slice(&[34675_u16, 7].map(u16::to_le_bytes).concat());
        file[14..22].copy_from_slice(&[500, end].map(u32::to_le_bytes).concat());
        file.extend([7; 500]);
        assert!(!lacks(&file) && lacks(&file[..file.len() - 1]));
    }

    #[test]
    fn a_phone_writes_a_film_behind_the_picture() {
        let picture = picture(ImageFormat::Jpeg);
        let content = [7; 9000];
        let length = u32::try_from(content.len() + 8).unwrap().to_be_bytes();
        let kind = b"\0\0\0\x10ftypmp42\0\0\0\0";
        let film = [&kind[..], &length, b"mdat", &content].concat();
        // A HEIC picture has the same boxes.
        assert!(!lacks(&film) && lacks(&film[..film.len() - 10]));
        let photo = [&*picture, &film].concat();
        assert!(!lacks(&photo));
        assert!(lacks(&photo[..photo.len() - 10]));
        assert!(lacks(&photo[..picture.len() - 10]));
        let of_samsung = [&*picture, &content, b"SEFT"].concat();
        assert!(!lacks(&of_samsung));
        // Nobody knows what this is, or whether more of it comes.
        assert!(lacks(&[&*picture, &content].concat()));
        // The small picture in the first part has an end of its own.
        let small = [
            b"\xff\xe1\x00\x08".as_slice(),
            b"\xff\xd8\xff\xd9..",
            &picture[2..],
        ]
        .concat();
        let with_small = [b"\xff\xd8", &*small].concat();
        assert!(!lacks(&with_small));
        for part in [with_small.len() / 2, 1000, 3000] {
            assert!(lacks(&with_small[..part]), "{part}");
        }
    }

    /// Each of these files would need millions of reads.
    #[test]
    fn a_file_cannot_hold_up_the_look() {
        let marks = [b"\xff\xd8".as_slice(), &[0xff; 200_000]].concat();
        let empty_parts = [b"\xff\xd8".as_slice(), &b"\xff\xe1\x00\x02".repeat(50_000)].concat();
        // The second list is the first one again.
        let mut circle = tiff(true, &[&[7; 9000]]);
        circle[34..38].copy_from_slice(&8_u32.to_le_bytes());
        for (name, file) in [
            ("marks", marks),
            ("empty parts", empty_parts),
            ("circle", circle),
        ] {
            let mut file = Counted(Cursor::new(file), 0);
            assert!(!lacks_end(&mut file).unwrap(), "{name}");
            assert!(file.1 <= u64::from(MOST_READS) * 2, "{name}: {}", file.1);
        }
    }

    /// Counts how often somebody goes to another place.
    struct Counted<F>(F, u64);

    impl<F: Read> Read for Counted<F> {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            self.0.read(bytes)
        }
    }

    impl<F: Seek> Seek for Counted<F> {
        fn seek(&mut self, place: SeekFrom) -> io::Result<u64> {
            self.1 += 1;
            self.0.seek(place)
        }
    }

    #[test]
    fn a_file_without_a_known_end_is_never_a_reason_to_wait() {
        for content in [&b""[..], b"%", b"A letter", b"PK", b"RIFF", b"BM"] {
            assert!(!lacks(content), "{content:?}");
        }
        assert!(lacks(b"II*\0"));
    }
}
