//! The full-text index of an archive: which documents contain which words. It
//! is a copy that can be built again at any time, and it knows nothing about
//! permissions. `docs/search.md` explains the parts.

mod bits;
mod complete;
mod error;
mod folder;
mod index;
mod language;
mod matching;
mod names;
mod near;
mod passage;
mod pattern;
mod query;
mod sample;
mod schema;
mod simple;
mod text;
pub mod vectors;

pub use complete::SingleCompletion;
pub use error::Error;
pub use folder::{Folder, NewIndex};
pub use index::{Hit, Index, SMALLEST_MEMORY, Stamp, Writer};
pub use language::Language;
pub use names::Names;
pub use passage::Passages;
pub use query::{Context, LONGEST, Named, Search, Within};
pub use schema::{CustomText, Entry};
pub use text::for_each_word;
