//! Puts pictures into PDF files with little memory.
//!
//! A long presentation and a table with many photos have the same problem: `krilla`
//! compresses a picture on another thread and keeps all of its points until then. And a
//! photo in the format JPEG needs no points at all, because a PDF file can have it as it
//! is.

pub mod jpeg;
mod known;
pub mod points;
mod queue;

pub use known::Known;
pub use queue::Queue;
