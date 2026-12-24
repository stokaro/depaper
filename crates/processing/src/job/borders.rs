//! Dark borders and shadows at the edges of a scan: the lid of the scanner
//! beside a small or tilted sheet, and the fold of a book.
//!
//! A dark area can also be a part of the page, with light words in it. So an
//! area goes only if nothing stands in it, and in case of doubt it stays.

use image::{GrayImage, Luma, RgbImage};

/// The picture is divided into cells with a side of about one millimeter. No
/// line of a table and no letter of a usual size fills one.
const CELLS_PER_INCH: f32 = 25.0;

/// How much the values inside a cell without ink differ. The first and the
/// last twentieth of them do not count, because of dust.
const PLAIN: u8 = 60;

/// How much darker than the paper a border is, and the edge of one.
const DARKER: u8 = 40;
const A_LITTLE_DARKER: u8 = 20;

/// The lid and a shadow are gray. The channels of another color differ more.
const GRAY: usize = 30;

/// A border covers at least this part of one side of the picture.
const PART_OF_SIDE: usize = 8;

/// A larger light spot inside of a dark area can be a word.
const LARGEST_DUST: usize = 2;

/// How many cells the edge of a border can reach into the page.
const EDGE: usize = 2;

struct Cell {
    level: u8,
    is_plain: bool,
    is_gray: bool,
}

struct Grid {
    /// The side of a cell in pixels.
    side: usize,
    columns: usize,
    rows: usize,
    cells: Vec<Cell>,
}

impl Grid {
    fn of(image: &GrayImage, colors: Option<&RgbImage>, dpi: f32) -> Self {
        let side = (dpi / CELLS_PER_INCH).round().max(4.0) as usize;
        let (width, height) = (image.width() as usize, image.height() as usize);
        let (columns, rows) = (width.div_ceil(side), height.div_ceil(side));
        let mut cells = Vec::with_capacity(columns * rows);
        let mut values = Vec::with_capacity(side * side);
        for (row, column) in (0..rows).flat_map(|row| (0..columns).map(move |x| (row, x))) {
            values.clear();
            let mut sums = [0_usize; 3];
            let xs = span(column, side, width);
            for y in span(row, side, height) {
                let (start, end) = (y * width + xs.start, y * width + xs.end);
                values.extend_from_slice(&image.as_raw()[start..end]);
                let colors = colors.map_or(&[][..], |colors| &colors.as_raw()[start * 3..end * 3]);
                for pixel in colors.as_chunks::<3>().0 {
                    for (sum, value) in sums.iter_mut().zip(pixel) {
                        *sum += usize::from(*value);
                    }
                }
            }
            values.sort_unstable();
            let count = values.len();
            let averages = sums.map(|sum| sum / count);
            let [red, green, blue] = averages;
            let difference = red.max(green).max(blue) - red.min(green).min(blue);
            cells.push(Cell {
                level: values[count / 2],
                is_plain: values[count - 1 - count / 20] - values[count / 20] <= PLAIN,
                is_gray: difference <= GRAY,
            });
        }
        Self {
            side,
            columns,
            rows,
            cells,
        }
    }

    /// This cell and the ones around it, up to a distance.
    fn around(&self, cell: usize, distance: usize) -> impl Iterator<Item = usize> + use<> {
        let columns = self.columns;
        let (row, column) = (cell / columns, cell % columns);
        let xs = column.saturating_sub(distance)..=(column + distance).min(columns - 1);
        let ys = row.saturating_sub(distance)..=(row + distance).min(self.rows - 1);
        ys.flat_map(move |row| xs.clone().map(move |column| row * columns + column))
    }

    /// Divides the cells with this property into areas that hang together. The
    /// result has the area of each cell, and the size of each area.
    fn areas(&self, is_member: impl Fn(usize) -> bool) -> (Vec<Option<usize>>, Vec<usize>) {
        let (mut areas, mut sizes) = (vec![None; self.cells.len()], Vec::new());
        let mut open = Vec::new();
        for first in 0..self.cells.len() {
            if areas[first].is_some() || !is_member(first) {
                continue;
            }
            let area = sizes.len();
            areas[first] = Some(area);
            open.push(first);
            let mut size = 0;
            while let Some(cell) = open.pop() {
                size += 1;
                for next in self.around(cell, 1) {
                    if areas[next].is_none() && is_member(next) {
                        areas[next] = Some(area);
                        open.push(next);
                    }
                }
            }
            sizes.push(size);
        }
        (areas, sizes)
    }

