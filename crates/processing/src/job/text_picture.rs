//! A picture of the beginning of a text file.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use ab_glyph::{Font, FontArc, FontVec, GlyphId, PxScale, PxScaleFont, ScaleFont, point};
use image::{GrayImage, Luma};

use super::free_fonts::FreeFonts;
use super::geometry::POINTS_PER_INCH;
use super::picture::{Picture, Pixels};
use crate::error::{Error, FileError, Result, SettingsError};
use crate::plain_text;
use crate::processing::cannot_read;

/// The size of the page in pixels.
const PAGE: (u32, u32) = (500, 700);
const MARGIN: f32 = 5.0;
const FONT_SIZE: f32 = 20.0;
/// How many letters of a file can be on the page.
const MOST_LETTERS: usize = 100_000;
/// Nobody needs a preview of a larger file, for example of a data export.
const LARGEST: u64 = 50 << 20;
const TOO_LARGE: &str = "This file is too large for a preview.";
/// Between two stops of a tabulator, in widths of a space.
const TABULATOR: f32 = 8.0;

/// It has Latin, Greek and Cyrillic letters.
pub const BUILT_IN: &[u8] = include_bytes!("../../fonts/LiberationSerif-Regular.ttf");

/// Draws the first lines. `font` is a file in place of the built-in font, and
/// `folders` can have the free fonts for Chinese, Japanese and Korean.
pub fn draw(input: &Path, font: Option<&Path>, folders: &[PathBuf]) -> Result<Picture> {
    let text = beginning(input)?;
    let font = match font {
        Some(font) => FontArc::new(read_font(font)?),
        None => FontArc::try_from_slice(BUILT_IN)
            .map_err(|error| Error::answer("the built-in font", error))?,
    };
    let is_missing = |letter: char| !letter.is_control() && !has(&font, letter);
    let mut fonts = Vec::new();
    // These files are large, and most texts do not need them.
    if text.chars().any(is_missing) {
        let free = FreeFonts::find(folders);
        let asian = free.asian().map(FontArc::try_from_vec);
        fonts.extend(asian.flatten());
    }
    fonts.insert(0, font);
    Ok(Picture {
        pixels: Pixels::Gray(page(&fonts, &text)),
        dpi: POINTS_PER_INCH,
    })
}

fn has(font: &impl Font, letter: char) -> bool {
    font.glyph_id(letter).0 != 0
}

pub fn read_font(path: &Path) -> std::result::Result<FontVec, SettingsError> {
    let wrong = |reason: String| SettingsError::Value {
        name: "PAPERLESS_THUMBNAIL_FONT_NAME".into(),
        reason: format!("cannot use the font {}: {reason}", path.display()),
    };
    let data = std::fs::read(path).map_err(|error| wrong(error.to_string()))?;
    let is_no_font = |_| wrong("it is not a TrueType or OpenType font".into());
    FontVec::try_from_vec(data).map_err(is_no_font)
}

fn beginning(input: &Path) -> Result<String> {
    let unreadable = |error| cannot_read(&error);
    let file = File::open(input).map_err(unreadable)?;
    if file.metadata().map_err(unreadable)?.len() > LARGEST {
        return Ok(TOO_LARGE.into());
    }
    let mut data = Vec::new();
    // No letter has more than four bytes.
    let mut start = file.take(4 * MOST_LETTERS as u64);
    start.read_to_end(&mut data).map_err(unreadable)?;
    if data.is_empty() {
        return Err(FileError::Empty.into());
    }
    let text = plain_text::decode(&data);
    Ok(text.chars().take(MOST_LETTERS).collect())
}

fn scaled(font: &FontArc) -> PxScaleFont<&FontArc> {
    // The library counts from the highest to the lowest point of the letters,
    // and everybody else means the size of the em square.
    let em = font.units_per_em().unwrap_or(font.height_unscaled());
    font.as_scaled(PxScale::from(FONT_SIZE * font.height_unscaled() / em))
}

