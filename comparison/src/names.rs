//! The names of the synthetic objects. Two servers can number the same object
//! differently, so cases and recorded answers use names like `{tag.invoice}`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::encode_part;

/// A name such as `{tag.invoice}`, or a part of a time: `{added.letter:year}`.
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{([a-z_]+)\.([A-Za-z0-9_-]+)(?::([a-z]+))?\}").expect("the pattern is valid")
});

/// The names of each kind, with their values.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Names {
    kinds: BTreeMap<String, BTreeMap<String, String>>,
}

impl Names {
    /// The reference API gives times down to microseconds. Its v3.6.3
    /// exporter drops digits after milliseconds. Keep a filter boundary
    /// on the same record, including the offset of its local time.
    pub fn use_export_precision(&mut self) {
        for kind in ["added", "modified", "created", "expiration"] {
            if let Some(times) = self.kinds.get_mut(kind) {
                for time in times.values_mut() {
                    if let Some(dot) = time.find('.') {
                        let start = dot + 1;
                        let digits = time[start..].bytes().take_while(u8::is_ascii_digit).count();
                        if digits > 3 {
                            time.replace_range(start + 3..start + digits, "");
                        }
                    }
                }
            }
        }
    }

    /// Gives the value a name of the form `kind.name`.
    pub fn insert(&mut self, name: &str, value: impl Into<String>) -> Result<()> {
        let Some((kind, name)) = name.split_once('.') else {
            bail!("the name \"{name}\" needs the form kind.name");
        };
        let value = value.into();
        // `cargo xtask compare` looks for them in the logs and answers of Depaper.
        match kind {
            "password" | "secret" | "token" => depaper_test_records::secret(&value),
            "cookie" => value
                .split("; ")
                .filter_map(|cookie| cookie.split_once('='))
                .filter(|(name, _)| name.ends_with("sessionid"))
                .for_each(|(_, session)| depaper_test_records::secret(session)),
            _ => {}
        }
        self.kinds
            .entry(kind.into())
            .or_default()
            .insert(name.into(), value);
        Ok(())
    }

    /// Adds the other names. They replace equal ones.
    pub fn extend(&mut self, other: Self) {
        for (kind, names) in other.kinds {
            self.kinds.entry(kind).or_default().extend(names);
        }
    }

    /// The value of a name. The kind `basic` is the credential of a user for
    /// HTTP basic authentication.
    pub fn get(&self, kind: &str, name: &str) -> Option<String> {
        if kind == "basic" {
            let password = self.get("password", name)?;
            return Some(BASE64_STANDARD.encode(format!("{name}:{password}")));
        }
        self.kinds.get(kind)?.get(name).cloned()
    }

    /// The name of an object with this number, as it stands in a recording.
    pub fn name_of(&self, kind: &str, id: &str) -> String {
        self.find(kind, id)
            .unwrap_or_else(|| format!("{{{kind}.?}}"))
    }

    /// The same, if there is an object with this value.
    pub fn find(&self, kind: &str, value: &str) -> Option<String> {
        let mut names = self.kinds.get(kind)?.iter();
        let (name, _) = names.find(|(_, known)| *known == value)?;
        Some(format!("{{{kind}.{name}}}"))
    }

    /// The name in a recorded value such as `{tag.invoice}` or `{tag.?}`.
    pub fn in_recording(text: &str) -> Option<&str> {
        let name = text.strip_prefix('{')?.strip_suffix('}')?;
        let is_name = name.ends_with(".?") || NAME.find(text)?.len() == text.len();
        is_name.then_some(name)
    }

    /// The names in a text that must be times, because it uses a part of them.
    pub fn times_in(text: &str) -> impl Iterator<Item = String> {
        let found = NAME
            .captures_iter(text)
            .filter(|found| found.get(3).is_some());
        found.map(|found| format!("{}.{}", &found[1], &found[2]))
    }

    /// Replaces the names in a text by their values.
    pub fn fill(&self, text: &str) -> Result<String> {
        self.fill_with(text, |value| value)
    }

    /// The same for an address. A plus sign in a value would be a space there.
    pub fn fill_address(&self, text: &str) -> Result<String> {
        self.fill_with(text, |value| encode_part(&value))
    }