    /// Whether these cells cover enough of one side of the picture.
    fn is_along_a_side(&self, is_member: impl Fn(usize) -> bool) -> bool {
        let (columns, rows) = (self.columns, self.rows);
        let covers = |side: &mut dyn Iterator<Item = usize>, length: usize| {
            side.filter(|cell| is_member(*cell)).count() * PART_OF_SIDE >= length
        };
        covers(&mut (0..columns), columns)
            || covers(&mut ((rows - 1) * columns..rows * columns), columns)
            || covers(&mut (0..rows).map(|row| row * columns), rows)
            || covers(&mut (0..rows).map(|row| (row + 1) * columns - 1), rows)
    }

    /// The cells of an area, together with the dust in it, if it is a border.
    fn border(&self, is_member: impl Fn(usize) -> bool, paper: u8) -> Option<Vec<usize>> {
        if !self.is_along_a_side(&is_member) {
            return None;
        }
        let (others, sizes) = self.areas(|cell| !is_member(cell));
        let page = (0..sizes.len()).max_by_key(|area| sizes[*area])?;
        let mut spots = sizes.iter().enumerate().filter(|(area, _)| *area != page);
        if spots.any(|(_, size)| *size > LARGEST_DUST) {
            return None;
        }
        // Beside a border there is paper. A dark photo has none.
        let is_paper = |cell: &usize| {
            let Cell {
                level, is_plain, ..
            } = self.cells[*cell];
            others[*cell] == Some(page) && is_plain && level.abs_diff(paper) <= DARKER
        };
        let all = 0..self.cells.len();
        let count = all.clone().filter(is_paper).count();
        let has_page = count * 4 >= sizes[page] && count * 20 >= self.cells.len();
        has_page.then(|| all.filter(|cell| others[*cell] != Some(page)).collect())
    }
}

fn span(index: usize, side: usize, most: usize) -> std::ops::Range<usize> {
    index * side..((index + 1) * side).min(most)
}

/// The pixels of dark borders and shadows. `paper` is the brightness of the
/// paper.
pub fn find(image: &GrayImage, colors: Option<&RgbImage>, dpi: f32, paper: u8) -> Vec<(u32, u32)> {
    let grid = Grid::of(image, colors, dpi);
    let is_dark = |cell: usize| {
        let cell = &grid.cells[cell];
        cell.is_plain && cell.is_gray && cell.level < paper.saturating_sub(DARKER)
    };
    let (areas, sizes) = grid.areas(is_dark);
    let mut is_border = vec![false; grid.cells.len()];
    for area in 0..sizes.len() {
        let border = grid.border(|cell| areas[cell] == Some(area), paper);
        for cell in border.unwrap_or_default() {
            is_border[cell] = true;
        }
    }
    pixels(image, &grid, &is_border, paper)
}

