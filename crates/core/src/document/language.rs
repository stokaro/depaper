//! Guesses the language of a text, so that a browser checks the spelling with
//! the right words.

use whatlang::{Lang, Script};

/// How much of a text is enough to know its language, in characters.
pub(super) const ENOUGH: u32 = 5000;

/// Below this many letters, a guess is wrong too often: "Paid by card" has the
/// letters of many languages.
const FEW: usize = 25;
/// From here on, the best guess counts, also if whatlang is not sure of it. In a
/// measurement with parts of letters in nine languages, one of six guesses was
/// wrong at 25 letters, one of eighty at 60, and none at 80. The guesses of which
/// it was sure were all right.
const MANY: usize = 60;

/// Without a result, as in the reference.
const NOTHING_KNOWN: &str = "en";

/// Two letters of ISO 639-1. `usual` is the language of most documents, as a code
/// of Tesseract. It counts for a short text, if it has these letters.
pub(super) fn language_of(text: &str, usual: &str) -> &'static str {
    let Some(found) = whatlang::detect(text) else {
        return NOTHING_KNOWN;
    };
    let letters = text.chars().filter(|letter| letter.is_alphabetic()).count();
    let is_enough = letters >= MANY || (letters >= FEW && found.is_reliable());
    let usual = of_tesseract(usual);
    let usual = usual.filter(|usual| found.script().langs().contains(usual));
    let language = match (is_enough, usual) {
        (false, Some(usual)) => usual,
        // Too many languages use these letters.
        (false, None) if found.script() == Script::Latin => return NOTHING_KNOWN,
        _ => found.lang(),
    };
    short(language.code()).unwrap_or(NOTHING_KNOWN)
}

/// The names of the data of Tesseract are nearly the same codes as the ones of
/// whatlang, and some have an addition, such as `deu_latf`.
fn of_tesseract(code: &str) -> Option<Lang> {
    match code.split('_').next()? {
        "chi" => Some(Lang::Cmn),
        "fas" => Some(Lang::Pes),
        "nor" => Some(Lang::Nob),
        code => Lang::from_code(code),
    }
}

/// The code with two letters for one of ISO 639-3.
fn short(code: &str) -> Option<&'static str> {
    const CODES: [(&str, &str); 70] = [
        ("afr", "af"),
        ("aka", "ak"),
        ("amh", "am"),
        ("ara", "ar"),
        ("aze", "az"),
        ("bel", "be"),
        ("ben", "bn"),
        ("bul", "bg"),
        ("cat", "ca"),
        ("ces", "cs"),
        ("cmn", "zh"),
        ("cym", "cy"),
        ("dan", "da"),
        ("deu", "de"),
        ("ell", "el"),
        ("eng", "en"),
        ("epo", "eo"),
        ("est", "et"),
        ("fin", "fi"),
        ("fra", "fr"),
        ("guj", "gu"),
        ("heb", "he"),
        ("hin", "hi"),
        ("hrv", "hr"),
        ("hun", "hu"),
        ("hye", "hy"),
        ("ind", "id"),
        ("ita", "it"),
        ("jav", "jv"),
        ("jpn", "ja"),
        ("kan", "kn"),
        ("kat", "ka"),
        ("khm", "km"),
        ("kor", "ko"),
        ("lat", "la"),
        ("lav", "lv"),
        ("lit", "lt"),
        ("mal", "ml"),
        ("mar", "mr"),
        ("mkd", "mk"),
        ("mya", "my"),
        ("nep", "ne"),
        ("nld", "nl"),
        // Browsers know the language by this name too.
        ("nob", "no"),
        ("ori", "or"),
        ("pan", "pa"),
        ("pes", "fa"),
        ("pol", "pl"),
        ("por", "pt"),
        ("ron", "ro"),
        ("rus", "ru"),
        ("sin", "si"),
        ("slk", "sk"),
        ("slv", "sl"),
        ("sna", "sn"),
        ("spa", "es"),
        ("srp", "sr"),
        ("swe", "sv"),
        ("tam", "ta"),
        ("tel", "te"),
        ("tgl", "tl"),
        ("tha", "th"),
        ("tuk", "tk"),
        ("tur", "tr"),
        ("ukr", "uk"),
        ("urd", "ur"),
        ("uzb", "uz"),
        ("vie", "vi"),
        ("yid", "yi"),
        ("zul", "zu"),
    ];
    let mut codes = CODES.iter();
    let (_, short) = codes.find(|(long, _)| *long == code)?;
    Some(short)
}

#[cfg(test)]
mod tests {
    use whatlang::Lang;

    use super::*;

    #[test]
    fn a_letter_has_its_language() {
        for (expected, text) in [
            (
                "de",
                "Sehr geehrte Frau Müller, Ihr Zähler wird am 5. Mai abgelesen. Bitte sorgen \
                 Sie dafür, dass er frei zugänglich ist.",
            ),
            (
                "fr",
                "Madame, nous vous remercions pour votre lettre et nous vous envoyons la \
                 facture du mois de mars.",
            ),
            (
                "en",
                "Dear Ms. Miller, we will read your meter on May 5. Please make sure that we \
                 can get to it without a ladder.",
            ),
            (
                "ru",
                "Уважаемый клиент, счёт за март отправлен вам вчера по почте.",
            ),
            ("zh", "尊敬的客户，三月份的账单已经寄出。"),
            ("ja", "請求書は昨日お送りしました。"),
            ("el", "Τιμολόγιο"),
        ] {
            assert_eq!(language_of(text, "pol"), expected, "{text}");
        }
    }

    #[test]
    fn a_short_text_has_the_usual_language() {
        for text in ["Rechnung", "Paid by card", "TOTAL 12.50 EUR", "a"] {
            assert_eq!(language_of(text, "deu"), "de", "{text}");
            assert_eq!(language_of(text, "nor"), "no", "{text}");
            // Nobody writes Chinese with these letters.
            for usual in ["chi_sim", "rus", "script/Latin", ""] {
                assert_eq!(language_of(text, usual), "en", "{text}");
            }
        }
        assert_eq!(language_of("Счёт", "ukr"), "uk");
        assert_ne!(language_of("Счёт", "deu"), "de");
        for text in ["", " \n", "12 34 56 78 90", "* * *"] {
            assert_eq!(language_of(text, "deu"), "en", "{text:?}");
        }
    }

    #[test]
    fn every_language_that_can_be_found_has_two_letters() {
        for lang in Lang::all() {
            assert!(short(lang.code()).is_some(), "{lang:?}");
            assert_eq!(of_tesseract(lang.code()), Some(*lang));
        }
    }
}
