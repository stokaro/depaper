//! The picture of a page, and the corrections for scans.

use image::{DynamicImage, GrayImage, ImageBuffer, Pixel, Rgb, RgbImage};

use super::borders::{self, Reader};
use super::geometry::POINTS_PER_INCH;
use super::viewer::MOST_PIXELS;

/// A scan is not turned when it is almost level, because turning costs
/// sharpness.
const SMALLEST_TILT: f32 = 0.15;
const LARGEST_TILT: f32 = 7.0;

#[derive(Clone, Debug)]
pub struct Picture {
    pub pixels: Pixels,
    pub dpi: f32,
}

#[derive(Clone, Debug)]
pub enum Pixels {
    Gray(GrayImage),
    Rgb(RgbImage),
}

impl Picture {
    /// Keeps only one channel if the picture has no colors.
    pub fn from_rgb(width: u32, height: u32, dpi: f32, pixels: Vec<u8>) -> Option<Self> {
        let image = RgbImage::from_raw(width, height, pixels)?;
        let picture = Self {
            pixels: Pixels::Rgb(image),
            dpi,
        };
        Some(picture.simplified())
    }

    fn simplified(self) -> Self {
        let has_colors = match &self.pixels {
            Pixels::Gray(_) => false,
            Pixels::Rgb(image) => {
                let mut pixels = image.as_raw().as_chunks::<3>().0.iter();
                pixels
                    .any(|[red, green, blue]| red.abs_diff(*green) > 2 || green.abs_diff(*blue) > 2)
            }
        };
        if has_colors {
            return self;
        }
        self.without_colors()
    }

    pub fn without_colors(self) -> Self {
        let pixels = match self.pixels {
            Pixels::Rgb(image) => Pixels::Gray(image::imageops::grayscale(&image)),
            gray => gray,
        };
        Self { pixels, ..self }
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

    pub fn is_black_and_white(&self) -> bool {
        match &self.pixels {
            Pixels::Gray(image) => image.as_raw().iter().all(|pixel| matches!(pixel, 0 | 255)),
            Pixels::Rgb(_) => false,
        }
    }

    pub fn rgb(self) -> RgbImage {
        match self.pixels {
            Pixels::Gray(image) => DynamicImage::from(image).into_rgb8(),
            Pixels::Rgb(image) => image,
        }
    }

    /// The gray picture that the text recognition reads. A picture that comes
    /// with a file can be larger than one that Depaper draws.
    pub fn for_recognition(&self) -> Self {
        let gray = match &self.pixels {
            Pixels::Gray(image) => image.clone(),
            Pixels::Rgb(image) => image::imageops::grayscale(image),
        };
        let (width, height) = gray.dimensions();
        let scale = (MOST_PIXELS / (width as f32 * height as f32)).sqrt();
        if scale >= 1.0 {
            return Self {
                pixels: Pixels::Gray(gray),
                dpi: self.dpi,
            };
        }
        let smaller = |side: u32| ((side as f32 * scale) as u32).max(1);
        let gray = image::imageops::thumbnail(&gray, smaller(width), smaller(height));
        Self {
            dpi: self.dpi * gray.width() as f32 / width as f32,
            pixels: Pixels::Gray(gray),
        }
    }

    /// Turns the picture clockwise.
    pub fn turned(self, degrees: i64) -> Self {
        let pixels = match self.pixels {
            Pixels::Gray(image) => Pixels::Gray(turn(image, degrees)),
            Pixels::Rgb(image) => Pixels::Rgb(turn(image, degrees)),
        };
        Self { pixels, ..self }
    }

    /// Makes the lines level. `tilt` is the clockwise angle of the scan.
    pub fn leveled(self, tilt: f32) -> Self {
        let is_black_and_white = self.is_black_and_white();
        let pixels = match self.pixels {
            Pixels::Gray(image) => {
                let mut level = level(&image, tilt);
                if is_black_and_white {
                    for pixel in level.iter_mut() {
                        *pixel = if *pixel < 128 { 0 } else { 255 };
                    }
                }
                Pixels::Gray(level)
            }
            Pixels::Rgb(image) => Pixels::Rgb(level(&image, tilt)),
        };
        Self { pixels, ..self }
    }

    /// Paints the areas with the color of the paper around them. The areas are
    /// in points, from the top left corner.
    pub fn without_areas(self, areas: impl Iterator<Item = [f32; 4]>) -> Self {
        let scale = self.dpi / POINTS_PER_INCH;
        let mut image = self.rgb_copy();
        for [left, top, right, bottom] in areas {
            let place = |value: f32, most: u32| (value.max(0.0) as u32).min(most);
            let (left, right) = (
                place((left * scale).floor() - 1.0, image.width()),
                place((right * scale).ceil() + 1.0, image.width()),
            );
            let (top, bottom) = (
                place((top * scale).floor() - 1.0, image.height()),
                place((bottom * scale).ceil() + 1.0, image.height()),
            );
            if left >= right || top >= bottom {
                continue;
            }
            let rows = [top, bottom - 1].map(|y| (left..right).map(move |x| (x, y)));
            let columns = [left, right - 1].map(|x| (top..bottom).map(move |y| (x, y)));
            let edge = rows
                .into_iter()
                .flatten()
                .chain(columns.into_iter().flatten());
            let mut colors: Vec<_> = edge.map(|(x, y)| *image.get_pixel(x, y)).collect();
            let middle = colors.len() / 2;
            let brightness = |color: &Rgb<u8>| color.to_luma()[0];
            let paper = *colors.select_nth_unstable_by_key(middle, brightness).1;
            for y in top..bottom {
                for x in left..right {
                    image.put_pixel(x, y, paper);
                }
            }
        }
        let picture = Self {
            pixels: Pixels::Rgb(image),
            dpi: self.dpi,
        };
        picture.simplified()
    }

    fn rgb_copy(&self) -> RgbImage {
        self.clone().rgb()
    }

    /// Paints dark borders and shadows with the color of the paper. The picture
    /// can be so large that there is no room for a second one.
    pub fn without_borders(mut self, reader: Reader) -> Self {
        fn paint<P: Pixel<Subpixel = u8> + 'static>(
            image: &mut ImageBuffer<P, Vec<u8>>,
            dpi: f32,
            reader: Reader,
        ) {
            let limit = threshold(&histogram(image));
            let is_light = |pixel: &&P| pixel.to_luma()[0] > limit;
            let paper = usual_paper(image.pixels().filter(is_light));
            borders::remove(image, dpi, paper, reader);
        }
        match &mut self.pixels {
            Pixels::Gray(image) => paint(image, self.dpi, reader),
            Pixels::Rgb(image) => paint(image, self.dpi, reader),
        }
        self
    }

