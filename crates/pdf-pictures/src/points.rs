//! The points of a picture before they are compressed.

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{RgbImage, RgbaImage};

/// High, because the points are compressed for the second time.
pub const QUALITY: u8 = 90;

pub fn compressed(photo: &RgbImage, quality: u8) -> Option<Vec<u8>> {
    let mut file = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut file, quality);
    photo.write_with_encoder(encoder).ok()?;
    file.shrink_to_fit();
    Some(file)
}

pub fn smaller(mut photo: RgbImage, (width, height): (u32, u32)) -> RgbImage {
    // The good way needs 16 bytes for each point of the new rows, and this one nothing.
    if photo.width() > 2 * width && photo.height() > 2 * height {
        photo = imageops::thumbnail(&photo, 2 * width, 2 * height);
    }
    imageops::resize(&photo, width, height, FilterType::Triangle)
}

/// In the same memory, because a photo can have 100 million points.
pub fn without_alpha(picture: RgbaImage) -> Option<RgbImage> {
    let (width, height) = picture.dimensions();
    let mut points = picture.into_raw();
    let count = points.len() / 4;
    for at in 0..count {
        points.copy_within(4 * at..4 * at + 3, 3 * at);
    }
    points.truncate(3 * count);
    RgbImage::from_raw(width, height, points)
}

/// A program that takes the background of a picture away often leaves its colors
/// there.
pub fn clear(picture: &mut RgbaImage) {
    let width = picture.width() as usize;
    let hidden: Vec<_> = picture.pixels().map(|point| point.0[3] == 0).collect();
    if hidden.contains(&true) {
        let row = |y: usize| &hidden[y * width..][..width];
        let points = picture.as_chunks_mut::<4>().0;
        blank(points, width, |y, flags| flags.copy_from_slice(row(y)));
        let points = picture.pixels_mut().zip(hidden);
        for (point, _) in points.filter(|(_, is_hidden)| *is_hidden) {
            point.0[3] = 0;
        }
    }
}

/// Gives each hidden point the color of one beside them, so that a JPEG file has no
/// hard edge there. `find` changes the flags for a row into those for the next one.
pub fn blank(points: &mut [[u8; 4]], width: usize, mut find: impl FnMut(usize, &mut [bool])) {
    let mut hidden = vec![false; width];
    let mut last = None;
    for y in 0..points.len() / width.max(1) {
        let row = y * width..(y + 1) * width;
        find(y, &mut hidden);
        let Some(first) = hidden.iter().position(|it| !it) else {
            if let Some(color) = last {
                points[row].fill(color);
            }
            continue;
        };
        if last.is_none() {
            let color = points[row.start + first];
            points[..row.start].fill(color);
        }
        last = Some(blank_row(&mut points[row], &hidden, first));
    }
    if last.is_none() {
        points.fill([128, 128, 128, 255]);
    }
}

/// Returns the last color of the row.
fn blank_row(row: &mut [[u8; 4]], hidden: &[bool], first: usize) -> [u8; 4] {
    let mut last = row[first];
    let mut x = 0;
    while let Some(start) = hidden[x..].iter().position(|it| *it) {
        let start = x + start;
        let end = hidden[start..].iter().position(|it| !it);
        let end = end.map_or(row.len(), |end| start + end);
        if start > 0 {
            last = row[start - 1];
        }
        let after = row.get(end).copied().unwrap_or(last);
        let middle = start.midpoint(end);
        row[start..middle].fill(last);
        row[middle..end].fill(after);
        x = end;
    }
    row[row.len() - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_points_get_the_color_beside_them() {
        let color = |it: u8| [it, it, it, 255];
        let mut points = [1, 9, 9, 9, 9, 2, 9, 9, 3, 9, 9, 9].map(color);
        let hidden = points.map(|it| it[0] == 9);
        blank(&mut points, 6, |y, row| {
            row.copy_from_slice(&hidden[6 * y..][..6])
        });
        assert_eq!(points, [1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 3, 3].map(color));
        // The first row has none.
        let mut points = [9, 9, 9, 4].map(color);
        let hidden = points.map(|it| it[0] == 9);
        blank(&mut points, 2, |y, row| {
            row.copy_from_slice(&hidden[2 * y..][..2])
        });
        assert_eq!(points, [4; 4].map(color));
        let mut points = [9; 4].map(color);
        blank(&mut points, 2, |_, row| row.fill(true));
        assert!(!points.contains(&color(9)));
    }
}
