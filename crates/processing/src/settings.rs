//! How documents are read and how archive files are made.
//!
//! The fields have the meaning and the defaults of the settings with the names
//! `PAPERLESS_OCR_...`. This crate does not read the environment.

use serde::{Deserialize, Serialize};

use crate::error::SettingsError;

/// These rules are for the importer. The child that reads pages does not
/// need to see the tag mapping or decide what happens to the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarcodeRules {
    pub split: bool,
    pub separator: String,
    pub retain: bool,
    pub asn: bool,
    pub prefix: String,
    pub tags: bool,
    /// The spelling keeps the order of the JSON keys.
    pub mapping: String,
    pub split_tags: bool,
}

impl Default for BarcodeRules {
    fn default() -> Self {
        Self {
            split: false,
            separator: "PATCHT".into(),
            retain: false,
            asn: false,
            prefix: "ASN".into(),
            tags: false,
            mapping: r#"{"TAG:(.*)": "\\g<1>"}"#.into(),
            split_tags: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(skip)]
    pub barcode_rules: BarcodeRules,
    pub barcodes: crate::BarcodeSettings,
    pub mode: Mode,
    /// An OCR option can change how a scan is read. In automatic mode it
    /// cannot start a conversion just to read a PDF that already has text.
    #[serde(skip)]
    pub skip_usable_pdfs: bool,
    pub languages: Languages,
    pub archive_files: ArchiveFiles,
    pub output: Output,
    pub colors: Colors,
    /// The resolution of a picture that does not say its own, up to [`MOST_DPI`].
    pub image_dpi: Option<u32>,
    /// 0 is no limit, and a negative number counts as not set.
    pub max_image_pixels: Option<f64>,
    /// Hard limit for each frame of an input picture, independent of OCR.
    pub input_pixels: Option<u64>,
    pub clean: Clean,
    pub deskew: bool,
    pub rotate: bool,
    /// How sure Tesseract must be about the direction of a page.
    pub rotate_threshold: f64,
    pub pages: Pages,
    /// How many pages of a document are recognized at the same time.
    pub pages_at_once: usize,
    /// Reads a signed PDF like any other one. The archive file is not signed.
    pub ignore_signatures: bool,
    /// Whether black dots are removed when the page is cleaned.
    pub remove_dots: bool,
    /// The same for dark borders and shadows at the edges of the page.
    pub remove_borders: bool,
    pub title: Option<String>,
    pub author: Option<String>,
    /// From 0 to 3. With 2 and 3, pictures may lose quality.
    pub optimize: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            barcodes: crate::BarcodeSettings::default(),
            barcode_rules: BarcodeRules::default(),
            mode: Mode::Auto,
            skip_usable_pdfs: false,
            languages: Languages::default(),
            archive_files: ArchiveFiles::Auto,
            output: Output::PdfA2,
            colors: Colors::Unchanged,
            image_dpi: None,
            max_image_pixels: None,
            input_pixels: Some(USUAL_PIXELS),
            clean: Clean::Input,
            deskew: true,
            rotate: true,
            rotate_threshold: 12.0,
            pages: Pages::all(),
            pages_at_once: 1,
            ignore_signatures: false,
            remove_dots: true,
            remove_borders: true,
            title: None,
            author: None,
            optimize: 1,
        }
    }
}

/// The best scanners stay below this resolution. With a much larger one, each
/// letter of a usual scan looks like a speck, and nobody finds a word in it.
pub const MOST_DPI: u32 = 9600;

/// A page of the size A4 with 1000 dpi has 97 million. A picture with twice as
/// many still fits into the memory of one process.
pub(crate) const USUAL_PIXELS: u64 = 100_000_000;

impl Settings {
    /// The most pixels of a picture that comes with a file. A picture with more
    /// gives a warning, and one with more than twice this number is refused.
    pub fn pixel_limit(&self) -> Option<u64> {
        match self.max_image_pixels {
            Some(limit) if limit >= 1.0 => Some(limit as u64),
            Some(limit) if limit >= 0.0 => None,
            _ => Some(USUAL_PIXELS),
        }
    }
}

/// When text comes from text recognition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Only if the file has no usable text.
    Auto,
    /// Always. The result of an earlier recognition is replaced, and visible
    /// text stays.
    Redo,
    /// Always. Each page becomes a picture.
    Force,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArchiveFiles {
    /// For pictures, and for PDFs without usable text.
    Auto,
    Always,
    Never,
}

/// The format of the archive file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Output {
    Pdf,
    /// PDF/A-1b, 2b and 3b.
    PdfA1,
    PdfA2,
    PdfA3,
}

/// What happens to colors in PDF/A files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Colors {
    /// They stay, and the file says what they mean. This stands for `RGB`,
    /// `LeaveColorUnchanged`, `UseDeviceIndependentColor` and `CMYK`.
    Unchanged,
    Gray,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Clean {
    None,
    /// Only the picture that the text recognition reads.
    Input,
    /// The page of the archive file too.
    Final,
}

/// The languages of the text recognition. The first one has the most weight.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Languages(Vec<String>);

impl Default for Languages {
    fn default() -> Self {
        Self(vec!["eng".into()])
    }
}

