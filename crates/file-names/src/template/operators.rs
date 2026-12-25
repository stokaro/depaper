//! The operators with the rules of Python.

use std::cmp::Ordering;

use minijinja::value::ValueKind;
use minijinja::{Environment, Error, State, Value};

use super::args::{clamped, whole};
use super::date::{self, Date};
use super::number::{Number, too_large};
use super::placeholder::{self, MARK};
use super::{Function, List, Map, budget, date::tuple, failed, methods, percent, record, text};

/// The place of a value that a longer comparison needs twice.
const KEPT: &str = "kept";

/// The names begin with `=`, so a template cannot use them itself.
const ALL: &[(&str, Function)] = &[
    ("=eq", |_, given| {
        are_same(&given[0], &given[1]).map(Value::from)
    }),
    ("=ne", |_, given| {
        are_same(&given[0], &given[1]).map(|same| (!same).into())
    }),
    ("=lt", |_, given| order(given, Ordering::is_lt)),
    ("=le", |_, given| order(given, Ordering::is_le)),
    ("=gt", |_, given| order(given, Ordering::is_gt)),
    ("=ge", |_, given| order(given, Ordering::is_ge)),
    ("=in", |_, given| {
        contains(&given[1], &given[0]).map(Value::from)
    }),
    ("=notin", |_, given| {
        contains(&given[1], &given[0]).map(|has| (!has).into())
    }),
    ("=add", |_, given| plus(&given[0], &given[1])),
    ("=sub", |_, given| minus(&given[0], &given[1])),
    ("=mul", |_, given| times(&given[0], &given[1])),
    ("=div", |_, given| divided(&given[0], &given[1])),
    ("=floordiv", |_, given| divided_whole(&given[0], &given[1])),
    ("=mod", |_, given| {
        let result = rest(&given[0], &given[1])?;
        Ok(placeholder::kept(&given[0], result))
    }),
    ("=pow", |_, given| power(&given[0], &given[1])),
    ("=neg", |_, given| negative(&given[0])),
    ("=concat", |_, given| concat(given)),
    ("=item", |_, given| item(&given[0], &given[1])),
    ("=slice", |_, given| slice(given)),
    ("=iter", |_, given| looped(&given[0])),
    ("=list", |_, given| list(given.to_vec())),
    ("=map", map),
    ("=nothing", |_, _| {
        Ok(Value::from_object(placeholder::Nothing))
    }),
    ("=call", methods::call),
    ("=keep", |state, given| {
        state.set_temp(KEPT, given[0].clone());
        Ok(given[0].clone())
    }),
    ("=kept", |state, _| {
        Ok(state.get_temp(KEPT).unwrap_or_default())
    }),
];

pub(super) fn add(engine: &mut Environment) {
    for (name, function) in ALL {
        engine.add_function(*name, super::plain(*function));
    }
}

/// The function of an operator, for the test with the same meaning.
pub(super) fn function(name: &str) -> Function {
    fn unknown(_: &mut State, _: &[Value]) -> Result<Value, Error> {
        Err(failed("this operator does not exist"))
    }
    let found = ALL.iter().find(|(known, _)| *known == name);
    found.map_or(unknown, |(_, function)| *function)
}

