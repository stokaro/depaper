//! Pictures of pages in the formats of scanners and phones.

use std::io::Cursor;

use image::ExtendedColorType::L8;
use image::ImageEncoder;
use image::codecs::bmp::BmpEncoder;
use image::codecs::gif::GifEncoder;
use image::codecs::jpeg::{JpegEncoder, PixelDensity};
use image::codecs::webp::WebPEncoder;
use tiff::encoder::{Compression, Rational, TiffEncoder, colortype::Gray8};
use tiff::tags::ResolutionUnit;

use crate::raster::Picture;

const IN_MEMORY: &str = "a picture can always be written to memory";

/// Other levels compress with `flate2`. Its result depends on the features that
/// the rest of the workspace turns on, so a file would not always have the same
/// bytes. The TIFF file uses LZW for the same reason.
const PNG_COMPRESSION: png::Compression = png::Compression::Fast;

pub(crate) fn jpeg(picture: &Picture) -> Vec<u8> {
    let mut data = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut data, 75);
    encoder.set_pixel_density(PixelDensity::dpi(picture.dpi as u16));
    encoder
        .encode(&picture.pixels, picture.width, picture.height, L8)
        .expect(IN_MEMORY);
    data
}

/// A photo that is stored on its side, with the mark that a camera writes.
pub(crate) fn jpeg_on_its_side(upright: &Picture) -> Vec<u8> {
    // The mark 6 means: turn the picture clockwise by a quarter to see it
    // upright. Three quarters bring the upright picture into that state.
    let stored = jpeg(&upright.turned().turned().turned());
    #[rustfmt::skip]
    const ORIENTATION: &[u8] = &[
        0xff, 0xe1, 0, 34, b'E', b'x', b'i', b'f', 0, 0,
        b'M', b'M', 0, 42, 0, 0, 0, 8, // big endian, the first directory
        0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, // one entry
        0, 0, 0, 0,
    ];
    let mut data = stored[..2].to_vec();
    data.extend(ORIENTATION);
    data.extend(&stored[2..]);
    data
}

pub(crate) fn png(picture: &Picture, with_resolution: bool) -> Vec<u8> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, picture.width, picture.height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_compression(PNG_COMPRESSION);
    if with_resolution {
        encoder.set_pixel_dims(Some(per_meter(picture.dpi)));
    }
    let mut writer = encoder.write_header().expect(IN_MEMORY);
    writer.write_image_data(&picture.pixels).expect(IN_MEMORY);
    writer.finish().expect(IN_MEMORY);
    data
}

/// Black letters on nothing.
pub(crate) fn transparent_png(picture: &Picture) -> Vec<u8> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, picture.width, picture.height);
    encoder.set_color(png::ColorType::GrayscaleAlpha);
    encoder.set_compression(PNG_COMPRESSION);
    encoder.set_pixel_dims(Some(per_meter(picture.dpi)));
    let mut writer = encoder.write_header().expect(IN_MEMORY);
    let pixels: Vec<u8> = picture
        .pixels
        .iter()
        .flat_map(|pixel| [0, 255 - pixel])
        .collect();
    writer.write_image_data(&pixels).expect(IN_MEMORY);
    writer.finish().expect(IN_MEMORY);
    data
}

fn per_meter(dpi: u32) -> png::PixelDimensions {
    let pixels = (f64::from(dpi) / 0.0254).round() as u32;
    png::PixelDimensions {
        xppu: pixels,
        yppu: pixels,
        unit: png::Unit::Meter,
    }
}

/// One file with a page in each frame.
pub(crate) fn tiff(pictures: &[Picture]) -> Vec<u8> {
    let mut data = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut data)
        .expect(IN_MEMORY)
        .with_compression(Compression::Lzw);
    for picture in pictures {
        let mut frame = encoder
            .new_image::<Gray8>(picture.width, picture.height)
            .expect(IN_MEMORY);
        let resolution = Rational {
            n: picture.dpi,
            d: 1,
        };
        frame.resolution(ResolutionUnit::Inch, resolution);
        frame.write_data(&picture.pixels).expect(IN_MEMORY);
    }
    data.into_inner()
}

pub(crate) fn bmp(picture: &Picture) -> Vec<u8> {
    let mut data = Vec::new();
    BmpEncoder::new(&mut data)
        .encode(&picture.pixels, picture.width, picture.height, L8)
        .expect(IN_MEMORY);
    data
}

pub(crate) fn gif(picture: &Picture) -> Vec<u8> {
    let pixels: Vec<u8> = picture
        .pixels
        .iter()
        .flat_map(|pixel| [*pixel; 3])
        .collect();
    let mut data = Vec::new();
    GifEncoder::new(&mut data)
        .encode(
            &pixels,
            picture.width,
            picture.height,
            image::ExtendedColorType::Rgb8,
        )
        .expect(IN_MEMORY);
    data
}

pub(crate) fn webp(picture: &Picture) -> Vec<u8> {
    let pixels: Vec<u8> = picture
        .pixels
        .iter()
        .flat_map(|pixel| [*pixel; 3])
        .collect();
    let mut data = Vec::new();
    WebPEncoder::new_lossless(&mut data)
        .write_image(
            &pixels,
            picture.width,
            picture.height,
            image::ExtendedColorType::Rgb8,
        )
        .expect(IN_MEMORY);
    data
}
