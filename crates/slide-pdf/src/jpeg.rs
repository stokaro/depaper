//! JPEG files that can go into a PDF file as they are.
//!
//! Written from the standard of the format, ITU-T T.81.

/// The parts of a file that a reader needs for the picture. All others stay out: a
/// photo can say where it was taken, and have a small picture of what somebody cut
/// away later.
///
/// Nothing if a reader of PDF files and DeckCraft could show other colors, or if
/// the file ends too early.
pub fn picture_only(file: &[u8]) -> Option<Vec<u8>> {
    let mut rest = file.strip_prefix(&[0xff, 0xd8])?;
    let mut out = vec![0xff, 0xd8];
    let (mut components, mut transform) = (Vec::new(), None);
    loop {
        let (marker, after) = marker(rest)?;
        rest = after;
        if marker == 0xd9 {
            out.extend([0xff, 0xd9]);
            break;
        }
        let length = usize::from(u16::from_be_bytes(*rest.first_chunk()?));
        let (part, after) = rest.split_at_checked(length)?;
        let content = part.get(2..)?;
        rest = after;
        match marker {
            0xc0..=0xc2 if components.is_empty() => components = frame(content)?,
            0xee if content.starts_with(b"Adobe") => transform = Some(*content.get(11)?),
            // The tables, the scans, and the distance between two starts.
            0xc4 | 0xda | 0xdb | 0xdd => {}
            0xe0..=0xef | 0xfe => continue,
            _ => return None,
        }
        out.extend([0xff, marker]);
        out.extend(part);
        if marker == 0xda {
            let end = end_of_scan(rest)?;
            out.extend(&rest[..end]);
            rest = &rest[end..];
        }
    }
    let has_usual_colors = match components[..] {
        [_] => true,
        [b'R', b'G', b'B'] => false,
        // A file without this mark has the usual colors too.
        [_, _, _] => matches!(transform, None | Some(1)),
        _ => false,
    };
    out.shrink_to_fit();
    has_usual_colors.then_some(out)
}

/// The sum of the table that the standard gives as an example for the brightness.
const USUAL_TABLE: u32 = 3_688;

/// The quality as most programs count it, from 1 to 100: how much smaller or larger the
/// numbers in the table for the brightness are than those of the standard.
pub fn quality(file: &[u8]) -> Option<u8> {
    let mut rest = file.strip_prefix(&[0xff, 0xd8])?;
    let sum = loop {
        let (marker, after) = marker(rest)?;
        let length = usize::from(u16::from_be_bytes(*after.first_chunk()?));
        let (part, after) = after.split_at_checked(length)?;
        rest = after;
        match marker {
            0xdb => {
                if let Some(sum) = brightness(part.get(2..)?) {
                    break sum;
                }
            }
            // The tables are in front of the picture.
            0xda | 0xd9 => return None,
            _ => {}
        }
    };
    let share = 100.0 * f64::from(sum) / f64::from(USUAL_TABLE);
    let quality = if share <= 100.0 {
        100.0 - share / 2.0
    } else {
        5_000.0 / share
    };
    Some(quality.ceil().clamp(1.0, 100.0) as u8)
}

/// The sum of the first table.
fn brightness(mut tables: &[u8]) -> Option<u32> {
    loop {
        let (kind, rest) = tables.split_first()?;
        let bytes = if kind >> 4 == 0 { 1 } else { 2 };
        let (table, rest) = rest.split_at_checked(64 * bytes)?;
        if kind & 0x0f == 0 {
            let numbers = table.chunks_exact(bytes);
            let number = |it: &[u8]| it.iter().fold(0, |sum, byte| 256 * sum + u32::from(*byte));
            return Some(numbers.map(number).sum());
        }
        tables = rest;
    }
}

fn marker(rest: &[u8]) -> Option<(u8, &[u8])> {
    let rest = rest.strip_prefix(&[0xff])?;
    let start = rest.iter().position(|byte| *byte != 0xff)?;
    Some((rest[start], &rest[start + 1..]))
}

/// The names of the colors of a frame with 8 bits for each.
fn frame(content: &[u8]) -> Option<Vec<u8>> {
    let [8, _, _, _, _, count, colors @ ..] = content else {
        return None;
    };
    let (colors, _) = colors.as_chunks::<3>();
    let names = colors.iter().map(|[name, _, _]| *name).collect::<Vec<_>>();
    (!names.is_empty() && names.len() == usize::from(*count)).then_some(names)
}

