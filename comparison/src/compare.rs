//! Finds the differences between a recorded answer and a new one, and sorts
//! out the deliberate ones from `differences.yaml`.

use std::fmt;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::path::{Path, Pattern};
use crate::rules::Answer;
use crate::run::Variant;

/// One field that is not the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub step: String,
    pub field: Path,
    /// Nothing means that the field is not there.
    pub reference: Option<Value>,
    pub found: Option<Value>,
}

/// A value in a message. A long one is cut.
pub(crate) fn show(value: Option<&Value>) -> String {
    let text = value.map_or_else(|| "nothing".into(), Value::to_string);
    if text.chars().count() > 300 {
        return text.chars().take(300).chain("...".chars()).collect();
    }
    text
}

impl fmt::Display for Difference {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            step,
            field,
            reference,
            found,
        } = self;
        write!(
            formatter,
            "{step}: the field {field} is {} in the reference and {} here",
            show(reference.as_ref()),
            show(found.as_ref())
        )
    }
}

pub fn differences(step: &str, reference: &Answer, found: &Answer) -> Result<Vec<Difference>> {
    let mut all = Vec::new();
    let values = (
        serde_json::to_value(reference)?,
        serde_json::to_value(found)?,
    );
    compare(
        step,
        &Path::default(),
        Some(&values.0),
        Some(&values.1),
        &mut all,
    );
    Ok(all)
}

pub(crate) fn compare(
    step: &str,
    path: &Path,
    reference: Option<&Value>,
    found: Option<&Value>,
    all: &mut Vec<Difference>,
) {
    match (reference, found) {
        (Some(Value::Object(reference)), Some(Value::Object(found))) => {
            for (key, value) in reference {
                compare(step, &path.key(key), Some(value), found.get(key), all);
            }
            for (key, value) in found
                .iter()
                .filter(|(key, _)| !reference.contains_key(*key))
            {
                compare(step, &path.key(key), None, Some(value), all);
            }
        }
        (Some(Value::Array(reference)), Some(Value::Array(found))) => {
            for index in 0..reference.len().max(found.len()) {
                compare(
                    step,
                    &path.index(index),
                    reference.get(index),
                    found.get(index),
                    all,
                );
            }
        }
        (reference, found) if reference == found => {}
        (reference, found) => all.push(Difference {
            step: step.into(),
            field: path.clone(),
            reference: reference.cloned(),
            found: found.cloned(),
        }),
    }
}

/// A difference that somebody decided.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deliberate {
    /// A case pattern with optional `*`, or the exact name of a variant.
    pub case: String,
    /// The field, for example `status` or `body.results[].name`.
    pub field: String,
    /// The value in the reference. Without it, the field is not there.
    #[serde(default, deserialize_with = "also_null")]
    pub reference: Option<Value>,
    #[serde(default, deserialize_with = "also_null")]
    pub depaper: Option<Value>,
    /// The issue with the decision.
    pub issue: u32,
    pub reason: String,
}

impl fmt::Display for Deliberate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}: the field {} is {} in the reference and {} here (#{})",
            self.case,
            self.field,
            show(self.reference.as_ref()),
            show(self.depaper.as_ref()),
            self.issue
        )
    }
}

/// `null` is a value here. It is not the same as a field that is not there.
fn also_null<'de, D: Deserializer<'de>>(value: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(value).map(Some)
}

pub struct DeliberateList(Vec<(Deliberate, Pattern)>);

impl DeliberateList {
    pub fn read(text: &str) -> Result<Self> {
        let entries: Vec<Deliberate> = serde_saphyr::from_str(text).context("differences.yaml")?;
        let entries = entries.into_iter().map(|entry| {
            ensure!(
                !entry.reason.trim().is_empty(),
                "the difference in {} has no reason",
                entry.case
            );
            let pattern = entry.field.parse().map_err(anyhow::Error::msg)?;
            Ok((entry, pattern))
        });
        Ok(Self(entries.collect::<Result<_>>()?))
    }

    pub fn entries(&self) -> impl Iterator<Item = &Deliberate> {
        self.0.iter().map(|(entry, _)| entry)
    }

    /// The position of the entry that allows the difference. It must name both
    /// values, so that another change of the same field is still found.
    pub fn find(&self, variant: &Variant, difference: &Difference) -> Option<usize> {
        let exact = variant.to_string();
        self.0.iter().position(|(entry, field)| {
            (entry.case == exact || fits(&entry.case, &variant.case))
                && field.matches(&difference.field)
                && entry.reference == difference.reference
                && entry.depaper == difference.found
        })
    }
}

