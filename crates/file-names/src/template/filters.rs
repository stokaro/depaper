//! The filters of Jinja2, and those that Depaper adds. `random` is left out,
//! because a name would be another one at each save, and so are `urlize` and
//! `xmlattr`, which write parts of web pages.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt::Write as _;

use minijinja::value::ValueKind;
use minijinja::{Environment, Error, State, Value};
use unicode_normalization::UnicodeNormalization;

use super::args::{Args, split, text as needed_text};
use super::characters::{is_alpha, is_alphanumeric, is_space};
use super::date::{self, Date, tuple};
use super::groups::Group;
use super::methods::{capitalized, centered, is_waste, lines, lower, pairs, replaced, wanted};
use super::number::{self, Number};
use super::operators::{are_same, compare, item, items, key, list};
use super::strftime::strftime;
use super::text;
use super::{Function, failed, localize, percent, placeholder, record};

/// The names that a template can use.
pub(super) const ALL: &[(&str, Function)] = &[
    ("abs", abs),
    ("attr", attr),
    ("batch", batch),
    ("capitalize", |_, given| simple(given, capitalized)),
    ("center", center),
    ("count", length),
    ("d", default),
    ("datetime", datetime),
    ("default", default),
    ("dictsort", dictsort),
    ("e", escape),
    ("escape", escape),
    ("filesizeformat", filesizeformat),
    ("first", first),
    ("float", float),
    ("forceescape", escape),
    ("format", format),
    ("get_cf_value", get_cf_value),
    ("groupby", groupby),
    ("indent", indent),
    ("int", int),
    ("items", |_, given| {
        let args = Args::bind(given, &["value"])?;
        // Something unknown has no items, and is no failure here.
        let Some(map) = args.get("value").filter(|value| !is_absent(value)) else {
            return list(Vec::new());
        };
        let mut all = Vec::new();
        for (key, value) in pairs(map)? {
            all.push(tuple(vec![key, value])?);
        }
        list(all)
    }),
    ("join", join),
    ("last", last),
    ("length", length),
    ("list", |_, given| {
        let args = Args::bind(given, &["value"])?;
        let items = items(args.need("value")?)?;
        list(items)
    }),
    ("localize_date", localize_date),
    ("lower", |_, given| simple(given, lower)),
    ("map", map),
    ("max", |_, given| extreme(given, Ordering::Greater)),
    ("min", |_, given| extreme(given, Ordering::Less)),
    ("pprint", |_, given| {
        let args = Args::bind(given, &["value"])?;
        text::shown(args.need("value")?).map(Value::from)
    }),
    ("reject", |state, given| select(state, given, false, false)),
    ("rejectattr", |state, given| {
        select(state, given, true, false)
    }),
    ("replace", replace),
    ("reverse", reverse),
    ("round", round),
    ("safe", |_, given| simple(given, str::to_owned)),
    ("select", |state, given| select(state, given, false, true)),
    ("selectattr", |state, given| {
        select(state, given, true, true)
    }),
    ("slice", slice),
    ("slugify", slugify),
    ("sort", sort),
    ("string", |_, given| {
        let result = simple(given, str::to_owned)?;
        Ok(placeholder::kept(&given[0], result))
    }),
    ("striptags", |_, given| simple(given, without_tags)),
    ("sum", sum),
    ("title", |_, given| simple(given, title)),
    ("tojson", tojson),
    ("trim", trim),
    ("truncate", truncate),
    ("unique", unique),
    ("upper", |_, given| simple(given, str::to_uppercase)),
    ("urlencode", urlencode),
    ("wordcount", |_, given| {
        let args = Args::bind(given, &["value"])?;
        let text = wanted(args.need("value")?)?;
        let words = text.split(|c| c != '_' && !is_alphanumeric(c));
        Ok(words.filter(|word| !word.is_empty()).count().into())
    }),
    ("wordwrap", wordwrap),
];

pub(super) fn is_known(name: &str) -> bool {
    ALL.iter().any(|(known, _)| *known == name)
}

pub(super) fn add(engine: &mut Environment) {
    for (name, function) in ALL {
        engine.add_filter(*name, super::plain(*function));
    }
}

/// A filter that changes a text and needs nothing else.
fn simple(given: &[Value], change: fn(&str) -> String) -> Result<Value, Error> {
    let args = Args::bind(given, &["value"])?;
    Ok(change(&wanted(args.need("value")?)?).into())
}

fn abs(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value"])?;
    match Number::of(args.need("value")?) {
        Some(Number::Whole(number)) => {
            let number = number.checked_abs().ok_or_else(number::too_large)?;
            Ok(Number::Whole(number).into())
        }
        Some(Number::Float(number)) => Ok(number.abs().into()),
        None => Err(failed("`abs` needs a number")),
    }
}