    fn fill_with(&self, text: &str, encode: impl Fn(String) -> String) -> Result<String> {
        let mut filled = String::new();
        let mut end = 0;
        for found in NAME.captures_iter(text) {
            let whole = found.get(0).expect("group 0 always exists");
            let Some(value) = self.get(&found[1], &found[2]) else {
                bail!("there is no {}", whole.as_str());
            };
            let value = match found.get(3) {
                Some(part) => part_of_time(&value, part.as_str())
                    .with_context(|| format!("{} is no part of a time", whole.as_str()))?
                    .to_owned(),
                None => value,
            };
            filled += &text[end..whole.start()];
            filled += &encode(value);
            end = whole.end();
        }
        Ok(filled + &text[end..])
    }

    /// The same for each text of a JSON value. A text that is only the name of
    /// an object becomes a number.
    pub fn fill_json(&self, value: &Value) -> Result<Value> {
        Ok(match value {
            Value::String(text) => {
                let filled = self.fill(text)?;
                let is_object = NAME
                    .find(text)
                    .is_some_and(|found| found.len() == text.len());
                // These can be all digits, but they are texts.
                let is_text = ["{password.", "{code.", "{used_code."]
                    .iter()
                    .any(|kind| text.starts_with(kind));
                match filled.parse::<i64>() {
                    Ok(id) if is_object && !is_text => id.into(),
                    _ => filled.into(),
                }
            }
            Value::Array(items) => {
                let items: Result<Vec<_>> = items.iter().map(|item| self.fill_json(item)).collect();
                items?.into()
            }
            Value::Object(fields) => {
                let fields: Result<serde_json::Map<_, _>> = fields
                    .iter()
                    .map(|(key, value)| Ok((self.fill(key)?, self.fill_json(value)?)))
                    .collect();
                fields?.into()
            }
            other => other.clone(),
        })
    }
}

/// A part of a time such as `2026-12-22T18:30:00.123456+05:30`.
fn part_of_time<'a>(time: &'a str, part: &str) -> Option<&'a str> {
    match part {
        "date" => time.get(..10),
        "year" => time.get(..4),
        "month" => time.get(5..7),
        "day" => time.get(8..10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn names_become_values_and_numbers_become_names() {
        let mut names = Names::default();
        names.insert("tag.invoice", "7").unwrap();
        names.insert("user.anna", "7").unwrap();
        assert_eq!(
            names.fill("/api/tags/{tag.invoice}/").unwrap(),
            "/api/tags/7/"
        );
        let filled =
            names.fill_json(&json!({"tags": ["{tag.invoice}"], "query": "[{tag.invoice}]"}));
        assert_eq!(filled.unwrap(), json!({"tags": [7], "query": "[7]"}));
        assert_eq!(names.name_of("tag", "7"), "{tag.invoice}");
        assert_eq!(names.name_of("tag", "8"), "{tag.?}");
        assert!(names.fill("{tag.paid}").is_err());
    }

    #[test]
    fn limits_after_an_import_use_the_precision_of_the_export() {
        let mut names = Names::default();
        let precise = "2026-12-22T18:30:00.123987+05:30";
        names.insert("added.letter", precise).unwrap();
        names.insert("created.bill", "2026-12-22").unwrap();
        names
            .insert("expiration.bundle", "2026-12-23T09:00:00.092Z")
            .unwrap();
        names.insert("content.receipt", precise).unwrap();
        names.use_export_precision();
        assert_eq!(
            names.fill("{added.letter}").unwrap(),
            "2026-12-22T18:30:00.123+05:30"
        );
        assert_eq!(names.fill("{created.bill}").unwrap(), "2026-12-22");
        assert_eq!(
            names.fill("{expiration.bundle}").unwrap(),
            "2026-12-23T09:00:00.092Z"
        );
        assert_eq!(names.fill("{content.receipt}").unwrap(), precise);
    }

    #[test]
    fn a_time_can_be_a_limit_in_an_address() {
        let mut names = Names::default();
        let time = "2026-12-22T18:30:00.123456+05:30";
        names.insert("added.letter", time).unwrap();
        assert_eq!(
            names
                .fill_address("/a?gt={added.letter}&day={added.letter:day}")
                .unwrap(),
            "/a?gt=2026-12-22T18%3A30%3A00.123456%2B05%3A30&day=22"
        );
        assert_eq!(names.fill("{added.letter:date}").unwrap(), "2026-12-22");
        assert!(names.fill("{added.letter:week}").is_err());
    }

    #[test]
    fn a_user_has_a_basic_credential() {
        let mut names = Names::default();
        names.insert("password.anna", "x").unwrap();
        assert_eq!(names.fill("Basic {basic.anna}").unwrap(), "Basic YW5uYTp4");
    }
}
