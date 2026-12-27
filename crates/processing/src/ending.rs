//! Whether a file has its end. A scanner can make a pause while it writes, and the first
//! half of a PDF file or of a picture can look like a document.
//!
//! This only looks for the end, and reads as little as it can. The import finds out whether
//! the rest is right. A good file with something unusual behind it can seem to have no end,
//! so the answer is a reason to wait, and never one to refuse a file.

use std::io::{self, ErrorKind, Read, Seek, SeekFrom};

/// Some programs write a few more bytes behind the end.
const TAIL: u64 = 4096;

/// A list of the pictures in a TIFF file that leads back to its start has an end here.
const MOST_PICTURES: usize = 10_000;

/// A longer list of places in a TIFF file is damage, and nobody needs it in memory.
const LONGEST_LIST: u64 = 16 << 20;

/// The kinds that nobody can mistake for a whole file when their end is missing are not
/// here: an import refuses half an office file.
pub fn lacks_end(file: &mut (impl Read + Seek)) -> io::Result<bool> {
    let size = file.seek(SeekFrom::End(0))?;
    let head = part(file, 0, 16)?;
    let tail = part(file, size.saturating_sub(TAIL), TAIL)?;
    let number = |at: usize| head.get(at..at + 4).map_or(0, |bytes| whole(bytes, true));
    let is_webp = head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP".as_slice());
    Ok(match &*head {
        [b'%', b'P', b'D', b'F', ..] => {
            !has(&tail, b"%%EOF") || length_of_pdf(&part(file, 0, TAIL)?) > size
        }
        [0x89, b'P', b'N', b'G', ..] => !has(&tail, b"IEND"),
        [0xff, 0xd8, ..] => !is_end_of_jpeg(&tail) && jpeg_lacks_end(file, size)?,
        [b'G', b'I', b'F', b'8', ..] => tail.iter().rfind(|byte| **byte != 0) != Some(&b';'),
        [b'B', b'M', ..] => number(2) > size,
        [b'I', b'I', 42 | 43, 0, ..] | [b'M', b'M', 0, 42 | 43, ..] => {
            match tiff_lacks_end(file, size) {
                Err(error) if error.kind() == ErrorKind::UnexpectedEof => true,
                answer => answer?,
            }
        }
        _ => is_webp && number(4) + 8 > size,
    })
}

fn has(bytes: &[u8], word: &[u8]) -> bool {
    bytes.windows(word.len()).any(|part| part == word)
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

/// The bytes from this place on, or fewer if the file is shorter.
fn part(file: &mut (impl Read + Seek), from: u64, length: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(from))?;
    file.take(length).read_to_end(&mut bytes)?;
    Ok(bytes)
}

const JPEG_END: [u8; 2] = [0xff, 0xd9];
/// The start of the pixels.
const JPEG_SCAN: u8 = 0xda;

/// The end of a small picture in one of the first parts comes before the pixels.
fn is_end_of_jpeg(tail: &[u8]) -> bool {
    let last = |sign| tail.windows(2).rposition(|pair| pair == [0xff, sign]);
    last(JPEG_END[1]).is_some_and(|end| last(JPEG_SCAN).is_none_or(|scan| scan < end))
}

