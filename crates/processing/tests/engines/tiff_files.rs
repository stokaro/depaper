//! TIFF files of kinds that are easy to read wrong, and damaged pictures. Each one goes
//! through an import: the page has the right pixels, or the import says what is wrong.

use std::io::Write;

use depaper_processing::{Error, FileError, Missing, Names, Processed, Result, Stop};
use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::RgbImage;

use crate::common::*;

const WIDE: u32 = 64;
const HIGH: u32 = 40;

/// A TIFF file with one page. An entry has the numbers of a tag, with 16 bits each, or 32
/// for the places and lengths of the strips.
fn tiff(entries: &[(u16, &[u32])], strips: &[&[u8]]) -> Vec<u8> {
    let mut file = b"II*\0\0\0\0\0".to_vec();
    let mut places = Vec::new();
    for strip in strips {
        places.push(file.len() as u32);
        file.extend(*strip);
    }
    let lengths: Vec<_> = strips.iter().map(|strip| strip.len() as u32).collect();
    let mut entries = entries.to_vec();
    entries.extend([
        (256, &[WIDE][..]),
        (257, &[HIGH]),
        (273, &places),
        (279, &lengths),
    ]);
    entries.sort_unstable_by_key(|(tag, _)| *tag);
    let list = file.len() as u32;
    file[4..8].copy_from_slice(&list.to_le_bytes());
    file.extend((entries.len() as u16).to_le_bytes());
    let mut more = Vec::new();
    let behind = list + 2 + 12 * entries.len() as u32 + 4;
    for (tag, numbers) in entries {
        let is_long = matches!(tag, 273 | 279);
        let mut data = Vec::new();
        for number in numbers {
            let bytes = number.to_le_bytes();
            data.extend(&bytes[..if is_long { 4 } else { 2 }]);
        }
        file.extend(tag.to_le_bytes());
        file.extend(if is_long { [4, 0] } else { [3, 0] });
        file.extend((numbers.len() as u32).to_le_bytes());
        if data.len() > 4 {
            file.extend((behind + more.len() as u32).to_le_bytes());
            more.extend(data);
        } else {
            data.resize(4, 0);
            file.extend(data);
        }
    }
    file.extend([0; 4]);
    file.extend(more);
    file
}

/// The import of a file, with the picture that its archive file has.
fn import(name: &str, content: &[u8]) -> Result<(Processed, Option<RgbImage>)> {
    let file = folder(&format!("tiff-{name}")).join(name);
    std::fs::write(&file, content).unwrap();
    let settings = settings(|settings| {
        always(settings);
        settings.image_dpi = Some(100);
    });
    let processed = PROCESSING.process(&file, source(name), &settings, &Stop::default())?;
    let page = processed.archive.as_deref().map(|archive| {
        // The picture as it is stored, because a page is drawn with soft edges.
        let stored = folder(&format!("tiff-{name}-stored"));
        let to = stored.join("page");
        let paths = [archive, &to].map(|path| path.to_str().unwrap());
        run("pdfimages", &["-png", paths[0], paths[1]]);
        assert_eq!(std::fs::read_dir(&stored).unwrap().count(), 1, "{name}");
        let page = image::open(stored.join("page-000.png")).unwrap();
        page.into_rgb8()
    });
    Ok((processed, page))
}

/// Squares in four colors, so that the page shows a wrong pixel.
fn color(x: u32, y: u32) -> [u8; 3] {
    [[200, 30, 10], [0, 90, 220], [250, 240, 0], [20, 160, 60]][((x / 8 + y / 8) % 4) as usize]
}

fn assert_colors(name: &str, content: &[u8]) {
    let (processed, page) = import(name, content).unwrap();
    assert_eq!(processed.missing, [], "{name}");
    let page = page.unwrap();
    assert_eq!(page.dimensions(), (WIDE, HIGH), "{name}");
    for (x, y, pixel) in page.enumerate_pixels() {
        let is_near = pixel.0.iter().zip(color(x, y)).all(|(a, b)| *a == b);
        assert!(is_near, "{name}: {pixel:?} at {x}, {y}");
    }
}

fn parts_of_first_page() -> [Missing; 1] {
    let names = vec!["1".into()];
    [Missing::PartsOfPictures(Names { count: 1, names })]
}

/// Lines of a fax with marks between them, all black from 8 to 16 pixels. Line 20 has only
/// these bits.
fn fax(spoiled: &str) -> Vec<u8> {
    let mut bits = String::new();
    for line in 0..HIGH {
        bits += "000000000001";
        // 8 white, 8 black and 48 white pixels.
        bits += if line == 20 {
            spoiled
        } else {
            "1001100010100001011"
        };
    }
    while !bits.len().is_multiple_of(8) {
        bits.push('0');
    }
    let bytes = bits.as_bytes().chunks(8);
    let byte = |bits: &[u8]| u8::from_str_radix(str::from_utf8(bits).unwrap(), 2).unwrap();
    bytes.map(byte).collect()
}

#[test]
fn a_fax_with_a_spoiled_line_keeps_all_others() {
    // A line that ends after 8 white pixels, and one without a pixel.
    for (name, spoiled) in [("short.tif", "10011"), ("empty.tif", "")] {
        let strip = fax(spoiled);
        let content = tiff(&[(259, &[3]), (262, &[0]), (278, &[HIGH])], &[&strip]);
        let (processed, page) = import(name, &content).unwrap();
        assert_eq!(processed.missing, parts_of_first_page(), "{name}");
        let report = processed.report.to_string();
        assert!(report.contains("damaged lines"), "{name}: {report}");
        for (x, y, pixel) in page.unwrap().enumerate_pixels() {
            let wanted = if (8..16).contains(&x) { 0 } else { 255 };
            assert_eq!(pixel.0, [wanted; 3], "{name}: {x}, {y}");
        }
    }
}

