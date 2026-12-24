//! Dark borders and shadows at the edges of a scan: the lid of the scanner
//! beside a small or tilted sheet, and the fold of a book.
//!
//! A dark area can also be a part of the page, with light words in it. So an
//! area goes only if nothing stands in it, and in case of doubt it stays.
//!
//! The search uses a small copy of the picture. Its pixels are called tiles
//! here. A tile is a square with a side of about a quarter of a millimeter, so
//! a letter of a usual size has several of them. A cell has 16 tiles.

use std::ops::Range;

use image::{ImageBuffer, Pixel};

const TILES_PER_INCH: f32 = 100.0;
/// A file can name a wrong resolution, and the memory has a limit.
const MOST_TILES: f32 = 8e6;
/// The side of a cell in tiles. No line of a table and no stroke of a usual
/// letter fills one.
const CELL: usize = 4;

/// How much the tiles of a cell without ink differ.
const PLAIN: u8 = 30;
/// How much darker than the paper a border is, and the edge of one.
const DARKER: u8 = 40;
const A_LITTLE_DARKER: u8 = 20;
/// What is darker than a border by more than this is ink.
const INK: u8 = 30;
/// What is lighter than a border by more than this can be a letter in it.
const FAINT: u8 = 25;
/// How much lighter the next cell of a shadow can be. A higher step belongs to
/// something else.
const STEP: u8 = 45;
/// The lid of a scanner is at least as dark as this.
const LID: u8 = 60;
/// The lid and a shadow are gray. The channels of another color differ more.
const GRAY: u64 = 15;

/// How many cells the edge of a border can reach into the page.
const EDGE: usize = 2;
/// A light spot with this many tiles in one direction can be a letter. A
/// smaller one is dust.
const LETTER: usize = 4;
/// A light area with more than this part of the picture is a sheet of paper.
const PART_OF_SHEET: usize = 50;

/// Who sees the picture without the borders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reader {
    /// The text recognition. It does not miss an area without words.
    Recognition,
    /// Somebody who opens the archive file. An empty dark area can be a photo,
    /// a letterhead or a redaction, so only the lid of a scanner goes: it is
    /// nearly black and runs along a whole side of the picture.
    Person,
}

/// Rows and columns of tiles or cells. The places are counted row by row.
#[derive(Clone, Copy)]
struct Grid {
    columns: usize,
    rows: usize,
}

impl Grid {
    fn count(self) -> usize {
        self.columns * self.rows
    }

    /// This place and the ones around it, up to a distance.
    fn around(self, place: usize, distance: usize) -> impl Iterator<Item = usize> {
        let (row, column) = (place / self.columns, place % self.columns);
        let columns = column.saturating_sub(distance)..(column + distance + 1).min(self.columns);
        let rows = row.saturating_sub(distance)..(row + distance + 1).min(self.rows);
        rows.flat_map(move |row| columns.clone().map(move |x| row * self.columns + x))
    }

    /// The places that share a side with this one.
    fn beside(self, place: usize) -> impl Iterator<Item = usize> {
        let (row, column) = (place / self.columns, place % self.columns);
        let all = [
            (row > 0).then(|| place - self.columns),
            (column > 0).then(|| place - 1),
            (column + 1 < self.columns).then_some(place + 1),
            (row + 1 < self.rows).then_some(place + self.columns),
        ];
        all.into_iter().flatten()
    }

    /// Whether the place is this close to a side of the picture.
    fn is_at_side(self, place: usize, distance: usize) -> bool {
        let (row, column) = (place / self.columns, place % self.columns);
        row.min(column) < distance || (self.rows - row).min(self.columns - column) <= distance
    }
}

/// Goes on from these places to all that belong to them.
fn spread<I: Iterator<Item = usize>>(
    starts: impl IntoIterator<Item = usize>,
    neighbors: impl Fn(usize) -> I,
    belongs: impl Fn(usize, usize) -> bool,
    is_seen: &mut [bool],
) -> Vec<usize> {
    let mut all: Vec<_> = starts.into_iter().collect();
    for start in &all {
        is_seen[*start] = true;
    }
    let mut next = 0;
    while let Some(place) = all.get(next).copied() {
        next += 1;
        for other in neighbors(place) {
            if !is_seen[other] && belongs(place, other) {
                is_seen[other] = true;
                all.push(other);
            }
        }
    }
    all
}