/// `value.name`, as far as Python has it as an attribute.
pub(super) fn attribute(value: &Value, name: &Value) -> Value {
    let Some(name) = name.as_str() else {
        return Value::UNDEFINED;
    };
    match value.kind() {
        ValueKind::Map => Value::UNDEFINED,
        _ => value.get_attr(name).unwrap_or(Value::UNDEFINED),
    }
}

fn attr(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "name"])?;
    Ok(attribute(args.need("value")?, args.need("name")?))
}

fn batch(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "linecount", "fill_with"])?;
    args.need("linecount")?;
    let size = usize::try_from(args.whole("linecount")?.unwrap_or(0)).unwrap_or(0);
    if size == 0 {
        return Err(failed("`batch` needs a number above zero"));
    }
    let mut all = Vec::new();
    for part in items(args.need("value")?)?.chunks(size) {
        let mut part = part.to_vec();
        if let Some(fill) = args.some("fill_with") {
            part.resize(size, fill.clone());
        }
        all.push(list(part)?);
    }
    list(all)
}

fn slice(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "slices", "fill_with"])?;
    args.need("slices")?;
    let count = usize::try_from(args.whole("slices")?.unwrap_or(0)).unwrap_or(0);
    if count == 0 {
        return Err(failed("`slice` needs a number above zero"));
    }
    let items = items(args.need("value")?)?;
    let (size, longer) = (items.len() / count, items.len() % count);
    let mut rest = items.into_iter();
    let mut all = Vec::new();
    for number in 0..count {
        let is_longer = number < longer;
        let mut part: Vec<Value> = rest.by_ref().take(size + usize::from(is_longer)).collect();
        if let (Some(fill), false) = (args.some("fill_with"), is_longer) {
            part.push(fill.clone());
        }
        all.push(list(part)?);
    }
    list(all)
}

fn center(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "width"])?;
    let text = wanted(args.need("value")?)?;
    let width = usize::try_from(args.whole("width")?.unwrap_or(80)).unwrap_or(0);
    let mut writer = String::new();
    centered(&mut writer, &text, width, ' ')?;
    Ok(writer.into())
}

fn length(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value"])?;
    let value = args.need("value")?;
    if let Some(text) = text::plain(value) {
        return Ok(text.chars().count().into());
    }
    let length = value.len().filter(|_| date::of(value).is_none());
    let wrong = || failed(format!("this has no length: {}", super::kind(value)));
    Ok(length.ok_or_else(wrong)?.into())
}

/// A value that nobody knows.
pub(super) fn is_absent(value: &Value) -> bool {
    value.is_undefined() || placeholder::is_nothing(value)
}

fn default(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "default_value", "boolean"])?;
    let value = args.get("value").cloned().unwrap_or(Value::UNDEFINED);
    if is_absent(&value) || (args.flag("boolean") && !value.is_true()) {
        return Ok(args
            .get("default_value")
            .cloned()
            .unwrap_or_else(|| "".into()));
    }
    Ok(value)
}

fn datetime(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "format"])?;
    let date = date::wanted(args.need("value")?)?;
    let format = needed_text(args.need("format")?)?;
    strftime(date, format).map(Value::from)
}

fn localize_date(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "format", "locale"])?;
    let date = date::wanted(args.need("value")?)?;
    // The text of a day is midnight in UTC, and the day itself has no time.
    let date = match (args.need("value")?.as_str(), date) {
        (Some(_), Date::Day(day)) => Date::Moment(day.at(0, 0, 0, 0), Some(0)),
        _ => date,
    };
    let format = needed_text(args.need("format")?)?;
    let locale = needed_text(args.need("locale")?)?;
    let mut writer = String::new();
    localize::write(&mut writer, date, format, locale)?;
    Ok(writer.into())
}

fn get_cf_value(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["custom_fields", "name", "default"])?;
    let field = item(args.need("custom_fields")?, args.need("name")?)?;
    let value = match field.is_undefined() {
        true => ().into(),
        false => item(&field, &"value".into())?,
    };
    text::defined(&value)?;
    if value.is_none() {
        return Ok(args.get("default").cloned().unwrap_or_else(|| ().into()));
    }
    Ok(value)
}

fn escape(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value"])?;
    let text = wanted(args.need("value")?)?;
    let mut writer = String::new();
    for character in text.chars() {
        match character {
            '&' => writer.push_str("&amp;"),
            '<' => writer.push_str("&lt;"),
            '>' => writer.push_str("&gt;"),
            '\'' => writer.push_str("&#39;"),
            '"' => writer.push_str("&#34;"),
            _ => writer.push(character),
        }
    }
    Ok(writer.into())
}