#[test]
fn a_palette_with_small_values_is_not_black() {
    let all = [(0, 0), (8, 0), (16, 0), (24, 0)].map(|(x, y)| color(x, y));
    let palette: Vec<_> = (0..3)
        .flat_map(|channel| all.map(|color| u32::from(color[channel])))
        .collect();
    let mut strip = Vec::new();
    for y in 0..HIGH {
        for square in (0..WIDE / 8).step_by(2) {
            let [left, right] = [square, square + 1].map(|x| (x + y / 8) % 4);
            // Eight pixels with two bits each.
            strip.extend([left, left, right, right].map(|index| (index * 0b01010101) as u8));
        }
    }
    let entries: [(u16, &[u32]); 4] = [(258, &[2]), (262, &[3]), (278, &[HIGH]), (320, &palette)];
    assert_colors("palette.tif", &tiff(&entries, &[&strip]));
}

#[test]
fn differences_count_from_the_same_value_of_the_pixel_before() {
    let mut rows = Vec::new();
    for y in 0..HIGH {
        let mut before = [0_u8; 4];
        for x in 0..WIDE {
            let [red, green, blue] = color(x, y);
            // The last value has no meaning.
            let pixel = [red, green, blue, 77];
            rows.extend((0..4).map(|index| pixel[index].wrapping_sub(before[index])));
            before = pixel;
        }
    }
    let mut packer = ZlibEncoder::new(Vec::new(), Compression::default());
    packer.write_all(&rows).unwrap();
    let strip = packer.finish().unwrap();
    let entries: [(u16, &[u32]); 7] = [
        (258, &[8; 4]),
        (259, &[8]),
        (262, &[2]),
        (277, &[4]),
        (278, &[HIGH]),
        (317, &[2]),
        (338, &[0]),
    ];
    assert_colors("differences.tif", &tiff(&entries, &[&strip]));
}

/// LZW as it was before TIFF 6.0, with the lowest bit first. All codes have 9 bits here,
/// because the table begins again before it grows.
fn old_lzw(data: &[u8]) -> Vec<u8> {
    let mut codes = Vec::new();
    for part in data.chunks(200) {
        codes.push(256);
        codes.extend(part.iter().map(|byte| u32::from(*byte)));
    }
    codes.push(257);
    let mut packed = vec![0; (codes.len() * 9).div_ceil(8) + 1];
    for (index, code) in codes.iter().enumerate() {
        for bit in 0..9 {
            let place = index * 9 + bit;
            packed[place / 8] |= ((code >> bit & 1) as u8) << (place % 8);
        }
    }
    packed
}

/// The first bytes of a strip say that it has this form. They can stand at any place of the
/// blocks in which the file is read.
#[test]
fn old_lzw_is_read_at_each_place() {
    let half = |rows: std::ops::Range<u32>| {
        let pixels = rows.flat_map(|y| (0..WIDE).flat_map(move |x| color(x, y)));
        old_lzw(&pixels.collect::<Vec<_>>())
    };
    let (upper, lower) = (half(0..HIGH / 2), half(HIGH / 2..HIGH));
    let entries: [(u16, &[u32]); 5] = [
        (258, &[8; 3]),
        (259, &[5]),
        (262, &[2]),
        (277, &[3]),
        (278, &[HIGH / 2]),
    ];
    for length in [128 * 1024 - 9, 128 * 1024 - 8, 128 * 1024] {
        // The first strip has other bytes behind its end.
        let mut upper = upper.clone();
        upper.resize(length, 0);
        assert_colors(
            &format!("old-{length}.tif"),
            &tiff(&entries, &[&upper, &lower]),
        );
    }
}

/// The two colors have one value for four pixels, and each is stored alone. The file does
/// not say so, because this is the usual form.
#[test]
fn colors_with_fewer_pixels_that_are_stored_alone_are_refused() {
    let entries: [(u16, &[u32]); 5] = [
        (258, &[8; 3]),
        (262, &[6]),
        (277, &[3]),
        (278, &[HIGH]),
        (284, &[2]),
    ];
    let light = vec![100; (WIDE * HIGH) as usize];
    let shade = vec![90; (WIDE * HIGH / 4) as usize];
    let error = import("parts.tif", &tiff(&entries, &[&light, &shade, &shade])).unwrap_err();
    let is_known = matches!(error, Error::File(FileError::PictureNotSupported { .. }));
    assert!(is_known, "{error}");
}

/// A scan whose end got lost on a full disk is imported, and the import says so.
#[test]
fn a_cut_picture_is_imported_with_a_note() {
    let page = sample("page.png");
    let content = std::fs::read(&page.file).unwrap();
    let file = folder("cut").join("cut.png");
    std::fs::write(&file, &content[..content.len() * 6 / 10]).unwrap();
    let settings = settings(always);
    let picture = depaper_processing::Source::Picture;
    let processed = PROCESSING
        .process(&file, picture, &settings, &Stop::default())
        .unwrap();
    assert_eq!(processed.missing, parts_of_first_page());
    assert!(processed.archive.is_some());
    let share = found(words(&page.facts), &processed.text);
    assert!((0.2..0.9).contains(&share), "{share}");
    // Nothing useful is left of this one.
    std::fs::write(&file, &content[..content.len() / 30]).unwrap();
    let error = PROCESSING.process(&file, picture, &settings, &Stop::default());
    let error = error.unwrap_err();
    assert!(
        matches!(error, Error::File(FileError::Damaged { .. })),
        "{error}"
    );
}
