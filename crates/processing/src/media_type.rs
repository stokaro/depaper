//! Which part processes a file. The content decides, never the name.

use crate::FileError;

/// Who processes a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Processor {
    /// This crate.
    Depaper(Source),
    /// The converter of the crate `depaper-office`.
    Office,
    Mail,
}

/// The kinds of files that this crate reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Source {
    Pdf,
    Picture,
    Text,
}

/// What a file is, by its content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identified {
    /// The type for `mime_type`, and for the extension of the stored original.
    pub media_type: String,
    pub processor: Processor,
}

pub(crate) const PDF: &str = "application/pdf";
pub(crate) const PLAIN_TEXT: &str = "text/plain";
pub(crate) const RICH_TEXT: &str = "text/rtf";
pub(crate) const MAIL: &str = "message/rfc822";
const HEIC: &str = "image/heic";
const UNKNOWN: &str = "application/octet-stream";

/// The answers of `file` for good office files that it does not know better. It
/// looks only at the first parts of a file, and some programs write them in
/// another order.
const UNCLEAR: [&str; 4] = [
    "application/encrypted",
    "application/x-ole-storage",
    "application/zip",
    UNKNOWN,
];

/// Formats that are texts themselves and that nobody begins by chance.
const TEXT_FORMATS: [&str; 10] = [
    "application/hta",
    "application/json",
    "application/pgp-encrypted",
    "application/pgp-keys",
    "application/pgp-signature",
    "application/postscript",
    "application/x-mswinurl",
    "application/x-ndjson",
    "application/x-subrip",
    "application/xml-sitemap",
];

/// The types that can be imported, each with the extensions that the
/// consumption folder accepts.
const TYPES: &[(&str, &[&str], Processor)] = {
    use Processor::{Depaper, Mail, Office};
    &[
        (PDF, &["pdf"], Depaper(Source::Pdf)),
        (
            "image/jpeg",
            &["jpg", "jpeg", "jpe", "jfif"],
            Depaper(Source::Picture),
        ),
        ("image/png", &["png"], Depaper(Source::Picture)),
        ("image/tiff", &["tif", "tiff"], Depaper(Source::Picture)),
        ("image/gif", &["gif"], Depaper(Source::Picture)),
        ("image/bmp", &["bmp"], Depaper(Source::Picture)),
        ("image/webp", &["webp"], Depaper(Source::Picture)),
        (HEIC, &["heic"], Depaper(Source::Picture)),
        (PLAIN_TEXT, &["txt", "text"], Depaper(Source::Text)),
        ("text/csv", &["csv"], Depaper(Source::Text)),
        ("application/csv", &["csv"], Depaper(Source::Text)),
        (MAIL, &["eml"], Mail),
        ("application/msword", &["doc"], Office),
        (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            &["docx"],
            Office,
        ),
        ("application/vnd.ms-excel", &["xls"], Office),
        (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            &["xlsx"],
            Office,
        ),
        ("application/vnd.ms-powerpoint", &["ppt"], Office),
        (
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            &["pptx"],
            Office,
        ),
        (
            "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
            &["ppsx"],
            Office,
        ),
        (
            "application/vnd.oasis.opendocument.presentation",
            &["odp"],
            Office,
        ),
        (
            "application/vnd.oasis.opendocument.spreadsheet",
            &["ods"],
            Office,
        ),
        ("application/vnd.oasis.opendocument.text", &["odt"], Office),
        (
            "application/vnd.oasis.opendocument.graphics",
            &["odg"],
            Office,
        ),
        (RICH_TEXT, &["rtf"], Office),
    ]
};

/// Who processes a file of this type. `office` says whether the installation
/// takes office files. Mail always has a processor.
pub fn processor(media_type: &str, office: bool) -> Option<Processor> {
    if is_left_out(media_type) {
        return None;
    }
    let known = TYPES.iter().find(|(name, ..)| *name == media_type);
    let processor = known.map(|(.., processor)| *processor);
    processor.filter(|processor| office || *processor != Processor::Office)
}

