//! Reads the fields of a request. The same code describes them for `OPTIONS`
//! and for the schema, so that the description is always the truth.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use depaper_core::Date;
use jiff::Timestamp;
use jiff::civil::{self, DateTime};
use jiff::tz::TimeZone;
use serde_json::{Map, Value};

use super::values::Values;
use super::{Failure, Version};
use crate::texts::{Text, Texts};

/// The fields of an object in a request. A wrong field does not stop the
/// others, so the client gets all problems at once.
pub struct Fields<'a> {
    source: Source<'a>,
    /// The version that the client asks for. The description has the fields of
    /// all versions.
    version: Option<Version>,
    zone: &'a TimeZone,
    problems: BTreeMap<String, Texts>,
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
pub(crate) struct Description {
    pub name: &'static str,
    pub is_required: bool,
    pub can_be_null: bool,
    pub kind: Kind,
    /// What a client has to know beyond the name. It can be empty.
    pub about: &'static str,
}

impl Description {
    pub fn is_file(&self) -> bool {
        matches!(self.kind, Kind::File)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Kind {
    Text {
        longest: Option<usize>,
    },
    Email,
    Number,
    Decimal,
    Boolean,
    Time,
    Date,
    /// Any JSON. The code of the resource knows more.
    Any,
    /// The content of a file.
    File,
    Choice(Vec<(i64, &'static str)>),
    /// One of a few texts.
    Word(Vec<&'static str>),
    List(Box<Kind>),
    Object(Vec<Description>),
    /// An object with keys that only the client knows.
    AnyObject,
}

/// The most problems that an answer names for one list.
const MOST_PROBLEMS: usize = 20;

impl<'a> Fields<'a> {
    /// Also used before reading the fields, when deciding which unchanged
    /// parts of a request are needed for confirmation.
    pub fn boolean_value(value: &Value) -> Option<bool> {
        let word = match value {
            Value::Bool(value) => return Some(*value),
            Value::Number(number) => number.to_string(),
            Value::String(text) => text.to_lowercase(),
            _ => return None,
        };
        match word.as_str() {
            "true" | "t" | "yes" | "y" | "on" | "1" => Some(true),
            "false" | "f" | "no" | "n" | "off" | "0" => Some(false),
            _ => None,
        }
    }

    pub(super) fn new(
        values: &'a Values,
        is_partial: bool,
        zone: &'a TimeZone,
        version: Option<Version>,
    ) -> Self {
        Self {
            source: Source::Request { values, is_partial },
            version,
            zone,
            problems: BTreeMap::new(),
            known: Vec::new(),
            described: Vec::new(),
        }
    }

    /// Runs the code that reads fields, and returns the ones that it reads.
    pub(super) fn describe<T>(read: impl FnOnce(&mut Fields<'_>) -> T) -> Vec<Description> {
        let mut fields = Fields {
            source: Source::Description,
            version: None,
            zone: &TimeZone::UTC,
            problems: BTreeMap::new(),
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

    /// Old request formats report object errors as one list. A field in
    /// `separate` keeps its own key at the top level.
    pub fn report_together(&mut self, field: &str, name: &str, separate: &[&str]) {
        fn collect(problems: Texts, list: &mut Vec<Text>) {
            match problems {
                Texts::One(problem) => list.push(problem),
                Texts::List(problems) => list.extend(problems),
                Texts::Of(fields) => {
                    for problems in fields.into_values() {
                        collect(problems, list);
                    }
                }
                Texts::Rows(_, rows) => {
                    for problems in rows.into_values() {
                        collect(problems, list);
                    }
                }
                Texts::Fixed(_) => list.push(Text::NoObject),
            }
        }
        if let Some(mut problems) = self.problems.remove(field) {
            if let Texts::Of(fields) = &mut problems {
                for &key in separate {
                    if let Some(problem) = fields.remove(key) {
                        self.problems.insert(key.into(), problem);
                    }
                }
                if fields.is_empty() {
                    return;
                }
            }
            let mut list = Vec::new();
            collect(problems, &mut list);
            self.problems.insert(name.into(), Texts::List(list));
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
            list_errors: ListErrors::ByIndex,
            about: "",
        }
    }

    /// Whether the next fields exist in this version.
    pub fn are_for(&self, version: Version) -> bool {
        self.version.is_none_or(|asked| asked == version)
    }

    /// Whether the request can leave out every field.
    pub fn is_partial(&self) -> bool {
        let source = &self.source;
        matches!(source, Source::Request { is_partial, .. } if *is_partial)
    }

    /// Whether the client has sent an object without anything in it.
    pub fn are_empty(&self) -> bool {
        match self.source {
            Source::Request { values, .. } => values.names().next().is_none(),
            Source::Description => false,
        }
    }

    /// Makes every field an error that no code has read, and every file. Use it
    /// where a typing mistake would be dangerous, and where no field is a file.
    /// Other places ignore unknown fields.
    pub fn refuse_others(&mut self) {
        let Source::Request { values, .. } = self.source else {
            return;
        };
        let names = values.names().map(|name| (name, false));
        let files = values.small_file_names().map(|name| (name, true));
        for (name, is_file) in names.chain(files) {
            let problem = match self.known.contains(&name.as_str()) {
                false => Texts::One(Text::FieldUnknown),
                true if is_file => Texts::List(vec![Text::NoText]),
                true => continue,
            };
            self.problems.insert(name.clone(), problem);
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
    list_errors: ListErrors,
    about: &'static str,
}

#[derive(Clone, Copy)]
enum ListErrors {
    ByIndex,
    InOrder,
}

type Read<T> = Result<T, Texts>;

fn problem<T>(text: Text) -> Read<T> {
    Err(Texts::List(vec![text]))
}

impl Field<'_, '_> {
    /// `POST` and `PUT` need the field.
    pub fn required(mut self) -> Self {
        self.is_required = true;
        self
    }

    /// Require a field when the caller must confirm a complete nested object.
    pub fn required_if(self, required: bool) -> Self {
        if required { self.required() } else { self }
    }

    /// Adds a text for clients to the description of the API.
    pub fn about(mut self, text: &'static str) -> Self {
        self.about = text;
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

    /// The value as the client sent it, also `null` and an empty text. The code
    /// behind the endpoint checks it, and `kind` is only for the description.
    pub fn unchecked(mut self, kind: Kind) -> Option<Value> {
        self.can_be_null = true;
        self.argument(kind)
    }

    /// A non-null argument that an operation validates as part of the request.
    /// Its caller handles an explicit null as well as a value of the wrong type.
    pub fn argument(self, kind: Kind) -> Option<Value> {
        match &self.fields.source {
            Source::Request { values, .. } if values.get(self.name).is_some() => {
                values.get(self.name).cloned()
            }
            _ => self.read(kind, |value| Ok(value.clone())),
        }
    }

    /// A text of 1 to `longest` characters. Spaces around it do not count.
    pub fn text(self, longest: usize) -> Option<String> {
        self.any_text(longest, false)
    }

    pub fn text_or_empty(self, longest: usize) -> Option<String> {
        self.any_text(longest, true)
    }

    /// A text, also an empty one, or `null`. Unlike `or_null`, an empty text of
    /// JSON is a value of its own.
    pub fn text_or_null(mut self, longest: usize) -> Option<Option<String>> {
        self.can_be_null = true;
        let read = |field: Self| field.text_or_empty(longest);
        match self.is_empty_json_text() {
            true => read(self).map(Some),
            false => self.or_null(read),
        }
    }

    fn is_empty_json_text(&self) -> bool {
        match &self.fields.source {
            Source::Request { values, .. } => {
                !values.is_form() && values.get(self.name).is_some_and(|value| value == "")
            }
            Source::Description => false,
        }
    }

    fn any_text(self, longest: usize, can_be_empty: bool) -> Option<String> {
        let kind = Kind::Text {
            longest: Some(longest),
        };
        self.read(kind, |value| {
            let text = text(value)?;
            let text = text.trim();
            if text.is_empty() && !can_be_empty {
                return problem(Text::FieldEmpty);
            }
            if text.chars().count() > longest {
                return problem(Text::TextTooLong {
                    characters: longest,
                });
            }
            Ok(text.to_owned())
        })
    }

    /// A text that stays as it is, with its spaces. It is for passwords.
    pub fn secret(self) -> Option<String> {
        let read = |value: &Value| match text(value)? {
            text if text.is_empty() => problem(Text::FieldEmpty),
            text => Ok(text),
        };
        self.read(Kind::Text { longest: None }, read)
    }

    /// A text of any length that is not empty. Spaces around it do not count.
    pub fn filled_text(self) -> Option<String> {
        self.read(Kind::Text { longest: None }, |value| {
            match text(value)?.trim() {
                "" => problem(Text::FieldEmpty),
                text => Ok(text.to_owned()),
            }
        })
    }

    /// A text of any length, also an empty one. Spaces around it do not count.
    pub fn long_text(self) -> Option<String> {
        self.read(Kind::Text { longest: None }, |value| {
            Ok(text(value)?.trim().to_owned())
        })
    }

    /// The same, or `null`. Unlike `or_null`, an empty text of JSON is a value of its own.
    pub fn long_text_or_null(mut self) -> Option<Option<String>> {
        self.can_be_null = true;
        match self.is_empty_json_text() {
            true => self.long_text().map(Some),
            false => self.or_null(Self::long_text),
        }
    }

    /// A text of any length that stays as it is, with its spaces. It must have something
    /// else too.
    pub fn exact_text(self) -> Option<String> {
        self.read(Kind::Text { longest: None }, |value| match text(value)? {
            text if text.trim().is_empty() => problem(Text::FieldEmpty),
            text => Ok(text),
        })
    }

    /// The address of a mailbox, or nothing.
    pub fn email_or_empty(self) -> Option<String> {
        self.read(Kind::Email, |value| {
            let text = text(value)?;
            let text = text.trim();
            match text.is_empty() || is_mail_address(text) {
                true => Ok(text.to_owned()),
                false => problem(Text::NoMailAddress),
            }
        })
    }

    /// Mail addresses with commas between them, at least one.
    pub fn mail_addresses(self, most: usize) -> Option<Vec<String>> {
        self.read(Kind::Text { longest: None }, |value| {
            let text = text(value)?;
            let addresses: Vec<_> = text.split(',').map(str::trim).collect();
            if text.trim().is_empty() {
                return problem(Text::FieldEmpty);
            }
            if addresses.len() > most {
                return problem(Text::TooManyMailAddresses { most });
            }
            match addresses.iter().find(|address| !is_mail_address(address)) {
                Some(address) => problem(Text::NoMailAddresses {
                    address: (*address).to_owned(),
                }),
                None => Ok(addresses.into_iter().map(ToOwned::to_owned).collect()),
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
        let value = self.boolean_or_missing();
        value.or(is_empty_box.then_some(false))
    }

    /// The same without a rule for the empty boxes of a form.
    pub fn boolean_or_missing(self) -> Option<bool> {
        self.read(Kind::Boolean, |value| match Fields::boolean_value(value) {
            Some(flag) => Ok(flag),
            None => problem(Text::NoBoolean),
        })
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
                None => problem(Text::NoChoice),
            }
        })
    }

    /// One of a few texts, with the value for the caller.
    pub fn word<T: Copy>(self, words: &[(&'static str, T)]) -> Option<T> {
        let names = words.iter().map(|(name, _)| *name);
        self.read(Kind::Word(names.collect()), |value| {
            let found = words.iter().find(|(name, _)| value == name);
            match found {
                Some((_, value)) => Ok(*value),
                None => problem(Text::NoChoice),
            }
        })
    }

    pub fn id(self) -> Option<i64> {
        self.read(Kind::Number, id)
    }

    /// A whole number. The caller says which ones are right.
    pub fn number<T>(self, read: impl FnOnce(i64) -> Result<T, Text>) -> Option<T> {
        self.read(Kind::Number, |value| {
            read(whole_number(value)?).or_else(problem)
        })
    }

    pub fn number_in(self, range: RangeInclusive<i32>) -> Option<i32> {
        self.number(|number| match i32::try_from(number) {
            Ok(number) if range.contains(&number) => Ok(number),
            _ => {
                let (first, last) = ((*range.start()).into(), (*range.end()).into());
                Err(Text::NumberOutOfRange { first, last })
            }
        })
    }

    /// One of these numbers. Each has a name for the description.
    pub fn one_of(self, numbers: &[(i32, &'static str)]) -> Option<i32> {
        let choices = numbers.iter();
        let choices = choices.map(|(number, name)| (i64::from(*number), *name, *number));
        self.choice(&choices.collect::<Vec<_>>())
    }

    /// A whole number of this range, or `null`. Unlike `or_null`, an empty text
    /// is wrong.
    pub fn number_or_null(self, range: RangeInclusive<i64>) -> Option<Option<i64>> {
        let is_empty_text = self.is_empty_json_text();
        let read = |field: Self| {
            field.read(Kind::Number, |value| match whole_number(value)? {
                number if range.contains(&number) => Ok(number),
                _ => {
                    let (first, last) = (*range.start(), *range.end());
                    problem(Text::NumberOutOfRange { first, last })
                }
            })
        };
        match is_empty_text {
            true => read(self).map(Some),
            false => self.or_null(read),
        }
    }

    /// A list of these numbers. A wrong one is a problem of the field, and not of its place.
    pub fn some_of(self, numbers: &[(i32, &'static str)]) -> Option<Vec<i32>> {
        let names = numbers
            .iter()
            .map(|(number, name)| ((*number).into(), *name));
        let kind = Kind::List(Box::new(Kind::Choice(names.collect())));
        self.read(kind, |value| {
            let Value::Array(items) = value else {
                return problem(Text::NoList);
            };
            let known = |item| {
                let wanted = i32::try_from(integer(item)?).ok()?;
                numbers.iter().find(|(number, _)| *number == wanted)
            };
            let found = items
                .iter()
                .map(|item| known(item).map(|(number, _)| *number));
            let found: Option<Vec<_>> = found.collect();
            found.map_or_else(|| problem(Text::NoChoice), Ok)
        })
    }

    pub fn ids(self) -> Option<Vec<i64>> {
        self.list(Kind::Number, id)
    }

    /// Objects that get a value or none: a list of IDs, or an object with an ID
    /// and a value for each.
    pub fn ids_with_values(self, wrong: Text) -> Option<Vec<(i64, Option<Value>)>> {
        self.read(Kind::Any, |value| {
            let of_key = |(key, value): (&String, &Value)| {
                Some((key.trim().parse().ok()?, Some(value.clone())))
            };
            let ids = match value {
                Value::Array(ids) => ids.iter().map(|id| Some((integer(id)?, None))).collect(),
                Value::Object(values) => values.iter().map(of_key).collect(),
                _ => None,
            };
            let ids: Option<Vec<_>> = ids;
            ids.map_or_else(|| problem(wrong), Ok)
        })
    }

    pub fn texts(self) -> Option<Vec<String>> {
        self.list(Kind::Text { longest: None }, text)
    }

    /// The same, or `null`. Unlike `or_null`, an empty text is wrong.
    pub fn texts_or_null(self) -> Option<Option<Vec<String>>> {
        match self.is_empty_json_text() {
            true => self.texts().map(Some),
            false => self.or_null(Self::texts),
        }
    }

    /// A point in time, in microseconds since 1970. Without an offset, the
    /// time zone of the server counts.
    pub fn time(self) -> Option<i64> {
        let zone = self.fields.zone;
        self.read(Kind::Time, |value| {
            match value.as_str().and_then(|text| time(text, zone)) {
                Some(time) => Ok(time),
                None => problem(Text::NoTime),
            }
        })
    }

    /// The same, or `null`. Unlike `or_null`, an empty text is wrong.
    pub fn time_or_null(self) -> Option<Option<i64>> {
        match self.is_empty_json_text() {
            true => self.time().map(Some),
            false => self.or_null(Self::time),
        }
    }

    /// A day. A point in time also works, and its day in the time zone of the
    /// server counts.
    pub fn date(self) -> Option<Date> {
        let zone = self.fields.zone;
        self.read(Kind::Date, |value| {
            let date = value.as_str().and_then(|text| {
                let date = match text.parse::<Timestamp>() {
                    Ok(time) => zone.to_datetime(time).date(),
                    // Without an offset, the time is local.
                    Err(_) => match text.parse::<DateTime>() {
                        Ok(time) => time.date(),
                        // Some programs write 2026-3-4. The year has no short form.
                        Err(_) if text.find('-') == Some(4) => {
                            civil::Date::strptime("%Y-%m-%d", text).ok()?
                        }
                        Err(_) => return None,
                    },
                };
                let (year, day) = (date.year().into(), date.day_of_year());
                Date::from_ordinal_date(year, day.unsigned_abs()).ok()
            });
            match date.filter(|date| date.year() > 0) {
                Some(date) => Ok(date),
                None => problem(Text::NoDate),
            }
        })
    }

    /// A file. Its content is somewhere else already.
    pub fn file(self) {
        let has_file = match self.fields.source {
            Source::Request { values, .. } => values.has_file(self.name),
            Source::Description => false,
        };
        if !has_file {
            let _: Option<()> = self.read(Kind::File, |_| problem(Text::NoFile));
        }
    }

    /// A text with JSON in it. An empty one is like a missing field.
    pub fn json<T>(self, read: impl FnOnce(Value) -> Result<T, Text>) -> Option<T> {
        self.read(Kind::Text { longest: None }, |value| {
            let text = text(value)?;
            if text.trim().is_empty() {
                return Ok(None);
            }
            match serde_json::from_str(&text) {
                Ok(json) => read(json).map(Some).or_else(problem),
                Err(_) => problem(Text::NoJson),
            }
        })
        .flatten()
    }

    /// Whatever the client sends, also `null`.
    pub fn any(mut self) -> Option<Value> {
        self.can_be_null = true;
        self.read(Kind::Any, |value| Ok(value.clone()))
    }

    /// An object with fields of its own. In a form, it is a text with JSON.
    pub fn object<T>(self, read: impl FnOnce(&mut Fields<'_>) -> T) -> Option<T> {
        if let Source::Description = self.fields.source {
            let kind = Kind::Object(Fields::describe(read));
            return self.read(kind, |_| problem(Text::NoObject));
        }
        let is_form = self.is_in_form();
        let (zone, version) = (self.fields.zone, self.fields.version);
        self.read(Kind::Object(Vec::new()), |value| {
            object(value, is_form, zone, version, read)
        })
    }

    /// An object that the server keeps without looking at its keys. In a form, it
    /// is a text with JSON.
    pub fn any_object(self) -> Option<Map<String, Value>> {
        let from_form = self.is_in_form();
        self.read(Kind::AnyObject, |value| {
            let object = match value {
                Value::Object(object) => Some(object.clone()),
                Value::String(text) if from_form => serde_json::from_str(text).ok(),
                _ => None,
            };
            object.map_or_else(|| problem(Text::NoObject), Ok)
        })
    }

    /// A list of such objects.
    pub fn any_objects(self) -> Option<Vec<Map<String, Value>>> {
        self.list(Kind::AnyObject, |value| match value {
            Value::Object(object) => Ok(object.clone()),
            _ => problem(Text::NoObject),
        })
    }

    /// Like [`Self::any_object`], but the caller refuses everything else. An old
    /// installation can have another value, and a client may send it back.
    pub fn object_or_any(self) -> Option<Value> {
        let from_form = self.is_in_form();
        self.read(Kind::AnyObject, |value| {
            let text = value.as_str().filter(|_| from_form);
            let from_text = text.and_then(|text| serde_json::from_str(text).ok());
            Ok(from_text.unwrap_or_else(|| value.clone()))
        })
    }

    /// A list of objects whose input errors are a list in the same order.
    pub fn rows<T>(mut self, read: impl Fn(&mut Fields<'_>) -> T) -> Option<Vec<T>> {
        self.list_errors = ListErrors::InOrder;
        self.objects(read)
    }

    /// A list of objects with fields of their own.
    pub fn objects<T>(self, read: impl Fn(&mut Fields<'_>) -> T) -> Option<Vec<T>> {
        let is_form = self.is_in_form();
        let (zone, version) = (self.fields.zone, self.fields.version);
        let kind = Kind::Object(Fields::describe(&read));
        self.list(kind, |value| object(value, is_form, zone, version, &read))
    }

    fn is_in_form(&self) -> bool {
        matches!(self.fields.source, Source::Request { values, .. } if values.is_form())
    }

    fn list<T>(self, kind: Kind, read: impl Fn(&Value) -> Read<T>) -> Option<Vec<T>> {
        let has_objects = matches!(kind, Kind::Object(_));
        let errors = self.list_errors;
        self.read(Kind::List(Box::new(kind)), |value| {
            let Value::Array(items) = value else {
                return match has_objects {
                    true => Err(of_no_field(Text::NoList)),
                    false => problem(Text::NoList),
                };
            };
            let mut results = Vec::with_capacity(items.len());
            let mut problems = BTreeMap::new();
            for (index, item) in items.iter().enumerate() {
                match read(item) {
                    Ok(result) => results.push(result),
                    Err(problem) => {
                        problems.insert(index, problem);
                        // More of them only make the answer longer.
                        if problems.len() == MOST_PROBLEMS {
                            break;
                        }
                    }
                }
            }
            if problems.is_empty() {
                return Ok(results);
            }
            Err(match errors {
                ListErrors::ByIndex => {
                    let named = problems
                        .into_iter()
                        .map(|(i, problem)| (i.to_string(), problem));
                    Texts::Of(named.collect())
                }
                ListErrors::InOrder => Texts::Rows(results.len() + problems.len(), problems),
            })
        })
    }

    fn read<T>(self, kind: Kind, read: impl FnOnce(&Value) -> Read<T>) -> Option<T> {
        let Self {
            fields,
            name,
            is_required,
            can_be_null,
            list_errors: _,
            about,
        } = self;
        let (is_list, is_text, is_any) = (
            matches!(kind, Kind::List(_)),
            matches!(kind, Kind::Text { .. } | Kind::Email | Kind::Any),
            matches!(kind, Kind::Any),
        );
        fields.described.push(Description {
            name,
            is_required,
            can_be_null,
            kind,
            about,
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
            Some(Value::Null) if !is_any => problem(Text::FieldNull),
            Some(value) if !is_empty(&value) => read(&value),
            _ if is_required && !is_partial => problem(Text::FieldRequired),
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

/// A point in time, in microseconds since 1970. Without an offset, it is in the
/// time zone.
pub(super) fn time(text: &str, zone: &TimeZone) -> Option<i64> {
    if let Ok(time) = text.parse::<Timestamp>() {
        return Some(time.as_microsecond());
    }
    let local = text.parse::<DateTime>().ok()?;
    let time = local.to_zoned_datetime(zone.clone()).ok()?;
    Some(time.timestamp().as_microsecond())
}

fn text(value: &Value) -> Read<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => return problem(Text::NoText),
    };
    match text.contains('\0') {
        true => problem(Text::CharacterZero),
        false => Ok(text),
    }
}

fn id(value: &Value) -> Read<i64> {
    match integer(value) {
        Some(id) => Ok(id),
        None => problem(Text::NoId),
    }
}

fn whole_number(value: &Value) -> Read<i64> {
    match integer(value) {
        Some(number) => Ok(number),
        None => problem(Text::NoWholeNumber),
    }
}

fn integer(value: &Value) -> Option<i64> {
    match value {
        // 1.0 is a whole number too.
        Value::Number(number) => number.to_string().trim_end_matches(".0").parse().ok(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn as_object(value: &Value, is_form: bool) -> Option<Map<String, Value>> {
    match value {
        Value::Object(object) => Some(object.clone()),
        Value::String(text) if is_form => serde_json::from_str(text).ok(),
        _ => None,
    }
}

/// The form of a problem with an object, or with a list of them.
fn of_no_field(problem: Text) -> Texts {
    let problems = Texts::List(vec![problem]);
    Texts::Of(BTreeMap::from([("non_field_errors".into(), problems)]))
}

fn object<T>(
    value: &Value,
    is_form: bool,
    zone: &TimeZone,
    version: Option<Version>,
    read: impl FnOnce(&mut Fields<'_>) -> T,
) -> Read<T> {
    let Some(object) = as_object(value, is_form) else {
        return Err(of_no_field(Text::NoObject));
    };
    let values = Values::from(object);
    let mut fields = Fields::new(&values, false, zone, version);
    let result = read(&mut fields);
    match fields.problems.is_empty() {
        true => Ok(result),
        false => Err(Texts::Of(fields.problems)),
    }
}

/// Finds typing mistakes. Only a mail can show that an address exists.
pub(crate) fn is_mail_address(text: &str) -> bool {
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
    use serde_json::json;

    use super::*;
    use crate::texts::Language;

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
        let mut fields = Fields::new(values, false, &zone, None);
        let result = read(&mut fields);
        match fields.finish(result) {
            Ok(result) => Ok(result),
            Err(Failure::Invalid(problems)) => Err(Texts::Of(problems).json(Language::english())),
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
    fn a_date_is_the_day_in_the_zone_of_the_server() {
        let read = |value: Value| from_json(json!({ "a": value }), |f| f.field("a").date());
        for (text, expected) in [
            ("2021-03-04", "2021-03-04"),
            ("2021-3-4", "2021-03-04"),
            ("2021-03-04T21:59:59Z", "2021-03-04"),
            ("2021-03-04T22:00:00Z", "2021-03-05"),
            ("2021-03-04T23:30:00+05:00", "2021-03-04"),
            ("2021-03-04T01:00:00+05:00", "2021-03-03"),
            ("2021-03-04T23:30", "2021-03-04"),
            ("2021-03-04 10:00", "2021-03-04"),
            ("2024-02-29", "2024-02-29"),
            ("0001-01-01", "0001-01-01"),
            ("9999-12-31", "9999-12-31"),
        ] {
            let date = read(text.into()).unwrap().unwrap();
            assert_eq!(date.to_string(), expected, "{text}");
        }
        for wrong in [
            "",
            "17.03.2019",
            "21-3-4",
            "2021-3-4x",
            "2021-2-30",
            "2021-02-30",
            "2021-03",
            "2021-03-04T",
            "-000001-01-01",
        ] {
            assert!(read(wrong.into()).is_err(), "{wrong}");
        }
        assert!(read(json!(null)).is_err() && read(json!(20_210_304)).is_err());
    }

    #[test]
    fn a_number_has_a_range_and_is_no_empty_text() {
        let read = |value: Value| {
            from_json(json!({ "a": value }), |f| {
                f.field("a").number_or_null(0..=9)
            })
        };
        assert_eq!(read(json!(null)).unwrap(), Some(None));
        assert_eq!(read(json!(" 7 ")).unwrap(), Some(Some(7)));
        // A client that calculates with numbers sends this one.
        assert_eq!(read(json!(7.0)).unwrap(), Some(Some(7)));
        for wrong in [
            json!(-1),
            json!(10),
            json!(""),
            json!(1.5),
            json!(true),
            json!("1e3"),
            json!([]),
        ] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
        let form = from_form(&[("a", "")], |f| f.field("a").number_or_null(0..=9));
        assert_eq!(form.unwrap(), Some(None));
        let missing = from_json(json!({}), |f| f.field("a").number_or_null(0..=9));
        assert_eq!(missing.unwrap(), None);
    }

    #[test]
    fn a_list_can_have_objects_with_any_value() {
        let read = |fields: &mut Fields<'_>| {
            fields.field("a").objects(|fields| {
                let id = fields.field("id").required().id();
                (id, fields.field("value").any())
            })
        };
        let list = json!([{ "id": 1, "value": null }, { "id": "2", "value": [3] }, { "id": 4 }]);
        let list = from_json(json!({ "a": list }), read).unwrap().unwrap();
        let expected = [
            (Some(1), Some(Value::Null)),
            (Some(2), Some(json!([3]))),
            (Some(4), None),
        ];
        assert_eq!(list, expected);
        let list = json!([{ "id": 1 }, { "value": 1 }, 5]);
        let problems = from_json(json!({ "a": list }), read).unwrap_err();
        assert!(problems["a"]["1"]["id"][0].is_string(), "{problems}");
        assert!(problems["a"]["2"]["non_field_errors"][0].is_string());
        let problems = from_json(json!({ "a": "x" }), read).unwrap_err();
        assert!(problems["a"]["non_field_errors"][0].is_string());
        let form = [("a", r#"{"id": 1, "value": "x"}"#), ("a", r#"{"id": 2}"#)];
        let list = from_form(&form, read).unwrap().unwrap();
        assert_eq!(list, [(Some(1), Some(json!("x"))), (Some(2), None)]);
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