/// The part of a row or column of pixels that one tile covers.
fn span(index: usize, side: usize, most: usize) -> Range<usize> {
    index * side..((index + 1) * side).min(most)
}

struct Small {
    /// The side of a tile in pixels.
    side: usize,
    tiles: Grid,
    /// The brightness of each tile.
    levels: Vec<u8>,
    cells: Grid,
    /// The brightness of each cell, if nothing stands in it.
    plain: Vec<Option<u8>>,
    is_gray: Vec<bool>,
}

impl Small {
    fn of<P: Pixel<Subpixel = u8>>(image: &ImageBuffer<P, Vec<u8>>, dpi: f32) -> Self {
        let (width, height) = (image.width() as usize, image.height() as usize);
        let least = (width as f32 * height as f32 / MOST_TILES).sqrt().ceil();
        let side = (dpi / TILES_PER_INCH).round().max(least).max(1.0) as usize;
        let grid = |side: usize| Grid {
            columns: width.div_ceil(side),
            rows: height.div_ceil(side),
        };
        let (tiles, cells) = (grid(side), grid(side * CELL));
        let mut levels = Vec::with_capacity(tiles.count());
        let mut colors = vec![[0_u64; 3]; cells.count()];
        let mut sums = vec![0_u64; tiles.columns];
        for row in 0..tiles.rows {
            sums.fill(0);
            let ys = span(row, side, height);
            for (y, x) in ys.clone().flat_map(|y| (0..width).map(move |x| (y, x))) {
                let pixel = image.get_pixel(x as u32, y as u32);
                sums[x / side] += u64::from(pixel.to_luma()[0]);
                let cell = row / CELL * cells.columns + x / side / CELL;
                for (sum, value) in colors[cell].iter_mut().zip(pixel.channels()) {
                    *sum += u64::from(*value);
                }
            }
            for (column, sum) in sums.iter().enumerate() {
                let count = ys.len() * span(column, side, width).len();
                levels.push((sum / count as u64) as u8);
            }
        }
        let mut plain = Vec::with_capacity(cells.count());
        let mut is_gray = Vec::with_capacity(cells.count());
        let mut values = Vec::with_capacity(CELL * CELL);
        for (cell, [red, green, blue]) in colors.into_iter().enumerate() {
            let (row, column) = (cell / cells.columns, cell % cells.columns);
            values.clear();
            for y in span(row, CELL, tiles.rows) {
                let xs = span(column, CELL, tiles.columns);
                values.extend_from_slice(&levels[y * tiles.columns..][xs]);
            }
            values.sort_unstable();
            let is_plain = values[values.len() - 1] - values[0] <= PLAIN;
            // In a shadow, there can be a part of a dark letter in the cell.
            plain.push(is_plain.then_some(values[values.len() * 3 / 4]));
            let pixels =
                span(row, side * CELL, height).len() * span(column, side * CELL, width).len();
            let difference = red.max(green).max(blue) - red.min(green).min(blue);
            is_gray.push(P::CHANNEL_COUNT == 1 || difference <= GRAY * pixels as u64);
        }
        Self {
            side,
            tiles,
            levels,
            cells,
            plain,
            is_gray,
        }
    }

    fn cell_of(&self, tile: usize) -> usize {
        let (row, column) = (tile / self.tiles.columns, tile % self.tiles.columns);
        row / CELL * self.cells.columns + column / CELL
    }

    /// The dark cells without anything in them, and how dark they are.
    fn dark_cells(&self, paper: u8, reader: Reader) -> Vec<(usize, u8)> {
        let level = |cell: usize| {
            let is_dark = |level: &u8| self.is_gray[cell] && *level < paper.saturating_sub(DARKER);
            self.plain[cell].filter(is_dark)
        };
        let darkest = match reader {
            // The recognition takes a lighter area for paper.
            Reader::Recognition => paper / 5 * 3,
            Reader::Person => LID,
        };
        let is_core = |cell: &usize| level(*cell).is_some_and(|level| level <= darkest);
        let belongs = |cell: usize, next: usize| {
            let Some((level, next)) = level(cell).zip(level(next)) else {
                return false;
            };
            reader == Reader::Recognition && next <= level.saturating_add(STEP)
        };
        let cells = spread(
            (0..self.cells.count()).filter(is_core),
            |cell| self.cells.around(cell, 1),
            belongs,
            &mut vec![false; self.cells.count()],
        );
        let cells = cells.into_iter().map(|cell| (cell, level(cell)));
        cells
            .filter_map(|(cell, level)| Some((cell, level?)))
            .collect()
    }

