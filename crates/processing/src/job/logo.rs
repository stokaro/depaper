//! The logo of an installation. Everybody loads it, also before the sign-in, so
//! nothing in it may act, or tell another server who looks at it.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};
use serde::{Deserialize, Serialize};

use super::picture_file::{MOST_BYTES, not_supported, unreadable};
use super::svg;
use crate::error::{Error, FileError, Result};
use crate::processing::cannot_read;

/// What the file of a logo is after the check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogoKind {
    Gif,
    Jpeg,
    Png,
}

impl LogoKind {
    /// The end of the name of such a file.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Gif => "gif",
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }
}

/// The checked content of a logo. JPEG and PNG files are written again, so that
/// only the pixels stay, and no place, no name of a camera and no hidden data. A
/// drawing in the format SVG becomes a PNG file.
pub fn read(input: &Path, limit: Option<u64>, fonts: &[PathBuf]) -> Result<(LogoKind, Vec<u8>)> {
    let data = std::fs::read(input).map_err(|error| cannot_read(&error))?;
    if data.is_empty() {
        return Err(FileError::Empty.into());
    }
    match image::guess_format(&data) {
        Ok(ImageFormat::Gif) => {
            decode(&data, ImageFormat::Gif, limit)?;
            Ok((LogoKind::Gif, data))
        }
        Ok(ImageFormat::Jpeg) if !has_end(&data) => Err(unreadable("it ends too early")),
        Ok(ImageFormat::Jpeg) => {
            let mut new = Vec::new();
            let image = match decode(&data, ImageFormat::Jpeg, limit)? {
                image @ DynamicImage::ImageLuma8(_) => image,
                image => image.into_rgb8().into(),
            };
            let encoder = JpegEncoder::new_with_quality(&mut new, 90);
            let written = image.write_with_encoder(encoder);
            written.map_err(|error| Error::answer("the JPEG writer", error))?;
            Ok((LogoKind::Jpeg, new))
        }
        Ok(ImageFormat::Png) => {
            let image = decode(&data, ImageFormat::Png, limit)?;
            Ok((LogoKind::Png, png(&image)?))
        }
        _ if svg::is_xml(&data) => {
            let image = svg::draw(&data, limit, fonts)?;
            Ok((LogoKind::Png, png(&image)?))
        }
        _ => Err(FileError::NoLogo.into()),
    }
}

/// The decoder fills a part that is missing with one color. The marks for the
/// start and the end of the pixels cannot stand between them.
fn has_end(data: &[u8]) -> bool {
    let last = |mark: [u8; 2]| data.windows(2).rposition(|pair| pair == mark);
    last([0xff, 0xda]) < last([0xff, 0xd9])
}

/// The library tells a file with a mistake from one that it cannot read.
fn image_error(error: ImageError) -> Error {
    match error {
        ImageError::Unsupported(error) => not_supported(error),
        error => unreadable(error),
    }
}

pub fn png(image: &DynamicImage) -> Result<Vec<u8>> {
    let mut file = Cursor::new(Vec::new());
    let written = image.write_to(&mut file, ImageFormat::Png);
    written.map_err(|error| Error::answer("the PNG writer", error))?;
    Ok(file.into_inner())
}

pub fn decode(data: &[u8], format: ImageFormat, limit: Option<u64>) -> Result<DynamicImage> {
    let reader = ImageReader::with_format(Cursor::new(data), format);
    let mut decoder = reader.into_decoder().map_err(image_error)?;
    let (width, height) = decoder.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 {
        return Err(unreadable("it has no pixels"));
    }
    if let Some(limit) = limit.filter(|limit| pixels > *limit) {
        return Err(FileError::LogoTooLarge { pixels, limit }.into());
    }
    let mut limits = Limits::no_limits();
    limits.max_alloc = Some(MOST_BYTES);
    decoder.set_limits(limits).map_err(image_error)?;
    let orientation = decoder.orientation().map_err(image_error)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(image_error)?;
    image.apply_orientation(orientation);
    Ok(image)
}