fn filesizeformat(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "binary"])?;
    let size = to_float(args.need("value")?).ok_or_else(|| failed("this is no size"))?;
    let (base, units) = match args.flag("binary") {
        true => (
            1024.0,
            ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB", "ZiB", "YiB"],
        ),
        false => (1000.0, ["kB", "MB", "GB", "TB", "PB", "EB", "ZB", "YB"]),
    };
    if size == 1.0 {
        return Ok("1 Byte".into());
    }
    if size < base {
        return Ok(format!("{:.0} Bytes", size.trunc()).into());
    }
    let mut size = size / base;
    let mut unit = units[0];
    for next in &units[1..] {
        if size < base {
            break;
        }
        size /= base;
        unit = next;
    }
    Ok(format!("{size:.1} {unit}").into())
}

fn first(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value"])?;
    let items = items(args.need("value")?)?;
    Ok(items.into_iter().next().unwrap_or(Value::UNDEFINED))
}

fn last(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value"])?;
    let items = items(args.need("value")?)?;
    Ok(items.into_iter().next_back().unwrap_or(Value::UNDEFINED))
}

fn to_float(value: &Value) -> Option<f64> {
    match Number::of(value) {
        Some(number) => Some(number.float()),
        None => {
            let text = text::plain(value)?;
            number::parse_float(text)
        }
    }
}

fn float(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "default"])?;
    let number = to_float(args.need("value")?).map(Value::from);
    let other = || args.get("default").cloned().unwrap_or_else(|| 0.0.into());
    Ok(number.unwrap_or_else(other))
}

fn int(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "default", "base"])?;
    let value = args.need("value")?;
    let base = u32::try_from(args.whole("base")?.unwrap_or(10)).unwrap_or(1);
    let whole = match (Number::of(value), text::plain(value)) {
        (Some(Number::Whole(number)), _) => Some(number),
        (None, Some(text)) => number::parse_whole(text, base),
        _ => None,
    };
    let whole = match (whole, to_float(value)) {
        (None, Some(number)) if number.is_finite() => {
            #[expect(clippy::cast_possible_truncation, reason = "the size is checked first")]
            let whole = (number.abs() < 1e38).then_some(number.trunc() as i128);
            Some(whole.ok_or_else(number::too_large)?)
        }
        (whole, _) => whole,
    };
    match whole {
        Some(number) => Ok(Number::Whole(number).into()),
        None => Ok(args.get("default").cloned().unwrap_or_else(|| 0.into())),
    }
}

/// `format|format(value)` is `format % value`.
fn format(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let (places, names) = split(given);
    let [source, places @ ..] = places else {
        return Err(failed("`format` needs a text"));
    };
    let source = wanted(source)?;
    let values = match (places, names.is_empty()) {
        ([], false) => {
            let names = names.into_iter();
            Value::from_pairs(names.map(|(name, value)| (Value::from(name), value)))
        }
        (_, false) => {
            return Err(failed(
                "`format` takes values with or without names, not both",
            ));
        }
        (_, true) => tuple(places.to_vec())?,
    };
    let result = percent::format(&source, &values)?;
    Ok(placeholder::kept(&given[0], result.into()))
}

fn indent(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["s", "width", "first", "blank"])?;
    let text = needed_text(args.need("s")?)?;
    let empty = match args.some("width") {
        Some(width) if text::plain(width).is_some() => needed_text(width)?.into(),
        _ => {
            let width = usize::try_from(args.whole("width")?.unwrap_or(4)).unwrap_or(0);
            let mut spaces = String::new();
            text::fill(&mut spaces, ' ', width)?;
            Cow::Owned(spaces)
        }
    };
    let mut writer = String::new();
    let text = text.to_string() + "\n";
    for (number, line) in lines(&text, false).enumerate() {
        let is_first = number == 0;
        if !is_first {
            writer.push('\n');
        }
        let is_wanted = !line.is_empty() || args.flag("blank");
        if (is_first && args.flag("first")) || (!is_first && is_wanted) {
            writer.push_str(&empty);
        }
        writer.push_str(line);
    }
    Ok(writer.into())
}

/// Reads a value such as `name` or `value.0` from other values.
struct Getter {
    paths: Vec<Vec<Value>>,
    other: Option<Value>,
}

impl Getter {
    /// Several names with commas between them are possible in `sort`.
    fn new(names: Option<&Value>, other: Option<&Value>, many: bool) -> Result<Self, Error> {
        let part = |part: &str| match part.parse::<u32>() {
            Ok(number) => Value::from(number),
            Err(_) => part.into(),
        };
        let path = |path: &str| path.split('.').map(part).collect::<Vec<_>>();
        let paths = match names {
            None => vec![Vec::new()],
            Some(names) => match text::plain(names) {
                Some(names) if many => names.split(',').map(path).collect(),
                Some(name) => vec![path(name)],
                None => vec![vec![names.clone()]],
            },
        };
        let other = other.cloned();
        Ok(Self { paths, other })
    }

