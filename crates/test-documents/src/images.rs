//! Pictures of pages in the formats of scanners and phones.

use std::io::Cursor;

use image::ExtendedColorType::{L8, Rgb8};
use image::ImageEncoder;
use image::codecs::bmp::BmpEncoder;
use image::codecs::gif::GifEncoder;
use image::codecs::jpeg::{JpegEncoder, PixelDensity};
use image::codecs::webp::WebPEncoder;
use tiff::encoder::{Compression, Rational, TiffEncoder, colortype::Gray8};
use tiff::tags::{CompressionMethod, PhotometricInterpretation, ResolutionUnit, Tag};

use crate::pdf::fax;
use crate::profile::red_and_green_exchanged;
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

/// A color photo with a color profile that gives red the meaning of green. A
/// box in the lower part of the page is stored in red.
pub(crate) fn jpeg_with_profile(picture: &Picture) -> Vec<u8> {
    const RED: [u8; 3] = [200, 30, 30];
    let at = |points: u32| points * picture.dpi / 72;
    let (columns, rows) = (at(60)..at(252), at(720)..at(768));
    let pixels: Vec<u8> = (0_u32..)
        .zip(&picture.pixels)
        .flat_map(|(index, pixel)| {
            let (x, y) = (index % picture.width, index / picture.width);
            if columns.contains(&x) && rows.contains(&y) {
                RED
            } else {
                [*pixel; 3]
            }
        })
        .collect();
    let mut data = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut data, 75);
    encoder.set_pixel_density(PixelDensity::dpi(picture.dpi as u16));
    encoder
        .set_icc_profile(red_and_green_exchanged())
        .expect("the format has a place for a profile");
    encoder
        .encode(&pixels, picture.width, picture.height, Rgb8)
        .expect(IN_MEMORY);
    data
}

/// A small photo of a green boat on a river.
pub(crate) fn boat(width: u32, height: u32) -> Vec<u8> {
    let color = |x: u32, y: u32| -> [u8; 3] {
        let is_hull =
            (width / 4..width * 3 / 4).contains(&x) && (height / 2..height * 2 / 3).contains(&y);
        if is_hull {
            [30, 120, 60]
        } else if y < height * 3 / 5 {
            [190, 215, 235]
        } else {
            [40, 90, 160]
        }
    };
    let pixels: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).flat_map(move |x| color(x, y)))
        .collect();
    let mut data = Vec::new();
    JpegEncoder::new_with_quality(&mut data, 85)
        .encode(&pixels, width, height, Rgb8)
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

/// Sixteen colors: one that is transparent, and fifteen grays.
pub(crate) fn palette_png(picture: &Picture) -> Vec<u8> {
    const STEP: u8 = 17;
    // The transparent color is black in the file. A program that forgets the
    // transparency shows a black page.
    let grays = (0..15).flat_map(|gray| [gray * STEP; 3]);
    let palette: Vec<u8> = [0; 3].into_iter().chain(grays).collect();
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, picture.width, picture.height);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Four);
    encoder.set_compression(PNG_COMPRESSION);
    encoder.set_palette(palette);
    encoder.set_trns(&[0]);
    encoder.set_pixel_dims(Some(per_meter(picture.dpi)));
    let mut writer = encoder.write_header().expect(IN_MEMORY);
    let entry = |pixel: &u8| match (pixel / STEP) + u8::from(pixel % STEP > STEP / 2) {
        15 => 0,
        gray => gray + 1,
    };
    let pixels: Vec<u8> = picture
        .pixels
        .chunks_exact(picture.width as usize)
        .flat_map(|line| line.chunks(2))
        .map(|pair| entry(&pair[0]) << 4 | pair.get(1).map_or(0, entry))
        .collect();
    writer.write_image_data(&pixels).expect(IN_MEMORY);
    writer.finish().expect(IN_MEMORY);
    data
}

/// Gray with two bytes for each pixel.
pub(crate) fn deep_png(picture: &Picture) -> Vec<u8> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, picture.width, picture.height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Sixteen);
    encoder.set_compression(PNG_COMPRESSION);
    encoder.set_pixel_dims(Some(per_meter(picture.dpi)));
    let mut writer = encoder.write_header().expect(IN_MEMORY);
    let pixels: Vec<u8> = picture
        .pixels
        .iter()
        .flat_map(|pixel| [*pixel; 2])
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

/// One file as a fax machine stores it: black and white, CCITT group 4, and
/// the resolution in centimeters.
pub(crate) fn fax_tiff(pictures: &[Picture]) -> Vec<u8> {
    write_fax_tiff(pictures).expect(IN_MEMORY)
}

fn write_fax_tiff(pictures: &[Picture]) -> tiff::TiffResult<Vec<u8>> {
    const T6_OPTIONS: Tag = Tag::Unknown(293);
    const PAGE_NUMBER: Tag = Tag::Unknown(297);
    const PAGE_OF_MORE: u32 = 2;
    let mut data = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut data)?;
    for (number, picture) in (0_u16..).zip(pictures) {
        let strip = fax(picture);
        let mut frame = encoder.image_directory()?;
        let place = frame.write_data(strip.as_slice())? as u32;
        let resolution = Rational {
            n: (f64::from(picture.dpi) * 100.0 / 2.54).round() as u32,
            d: 100,
        };
        frame.write_tag(Tag::NewSubfileType, PAGE_OF_MORE)?;
        frame.write_tag(Tag::ImageWidth, picture.width)?;
        frame.write_tag(Tag::ImageLength, picture.height)?;
        frame.write_tag(Tag::BitsPerSample, 1_u16)?;
        frame.write_tag(Tag::Compression, CompressionMethod::Fax4)?;
        frame.write_tag(
            Tag::PhotometricInterpretation,
            PhotometricInterpretation::WhiteIsZero,
        )?;
        frame.write_tag(Tag::StripOffsets, place)?;
        frame.write_tag(Tag::SamplesPerPixel, 1_u16)?;
        frame.write_tag(Tag::RowsPerStrip, picture.height)?;
        frame.write_tag(Tag::StripByteCounts, strip.len() as u32)?;
        frame.write_tag(Tag::XResolution, resolution.clone())?;
        frame.write_tag(Tag::YResolution, resolution)?;
        frame.write_tag(T6_OPTIONS, 0_u32)?;
        frame.write_tag(Tag::ResolutionUnit, ResolutionUnit::Centimeter)?;
        frame.write_tag(PAGE_NUMBER, [number, pictures.len() as u16].as_slice())?;
        frame.finish()?;
    }
    Ok(data.into_inner())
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
