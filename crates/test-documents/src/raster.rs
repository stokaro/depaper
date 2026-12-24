//! Pictures of pages, as a scanner would make them.

use ab_glyph::{Font, PxScale, point};

use crate::sheet::Sheet;

/// One byte for each pixel, 0 is black.
#[derive(Clone)]
pub(crate) struct Picture {
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub pixels: Vec<u8>,
}

impl Picture {
    pub fn of(sheet: &Sheet, dpi: u32) -> Self {
        let scale = dpi as f32 / 72.0;
        let mut picture = Self::white(
            (sheet.width * scale).round() as u32,
            (sheet.height * scale).round() as u32,
            dpi,
        );
        for [left, top, width, height] in &sheet.bars {
            for y in (top * scale).round() as u32..((top + height) * scale).round() as u32 {
                for x in (left * scale).round() as u32..((left + width) * scale).round() as u32 {
                    picture.darken(x, y, 1.0);
                }
            }
        }
        for run in &sheet.runs {
            let font = run.typeface.font();
            let em = font.units_per_em().expect("the font has a size");
            let factor = run.size * scale / em;
            let size = PxScale::from(factor * font.height_unscaled());
            let mut x = run.left * scale;
            for letter in run.text.chars() {
                let id = font.glyph_id(letter);
                let glyph = id.with_scale_and_position(size, point(x, run.baseline * scale));
                if let Some(outline) = font.outline_glyph(glyph) {
                    let bounds = outline.px_bounds();
                    outline.draw(|dx, dy, ink| {
                        picture.darken(bounds.min.x as u32 + dx, bounds.min.y as u32 + dy, ink);
                    });
                }
                x += font.h_advance_unscaled(id) * factor;
            }
        }
        picture
    }

    pub fn white(width: u32, height: u32, dpi: u32) -> Self {
        Self {
            width,
            height,
            dpi,
            pixels: vec![255; width as usize * height as usize],
        }
    }

    pub fn size_in_points(&self) -> (f32, f32) {
        let scale = 72.0 / self.dpi as f32;
        (self.width as f32 * scale, self.height as f32 * scale)
    }

    fn darken(&mut self, x: u32, y: u32, ink: f32) {
        if x < self.width && y < self.height {
            let pixel = &mut self.pixels[(y * self.width + x) as usize];
            *pixel = (f32::from(*pixel) * (1.0 - ink.clamp(0.0, 1.0))).round() as u8;
        }
    }

    /// Grayish paper, dark gray ink and the light noise of a sensor.
    pub fn scanned(mut self) -> Self {
        let mut random = Random::new(1);
        for pixel in &mut self.pixels {
            let noise = (random.next() % 9) as i32 - 4;
            *pixel = (38 + i32::from(*pixel) * 206 / 255 + noise).clamp(0, 255) as u8;
        }
        self
    }

    /// Black dots of one or two pixels at random places.
    pub fn with_dots(mut self, count: u32) -> Self {
        let mut random = Random::new(2);
        for _ in 0..count {
            let x = random.next() as u32 % self.width;
            let y = random.next() as u32 % self.height;
            let size = 1 + random.next() as u32 % 2;
            for (x, y) in (0..size).flat_map(|dy| (0..size).map(move |dx| (x + dx, y + dy))) {
                self.darken(x, y, 1.0);
            }
        }
        self
    }

    /// Only black and white.
    pub fn black_and_white(mut self) -> Self {
        for pixel in &mut self.pixels {
            *pixel = if *pixel < 128 { 0 } else { 255 };
        }
        self
    }

    /// Turns the picture clockwise by a quarter.
    pub fn turned(&self) -> Self {
        let mut turned = Self::white(self.height, self.width, self.dpi);
        for y in 0..self.height {
            for x in 0..self.width {
                turned.pixels[(x * turned.width + self.height - 1 - y) as usize] =
                    self.pixels[(y * self.width + x) as usize];
            }
        }
        turned
    }

    /// Everything to the right of and below this place, in points, is as dark
    /// as the lid of the scanner. The sheet was smaller than the glass.
    pub fn on_dark_lid(mut self, right: f32, bottom: f32) -> Self {
        let scale = self.dpi as f32 / 72.0;
        let (right, bottom) = ((right * scale) as u32, (bottom * scale) as u32);
        for y in 0..self.height {
            let from = if y < bottom { right } else { 0 };
            for x in from..self.width {
                self.darken(x, y, 1.0);
            }
        }
        self
    }

    /// The paper becomes darker toward the left edge, as in the fold of a book.
    pub fn with_shadow(mut self, width: f32) -> Self {
        let width = width * self.dpi as f32 / 72.0;
        for y in 0..self.height {
            for x in 0..width as u32 {
                self.darken(x, y, 0.9 * (1.0 - x as f32 / width));
            }
        }
        self
    }

    /// The page has this color between two heights, and the words there are
    /// white.
    pub fn with_dark_bar(mut self, top: f32, bottom: f32, color: u8) -> Self {
        let start = |height: f32| (height * self.dpi as f32 / 72.0) as usize * self.width as usize;
        let place = start(top)..start(bottom).min(self.pixels.len());
        for pixel in &mut self.pixels[place] {
            let light = u32::from(255 - *pixel) * u32::from(255 - color) / 255;
            *pixel = color + light as u8;
        }
        self
    }

    /// Lines that fall by one part in 25, over the whole width.
    pub fn with_slanted_lines(mut self, tops: impl IntoIterator<Item = f32>) -> Self {
        let scale = self.dpi as f32 / 72.0;
        for top in tops {
            for x in 0..self.width {
                let y = (top * scale) as u32 + x / 25;
                for y in y..y + (1.5 * scale) as u32 {
                    self.darken(x, y, 1.0);
                }
            }
        }
        self
    }

    /// Turns the picture clockwise by three degrees around its middle, as a
    /// sheet lies in a feeder.
    pub fn tilted(&self) -> Self {
        self.tilted_beside(255)
    }

    /// The same with this color beside the sheet.
    pub fn tilted_beside(&self, outside: u8) -> Self {
        // Fixed values, because the result of `sin` can differ between systems.
        const SINE: f64 = 0.052_335_956_242_943_835;
        const COSINE: f64 = 0.998_629_534_754_573_9;
        let mut tilted = Self::white(self.width, self.height, self.dpi);
        let (cx, cy) = (f64::from(self.width) / 2.0, f64::from(self.height) / 2.0);
        let pixel = |x: f64, y: f64| {
            if x < 0.0 || y < 0.0 || x >= f64::from(self.width) || y >= f64::from(self.height) {
                f64::from(outside)
            } else {
                f64::from(self.pixels[(y as u32 * self.width + x as u32) as usize])
            }
        };
        for y in 0..self.height {
            for x in 0..self.width {
                let (dx, dy) = (f64::from(x) + 0.5 - cx, f64::from(y) + 0.5 - cy);
                let from_x = dx * COSINE + dy * SINE + cx - 0.5;
                let from_y = dy * COSINE - dx * SINE + cy - 0.5;
                let (left, top) = (from_x.floor(), from_y.floor());
                let (right, bottom) = (from_x - left, from_y - top);
                let upper = pixel(left, top) * (1.0 - right) + pixel(left + 1.0, top) * right;
                let lower =
                    pixel(left, top + 1.0) * (1.0 - right) + pixel(left + 1.0, top + 1.0) * right;
                tilted.pixels[(y * self.width + x) as usize] =
                    (upper * (1.0 - bottom) + lower * bottom).round() as u8;
            }
        }
        tilted
    }
}

/// The same numbers on every system (SplitMix64).
pub(crate) struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }
}
