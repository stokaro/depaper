//! Turns an answer into the form that is recorded and compared. Values that
//! differ between two servers or two runs become a description of their form.
//! `rules.yaml` says which ones.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime, UtcOffset};

use crate::clock::{self, Period};
use crate::names::Names;
use crate::operations::Operation;
use crate::path::{Path, Pattern};
use crate::zip;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesText {
    headers: Vec<String>,
    shapes: BTreeMap<String, ShapeText>,
    fields: Vec<FieldText>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShapeText {
    like: String,
    #[serde(default)]
    write: Option<String>,
    sample: Value,
    /// The value is a time with this offset, also when it does not say so.
    #[serde(default)]
    offset: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldText {
    #[serde(default)]
    on: String,
    field: String,
    #[serde(default)]
    is: Option<String>,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    known: Option<String>,
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    keys: Option<String>,
    #[serde(default)]
    each: Option<String>,
    #[serde(default)]
    sorted: bool,
}

pub struct Rules {
    headers: Vec<String>,
    shapes: BTreeMap<String, Shape>,
    fields: Vec<Field>,
}

/// The form of a value, such as a time or a random text.
struct Shape {
    like: Regex,
    write: String,
    sample: Value,
    offset: Option<UtcOffset>,
}

struct Field {
    /// The begin of the operation, for example `GET /api/tags/`, or a path.
    on: String,
    pattern: Pattern,
    change: Change,
}

enum Change {
    Shape(String),
    /// The number of an object of this kind.
    Id(String),
    /// A value that can be such a number, or something else. Only the number of
    /// an object with a name is replaced. If it is a text, the name has quotes,
    /// so that the difference from a number stays visible.
    Known(String),
    /// The path of a file with such a number in its name.
    File(String),
    /// The names of the fields are numbers of objects of this kind.
    Keys(String),
    /// All elements of the array have this shape. It is written once, because
    /// their number has no meaning.
    Each(String),
    /// The order of the array has no meaning.
    Sort,
}

/// An answer as the server sent it.
#[derive(Clone, Debug, Default)]
pub struct RawAnswer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// An answer in the recorded form.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub status: u16,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub body: Value,
}

/// What the rules need to know about the request of an answer.
pub struct Situation<'a> {
    pub operation: &'a Operation,
    pub names: &'a Names,
    /// The address of the server, without a slash at the end.
    pub base: &'a str,
    /// The case is about the words of a message.
    pub exact_text: bool,
    /// The dates of the run in the time zone of the servers. There are two if
    /// midnight was in between.
    pub today: &'a [String],
    pub times: Period,
}

const TEXT: &str = "<text>";
const TODAY: &str = "<today>";

impl RawAnswer {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(found, _)| found == name)
            .map(|(_, value)| value.as_str())
    }

    fn content_type(&self) -> &str {
        let header = self.header("content-type").unwrap_or_default();
        header.split(';').next().unwrap_or_default().trim()
    }

    /// The body, if it is JSON.
    pub fn json(&self) -> Option<Value> {
        let kind = self.content_type();
        if kind != "application/json" && !kind.ends_with("+json") {
            return None;
        }
        serde_json::from_slice(&self.body).ok()
    }
}

impl Rules {
    pub fn read(text: &str) -> Result<Self> {
        let text: RulesText = serde_saphyr::from_str(text).context("rules.yaml")?;
        let mut shapes = BTreeMap::new();
        for (name, shape) in text.shapes {
            let like = Regex::new(&format!("^(?:{})$", shape.like))
                .with_context(|| format!("the shape {name} in rules.yaml"))?;
            let sample = plain(&shape.sample);
            anyhow::ensure!(
                like.is_match(&sample),
                "the sample of the shape {name} does not have it"
            );
            let offset = match shape.offset {
                Some(text) => Some(
                    clock::offset(&text)
                        .with_context(|| format!("the offset of the shape {name}"))?,
                ),
                None => None,
            };
            anyhow::ensure!(
                offset.is_none() || shape.write.is_none(),
                "the text for a time such as {name} is its name"
            );
            let write = shape.write.unwrap_or_else(|| format!("<{name}>"));
            shapes.insert(
                name,
                Shape {
                    like,
                    write,
                    sample: shape.sample,
                    offset,
                },
            );
        }
        let fields = text.fields.into_iter().map(|field| {
            let kinds = [
                field.is.map(|shape| match shapes.contains_key(&shape) {
                    true => Ok(Change::Shape(shape)),
                    false => Err(shape),
                }),
                field.id.map(|kind| Ok(Change::Id(kind))),
                field.known.map(|kind| Ok(Change::Known(kind))),
                field.file.map(|kind| Ok(Change::File(kind))),
                field.keys.map(|kind| Ok(Change::Keys(kind))),
                field.each.map(|shape| match shapes.contains_key(&shape) {
                    true => Ok(Change::Each(shape)),
                    false => Err(shape),
                }),
                field.sorted.then_some(Ok(Change::Sort)),
            ];
            let mut kinds = kinds.into_iter().flatten();
            let (Some(Ok(change)), None) = (kinds.next(), kinds.next()) else {
                anyhow::bail!(
                    "the rule for {} needs one of a known shape, id, known, file, keys, each and \
                     sorted",
                    field.field
                );
            };
            let pattern = field.field.parse().map_err(anyhow::Error::msg)?;
            Ok(Field {
                on: field.on,
                pattern,
                change,
            })
        });
        Ok(Self {
            fields: fields.collect::<Result<_>>()?,
            headers: text.headers,
            shapes,
        })
    }

