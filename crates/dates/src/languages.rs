//! The names of the months in all languages. They come from the CLDR of Unicode, through the
//! table that the templates for file names have.

use std::collections::{BTreeMap, BTreeSet};

use depaper_file_names::date_words;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// The languages of Tesseract that have names for the months here, with their codes in
/// Tesseract and in the CLDR.
const OF_TEXT_RECOGNITION: &[(&str, &str)] = &[
    ("afr", "af"),
    ("amh", "am"),
    ("ara", "ar"),
    ("asm", "as"),
    ("aze", "az"),
    ("bel", "be"),
    ("ben", "bn"),
    ("bos", "bs"),
    ("bul", "bg"),
    ("cat", "ca"),
    ("ces", "cs"),
    ("chi_sim", "zh"),
    ("chi_tra", "zh-Hant"),
    ("cym", "cy"),
    ("dan", "da"),
    ("deu", "de"),
    ("ell", "el"),
    ("eng", "en"),
    ("est", "et"),
    ("eus", "eu"),
    ("fao", "fo"),
    ("fas", "fa"),
    ("fil", "fil"),
    ("fin", "fi"),
    ("fra", "fr"),
    ("fry", "fy"),
    ("gla", "gd"),
    ("gle", "ga"),
    ("glg", "gl"),
    ("guj", "gu"),
    ("heb", "he"),
    ("hin", "hi"),
    ("hrv", "hr"),
    ("hun", "hu"),
    ("hye", "hy"),
    ("ind", "id"),
    ("isl", "is"),
    ("ita", "it"),
    ("jpn", "ja"),
    ("kan", "kn"),
    ("kat", "ka"),
    ("kaz", "kk"),
    ("khm", "km"),
    ("kir", "ky"),
    ("kor", "ko"),
    ("lao", "lo"),
    ("lav", "lv"),
    ("lit", "lt"),
    ("mal", "ml"),
    ("mar", "mr"),
    ("mkd", "mk"),
    ("mon", "mn"),
    ("msa", "ms"),
    ("mya", "my"),
    ("nep", "ne"),
    ("nld", "nl"),
    ("nor", "no"),
    ("ori", "or"),
    ("pan", "pa"),
    ("pol", "pl"),
    ("por", "pt"),
    ("pus", "ps"),
    ("ron", "ro"),
    ("rus", "ru"),
    ("sin", "si"),
    ("slk", "sk"),
    ("slv", "sl"),
    ("spa", "es"),
    ("sqi", "sq"),
    ("srp", "sr"),
    ("srp_latn", "sr-Latn"),
    ("swa", "sw"),
    ("swe", "sv"),
    ("tam", "ta"),
    ("tel", "te"),
    ("tha", "th"),
    ("tur", "tr"),
    ("ukr", "uk"),
    ("urd", "ur"),
    ("uzb", "uz"),
    ("vie", "vi"),
    ("yor", "yo"),
];

/// No name has more words, and none has a longer one.
const MOST_WORDS: usize = 3;
pub(crate) const LONGEST_WORD: usize = 40;

/// Names that many people use beside the ones of the CLDR.
const MORE_NAMES: &[(&str, &str, u8)] = &[
    ("de", "feber", 2),
    ("de", "jänner", 1),
    ("de", "mrz", 3),
    ("en", "sept", 9),
];

/// The CLDR writes `3 April 2021` and `3 tháng 4, 2021`. Many people write `3rd of April
/// 2021` and `ngày 3 tháng 4 năm 2021`.
const MORE_BETWEEN: &[(&str, &str)] = &[("en", "of"), ("vi", "năm")];

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("there are no names of months for the language {0:?}")]
pub struct UnknownLanguage(pub String);

/// The names of the months in some languages, and the words that stand between the parts of
/// a date there, such as `de` in `3 de abril de 2021`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Languages {
    /// The other words of a name by its first one, with the number of the month. The longest
    /// name comes first.
    months: BTreeMap<String, Vec<(Vec<String>, u8)>>,
    between: BTreeSet<String>,
    /// Words that make a month of the number behind them, such as `tháng 3` in Vietnamese.
    before_number: BTreeSet<String>,
    pub(crate) codes: BTreeSet<String>,
}

impl Languages {
    /// Reads codes with a plus between them, for example `fr+nl` or `fr-CA+nl`.
    ///
    /// # Errors
    ///
    /// There are no names for one of them.
    pub fn of_codes(codes: &str) -> Result<Self, UnknownLanguage> {
        let codes = codes.split('+').map(str::trim);
        Self::of(codes.filter(|code| !code.is_empty()))
    }

    /// The languages of the text recognition, for example `deu+eng`. The ones without names
    /// here are left out, and if nothing is left, all languages count.
    #[must_use]
    pub fn of_text_recognition(languages: &str) -> Self {
        let codes = languages.split('+').filter_map(|own| {
            let mut known = OF_TEXT_RECOGNITION.iter();
            let (_, code) = known.find(|(name, _)| *name == own.trim())?;
            Some(*code)
        });
        let codes: Vec<_> = codes.collect();
        let found = match codes.is_empty() {
            true => Self::of(OF_TEXT_RECOGNITION.iter().map(|(_, code)| *code)),
            false => Self::of(codes.into_iter()),
        };
        // A test looks at each of them.
        found.unwrap_or_else(|_| Self::none())
    }