/// A phone can write a short film behind the picture. So the end of the picture counts if a
/// whole film is behind it, or the mark of a Samsung phone at the end of the file.
fn jpeg_lacks_end(file: &mut (impl Read + Seek), size: u64) -> io::Result<bool> {
    // A small picture in one of the first parts has an end of its own.
    let mut at = 2;
    loop {
        match *part(file, at, 4)? {
            [0xff, JPEG_SCAN, ..] => break,
            [0xff, 0xff, ..] => at += 1,
            [0xff, _, high, low] => at += 2 + u64::from(u16::from_be_bytes([high, low])),
            _ => return Ok(true),
        }
    }
    let mut last = 0;
    loop {
        let bytes = part(file, at, 1 << 16)?;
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
    let is_of_samsung = part(file, size.saturating_sub(4), 4)? == b"SEFT";
    Ok(!is_of_samsung && film_lacks_end(file, at, size)?)
}

/// Whether anything else than whole boxes of a film is there from this place on.
fn film_lacks_end(file: &mut (impl Read + Seek), from: u64, size: u64) -> io::Result<bool> {
    let mut at = from;
    while at < size {
        let head = part(file, at, 16)?;
        let is_film = head
            .get(4..8)
            .is_some_and(|name| at > from || name == b"ftyp");
        let length = match (head.get(..4), head.get(8..16)) {
            (Some([0, 0, 0, 0]), _) => size - at,
            (Some([0, 0, 0, 1]), Some(long)) => whole(long, false),
            (Some(short), _) => whole(short, false),
            _ => 0,
        };
        if !is_film || length < 8 {
            return Ok(true);
        }
        at = at.saturating_add(length);
    }
    Ok(at != size)
}

/// A number with 2, 4 or 8 bytes.
fn whole(bytes: &[u8], is_little: bool) -> u64 {
    let add = |sum: u64, byte: &u8| sum << 8 | u64::from(*byte);
    match is_little {
        true => bytes.iter().rev().fold(0, add),
        false => bytes.iter().fold(0, add),
    }
}

/// Whether a part of the file is behind its end. An error with `UnexpectedEof` says the
/// same.
///
/// A program that adds one picture after the other makes a whole file with each of them, so
/// nobody can see here that more pictures follow.
fn tiff_lacks_end(file: &mut (impl Read + Seek), size: u64) -> io::Result<bool> {
    let head = exact(file, 0, 16)?;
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
    for _ in 0..MOST_PICTURES {
        let entries = number(&exact(file, at, count)?);
        let list = exact(file, at + count, entries.saturating_mul(entry))?;
        let (mut places, mut sizes) = (Vec::new(), Vec::new());
        for row in list.chunks_exact(usize::try_from(entry).unwrap_or(usize::MAX)) {
            let wanted = match number(&row[..2]) {
                // Strips, tiles, and an old form of JPEG.
                273 | 324 | 513 => &mut places,
                279 | 325 | 514 => &mut sizes,
                _ => continue,
            };
            let width = match number(&row[2..4]) {
                3 => 2,
                4 => 4,
                16 => 8,
                _ => continue,
            };
            let (values, of_row) = row[4..].split_at(usize::try_from(word).unwrap_or(4));
            let length = number(values).saturating_mul(width);
            let values = match length <= word {
                true => of_row[..usize::try_from(length).unwrap_or(0)].to_vec(),
                false => exact(file, number(of_row), length)?,
            };
            let width = usize::try_from(width).unwrap_or(1);
            wanted.extend(values.chunks_exact(width).map(number));
        }
        sizes.resize(places.len(), 0);
        let mut parts = places.iter().zip(&sizes);
        if parts.any(|(place, length)| place.saturating_add(*length) > size) {
            return Ok(true);
        }
        let next = at + count + entries.saturating_mul(entry);
        at = number(&exact(file, next, word)?);
        if at == 0 {
            return Ok(false);
        }
    }
    Ok(false)
}

/// The bytes from this place on. It is an error if some are missing.
fn exact(file: &mut (impl Read + Seek), from: u64, length: u64) -> io::Result<Vec<u8>> {
    let bytes = part(file, from, length.min(LONGEST_LIST))?;
    match bytes.len() as u64 == length {
        true => Ok(bytes),
        false => Err(ErrorKind::UnexpectedEof.into()),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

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
        let (first, last) = (b"%PDF-1.7\n".as_slice(), b"startxref\n0\n%%EOF\n");
        let pdf = [first, &strip, last].concat();
        let for_web = b"%PDF-1.7\n1 0 obj\n<</Linearized 1/L 9073/H[1 2]>>\n%%EOF\n".as_slice();
        let for_web = [for_web, &strip, last].concat();
        assert_eq!(for_web.len(), 9073);
        for (name, file) in [
            ("pdf", pdf),
            ("pdf for the web", for_web),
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
    }

    #[test]
    fn a_phone_writes_a_film_behind_the_picture() {
        let picture = picture(ImageFormat::Jpeg);
        let content = [7; 9000];
        let length = u32::try_from(content.len() + 8).unwrap().to_be_bytes();
        let kind = b"\0\0\0\x10ftypmp42\0\0\0\0";
        let film = [&kind[..], &length, b"mdat", &content].concat();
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

    #[test]
    fn a_file_without_a_known_end_is_never_a_reason_to_wait() {
        for content in [
            &b""[..],
            b"%",
            b"A letter",
            b"PK\x03\x04half",
            b"RIFF",
            b"BM",
        ] {
            assert!(!lacks(content), "{content:?}");
        }
        assert!(lacks(b"II*\0"));
    }
}
