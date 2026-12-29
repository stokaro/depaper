//! Changes of the pages of PDF files: turn them, choose them, join documents,
//! and take a password away.
//!
//! A request checks everything and writes one task. The task makes the new files
//! with qpdf and gives them to the import, all at once: either every result has
//! its own import task, or nothing has happened. Each import stores a new version
//! or a new document. Documents whose pages are in new ones now go to the trash
//! in the transaction of the last import, see `follow`.
//!
//! Documents can also become versions of another one, see `versions`. That needs
//! no new file.

mod end;
mod follow;
mod request;
mod source;
mod stored;
mod versions;
mod work;

use std::fmt;

pub use depaper_processing::PageChoice;
use depaper_tasks::Trigger;
use serde::{Deserialize, Serialize};

pub(crate) use follow::{PART, Part, Settled, expected_number, forget, part_of, settle};
pub use versions::VersionMerge;
pub(crate) use work::{Assignment, explain, failed, run};

/// Which file of a document an operation reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceMode {
    /// The newest file. The number can also be the one of an older version.
    #[default]
    LatestVersion,
    /// Exactly the file with this number. The number of a document is also the
    /// one of its first file.
    ExplicitSelection,
    /// An explicit selection in the editor. Check the document and its
    /// current file before accepting an edit of any version.
    Displayed { document: i64, newest: i64 },
}

/// What becomes of the new files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageOutput {
    /// A new version of the same document, and not a new document. The other two
    /// have no meaning then.
    pub is_version: bool,
    /// The new documents get the values of the old one.
    pub has_metadata: bool,
    /// The old document goes to the trash when all new ones are there.
    pub deletes_original: bool,
}

/// The password of a file. Nothing prints it.
#[derive(Clone)]
pub struct FilePassword(pub String);

impl fmt::Debug for FilePassword {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("FilePassword")
    }
}

/// One operation, as a user asks for it.
#[derive(Clone, Debug)]
pub enum PageEdit {
    /// Turns all pages to the right. Each document gets a new version.
    Turn { degrees: i32 },
    /// Each inclusive range makes a separate document.
    Split {
        parts: Vec<(u32, u32)>,
        deletes_originals: bool,
    },
    /// A new version with the remaining pages in their original order.
    DeletePages { pages: Vec<u32> },
    /// Makes one or several files of the pages of one document.
    Choose {
        /// The pages of each new file.
        results: Vec<Vec<PageChoice>>,
        output: PageOutput,
    },
    RemovePassword {
        password: FilePassword,
        output: PageOutput,
    },
    /// Joins the pages of several documents in the order of the selection.
    Merge(Merge),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Merge {
    /// The document that gives its values to the new one. It is one of the
    /// selection.
    pub metadata_from: Option<i64>,
    /// The documents whose pages are in the result go to the trash after it is
    /// stored.
    pub deletes_originals: bool,
    /// Takes the archive file of a document whose original is no PDF.
    pub takes_archive_files: bool,
}

impl PageEdit {
    /// The name in the API. The record of the task has it, and the message at
    /// the end.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Turn { .. } => "rotate",
            Self::Split { .. } => "split",
            Self::DeletePages { .. } => "delete_pages",
            Self::Choose { .. } => "edit_pdf",
            Self::RemovePassword { .. } => "remove_password",
            Self::Merge(_) => "merge",
        }
    }

    /// Whether the result is a new document.
    pub(crate) fn adds(&self) -> bool {
        match self {
            Self::Turn { .. } | Self::DeletePages { .. } => false,
            Self::Split { .. } => true,
            Self::Choose { output, .. } | Self::RemovePassword { output, .. } => !output.is_version,
            Self::Merge(_) => true,
        }
    }

    /// The most files that it makes of so many documents.
    pub(crate) fn new_files(&self, documents: usize) -> usize {
        match self {
            Self::Turn { .. } | Self::RemovePassword { .. } => documents,
            Self::Choose { results, .. } => results.len(),
            Self::Split { parts, .. } => parts.len(),
            Self::Merge(_) | Self::DeletePages { .. } => 1,
        }
    }

    pub(crate) fn deletes(&self) -> bool {
        match self {
            Self::Turn { .. } | Self::DeletePages { .. } => false,
            Self::Split {
                deletes_originals, ..
            } => *deletes_originals,
            Self::Choose { output, .. } | Self::RemovePassword { output, .. } => {
                output.deletes_original && !output.is_version
            }
            Self::Merge(merge) => merge.deletes_originals,
        }
    }
}

/// The documents for an operation, and how a client asks for it.
#[derive(Clone, Debug)]
pub struct PageRequest {
    pub edit: PageEdit,
    pub mode: SourceMode,
    pub trigger: Trigger,
}