/// Whether the pattern describes the text. `*` stands for any text.
pub fn fits(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((start, rest)) => text.strip_prefix(start).is_some_and(|text| {
            let ends = text
                .char_indices()
                .map(|(position, _)| position)
                .chain([text.len()]);
            ends.into_iter()
                .any(|position| fits(rest, &text[position..]))
        }),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_migration_guide_covers_every_deliberate_api_decision() {
        let guide = include_str!("../../docs/migration-api.md");
        let list = DeliberateList::read(include_str!("../differences.yaml")).unwrap();
        let missing: std::collections::BTreeSet<_> = list
            .entries()
            .map(|entry| entry.issue)
            .filter(|issue| {
                !guide.contains(&format!(
                    "[#{issue}](https://github.com/stokaro/depaper/issues/{issue})"
                ))
            })
            .collect();
        assert!(
            missing.is_empty(),
            "update docs/migration-api.md for {missing:?}"
        );
        assert!(include_str!("../../docs/migration.md").contains("](migration-api.md)"));
    }

    fn answer(body: Value) -> Answer {
        Answer {
            status: 200,
            headers: [].into(),
            body,
        }
    }

    #[test]
    fn each_different_field_is_named() {
        let reference = answer(json!({"results": [{"id": 1, "name": "a"}], "count": 1}));
        let found = answer(json!({"results": [{"id": 1, "title": "a"}], "count": 1.0}));
        let all = differences("GET /api/tags/", &reference, &found).unwrap();
        let fields: Vec<_> = all
            .iter()
            .map(|difference| difference.field.to_string())
            .collect();
        assert_eq!(
            fields,
            [
                "body.count",
                "body.results[0].name",
                "body.results[0].title"
            ]
        );
        assert_eq!(all[1].found, None);
        assert!(
            all[1]
                .to_string()
                .contains("\"a\" in the reference and nothing here")
        );
    }

    fn admin(case: &str) -> Variant {
        Variant {
            case: case.into(),
            user: "admin".into(),
            version: 10,
        }
    }

    #[test]
    fn a_deliberate_difference_is_for_one_pair_of_values() {
        let list = "- {case: auth/*, field: status, reference: 403, depaper: 401, issue: 24, reason: one rule}";
        let list = DeliberateList::read(list).unwrap();
        let mut difference = Difference {
            step: "GET /api/tags/".into(),
            field: Path::default().key("status"),
            reference: Some(403.into()),
            found: Some(401.into()),
        };
        assert_eq!(list.find(&admin("auth/none"), &difference), Some(0));
        assert_eq!(list.find(&admin("tags/none"), &difference), None);
        difference.found = Some(500.into());
        assert_eq!(list.find(&admin("auth/none"), &difference), None);
    }

    #[test]
    fn a_permission_difference_applies_to_one_user_and_version() {
        let list = DeliberateList::read(
            "- {case: 'tasks/list (admin, v10)', field: body, reference: null, depaper: 12, issue: 961, reason: counts}",
        )
        .unwrap();
        let difference = Difference {
            step: "GET /api/tasks/".into(),
            field: Path::default().key("body"),
            reference: Some(Value::Null),
            found: Some(12.into()),
        };
        let mut variant = admin("tasks/list");
        assert_eq!(list.find(&variant, &difference), Some(0));
        variant.version = 9;
        assert_eq!(list.find(&variant, &difference), None);
        variant.version = 10;
        variant.user = "viewer".into();
        assert_eq!(list.find(&variant, &difference), None);
    }

    #[test]
    fn null_is_not_a_field_that_is_missing() {
        let read = |text: &str| DeliberateList::read(text).unwrap();
        let missing = read("- {case: a, field: x, reference: 1, issue: 1, reason: r}");
        let null = read("- {case: a, field: x, reference: 1, depaper: null, issue: 1, reason: r}");
        let mut difference = Difference {
            step: String::new(),
            field: Path::default().key("x"),
            reference: Some(1.into()),
            found: None,
        };
        let case = admin("a");
        assert!(missing.find(&case, &difference).is_some());
        assert!(null.find(&case, &difference).is_none());
        difference.found = Some(Value::Null);
        assert!(missing.find(&case, &difference).is_none());
        assert!(null.find(&case, &difference).is_some());
    }

    #[test]
    fn a_star_stands_for_any_text() {
        assert!(fits("tags/*", "tags/list") && fits("*", "x") && fits("a*c*e", "abcde"));
        assert!(!fits("tags/*", "users/list") && !fits("a*c", "ab"));
    }
}
