//! Reads OpenDocument presentations and drawings into the slides of DeckCraft.
//!
//! A slide and a page of a drawing are the same element of the format, so one
//! reader is enough for both. It is written from the OpenDocument standard,
//! version 1.3. Where the standard leaves a choice, a page looks as LibreOffice
//! shows it.
//!
//! The reader opens nothing outside of the file, and runs nothing in it. What it
//! cannot show is in [`Lost`].

pub mod address;
mod chart;
mod document;
mod ends;
mod equation;
mod fit;
mod geometry;
mod letters;
mod page;
mod paint;
mod path;
mod shape;
mod store;
mod styles;
mod symbols;
mod table;
mod text;
mod values;
mod xml;

pub use self::chart::{Cell, Drawn, Sheets, chart, picture};
pub use self::page::{Pages, pages};
pub use self::paint::is_dark;
pub use self::path::{transform, turned};
pub use self::store::{Files, Lost, base64, local};
pub use self::values::saved;
