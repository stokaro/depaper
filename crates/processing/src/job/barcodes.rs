//! Render one page at a time. Only the private gray image goes to the reader.

use std::path::Path;

use image::GrayImage;
use image::imageops::{FilterType, resize};

use super::context::Context;
use super::picture::{Picture, Pixels};
use super::picture_file::{PictureFile, Rules};
use super::viewer::{NotOpened, Viewer};
use super::{Answer, check_memory, too_little_memory, unsupported};
use crate::error::{Error, FileError, Result};
use crate::{BarcodeSettings, PageCode, Source};

pub fn read(
    context: &Context<'_>,
    input: &Path,
    source: Source,
    settings: BarcodeSettings,
) -> Result<Answer> {
    let rules = Rules {
        pixels: settings.pixels,
        input_pixels: None,
        dpi: None,
        dpi_wins: false,
    };
    let limit = |count: usize| match settings.max_pages {
        0 => count,
        n => count.min(n as usize),
    };
    let mut codes = Vec::new();
    let mut scan = |index: usize, picture: Picture| -> Result<()> {
        let Pixels::Gray(gray) = picture.without_colors().pixels else {
            return Err(Error::answer("the page renderer", "expected a gray page"));
        };
        let page = i32::try_from(index + 1).map_err(|_| Error::damaged("too many pages"))?;
        let image = enlarge(gray, settings.upscale, &rules)?;
        let path = context.file("scan.pgm");
        super::tesseract::write_gray(&image, &path)?;
        drop(image);
        let args = vec!["-mode".into(), "escaped".into(), path.into()];
        let result = context.run(
            "ZXingReader",
            &context.programs.zxing,
            args,
            vec![],
            context.end,
        )?;
        if result.code != 0 {
            return Err(Error::answer("ZXingReader", "could not read the page"));
        }
        let text = std::str::from_utf8(&result.output).map_err(|_| invalid())?;
        codes.extend(labels(text, page)?);
        Ok(())
    };
    match source {
        Source::Pdf => {
            let programs = context.programs;
            let viewer = Viewer::load(&programs.pdfium, &programs.fonts)?;
            let file = viewer.open(input).map_err(|error| match error {
                NotOpened::NeedsPassword => Error::from(FileError::NeedsPassword),
                NotOpened::Damaged => Error::damaged("could not open the PDF"),
            })?;
            // PDFium trusts the page count in the catalog. Check the actual
            // tree before treating a short reading as a complete replacement.
            let count = limit(file.page_count());
            if count != limit(super::qpdf::page_count(context, input)?) {
                return Err(Error::damaged("the PDF page counts disagree"));
            }
            let dpi = settings.dpi as f32;
            for index in 0..count {
                if dpi == 0.0 || dpi > file.highest_resolution(index)? {
                    return Err(Error::answer(
                        "the page renderer",
                        "unsupported barcode resolution",
                    ));
                }
                let (width, height) = file.size(index)?;
                let pixels = |points: f32| (points * (dpi / 72.0)).ceil() as u32;
                rules.check(pixels(width), pixels(height))?;
                scan(index, file.render(index, dpi, 0, true)?)?;
            }
        }
        Source::Picture => {
            let rules = Rules {
                input_pixels: settings.input_pixels,
                ..rules
            };
            let mut file = PictureFile::open(input)?;
            let count = file.frame_count(&rules);
            if file.lacks_frames()
                && (settings.max_pages == 0 || count < settings.max_pages as usize)
            {
                return Err(Error::damaged("the TIFF page list is incomplete"));
            }
            for index in 0..limit(count) {
                let frame = file.frame(index, &rules)?;
                if frame.is_damaged {
                    return Err(Error::damaged("part of the frame is missing"));
                }
                scan(index, frame.picture)?;
            }
        }
        Source::Text => return Err(unsupported("text/plain")),
    }
    Ok(Answer::Barcodes(codes))
}

fn enlarge(gray: GrayImage, factor: f64, rules: &Rules) -> Result<GrayImage> {
    if factor <= 1.0 {
        return Ok(gray);
    }
    let scale = |side: u32| (f64::from(side) * factor).round() as u32;
    let (width, height) = (scale(gray.width()), scale(gray.height()));
    rules.check(width, height)?;
    // The filter works in floating point with four channels before
    // converting the result back to a single byte per pixel.
    let bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(17))
        .ok_or_else(too_little_memory)?;
    check_memory(bytes)?;
    Ok(resize(&gray, width, height, FilterType::Triangle))
}

fn invalid() -> Error {
    Error::answer("ZXingReader", "incomplete barcode result")
}

/// Escaped text keeps line breaks in a label out of the report structure.
/// Prefer the bytes so a literal "<LF>" stays distinct from a line break.
fn labels(text: &str, page: i32) -> Result<Vec<PageCode>> {
    let text = text.trim();
    if text == "No barcode found" {
        return Ok(Vec::new());
    }
    text.split("\n\n")
        .map(|block| {
            let field = |key| {
                block
                    .lines()
                    .find_map(|line| line.strip_prefix(key))
                    .map(str::trim)
                    .ok_or_else(invalid)
            };
            let raw = field("Bytes:")?
                .split_whitespace()
                .map(|hex| u8::from_str_radix(hex, 16).map_err(|_| invalid()))
                .collect::<Result<Vec<_>>>()?;
            let value = match String::from_utf8(raw) {
                Ok(value) if !value.contains('\0') => value,
                _ => field("Text:")?
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .ok_or_else(invalid)?
                    .to_owned(),
            };
            let format = match field("Format:")? {
                "EAN-8" => "EAN8",
                "EAN-13" => "EAN13",
                "UPC-A" => "UPCA",
                "UPC-E" => "UPCE",
                "rMQRCode" => "RMQRCode",
                "DataBarExpanded" => "DataBarExp",
                "DataBarLimited" => "DataBarLtd",
                "" => return Err(invalid()),
                name => name,
            }
            .to_owned();
            Ok(PageCode {
                page,
                value,
                format,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_all_or_none() {
        let first = "Bytes: 41 0A 42\nFormat: QRCode";
        let last = "Bytes: 31 32\nFormat: UPC-A";
        let codes = labels(&format!("{first}\n\n{last}"), 4).unwrap();
        assert_eq!(codes[0].value, "A\nB");
        assert_eq!(codes[1].format, "UPCA");
        let retail = labels(
            "Bytes: 32 30 30 30 30 30 30 30 30 30 30 31 35\nFormat: EAN-13",
            3,
        )
        .unwrap();
        assert_eq!(retail[0].format, "EAN13");
        assert_eq!(retail[0].value, "2000000000015");
        assert_eq!(codes[1].page, 4);
        assert!(labels("No barcode found\n", 1).unwrap().is_empty());
        assert!(labels(&format!("{first}\n\nBytes: 31"), 1).is_err());
        assert!(labels("", 1).is_err());
    }
}