    /// How dark the border is at each cell that it can reach.
    fn reach(&self, dark: &[(usize, u8)]) -> Vec<Option<u8>> {
        let mut levels = vec![None; self.cells.count()];
        for (cell, level) in dark {
            levels[*cell] = Some(*level);
        }
        let darkest = dark.iter().map(|(_, level)| *level).min();
        let level = |cell: usize| {
            // A shadow has about the same level in the nearest cells.
            let nearest = (0..=EDGE).find_map(|distance| {
                let near = self.cells.around(cell, distance);
                let (sum, count) = near
                    .filter_map(|near| levels[near])
                    .fold((0, 0), |(sum, count), level| {
                        (sum + u32::from(level), count + 1)
                    });
                (count > 0).then(|| (sum / count) as u8)
            });
            // Beside a tilted sheet, the border ends in a line along the side
            // of the picture that is thinner than a cell.
            nearest.or_else(|| darkest.filter(|_| self.cells.is_at_side(cell, EDGE)))
        };
        (0..self.cells.count()).map(level).collect()
    }

    /// A line that touches a border is thinner. There is no paper outside of
    /// the picture.
    fn is_thick(&self, tile: usize, limit: u8) -> bool {
        const SIDE: isize = 3;
        let columns = self.tiles.columns as isize;
        let (row, column) = (tile as isize / columns, tile as isize % columns);
        let is_dark = |row: isize, column: isize| {
            let is_inside =
                (0..self.tiles.rows as isize).contains(&row) && (0..columns).contains(&column);
            !is_inside || self.levels[(row * columns + column) as usize] < limit
        };
        let is_square = |top: isize, left: isize| {
            (top..top + SIDE).all(|row| (left..left + SIDE).all(|column| is_dark(row, column)))
        };
        (row - SIDE + 1..=row)
            .any(|top| (column - SIDE + 1..=column).any(|left| is_square(top, left)))
    }

    /// Whether these tiles cover enough of one side of the picture.
    fn is_along_a_side(&self, border: &[usize], reader: Reader) -> bool {
        let Grid { columns, rows } = self.tiles;
        let (mut across, mut down) = ([0; 2], [0; 2]);
        for tile in border {
            let (row, column) = (tile / columns, tile % columns);
            across[0] += usize::from(row == 0);
            across[1] += usize::from(row == rows - 1);
            down[0] += usize::from(column == 0);
            down[1] += usize::from(column == columns - 1);
        }
        let is_enough = |count: usize, side: usize| match reader {
            Reader::Recognition => count * 8 >= side,
            Reader::Person => count * 4 >= side * 3,
        };
        across.into_iter().any(|count| is_enough(count, columns))
            || down.into_iter().any(|count| is_enough(count, rows))
    }

    /// Beside a border there is paper. Beside the dark part of a photo there is
    /// the rest of it.
    fn is_beside_paper(&self, border: &[usize], paper: u8) -> bool {
        let mut is_border = vec![false; self.cells.count()];
        for tile in border {
            is_border[self.cell_of(*tile)] = true;
        }
        let (mut count, mut all) = (0, 0);
        for cell in (0..self.cells.count()).filter(|cell| !is_border[*cell]) {
            if self.cells.around(cell, 1).any(|near| is_border[near]) {
                let level = self.plain[cell];
                count += usize::from(level.is_some_and(|level| level.abs_diff(paper) <= DARKER));
                all += 1;
            }
        }
        all > 0 && count * 3 >= all
    }