    pub fn apply(&self, raw: &RawAnswer, context: &Situation) -> Answer {
        let mut headers = BTreeMap::new();
        for name in &self.headers {
            let path = Path::default().key("headers").key(name);
            let values = raw.headers.iter().filter(|(found, _)| found == name);
            let values: Vec<_> = values
                .map(|(_, value)| match name.as_str() {
                    "set-cookie" => cookie(value),
                    _ => plain(&self.value(&json!(value), &path, raw.status, context)),
                })
                .collect();
            if !values.is_empty() {
                headers.insert(name.clone(), values.join(" | "));
            }
        }
        Answer {
            status: raw.status,
            headers,
            body: self.body(raw, context),
        }
    }

    fn body(&self, raw: &RawAnswer, context: &Situation) -> Value {
        if raw.body.is_empty() {
            return Value::Null;
        }
        let root = Path::default();
        if let Some(value) = raw.json() {
            return self.value(&value, &root, raw.status, context);
        }
        match raw.content_type() {
            // The words and the markup of a page belong to its authors.
            "text/html" => json!("<page>"),
            "text/plain" => {
                let text = String::from_utf8_lossy(&raw.body);
                self.value(&json!(text), &root, raw.status, context)
            }
            _ => self.file(&raw.body, &root.key("file"), raw.status, context),
        }
    }

    /// The description of a file after the rules. A rule can allow another
    /// content, because two programs do not write the same thumbnail.
    pub fn file(&self, content: &[u8], path: &Path, status: u16, context: &Situation) -> Value {
        json!({ "file": self.value(&describe(content), path, status, context) })
    }

    /// The files of a folder. Their names go through the rules too.
    pub fn files(&self, files: &BTreeMap<String, Vec<u8>>, context: &Situation) -> Value {
        let described = files.iter();
        let described = described.map(|(name, content)| (name.clone(), describe(content)));
        let described = Value::Object(described.collect());
        self.value(&described, &Path::default(), 200, context)
    }