/// The first font sets the lines, and the others have letters that it lacks.
fn page(fonts: &[FontArc], text: &str) -> GrayImage {
    let fonts: Vec<_> = fonts.iter().map(scaled).collect();
    let usual = &fonts[0];
    let mut page = GrayImage::from_pixel(PAGE.0, PAGE.1, Luma([255]));
    let (right, bottom) = (PAGE.0 as f32, PAGE.1 as f32);
    let mut top = MARGIN;
    for line in text.lines() {
        if top >= bottom {
            break;
        }
        let mut x = MARGIN;
        // The place of the font, and the letter in it.
        let mut before: Option<(usize, GlyphId)> = None;
        for letter in line.chars() {
            if letter == '\t' {
                let stop = TABULATOR * usual.h_advance(usual.glyph_id(' '));
                x = MARGIN + (((x - MARGIN) / stop).floor() + 1.0) * stop;
                before = None;
                continue;
            }
            if letter.is_control() {
                continue;
            }
            let place = fonts.iter().position(|font| has(font.font, letter));
            let place = place.unwrap_or(0);
            let font = &fonts[place];
            let id = font.glyph_id(letter);
            if let Some((_, before)) = before.filter(|(other, _)| *other == place) {
                x += font.kern(before, id);
            }
            if x >= right {
                break;
            }
            let glyph = id.with_scale_and_position(font.scale(), point(x, top + usual.ascent()));
            if let Some(outline) = font.outline_glyph(glyph) {
                let corner = outline.px_bounds().min;
                outline.draw(|across, down, cover| {
                    let (x, y) = (corner.x + across as f32, corner.y + down as f32);
                    if x < 0.0 || y < 0.0 || x >= right || y >= bottom {
                        return;
                    }
                    let Luma([pixel]) = page.get_pixel_mut(x as u32, y as u32);
                    *pixel = pixel.saturating_sub((cover * 255.0) as u8);
                });
            }
            x += font.h_advance(id);
            before = Some((place, id));
        }
        top += usual.height() + usual.line_gap();
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(content: &[u8], font: Option<&Path>) -> Result<GrayImage> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        std::fs::write(&path, content).unwrap();
        match super::draw(&path, font, &[])?.pixels {
            Pixels::Gray(page) => Ok(page),
            Pixels::Rgb(_) => panic!("the page has colors"),
        }
    }

    /// The box around everything that is not white: left, top, right, bottom.
    fn ink(page: &GrayImage) -> Option<(u32, u32, u32, u32)> {
        let dark = page
            .enumerate_pixels()
            .filter(|(.., pixel)| pixel.0[0] < 128);
        dark.fold(None, |found, (x, y, _)| {
            let (left, top, right, bottom) = found.unwrap_or((x, y, x, y));
            Some((left.min(x), top.min(y), right.max(x), bottom.max(y)))
        })
    }

    #[test]
    fn the_page_shows_the_first_lines_with_a_margin() {
        let page = draw("Hamburg\n".as_bytes(), None).unwrap();
        assert_eq!(page.dimensions(), PAGE);
        let (left, top, right, bottom) = ink(&page).unwrap();
        assert!((5..=7).contains(&left), "{left}");
        assert!((5..=12).contains(&top), "{top}");
        // Seven letters of 20 pixels, and the tail of the g.
        assert!((60..=90).contains(&right), "{right}");
        assert!((22..=30).contains(&bottom), "{bottom}");

        let lines = "Datum;Betrag\n".repeat(200);
        let (.., right, bottom) = ink(&draw(lines.as_bytes(), None).unwrap()).unwrap();
        assert!((90..=130).contains(&right), "{right}");
        assert!(bottom >= 690, "{bottom}");
        // A long line is cut and not wrapped.
        let (.., bottom) = ink(&draw(&b"abc ".repeat(9999), None).unwrap()).unwrap();
        assert!(bottom <= 30, "{bottom}");
    }

    #[test]
    fn utf_16_has_the_same_picture_as_utf_8() {
        let text = "Müller, Ελλάδα, Почта\t5 €\r\nx";
        let utf_16 = text.encode_utf16().flat_map(u16::to_le_bytes);
        let utf_16: Vec<_> = b"\xff\xfe".iter().copied().chain(utf_16).collect();
        let page = draw(text.as_bytes(), None).unwrap();
        assert_eq!(draw(&utf_16, None).unwrap(), page);
        // The letters are not all the box for a letter that is missing.
        let boxes = draw("\u{e000}\u{e000}\u{e000}".as_bytes(), None).unwrap();
        assert_ne!(draw("Ελλ".as_bytes(), None).unwrap(), boxes);
        assert_ne!(draw("Поч".as_bytes(), None).unwrap(), boxes);
    }

    #[test]
    fn the_font_of_the_settings_is_used() {
        let fonts = std::env::current_dir()
            .unwrap()
            .join("../test-documents/fonts");
        let sans = fonts.join("LiberationSans-Regular.ttf");
        let page = draw(b"abc", Some(&sans)).unwrap();
        assert_ne!(page, draw(b"abc", None).unwrap());
        for (path, reason) in [
            (fonts.join("LICENSE"), "not a TrueType or OpenType font"),
            (fonts.join("missing.ttf"), "No such file"),
        ] {
            let error = draw(b"abc", Some(&path)).unwrap_err().to_string();
            assert!(
                error.starts_with("PAPERLESS_THUMBNAIL_FONT_NAME: "),
                "{error}"
            );
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn a_very_large_file_has_only_a_notice() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.csv");
        std::fs::write(&path, "abc").unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(LARGEST + 1)
            .unwrap();
        assert_eq!(beginning(&path).unwrap(), TOO_LARGE);
        assert!(matches!(
            draw(b"", None),
            Err(Error::File(FileError::Empty))
        ));
    }
}