/// Where the next marker is. A zero after 0xff is a part of the scan, and so are
/// the marks from which a reader can start again.
fn end_of_scan(rest: &[u8]) -> Option<usize> {
    let mut from = 0;
    loop {
        let at = from + rest.get(from..)?.iter().position(|byte| *byte == 0xff)?;
        match rest.get(at + 1)? {
            0x00 | 0xd0..=0xd7 => from = at + 2,
            0xff => from = at + 1,
            _ => return Some(at),
        }
    }
}

#[cfg(test)]
mod tests {
    use image::codecs::jpeg::JpegEncoder;
    use image::{GrayImage, RgbImage};

    use super::*;

    fn photo() -> Vec<u8> {
        let photo = RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8 * 6, y as u8 * 8, 90]));
        let mut file = Vec::new();
        let encoder = JpegEncoder::new_with_quality(&mut file, 90);
        photo.write_with_encoder(encoder).unwrap();
        file
    }

    fn part(marker: u8, content: &[u8]) -> Vec<u8> {
        let length = (content.len() as u16 + 2).to_be_bytes();
        [&[0xff, marker][..], &length, content].concat()
    }

    /// The file with more parts at its start.
    fn with(parts: &[u8]) -> Vec<u8> {
        let photo = photo();
        [&photo[..2], parts, &photo[2..]].concat()
    }

    #[test]
    fn only_the_picture_is_left() {
        let clean = picture_only(&photo()).unwrap();
        let mut full = with(
            &[
                part(0xe1, b"Exif\0\0where somebody lives"),
                part(0xe2, b"ICC_PROFILE\0"),
                part(0xfe, b"a comment"),
            ]
            .concat(),
        );
        full.extend(b"a film behind the photo");
        assert_eq!(picture_only(&full).unwrap(), clean);
        let read = |file: &[u8]| image::load_from_memory(file).unwrap().to_rgb8();
        assert_eq!(read(&clean), read(&photo()));
    }

    #[test]
    fn the_quality_is_that_of_the_program() {
        let points = RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8 * 6, y as u8 * 8, 90]));
        for wanted in [20, 50, 75, 85, 90, 95, 100] {
            let mut file = Vec::new();
            let encoder = JpegEncoder::new_with_quality(&mut file, wanted);
            points.write_with_encoder(encoder).unwrap();
            let seen = quality(&file).unwrap();
            assert!(seen.abs_diff(wanted) <= 1, "{seen} and not {wanted}");
        }
        assert_eq!(quality(b"\xff\xd8\xff\xd9"), None);
        // The table can have two bytes for each number, and stand behind another one.
        let long: Vec<u8> = [0, 32].repeat(64);
        let tables = part(0xdb, &[&[1][..], &[9; 64], &[0x10], &long].concat());
        assert_eq!(quality(&with(&tables)), Some(73));
    }

    #[test]
    fn a_photo_with_one_color_is_one_too() {
        let mut file = Vec::new();
        let encoder = JpegEncoder::new_with_quality(&mut file, 90);
        GrayImage::new(9, 9).write_with_encoder(encoder).unwrap();
        assert!(picture_only(&file).is_some());
    }

    #[test]
    fn other_colors_are_not_for_every_reader() {
        let adobe = |transform| part(0xee, &[&b"Adobe\0\x64\0\0\0\0"[..], &[transform]].concat());
        assert!(picture_only(&with(&adobe(1))).is_some());
        assert_eq!(picture_only(&with(&adobe(0))), None);
        assert_eq!(picture_only(&with(&adobe(2))), None);
    }

    #[test]
    fn a_broken_file_is_no_photo() {
        let photo = photo();
        for end in 0..photo.len() {
            assert_eq!(picture_only(&photo[..end]), None, "{end}");
        }
        // Whatever a changed byte does, it ends.
        for at in 0..photo.len() {
            for value in [0, 1, 0xd9, 0xff] {
                let mut photo = photo.clone();
                photo[at] = value;
                picture_only(&photo);
                quality(&photo);
            }
        }
    }
}