    /// Whether something stands in the border that can be a letter. It can be so
    /// close to the page that only a thin dark line is between them, and it can
    /// be nearly as dark as the border. So no limit between dark and light may
    /// show one.
    fn has_light_spot(&self, border: &[usize], reach: &[Option<u8>], paper: u8) -> bool {
        let mut levels: Vec<_> = border.iter().map(|tile| self.levels[*tile]).collect();
        let tenth = levels.len() / 10;
        let darkest = *levels.select_nth_unstable(tenth).1;
        let step = paper.saturating_sub(darkest) / 4;
        // In a shadow, the paper between dark letters is as light as the border.
        let is_lighter = |tile: usize| {
            let border = reach[self.cell_of(tile)].unwrap_or(darkest);
            self.levels[tile] > border.saturating_add(FAINT)
        };
        (0..4).any(|steps| {
            let is_dark = |tile: usize| match steps {
                0 => !is_lighter(tile),
                _ => self.levels[tile] <= darkest + step * steps,
            };
            let mut is_border = vec![false; self.tiles.count()];
            spread(
                border.iter().copied().filter(|tile| is_dark(*tile)),
                |tile| self.tiles.around(tile, 1),
                |_, next| is_dark(next),
                &mut is_border,
            );
            // Around the inner part of a black letter there is ink.
            let is_of_border = |tile: usize| {
                let level = reach[self.cell_of(tile)].filter(|_| is_border[tile]);
                level.is_some_and(|level| self.levels[tile] >= level.saturating_sub(INK))
            };
            let mut is_seen = vec![false; self.tiles.count()];
            (0..self.tiles.count()).any(|tile| {
                if is_seen[tile] || is_dark(tile) {
                    return false;
                }
                let light = spread(
                    [tile],
                    |tile| self.tiles.beside(tile),
                    |_, next| !is_dark(next),
                    &mut is_seen,
                );
                let lighter: Vec<_> = light
                    .iter()
                    .copied()
                    .filter(|tile| is_lighter(*tile))
                    .collect();
                if !self.is_letter(&lighter) || light.len() * PART_OF_SHEET > self.tiles.count() {
                    return false;
                }
                let edge = light.iter().flat_map(|tile| self.tiles.around(*tile, 1));
                let (mut count, mut all) = (0, 0);
                for tile in edge.filter(|tile| is_dark(*tile)) {
                    count += usize::from(is_of_border(tile));
                    all += 1;
                }
                count * 2 >= all
            })
        })
    }

    fn is_letter(&self, tiles: &[usize]) -> bool {
        if tiles.is_empty() {
            return false;
        }
        let size = |places: &mut dyn Iterator<Item = usize>| {
            let (least, most) = places.fold((usize::MAX, 0), |(least, most), place| {
                (least.min(place), most.max(place))
            });
            most + 1 - least
        };
        size(&mut tiles.iter().map(|tile| tile / self.tiles.columns)) >= LETTER
            || size(&mut tiles.iter().map(|tile| tile % self.tiles.columns)) >= LETTER
    }

    /// The tiles of the borders that can go.
    fn borders(
        &self,
        reach: &[Option<u8>],
        dark: &[(usize, u8)],
        paper: u8,
        reader: Reader,
    ) -> Vec<bool> {
        // Ink in a shadow is a part of the way. Only its pixels stay.
        let belongs = |_, tile: usize| {
            let border = reach[self.cell_of(tile)];
            border.is_some_and(|border| {
                self.levels[tile] < paper.saturating_sub(A_LITTLE_DARKER)
                    && self.is_thick(tile, border.midpoint(paper))
            })
        };
        let mut is_core = vec![false; self.cells.count()];
        for (cell, _) in dark {
            is_core[*cell] = true;
        }
        let all = 0..self.tiles.count();
        let mut is_dark = vec![false; all.len()];
        spread(
            all.clone().filter(|tile| is_core[self.cell_of(*tile)]),
            |tile| self.tiles.around(tile, 1),
            belongs,
            &mut is_dark,
        );
        let (mut is_seen, mut result) = (vec![false; all.len()], vec![false; all.len()]);
        for tile in all {
            if is_seen[tile] || !is_dark[tile] {
                continue;
            }
            let around = |tile| self.tiles.around(tile, 1);
            let border = spread([tile], around, |_, next| is_dark[next], &mut is_seen);
            if self.is_along_a_side(&border, reader)
                && self.is_beside_paper(&border, paper)
                && !self.has_light_spot(&border, reach, paper)
            {
                for tile in border {
                    result[tile] = true;
                }
            }
        }
        self.fill_dust(&mut result);
        result
    }

    /// What is left in a border is smaller than a letter.
    fn fill_dust(&self, is_border: &mut [bool]) {
        let mut is_seen = vec![false; is_border.len()];
        let mut dust = Vec::new();
        for tile in 0..is_border.len() {
            if !is_border[tile] {
                continue;
            }
            for start in self.tiles.beside(tile) {
                if is_seen[start] || is_border[start] {
                    continue;
                }
                let beside = |tile| self.tiles.beside(tile);
                let spot = spread([start], beside, |_, next| !is_border[next], &mut is_seen);
                if !self.is_letter(&spot) {
                    dust.extend(spot);
                }
            }
        }
        for tile in dust {
            is_border[tile] = true;
        }
    }
}

