//! Paths to fields of a JSON value, such as `results[].id`.

use std::fmt;

use serde_json::{Map, Value, json};

use crate::rules::plain;

/// One part of the path to a real field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Key(String),
    Index(usize),
}

/// The path to one field of one answer. The empty path is the whole value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Path(Vec<Part>);

impl Path {
    pub fn key(&self, key: &str) -> Self {
        self.with(Part::Key(key.into()))
    }

    pub fn index(&self, index: usize) -> Self {
        self.with(Part::Index(index))
    }

    fn with(&self, part: Part) -> Self {
        let mut parts = self.0.clone();
        parts.push(part);
        Self(parts)
    }
}

impl fmt::Display for Path {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (position, part) in self.0.iter().enumerate() {
            match part {
                Part::Key(key) if position == 0 => write!(formatter, "{key}")?,
                Part::Key(key) => write!(formatter, ".{key}")?,
                Part::Index(index) => write!(formatter, "[{index}]")?,
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    /// `**`: any number of parts, also none.
    Anything,
    /// `*`: one key.
    AnyKey,
    Key(String),
    /// `[]`
    AnyIndex,
    /// `[0]`
    Index(usize),
    /// `[name=invoice]`: the objects in an array that have this value. The name
    /// can be a path such as `data.status`.
    With(String, String),
}

impl Step {
    fn select<'v>(&self, values: &[&'v Value]) -> Vec<&'v Value> {
        let next = |value: &&'v Value| -> Vec<&'v Value> {
            match (self, *value) {
                (Self::Key(key), Value::Object(fields)) => fields.get(key).into_iter().collect(),
                (Self::AnyKey, Value::Object(fields)) => fields.values().collect(),
                (Self::AnyIndex, Value::Array(items)) => items.iter().collect(),
                (Self::Index(index), Value::Array(items)) => {
                    items.get(*index).into_iter().collect()
                }
                (Self::With(key, wanted), Value::Array(items)) => items
                    .iter()
                    .filter(|item| {
                        let mut keys = key.split('.');
                        let found = keys.try_fold(*item, |item, key| item.get(key));
                        found.is_some_and(|found| *wanted == plain(found))
                    })
                    .collect(),
                _ => Vec::new(),
            }
        };
        values.iter().flat_map(next).collect()
    }
}

/// A pattern for paths. `$` is the whole value, and `["a[].b"]` is a key with a
/// dot or brackets.
#[derive(Clone, Debug)]
pub struct Pattern {
    steps: Vec<Step>,
}

impl std::str::FromStr for Pattern {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut steps = Vec::new();
        let mut rest = text.strip_prefix('$').unwrap_or(text);
        while !rest.is_empty() {
            if let Some((key, after)) = rest
                .strip_prefix("[\"")
                .and_then(|inner| inner.split_once("\"]"))
            {
                steps.push(Step::Key(key.into()));
                rest = after;
                continue;
            }
            if let Some(inner) = rest.strip_prefix('[') {
                let (inner, after) = inner
                    .split_once(']')
                    .ok_or_else(|| format!("\"{text}\" has a \"[\" without a \"]\""))?;
                steps.push(if inner.is_empty() {
                    Step::AnyIndex
                } else if let Some((key, value)) = inner.split_once('=') {
                    Step::With(key.into(), value.into())
                } else {
                    let index = inner.parse();
                    Step::Index(index.map_err(|_| format!("\"[{inner}]\" in \"{text}\""))?)
                });
                rest = after;
                continue;
            }
            rest = rest.strip_prefix('.').unwrap_or(rest);
            let end = rest.find(['.', '[']).unwrap_or(rest.len());
            steps.push(match &rest[..end] {
                "" => return Err(format!("\"{text}\" has an empty part")),
                "**" => Step::Anything,
                "*" => Step::AnyKey,
                key => Step::Key(key.into()),
            });
            rest = &rest[end..];
        }
        Ok(Self { steps })
    }
}

impl Pattern {
    /// Whether the pattern describes the path. A step with a condition on the
    /// value never matches here.
    pub fn matches(&self, path: &Path) -> bool {
        fn matches(steps: &[Step], parts: &[Part]) -> bool {
            match (steps, parts) {
                ([], []) => true,
                ([Step::Anything, rest @ ..], _) => {
                    matches(rest, parts) || (!parts.is_empty() && matches(steps, &parts[1..]))
                }
                ([step, steps @ ..], [part, parts @ ..]) => {
                    let one = match (step, part) {
                        (Step::Key(wanted), Part::Key(found)) => {
                            let end = wanted.strip_prefix('*').unwrap_or_default();
                            wanted == found || !end.is_empty() && found.ends_with(end)
                        }
                        (Step::Index(wanted), Part::Index(found)) => wanted == found,
                        (Step::AnyKey, Part::Key(_)) | (Step::AnyIndex, Part::Index(_)) => true,
                        _ => false,
                    };
                    one && matches(steps, parts)
                }
                _ => false,
            }
        }
        matches(&self.steps, &path.0)
    }