    pub fn value(&self, value: &Value, path: &Path, status: u16, context: &Situation) -> Value {
        let method_and_path = context.operation.to_string();
        let mut rules = self.fields.iter().filter(|field| {
            (method_and_path.starts_with(&field.on)
                || context.operation.path.starts_with(&field.on))
                && field.pattern.matches(path)
        });
        let changed = match value {
            Value::Object(fields) => {
                let kind = rules.find_map(|rule| match &rule.change {
                    Change::Keys(kind) => Some(kind),
                    _ => None,
                });
                let field = |(key, value): (&String, &Value)| {
                    let key = match kind {
                        Some(kind) => name_of_key(key, kind, context.names),
                        None => replace_base(key, context.base),
                    };
                    let value = self.value(value, &path.key(&key), status, context);
                    (key, value)
                };
                return Value::Object(fields.iter().map(field).collect());
            }
            Value::Array(items) => {
                let rules: Vec<_> = rules.map(|rule| &rule.change).collect();
                let shape = rules.iter().find_map(|change| match change {
                    Change::Each(shape) => Some(&self.shapes[shape]),
                    _ => None,
                });
                let described = |shape: &Shape| {
                    let mut texts = items
                        .iter()
                        .map(|item| shape.describe(item, &context.times));
                    let first = texts.next()??;
                    texts
                        .all(|text| text.as_ref() == Some(&first))
                        .then_some(first)
                };
                if let Some(text) = shape.and_then(described) {
                    return json!([text]);
                }
                let mut items: Vec<_> = (0..)
                    .zip(items)
                    .map(|(index, item)| self.value(item, &path.index(index), status, context))
                    .collect();
                if rules.iter().any(|change| matches!(change, Change::Sort)) {
                    items.sort_by_cached_key(Value::to_string);
                }
                return Value::Array(items);
            }
            Value::Null => return Value::Null,
            value => rules.find_map(|rule| match &rule.change {
                Change::Shape(shape) => self.shapes[shape].describe(value, &context.times),
                Change::Id(kind) if value.is_i64() => {
                    Some(context.names.name_of(kind, &plain(value)))
                }
                Change::Known(kind) => {
                    let name = context.names.name_of(kind, &plain(value));
                    let name = if value.is_string() {
                        format!("'{name}'")
                    } else {
                        name
                    };
                    (!name.contains(".?}")).then_some(name)
                }
                Change::File(kind) => {
                    let path = value.as_str()?;
                    let name = name_of_key(path, kind, context.names);
                    (name != path).then_some(name)
                }
                Change::Id(_) | Change::Keys(_) | Change::Each(_) | Change::Sort => None,
            }),
        };
        match (changed, value) {
            (Some(text), _) => text.into(),
            (None, Value::String(text)) => {
                let is_message =
                    (400..500).contains(&status) && !context.exact_text && !text.is_empty();
                if is_message
                    && !matches!(path.to_string().as_str(), text if text.starts_with("headers"))
                {
                    return TEXT.into();
                }
                let text = replace_base(text, context.base);
                let text = context
                    .today
                    .iter()
                    .fold(text, |text, day| text.replace(day, TODAY));
                text.into()
            }
            (None, value) => value.clone(),
        }
    }

    /// Makes a valid value from a recorded one, for the server that plays
    /// recordings back. It is the opposite of `value`. `start` is a time at the
    /// begin of the run.
    pub fn sample(
        &self,
        recorded: &str,
        base: &str,
        start: OffsetDateTime,
        id: &mut dyn FnMut(&str) -> i64,
    ) -> Value {
        if let Some(name) = Names::in_recording(recorded) {
            return id(name).into();
        }
        let quoted = recorded
            .strip_prefix('\'')
            .and_then(|text| text.strip_suffix('\''));
        if let Some(name) = quoted.and_then(Names::in_recording) {
            return id(name).to_string().into();
        }
        if let Some(sample) = self
            .shapes
            .values()
            .find_map(|shape| shape.sample(recorded, start))
        {
            return sample;
        }
        // The name of a file, such as `{document.recipe}_v2.pdf`.
        let end = recorded.find('}').map_or(0, |end| end + 1);
        let start = recorded[..end].rfind('{').unwrap_or(0);
        let mut recorded = std::borrow::Cow::Borrowed(recorded);
        if let Some(name) = Names::in_recording(&recorded[start..end]) {
            let number = format!("{:07}", id(name));
            recorded.to_mut().replace_range(start..end, &number);
        }
        let today = today();
        recorded
            .replace("<server>", base)
            .replace(TODAY, &today)
            .into()
    }
}

/// The date in the time zone of the servers, which `compose.yaml` sets.
pub fn today() -> String {
    days_ago(0)
}

pub fn days_ago(days: i64) -> String {
    (in_zone(OffsetDateTime::now_utc()).date() - Duration::days(days)).to_string()
}

/// How much of the day is left in this time zone.
pub fn time_until_midnight(now: OffsetDateTime) -> Duration {
    Duration::DAY - (in_zone(now).time() - time::Time::MIDNIGHT)
}

fn in_zone(time: OffsetDateTime) -> OffsetDateTime {
    time.to_offset(UtcOffset::from_hms(5, 30, 0).expect("the offset is valid"))
}

impl Shape {
    /// The text that stands for a value of this form, or nothing if the value
    /// has another form or another type. The difference stays visible then.
    fn describe(&self, value: &Value, times: &Period) -> Option<String> {
        let mut text = self.text(value)?;
        if let Some(offset) = self.offset {
            // `<local time>` becomes `<local time of this case>`.
            let end = times.describe(clock::read(&plain(value), offset)?)?;
            text.insert_str(text.len() - 1, &end);
        }
        Some(text)
    }

    /// The same without a look at the clock.
    fn text(&self, value: &Value) -> Option<String> {
        if value.is_string() != self.sample.is_string() {
            return None;
        }
        let value = plain(value);
        let found = self.like.captures(&value)?;
        let mut text = String::new();
        found.expand(&self.write, &mut text);
        Some(text)
    }

