//! Reads the filters of a list from the parameters. The same code describes
//! them for the schema.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

use depaper_core::{Date, DatePart, FieldQuery, Filter, Object, Offsets, TextMatch};
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};

use super::days::{Limits, offsets, times, today, year};
use super::fields::time;
use super::{ApiRequest, Failure, Query, Version};
use crate::texts::{Text, Texts};

/// Makes the names of parameters: `names!("title": "gt", "lt")` has
/// `title__gt` and `title__lt`.
macro_rules! names {
    ($name:literal: $($ending:literal),+) => {
        [$(concat!($name, "__", $ending)),+]
    };
}
pub(crate) use names;

/// The filter with a query for the values of custom fields. A problem in it has a place.
pub(super) const FIELD_QUERY: &str = "custom_field_query";

/// The names for [`Filters::moment`].
pub(crate) struct MomentNames {
    pub parts: [&'static str; 3],
    pub limits: [&'static str; 4],
    pub day_limits: [&'static str; 4],
}

/// Makes these names from the one of the point in time.
macro_rules! moment_names {
    ($name:literal) => {
        crate::api::MomentNames {
            parts: crate::api::names!($name: "year", "month", "day"),
            limits: crate::api::names!($name: "gt", "gte", "lt", "lte"),
            day_limits: crate::api::names!($name: "date__gt", "date__gte", "date__lt", "date__lte"),
        }
    };
}
pub(crate) use moment_names;

/// Parameters of a list that do not change which objects are in it. They can be
/// among the filters for an operation, because clients copy them from the
/// address of a list.
const NOT_FILTERS: [&str; 6] = [
    "fields",
    "full_perms",
    "include_selection_data",
    // An operation takes the objects below the found ones too.
    "is_top",
    "ordering",
    "truncate_content",
];

/// The filters that a client asks for. A parameter with an empty value does not
/// count. An unknown parameter is ignored.
///
/// The filters for an operation are strict. There, all of this is an error,
/// because an ignored filter would select objects that the client does not mean.
pub struct Filters<'a, T> {
    query: &'a Query,
    zone: &'a TimeZone,
    is_strict: bool,
    /// Nothing for the description of all versions.
    version: Option<Version>,
    found: Vec<Filter<T>>,
    problems: BTreeMap<String, Texts>,
    described: Vec<Parameter>,
}

/// A parameter in the schema.
#[derive(Clone, Debug)]
pub(crate) struct Parameter {
    pub name: &'static str,
    /// `query`, `header` or `path`.
    pub place: &'static str,
    pub description: String,
    pub schema: Value,
}

impl Parameter {
    /// A part of the path that is a word. All others are numbers, and nobody describes them.
    pub fn part(name: &'static str, description: impl Into<String>) -> Self {
        Self {
            place: "path",
            ..Self::text(name, description)
        }
    }

    pub fn header(name: &'static str, description: impl Into<String>) -> Self {
        Self {
            place: "header",
            ..Self::text(name, description)
        }
    }

    pub fn text(name: &'static str, description: impl Into<String>) -> Self {
        Self {
            name,
            place: "query",
            description: description.into(),
            schema: json!({ "type": "string" }),
        }
    }

    pub fn number(name: &'static str, description: impl Into<String>) -> Self {
        Self {
            schema: json!({ "type": "integer" }),
            ..Self::text(name, description)
        }
    }

    pub fn boolean(name: &'static str, description: impl Into<String>) -> Self {
        Self {
            schema: json!({ "type": "boolean" }),
            ..Self::text(name, description)
        }
    }

    pub fn date(name: &'static str, description: impl Into<String>) -> Self {
        Self {
            schema: json!({ "type": "string", "format": "date" }),
            ..Self::text(name, description)
        }
    }

    pub fn time(name: &'static str, description: impl Into<String>) -> Self {
        Self {
            schema: json!({ "type": "string", "format": "date-time" }),
            ..Self::text(name, description)
        }
    }
}

impl<'a, T: Object> Filters<'a, T> {
    pub(crate) fn read(
        request: &'a ApiRequest,
        read: impl FnOnce(&mut Self),
    ) -> Result<Vec<Filter<T>>, Failure> {
        let zone = &request.state.settings.time_zone;
        let mut filters = Self::new(&request.query, zone, Some(request.version));
        read(&mut filters);
        filters.finish()
    }

    pub(crate) fn describe(read: impl FnOnce(&mut Filters<'_, T>)) -> Vec<Parameter> {
        let (query, zone) = (Query::default(), TimeZone::UTC);
        let mut filters = Filters::new(&query, &zone, None);
        read(&mut filters);
        let mut parameters: Vec<Parameter> = Vec::new();
        for parameter in filters.described {
            if parameters.iter().all(|known| known.name != parameter.name) {
                parameters.push(parameter);
            }
        }
        parameters
    }

    fn new(query: &'a Query, zone: &'a TimeZone, version: Option<Version>) -> Self {
        Self {
            query,
            zone,
            is_strict: false,
            version,
            found: Vec::new(),
            problems: BTreeMap::new(),
            described: Vec::new(),
        }
    }

    fn finish(self) -> Result<Vec<Filter<T>>, Failure> {
        match self.problems.is_empty() {
            true => Ok(self.found),
            false => Err(Failure::Invalid(self.problems)),
        }
    }

    /// Whether the next filters exist in this version. The description has the
    /// filters of all versions.
    pub fn are_for(&self, version: Version) -> bool {
        self.version.is_none_or(|asked| asked == version)
    }

    /// `id` for one object, and `id__in` for several ones with commas.
    pub fn ids(&mut self) {
        self.number("id", "One ID", |id| Filter::ids(vec![id]));
        self.numbers("id__in", "Several IDs with commas", Filter::ids);
    }

    /// The four ways to search in a name. `names` has the parameters for the
    /// beginning, the end, a part, and the whole name.
    pub fn name(&mut self, names: [&'static str; 4], filter: fn(TextMatch) -> Filter<T>) {
        self.part("The name", names, filter);
    }

    /// The same for any other text.
    pub fn part(
        &mut self,
        subject: &str,
        [start, end, part, whole]: [&'static str; 4],
        filter: impl Fn(TextMatch) -> Filter<T>,
    ) {
        type Make = fn(String) -> TextMatch;
        for (name, does, make) in [
            (start, "begins with", TextMatch::StartsWith as Make),
            (end, "ends with", TextMatch::EndsWith),
            (part, "contains", TextMatch::Contains),
            (whole, "is", TextMatch::Is),
        ] {
            self.text(name, format!("{subject} {does} this text"), |text| {
                filter(make(text))
            });
        }
    }

    pub fn text(
        &mut self,
        name: &'static str,
        description: impl Into<String>,
        filter: impl FnOnce(String) -> Filter<T>,
    ) {
        self.checked_text(name, description, |text| Ok(filter(text)));
    }

    /// Like `text`, but the filter can refuse a text. Spaces around it do not
    /// count.
    pub fn checked_text(
        &mut self,
        name: &'static str,
        description: impl Into<String>,
        filter: impl FnOnce(String) -> Result<Filter<T>, Text>,
    ) {
        self.described.push(Parameter::text(name, description));
        let text = self.value(name).map(str::trim).unwrap_or_default();
        if text.is_empty() {
            return;
        }
        let filter = match text.chars().count() > TextMatch::LONGEST {
            true => Err(Text::TextTooLong {
                characters: TextMatch::LONGEST,
            }),
            false => filter(text.to_owned()),
        };
        match filter {
            Ok(filter) => self.found.push(filter),
            Err(problem) => self.refuse(name, problem),
        }
    }

    /// `true` or `1`, `false` or `0`. Any other value does not count.
    pub fn boolean(
        &mut self,
        name: &'static str,
        description: impl Into<String>,
        filter: impl FnOnce(bool) -> Filter<T>,
    ) {
        let value = self.value(name).map(str::to_lowercase);
        let value = match value.as_deref() {
            Some("true" | "1") => Some(true),
            Some("false" | "0") => Some(false),
            _ => None,
        };
        self.decision(name, description, value, filter);
    }

    /// Only `true` and `false`, in lowercase.
    pub fn plain_boolean(
        &mut self,
        name: &'static str,
        description: impl Into<String>,
        filter: impl FnOnce(bool) -> Filter<T>,
    ) {
        let value = self.value(name).and_then(|value| value.parse().ok());
        self.decision(name, description, value, filter);
    }

    fn decision(
        &mut self,
        name: &'static str,
        description: impl Into<String>,
        value: Option<bool>,
        filter: impl FnOnce(bool) -> Filter<T>,
    ) {
        self.described.push(Parameter::boolean(name, description));
        match value {
            Some(value) => self.found.push(filter(value)),
            None if self.is_strict && self.value(name).is_some() => {
                self.refuse(name, Text::FilterNoBoolean);
            }
            None => {}
        }
    }

    pub fn number(
        &mut self,
        name: &'static str,
        description: impl Into<String>,
        filter: impl FnOnce(i64) -> Filter<T>,
    ) {
        self.single(Parameter::number(name, description), number, filter);
    }

    /// Reads one value of any type.
    fn single<V>(
        &mut self,
        parameter: Parameter,
        read: impl FnOnce(&str, &TimeZone) -> Result<V, Text>,
        filter: impl FnOnce(V) -> Filter<T>,
    ) {
        let name = parameter.name;
        self.described.push(parameter);
        match self.value(name).map(|value| read(value.trim(), self.zone)) {
            Some(Ok(value)) => self.found.push(filter(value)),
            Some(Err(problem)) => self.refuse(name, problem),
            None => {}
        }
    }

    pub fn numbers(
        &mut self,
        name: &'static str,
        description: impl Into<String>,
        filter: impl FnOnce(Vec<i64>) -> Filter<T>,
    ) {
        self.described.push(Parameter::text(name, description));
        match self.list(name) {
            Some(Some(numbers)) => self.found.push(filter(numbers)),
            Some(None) => self.refuse(name, Text::FilterNoNumbers),
            None => {}
        }
    }

    /// Like `numbers`, but a value that is not a list of numbers does not
    /// count. A few filters of the contract are like this. A number that is too
    /// large is an error all the same: without the filter, the list would have
    /// objects that the client excludes.
    pub fn lenient_numbers(
        &mut self,
        name: &'static str,
        description: impl Into<String>,
        filter: impl FnOnce(Vec<i64>) -> Filter<T>,
    ) {
        let mut numbers = self.value(name).unwrap_or_default().split(',');
        let are_numbers = numbers.all(|number| {
            let number = number.trim();
            let digits = number.trim_start_matches(['+', '-']);
            number.is_empty() || !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit())
        });
        if self.is_strict || are_numbers {
            self.numbers(name, description, filter);
        } else {
            self.described.push(Parameter::text(name, description));
        }
    }

    /// The numbers of a list, if the client sends the parameter at all.
    fn list(&self, name: &str) -> Option<Option<Vec<i64>>> {
        let numbers = self.value(name)?.split(',').map(str::trim);
        let numbers = numbers.filter(|number| !number.is_empty()).map(str::parse);
        Some(numbers.collect::<Result<_, _>>().ok())
    }

    /// The four comparisons with a number. `names` has the parameters for
    /// larger, at least, smaller and at most.
    pub fn number_limits(
        &mut self,
        names: [&'static str; 4],
        filter: impl Fn(Limits<i64>) -> Filter<T>,
    ) {
        let words = ["Larger than", "At least", "Smaller than", "At most"];
        let descriptions = words.map(|words| format!("{words} this number"));
        self.limits(names, descriptions, Parameter::number, number, filter);
    }

    /// The four comparisons with a day.
    pub fn day_limits(
        &mut self,
        names: [&'static str; 4],
        filter: impl Fn(Limits<Date>) -> Filter<T>,
    ) {
        let words = ["After", "On or after", "Before", "On or before"];
        let descriptions = words.map(|words| format!("{words} this day"));
        self.limits(names, descriptions, Parameter::date, day, filter);
    }

    /// The four comparisons with a point in time, in microseconds since 1970.
    pub fn time_limits(
        &mut self,
        names: [&'static str; 4],
        filter: impl Fn(Limits<i64>) -> Filter<T>,
    ) {
        let words = ["After", "At or after", "Before", "At or before"];
        let descriptions = words.map(|words| format!("{words} this point in time"));
        let read = |text: &str, zone: &TimeZone| time(text, zone).ok_or(Text::NoTime);
        self.limits(names, descriptions, Parameter::time, read, filter);
    }

    /// All filters of one point in time: the comparisons with a time and with a
    /// day, and the parts of the date. The time zone of the server decides which
    /// day it was.
    pub fn moment(
        &mut self,
        what: &str,
        names: MomentNames,
        at: impl Fn(Limits<i64>) -> Filter<T>,
        at_part: impl Fn(DatePart, i64, Offsets) -> Filter<T>,
    ) {
        let zone = self.zone;
        let [of_year, of_month, of_day] = names.parts;
        self.number(of_year, format!("The year of the {what}"), |number| {
            at(times(year(number), zone))
        });
        self.number(of_month, format!("The month of the {what}"), |month| {
            at_part(DatePart::Month, month, offsets(zone))
        });
        let text = format!("The day of the month of the {what}");
        self.number(of_day, text, |day| {
            at_part(DatePart::Day, day, offsets(zone))
        });
        self.time_limits(names.limits, &at);
        self.day_limits(names.day_limits, |days| at(times(days, zone)));
    }

    fn limits<V>(
        &mut self,
        names: [&'static str; 4],
        descriptions: [String; 4],
        parameter: fn(&'static str, String) -> Parameter,
        read: impl Fn(&str, &TimeZone) -> Result<V, Text>,
        filter: impl Fn(Limits<V>) -> Filter<T>,
    ) {
        type Make<V> = fn(V) -> Limits<V>;
        let limits: [Make<V>; 4] = [
            |value| (Bound::Excluded(value), Bound::Unbounded),
            |value| (Bound::Included(value), Bound::Unbounded),
            |value| (Bound::Unbounded, Bound::Excluded(value)),
            |value| (Bound::Unbounded, Bound::Included(value)),
        ];
        for ((name, description), limits) in names.into_iter().zip(descriptions).zip(limits) {
            let parameter = parameter(name, description);
            self.single(parameter, &read, |value| filter(limits(value)));
        }
    }

    /// A parameter that somebody else reads.
    pub fn elsewhere(&mut self, name: &'static str, description: &str) {
        self.described.push(Parameter::text(name, description));
    }

    /// Filters of the contract that Depaper does not have yet. An answer with
    /// all objects would look like a result, so they are errors.
    pub fn missing(&mut self, names: &[&'static str]) {
        for name in names {
            let text = "Depaper does not have this filter yet, and refuses it.";
            self.described.push(Parameter::text(name, text));
            if self.query.get(name).is_some() {
                self.refuse(name, Text::FilterPlanned);
            }
        }
    }

    /// A query for the values of custom fields. The second value is the date of today where
    /// the server is.
    pub fn field_query(
        &mut self,
        description: &'static str,
        filter: impl FnOnce(FieldQuery, Date) -> Filter<T>,
    ) {
        self.described
            .push(Parameter::text(FIELD_QUERY, description));
        let Some(text) = self
            .value(FIELD_QUERY)
            .filter(|text| !text.trim().is_empty())
        else {
            return;
        };
        match FieldQuery::read(text) {
            Ok(query) => self.found.push(filter(query, today(self.zone))),
            Err(problem) => {
                let problem = Texts::of_query(problem);
                self.problems.insert(FIELD_QUERY.into(), problem);
            }
        }
    }

    /// One of these words, or several if the parameter is there more than once.
    /// A word can stand for several values. Any other word is an error, or with
    /// `ignores_others` as good as nothing. An operation never ignores it.
    pub fn choices<V: Copy>(
        &mut self,
        name: &'static str,
        description: &'static str,
        choices: &[(&'static str, V)],
        ignores_others: bool,
        filter: impl FnOnce(Vec<V>) -> Filter<T>,
    ) {
        let words: BTreeSet<_> = choices.iter().map(|(word, _)| *word).collect();
        self.described.push(Parameter {
            schema: json!({
                "type": "array",
                "items": { "type": "string", "enum": words },
            }),
            ..Parameter::text(name, description)
        });
        let query: &'a Query = self.query;
        let mut found = Vec::new();
        for word in query.all(name).filter(|word| !word.is_empty()) {
            let before = found.len();
            let of_word = choices.iter().filter(|(known, _)| *known == word);
            found.extend(of_word.map(|(_, value)| *value));
            if found.len() == before && (self.is_strict || !ignores_others) {
                self.refuse(name, Text::NoChoice);
            }
        }
        if !found.is_empty() {
            self.found.push(filter(found));
        }
    }

    /// A point in time, in microseconds since 1970.
    pub fn time(
        &mut self,
        name: &'static str,
        description: &'static str,
        filter: impl FnOnce(i64) -> Filter<T>,
    ) {
        self.described.push(Parameter::time(name, description));
        match self.value(name).map(|value| time(value.trim(), self.zone)) {
            Some(Some(time)) => self.found.push(filter(time)),
            Some(None) => self.refuse(name, Text::NoTime),
            None => {}
        }
    }

    fn value(&self, name: &str) -> Option<&'a str> {
        let query: &'a Query = self.query;
        query.get(name).filter(|value| !value.is_empty())
    }

    fn refuse(&mut self, name: &str, problem: Text) {
        self.problems
            .insert(name.into(), Texts::List(vec![problem]));
    }
}

/// Reads the filters for an operation from an object with the names and the
/// values of parameters.
pub(crate) fn read_strictly<T: Object>(
    values: &Map<String, Value>,
    request: &ApiRequest,
    read: impl FnOnce(&mut Filters<'_, T>),
) -> Result<Vec<Filter<T>>, Failure> {
    let mut query = Query::default();
    let mut problems = BTreeMap::new();
    let mut lists = BTreeSet::new();
    for (name, value) in values {
        match (filter_text(value), texts(value)) {
            (Some(text), _) => query.0.push((name.clone(), text)),
            // In an address, the parameter would be there several times.
            (None, Some(texts)) => {
                lists.insert(name);
                query
                    .0
                    .extend(texts.into_iter().map(|text| (name.clone(), text)));
            }
            (None, None) => {
                let problem = Texts::List(vec![Text::FilterWrongType]);
                problems.insert(name.clone(), problem);
            }
        }
    }
    let zone = &request.state.settings.time_zone;
    let mut filters = Filters {
        is_strict: true,
        problems,
        // An old name is unknown in a newer version.
        ..Filters::new(&query, zone, Some(request.version))
    };
    read(&mut filters);
    for (name, value) in &query.0 {
        if NOT_FILTERS.contains(&name.as_str()) {
            continue;
        }
        let known = filters.described.iter().find(|known| known.name == name);
        let takes_list = known.map(|known| known.schema["type"] == "array");
        match takes_list {
            None => filters.refuse(name, Text::FilterUnknown),
            // Only the last value would count.
            Some(false) if lists.contains(name) => filters.refuse(name, Text::FilterWrongType),
            Some(_) if value.trim().is_empty() => filters.refuse(name, Text::FilterEmpty),
            Some(_) => {}
        }
    }
    filters.finish()
}

/// The text that a parameter would have in an address.
pub(crate) fn filter_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        Value::Array(items) => {
            let is_number = items.iter().all(Value::is_number);
            let numbers: Vec<_> = items.iter().map(Value::to_string).collect();
            is_number.then(|| numbers.join(","))
        }
        Value::Null | Value::Object(_) => None,
    }
}

/// A list with several texts, for a parameter that can be there more than once.
fn texts(value: &Value) -> Option<Vec<String>> {
    let items = value.as_array()?;
    let texts = items.iter().map(|item| item.as_str().map(str::to_owned));
    texts.collect()
}

fn number(text: &str, _: &TimeZone) -> Result<i64, Text> {
    text.parse().map_err(|_| Text::NoWholeNumber)
}

/// A day like `2026-12-31`. A client that sends a time with it expects a
/// comparison with the time, so that is an error.
fn day(text: &str, _: &TimeZone) -> Result<Date, Text> {
    let has_only_a_day = text.bytes().all(|c| c.is_ascii_digit() || c == b'-');
    let day = has_only_a_day.then(|| text.parse::<jiff::civil::Date>().ok());
    let day = day.flatten().filter(|day| day.year() > 0);
    let day = day.and_then(|day| {
        let number = day.day_of_year().unsigned_abs();
        Date::from_ordinal_date(day.year().into(), number).ok()
    });
    day.ok_or(Text::NoDate)
}