    fn one(&self, path: &[Value], value: &Value) -> Result<Value, Error> {
        let mut value = value.clone();
        for part in path {
            value = item(&value, part)?;
            if value.is_undefined() {
                return Ok(self.other.clone().unwrap_or(value));
            }
        }
        Ok(value)
    }

    fn get(&self, value: &Value) -> Result<Value, Error> {
        self.one(&self.paths[0], value)
    }

    /// The value to sort by. Texts have small letters in it, unless the case
    /// counts.
    fn keys(&self, value: &Value, has_case: bool) -> Result<Vec<Value>, Error> {
        let key = |path: &Vec<Value>| {
            let value = self.one(path, value)?;
            match text::plain(&value) {
                Some(text) if !has_case => Ok(lower(text).into()),
                _ => Ok(value),
            }
        };
        self.paths.iter().map(key).collect()
    }
}

/// A merge sort, because a comparison can fail.
fn sorted<T: Clone>(
    mut items: Vec<T>,
    mut is_before: impl FnMut(&T, &T) -> Result<bool, Error>,
) -> Result<Vec<T>, Error> {
    let mut size = 1;
    while size < items.len() {
        let mut merged = Vec::with_capacity(items.len());
        for part in items.chunks(2 * size) {
            let (mut left, mut right) = part.split_at(size.min(part.len()));
            while let ([one, left_rest @ ..], [other, right_rest @ ..]) = (left, right) {
                // The left one stays first if both are the same.
                if is_before(other, one)? {
                    merged.push(other.clone());
                    right = right_rest;
                } else {
                    merged.push(one.clone());
                    left = left_rest;
                }
            }
            merged.extend_from_slice(left);
            merged.extend_from_slice(right);
        }
        items = merged;
        size *= 2;
    }
    Ok(items)
}

fn compare_keys(one: &[Value], other: &[Value]) -> Result<Ordering, Error> {
    for (one, other) in one.iter().zip(other) {
        match compare(one, other)? {
            Some(Ordering::Equal) | None => {}
            Some(order) => return Ok(order),
        }
    }
    Ok(Ordering::Equal)
}

type Keyed = (Vec<Value>, Value);

fn sorted_by(
    all: Vec<Value>,
    getter: &Getter,
    has_case: bool,
    is_reversed: bool,
) -> Result<Vec<Keyed>, Error> {
    let keyed = all.into_iter().map(|value| {
        let keys = getter.keys(&value, has_case)?;
        Ok((keys, value))
    });
    let keyed = keyed.collect::<Result<Vec<Keyed>, Error>>()?;
    let wanted = if is_reversed {
        Ordering::Greater
    } else {
        Ordering::Less
    };
    sorted(keyed, |one, other| {
        Ok(compare_keys(&one.0, &other.0)? == wanted)
    })
}

/// The values in the order of `<`, as the method `sort` of a list gives them.
pub(super) fn in_order(all: Vec<Value>, is_reversed: bool) -> Result<Vec<Value>, Error> {
    let getter = Getter::new(None, None, true)?;
    let all = sorted_by(all, &getter, true, is_reversed)?;
    Ok(all.into_iter().map(|(_, value)| value).collect())
}

fn sort(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "reverse", "case_sensitive", "attribute"])?;
    let getter = Getter::new(args.some("attribute"), None, true)?;
    let all = items(args.need("value")?)?;
    let has_case = args.flag("case_sensitive");
    let all = sorted_by(all, &getter, has_case, args.flag("reverse"))?;
    list(all.into_iter().map(|(_, value)| value).collect())
}

fn dictsort(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "case_sensitive", "by", "reverse"])?;
    let place = match args.text("by")? {
        None | Some("key") => 0,
        Some("value") => 1,
        Some(_) => return Err(failed("`dictsort` can sort by `key` or `value`")),
    };
    let getter = Getter::new(Some(&place.into()), None, false)?;
    let mut all = Vec::new();
    for (key, value) in pairs(args.need("value")?)? {
        all.push(tuple(vec![key, value])?);
    }
    let has_case = args.flag("case_sensitive");
    let all = sorted_by(all, &getter, has_case, args.flag("reverse"))?;
    list(all.into_iter().map(|(_, value)| value).collect())
}

fn groupby(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "attribute", "default", "case_sensitive"])?;
    let getter = Getter::new(Some(args.need("attribute")?), args.get("default"), false)?;
    let all = items(args.need("value")?)?;
    let all = sorted_by(all, &getter, args.flag("case_sensitive"), false)?;
    let mut groups: Vec<(Vec<Value>, Vec<Value>)> = Vec::new();
    for (keys, value) in all {
        match groups.last_mut() {
            Some((last, group)) if are_same(&last[0], &keys[0])? => group.push(value),
            _ => groups.push((keys, vec![value])),
        }
    }
    let group = |(_, group): (_, Vec<Value>)| {
        let grouper = getter.get(&group[0])?;
        let list = list(group)?;
        Ok(Value::from_object(Group { grouper, list }))
    };
    let groups = groups
        .into_iter()
        .map(group)
        .collect::<Result<_, Error>>()?;
    list(groups)
}

