//! Interpret a single reading before joining zones that name the same field.
use std::collections::BTreeMap;

use depaper_dates::{DateOrder, Languages};
use depaper_matching::Runner;

use super::OcrZone;
use crate::document::custom_field::Definition;
use crate::{CustomValue, DataType, Date, Document};

mod number;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod values;

/// A test in the editor shows the transformed text even when the expression
/// rejects it. Only a successful blank reading can be omitted from a format.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ZoneText {
    pub value: Option<String>,
    pub regex_match: Option<bool>,
}

impl OcrZone {
    /// Call on the blocking worker that reads the page. A barcode reader has
    /// already supplied the text for a zone with the transform "qr_code".
    #[must_use]
    pub fn read_text(&self, raw: &str, order: DateOrder, runner: &Runner) -> ZoneText {
        let value = self.transform_text(raw.trim(), order);
        let regex_match = value
            .as_deref()
            .filter(|s| !s.is_empty() && !self.validation_regex.is_empty())
            .map(|s| runner.fits(&self.validation_regex, s));
        ZoneText { value, regex_match }
    }

    fn transform_text(&self, text: &str, order: DateOrder) -> Option<String> {
        if text.is_empty() {
            return Some(String::new());
        }
        let value = match self.transform.as_str() {
            "none" | "strip" | "qr_code" => text.to_owned(),
            "lowercase" => text.to_lowercase(),
            "uppercase" => text.to_uppercase(),
            "numeric" => {
                let digit = |c: char| c.is_ascii_digit();
                let keep = |c: char| digit(c) || matches!(c, '.' | ',' | '-');
                let inside = &text[text.find(digit)?..=text.rfind(digit)?];
                // Discarding a label outside the digits is safe. Inside,
                // drop a space only if the language recognizes the groups.
                if !inside.chars().all(keep) {
                    let language = self.ocr_language.split('+').next()?.trim();
                    number::read(inside, language, DataType::Float)?;
                }
                text.chars().filter(|&c| keep(c)).collect()
            }
            "strip_punctuation" => text
                .trim_matches(|c: char| {
                    c.is_ascii_punctuation()
                        || c.is_whitespace()
                        || matches!(c, '«' | '»' | '“' | '”' | '„' | '‘' | '’' | '–' | '—' | '…')
                })
                .to_owned(),
            "date" => self.date_in(text, order)?.to_string(),
            _ => return None,
        };
        (!value.is_empty() && !value.contains('\0')).then_some(value)
    }

    // The date transform has already consumed the input format. Reading its
    // ISO output with that format again could swap the day and the month.
    fn field_date(&self, text: &str, order: DateOrder) -> Option<Date> {
        if self.transform == "date" {
            return crate::document::custom_field::date(text);
        }
        self.date_in(text, order)
    }

    fn date_in(&self, text: &str, order: DateOrder) -> Option<Date> {
        let language = self.ocr_language.split('+').next()?.trim();
        if !self.date_format.is_empty() {
            let beginning = text
                .char_indices()
                .nth(256)
                .map_or(text, |(i, _)| &text[..i]);
            if let Ok(date) = jiff::civil::Date::strptime(&self.date_format, beginning)
                && date.year() >= 1900
            {
                return crate::document::custom_field::date(&date.to_string());
            }
        }
        depaper_dates::in_zone(text, order, &Languages::of_text_recognition(language))
    }
}

impl OcrZone {
    fn custom_value(
        &self,
        text: &str,
        field: &Definition,
        order: DateOrder,
    ) -> Option<CustomValue> {
        let kind = DataType::of(field.kind())?;
        let value: serde_json::Value = match kind {
            DataType::DocumentLink | DataType::Select => return None,
            DataType::String | DataType::LongText | DataType::Url => text.into(),
            DataType::Date => self.field_date(text, order)?.to_string().into(),
            DataType::Boolean => match text.to_lowercase().as_str() {
                "true" | "yes" | "1" | "ja" | "oui" | "si" | "x" => true.into(),
                "false" | "no" | "0" | "nein" | "non" => false.into(),
                _ => return None,
            },
            DataType::Integer | DataType::Float | DataType::Monetary => {
                let language = self.ocr_language.split('+').next()?.trim();
                number::read(text, language, kind)?.into()
            }
        };
        field.read(&value).ok().flatten()
    }
}