    /// Removes small dark spots that stand alone.
    pub fn without_dots(self) -> Self {
        let dpi = self.dpi;
        let pixels = match self.pixels {
            Pixels::Gray(mut image) => {
                let (dots, limit) = dots(&image, dpi);
                let paper = usual_paper(image.pixels().filter(|pixel| pixel[0] > limit));
                for (x, y) in dots {
                    image.put_pixel(x, y, paper);
                }
                Pixels::Gray(image)
            }
            Pixels::Rgb(mut image) => {
                let (dots, limit) = dots(&image::imageops::grayscale(&image), dpi);
                let paper = image.pixels().filter(|pixel| pixel.to_luma()[0] > limit);
                let paper = usual_paper(paper);
                for (x, y) in dots {
                    image.put_pixel(x, y, paper);
                }
                Pixels::Rgb(image)
            }
        };
        Self { pixels, dpi }
    }
}

fn turn<P: Pixel + 'static>(
    image: ImageBuffer<P, Vec<P::Subpixel>>,
    degrees: i64,
) -> ImageBuffer<P, Vec<P::Subpixel>> {
    match degrees {
        90 => image::imageops::rotate90(&image),
        180 => image::imageops::rotate180(&image),
        270 => image::imageops::rotate270(&image),
        _ => image,
    }
}

/// Turns a picture against the tilt, around its middle. The corners get the
/// color of the nearest edge.
fn level<P: Pixel<Subpixel = u8> + 'static>(
    image: &ImageBuffer<P, Vec<u8>>,
    tilt: f32,
) -> ImageBuffer<P, Vec<u8>> {
    let (width, height) = image.dimensions();
    let (sine, cosine) = tilt.to_radians().sin_cos();
    let (cx, cy) = (width as f32 / 2.0, height as f32 / 2.0);
    let pixel = |x: f32, y: f32| {
        let x = x.clamp(0.0, (width - 1) as f32) as u32;
        let y = y.clamp(0.0, (height - 1) as f32) as u32;
        image.get_pixel(x, y).channels()
    };
    ImageBuffer::from_fn(width, height, |x, y| {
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
        let mut result = *image.get_pixel(x, y);
        for (channel, value) in result.channels_mut().iter_mut().enumerate() {
            let corner = |index: usize| f32::from(corners[index][channel]);
            let upper = corner(0) * (1.0 - right) + corner(1) * right;
            let lower = corner(2) * (1.0 - right) + corner(3) * right;
            *value = (upper * (1.0 - bottom) + lower * bottom).round() as u8;
        }
        result
    })
}

