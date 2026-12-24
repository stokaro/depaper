//! Which part processes a file. The content decides, never the name.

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
const UNKNOWN: &str = "application/octet-stream";

/// The types that can be imported, each with the extensions that the
/// consumption folder accepts.
const TYPES: &[(&str, &[&str], Processor)] = {
    use Processor::{Depaper, Mail, Office};
    &[
        (PDF, &["pdf"], Depaper(Source::Pdf)),
        ("image/jpeg", &["jpg", "jpeg"], Depaper(Source::Picture)),
        ("image/png", &["png"], Depaper(Source::Picture)),
        ("image/tiff", &["tif", "tiff"], Depaper(Source::Picture)),
        ("image/gif", &["gif"], Depaper(Source::Picture)),
        ("image/bmp", &["bmp"], Depaper(Source::Picture)),
        ("image/webp", &["webp"], Depaper(Source::Picture)),
        #[cfg(feature = "heic")]
        ("image/heic", &["heic"], Depaper(Source::Picture)),
        ("text/plain", &["txt"], Depaper(Source::Text)),
        ("text/csv", &["csv"], Depaper(Source::Text)),
        ("application/csv", &["csv"], Depaper(Source::Text)),
        ("message/rfc822", &["eml"], Mail),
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
        ("text/rtf", &["rtf"], Office),
    ]
};

/// Who processes a file of this type. `office` says whether the installation
/// takes office files.
/// Mail is always accepted.
pub fn processor(media_type: &str, office: bool) -> Option<Processor> {
    let known = TYPES.iter().find(|(name, ..)| *name == media_type);
    let processor = known.map(|(.., processor)| *processor);
    processor.filter(|processor| office || *processor != Processor::Office)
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
/// office files also when the installation refuses them, so that the user gets an
/// answer.
pub fn extensions() -> impl Iterator<Item = &'static str> {
    TYPES
        .iter()
        .flat_map(|(_, extensions, _)| *extensions)
        .copied()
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
    fn the_folder_accepts_office_files_without_their_service() {
        let all: Vec<_> = extensions().collect();
        assert!(all.contains(&"docx") && all.contains(&"eml") && all.contains(&"jpeg"));
    }
}