fn serial(text: &str) -> Option<i64> {
    if !text.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse()
        .ok()
        .filter(|&n| n <= Document::LARGEST_SERIAL_NUMBER)
}

/// Only fields with a value enter a change. Reading a template never clears
/// a field that somebody has already filled in.
#[derive(Debug, Default, PartialEq)]
pub struct Recognized {
    pub title: Option<String>,
    pub created: Option<Date>,
    pub serial: Option<i64>,
    pub fields: BTreeMap<i64, CustomValue>,
}

pub(super) fn assemble(
    zones: &[OcrZone],
    readings: &[ZoneText],
    formats: &serde_json::Map<String, serde_json::Value>,
    fields: &BTreeMap<i64, Definition>,
    order: DateOrder,
) -> Recognized {
    let mut result = Recognized::default();
    if readings.len() != zones.len() {
        return result;
    }
    let mut groups = BTreeMap::<String, Vec<_>>::new();
    for (zone, reading) in zones.iter().zip(readings) {
        let key = match zone.target.as_str() {
            "title" | "created" | "asn" => zone.target.clone(),
            "custom_field" => {
                let Some(id) = zone.custom_field_id else {
                    continue;
                };
                id.to_string()
            }
            _ => continue,
        };
        groups.entry(key).or_default().push((zone, reading));
    }
    for (key, mut parts) in groups {
        parts.sort_by_key(|(zone, _)| (zone.position, zone.id));
        let format = formats.get(&key).and_then(serde_json::Value::as_str);
        let Some(text) = combine(&parts, format) else {
            continue;
        };
        let (zone, _) = parts[0];
        match zone.target.as_str() {
            "title" => result.title = Some(text.chars().take(128).collect()),
            "created" => result.created = zone.field_date(&text, order),
            "asn" => result.serial = serial(&text),
            _ => {
                if let Some(id) = zone.custom_field_id
                    && let Some(field) = fields.get(&id)
                    && let Some(value) = zone.custom_value(&text, field, order)
                {
                    result.fields.insert(id, value);
                }
            }
        }
    }
    result
}

/// Keep missing pages and failed checks out of the result even if the
/// format never mentions the failed zone.
fn combine(parts: &[(&OcrZone, &ZoneText)], format: Option<&str>) -> Option<String> {
    let mut values = BTreeMap::new();
    let mut ordered = Vec::new();
    for &(zone, result) in parts {
        if result.regex_match == Some(false) {
            return None;
        }
        let value = result.value.as_deref()?;
        if values.insert(zone.name.as_str(), value).is_some() {
            return None;
        }
        if !value.is_empty() {
            ordered.push(value);
        }
    }
    if ordered.is_empty() {
        return None;
    }
    let Some(mut tail) = format.filter(|s| !s.is_empty()) else {
        return Some(ordered.join(" "));
    };
    let separator = |c: char| c.is_whitespace() || "-/.,;:|".contains(c);
    let mut out = String::new();
    let last = tail.rsplit_once('{').map_or(0, |(_, end)| end.len());
    // Trim only literal separators after the last value. The value itself
    // can end with punctuation, for example the period in "Inc.".
    let mut end_of_value = 0;
    while let Some((before, after)) = tail.split_once('{') {
        let (name, rest) = after.split_once('}')?;
        let value = values.get(name).copied().unwrap_or("");
        tail = rest;
        if value.is_empty() && rest.len() < last {
            out.push_str(before);
            out.truncate(end_of_value + out[end_of_value..].trim_end_matches(separator).len());
        } else {
            out.push_str(before);
            if value.is_empty() {
                tail = rest.trim_start_matches(separator);
            } else {
                // A short format can repeat one long zone many times.
                if out.len().saturating_add(value.len()) > 64 << 20 {
                    return None;
                }
                out.push_str(value);
                end_of_value = out.len();
            }
        }
    }
    out.push_str(tail);
    let out = out.trim();
    (end_of_value != 0 && !out.is_empty() && !out.contains('\0')).then(|| out.to_owned())
}