fn unique(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "case_sensitive", "attribute"])?;
    let getter = Getter::new(args.some("attribute"), None, false)?;
    let mut seen: Vec<Value> = Vec::new();
    let mut all = Vec::new();
    'values: for value in items(args.need("value")?)? {
        let mut keys = getter.keys(&value, args.flag("case_sensitive"))?;
        // Python looks for it in a set, which cannot have a list inside.
        key(&keys[0])?;
        for other in &seen {
            if are_same(other, &keys[0])? {
                continue 'values;
            }
        }
        seen.append(&mut keys);
        all.push(value);
    }
    list(all)
}

fn extreme(given: &[Value], wanted: Ordering) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "case_sensitive", "attribute"])?;
    let getter = Getter::new(args.some("attribute"), None, false)?;
    let mut best: Option<Keyed> = None;
    for value in items(args.need("value")?)? {
        let keys = getter.keys(&value, args.flag("case_sensitive"))?;
        let is_better = match &best {
            Some((best, _)) => compare_keys(&keys, best)? == wanted,
            None => true,
        };
        if is_better {
            best = Some((keys, value));
        }
    }
    Ok(best.map_or(Value::UNDEFINED, |(_, value)| value))
}

fn join(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "d", "attribute"])?;
    let getter = Getter::new(args.some("attribute"), None, false)?;
    let separator = match args.get("d") {
        Some(separator) => wanted(separator)?,
        None => "".into(),
    };
    let mut writer = String::new();
    for (number, value) in items(args.need("value")?)?.iter().enumerate() {
        if number > 0 {
            writer.push_str(&separator);
        }
        writer.push_str(&text::of(&getter.get(value)?)?);
    }
    Ok(writer.into())
}

/// The filters that go through a list take nothing and zero as an empty one.
fn items_or_none(value: &Value) -> Result<Vec<Value>, Error> {
    text::defined(value)?;
    match value.is_true() {
        true => items(value),
        false => Ok(Vec::new()),
    }
}

fn map(state: &mut State, given: &[Value]) -> Result<Value, Error> {
    let (places, names) = split(given);
    let [value, rest @ ..] = places else {
        return Err(failed("`map` needs a list"));
    };
    let all = items_or_none(value)?;
    let mut results = Vec::new();
    if let ([], [(name, _), ..]) = (rest, &names[..])
        && name == "attribute"
    {
        let named = &given[1..];
        let args = Args::bind(named, &["attribute", "default"])?;
        let getter = Getter::new(args.get("attribute"), args.get("default"), false)?;
        for value in &all {
            results.push(getter.get(value)?);
        }
        return list(results);
    }
    let [name, ..] = rest else {
        return Err(failed("`map` needs the name of a filter"));
    };
    let name = needed_text(name)?;
    let more = &given[2..];
    for value in all {
        let mut given = vec![value];
        given.extend_from_slice(more);
        results.push(state.apply_filter(name, &given)?);
    }
    list(results)
}

/// `select`, `reject`, and the same by an attribute.
fn select(
    state: &mut State,
    given: &[Value],
    by_attribute: bool,
    is_wanted: bool,
) -> Result<Value, Error> {
    let [value, rest @ ..] = given else {
        return Err(failed("a list is missing"));
    };
    let (getter, rest) = match (by_attribute, rest) {
        (true, [attribute, rest @ ..]) => (Getter::new(Some(attribute), None, false)?, rest),
        (true, []) => return Err(failed("the name of an attribute is missing")),
        (false, _) => (Getter::new(None, None, false)?, rest),
    };
    let mut results = Vec::new();
    for value in items_or_none(value)? {
        let tested = getter.get(&value)?;
        let is_right = match rest {
            [] => {
                text::defined(&tested)?;
                tested.is_true()
            }
            [test, more @ ..] => {
                let mut given = vec![tested];
                given.extend_from_slice(more);
                state.perform_test(needed_text(test)?, &given)?
            }
        };
        if is_right == is_wanted {
            results.push(value);
        }
    }
    list(results)
}

fn replace(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["s", "old", "new", "count"])?;
    let text = wanted(args.need("s")?)?;
    let (old, new) = (wanted(args.need("old")?)?, wanted(args.need("new")?)?);
    let most = args
        .whole("count")?
        .and_then(|count| usize::try_from(count).ok());
    Ok(replaced(&text, &old, &new, most).into())
}

fn reverse(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value"])?;
    let value = args.need("value")?;
    if let Some(text) = text::plain(value) {
        return Ok(text.chars().rev().collect::<String>().into());
    }
    let mut items = items(value)?;
    items.reverse();
    list(items)
}

