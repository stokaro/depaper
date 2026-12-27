//! Why a file cannot be read.

use std::fmt;

/// The libraries say it in sentences for their developers, and these can have
/// names and words from the file. So a sentence only decides which of these
/// reasons it is, and goes no further.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Damage {
    /// The ZIP file or the compound file around its parts.
    Container,
    Part,
    MissingPart,
    TooLarge,
    OtherFormat,
    Encryption,
    UnsupportedXmlEncoding,
    NoPages,
    /// The file has no header of a mail.
    NoMail,
    /// The library says something that is not in the list.
    Unknown,
}

/// How the sentences begin. The first line that fits counts. The commits of the
/// libraries are fixed, and the rest of a sentence is from the file.
const SENTENCES: [(&str, Damage); 27] = [
    ("not a valid zip package", Damage::Container),
    ("the file is not a valid zip package", Damage::Container),
    ("not a PPTX file: zip", Damage::Container),
    ("ODT: not a valid package", Damage::Container),
    ("not a Word document (compound file)", Damage::Container),
    (
        "the presentation is damaged: damaged compound file",
        Damage::Container,
    ),
    (
        "the file is not a valid spreadsheet: XLS: invalid compound file",
        Damage::Container,
    ),
    ("missing part", Damage::MissingPart),
    ("not a PPTX file: missing", Damage::MissingPart),
    ("ODT: content.xml is missing", Damage::MissingPart),
    ("limit exceeded", Damage::TooLarge),
    ("the file is too large", Damage::TooLarge),
    ("ODT: the file ", Damage::TooLarge),
    ("ODT: the package's files are larger", Damage::TooLarge),
    ("ODT: the package declares", Damage::TooLarge),
    ("not a Word", Damage::OtherFormat),
    ("not a PPTX file", Damage::OtherFormat),
    ("not a PowerPoint", Damage::OtherFormat),
    ("ODT: not a text document", Damage::OtherFormat),
    ("it has no workbook", Damage::OtherFormat),
    ("encrypted document", Damage::Encryption),
    ("the document has no pages", Damage::NoPages),
    ("malformed", Damage::Part),
    ("the file contains invalid XML", Damage::Part),
    ("the file is not a valid spreadsheet", Damage::Part),
    ("the presentation is damaged", Damage::Part),
    ("ODT: ", Damage::Part),
];

impl Damage {
    pub(crate) fn of(sentence: &str) -> Self {
        let mut sentences = SENTENCES.iter();
        let found = sentences.find(|(start, _)| sentence.starts_with(start));
        found.map_or(Self::Unknown, |(_, damage)| *damage)
    }
}

impl fmt::Display for Damage {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Container => "it is damaged or not complete",
            Self::Part => "one of its parts is damaged",
            Self::MissingPart => "one of its parts is missing",
            Self::TooLarge => "it has more or larger parts than the converter takes",
            Self::OtherFormat => "its content is of another type",
            Self::Encryption => "it is encrypted in a way that the converter does not know",
            Self::UnsupportedXmlEncoding => {
                "the converter does not support the text encoding of content.xml"
            }
            Self::NoPages => "it has no pages",
            Self::NoMail => "it does not begin with the header of a mail",
            Self::Unknown => "the converter does not understand its content",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_with_words_of_the_file_becomes_one_of_the_list() {
        let sentences = [
            (
                "malformed XML: the entity `&Mustermann;` at byte 1276 is not defined",
                Damage::Part,
            ),
            (
                "not a Word document: root element is Mustermann",
                Damage::OtherFormat,
            ),
            (
                "limit exceeded: part word/media/Mustermann.png is larger than 5 MB",
                Damage::TooLarge,
            ),
            (
                "ODT: the file Pictures/Mustermann.png in the package is larger",
                Damage::TooLarge,
            ),
            (
                "not a PPTX file: missing or unreadable ppt/Mustermann.xml",
                Damage::MissingPart,
            ),
            ("Mustermann: malformed XML", Damage::Unknown),
        ];
        for (sentence, damage) in sentences {
            assert_eq!(Damage::of(sentence), damage, "{sentence}");
            assert!(!damage.to_string().contains("Mustermann"));
        }
    }

    /// A shorter beginning before a longer one would hide it.
    #[test]
    fn each_line_of_the_list_counts() {
        for (start, damage) in SENTENCES {
            assert_eq!(Damage::of(start), damage, "{start}");
        }
    }
}