/// Paints the borders with the color of the paper.
pub fn remove<P: Pixel<Subpixel = u8>>(
    image: &mut ImageBuffer<P, Vec<u8>>,
    dpi: f32,
    color: P,
    reader: Reader,
) {
    let paper = color.to_luma()[0];
    let small = Small::of(image, dpi);
    let dark = small.dark_cells(paper, reader);
    if dark.is_empty() {
        return;
    }
    let reach = small.reach(&dark);
    let is_border = small.borders(&reach, &dark, paper, reader);
    let is_beside = |tile: usize| small.tiles.around(tile, 1).any(|near| is_border[near]);
    let (width, height) = (image.width() as usize, image.height() as usize);
    for tile in 0..is_border.len() {
        // The last tile can have a pixel of the border and still be light.
        if !is_beside(tile) {
            continue;
        }
        let border = reach[small.cell_of(tile)].unwrap_or(0);
        let (row, column) = (tile / small.tiles.columns, tile % small.tiles.columns);
        for y in span(row, small.side, height) {
            for x in span(column, small.side, width) {
                let pixel = image.get_pixel_mut(x as u32, y as u32);
                let level = pixel.to_luma()[0];
                let is_ink = level < border.saturating_sub(INK);
                let is_paper = !is_border[tile] && level >= paper.saturating_sub(A_LITTLE_DARKER);
                if !is_ink && !is_paper {
                    *pixel = color;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage};

    use super::*;

    const PAPER: Rgb<u8> = Rgb([240; 3]);
    const LID_COLOR: Rgb<u8> = Rgb([35; 3]);
    const BLACK: Rgb<u8> = Rgb([20; 3]);
    /// The size of the page in millimeters.
    const SIZE: (f32, f32) = (120.0, 90.0);

    /// The letters B, O, A, T, H and E with five columns and seven rows.
    const LETTERS: [[u8; 7]; 6] = [
        [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
    ];

    /// A picture that is drawn in millimeters.
    struct Page {
        dpi: f32,
        image: RgbImage,
    }

    impl Page {
        fn empty(dpi: f32) -> Self {
            let size = |side: f32| (side * dpi / 25.4).round() as u32;
            let image = RgbImage::from_pixel(size(SIZE.0), size(SIZE.1), PAPER);
            Self { dpi, image }
        }

        /// A page with seven lines of text.
        fn new(dpi: f32) -> Self {
            let mut page = Self::empty(dpi);
            for line in 0..7 {
                let top = 15.0 + 9.0 * line as f32;
                page.write(11.0, (15.0, top), 34, BLACK);
            }
            page
        }

        /// Changes each point that gets a color.
        fn paint(&mut self, color: impl Fn(f32, f32, u8) -> Option<Rgb<u8>>) {
            let scale = 25.4 / self.dpi;
            for (x, y, pixel) in self.image.enumerate_pixels_mut() {
                let place = |value: u32| (value as f32 + 0.5) * scale;
                *pixel = color(place(x), place(y), pixel[0]).unwrap_or(*pixel);
            }
        }

        /// Writes letters of this size, from a place at their top left.
        fn write(&mut self, points: f32, (left, top): (f32, f32), count: usize, color: Rgb<u8>) {
            // The usual height of a capital letter.
            let stroke = points * 0.72 / 7.0 * 25.4 / 72.0;
            self.paint(|x, y, _| {
                let (column, row) = ((x - left) / stroke, (y - top) / stroke);
                if column < 0.0 || !(0.0..7.0).contains(&row) || column >= 6.0 * count as f32 {
                    return None;
                }
                let (column, row) = (column as usize, row as usize);
                let letter = LETTERS[column / 6 % LETTERS.len()];
                let bits = u32::from(letter[row]) << 1;
                (bits >> (5 - column % 6) & 1 == 1).then_some(color)
            });
        }

        fn without_borders(&self, reader: Reader) -> RgbImage {
            let mut image = self.image.clone();
            remove(&mut image, self.dpi, PAPER, reader);
            image
        }

        /// How many square millimeters of the picture without borders differ from
        /// this page, and where the first of them is.
        fn difference(&self, changed: &RgbImage) -> (f32, Option<(f32, f32)>) {
            let scale = 25.4 / self.dpi;
            let pixels = self.image.enumerate_pixels().zip(changed.pixels());
            let mut places = pixels
                .filter(|((_, _, before), after)| before[0].abs_diff(after[0]) > 20)
                .map(|((x, y, _), _)| (x as f32 * scale, y as f32 * scale))
                .peekable();
            let first = places.peek().copied();
            (places.count() as f32 * scale * scale, first)
        }
    }

    const READERS: [Reader; 2] = [Reader::Recognition, Reader::Person];

    #[test]
    fn a_page_without_a_border_stays() {
        // A line of a table reaches the edge, and a small mark does too.
        let mut marked = Page::new(150.0);
        marked.paint(|x, y, _| {
            let is_mark = (50.0..50.6).contains(&y) || x < 8.0 && y < 8.0;
            is_mark.then_some(BLACK)
        });
        for page in [Page::empty(150.0), Page::new(150.0), marked] {
            for reader in READERS {
                assert!(page.without_borders(reader) == page.image, "{reader:?}");
            }
        }
    }

    /// The words can be close to the inner side of the bar.
    #[test]
    fn a_dark_bar_with_light_words_stays() {
        #[derive(Clone, Copy, Debug)]
        enum Place {
            Top,
            Bottom,
            Right,
        }
        let (width, height) = SIZE;
        for dpi in [100.0, 150.0, 300.0] {
            for place in [Place::Top, Place::Bottom, Place::Right] {
                for thickness in [4.0, 5.0, 6.0, 7.0] {
                    for points in [9.0, 11.0] {
                        let white = Rgb([250; 3]);
                        for (color, white) in [
                            (BLACK, white),
                            (Rgb([120; 3]), white),
                            (Rgb([20, 40, 140]), white),
                            (BLACK, Rgb([90; 3])),
                        ] {
                            let mut page = Page::new(dpi);
                            page.paint(|x, y, _| {
                                let depth = match place {
                                    Place::Top => y,
                                    Place::Bottom => height - y,
                                    Place::Right => width - x,
                                };
                                (depth < thickness).then_some(color)
                            });
                            let letter = points * 0.72 * 25.4 / 72.0;
                            let margin = (thickness - letter) / 2.0;
                            match place {
                                Place::Top => page.write(points, (20.0, margin), 12, white),
                                Place::Bottom => {
                                    let top = height - thickness + margin;
                                    page.write(points, (20.0, top), 12, white);
                                }
                                Place::Right => {
                                    let left =
                                        width - thickness + (thickness - letter * 5.0 / 7.0) / 2.0;
                                    page.write(points, (left, 30.0), 1, white);
                                }
                            }
                            // The recognition reads a gray picture.
                            let gray = image::DynamicImage::from(page.image.clone()).into_luma8();
                            page.image = image::DynamicImage::from(gray).into_rgb8();
                            for reader in READERS {
                                assert!(
                                    page.without_borders(reader) == page.image,
                                    "{dpi} dpi, {place:?}, {thickness} mm, {points} points, {color:?}, \
                                     {reader:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_lid_beside_a_sheet_goes_and_the_page_stays() {
        let slope = 3_f32.to_radians().tan();
        type IsLid = Box<dyn Fn(f32, f32) -> bool>;
        let lids: [IsLid; 3] = [
            // It begins close to the letters.
            Box::new(|x, _| x > 108.0),
            Box::new(|x, y| x > 108.0 || y > 82.0),
            // The sheet is tilted, so the lid is a wedge on each side.
            Box::new(move |x, y| {
                let (width, height) = SIZE;
                y < x * slope
                    || x < (height - y) * slope
                    || height - y < (width - x) * slope
                    || width - x < y * slope
            }),
        ];
        for dpi in [100.0, 150.0, 300.0] {
            for (index, is_lid) in lids.iter().enumerate() {
                let clean = Page::new(dpi);
                let mut page = Page::new(dpi);
                page.paint(|x, y, _| {
                    let is_dust = ((x + 3.0) % 7.0) < 0.4 && ((y + 4.0) % 9.0) < 0.6;
                    let color = if is_dust { Rgb([200; 3]) } else { LID_COLOR };
                    is_lid(x, y).then_some(color)
                });
                for reader in READERS {
                    // A dark tile beside dust can stay.
                    let (area, first) = clean.difference(&page.without_borders(reader));
                    assert!(
                        area < 0.3,
                        "{dpi} dpi, {index}, {reader:?}: {area} at {first:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn lines_that_touch_the_lid_stay() {
        let mut clean = Page::new(300.0);
        clean.paint(|x, y, _| (x > 60.0 && y > 9.0 && (y % 9.0) < 0.4).then_some(BLACK));
        let mut page = Page::new(300.0);
        page.image.clone_from(&clean.image);
        page.paint(|x, _, _| (x > 108.0).then_some(LID_COLOR));
        for reader in READERS {
            let changed = page.without_borders(reader);
            let scale = 300.0 / 25.4;
            for (x, y, pixel) in changed.enumerate_pixels() {
                let is_beside = x as f32 / scale > 107.6;
                assert!(
                    is_beside || pixel == clean.image.get_pixel(x, y),
                    "{reader:?}: {x}, {y}"
                );
            }
            assert_eq!(changed.get_pixel(1380, 500), &PAPER);
        }
    }

    /// Text runs into the fold of a book. The letters stay in the shadow.
    #[test]
    fn the_recognition_gets_a_page_without_its_shadow() {
        let mut page = Page::empty(150.0);
        for line in 0..7 {
            page.write(11.0, (6.0, 15.0 + 9.0 * line as f32), 40, BLACK);
        }
        let clean = Page {
            dpi: 150.0,
            image: page.image.clone(),
        };
        page.paint(|x, _, value| {
            let light = (0.15 + 0.85 * (x / 20.0).powi(2)).min(1.0);
            Some(Rgb([(f32::from(value) * light) as u8; 3]))
        });
        let changed = page.without_borders(Reader::Recognition);
        for ((x, y, before), after) in clean.image.enumerate_pixels().zip(changed.pixels()) {
            let is_ink = before[0] == BLACK[0];
            let is_right = if is_ink {
                after[0] <= 40
            } else {
                after[0] >= 180
            };
            let is_dark = (x as f32) < 5.0 * 150.0 / 25.4;
            assert!(is_right || is_ink && is_dark, "{x}, {y}: {after:?}");
        }
        // It is not nearly black, or it has no clear end.
        assert!(page.without_borders(Reader::Person) == page.image);
    }

    /// A person would miss them.
    #[test]
    fn dark_parts_of_a_page_stay_in_the_archive_file() {
        type Color = Box<dyn Fn(f32, f32) -> Option<Rgb<u8>>>;
        let gray = |value: f32| Rgb([value as u8; 3]);
        let photo = move |dark: f32, light: f32| -> Color {
            Box::new(move |x, y| {
                let wave = (x / 17.0).sin() * (y / 11.0 + x / 40.0).cos() / 2.0 + 0.5;
                (y < 40.0).then(|| gray(dark + (light - dark) * wave))
            })
        };
        let parts: [(&str, Color); 8] = [
            ("light photo", photo(100.0, 205.0)),
            ("photo", photo(40.0, 205.0)),
            ("dark photo", photo(15.0, 150.0)),
            ("very dark photo", photo(15.0, 90.0)),
            (
                "gray column",
                Box::new(move |x, _| (x < 30.0).then(|| gray(200.0))),
            ),
            (
                "dark gray column",
                Box::new(move |x, _| (x < 30.0).then(|| gray(90.0))),
            ),
            (
                "brown letterhead",
                Box::new(|_, y| (y < 12.0).then_some(Rgb([45, 32, 20]))),
            ),
            (
                "redaction",
                Box::new(|x, y| (x < 80.0 && (30.0..60.0).contains(&y)).then_some(Rgb([0; 3]))),
            ),
        ];
        for (name, color) in parts {
            let mut page = Page::new(150.0);
            page.paint(|x, y, _| color(x, y));
            assert!(page.without_borders(Reader::Person) == page.image, "{name}");
        }
    }

    #[test]
    fn a_dark_picture_stays() {
        let mut page = Page::empty(150.0);
        page.paint(|x, y, _| {
            (!(40.0..46.0).contains(&x) || !(40.0..46.0).contains(&y)).then_some(BLACK)
        });
        for reader in READERS {
            assert!(page.without_borders(reader) == page.image, "{reader:?}");
        }
    }

    #[test]
    fn a_tiny_picture_has_no_border() {
        for (width, height) in [(1, 1), (3, 200), (200, 3)] {
            for reader in READERS {
                let image = RgbImage::from_pixel(width, height, BLACK);
                let mut changed = image.clone();
                remove(&mut changed, 300.0, PAPER, reader);
                assert!(changed == image);
            }
        }
    }
}
