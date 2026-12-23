//! Reads the fields of a request. The same code describes them for `OPTIONS`
//! and for the schema, so that the description is always the truth.

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};

use super::Failure;
use super::values::Values;

/// The fields of an object in a request. A wrong field does not stop the
/// others, so the client gets all problems at once.
pub struct Fields<'a> {
    source: Source<'a>,
    zone: &'a TimeZone,
    problems: Map<String, Value>,
    known: Vec<&'static str>,
    described: Vec<Description>,
}

enum Source<'a> {
    Request {
        values: &'a Values,
        /// `PATCH` can leave out every field.
        is_partial: bool,
    },
    /// There is no request. Every field is missing, and that is no problem.
    Description,
}

/// One field of a request.
#[derive(Clone, Debug)]
pub(super) struct Description {
    pub name: &'static str,
    pub is_required: bool,
    pub can_be_null: bool,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub(super) enum Kind {
    Text {
        longest: Option<usize>,
    },
    Email,
    Number,
    Boolean,
    Time,
    Choice(Vec<(i64, &'static str)>),
    List(Box<Kind>),
    Object(Vec<Description>),
    /// An object with keys that only the client knows.
    AnyObject,
}

/// The most problems that an answer names for one list.
const MOST_PROBLEMS: usize = 20;

impl<'a> Fields<'a> {
    pub(super) fn new(values: &'a Values, is_partial: bool, zone: &'a TimeZone) -> Self {
        Self {
            source: Source::Request { values, is_partial },
            zone,
            problems: Map::new(),
            known: Vec::new(),
            described: Vec::new(),
        }
    }

    /// Runs the code that reads fields, and returns the ones that it reads.
    pub(super) fn describe<T>(read: impl FnOnce(&mut Fields<'_>) -> T) -> Vec<Description> {
        let mut fields = Fields {
            source: Source::Description,
            zone: &TimeZone::UTC,
            problems: Map::new(),
            known: Vec::new(),
            described: Vec::new(),
        };
        read(&mut fields);
        fields.described
    }

    pub(super) fn finish<T>(self, value: T) -> Result<T, Failure> {
        match self.problems.is_empty() {
            true => Ok(value),
            false => Err(Failure::Invalid(self.problems)),
        }
    }

    /// Begins with a field. The last call says what the field contains and
    /// reads it.
    pub fn field(&mut self, name: &'static str) -> Field<'_, 'a> {
        self.known.push(name);
        Field {
            fields: self,
            name,
            is_required: false,
            can_be_null: false,
        }
    }

    /// Makes every field an error that no code has read. Use it where a typing
    /// mistake would be dangerous. Other places ignore unknown fields.
    pub fn refuse_others(&mut self) {
        let Source::Request { values, .. } = self.source else {
            return;
        };
        for name in values.names() {
            if !self.known.contains(&name.as_str()) {
                let problem = "There is no such field.".into();
                self.problems.insert(name.clone(), problem);
            }
        }
    }
}

/// Reads one field. The result is `None` if the field is missing or wrong. A
/// wrong field stops the request later, so a caller does not have to care.
#[must_use = "say what the field contains"]
pub struct Field<'f, 'a> {
    fields: &'f mut Fields<'a>,
    name: &'static str,
    is_required: bool,
    can_be_null: bool,
}

type Read<T> = Result<T, Value>;

fn problem<T>(text: impl Into<String>) -> Read<T> {
    Err(json!([text.into()]))
}

impl Field<'_, '_> {
    /// `POST` and `PUT` need the field.
    pub fn required(mut self) -> Self {
        self.is_required = true;
        self
    }

    /// Accepts `null` as a value of its own.
    pub fn or_null<T>(mut self, read: impl FnOnce(Self) -> Option<T>) -> Option<Option<T>> {
        self.can_be_null = true;
        let is_null = |value: &Value| match value {
            Value::Null => true,
            Value::String(text) => text.is_empty(),
            _ => false,
        };
        match &self.fields.source {
            Source::Request { values, .. } if values.get(self.name).is_some_and(is_null) => {
                Some(None)
            }
            _ => read(self).map(Some),
        }
    }

    /// A text of 1 to `longest` characters. Spaces around it do not count.
    pub fn text(self, longest: usize) -> Option<String> {
        self.any_text(longest, false)
    }

    pub fn text_or_empty(self, longest: usize) -> Option<String> {
        self.any_text(longest, true)
    }

    fn any_text(self, longest: usize, can_be_empty: bool) -> Option<String> {
        let kind = Kind::Text {
            longest: Some(longest),
        };
        self.read(kind, |value| {
            let text = text(value)?;
            let text = text.trim();
            if text.is_empty() && !can_be_empty {
                return problem("This field cannot be empty.");
            }
            if text.chars().count() > longest {
                return problem(format!("This text has more than {longest} characters."));
            }
            Ok(text.to_owned())
        })
    }

    /// A text that stays as it is, with its spaces. It is for passwords.
    pub fn secret(self) -> Option<String> {
        let read = |value: &Value| match text(value)? {
            text if text.is_empty() => problem("This field cannot be empty."),
            text => Ok(text),
        };
        self.read(Kind::Text { longest: None }, read)
    }

    /// The address of a mailbox, or nothing.
    pub fn email_or_empty(self) -> Option<String> {
        self.read(Kind::Email, |value| {
            let text = text(value)?;
            let text = text.trim();
            match text.is_empty() || is_mail_address(text) {
                true => Ok(text.to_owned()),
                false => problem("This is not a mail address."),
            }
        })
    }

    /// A form leaves out the name of an empty box. So a missing field of a form
    /// is `false`, but not for `PATCH`.
    pub fn boolean(self) -> Option<bool> {
        let name = self.name;
        let is_empty_box = matches!(
            self.fields.source,
            Source::Request { values, is_partial: false }
                if values.is_form() && values.get(name).is_none()
        );
        let value = self.read(Kind::Boolean, |value| {
            let word = match value {
                Value::Bool(value) => return Ok(*value),
                Value::Number(number) => number.to_string(),
                Value::String(text) => text.to_lowercase(),
                _ => String::new(),
            };
            match word.as_str() {
                "true" | "t" | "yes" | "y" | "on" | "1" => Ok(true),
                "false" | "f" | "no" | "n" | "off" | "0" => Ok(false),
                _ => problem("This must be true or false."),
            }
        });
        value.or(is_empty_box.then_some(false))
    }

    /// One of a few numbers. Each choice has the number, a name for people,
    /// and the value for the caller.
    pub fn choice<T: Copy>(self, choices: &[(i64, &'static str, T)]) -> Option<T> {
        let names = choices.iter().map(|(number, name, _)| (*number, *name));
        self.read(Kind::Choice(names.collect()), |value| {
            let word = match value {
                Value::Number(number) => number.to_string(),
                Value::String(text) => text.clone(),
                _ => String::new(),
            };
            let mut choices = choices.iter();
            match choices.find(|(number, ..)| number.to_string() == word) {
                Some((.., value)) => Ok(*value),
                None => problem("This is not one of the possible values."),
            }
        })
    }

    pub fn id(self) -> Option<i64> {
        self.read(Kind::Number, id)
    }

    pub fn ids(self) -> Option<Vec<i64>> {
        self.list(Kind::Number, id)
    }

    pub fn texts(self) -> Option<Vec<String>> {
        self.list(Kind::Text { longest: None }, text)
    }

    /// A point in time, in microseconds since 1970. Without an offset, the
    /// time zone of the server counts.
    pub fn time(self) -> Option<i64> {
        let zone = self.fields.zone;
        self.read(Kind::Time, |value| {
            let time = value.as_str().and_then(|text| {
                let local = || {
                    text.parse::<DateTime>()
                        .ok()?
                        .to_zoned_datetime(zone.clone())
                        .ok()
                };
                let time = text.parse::<Timestamp>().ok();
                time.or_else(|| Some(local()?.timestamp()))
            });
            match time {
                Some(time) => Ok(time.as_microsecond()),
                None => problem("This is not a time, for example 2026-12-31T23:59:59+01:00."),
            }
        })
    }

    /// An object with fields of its own. In a form, it is a text with JSON.
    pub fn object<T>(self, read: impl FnOnce(&mut Fields<'_>) -> T) -> Option<T> {
        if let Source::Description = self.fields.source {
            let kind = Kind::Object(Fields::describe(read));
            return self.read(kind, |_| problem(""));
        }
        let zone = self.fields.zone;
        let is_form =
            matches!(self.fields.source, Source::Request { values, .. } if values.is_form());
        self.read(Kind::Object(Vec::new()), |value| {
            let object = match value {
                Value::Object(object) => Some(object.clone()),
                Value::String(text) if is_form => serde_json::from_str(text).ok(),
                _ => None,
            };
            let Some(object) = object else {
                return Err(json!({ "non_field_errors": ["This must be an object."] }));
            };
            let values = Values::from(object);
            let mut fields = Fields::new(&values, false, zone);
            let result = read(&mut fields);
            match fields.problems.is_empty() {
                true => Ok(result),
                false => Err(Value::Object(fields.problems)),
            }
        })
    }

    /// An object that the server keeps without looking at its keys. In a form, it
    /// is a text with JSON.
    pub fn any_object(self) -> Option<Map<String, Value>> {
        let from_form = match &self.fields.source {
            Source::Request { values, .. } => values.is_form(),
            Source::Description => false,
        };
        self.read(Kind::AnyObject, |value| {
            let object = match value {
                Value::Object(object) => Some(object.clone()),
                Value::String(text) if from_form => serde_json::from_str(text).ok(),
                _ => None,
            };
            object.map_or_else(|| problem("This must be an object."), Ok)
        })
    }

    fn list<T>(self, kind: Kind, read: impl Fn(&Value) -> Read<T>) -> Option<Vec<T>> {
        self.read(Kind::List(Box::new(kind)), |value| {
            let Value::Array(items) = value else {
                return problem("This must be a list.");
            };
            let mut results = Vec::with_capacity(items.len());
            let mut problems = Map::new();
            for (index, item) in items.iter().enumerate() {
                match read(item) {
                    Ok(result) => results.push(result),
                    Err(problem) => {
                        problems.insert(index.to_string(), problem);
                        // More of them only make the answer longer.
                        if problems.len() == MOST_PROBLEMS {
                            break;
                        }
                    }
                }
            }
            match problems.is_empty() {
                true => Ok(results),
                false => Err(Value::Object(problems)),
            }
        })
    }

    fn read<T>(self, kind: Kind, read: impl FnOnce(&Value) -> Read<T>) -> Option<T> {
        let Self {
            fields,
            name,
            is_required,
            can_be_null,
        } = self;
        let (is_list, is_text) = (
            matches!(kind, Kind::List(_)),
            matches!(kind, Kind::Text { .. } | Kind::Email),
        );
        fields.described.push(Description {
            name,
            is_required,
            can_be_null,
            kind,
        });
        let Source::Request { values, is_partial } = fields.source else {
            return None;
        };
        let value = match is_list {
            true => values.list(name),
            false => values.get(name).cloned(),
        };
        // An empty control of a form sends an empty text.
        let is_empty = |value: &Value| values.is_form() && !is_text && value == "";
        let result = match value {
            Some(Value::Null) => problem("This field cannot be null."),
            Some(value) if !is_empty(&value) => read(&value),
            _ if is_required && !is_partial => problem("This field is required."),
            _ => return None,
        };
        match result {
            Ok(value) => Some(value),
            Err(problem) => {
                fields.problems.insert(name.into(), problem);
                None
            }
        }
    }
}

fn text(value: &Value) -> Read<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => return problem("This must be a text."),
    };
    match text.contains('\0') {
        true => problem("The character 0 is not possible."),
        false => Ok(text),
    }
}

fn id(value: &Value) -> Read<i64> {
    let id = match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    };
    match id {
        Some(id) => Ok(id),
        None => problem("This must be the ID of an object, a whole number."),
    }
}

/// Finds typing mistakes. Only a mail can show that an address exists.
fn is_mail_address(text: &str) -> bool {
    let Some((name, host)) = text.rsplit_once('@') else {
        return false;
    };
    let is_label = |label: &str| {
        !label.is_empty()
            && label.chars().all(|c| c.is_alphanumeric() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    let is_plain = |c: char| !c.is_whitespace() && !c.is_control() && !"@<>(),;:\"[]\\".contains(c);
    text.chars().count() <= 254
        && !name.is_empty()
        && name.chars().all(is_plain)
        && host.split('.').all(is_label)
        && (host.contains('.') || host.eq_ignore_ascii_case("localhost"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_json<T>(json: Value, read: impl FnOnce(&mut Fields<'_>) -> T) -> Result<T, Value> {
        let Value::Object(fields) = json else {
            panic!("not an object");
        };
        run(&Values::from(fields), read)
    }

    fn from_form<T>(
        pairs: &[(&str, &str)],
        read: impl FnOnce(&mut Fields<'_>) -> T,
    ) -> Result<T, Value> {
        let pairs = pairs
            .iter()
            .map(|(name, value)| ((*name).into(), (*value).into()));
        run(&Values::from_form(pairs), read)
    }

    fn run<T>(values: &Values, read: impl FnOnce(&mut Fields<'_>) -> T) -> Result<T, Value> {
        let zone = TimeZone::fixed(jiff::tz::offset(2));
        let mut fields = Fields::new(values, false, &zone);
        let result = read(&mut fields);
        match fields.finish(result) {
            Ok(result) => Ok(result),
            Err(Failure::Invalid(problems)) => Err(problems.into()),
            Err(other) => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_text_can_come_as_a_number() {
        let read = |value: Value| from_json(json!({ "a": value }), |f| f.field("a").text(5));
        for (value, expected) in [
            (json!("  ab "), "ab"),
            (json!(5), "5"),
            (json!(1.5), "1.5"),
            (json!("a\nb"), "a\nb"),
            (json!("äöüßé"), "äöüßé"),
        ] {
            assert_eq!(read(value).unwrap().unwrap(), expected);
        }
        for wrong in [
            json!(""),
            json!("  "),
            json!(null),
            json!(true),
            json!([]),
            json!({}),
        ] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
        assert!(read(json!("a\0")).is_err() && read(json!("abcdef")).is_err());
        assert_eq!(
            from_json(json!({}), |f| f.field("a").text(5)).unwrap(),
            None
        );
        assert!(from_json(json!({}), |f| f.field("a").required().text(5)).is_err());
    }

    #[test]
    fn a_boolean_has_many_words() {
        let read = |value: Value| from_json(json!({ "a": value }), |f| f.field("a").boolean());
        for yes in [
            json!(true),
            json!("True"),
            json!("on"),
            json!(1),
            json!("1"),
        ] {
            assert_eq!(read(yes).unwrap(), Some(true));
        }
        for no in [
            json!(false),
            json!("FALSE"),
            json!("off"),
            json!(0),
            json!("0"),
        ] {
            assert_eq!(read(no).unwrap(), Some(false));
        }
        for wrong in [json!(null), json!(""), json!("x"), json!(2), json!([])] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_choice_is_exact() {
        let read = |value: Value| {
            let choices = [(1, "One", 'a'), (2, "Two", 'b')];
            from_json(json!({ "a": value }), |f| f.field("a").choice(&choices))
        };
        assert_eq!(read(json!(1)).unwrap(), Some('a'));
        assert_eq!(read(json!("2")).unwrap(), Some('b'));
        for wrong in [
            json!(1.0),
            json!(true),
            json!(null),
            json!(""),
            json!("01"),
            json!(3),
        ] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_time_without_an_offset_is_local() {
        let read = |text: &str| from_json(json!({ "a": text }), |f| f.field("a").time());
        let midnight = 1_577_916_000_000_000;
        assert_eq!(read("2020-01-02").unwrap(), Some(midnight));
        assert_eq!(read("2020-01-02T00:00:00").unwrap(), Some(midnight));
        assert_eq!(read("2020-01-01T22:00:00Z").unwrap(), Some(midnight));
        assert_eq!(
            read("2020-01-02T01:00:00.000001+03:00").unwrap(),
            Some(midnight + 1)
        );
        for wrong in ["", "x", "2020-13-01", "2020-01-02T25:00:00Z"] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn problems_have_the_place_in_the_request() {
        let read = |json: Value| {
            from_json(json, |fields| {
                fields.field("name").text(9);
                fields.field("rights").object(|fields| {
                    let ids = fields.field("users").or_null(|field| field.ids());
                    fields.refuse_others();
                    ids
                })
            })
        };
        let result = read(json!({ "name": null, "rights": { "users": [1, "2", "x"], "fly": 1 } }));
        let problems = result.unwrap_err();
        assert!(problems["name"][0].is_string());
        assert!(problems["rights"]["users"]["2"][0].is_string());
        assert!(problems["rights"]["fly"].is_string());
        let result = read(json!({ "rights": { "users": ["3", 4] }, "other": 5 }));
        assert_eq!(result.unwrap(), Some(Some(Some(vec![3, 4]))));
        let result = read(json!({ "rights": { "users": null } }));
        assert_eq!(result.unwrap(), Some(Some(None)));
        let problems = read(json!({ "rights": [] })).unwrap_err();
        assert!(problems["rights"]["non_field_errors"][0].is_string());
    }

    #[test]
    fn a_form_has_only_texts() {
        let form = [
            ("a", "off"),
            ("b", ""),
            ("c", ""),
            ("d", "1"),
            ("d", "2"),
            ("e", r#"{"x": 5}"#),
        ];
        let read = from_form(&form, |fields| {
            (
                fields.field("a").boolean(),
                fields.field("b").boolean(),
                fields.field("missing").boolean(),
                fields.field("c").text_or_empty(5),
                fields.field("d").ids(),
                fields.field("e").object(|fields| fields.field("x").id()),
            )
        });
        let expected = (
            Some(false),
            None,
            Some(false),
            Some(String::new()),
            Some(vec![1, 2]),
            Some(Some(5)),
        );
        assert_eq!(read.unwrap(), expected);
        let wrong = from_form(&[("e", "x")], |f| {
            f.field("e").object(|f| f.field("x").id())
        });
        assert!(wrong.is_err());
    }

    #[test]
    fn any_object_stays_as_it_is() {
        let object = json!({ "a": { "b": [1, null] }, "": "" });
        let read = |value: Value| from_json(json!({ "a": value }), |f| f.field("a").any_object());
        assert_eq!(read(object.clone()).unwrap(), object.as_object().cloned());
        for wrong in [json!([]), json!(null), json!("{}"), json!(1), json!("")] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
        let form = |text: &str| from_form(&[("a", text)], |f| f.field("a").any_object());
        assert_eq!(
            form(&object.to_string()).unwrap(),
            object.as_object().cloned()
        );
        assert!(form("[]").is_err() && form("x").is_err());
    }

    #[test]
    fn mail_addresses_are_checked_roughly() {
        for good in [
            "a@example.org",
            "a.b+c@sub.example.org",
            "root@localhost",
            "ü@müller.de",
        ] {
            assert!(is_mail_address(good), "{good}");
        }
        for wrong in [
            "a",
            "a@b",
            "@example.org",
            "a b@example.org",
            "a@-x.org",
            "a@x..org",
            "a@b@c.org",
        ] {
            assert!(!is_mail_address(wrong), "{wrong}");
        }
    }

    #[test]
    fn the_description_comes_from_the_same_code() {
        let described = Fields::describe(|fields| {
            fields.field("name").required().text(9);
            fields.field("owner").or_null(|field| field.id());
            fields
                .field("rights")
                .object(|fields| fields.field("users").ids());
        });
        let summary: Vec<_> = described
            .iter()
            .map(|field| (field.name, field.is_required, field.can_be_null))
            .collect();
        let expected = [
            ("name", true, false),
            ("owner", false, true),
            ("rights", false, false),
        ];
        assert_eq!(summary, expected);
        assert!(matches!(&described[2].kind, Kind::Object(children) if children.len() == 1));
    }
}