#[cfg(test)]
mod tests {
    use image::{ImageEncoder, Rgba, RgbaImage};

    use super::*;

    fn read_bytes(data: &[u8], limit: Option<u64>) -> Result<(LogoKind, Vec<u8>)> {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("logo");
        std::fs::write(&file, data).unwrap();
        read(&file, limit, &[])
    }

    fn picture() -> RgbaImage {
        RgbaImage::from_fn(8, 4, |x, y| {
            Rgba([x as u8 * 30, y as u8 * 60, 9, x as u8 * 36])
        })
    }

    /// A color profile is the simplest data beside the pixels. Its text stands
    /// for the name of a person.
    const HIDDEN: &[u8] = b"somebody was here";

    fn png() -> Vec<u8> {
        let mut data = Vec::new();
        let mut encoder = image::codecs::png::PngEncoder::new(&mut data);
        encoder.set_exif_metadata(HIDDEN.to_vec()).unwrap();
        let kind = image::ExtendedColorType::Rgba8;
        encoder.write_image(&picture(), 8, 4, kind).unwrap();
        data
    }

    fn jpeg() -> Vec<u8> {
        let mut data = Vec::new();
        let mut encoder = JpegEncoder::new(&mut data);
        encoder.set_exif_metadata(HIDDEN.to_vec()).unwrap();
        let picture = DynamicImage::from(picture()).into_rgb8();
        let kind = image::ExtendedColorType::Rgb8;
        encoder.write_image(&picture, 8, 4, kind).unwrap();
        data
    }

    fn has(data: &[u8], part: &[u8]) -> bool {
        data.windows(part.len()).any(|bytes| bytes == part)
    }

    #[test]
    fn a_picture_keeps_only_its_pixels() {
        assert!(has(&png(), HIDDEN) && has(&jpeg(), HIDDEN));
        let (kind, new) = read_bytes(&png(), None).unwrap();
        assert_eq!(kind, LogoKind::Png);
        assert!(!has(&new, HIDDEN));
        let shown = image::load_from_memory(&new).unwrap();
        assert_eq!(shown.into_rgba8(), picture());

        let (kind, new) = read_bytes(&jpeg(), None).unwrap();
        assert_eq!(kind, LogoKind::Jpeg);
        assert!(!has(&new, HIDDEN));
        let shown = image::load_from_memory(&new).unwrap();
        assert_eq!((shown.width(), shown.height()), (8, 4));
    }

    #[test]
    fn an_animation_stays_as_it_is() {
        let mut data = Vec::new();
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut data);
        for _ in 0..2 {
            encoder.encode_frame(image::Frame::new(picture())).unwrap();
        }
        drop(encoder);
        assert_eq!(read_bytes(&data, None).unwrap(), (LogoKind::Gif, data));
    }

    #[test]
    fn a_file_that_is_no_whole_picture_is_refused() {
        let cut = |data: Vec<u8>| data[..data.len() / 2].to_vec();
        for data in [
            Vec::new(),
            b"Only a text.".to_vec(),
            b"%PDF-1.7\n".to_vec(),
            b"BM and more".to_vec(),
            cut(png()),
            cut(jpeg()),
            b"GIF89a".to_vec(),
            b"<html></html>".to_vec(),
        ] {
            let error = read_bytes(&data, None).unwrap_err();
            assert!(matches!(error, Error::File(_)), "{error}: {data:?}");
        }
    }

    #[test]
    fn the_settings_limit_the_pixels() {
        assert!(read_bytes(&png(), Some(32)).is_ok());
        for data in [png(), jpeg()] {
            let error = read_bytes(&data, Some(31)).unwrap_err();
            let Error::File(FileError::LogoTooLarge { pixels, limit }) = error else {
                panic!("{error}");
            };
            assert_eq!((pixels, limit), (32, 31));
        }
    }
}
