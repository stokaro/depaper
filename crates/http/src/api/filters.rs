//! Reads the filters of a list from the parameters. The same code describes
//! them for the schema.

use depaper_core::{Filter, Object, TextMatch};
use serde_json::{Map, Value, json};

use super::{Failure, Query};

/// The filters that a client asks for. A parameter with an empty value does not
/// count. An unknown parameter is ignored.
pub struct Filters<'a, T> {
    query: &'a Query,
    found: Vec<Filter<T>>,
    problems: Map<String, Value>,
    described: Vec<Parameter>,
}

/// A parameter in the schema.
#[derive(Clone, Debug)]
pub(crate) struct Parameter {
    pub name: &'static str,
    pub description: String,
    pub schema: Value,
}

impl Parameter {
    pub fn text(name: &'static str, description: impl Into<String>) -> Self {
        Self {
            name,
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
}

impl<'a, T: Object> Filters<'a, T> {
    pub(super) fn read(
        query: &'a Query,
        read: impl FnOnce(&mut Self),
    ) -> Result<Vec<Filter<T>>, Failure> {
        let mut filters = Self::new(query);
        read(&mut filters);
        match filters.problems.is_empty() {
            true => Ok(filters.found),
            false => Err(Failure::Invalid(filters.problems)),
        }
    }

    pub(super) fn describe(read: impl FnOnce(&mut Filters<'_, T>)) -> Vec<Parameter> {
        let query = Query::default();
        let mut filters = Filters::new(&query);
        read(&mut filters);
        filters.described
    }

    fn new(query: &'a Query) -> Self {
        Self {
            query,
            found: Vec::new(),
            problems: Map::new(),
            described: Vec::new(),
        }
    }

    /// `id` for one object, and `id__in` for several ones with commas.
    pub fn ids(&mut self) {
        self.number("id", "One ID", |id| Filter::ids(vec![id]));
        self.numbers("id__in", "Several IDs with commas", Filter::ids);
    }

    /// The four ways to search in a name. `names` has the parameters for the
    /// beginning, the end, a part, and the whole name.
    pub fn name(&mut self, names: [&'static str; 4], filter: fn(TextMatch) -> Filter<T>) {
        let [start, end, part, whole] = names;
        self.text(start, "The name begins with this text", |text| {
            filter(TextMatch::StartsWith(text))
        });
        self.text(end, "The name ends with this text", |text| {
            filter(TextMatch::EndsWith(text))
        });
        self.text(part, "The name contains this text", |text| {
            filter(TextMatch::Contains(text))
        });
        self.text(whole, "The name is this text", |text| {
            filter(TextMatch::Is(text))
        });
    }

    pub fn text(
        &mut self,
        name: &'static str,
        description: &'static str,
        filter: impl FnOnce(String) -> Filter<T>,
    ) {
        self.described.push(Parameter::text(name, description));
        if let Some(value) = self.value(name) {
            self.found.push(filter(value.to_owned()));
        }
    }

    /// `true` or `1`, `false` or `0`. Any other value does not count.
    pub fn boolean(
        &mut self,
        name: &'static str,
        description: &'static str,
        filter: impl FnOnce(bool) -> Filter<T>,
    ) {
        self.described.push(Parameter::boolean(name, description));
        let value = self.value(name).map(str::to_lowercase);
        let value = match value.as_deref() {
            Some("true" | "1") => true,
            Some("false" | "0") => false,
            _ => return,
        };
        self.found.push(filter(value));
    }

    pub fn number(
        &mut self,
        name: &'static str,
        description: &'static str,
        filter: impl FnOnce(i64) -> Filter<T>,
    ) {
        self.described.push(Parameter::number(name, description));
        match self.value(name).map(|value| value.trim().parse()) {
            Some(Ok(number)) => self.found.push(filter(number)),
            Some(Err(_)) => self.refuse(name, "This must be a whole number."),
            None => {}
        }
    }

    pub fn numbers(
        &mut self,
        name: &'static str,
        description: &'static str,
        filter: impl FnOnce(Vec<i64>) -> Filter<T>,
    ) {
        self.described.push(Parameter::text(name, description));
        let Some(value) = self.value(name) else {
            return;
        };
        let numbers = value.split(',').map(str::trim);
        let numbers = numbers.filter(|number| !number.is_empty()).map(str::parse);
        match numbers.collect() {
            Ok(numbers) => self.found.push(filter(numbers)),
            Err(_) => self.refuse(name, "This must be whole numbers with commas."),
        }
    }

    fn value(&self, name: &str) -> Option<&'a str> {
        let query: &'a Query = self.query;
        query.get(name).filter(|value| !value.is_empty())
    }

    fn refuse(&mut self, name: &str, problem: &str) {
        self.problems.insert(name.into(), json!([problem]));
    }
}