    fn none() -> Self {
        Self {
            months: BTreeMap::new(),
            between: BTreeSet::new(),
            before_number: BTreeSet::new(),
            codes: BTreeSet::new(),
        }
    }

    fn of<'a>(codes: impl Iterator<Item = &'a str>) -> Result<Self, UnknownLanguage> {
        let mut own = Self::none();
        for code in codes {
            own.add(code)
                .ok_or_else(|| UnknownLanguage(code.to_owned()))?;
        }
        for names in own.months.values_mut() {
            names.sort_by_key(|(words, _)| std::cmp::Reverse(words.len()));
            names.dedup();
        }
        Ok(own)
    }

    fn add(&mut self, code: &str) -> Option<()> {
        // The table writes it with an underscore, as many programs do.
        let words = date_words(&code.replace('-', "_"))?;
        for (month, names) in (1..).zip(&words.months) {
            for name in names {
                self.add_name(name, month);
            }
        }
        let language = code.split(['-', '_']).next()?;
        self.codes.insert(language.to_owned());
        for (_, name, month) in MORE_NAMES.iter().filter(|(own, ..)| *own == language) {
            self.add_name(name, *month);
        }
        let more = MORE_BETWEEN.iter().filter(|(own, _)| *own == language);
        let between = words.between.iter().chain(more.map(|(_, word)| word));
        self.between.extend(between.map(|word| folded(word)));
        Some(())
    }

    fn add_name(&mut self, name: &str, month: u8) {
        let mut words = words(name).into_iter();
        if words.len() > MOST_WORDS {
            return;
        }
        if name.chars().any(char::is_numeric) {
            // The search knows the names in Chinese, Japanese and Korean without a language.
            if let (Some(first), Some(number)) = (words.next(), words.next())
                && number == month.to_string()
            {
                self.before_number.insert(first);
            }
        } else if let Some(first) = words.next() {
            let names = self.months.entry(first).or_default();
            let name = (words.collect(), month);
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }

    /// The names that begin with this word: the other words of each, and the month.
    pub(crate) fn names(&self, first: &str) -> &[(Vec<String>, u8)] {
        self.months.get(first).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn is_before_number(&self, word: &str) -> bool {
        self.before_number.contains(word)
    }

    pub(crate) fn is_between(&self, word: &str) -> bool {
        self.between.contains(word)
    }
}

fn words(text: &str) -> Vec<String> {
    let words = text.split(|sign: char| !is_of_word(sign));
    let words = words.filter(|word| !word.is_empty());
    words.map(folded).collect()
}

pub(crate) fn is_of_word(sign: char) -> bool {
    sign.is_alphanumeric() || is_combining_mark(sign)
}

/// Text recognition loses accents, and many people leave them out. So they do not count.
pub(crate) fn folded(word: &str) -> String {
    if word.is_ascii() {
        return word.to_ascii_lowercase();
    }
    let signs = word.chars().flat_map(char::to_lowercase);
    let signs = signs.nfkd().filter(|sign| !is_combining_mark(*sign));
    let signs = signs.map(|sign| match sign {
        'ı' => 'i',
        'ς' => 'σ',
        sign => sign,
    });
    signs.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_language_of_the_text_recognition_has_names() {
        for (name, code) in OF_TEXT_RECOGNITION {
            assert!(Languages::of_codes(code).is_ok(), "{name}: {code}");
        }
        let all = Languages::of_text_recognition("xyz");
        assert_eq!(all, Languages::of_text_recognition(""));
        for name in ["april", "avril", "marz", "апреля", "απριλιου", "kwietnia"] {
            assert!(!all.names(name).is_empty(), "{name}");
        }
    }

    #[test]
    fn a_name_has_all_its_forms() {
        let german = Languages::of_codes("de").unwrap();
        for (name, month) in [("marz", 3), ("mai", 5), ("sept", 9), ("janner", 1)] {
            assert_eq!(german.names(name), [(vec![], month)], "{name}");
        }
        assert!(german.names("march").is_empty());
        // In a date and alone.
        let russian = Languages::of_codes("ru").unwrap();
        for name in ["апреля", "апрель", "апр"] {
            assert_eq!(russian.names(name), [(vec![], 4)], "{name}");
        }
        let spanish = Languages::of_codes("es").unwrap();
        assert!(spanish.is_between("de") && !spanish.is_between("abril"));
    }

    #[test]
    fn an_unknown_language_is_an_error() {
        for codes in ["en+xx", "english", "e", "en+de-"] {
            assert!(Languages::of_codes(codes).is_err(), "{codes}");
        }
        for codes in ["fr+nl", " fr-CA + nl", "pt_BR", "zh-Hant"] {
            assert!(Languages::of_codes(codes).is_ok(), "{codes}");
        }
    }
}