fn round(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "precision", "method"])?;
    let number = Number::of(args.need("value")?).ok_or_else(|| failed("`round` needs a number"))?;
    let places = args.whole("precision")?.unwrap_or(0);
    let change = match args.text("method")? {
        None | Some("common") => {
            return Ok(match number {
                Number::Whole(_) if places >= 0 => number.into(),
                Number::Whole(whole) => {
                    let places = u32::try_from(places.unsigned_abs()).ok();
                    let power = places.and_then(|places| 10_i128.checked_pow(places));
                    let rounded = power.map_or(Some(0), |power| {
                        let (count, rest) = (whole.div_euclid(power), whole.rem_euclid(power));
                        let is_up = match rest.cmp(&(power - rest)) {
                            Ordering::Less => false,
                            Ordering::Equal => count % 2 != 0,
                            Ordering::Greater => true,
                        };
                        (count + i128::from(is_up)).checked_mul(power)
                    });
                    Number::Whole(rounded.ok_or_else(number::too_large)?).into()
                }
                Number::Float(number) => number::rounded(number, places).into(),
            });
        }
        Some("ceil") => f64::ceil,
        Some("floor") => f64::floor,
        Some(_) => return Err(failed("`round` knows `common`, `ceil` and `floor`")),
    };
    let power = 10_f64.powi(i32::try_from(places).unwrap_or(i32::MAX));
    let rounded = change(number.float() * power) / power;
    match rounded.is_finite() {
        true => Ok(rounded.into()),
        false => Err(number::too_large()),
    }
}

fn sum(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "attribute", "start"])?;
    let getter = Getter::new(args.some("attribute"), None, false)?;
    let mut total = args.get("start").cloned().unwrap_or_else(|| 0.into());
    if text::plain(&total).is_some() {
        return Err(failed("`sum` does not work with texts"));
    }
    for value in items(args.need("value")?)? {
        total = super::operators::plus(&total, &getter.get(&value)?)?;
    }
    Ok(total)
}

fn title(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    let is_gap = |c: char| is_space(c) || "-({[<".contains(c);
    while let Some(first) = rest.chars().next() {
        let end = match is_gap(first) {
            true => rest.find(|c| !is_gap(c)),
            false => rest.find(is_gap),
        };
        let (word, after) = rest.split_at(end.unwrap_or(rest.len()));
        result.extend(first.to_uppercase());
        result.push_str(&lower(&word[first.len_utf8()..]));
        rest = after;
    }
    result
}

fn trim(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "chars"])?;
    let text = wanted(args.need("value")?)?;
    Ok(text.trim_matches(is_waste(args.text("chars")?)).into())
}

fn truncate(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["s", "length", "killwords", "end", "leeway"])?;
    let text = needed_text(args.need("s")?)?;
    let end = args.text("end")?.unwrap_or("...");
    let size = |name: &str, other: usize| -> Result<usize, Error> {
        let wrong = || failed(format!("`{name}` cannot be below zero"));
        let size = args.whole(name)?.map(usize::try_from).transpose();
        Ok(size.map_err(|_| wrong())?.unwrap_or(other))
    };
    let (length, leeway) = (size("length", 255)?, size("leeway", 5)?);
    let kept = length.checked_sub(end.chars().count());
    let kept = kept.ok_or_else(|| failed("`truncate` needs a length for its end"))?;
    if text.chars().count() <= length.saturating_add(leeway) {
        return Ok(placeholder::kept(args.need("s")?, text.into()));
    }
    let mut start: String = text.chars().take(kept).collect();
    if let (false, Some(place)) = (args.flag("killwords"), start.rfind(' ')) {
        start.truncate(place);
    }
    Ok((start + end).into())
}

fn without_tags(text: &str) -> String {
    let without = |text: &str, open: &str, close: &str| {
        let mut result = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once(open) {
            let Some((_, after)) = after.split_once(close) else {
                break;
            };
            result.push_str(before);
            rest = after;
        }
        result + rest
    };
    let text = without(&without(text, "<!--", "-->"), "<", ">");
    let words: Vec<_> = text
        .split(is_space)
        .filter(|word| !word.is_empty())
        .collect();
    without_entities(&words.join(" "))
}

/// Turns `&amp;` and its like into characters. Only the usual names are known.
fn without_entities(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.bytes().take(12).position(|byte| byte == b';');
        let name = end.map(|end| &rest[1..end]);
        let character = name.and_then(|name| match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => {
                let code = name.strip_prefix('#')?;
                let code = match code.strip_prefix(['x', 'X']) {
                    Some(code) => u32::from_str_radix(code, 16).ok()?,
                    None => code.parse().ok()?,
                };
                char::from_u32(code)
            }
        });
        let length = match (character, name) {
            (Some(character), Some(name)) => {
                result.push(character);
                name.len() + 2
            }
            _ => {
                result.push('&');
                1
            }
        };
        rest = &rest[length..];
    }
    result + rest
}

