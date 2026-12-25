//! The arguments of a call, by place or by name, as Python allows it.

use minijinja::{Error, Value};

use super::number::Number;
use super::{failed, text};

pub(super) struct Args {
    names: &'static [&'static str],
    values: Vec<Option<Value>>,
}

impl Args {
    /// `names` has all arguments that the function knows, in their order.
    pub fn bind(given: &[Value], names: &'static [&'static str]) -> Result<Self, Error> {
        let mut values = vec![None; names.len()];
        let (places, named) = split(given);
        if places.len() > names.len() {
            return Err(failed("the call has too many arguments"));
        }
        for (place, value) in values.iter_mut().zip(places) {
            *place = Some(value.clone());
        }
        for (name, value) in named {
            let place = names.iter().position(|known| *known == name);
            match place.map(|place| &mut values[place]) {
                Some(place @ None) => *place = Some(value),
                Some(_) => return Err(failed(format!("the argument `{name}` is there twice"))),
                None => return Err(failed(format!("the argument `{name}` is unknown"))),
            }
        }
        Ok(Self { names, values })
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        let place = self.names.iter().position(|known| *known == name)?;
        self.values[place].as_ref()
    }

    /// Like `get`, but `None` counts as nothing too.
    pub fn some(&self, name: &str) -> Option<&Value> {
        self.get(name).filter(|value| !value.is_none())
    }

    pub fn need(&self, name: &str) -> Result<&Value, Error> {
        let value = self
            .get(name)
            .ok_or_else(|| failed(format!("the argument `{name}` is missing")))?;
        text::defined(value)?;
        Ok(value)
    }

    pub fn flag(&self, name: &str) -> bool {
        self.get(name).is_some_and(Value::is_true)
    }

    pub fn whole(&self, name: &str) -> Result<Option<i64>, Error> {
        self.some(name).map(whole).transpose()
    }

    pub fn text(&self, name: &str) -> Result<Option<&str>, Error> {
        self.some(name).map(text).transpose()
    }
}

/// Divides the arguments into those with a place and those with a name.
pub(super) fn split(given: &[Value]) -> (&[Value], Vec<(String, Value)>) {
    match given.split_last() {
        Some((last, places)) if last.is_kwargs() => {
            let names = last.try_iter().into_iter().flatten();
            let named = names.filter_map(|name| {
                let value = last.get_item(&name).ok()?;
                Some((name.as_str()?.into(), value))
            });
            (places, named.collect())
        }
        _ => (given, Vec::new()),
    }
}

pub(super) fn whole(value: &Value) -> Result<i64, Error> {
    match Number::of(value) {
        Some(Number::Whole(number)) => Ok(clamped(number)),
        _ => Err(failed("a whole number is needed here")),
    }
}

/// All larger numbers are too large in the same way.
pub(super) fn clamped(number: i128) -> i64 {
    let limit = if number < 0 { i64::MIN } else { i64::MAX };
    i64::try_from(number).unwrap_or(limit)
}

pub(super) fn text(value: &Value) -> Result<&str, Error> {
    text::plain(value).ok_or_else(|| failed("a text is needed here"))
}