/// All pixels of these cells, and what belongs to the border in the cells
/// beside them.
fn pixels(image: &GrayImage, grid: &Grid, is_border: &[bool], paper: u8) -> Vec<(u32, u32)> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    // The darkest border near each cell of the page. Ink in a shadow is darker
    // than the shadow, and it stays.
    let mut near = vec![None::<u8>; grid.cells.len()];
    let mut found = Vec::new();
    let mut darkest = None::<u8>;
    for cell in (0..grid.cells.len()).filter(|cell| is_border[*cell]) {
        let level = grid.cells[cell].level;
        darkest = Some(darkest.map_or(level, |known| known.min(level)));
        for other in grid.around(cell, EDGE).filter(|other| !is_border[*other]) {
            near[other] = Some(near[other].map_or(level, |known| known.min(level)));
        }
        for y in span(cell / grid.columns, grid.side, height) {
            let xs = span(cell % grid.columns, grid.side, width);
            found.extend(xs.map(|x| (x as u32, y as u32)));
        }
    }
    // Beside a tilted sheet, the border ends in a line along the side of the
    // picture that is thinner than a cell.
    let is_at_side = |cell: usize| {
        let (row, column) = (cell / grid.columns, cell % grid.columns);
        row.min(column) < EDGE || (grid.rows - row).min(grid.columns - column) <= EDGE
    };
    for cell in (0..near.len()).filter(|cell| !is_border[*cell] && is_at_side(*cell)) {
        near[cell] = near[cell].or(darkest);
    }
    let mut is_found = vec![false; width * height];
    let mut next = 0;
    while let Some((x, y)) = found.get(next).copied() {
        next += 1;
        let beside = [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ];
        for (x, y) in beside {
            let (column, row) = (x as usize, y as usize);
            if column >= width || row >= height {
                continue;
            }
            let cell = row / grid.side * grid.columns + column / grid.side;
            // The cells of the border have no such value.
            let Some(level) = near[cell] else {
                continue;
            };
            let Luma([value]) = *image.get_pixel(x, y);
            let belongs = value >= level.saturating_sub(DARKER)
                && value < paper.saturating_sub(A_LITTLE_DARKER);
            if belongs && !std::mem::replace(&mut is_found[row * width + column], true) {
                found.push((x, y));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    const PAPER: u8 = 240;

    /// A page of 8 x 10 inches with 100 dpi, and dark stripes in place of lines
    /// of text.
    fn page() -> GrayImage {
        GrayImage::from_fn(800, 1000, |x, y| {
            let is_line = (100..700).contains(&x) && (100..900).contains(&y) && y % 20 < 8;
            Luma([if is_line && x % 6 < 4 { 30 } else { PAPER }])
        })
    }

    /// The page with other values at some places.
    fn covered(cover: impl Fn(u32, u32) -> Option<u8>) -> GrayImage {
        let mut image = page();
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            if let Some(value) = cover(x, y) {
                *pixel = Luma([value]);
            }
        }
        image
    }

    fn painted(mut image: GrayImage) -> GrayImage {
        for (x, y) in find(&image, None, 100.0, PAPER) {
            image.put_pixel(x, y, Luma([PAPER]));
        }
        image
    }

    #[test]
    fn a_page_without_a_border_stays() {
        assert_eq!(find(&page(), None, 100.0, PAPER), []);
        // A line of a table reaches the edge, and a small mark does too.
        let image = covered(|x, y| ((500..503).contains(&y) || x < 40 && y < 40).then_some(0));
        assert_eq!(find(&image, None, 100.0, PAPER), []);
    }

    #[test]
    fn the_lid_beside_a_sheet_goes_and_the_lines_stay() {
        // It begins close to the lines and has dust.
        let image = covered(|x, y| {
            let is_dust = (750..752).contains(&x) && y % 90 < 2;
            (x > 701 || y > 930).then_some(if is_dust { 250 } else { 35 })
        });
        assert!(painted(image) == page());
        // The sheet is tilted, so the lid is a wedge on each side.
        let image = covered(|x, y| {
            let is_beside = y < x / 20 || x < (1000 - y) / 20 || x > 800 - y / 20;
            is_beside.then_some(35)
        });
        assert!(painted(image) == page());
    }

    #[test]
    fn a_shadow_goes_except_its_lightest_part() {
        let image = covered(|x, _| (x < 90).then(|| 30 + (x * 210 / 90) as u8));
        let result = painted(image);
        for (after, before) in result.pixels().zip(page().pixels()) {
            assert!(after == before || before[0] == PAPER && after[0] >= PAPER - DARKER);
        }
    }

    #[test]
    fn a_dark_area_with_light_words_stays() {
        let image = covered(|x, y| {
            let is_word = (40..60).contains(&y) && (100..180).contains(&x) && x % 6 < 3;
            (y < 90).then_some(if is_word { 240 } else { 20 })
        });
        assert_eq!(find(&image, None, 100.0, PAPER), []);
    }

    #[test]
    fn a_dark_picture_and_a_colored_area_stay() {
        let mut image = GrayImage::from_pixel(800, 1000, Luma([25]));
        for (x, y) in (300..340).flat_map(|y| (300..340).map(move |x| (x, y))) {
            image.put_pixel(x, y, Luma([PAPER]));
        }
        assert_eq!(find(&image, None, 100.0, PAPER), []);

        let image = covered(|x, _| (x >= 740).then_some(60));
        let count = |color: [u8; 3]| {
            let colors = RgbImage::from_fn(800, 1000, |x, y| {
                let Luma([value]) = *image.get_pixel(x, y);
                Rgb(if x >= 740 { color } else { [value; 3] })
            });
            find(&image, Some(&colors), 100.0, PAPER).len()
        };
        assert_eq!(count([20, 40, 160]), 0);
        assert_eq!(count([60, 62, 66]), 60 * 1000);
    }

    #[test]
    fn a_tiny_picture_has_no_border() {
        for (width, height) in [(1, 1), (3, 200)] {
            let image = GrayImage::from_pixel(width, height, Luma([0]));
            assert_eq!(find(&image, None, 300.0, PAPER), []);
        }
    }
}
