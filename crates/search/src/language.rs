use frostem::{Algorithm, Stemmer};
use serde::{Deserialize, Serialize};

/// The language whose word forms the index knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Arabic,
    Danish,
    Dutch,
    English,
    Finnish,
    French,
    German,
    Greek,
    Hungarian,
    Italian,
    Norwegian,
    Portuguese,
    Romanian,
    Russian,
    Spanish,
    Swedish,
    Tamil,
    Turkish,
}

/// The two names of each language in `PAPERLESS_SEARCH_LANGUAGE`, and its name
/// in `PAPERLESS_OCR_LANGUAGE`.
const NAMES: [(Language, &str, &str, &str); 18] = [
    (Language::Arabic, "ar", "arabic", "ara"),
    (Language::Danish, "da", "danish", "dan"),
    (Language::German, "de", "german", "deu"),
    (Language::Greek, "el", "greek", "ell"),
    (Language::English, "en", "english", "eng"),
    (Language::Spanish, "es", "spanish", "spa"),
    (Language::Finnish, "fi", "finnish", "fin"),
    (Language::French, "fr", "french", "fra"),
    (Language::Hungarian, "hu", "hungarian", "hun"),
    (Language::Italian, "it", "italian", "ita"),
    (Language::Dutch, "nl", "dutch", "nld"),
    (Language::Norwegian, "no", "norwegian", "nor"),
    (Language::Portuguese, "pt", "portuguese", "por"),
    (Language::Romanian, "ro", "romanian", "ron"),
    (Language::Russian, "ru", "russian", "rus"),
    (Language::Swedish, "sv", "swedish", "swe"),
    (Language::Tamil, "ta", "tamil", "tam"),
    (Language::Turkish, "tr", "turkish", "tur"),
];

impl Language {
    /// Reads `PAPERLESS_SEARCH_LANGUAGE`.
    pub fn named(name: &str) -> Option<Self> {
        let mut names = NAMES.iter();
        let (language, ..) = names.find(|(_, short, long, _)| [*short, *long].contains(&name))?;
        Some(*language)
    }

    /// Every name that `named` knows.
    pub fn names() -> impl Iterator<Item = &'static str> {
        NAMES.iter().flat_map(|(_, short, long, _)| [*short, *long])
    }

    /// The first language of `PAPERLESS_OCR_LANGUAGE`, for example `deu+eng`.
    pub fn of_text_recognition(languages: &str) -> Option<Self> {
        let first = languages.split('+').next()?.trim();
        let mut names = NAMES.iter();
        let (language, ..) = names.find(|(.., name)| *name == first)?;
        Some(*language)
    }

    pub fn name(self) -> &'static str {
        let mut names = NAMES.iter();
        let known = names.find(|(language, ..)| *language == self);
        known.map_or("", |(_, _, name, _)| *name)
    }

    /// What all forms of a word have in common. The word must be folded.
    pub(crate) fn base_form(self, word: &str) -> String {
        Stemmer::new(self.algorithm()).stem(word).into_owned()
    }

    fn algorithm(self) -> Algorithm {
        match self {
            Self::Arabic => Algorithm::Arabic,
            Self::Danish => Algorithm::Danish,
            Self::Dutch => Algorithm::Dutch,
            Self::English => Algorithm::English,
            Self::Finnish => Algorithm::Finnish,
            Self::French => Algorithm::French,
            Self::German => Algorithm::German,
            Self::Greek => Algorithm::Greek,
            Self::Hungarian => Algorithm::Hungarian,
            Self::Italian => Algorithm::Italian,
            Self::Norwegian => Algorithm::Norwegian,
            Self::Portuguese => Algorithm::Portuguese,
            Self::Romanian => Algorithm::Romanian,
            Self::Russian => Algorithm::Russian,
            Self::Spanish => Algorithm::Spanish,
            Self::Swedish => Algorithm::Swedish,
            Self::Tamil => Algorithm::Tamil,
            Self::Turkish => Algorithm::Turkish,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_name_a_language() {
        assert_eq!(Language::named("de"), Some(Language::German));
        assert_eq!(Language::named("german"), Some(Language::German));
        assert_eq!(Language::named("German"), None);
        let of = Language::of_text_recognition;
        assert_eq!(of("deu+eng"), Some(Language::German));
        assert_eq!(of("chi_sim+eng"), None);
    }

    #[test]
    fn forms_of_a_word_have_one_base() {
        for (language, one, other) in [
            (Language::English, "organization", "organizations"),
            (Language::English, "university", "universities"),
            (Language::German, "rechnung", "rechnungen"),
            (Language::French, "facture", "factures"),
            (Language::Russian, "договор", "договора"),
            (Language::Turkish, "kitap", "kitaplar"),
        ] {
            assert_eq!(language.base_form(one), language.base_form(other), "{one}");
        }
    }
}