    /// A value that `describe` turns into the recorded text.
    fn sample(&self, recorded: &str, start: OffsetDateTime) -> Option<Value> {
        let text = self.text(&self.sample)?;
        let Some(offset) = self.offset else {
            return (text == recorded).then(|| self.sample.clone());
        };
        let rest = recorded.strip_prefix(&text[..text.len() - 1])?;
        let rest = rest.strip_suffix('>')?;
        let (time, rest) = match rest.strip_prefix(" of this case") {
            Some(rest) => (OffsetDateTime::now_utc(), rest),
            None => (start, rest),
        };
        let days = match rest.strip_prefix(" in ") {
            Some(days) => days.strip_suffix(" days")?.parse().ok()?,
            None if rest.is_empty() => 0,
            None => return None,
        };
        let like = plain(&self.sample);
        clock::write(&like, time + Duration::days(days), offset).map(Value::from)
    }
}

/// The type, the size and the checksum of a file. A ZIP file is an object with
/// the same for each file in it.
pub fn describe(content: &[u8]) -> Value {
    if signature(content) != "ZIP" {
        return describe_one(content).into();
    }
    match zip::read(content) {
        Ok(entries) => entries
            .iter()
            .map(|(name, entry)| {
                let method = if entry.is_compressed {
                    "compressed"
                } else {
                    "stored"
                };
                let one = describe_one(&entry.content);
                (name.clone(), Value::from(format!("{one}, {method}")))
            })
            .collect(),
        Err(error) => format!("a damaged ZIP file: {error:#}").into(),
    }
}

fn describe_one(content: &[u8]) -> String {
    let checksum: String = Sha256::digest(content)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{} {} bytes, {checksum}", signature(content), content.len())
}

/// The name of an object in place of its number or of another value. This can
/// also be the name of a file, with zeros before a number. A text that is no
/// known value stays as it is.
fn name_of_key(key: &str, kind: &str, names: &Names) -> String {
    let (folder, file) = key.split_at(key.rfind('/').map_or(0, |end| end + 1));
    let digits = file.find(|letter: char| !letter.is_ascii_digit());
    let (number, rest) = file.split_at(digits.unwrap_or(file.len()));
    // The reference puts `_v2` behind the number for a version.
    let ends_here = rest.is_empty() || rest.starts_with('.') || rest.starts_with("_v");
    // The name of an address is never a number.
    let is_number = !number.is_empty() && ends_here && kind != "slug";
    let (value, ending) = match is_number {
        true => (number, rest),
        false => file.split_at(file.find('.').unwrap_or(file.len())),
    };
    let name = if is_number {
        Some(names.name_of(kind, value.trim_start_matches('0')))
    } else {
        names.find(kind, value)
    };
    name.map_or_else(|| key.into(), |name| format!("{folder}{name}{ending}"))
}

fn replace_base(text: &str, base: &str) -> String {
    text.replace(base, "<server>")
}

/// A text without its quotes, and the JSON form of everything else.
pub fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Keeps the name and the attributes of a cookie, not the value.
fn cookie(header: &str) -> String {
    let mut parts = header.split(';').map(str::trim);
    let name = parts
        .next()
        .and_then(|pair| pair.split('=').next())
        .unwrap_or_default();
    let mut attributes: Vec<_> = parts
        .map(|part| match part.split_once('=') {
            Some((key, _)) if key.eq_ignore_ascii_case("expires") => "Expires".to_owned(),
            _ => part.to_owned(),
        })
        .collect();
    attributes.sort();
    format!("{name}; {}", attributes.join("; "))
}

