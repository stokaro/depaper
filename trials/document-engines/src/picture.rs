//! Pictures of pages, and the corrections for scans.

use std::io::Cursor;
use std::path::Path;

use image::{DynamicImage, GrayImage, ImageDecoder, ImageReader, RgbImage};

use crate::geometry::POINTS_PER_INCH;
use crate::{Result, fail};

/// A scan is not turned when it is almost level, because turning costs
/// sharpness.
const SMALLEST_TILT: f32 = 0.15;
const LARGEST_TILT: f32 = 7.0;

#[derive(Clone)]
pub struct Picture {
    pub pixels: Pixels,
    pub dpi: f32,
}

#[derive(Clone)]
pub enum Pixels {
    Gray(GrayImage),
    Rgb(RgbImage),
}

impl Picture {
    /// Keeps only one channel if the picture has no colors.
    pub fn from_rgb(width: u32, height: u32, dpi: f32, pixels: Vec<u8>) -> Option<Self> {
        let (colors, _) = pixels.as_chunks::<3>();
        let colorful = colors
            .iter()
            .any(|[red, green, blue]| red.abs_diff(*green) > 2 || green.abs_diff(*blue) > 2);
        let pixels = if colorful {
            Pixels::Rgb(RgbImage::from_raw(width, height, pixels)?)
        } else {
            let gray = colors.iter().map(|[_, green, _]| *green).collect();
            Pixels::Gray(GrayImage::from_raw(width, height, gray)?)
        };
        Some(Self { pixels, dpi })
    }

    pub fn width(&self) -> u32 {
        match &self.pixels {
            Pixels::Gray(image) => image.width(),
            Pixels::Rgb(image) => image.width(),
        }
    }

    pub fn height(&self) -> u32 {
        match &self.pixels {
            Pixels::Gray(image) => image.height(),
            Pixels::Rgb(image) => image.height(),
        }
    }

    pub fn size_in_points(&self) -> (f32, f32) {
        let scale = POINTS_PER_INCH / self.dpi;
        (self.width() as f32 * scale, self.height() as f32 * scale)
    }

    pub fn gray(&self) -> GrayImage {
        match &self.pixels {
            Pixels::Gray(image) => image.clone(),
            Pixels::Rgb(image) => image::imageops::grayscale(image),
        }
    }

    pub fn rgb(&self) -> RgbImage {
        match &self.pixels {
            Pixels::Gray(image) => DynamicImage::from(image.clone()).into_rgb8(),
            Pixels::Rgb(image) => image.clone(),
        }
    }

    pub fn without_colors(self) -> Self {
        Self {
            pixels: Pixels::Gray(self.gray()),
            dpi: self.dpi,
        }
    }

    pub fn is_black_and_white(&self) -> bool {
        matches!(&self.pixels, Pixels::Gray(image) if image.as_raw().iter().all(|p| matches!(p, 0 | 255)))
    }

    /// Turns the picture clockwise.
    pub fn turned(self, degrees: i64) -> Self {
        fn turn<P: image::Pixel + 'static>(
            image: image::ImageBuffer<P, Vec<P::Subpixel>>,
            degrees: i64,
        ) -> image::ImageBuffer<P, Vec<P::Subpixel>> {
            match degrees {
                90 => image::imageops::rotate90(&image),
                180 => image::imageops::rotate180(&image),
                270 => image::imageops::rotate270(&image),
                _ => image,
            }
        }
        let pixels = match self.pixels {
            Pixels::Gray(image) => Pixels::Gray(turn(image, degrees)),
            Pixels::Rgb(image) => Pixels::Rgb(turn(image, degrees)),
        };
        Self { pixels, ..self }
    }

    /// Makes the lines level. `tilt` is the clockwise angle of the scan.
    pub fn leveled(self, tilt: f32) -> Self {
        let bilevel = self.is_black_and_white();
        let pixels = match self.pixels {
            Pixels::Gray(image) => {
                let mut level = rotate(&image, tilt, |image, x, y| {
                    [f32::from(image.get_pixel(x, y).0[0])]
                });
                if bilevel {
                    for pixel in &mut level {
                        *pixel = if *pixel < 128 { 0 } else { 255 };
                    }
                }
                GrayImage::from_raw(image.width(), image.height(), level).map(Pixels::Gray)
            }
            Pixels::Rgb(image) => {
                let level = rotate(&image, tilt, |image, x, y| {
                    image.get_pixel(x, y).0.map(f32::from)
                });
                RgbImage::from_raw(image.width(), image.height(), level).map(Pixels::Rgb)
            }
        };
        Self {
            pixels: pixels.expect("the size does not change"),
            dpi: self.dpi,
        }
    }
}

