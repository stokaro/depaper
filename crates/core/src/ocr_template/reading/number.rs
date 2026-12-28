//! Parse the printed separators before asking the document field to check
//! its range. Never round an amount or pass its cents through a float.

use crate::DataType;

struct Separators {
    decimal: char,
    group: char,
}

impl Separators {
    fn new(language: &str) -> Self {
        let (decimal, group) = match language {
            "deu" | "ita" | "spa" | "por" | "nld" | "dan" | "ell" | "tur" | "ind" | "ron"
            | "hrv" | "slv" | "srp" | "vie" => (',', '.'),
            "fra" | "rus" | "ukr" | "ces" | "slk" | "swe" | "fin" | "nor" | "hun" | "pol"
            | "est" | "lav" | "lit" | "bul" => (',', ' '),
            _ => ('.', ','),
        };
        Self { decimal, group }
    }

    fn whole(&self, digits: &str) -> Option<String> {
        let mut groups = digits.split(self.group);
        let first = groups.next()?;
        if !decimal_digits(first) || (first.len() > 3 && digits.contains(self.group)) {
            return None;
        }
        let mut whole = first.to_owned();
        for group in groups {
            if group.len() != 3 || !decimal_digits(group) {
                return None;
            }
            whole.push_str(group);
        }
        Some(whole)
    }
}

fn decimal_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit())
}

fn currency<'a>(outside: &'a str, language: &str) -> Option<&'a str> {
    let code = outside
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|s| s.len() == 3 && s.bytes().all(|c| c.is_ascii_uppercase()));
    let symbols = outside.chars().filter_map(|c| match c {
        '€' => Some("EUR"),
        '£' => Some("GBP"),
        '₽' => Some("RUB"),
        '₹' => Some("INR"),
        '¥' if language == "jpn" => Some("JPY"),
        '¥' if matches!(language, "chi_sim" | "chi_tra") => Some("CNY"),
        '$' if language == "eng" => Some("USD"),
        _ => None,
    });
    let mut all = code.chain(symbols);
    let first = all.next().unwrap_or("");
    all.next().is_none().then_some(first)
}

pub(super) fn read(text: &str, language: &str, kind: DataType) -> Option<String> {
    if text.chars().nth(256).is_some() {
        return None;
    }
    let rules = Separators::new(language);
    let digit = |c: char| c.is_ascii_digit();
    let start = text.find(digit)?;
    let end = text.rfind(digit)? + 1;
    let (left, number, right) = (&text[..start], &text[start..end], &text[end..]);
    if left.contains(['.', ',']) || right.contains(['.', ',', '-']) {
        return None;
    }
    let currency = if kind == DataType::Monetary {
        currency(&format!("{left} {right}"), language)?.to_owned()
    } else {
        String::new()
    };
    // A minus must touch the number or its currency. A spaced dash
    // between a label and a number is just punctuation.
    let before = if currency.is_empty() {
        left
    } else {
        let label = left.trim_end();
        label
            .strip_suffix(&currency)
            .or_else(|| label.strip_suffix(['€', '£', '₽', '₹', '¥', '$']))
            .unwrap_or(left)
    };
    let sign = |c: char| !c.is_alphanumeric();
    let negative = before
        .strip_suffix('-')
        .is_some_and(|s| s.chars().next_back().is_none_or(sign))
        || (before.ends_with('(') && right.trim_end().ends_with(')'));
    let sign = if negative { "-" } else { "" };
    let (whole, fraction) = match number.split_once(rules.decimal) {
        Some((_, _)) if kind == DataType::Integer => return None,
        Some((whole, part)) if decimal_digits(part) => (whole, part),
        Some(_) => return None,
        None => (number, ""),
    };
    let whole = rules.whole(&whole.replace(['\u{a0}', '\u{202f}'], " "))?;
    if kind == DataType::Monetary {
        if fraction.len() > 2 || whole.len() > 10 {
            return None;
        }
        return Some(format!("{currency}{sign}{whole}.{fraction:0<2}"));
    }
    let point = if fraction.is_empty() { "" } else { "." };
    Some(format!("{sign}{whole}{point}{fraction}"))
}