impl Languages {
    /// Reads codes of Tesseract that are joined with `+`. An empty text stands
    /// for English.
    pub fn parse(text: &str) -> Result<Self, SettingsError> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        // The name becomes a part of a path and of an argument.
        let is_code = |code: &str| {
            let name = code.strip_prefix("script/").unwrap_or(code);
            let mut signs = name.bytes();
            !name.is_empty() && signs.all(|sign| sign.is_ascii_alphanumeric() || sign == b'_')
        };
        let codes: Vec<_> = text.trim().split('+').map(str::to_owned).collect();
        match codes.iter().find(|code| !is_code(code)) {
            None => Ok(Self(codes)),
            Some(code) => Err(SettingsError::Value {
                name: "the OCR language".into(),
                reason: format!(
                    "\"{code}\" is not a code of Tesseract, such as deu, or deu+eng for two \
                     languages, or chi_sim"
                ),
            }),
        }
    }

    pub fn codes(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

    /// In the form that [`Languages::parse`] reads.
    pub fn joined(&self) -> String {
        self.0.join("+")
    }
}

/// The pages that text recognition reads. The first page has the number 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pages(Vec<(u32, u32)>);

impl Pages {
    pub fn all() -> Self {
        Self(vec![(1, u32::MAX)])
    }

    /// The first pages, by the meaning of `PAPERLESS_OCR_PAGES`: 0 and less
    /// stand for all pages.
    pub fn first(count: i64) -> Self {
        match u32::try_from(count) {
            Ok(count) if count > 0 => Self(vec![(1, count)]),
            _ => Self::all(),
        }
    }

    /// The number that [`Pages::first`] would need for these pages. Nothing for all pages, and
    /// for a list with gaps.
    pub fn count(&self) -> Option<u32> {
        match self.0[..] {
            [(1, last)] if last < u32::MAX => Some(last),
            _ => None,
        }
    }

    /// One-based page numbers and ranges. An open range includes all remaining pages.
    pub fn ranges(&self) -> String {
        self.0
            .iter()
            .map(|&(first, last)| match last {
                _ if first == last => first.to_string(),
                u32::MAX => format!("{first}-"),
                _ => format!("{first}-{last}"),
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Reads a list such as `1-3,7,9-`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let number = |text: &str| text.trim().parse::<u32>().ok().filter(|page| *page > 0);
        let ranges = text.split(',').map(|part| match part.split_once('-') {
            Some((first, "")) => Some((number(first)?, u32::MAX)),
            Some((first, last)) => Some((number(first)?, number(last)?)),
            None => number(part).map(|page| (page, page)),
        });
        let ranges = ranges.collect::<Option<Vec<_>>>()?;
        ranges
            .iter()
            .all(|(first, last)| first <= last)
            .then_some(Self(ranges))
    }

    /// These pages. The first one has the number 0.
    pub(crate) fn with_indexes(pages: impl IntoIterator<Item = u32>) -> Option<Self> {
        let numbers = pages.into_iter().map(|page| page.checked_add(1));
        let ranges = numbers.map(|page| page.map(|page| (page, page)));
        let ranges = ranges.collect::<Option<Vec<_>>>()?;
        (!ranges.is_empty()).then_some(Self(ranges))
    }

    pub(crate) fn contains(&self, page: usize) -> bool {
        self.0
            .iter()
            .any(|(first, last)| (*first as usize..=*last as usize).contains(&page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_codes_and_never_paths_or_options() {
        let codes = |text| {
            let languages = Languages::parse(text).unwrap();
            languages.codes().map(str::to_owned).collect::<Vec<_>>()
        };
        assert_eq!(codes("deu+eng"), ["deu", "eng"]);
        assert_eq!(codes("chi_sim+script/Latin"), ["chi_sim", "script/Latin"]);
        assert_eq!(codes(" "), ["eng"]);
        for wrong in ["chi-sim", "deu+", "../eng", "-l", "deu eng", "script/../x"] {
            let error = Languages::parse(wrong).unwrap_err().to_string();
            assert!(
                error.contains("not a code of Tesseract"),
                "{wrong}: {error}"
            );
        }
    }

    #[test]
    fn zero_and_negative_page_limits_mean_all_pages() {
        for count in [0, -1, i64::MIN, i64::MAX] {
            assert!(Pages::first(count).contains(5000), "{count}");
        }
        assert!(Pages::first(2).contains(2) && !Pages::first(2).contains(3));
        assert_eq!(Pages::first(2).count(), Some(2));
        assert_eq!(Pages::first(0).count(), None);
    }

    #[test]
    fn a_list_of_pages_has_ranges() {
        let pages = Pages::parse("1-2, 5,8-").unwrap();
        let read: Vec<_> = (1..=9).filter(|page| pages.contains(*page)).collect();
        assert_eq!(read, [1, 2, 5, 8, 9]);
        for wrong in ["", "0", "3-1", "a", "1-2-3", "1,,2"] {
            assert_eq!(Pages::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_pixel_limit_treats_zero_and_negative_numbers_differently() {
        let limit = |max_image_pixels| {
            Settings {
                max_image_pixels,
                ..Settings::default()
            }
            .pixel_limit()
        };
        assert_eq!(limit(Some(0.0)), None);
        assert_eq!(limit(Some(100_000.0)), Some(100_000));
        assert_eq!(limit(Some(-5.0)), limit(None));
        assert!(limit(None).is_some());
    }
}