fn histogram<P: Pixel<Subpixel = u8> + 'static>(image: &ImageBuffer<P, Vec<u8>>) -> [u64; 256] {
    let mut counts = [0; 256];
    for pixel in image.pixels() {
        counts[usize::from(pixel.to_luma()[0])] += 1;
    }
    counts
}

/// The darkest value that still counts as paper (method of Otsu).
fn threshold(counts: &[u64; 256]) -> u8 {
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
    const SMALLEST_CONTRAST: f64 = 25.0;
    let counts = histogram(image);
    let limit = usize::from(threshold(&counts));
    let average = |levels: std::ops::Range<usize>| {
        let count: u64 = counts[levels.clone()].iter().sum();
        let sum: f64 = levels
            .map(|level| level as f64 * counts[level] as f64)
            .sum();
        (count > 0).then(|| sum / count as f64)
    };
    match (average(0..limit + 1), average(limit + 1..256)) {
        (Some(dark), Some(light)) => light - dark < SMALLEST_CONTRAST,
        _ => true,
    }
}

/// The clockwise angle of the text lines, if they are not level.
///
/// For the right angle, the dark pixels of each text line fall into few rows,
/// so the counts of neighboring rows differ most.
pub fn tilt(image: &GrayImage, dpi: f32) -> Option<f32> {
    let step = (dpi / 100.0).round().max(1.0) as u32;
    let limit = threshold(&histogram(image));
    let (columns, rows) = (image.width() / step, image.height() / step);
    let mut dark = Vec::new();
    for row in 0..rows {
        for column in 0..columns {
            // The darkest pixel of the square stands for it.
            let (left, top) = (column * step, row * step);
            let mut square =
                (top..top + step).flat_map(|y| (left..left + step).map(move |x| (x, y)));
            if square.any(|(x, y)| image.get_pixel(x, y)[0] <= limit) {
                dark.push((column as f32, row as f32));
            }
        }
    }
    let area = columns as usize * rows as usize;
    if dark.len() < 200 || dark.len() > area / 2 {
        return None;
    }
    let score = |angle: f32| {
        let slope = angle.to_radians().tan();
        let mut counts = vec![0_i64; rows as usize * 2];
        for (x, y) in &dark {
            let row = y - x * slope + rows as f32 / 2.0;
            if row >= 0.0
                && let Some(count) = counts.get_mut(row as usize)
            {
                *count += 1;
            }
        }
        let steps = counts.windows(2).map(|pair| (pair[1] - pair[0]).pow(2));
        steps.sum::<i64>()
    };
    let best = |angles: &mut dyn Iterator<Item = f32>| {
        let scores = angles.map(|angle| (score(angle), angle));
        scores.max_by_key(|(score, _)| *score)
    };
    let steps = (LARGEST_TILT / 0.5) as i32;
    let (_, rough) = best(&mut (-steps..=steps).map(|n| n as f32 * 0.5))?;
    let (_, fine) = best(&mut (-10..=10).map(|n| rough + n as f32 * 0.05))?;
    let found = fine.abs() >= SMALLEST_TILT && fine.abs() < LARGEST_TILT;
    // Without lines there is no clear winner.
    (found && score(fine) as f64 > 1.1 * score(0.0) as f64).then_some(fine)
}