/// The kind of a file by its first bytes.
fn signature(content: &[u8]) -> &'static str {
    match content {
        [b'%', b'P', b'D', b'F', ..] => "PDF",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "WebP",
        [0xff, 0xd8, 0xff, ..] => "JPEG",
        [0x89, b'P', b'N', b'G', ..] => "PNG",
        [b'P', b'K', 3 | 5, _, ..] => "ZIP",
        content if std::str::from_utf8(content).is_ok() => "text",
        _ => "binary",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Clock;

    const RULES: &str = r#"
headers: [content-type]
shapes:
  time: {like: '\d\d:\d\d', sample: "12:30"}
  moment: {like: '\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{6}Z', sample: "2026-12-22T13:00:00.123456Z", offset: "+00:00"}
  size: {like: '\d+', sample: 7}
fields:
  - {field: id, id: tag}
  - {field: "**.time", is: time}
  - {field: "**.size", is: size}
  - {field: "**.added", is: moment}
  - {field: "values[]", known: tag}
  - {field: counts, keys: tag}
  - {field: path, file: tag}
  - {field: names, sorted: true}
  - {field: times, each: time}
  - {on: /api/users/, field: "**.color", is: time}
"#;

    /// What is recorded for an answer of the operation `GET /api/tags/`.
    fn recorded(status: u16, body: &Value) -> Value {
        let mut names = Names::default();
        names.insert("tag.invoice", "7").unwrap();
        names.insert("tag.word", "x1").unwrap();
        let raw = RawAnswer {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            body: body.to_string().into_bytes(),
        };
        let situation = Situation {
            operation: &Operation {
                method: "GET".into(),
                path: "/api/tags/".into(),
            },
            names: &names,
            base: "http://127.0.0.1:1",
            exact_text: false,
            today: &["2026-12-22".into()],
            times: Clock::own().case(),
        };
        Rules::read(RULES).unwrap().apply(&raw, &situation).body
    }

    #[test]
    fn a_value_that_differs_between_two_runs_is_described() {
        let body = json!({
            "id": 7,
            "time": "10:15",
            "file": {"size": 1200},
            "counts": {"7": 3, "0000007.pdf": 4, "8": 5, "a/x1.zip": 6, "a/x2.zip": 7},
            "names": ["b", "a"],
            "times": ["10:15", "10:16"],
            "path": "a/0000007_v2.pdf",
            "url": "http://127.0.0.1:1/x",
            "title": "Scan of 2026-12-22",
        });
        let expected = json!({
            "id": "{tag.invoice}",
            "time": "<time>",
            "file": {"size": "<size>"},
            "counts": {"{tag.invoice}": 3, "{tag.invoice}.pdf": 4, "{tag.?}": 5, "a/{tag.word}.zip": 6, "a/x2.zip": 7},
            "names": ["a", "b"],
            "times": ["<time>"],
            "path": "a/{tag.invoice}_v2.pdf",
            "url": "<server>/x",
            "title": "Scan of <today>",
        });
        assert_eq!(recorded(200, &body), expected);
    }

    #[test]
    fn a_wrong_form_or_a_wrong_type_stays_visible() {
        for body in [
            json!({"id": "7"}),
            json!({"time": "10:15:00"}),
            json!({"time": 10}),
            json!({"time": null}),
            json!({"size": "1200"}),
            json!({"times": ["10:15", "10:15:00"]}),
            json!({"times": []}),
            // The rule is for another operation.
            json!({"color": "10:15"}),
        ] {
            assert_eq!(recorded(200, &body), body);
        }
        // This number belongs to no object of the case.
        assert_eq!(recorded(200, &json!({"id": 8})), json!({"id": "{tag.?}"}));
        let body = json!({"values": [7, "7", 8, "8"]});
        let expected = json!({"values": ["{tag.invoice}", "'{tag.invoice}'", 8, "8"]});
        assert_eq!(recorded(200, &body), expected);
    }

    #[test]
    fn a_time_from_outside_of_the_run_stays_visible() {
        let body = json!({"added": "1970-01-01T00:00:00.000000Z"});
        assert_eq!(recorded(200, &body), body);
    }

    #[test]
    fn a_zip_file_is_described_by_its_files() {
        let entry = |text: &str| zip::Entry {
            content: text.into(),
            is_compressed: false,
        };
        let whole =
            zip::Entries::from([("a.txt".into(), entry("a")), ("b.txt".into(), entry("b"))]);
        let file = zip::write(&whole).unwrap();
        let expected = describe(&file);
        assert_eq!(expected.as_object().unwrap().len(), 2);
        assert!(plain(&expected["a.txt"]).starts_with("text 1 bytes, ca978112ca1bbdca"));

        let less = zip::Entries::from([("a.txt".into(), entry("a"))]);
        let other =
            zip::Entries::from([("a.txt".into(), entry("a")), ("b.txt".into(), entry("c"))]);
        for wrong in [
            zip::write(&less).unwrap(),
            zip::write(&other).unwrap(),
            [file.as_slice(), b"more"].concat(),
            b"PK\x03\x04".to_vec(),
        ] {
            assert_ne!(describe(&wrong), expected);
        }
    }

    #[test]
    fn the_words_of_an_error_are_not_recorded() {
        let body = json!({"name": ["This is wrong."], "code": 3});
        let expected = json!({"name": [TEXT], "code": 3});
        assert_eq!(recorded(400, &body), expected);
        assert_eq!(recorded(200, &body), body);
    }
}