/// Turns a picture against the tilt, around its middle. The corners get the
/// color of the nearest edge.
fn rotate<I: image::GenericImageView, const N: usize>(
    image: &I,
    tilt: f32,
    read: impl Fn(&I, u32, u32) -> [f32; N],
) -> Vec<u8> {
    let (width, height) = image.dimensions();
    let (sine, cosine) = tilt.to_radians().sin_cos();
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let pixel = |x: f32, y: f32| {
        let x = x.clamp(0.0, (width - 1) as f32) as u32;
        let y = y.clamp(0.0, (height - 1) as f32) as u32;
        read(image, x, y)
    };
    let mut result = Vec::with_capacity(width as usize * height as usize * N);
    for y in 0..height {
        for x in 0..width {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            let from_x = dx * cosine - dy * sine + cx;
            let from_y = dx * sine + dy * cosine + cy;
            let (left, top) = (from_x.floor(), from_y.floor());
            let (right, bottom) = (from_x - left, from_y - top);
            let corners = [
                pixel(left, top),
                pixel(left + 1.0, top),
                pixel(left, top + 1.0),
                pixel(left + 1.0, top + 1.0),
            ];
            for channel in 0..N {
                let upper = corners[0][channel] * (1.0 - right) + corners[1][channel] * right;
                let lower = corners[2][channel] * (1.0 - right) + corners[3][channel] * right;
                result.push((upper * (1.0 - bottom) + lower * bottom).round() as u8);
            }
        }
    }
    result
}

/// The darkest value that still counts as paper (method of Otsu).
pub fn threshold(image: &GrayImage) -> u8 {
    let mut counts = [0_u64; 256];
    for pixel in image.as_raw() {
        counts[usize::from(*pixel)] += 1;
    }
    let total: u64 = counts.iter().sum();
    let sum: f64 = (0..256).map(|v| v as f64 * counts[v] as f64).sum();
    let (mut dark, mut dark_sum) = (0_u64, 0.0);
    let (mut best, mut value) = (-1.0, 127);
    for (level, count) in counts.iter().enumerate() {
        dark += count;
        dark_sum += level as f64 * *count as f64;
        let light = total - dark;
        if dark == 0 || light == 0 {
            continue;
        }
        let distance = dark_sum / dark as f64 - (sum - dark_sum) / light as f64;
        let between = dark as f64 * light as f64 * distance * distance;
        if between > best {
            (best, value) = (between, level);
        }
    }
    value as u8
}

/// Tells whether the page is only paper: what is darker than the rest is not
/// much darker. Without this check, the noise of an empty scan becomes words.
pub fn is_empty(image: &GrayImage) -> bool {
    const SMALLEST_CONTRAST: u64 = 25;
    let limit = threshold(image);
    let (mut dark, mut light) = ((0, 0), (0, 0));
    for value in image.as_raw() {
        let side = if *value <= limit {
            &mut dark
        } else {
            &mut light
        };
        side.0 += u64::from(*value);
        side.1 += 1;
    }
    if dark.1 == 0 || light.1 == 0 {
        return true;
    }
    light.0 / light.1 - dark.0 / dark.1 < SMALLEST_CONTRAST
}