/// Whether this build has no decoder for this type, and another one has.
fn is_left_out(media_type: &str) -> bool {
    media_type == HEIC && !cfg!(feature = "heic")
}

/// Why nobody processes a file of this type.
pub fn refusal(media_type: impl Into<String>) -> FileError {
    let media_type = media_type.into();
    match is_left_out(&media_type) {
        true => FileError::HeicLeftOut,
        false => FileError::Unsupported { media_type },
    }
}

/// Whether Depaper reads what a stored file of this type says about itself.
pub fn has_properties(media_type: &str) -> bool {
    let processor = processor(media_type, true);
    matches!(
        processor,
        Some(Processor::Office | Processor::Mail | Processor::Depaper(Source::Pdf))
    )
}

/// Whether the parts of the file have to say what it is.
pub(crate) fn is_unclear(media_type: &str) -> bool {
    UNCLEAR.contains(&media_type)
}

/// Whether a text can have this type only because of its first words. `file`
/// takes a letter to the company OTTO for a font, and one that begins with "C "
/// for a program in Fortran. A type that Depaper processes is right, and so is
/// one of a format that is a text itself. The names of all others that begin
/// with `text/x-` are kinds of source code, scripts and settings.
pub(crate) fn can_be_a_guess(media_type: &str) -> bool {
    let is_format = match media_type.strip_prefix("text/") {
        // It needs only a point at the start of a line.
        Some("troff") => false,
        Some(name) => !name.starts_with("x-"),
        None => media_type.ends_with("+xml") || TEXT_FORMATS.contains(&media_type),
    };
    !is_format && processor(media_type, true).is_none()
}

/// `file` knows a mail by the name of its first line, and it knows only some names. The
/// file with the messages of a whole folder can have this name too.
pub(crate) fn can_be_a_mail(media_type: &str, name: &str) -> bool {
    let end = name.rsplit_once('.').map(|(_, end)| end);
    let is_eml = end.is_some_and(|end| end.eq_ignore_ascii_case("eml"));
    is_eml && (media_type.starts_with("text/") || media_type == "application/mbox")
}

/// Whether the name of a file fits to a text: its ending says so, or it has
/// none. In "Letter to Dr. Smith" and "Notes 24.12" nothing is an ending.
pub(crate) fn is_name_of_text(name: &str) -> bool {
    let Some((_, ending)) = name.rsplit_once('.') else {
        return true;
    };
    let is_ending = ending.bytes().all(|sign| sign.is_ascii_alphanumeric())
        && ending.bytes().any(|sign| sign.is_ascii_alphabetic());
    let of_text = ["asc", "log", "text", "txt"];
    !is_ending || of_text.iter().any(|own| ending.eq_ignore_ascii_case(own))
}

/// Whether the upload endpoint takes a file with this type and this name. A
/// PDF with damage at its start has no known type, and the import repairs it.
/// The contract of the endpoint knows this case only with a name in lower case.
pub fn is_accepted(media_type: &str, name: &str, office: bool) -> bool {
    processor(media_type, office).is_some() || media_type == UNKNOWN && name.ends_with(".pdf")
}

/// Files from a folder or a mail can have a name in upper case.
pub(crate) fn can_be_damaged_pdf(media_type: &str, name: &str) -> bool {
    let end = name.len().checked_sub(4).and_then(|at| name.get(at..));
    media_type == UNKNOWN && end.is_some_and(|end| end.eq_ignore_ascii_case(".pdf"))
}

/// The extensions, without a dot, that the consumption folder accepts. It takes
/// office files also when the installation refuses them, and HEIC pictures also in
/// a build without their decoder, so that the user gets an answer.
pub fn extensions() -> impl Iterator<Item = &'static str> {
    TYPES
        .iter()
        .flat_map(|(_, extensions, _)| *extensions)
        .copied()
}

