use crate::{Missing, Names};
use std::fmt;

/// A line for the log. It has no word of the document.
pub struct LogLine<'a>(pub &'a Missing);
impl fmt::Display for LogLine<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            // In Korean or Chinese, a letter can be a word, and a few are a name.
            Missing::Letters(Names { count, .. }) => {
                let count = counted(*count, "letter");
                write!(
                    out,
                    "no font has {count}, and the pages have empty boxes in their place"
                )
            }
            // The name can be a path on the computer of the author.
            Missing::Pictures(Names { count, .. }) => {
                write!(out, "not on the pages: {}", counted(*count, "picture"))
            }
            Missing::PartsOfPictures(Names { count, .. }) => {
                let count = counted(*count, "page");
                write!(
                    out,
                    "damaged in the file, with a part that is missing or can be wrong: {count}"
                )
            }
            Missing::LastPictures => {
                out.write_str("the list of the pictures is damaged, so pages can be missing")
            }
            Missing::Slides { count } => {
                let count = counted(*count, "slide");
                write!(out, "missing in the file itself: {count}")
            }
            Missing::DeletedText => {
                out.write_str("the text that was deleted in the file is left out")
            }
            Missing::CommentsOnlyInText => out.write_str("the comments are only in the text"),
            Missing::NotesOnlyInText => out.write_str("the notes are only in the text"),
            Missing::HiddenSlidesOnlyInText => {
                out.write_str("the hidden slides are only in the text")
            }
            Missing::HiddenSheetsOnlyInText => {
                out.write_str("the hidden sheets are only in the text")
            }
            Missing::Comments => out.write_str("the comments of this old format are left out"),
            Missing::DeepTextBoxes => out.write_str(
                "text boxes that are more than four times inside each other are left out",
            ),
            Missing::DeepTables => out.write_str(
                "tables that are more than nine times inside each other are only in the text",
            ),
            Missing::CoveredParts => out.write_str(
                "a part of a photo that is covered on a slide can still be in the PDF file",
            ),
            Missing::InsertedFiles { count } => {
                let count = counted(*count, "inserted file");
                write!(out, "in another format, and not read completely: {count}")
            }
            Missing::Formulas { count } => {
                let count = counted(*count, "formula");
                write!(out, "without a result in the file: {count}")
            }
            Missing::OldResults { count } => {
                let count = counted(*count, "formula");
                write!(out, "with a result that the file calls old: {count}")
            }
            Missing::EmptyResults { count } => {
                let count = counted(*count, "formula");
                write!(out, "with 0 or nothing as each result in the file: {count}")
            }
            Missing::OtherSheets { count } => {
                let count = counted(*count, "sheet");
                write!(out, "left out, because they are no tables: {count}")
            }
            Missing::Cells { count } => {
                let count = counted(*count, "cell");
                write!(out, "not readable in the file: {count}")
            }
            Missing::ChartCellLimit => {
                out.write_str("Depaper stopped reading chart data at its cell limit")
            }
            Missing::Controls => {
                out.write_str("the form fields and embedded objects of the table are left out")
            }
            Missing::HeaderPictures => {
                out.write_str("the pictures in headers and footers of the table are left out")
            }
            Missing::Charts { count } => {
                write!(out, "not on the pages: {}", counted(*count, "chart"))
            }
            Missing::Shapes { count } => {
                write!(out, "not on the pages: {}", counted(*count, "shape"))
            }
            Missing::Rules => {
                out.write_str("the colors that depend on the values of the cells are left out")
            }
            Missing::Macros => out.write_str("the file has macros, and Depaper does not run them"),
            Missing::LastPagesOnlyInText { most } => {
                write!(out, "the pages after page {most} are only in the text")
            }
            Missing::Words(Names { count, .. }) => {
                let count = counted(*count, "word");
                write!(out, "neither in the text nor on a page: {count}")
            }
            Missing::WordsOnlyInText(Names { count, .. }) => {
                write!(out, "not found on the pages: {}", counted(*count, "word"))
            }
            Missing::WordsOnlyOnPages(Names { count, .. }) => {
                write!(out, "only on the pages: {}", counted(*count, "word"))
            }
            Missing::ListNumbers { count } => {
                let count = counted(*count, "paragraph");
                write!(
                    out,
                    "the number in a list is missing or can be wrong: {count}"
                )
            }
            Missing::Objects { count } => {
                let count = counted(*count, "object");
                write!(out, "not on the pages, or without its picture: {count}")
            }
            Missing::Equations { count } => {
                let count = counted(*count, "formula");
                write!(out, "on the pages as one line of text: {count}")
            }
            Missing::Fields { count } => {
                let count = counted(*count, "field");
                write!(out, "empty, because the file has no result: {count}")
            }
            Missing::DamagedParts { count } => {
                write!(out, "damaged in the file: {}", counted(*count, "part"))
            }
            Missing::PicturesOnServers { count } => {
                let count = counted(*count, "picture");
                write!(out, "not loaded from the internet: {count}")
            }
            Missing::ClosedParts { count } => {
                let count = counted(*count, "part");
                write!(out, "too deep inside the mail, and not read: {count}")
            }
            // The names come from the mail.
            Missing::Charsets(Names { count, .. }) => {
                let count = counted(*count, "character set");
                write!(
                    out,
                    "not known, so letters of the mail can be wrong: {count}"
                )
            }
            Missing::EndOfPdf => {
                out.write_str("the file ends too early, so pages or parts of them can be missing")
            }
            Missing::PartsOfPdf => out.write_str(
                "bytes are missing in the file, so pages or parts of them can be missing or wrong",
            ),
            Missing::PagesOfPdf { said, found } => {
                write!(out, "the file names {said} pages, and {found} can be read")
            }
            Missing::NotCompared => out.write_str(
                "nobody knows whether words are missing, because the file cannot be read for the \
                 comparison",
            ),
            Missing::Other => out.write_str(
                "the converter did not read all of the file, so something can be missing or look \
                 different",
            ),
        }
    }
}

fn counted(count: u64, name: &str) -> String {
    match count {
        1 => format!("1 {name}"),
        _ => format!("{count} {name}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_for_the_log_has_no_word_of_the_document() {
        let names = |names: &[&str]| Names {
            count: 1_200,
            names: names.iter().map(|name| (*name).into()).collect(),
        };
        let kinds: [fn(Names) -> Missing; 3] = [
            Missing::Words,
            Missing::WordsOnlyInText,
            Missing::WordsOnlyOnPages,
        ];
        for kind in kinds {
            let line = LogLine(&kind(names(&["Secretword"]))).to_string();
            assert!(line.contains("1200 words"), "{line}");
            assert!(!line.contains("Secretword"), "{line}");
        }
        let line = LogLine(&Missing::Pictures(names(&["Secretword.png"]))).to_string();
        assert_eq!(line, "not on the pages: 1200 pictures");
        let line = LogLine(&Missing::Letters(names(&["\u{ae40}", "\u{cca0}"]))).to_string();
        assert!(line.contains("1200 letters") && line.is_ascii(), "{line}");
        assert!(!line.contains("U+"), "{line}");
        assert_eq!(counted(1, "word"), "1 word");
    }
}