/// The clockwise angle of the text lines, if they are not level.
///
/// For the right angle, the dark pixels of each text line fall into few rows,
/// so the counts of neighboring rows differ most.
pub fn tilt(image: &GrayImage, dpi: f32) -> Option<f32> {
    let step = (dpi / 100.0).round().max(1.0) as usize;
    let limit = threshold(image);
    let (width, height) = (image.width() as usize, image.height() as usize);
    let raw = image.as_raw();
    let mut dark = Vec::new();
    for y in (0..height).step_by(step) {
        for x in (0..width).step_by(step) {
            // The darkest pixel of the square stands for it.
            let square = (y..(y + step).min(height))
                .flat_map(|y| {
                    raw[y * width + x..(y * width + x + step).min((y + 1) * width)].iter()
                })
                .min();
            if square.is_some_and(|value| *value <= limit) {
                dark.push(((x / step) as f32, (y / step) as f32));
            }
        }
    }
    let area = (width / step) * (height / step);
    if dark.len() < 200 || dark.len() > area / 2 {
        return None;
    }
    let rows = height / step;
    let score = |angle: f32| {
        let slope = angle.to_radians().tan();
        let mut counts = vec![0_i64; rows * 2];
        for (x, y) in &dark {
            let row = y - x * slope + rows as f32 / 2.0;
            if row >= 0.0 && (row as usize) < counts.len() {
                counts[row as usize] += 1;
            }
        }
        counts
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).pow(2))
            .sum::<i64>()
    };
    let best = |angles: &mut dyn Iterator<Item = f32>| {
        angles
            .map(|angle| (score(angle), angle))
            .max_by_key(|(score, _)| *score)
    };
    let steps = (LARGEST_TILT / 0.5) as i32;
    let (_, rough) = best(&mut (-steps..=steps).map(|n| n as f32 * 0.5))?;
    let (_, fine) = best(&mut (-10..=10).map(|n| rough + n as f32 * 0.05))?;
    let found = fine.abs() >= SMALLEST_TILT && fine.abs() < LARGEST_TILT;
    // Without lines there is no clear winner.
    (found && score(fine) as f64 > 1.1 * score(0.0) as f64).then_some(fine)
}

/// Removes small dark spots that stand alone.
pub fn without_dots(mut image: GrayImage, dpi: f32) -> GrayImage {
    // The point of a small letter has about twice this area.
    let largest = (10.0 * (dpi / 300.0).powi(2)).round().max(1.0) as usize;
    let limit = threshold(&image);
    let (width, height) = (image.width() as i64, image.height() as i64);
    let mut seen = vec![false; (width * height) as usize];
    let raw = image.as_raw().clone();
    let paper = median(&raw, limit);
    for start in 0..raw.len() {
        if seen[start] || raw[start] > limit {
            continue;
        }
        let mut spot = vec![start];
        seen[start] = true;
        let mut next = 0;
        while next < spot.len() {
            let (x, y) = (spot[next] as i64 % width, spot[next] as i64 / width);
            next += 1;
            for (x, y) in (y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y))) {
                if (0..width).contains(&x) && (0..height).contains(&y) {
                    let at = (y * width + x) as usize;
                    if !seen[at] && raw[at] <= limit {
                        seen[at] = true;
                        spot.push(at);
                    }
                }
            }
        }
        if spot.len() <= largest {
            // The gray edge of the spot goes too.
            for at in spot {
                let (x, y) = (at as i64 % width, at as i64 / width);
                for (x, y) in (y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y))) {
                    if (0..width).contains(&x) && (0..height).contains(&y) {
                        image.put_pixel(x as u32, y as u32, image::Luma([paper]));
                    }
                }
            }
        }
    }
    image
}

/// The usual value of the paper.
fn median(raw: &[u8], limit: u8) -> u8 {
    let mut counts = [0_usize; 256];
    for value in raw.iter().filter(|value| **value > limit) {
        counts[usize::from(*value)] += 1;
    }
    let half = counts.iter().sum::<usize>() / 2;
    let mut seen = 0;
    for (value, count) in counts.iter().enumerate() {
        seen += count;
        if seen > half {
            return value as u8;
        }
    }
    255
}