/// The pixels of small dark spots that stand alone on paper, with the gray edge
/// around them, and the darkest value that counts as paper. In a photo, such a
/// spot is a part of it.
fn dots(image: &GrayImage, dpi: f32) -> (Vec<(u32, u32)>, u8) {
    /// The point of a letter has about four hundredths of the square of the
    /// usual height of letters.
    const PART_OF_LETTER: f32 = 0.015;
    // The point of a letter with a usual size has about twice this area.
    let largest = (10.0 * (dpi / 300.0).powi(2)).round().max(1.0) as usize;
    let limit = threshold(&histogram(image));
    let paper = usual_paper(image.pixels().filter(|pixel| pixel[0] > limit))[0];
    let (width, height) = image.dimensions();
    let near = |(x, y): (u32, u32), distance: u32| {
        let columns = x.saturating_sub(distance)..=(x + distance).min(width - 1);
        (y.saturating_sub(distance)..=(y + distance).min(height - 1))
            .flat_map(move |y| columns.clone().map(move |x| (x, y)))
    };
    let around = |place| near(place, 1);
    let index = |(x, y): (u32, u32)| y as usize * width as usize + x as usize;
    let mut is_dark: Vec<_> = image.as_raw().iter().map(|value| *value <= limit).collect();
    // The pixels of all small spots, one spot behind the other, and their ends.
    let (mut small, mut ends, mut spot) = (Vec::new(), Vec::new(), Vec::new());
    let mut letters = Vec::new();
    for y in 0..height {
        for x in 0..width {
            if !std::mem::take(&mut is_dark[index((x, y))]) {
                continue;
            }
            spot.clear();
            spot.push((x, y));
            let mut next = 0;
            while let Some(place) = spot.get(next).copied() {
                next += 1;
                for neighbor in around(place) {
                    if std::mem::take(&mut is_dark[index(neighbor)]) {
                        spot.push(neighbor);
                    }
                }
            }
            if spot.len() <= largest {
                small.extend(&spot);
                ends.push(small.len());
            } else {
                let bottom = spot.iter().map(|(_, y)| *y).max().unwrap_or(y);
                letters.push((bottom - y + 1, spot.len()));
            }
        }
    }
    // The resolution can be wrong, and small print has small points. Without
    // them, "1.6" becomes "1 6". Half of the ink belongs to letters of at
    // least the usual height, however many larger pieces of dirt there are.
    letters.sort_unstable();
    let ink: usize = letters.iter().map(|(_, size)| size).sum();
    let mut below = 0;
    let usual = letters.iter().find(|(_, size)| {
        below += size;
        2 * below >= ink
    });
    let largest = usual.map_or(largest, |(height, _)| {
        let area = PART_OF_LETTER * (*height as f32).powi(2);
        largest.min(area.max(1.0) as usize)
    });
    let is_on_paper = |spot: &[(u32, u32)]| {
        let edge = spot.iter().flat_map(|place| near(*place, 2));
        let edge = edge.filter(|(x, y)| {
            let is_beside = |place: &(u32, u32)| place.0.abs_diff(*x).max(place.1.abs_diff(*y)) < 2;
            !spot.iter().any(is_beside)
        });
        let (sum, count) = edge.fold((0, 0), |(sum, count), (x, y)| {
            (sum + u32::from(image.get_pixel(x, y)[0]), count + 1)
        });
        // Another spot or a letter can be close, so it is not all paper.
        let least = u32::from(limit) + u32::from(paper - limit) / 3;
        sum >= least * count
    };
    let mut start = 0;
    let mut found = Vec::new();
    for end in ends {
        let spot = &small[start..end];
        if end - start <= largest && is_on_paper(spot) {
            found.extend(spot.iter().flat_map(|place| around(*place)));
        }
        start = end;
    }
    (found, limit)
}

/// The median of each channel.
fn usual_paper<'a, P: Pixel<Subpixel = u8> + 'a>(paper: impl Iterator<Item = &'a P>) -> P {
    let mut counts = [[0_u64; 256]; 4];
    let mut result = None;
    let mut total = 0;
    for pixel in paper {
        for (counts, value) in counts.iter_mut().zip(pixel.channels()) {
            counts[usize::from(*value)] += 1;
        }
        result = Some(*pixel);
        total += 1;
    }
    // Without paper there are no spots.
    let mut result = result.unwrap_or_else(|| *P::from_slice(&[255; 4][..P::CHANNEL_COUNT.into()]));
    for (counts, value) in counts.iter().zip(result.channels_mut()) {
        let mut seen = 0;
        let is_middle = |count: &u64| {
            seen += count;
            seen > total / 2
        };
        *value = counts.iter().position(is_middle).unwrap_or(255) as u8;
    }
    result
}

#[cfg(test)]
mod tests {
    use image::Luma;

    use super::*;

    /// Black stripes of the length of text lines, with a clockwise tilt.
    fn lines(tilt: f32) -> GrayImage {
        let slope = tilt.to_radians().tan();
        GrayImage::from_fn(850, 1100, |x, y| {
            let row = y as f32 - x as f32 * slope;
            let is_line = (100..750).contains(&x) && row > 100.0 && row < 1000.0;
            Luma([if is_line && row % 20.0 < 8.0 { 0 } else { 255 }])
        })
    }

