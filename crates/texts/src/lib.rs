//! Every text of the server that a person reads in an answer: the pages that it
//! writes itself, and the errors of the API. The catalogs are in `locales/`, one
//! file for each language.
//!
//! A new text needs one line in `text.rs`, one in `locales/en.ftl` and one in
//! `locales/de.ftl`. The other languages show it in English until somebody
//! translates it. A new language needs only its file.

#[cfg(test)]
mod catalog;
mod language;
mod text;

pub use language::Language;
pub use text::Text;
