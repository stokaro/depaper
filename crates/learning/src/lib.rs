//! Learns from the documents of an archive which labels a new one needs.
//!
//! Each label gets a weight for each word: a new document with these words probably needs the
//! label. This is a linear support vector machine, the usual way to sort texts. The words are
//! those of the search index.
//!
//! A model says something about each text and each label that it has learned from. So whoever
//! gets its answers must be allowed to see all of them.
//!
//! This crate reads no database and no files. `docs/automatic-matching.md` explains the
//! choices, with the measurements.

mod file;
mod learner;
mod model;
mod trainer;
mod vectors;
mod words;

use serde::{Deserialize, Serialize};

pub use depaper_child::{Error as ProcessError, Stop};
pub use depaper_search::Language;
pub use file::VERSION;
pub use learner::{CHARACTERS, Example, Learner, Training, Tuning};
pub use model::{Findings, Model, Prediction};
pub use trainer::{TASK, Trainer, child_process};

/// What kind of label it is. A document has one correspondent, one type and one path at
/// most, and any number of tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Group {
    Correspondent,
    DocumentType,
    StoragePath,
    Tag,
}

impl Group {
    /// The groups with at most one label for each document.
    pub const SINGLE: [Self; 3] = [Self::Correspondent, Self::DocumentType, Self::StoragePath];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Label {
    pub group: Group,
    pub id: i64,
}