/// The frames of a picture file, upright. The resolution is that of the file,
/// or the one that makes the page as wide as A4.
pub fn read(file: &Path) -> Result<Vec<Picture>> {
    let data = std::fs::read(file)?;
    if data.get(4..8) == Some(b"ftyp") {
        return Ok(vec![read_heic(&data)?]);
    }
    let format = image::guess_format(&data)?;
    if format == image::ImageFormat::Tiff {
        return read_tiff(&data);
    }
    let mut decoder = ImageReader::with_format(Cursor::new(&data), format).into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    let dpi = match format {
        image::ImageFormat::Png => png_resolution(&data),
        image::ImageFormat::Jpeg => jpeg_resolution(&data),
        _ => None,
    };
    Ok(vec![from_image(image, dpi)?])
}

fn from_image(image: DynamicImage, dpi: Option<f32>) -> Result<Picture> {
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    // What is transparent becomes white paper.
    let pixels = rgba
        .pixels()
        .flat_map(|pixel| {
            let [r, g, b, alpha] = pixel.0.map(u16::from);
            [r, g, b].map(|value| ((value * alpha + 255 * (255 - alpha)) / 255) as u8)
        })
        .collect();
    let dpi = dpi.unwrap_or(width as f32 / (595.276 / POINTS_PER_INCH));
    Picture::from_rgb(width, height, dpi, pixels).ok_or_else(|| fail("the picture is not complete"))
}

fn read_heic(data: &[u8]) -> Result<Picture> {
    let image = heif_oxide::decode_bytes(data)?;
    let (width, height) = (image.width as u32, image.height as u32);
    let rgba = image::RgbaImage::from_raw(width, height, image.to_rgba8())
        .ok_or_else(|| fail("the HEIC picture is not complete"))?;
    from_image(rgba.into(), None)
}

fn read_tiff(data: &[u8]) -> Result<Vec<Picture>> {
    use tiff::decoder::{Decoder, DecodingResult};
    use tiff::tags::Tag;
    let mut decoder = Decoder::new(Cursor::new(data))?;
    let mut pictures = Vec::new();
    loop {
        let (width, height) = decoder.dimensions()?;
        let dpi = decoder
            .find_tag(Tag::XResolution)?
            .and_then(|value| value.into_f32().ok());
        let kind = decoder.colortype()?;
        let DecodingResult::U8(pixels) = decoder.read_image()? else {
            return Err(fail("the trial reads only TIFF files with 8 bits"));
        };
        let image = match kind {
            tiff::ColorType::Gray(8) => {
                GrayImage::from_raw(width, height, pixels).map(DynamicImage::from)
            }
            tiff::ColorType::RGB(8) => {
                RgbImage::from_raw(width, height, pixels).map(DynamicImage::from)
            }
            _ => None,
        };
        let image = image.ok_or_else(|| fail("the trial does not know these TIFF colors"))?;
        pictures.push(from_image(image, dpi)?);
        if !decoder.more_images() {
            return Ok(pictures);
        }
        decoder.next_image()?;
    }
}

fn png_resolution(data: &[u8]) -> Option<f32> {
    let at = data.windows(4).position(|bytes| bytes == b"pHYs")? + 4;
    let per_meter = u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?);
    (data.get(at + 8) == Some(&1)).then_some(per_meter as f32 * 0.0254)
}

fn jpeg_resolution(data: &[u8]) -> Option<f32> {
    let at = data.windows(5).position(|bytes| bytes == b"JFIF\0")? + 5;
    let dpi = u16::from_be_bytes(data.get(at + 3..at + 5)?.try_into().ok()?);
    (data.get(at + 2) == Some(&1) && dpi > 1).then_some(f32::from(dpi))
}