    /// The parts of a value that the pattern selects, in their order.
    pub fn select<'v>(&self, value: &'v Value) -> Vec<&'v Value> {
        let steps = self.steps.iter();
        steps.fold(vec![value], |found, step| step.select(&found))
    }

    /// Whether the pattern selects nothing only because a list on its way is
    /// empty. A field that does not exist is something else.
    pub fn meets_an_empty_list(&self, value: &Value) -> bool {
        let mut found = vec![value];
        for step in &self.steps {
            let is_list = matches!(step, Step::AnyIndex | Step::Index(_) | Step::With(..));
            if is_list
                && found
                    .iter()
                    .any(|value| value.as_array().is_some_and(Vec::is_empty))
            {
                return true;
            }
            found = step.select(&found);
        }
        false
    }

    /// Writes a value to the one place that the pattern describes, and makes
    /// the objects and arrays on the way.
    pub fn put(&self, target: &mut Value, value: Value) -> Result<(), String> {
        let mut place = target;
        for step in &self.steps {
            match step {
                Step::Key(key) => {
                    if !place.is_object() {
                        *place = Value::Object(Map::new());
                    }
                    let fields = place.as_object_mut().expect("it is an object now");
                    place = fields.entry(key).or_insert(Value::Null);
                }
                Step::Index(_) | Step::With(..) => {
                    if !place.is_array() {
                        *place = Value::Array(Vec::new());
                    }
                    let items = place.as_array_mut().expect("it is an array now");
                    let index = match step {
                        Step::Index(index) => *index,
                        Step::With(key, value) => {
                            let has_value = |item: &Value| item.get(key) == Some(&json!(value));
                            let found = items.iter().position(has_value);
                            found.unwrap_or_else(|| {
                                items.push(json!({ key: value }));
                                items.len() - 1
                            })
                        }
                        _ => unreachable!("the outer match has only these two"),
                    };
                    if items.len() <= index {
                        items.resize(index + 1, Value::Null);
                    }
                    place = &mut items[index];
                }
                Step::Anything | Step::AnyKey | Step::AnyIndex => {
                    return Err("the pattern describes more than one place".into());
                }
            }
        }
        *place = value;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(text: &str) -> Pattern {
        text.parse().unwrap()
    }

    #[test]
    fn a_pattern_describes_paths() {
        let path = Path::default().key("results").index(3).key("owner");
        for text in [
            "results[].owner",
            "results[3].owner",
            "**.owner",
            "results[].*",
            "**",
        ] {
            assert!(pattern(text).matches(&path), "{text}");
        }
        for text in ["results[2].owner", "owner", "results[]", "*.owner", "$"] {
            assert!(!pattern(text).matches(&path), "{text}");
        }
        assert!(pattern("$").matches(&Path::default()));
        assert!(pattern("[\"a.b\"]").matches(&Path::default().key("a.b")));
        // `only` makes such a key.
        let count = Path::default().key("body").key("results[].count").index(6);
        assert!(pattern("body[\"results[].count\"][6]").matches(&count));
        assert!(!pattern("body.results[].count[6]").matches(&count));
        assert!(pattern("**.id").matches(&Path::default().key("id")));
        for (name, fits) in [
            ("a/b-end.json", true),
            ("end.json", false),
            ("b-end.jsonl", false),
        ] {
            let name = Path::default().key(name);
            assert_eq!(pattern("[\"*-end.json\"]").matches(&name), fits);
        }
    }

    #[test]
    fn a_pattern_selects_values() {
        let value = json!({"results": [{"id": 1, "name": "a"}, {"id": 2, "name": "b"}]});
        assert_eq!(
            pattern("results[].id").select(&value),
            [&json!(1), &json!(2)]
        );
        assert_eq!(pattern("results[name=b].id").select(&value), [&json!(2)]);
        assert!(pattern("results[].color").select(&value).is_empty());
    }

    #[test]
    fn an_empty_list_is_not_a_missing_field() {
        let value = json!({"results": [], "more": [{"tags": []}, {"tags": [1]}]});
        for text in [
            "results[].id",
            "results[0].id",
            "results[id=1]",
            "more[0].tags[]",
        ] {
            assert!(pattern(text).meets_an_empty_list(&value), "{text}");
        }
        for text in [
            "results",
            "result[].id",
            "more[].name",
            "more[1].tags[]",
            "$",
        ] {
            assert!(!pattern(text).meets_an_empty_list(&value), "{text}");
        }
    }

    #[test]
    fn a_value_is_written_to_its_place() {
        let mut value = Value::Null;
        for (text, new) in [
            ("results[1].id", 7),
            ("results[1].id", 8),
            ("users[name=b].id", 1),
            ("users[name=b].size", 2),
        ] {
            pattern(text).put(&mut value, new.into()).unwrap();
        }
        let expected = json!({
            "results": [null, {"id": 8}],
            "users": [{"name": "b", "id": 1, "size": 2}]
        });
        assert_eq!(value, expected);
        assert!(pattern("results[].id").put(&mut value, 1.into()).is_err());
    }

    #[test]
    fn a_broken_pattern_is_refused() {
        for text in ["results[", "results[x]", "results[\"x]", "a..b"] {
            assert!(text.parse::<Pattern>().is_err(), "{text}");
        }
    }
}