    #[test]
    fn the_tilt_of_lines_is_found_and_removed() {
        for angle in [-3.0, -0.5, 1.5, 5.0] {
            let found = tilt(&lines(angle), 100.0).unwrap();
            assert!((found - angle).abs() < 0.11, "{angle}: {found}");
            let picture = Picture {
                pixels: Pixels::Gray(lines(angle)),
                dpi: 100.0,
            };
            let level = picture.leveled(found).for_recognition();
            let Pixels::Gray(level) = level.pixels else {
                panic!("a gray picture stays gray");
            };
            assert_eq!(tilt(&level, 100.0), None);
        }
        assert_eq!(tilt(&lines(0.0), 100.0), None);
    }

    #[test]
    fn dots_go_and_letters_stay() {
        let mut image = GrayImage::from_pixel(100, 100, Luma([240]));
        for (x, y) in [(10, 10), (11, 10), (99, 99), (0, 50)] {
            image.put_pixel(x, y, Luma([0]));
        }
        for y in 40..60 {
            image.put_pixel(50, y, Luma([0]));
        }
        let mut colors = DynamicImage::from(image.clone()).into_rgb8();
        colors.put_pixel(80, 80, Rgb([200, 0, 0]));
        for pixels in [Pixels::Gray(image), Pixels::Rgb(colors)] {
            let picture = Picture { pixels, dpi: 300.0 };
            let clean = picture.without_dots().rgb();
            let is_paper = |pixel: &&Rgb<u8>| **pixel == Rgb([240, 240, 240]);
            assert_eq!(clean.pixels().filter(is_paper).count(), 10_000 - 20);
        }
    }

    /// The noise of a photo has small dark spots where it is neither dark nor
    /// light.
    #[test]
    fn the_spots_of_a_photo_stay() {
        let image = GrayImage::from_fn(300, 300, |x, y| {
            let noise = (x * 7919 + y * 104_729 + x * y) % 23;
            let is_letter = x > 200 && y < 100 && y % 20 < 5;
            Luma([match y {
                0..150 => {
                    if is_letter {
                        20
                    } else {
                        245
                    }
                }
                _ => (60 + (y - 150) + noise) as u8,
            }])
        });
        let picture = Picture {
            pixels: Pixels::Gray(image.clone()),
            dpi: 300.0,
        };
        let Pixels::Gray(clean) = picture.without_dots().pixels else {
            panic!("a gray picture stays gray");
        };
        let changed = |(before, after): (&Luma<u8>, &Luma<u8>)| before != after;
        let count = image
            .pixels()
            .zip(clean.pixels())
            .filter(|pair| changed(*pair))
            .count();
        assert_eq!(count, 0);
    }

    /// Such a picture has no pixels that are lighter than others.
    #[test]
    fn a_picture_of_one_color_stays() {
        for value in [0, 128, 255] {
            let gray = GrayImage::from_pixel(300, 300, Luma([value]));
            let colors = DynamicImage::from(gray.clone()).into_rgb8();
            for pixels in [Pixels::Gray(gray), Pixels::Rgb(colors)] {
                let picture = Picture { pixels, dpi: 100.0 };
                let clean = picture.without_borders(Reader::Person).without_dots().rgb();
                assert!(clean.pixels().all(|pixel| *pixel == Rgb([value; 3])));
            }
        }
    }

    #[test]
    fn an_area_gets_the_color_of_its_surroundings() {
        let mut image = RgbImage::from_pixel(100, 100, Rgb([10, 200, 10]));
        image.put_pixel(50, 50, Rgb([0, 0, 0]));
        let picture = Picture {
            pixels: Pixels::Rgb(image),
            dpi: POINTS_PER_INCH,
        };
        let areas = [
            [45.0, 45.0, 55.0, 55.0],
            [-5.0, 90.0, 200.0, 300.0],
            [5.0, 5.0, 1.0, 1.0],
        ];
        let painted = picture.without_areas(areas.into_iter()).rgb();
        assert!(painted.pixels().all(|pixel| *pixel == Rgb([10, 200, 10])));
    }

    #[test]
    fn only_paper_and_noise_is_an_empty_page() {
        let noise =
            GrayImage::from_fn(200, 200, |x, y| Luma([235 + ((x * 7 + y * 13) % 17) as u8]));
        assert!(is_empty(&noise));
        assert!(is_empty(&GrayImage::from_pixel(9, 9, Luma([0]))));
        assert!(!is_empty(&lines(0.0)));
    }
}