/// A text for an address: letters, digits, `_`, and `-` between the words. The
/// letters are those of ASCII, or of all languages.
fn slugify(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "allow_unicode"])?;
    let text = wanted(args.need("value")?)?;
    let text: String = match args.flag("allow_unicode") {
        true => text.nfkc().collect(),
        false => text.nfkd().filter(char::is_ascii).collect(),
    };
    let mut result = String::new();
    for character in lower(&text).chars() {
        if character == '_' || is_alphanumeric(character) {
            result.push(character);
        } else if (character == '-' || is_space(character)) && !result.ends_with('-') {
            result.push('-');
        }
    }
    Ok(result.trim_matches(['-', '_']).into())
}

fn tojson(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value", "indent"])?;
    let indent = args
        .whole("indent")?
        .map(|indent| usize::try_from(indent).unwrap_or(0));
    let mut writer = String::new();
    write_json(&mut writer, args.need("value")?, indent, 1)?;
    Ok(writer.into())
}

fn write_json(
    writer: &mut String,
    value: &Value,
    indent: Option<usize>,
    depth: usize,
) -> Result<(), Error> {
    if value.is_none() {
        writer.push_str("null");
        return Ok(());
    }
    if let Some(text) = text::plain(value) {
        write_json_text(writer, text);
        return Ok(());
    }
    if value.kind() == ValueKind::Bool {
        writer.push_str(if value.is_true() { "true" } else { "false" });
        return Ok(());
    }
    if Number::of(value).is_some() {
        writer.push_str(&number::text(value)?);
        return Ok(());
    }
    let is_map = value.kind() == ValueKind::Map;
    let is_other = date::of(value).is_some() || record::of(value).is_some();
    if is_other || (!is_map && value.kind() != ValueKind::Seq) {
        text::defined(value)?;
        return Err(failed("this value has no form in JSON"));
    }
    let line = |writer: &mut String, depth: usize| match indent {
        Some(indent) => {
            writer.push('\n');
            text::fill(writer, ' ', indent.saturating_mul(depth))
        }
        None => Ok(()),
    };
    writer.push_str(if is_map { "{" } else { "[" });
    let mut keys = Vec::new();
    for key in value.try_iter()? {
        keys.push(key);
    }
    if is_map {
        keys = sorted(keys, |one, other| {
            Ok(compare(one, other)? == Some(Ordering::Less))
        })?;
    }
    let is_empty = keys.is_empty();
    for (number, key) in keys.into_iter().enumerate() {
        if number > 0 {
            writer.push_str(if indent.is_some() { "," } else { ", " });
        }
        line(writer, depth)?;
        match is_map {
            true => {
                match text::plain(&key) {
                    Some(key) => write_json_text(writer, key),
                    None => {
                        writer.push('"');
                        write_json(writer, &key, None, 0)?;
                        writer.push('"');
                    }
                }
                writer.push_str(": ");
                write_json(writer, &value.get_item(&key)?, indent, depth + 1)?;
            }
            false => write_json(writer, &key, indent, depth + 1)?,
        }
    }
    if !is_empty {
        line(writer, depth - 1)?;
    }
    writer.push_str(if is_map { "}" } else { "]" });
    Ok(())
}

fn write_json_text(writer: &mut String, text: &str) {
    writer.push('"');
    let mut small = String::new();
    for character in text.chars() {
        small.clear();
        match character {
            placeholder::MARK => {}
            '"' => small.push_str("\\\""),
            '\\' => small.push_str("\\\\"),
            '\n' => small.push_str("\\n"),
            '\r' => small.push_str("\\r"),
            '\t' => small.push_str("\\t"),
            '\u{8}' => small.push_str("\\b"),
            '\u{c}' => small.push_str("\\f"),
            ' '..='~' if !"<>&'".contains(character) => small.push(character),
            _ => {
                for unit in character.encode_utf16(&mut [0; 2]) {
                    // Writing into a text cannot fail.
                    let _ = write!(small, "\\u{unit:04x}");
                }
            }
        }
        writer.push_str(&small);
    }
    writer.push('"');
}

fn quoted(writer: &mut String, text: &str, is_query: bool) {
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => {
                writer.push(char::from(byte));
            }
            b'/' if !is_query => writer.push('/'),
            b' ' if is_query => writer.push('+'),
            _ => writer.push_str(&format!("%{byte:02X}")),
        }
    }
}

