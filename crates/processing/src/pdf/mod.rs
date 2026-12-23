//! The objects of a PDF: read, change and write.
//!
//! This is not a reader for all PDFs. It reads only files that qpdf wrote a
//! moment ago, so the table of objects and the length of each stream are right,
//! nothing is encrypted, and there are no object streams. The *content* of the
//! objects still comes from strangers.
//!
//! There are two reasons against a library here. The usual ones keep the whole
//! file in memory, which is too much for a scan of 500 MB. And they do not
//! report errors in the content of a page, so what stands behind an error would
//! be lost without a word.

mod file;
mod object;
mod syntax;
mod text;
mod write;

pub use file::{PdfFile, StoredStream};
pub use object::{Data, Dictionary, Object, Stream};
pub use syntax::{Parser, Token, is_space};
pub use text::{decode_text, encode_text};
pub use write::{Writer, compressed, write_object};

/// A result with a reason for the report.
pub type Checked<T> = std::result::Result<T, String>;