/// The type that belongs to the ending of a name. Only the content says what a
/// file really is.
pub fn type_of_name(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    let has_ending = |(_, extensions, _): &&(_, &[&str], _)| {
        extensions
            .iter()
            .any(|own| ending.eq_ignore_ascii_case(own))
    };
    TYPES
        .iter()
        .find(has_ending)
        .map_or(UNKNOWN, |(name, ..)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn office_files_can_be_turned_off_and_mail_cannot() {
        let docx = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
        assert_eq!(processor(docx, false), None);
        assert_eq!(processor(docx, true), Some(Processor::Office));
        assert_eq!(processor("message/rfc822", false), Some(Processor::Mail));
        assert_eq!(processor("application/zip", true), None);
    }

    /// The public image is the build without the decoder.
    #[test]
    fn only_a_build_with_the_decoder_takes_heic_and_each_one_gives_an_answer() {
        let has_decoder = cfg!(feature = "heic");
        assert_eq!(processor(HEIC, true).is_some(), has_decoder);
        assert_eq!(is_accepted(HEIC, "photo.heic", true), has_decoder);
        assert_eq!(refusal(HEIC) == FileError::HeicLeftOut, !has_decoder);
        assert!(extensions().any(|own| own == "heic"));
        let media_type = "application/zip".to_owned();
        assert_eq!(
            refusal("application/zip"),
            FileError::Unsupported { media_type }
        );
    }

    #[test]
    fn only_a_name_of_a_pdf_lets_an_unknown_type_through() {
        assert!(is_accepted(UNKNOWN, "a.pdf", false) && !is_accepted(UNKNOWN, "A.PDF", false));
        assert!(can_be_damaged_pdf(UNKNOWN, "a.pdf") && can_be_damaged_pdf(UNKNOWN, "A.PDF"));
        for name in ["a.bin", "pdf", "a.pdf.txt", "\u{e4}pdf", ""] {
            assert!(!is_accepted(UNKNOWN, name, false), "{name}");
            assert!(!can_be_damaged_pdf(UNKNOWN, name), "{name}");
        }
        assert!(!is_accepted("application/zip", "a.pdf", false));
        assert!(is_accepted("application/pdf", "letter.txt", false));
    }

    #[test]
    fn only_a_guess_of_the_first_words_can_be_wrong() {
        for guess in [
            "text/x-fortran",
            "text/x-shellscript",
            "text/troff",
            "application/vnd.ms-opentype",
            "application/javascript",
            "application/mbox",
        ] {
            assert!(can_be_a_guess(guess), "{guess}");
        }
        for right in [
            PLAIN_TEXT,
            PDF,
            "text/csv",
            "text/html",
            "text/rtf",
            "text/xml",
            "image/svg+xml",
            "message/rfc822",
            "application/json",
            "application/postscript",
        ] {
            assert!(!can_be_a_guess(right), "{right}");
        }
    }

    #[test]
    fn an_ending_of_something_else_is_no_name_of_a_text() {
        for name in [
            "letter.txt",
            "LETTER.TXT",
            "letter",
            "",
            "Letter to Dr. Smith",
            "Notes 24.12",
            "end.",
            "server.log",
        ] {
            assert!(is_name_of_text(name), "{name}");
        }
        for name in ["notes.py", "letter.txt.sh", "run.C", "font.otf", "a.7z"] {
            assert!(!is_name_of_text(name), "{name}");
        }
    }

    #[test]
    fn an_ending_has_a_type() {
        assert_eq!(type_of_name("a.PDF"), PDF);
        assert_eq!(type_of_name("a.b.csv"), "text/csv");
        assert_eq!(type_of_name("photo.JFIF"), "image/jpeg");
        assert_eq!(type_of_name("notes.text"), PLAIN_TEXT);
        assert_eq!(type_of_name("pdf"), UNKNOWN);
        assert_eq!(type_of_name("a."), UNKNOWN);
    }

    #[test]
    fn the_folder_accepts_office_files_without_their_service() {
        let all: Vec<_> = extensions().collect();
        assert!(all.contains(&"docx") && all.contains(&"eml") && all.contains(&"jpeg"));
    }
}
