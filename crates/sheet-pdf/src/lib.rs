//! Writes the pages of spreadsheets as PDF files.
//!
//! GridCraft puts a sheet on pages and draws them with its crate
//! `gridcraft-pdf`. That one names the standard fonts of PDF and does not put
//! them into the file. So letters of many languages are lost, and the page
//! cannot go into an archive file. This crate has the same functions, and
//! writes each font into the file. The workspace sets it in the place of the
//! other one with `[patch]`.
//!
//! A new version of GridCraft can need other functions. Then the build fails,
//! and says which ones.

mod document;
mod font;
mod line;
mod page;
mod pictures;

pub use document::{Info, MAX_DOC_IMAGE_BYTES, PdfDoc};
pub use font::{Family, Font};
pub use line::{
    TextDirection, letters_without_font, text_width, text_width_with_direction, width_is_char_sum,
};
pub use page::Page;
pub use pictures::Pictures;

/// Red, green and blue.
pub type Rgb = [u8; 3];

/// In points, from the upper left corner of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Where a line of text starts, and how far it is turned clockwise, in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Baseline {
    pub origin: Point,
    pub angle: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// The PDF file could not be written.
#[derive(Clone, Debug)]
pub struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