/// `one == other`
pub(super) fn are_same(one: &Value, other: &Value) -> Result<bool, Error> {
    text::defined(one)?;
    text::defined(other)?;
    match (placeholder::is_missing(one), placeholder::is_missing(other)) {
        (true, true) => return Ok(true),
        (true, false) => return Ok(is_word_for_missing(other)),
        (false, true) => return Ok(is_word_for_missing(one)),
        (false, false) => {}
    }
    if let (Some(one), Some(other)) = (text::plain(one), text::plain(other)) {
        return Ok(match one.contains(MARK) || other.contains(MARK) {
            true => placeholder::without_marks(one) == placeholder::without_marks(other),
            false => one == other,
        });
    }
    if let (Some(one), Some(other)) = (Number::of(one), Number::of(other)) {
        return Ok(compare_numbers(one, other) == Some(Ordering::Equal));
    }
    if let (Some(one), Some(other)) = (date::of(one), date::of(other)) {
        return Ok(one.compare(other) == Some(Ordering::Equal));
    }
    if let (Some(one), Some(other)) = (record::of(one), record::of(other)) {
        return Ok(one.is_same(other));
    }
    match (one.kind(), other.kind()) {
        (ValueKind::None, ValueKind::None) => Ok(true),
        (ValueKind::Bytes, ValueKind::Bytes) => Ok(one.as_bytes() == other.as_bytes()),
        (ValueKind::Seq, ValueKind::Seq) => {
            if is_tuple(one) != is_tuple(other) || one.len() != other.len() {
                return Ok(false);
            }
            for (one, other) in one.try_iter()?.zip(other.try_iter()?) {
                if !are_same(&one, &other)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (ValueKind::Map, ValueKind::Map) => {
            if one.len() != other.len() {
                return Ok(false);
            }
            for key in one.try_iter()? {
                let Some(value) = entry(other, &key) else {
                    return Ok(false);
                };
                if !are_same(&one.get_item(&key)?, &value)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn is_word_for_missing(value: &Value) -> bool {
    matches!(value.as_str(), Some("none" | placeholder::PLACEHOLDER))
}

pub(super) fn is_tuple(value: &Value) -> bool {
    value.is_tuple() || super::groups::is_group(value) || date::week_text(value).is_some()
}

fn compare_numbers(one: Number, other: Number) -> Option<Ordering> {
    match (one, other) {
        (Number::Whole(one), Number::Whole(other)) => Some(one.cmp(&other)),
        _ => one.float().partial_cmp(&other.float()),
    }
}

/// `one < other`. Python does not compare a text with a number.
pub(super) fn compare(one: &Value, other: &Value) -> Result<Option<Ordering>, Error> {
    text::defined(one)?;
    text::defined(other)?;
    let wrong = || {
        let (one, other) = (super::kind(one), super::kind(other));
        failed(format!("this cannot be compared: {one} and {other}"))
    };
    if let (Some(one), Some(other)) = (text::plain(one), text::plain(other)) {
        return Ok(Some(one.cmp(other)));
    }
    if let (Some(one), Some(other)) = (Number::of(one), Number::of(other)) {
        return Ok(compare_numbers(one, other));
    }
    if let (Some(one), Some(other)) = (date::of(one), date::of(other)) {
        return one.compare(other).map(Some).ok_or_else(wrong);
    }
    let are_lists = one.kind() == ValueKind::Seq && other.kind() == ValueKind::Seq;
    if !are_lists || is_tuple(one) != is_tuple(other) {
        return Err(wrong());
    }
    for (one, other) in one.try_iter()?.zip(other.try_iter()?) {
        if !are_same(&one, &other)? {
            return compare(&one, &other);
        }
    }
    Ok(Some(one.len().cmp(&other.len())))
}

fn order(given: &[Value], is_right: fn(Ordering) -> bool) -> Result<Value, Error> {
    let order = compare(&given[0], &given[1])?;
    // Nothing is smaller or larger than a number that is none.
    Ok(order.is_some_and(is_right).into())
}

/// `value in all`
pub(super) fn contains(all: &Value, value: &Value) -> Result<bool, Error> {
    if let Some(all) = text::plain(all) {
        text::defined(value)?;
        let part = text::plain(value).ok_or_else(|| failed("only a text can be in a text"))?;
        return Ok(all.contains(part));
    }
    match all.kind() {
        ValueKind::Map => Ok(entry(all, &key(value)?).is_some()),
        // An empty list does not look at the value, so it can be unknown.
        _ => {
            for item in items(all)? {
                if are_same(&item, value)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

/// The values that a loop goes through: also the characters of a text.
pub(super) fn items(value: &Value) -> Result<Vec<Value>, Error> {
    text::defined(value)?;
    if let Some(text) = text::plain(value) {
        return Ok(text.chars().map(Value::from).collect());
    }
    let wrong = || {
        failed(format!(
            "a list is needed, and this is: {}",
            super::kind(value)
        ))
    };
    if !matches!(
        value.kind(),
        ValueKind::Seq | ValueKind::Map | ValueKind::Iterable
    ) {
        return Err(wrong());
    }
    Ok(value.try_iter()?.collect())
}

fn looped(value: &Value) -> Result<Value, Error> {
    match text::plain(value) {
        Some(_) => items(value).map(Value::from),
        None => {
            text::defined(value)?;
            match value.is_none() {
                true => Err(failed("a loop needs a list, and this is none")),
                false => Ok(value.clone()),
            }
        }
    }
}

/// A value that can be the key of a map. A list cannot, and a tuple only if it
/// is flat: to look for one that holds itself many times would never end.
pub(super) fn key(value: &Value) -> Result<Value, Error> {
    text::defined(value)?;
    let is_simple = |value: &Value| {
        value.as_str().is_some()
            || value.is_none()
            || Number::of(value).is_some()
            || date::of(value).is_some()
            || record::of(value).is_some()
    };
    if placeholder::is_missing(value) {
        return Ok(placeholder::PLACEHOLDER.into());
    }
    let is_flat = || {
        value
            .try_iter()
            .is_ok_and(|mut items| items.all(|item| is_simple(&item)))
    };
    match is_simple(value) || (value.is_tuple() && is_flat()) {
        true => Ok(value.clone()),
        false => Err(failed("this value cannot be the key of a map")),
    }
}

/// What a map has for a key. The value can be unknown although the key is there.
pub(super) fn entry(map: &Value, key: &Value) -> Option<Value> {
    map.as_object()?.get_value(key)
}

/// A map from keys and values in turn.
fn map(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let mut pairs = Vec::new();
    for pair in given.chunks(2) {
        pairs.push((key(&pair[0])?, pair[1].clone()));
    }
    map_of(pairs)
}

pub(super) fn map_of(pairs: Vec<(Value, Value)>) -> Result<Value, Error> {
    Ok(pairs.into_iter().collect::<Map>().into())
}

fn unfit(sign: &str, one: &Value, other: &Value) -> Error {
    if let Err(error) = text::defined(one).and_then(|()| text::defined(other)) {
        return error;
    }
    let (one, other) = (super::kind(one), super::kind(other));
    failed(format!(
        "`{sign}` does not work with this: {one} and {other}"
    ))
}

fn number(result: Option<i128>) -> Result<Value, Error> {
    result
        .map(|number| Number::Whole(number).into())
        .ok_or_else(too_large)
}

pub(super) fn plus(one: &Value, other: &Value) -> Result<Value, Error> {
    if let (Some(first), Some(second)) = (text::plain(one), text::plain(other)) {
        return Ok([first, second].concat().into());
    }
    if let (Some(one), Some(other)) = (Number::of(one), Number::of(other)) {
        return match (one, other) {
            (Number::Whole(one), Number::Whole(other)) => number(one.checked_add(other)),
            _ => Ok((one.float() + other.float()).into()),
        };
    }
    if let (Some(first), Some(second)) = (date::of(one), date::of(other)) {
        let sum = match (first, second) {
            (_, Date::Distance(distance)) => first.plus(distance),
            (Date::Distance(distance), _) => second.plus(distance),
            _ => None,
        };
        return sum.map(Value::from).ok_or_else(|| unfit("+", one, other));
    }
    let are_lists = one.kind() == ValueKind::Seq && other.kind() == ValueKind::Seq;
    if !are_lists || is_tuple(one) != is_tuple(other) {
        return Err(unfit("+", one, other));
    }
    let mut all = items(one)?;
    all.extend(items(other)?);
    list_like(one, all)
}

fn list_like(model: &Value, items: Vec<Value>) -> Result<Value, Error> {
    match is_tuple(model) {
        true => tuple(items),
        false => list(items),
    }
}

/// A list that the template has paid for.
pub(super) fn list(items: Vec<Value>) -> Result<Value, Error> {
    Ok(items.into_iter().collect::<List>().into())
}

fn minus(one: &Value, other: &Value) -> Result<Value, Error> {
    if let (Some(one), Some(other)) = (Number::of(one), Number::of(other)) {
        return match (one, other) {
            (Number::Whole(one), Number::Whole(other)) => number(one.checked_sub(other)),
            _ => Ok((one.float() - other.float()).into()),
        };
    }
    let dates = date::of(one).zip(date::of(other));
    let rest = dates.and_then(|(one, other)| one.minus(other));
    rest.map(Value::from).ok_or_else(|| unfit("-", one, other))
}

fn times(one: &Value, other: &Value) -> Result<Value, Error> {
    match (Number::of(one), Number::of(other)) {
        (Some(Number::Whole(one)), Some(Number::Whole(other))) => number(one.checked_mul(other)),
        (Some(one), Some(other)) => Ok((one.float() * other.float()).into()),
        (None, Some(Number::Whole(count))) => repeated(one, count),
        (Some(Number::Whole(count)), None) => repeated(other, count),
        _ => Err(unfit("*", one, other)),
    }
}

fn repeated(value: &Value, count: i128) -> Result<Value, Error> {
    let count = usize::try_from(count.max(0)).unwrap_or(usize::MAX);
    if let Some(text) = text::plain(value) {
        budget::check(text.len().saturating_mul(count))?;
        return Ok(text.repeat(count).into());
    }
    if value.kind() != ValueKind::Seq {
        return Err(unfit("*", value, &Value::from(0)));
    }
    let items = items(value)?;
    let count = if items.is_empty() { 0 } else { count };
    budget::check(count.saturating_mul(items.len() * size_of::<Value>()))?;
    let all = std::iter::repeat_n(items, count).flatten().collect();
    list_like(value, all)
}

fn no_zero(number: Number) -> Result<(), Error> {
    match number.float() == 0.0 {
        true => Err(failed("a number cannot be divided by zero")),
        false => Ok(()),
    }
}

fn divided(one: &Value, other: &Value) -> Result<Value, Error> {
    let numbers = Number::of(one).zip(Number::of(other));
    let (one, other) = numbers.ok_or_else(|| unfit("/", one, other))?;
    no_zero(other)?;
    Ok((one.float() / other.float()).into())
}

fn divided_whole(one: &Value, other: &Value) -> Result<Value, Error> {
    let numbers = Number::of(one).zip(Number::of(other));
    let (one, other) = numbers.ok_or_else(|| unfit("//", one, other))?;
    no_zero(other)?;
    match (one, other) {
        (Number::Whole(one), Number::Whole(other)) => {
            let rest = floor_rest(one, other).ok_or_else(too_large)?;
            number(one.checked_sub(rest).and_then(|one| one.checked_div(other)))
        }
        _ => Ok((one.float() / other.float()).floor().into()),
    }
}

/// The rest has the sign of the divisor.
fn floor_rest(one: i128, other: i128) -> Option<i128> {
    let rest = one.checked_rem(other)?;
    match rest != 0 && (rest < 0) != (other < 0) {
        true => Some(rest + other),
        false => Some(rest),
    }
}

pub(super) fn rest(one: &Value, other: &Value) -> Result<Value, Error> {
    if let Some(format) = text::plain(one) {
        return percent::format(format, other).map(Value::from);
    }
    let numbers = Number::of(one).zip(Number::of(other));
    let (one, other) = numbers.ok_or_else(|| unfit("%", one, other))?;
    no_zero(other)?;
    match (one, other) {
        (Number::Whole(one), Number::Whole(other)) => number(floor_rest(one, other)),
        _ => {
            let (one, other) = (one.float(), other.float());
            let rest = one % other;
            let is_other = rest != 0.0 && (rest < 0.0) != (other < 0.0);
            let rest = if is_other { rest + other } else { rest };
            Ok(match rest == 0.0 {
                true => 0.0_f64.copysign(other),
                false => rest,
            }
            .into())
        }
    }
}

fn power(one: &Value, other: &Value) -> Result<Value, Error> {
    let numbers = Number::of(one).zip(Number::of(other));
    let (one, other) = numbers.ok_or_else(|| unfit("**", one, other))?;
    if let (Number::Whole(one), Number::Whole(other)) = (one, other)
        && other >= 0
    {
        return match (one, u32::try_from(other)) {
            (_, Ok(exponent)) => number(one.checked_pow(exponent)),
            (0 | 1, Err(_)) => number(Some(one)),
            (-1, Err(_)) => number(Some(if other % 2 == 0 { 1 } else { -1 })),
            (_, Err(_)) => Err(too_large()),
        };
    }
    let (one, other) = (one.float(), other.float());
    if one == 0.0 && other < 0.0 {
        return Err(failed("a number cannot be divided by zero"));
    }
    let power = one.powf(other);
    if power.is_nan() && !one.is_nan() && !other.is_nan() {
        return Err(failed("this power is no real number"));
    }
    match power.is_finite() || !one.is_finite() || !other.is_finite() {
        true => Ok(power.into()),
        false => Err(too_large()),
    }
}

fn negative(value: &Value) -> Result<Value, Error> {
    if let Some(Date::Distance(distance)) = date::of(value) {
        return Ok(Date::Distance(-distance).into());
    }
    match Number::of(value) {
        Some(Number::Whole(value)) => number(value.checked_neg()),
        Some(Number::Float(number)) => Ok((-number).into()),
        None => Err(unfit("-", value, value)),
    }
}

fn concat(given: &[Value]) -> Result<Value, Error> {
    let mut writer = String::new();
    for value in given {
        writer.push_str(&text::of(value)?);
    }
    Ok(writer.into())
}

/// `value[place]`. Something that is not there is unknown, and no failure yet.
pub(super) fn item(value: &Value, place: &Value) -> Result<Value, Error> {
    text::defined(value)?;
    text::defined(place)?;
    let number = match Number::of(place) {
        Some(Number::Whole(number)) => Some(clamped(number)),
        _ => None,
    };
    let at = |count: usize| {
        let number = number?;
        let count = i64::try_from(count).ok()?;
        usize::try_from(if number < 0 {
            number.checked_add(count)?
        } else {
            number
        })
        .ok()
    };
    if let Some(text) = text::plain(value) {
        let place = at(text.chars().count());
        let character = place.and_then(|place| text.chars().nth(place));
        return Ok(character.map_or(Value::UNDEFINED, Value::from));
    }
    if value.kind() == ValueKind::Map {
        return value.get_item(&key(place)?);
    }
    if let Some(name) = place.as_str() {
        return Ok(value.get_attr(name).unwrap_or(Value::UNDEFINED));
    }
    match value.len().and_then(at) {
        Some(place) if value.kind() == ValueKind::Seq => value.get_item_by_index(place),
        _ => Ok(Value::UNDEFINED),
    }
}

fn slice(given: &[Value]) -> Result<Value, Error> {
    let [value, start, stop, step] = given else {
        return Err(failed("a slice has three parts"));
    };
    let part = |part: &Value| (!part.is_none()).then(|| whole(part)).transpose();
    let (start, stop, step) = (part(start)?, part(stop)?, part(step)?.unwrap_or(1));
    let is_list = value.kind() == ValueKind::Seq;
    if !is_list && text::plain(value).is_none() {
        text::defined(value)?;
        let kind = super::kind(value);
        return Err(failed(format!("this has no parts: {kind}")));
    }
    if step == 0 {
        return Err(failed("the step of a slice cannot be zero"));
    }
    if let Some(text) = text::plain(value) {
        // The usual case needs no list of the characters.
        if step == 1 {
            let (start, stop) = span(text.chars().count(), start, stop, 1);
            let length = usize::try_from(stop.saturating_sub(start)).unwrap_or(0);
            let start = usize::try_from(start).unwrap_or(0);
            let part: String = text.chars().skip(start).take(length).collect();
            return Ok(part.into());
        }
    }
    let items = items(value)?;
    let (mut place, stop) = span(items.len(), start, stop, step);
    let mut chosen = Vec::new();
    while if step > 0 { place < stop } else { place > stop } {
        let place_now = usize::try_from(place).unwrap_or(usize::MAX);
        chosen.extend(items.get(place_now).cloned());
        place = place.saturating_add(step);
    }
    match text::plain(value) {
        Some(_) => {
            let text: String = chosen.iter().filter_map(Value::as_str).collect();
            Ok(text.into())
        }
        None => list_like(value, chosen),
    }
}

/// The first place and the one behind the last, inside a list of this length.
fn span(length: usize, start: Option<i64>, stop: Option<i64>, step: i64) -> (i64, i64) {
    let length = i64::try_from(length).unwrap_or(i64::MAX);
    let (first, last) = if step > 0 {
        (0, length)
    } else {
        (-1, length - 1)
    };
    let inside = |place: i64| {
        let place = if place < 0 {
            place.saturating_add(length)
        } else {
            place
        };
        place.clamp(first, last)
    };
    match step > 0 {
        true => (start.map_or(first, inside), stop.map_or(last, inside)),
        false => (start.map_or(last, inside), stop.map_or(first, inside)),
    }
}