fn urlencode(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let args = Args::bind(given, &["value"])?;
    let value = args.need("value")?;
    let mut writer = String::new();
    let pairs = match value.kind() {
        ValueKind::Map => pairs(value)?,
        ValueKind::Seq => {
            let mut all = Vec::new();
            for pair in items(value)? {
                match &items(&pair)?[..] {
                    [name, value] => all.push((name.clone(), value.clone())),
                    _ => return Err(failed("`urlencode` needs a text or pairs")),
                }
            }
            all
        }
        _ => {
            quoted(&mut writer, &text::of(value)?, false);
            return Ok(writer.into());
        }
    };
    for (number, (name, value)) in pairs.iter().enumerate() {
        if number > 0 {
            writer.push('&');
        }
        quoted(&mut writer, &text::of(name)?, true);
        writer.push('=');
        quoted(&mut writer, &text::of(value)?, true);
    }
    Ok(writer.into())
}

fn wordwrap(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let names = &[
        "s",
        "width",
        "break_long_words",
        "wrapstring",
        "break_on_hyphens",
    ];
    let args = Args::bind(given, names)?;
    let text = needed_text(args.need("s")?)?;
    let width = usize::try_from(args.whole("width")?.unwrap_or(79)).unwrap_or(0);
    if width == 0 {
        return Err(failed("`wordwrap` needs a width above zero"));
    }
    let is_on = |name: &str| args.get(name).is_none_or(Value::is_true);
    let (breaks_words, breaks_hyphens) = (is_on("break_long_words"), is_on("break_on_hyphens"));
    let end = args.text("wrapstring")?.unwrap_or("\n");
    let mut writer = String::new();
    for (number, line) in lines(text, false).enumerate() {
        if number > 0 {
            writer.push_str(end);
        }
        let mut words = words(line, breaks_hyphens);
        words.reverse();
        let mut is_first = true;
        while !words.is_empty() {
            let wrapped = next_line(&mut words, width, is_first, breaks_words, breaks_hyphens);
            if wrapped.is_empty() {
                continue;
            }
            if !is_first {
                writer.push_str(end);
            }
            is_first = false;
            writer.push_str(&wrapped);
        }
    }
    Ok(writer.into())
}

/// Takes the words of one line from the end of the list.
fn next_line(
    words: &mut Vec<&str>,
    width: usize,
    is_first: bool,
    breaks_words: bool,
    breaks_hyphens: bool,
) -> String {
    let mut line = String::new();
    let mut size = 0;
    if !is_first {
        words.pop_if(|word| word.trim().is_empty());
    }
    // A word can be the whole text, so nothing here looks at all of it.
    let fits = |word: &str, width: usize| word.chars().nth(width).is_none();
    while let Some(word) = words.pop_if(|word| fits(word, width - size)) {
        size += word.chars().count();
        line.push_str(word);
    }
    if let Some(word) = words.pop_if(|word| !fits(word, width)) {
        if breaks_words {
            let mut end = word
                .char_indices()
                .nth(width - size)
                .map_or(word.len(), |(end, _)| end);
            let hyphen = word[..end].rfind('-').filter(|_| breaks_hyphens);
            if let Some(hyphen) =
                hyphen.filter(|hyphen| !word[..*hyphen].trim_matches('-').is_empty())
            {
                end = hyphen + 1;
            }
            line.push_str(&word[..end]);
            words.push(&word[end..]);
        } else if line.is_empty() {
            line.push_str(word);
        } else {
            words.push(word);
        }
    }
    line.trim_end().to_owned()
}

/// Spaces and words in turn. A word also ends behind a hyphen.
fn words(line: &str, with_hyphens: bool) -> Vec<&str> {
    // Only these are spaces here: a line does not break at a fixed space.
    let is_gap = |c: char| matches!(c, ' ' | '\t');
    let mut words = Vec::new();
    let mut rest = line;
    while let Some(first) = rest.chars().next() {
        let end = match is_gap(first) {
            true => rest.find(|c| !is_gap(c)),
            false => rest.find(is_gap),
        };
        let (word, after) = rest.split_at(end.unwrap_or(rest.len()));
        rest = after;
        let mut start = 0;
        if with_hyphens {
            for (place, _) in word.match_indices('-') {
                if is_divided(&word[start..place], &word[place + 1..]) {
                    words.push(&word[start..=place]);
                    start = place + 1;
                }
            }
        }
        if start < word.len() {
            words.push(&word[start..]);
        }
    }
    words
}

/// The hyphen of `well-known` divides a word, and those of `a-b` and `1-2` do
/// not.
fn is_divided(before: &str, after: &str) -> bool {
    let is_word = |c: &char| *c == '_' || is_alphanumeric(*c);
    let is_letter = |c: char| c == '_' || is_alpha(c);
    let mut before = before.chars().rev();
    let mut after = after.chars().take_while(is_word);
    before.next().is_some_and(is_letter)
        && before.next().is_some_and(|c| is_word(&c))
        && after.next().is_some()
        && after.any(is_letter)
}
