//! What comes behind `is`.

use minijinja::value::ValueKind;
use minijinja::{Environment, Error, Value};

use super::args::Args;
use super::filters::{self, is_absent};
use super::methods::{is_lower, is_upper};
use super::number::Number;
use super::operators::{are_same, contains};
use super::{Function, date, failed, placeholder, record, text};

const ALL: &[(&str, Function)] = &[
    ("boolean", |_, given| {
        kind(given, |value| value.kind() == ValueKind::Bool)
    }),
    ("callable", |_, given| kind(given, is_callable)),
    ("defined", |_, given| kind(given, |value| !is_absent(value))),
    ("divisibleby", |_, given| {
        let args = Args::bind(given, &["value", "num"])?;
        let rest = super::operators::rest(args.need("value")?, args.need("num")?)?;
        Ok((!rest.is_true()).into())
    }),
    ("escaped", |_, given| kind(given, |_| false)),
    ("even", |_, given| rest(given, 0)),
    ("false", |_, given| {
        kind(given, |value| is_bool(value, false))
    }),
    ("filter", |_, given| {
        let args = Args::bind(given, &["value"])?;
        let name = args.need("value")?.as_str();
        Ok(filters::ALL
            .iter()
            .any(|(known, _)| Some(*known) == name)
            .into())
    }),
    ("float", |_, given| {
        kind(given, |value| {
            matches!(Number::of(value), Some(Number::Float(_)))
        })
    }),
    ("in", |_, given| {
        let args = Args::bind(given, &["value", "seq"])?;
        let value = args.get("value").unwrap_or(&Value::UNDEFINED);
        contains(args.need("seq")?, value).map(Value::from)
    }),
    ("integer", |_, given| {
        kind(given, |value| {
            value.kind() == ValueKind::Number && value.is_integer()
        })
    }),
    ("iterable", |_, given| {
        kind(given, |value| {
            is_list(value) || value.kind() == ValueKind::Map
        })
    }),
    ("lower", |_, given| word(given, is_lower)),
    ("mapping", |_, given| {
        kind(given, |value| value.kind() == ValueKind::Map)
    }),
    ("none", |_, given| kind(given, Value::is_none)),
    ("number", |_, given| {
        kind(given, |value| Number::of(value).is_some())
    }),
    ("odd", |_, given| rest(given, 1)),
    ("sameas", |_, given| {
        // Values have no place in the memory that a template could see.
        let args = Args::bind(given, &["value", "other"])?;
        let (one, other) = (args.need("value")?, args.need("other")?);
        Ok((one.kind() == other.kind() && are_same(one, other)?).into())
    }),
    ("sequence", |_, given| {
        kind(given, |value| {
            is_list(value) || value.kind() == ValueKind::Map
        })
    }),
    ("string", |_, given| {
        kind(given, |value| text::plain(value).is_some())
    }),
    ("test", |_, given| {
        let args = Args::bind(given, &["value"])?;
        let name = args.need("value")?.as_str();
        let is_known = |name: &str| {
            let mut words = COMPARISONS.iter().flat_map(|(names, _)| names.iter());
            ALL.iter().any(|(known, _)| *known == name) || words.any(|known| *known == name)
        };
        Ok(name.is_some_and(is_known).into())
    }),
    ("true", |_, given| kind(given, |value| is_bool(value, true))),
    ("undefined", |_, given| kind(given, is_absent)),
    ("upper", |_, given| word(given, is_upper)),
];

/// The names for the operators.
const COMPARISONS: &[(&[&str], &str)] = &[
    (&["eq", "==", "equalto"], "=eq"),
    (&["ne", "!="], "=ne"),
    (&["lt", "<", "lessthan"], "=lt"),
    (&["le", "<="], "=le"),
    (&["gt", ">", "greaterthan"], "=gt"),
    (&["ge", ">="], "=ge"),
];

pub(super) fn add(engine: &mut Environment) {
    for (name, function) in ALL {
        engine.add_test(*name, super::plain(*function));
    }
    for (names, operator) in COMPARISONS {
        for name in *names {
            engine.add_test(*name, super::plain(super::operators::function(operator)));
        }
    }
}

fn kind(given: &[Value], is_right: impl Fn(&Value) -> bool) -> Result<Value, Error> {
    match given {
        [value] => Ok(is_right(value).into()),
        _ => Err(failed("this test takes no arguments")),
    }
}

fn is_bool(value: &Value, wanted: bool) -> bool {
    value.kind() == ValueKind::Bool && value.is_true() == wanted
}

/// A date and a record have an inside, but nobody can go through it.
fn is_list(value: &Value) -> bool {
    let is_single = date::of(value).is_some() || record::of(value).is_some();
    let kind = value.kind();
    let is_list = matches!(kind, ValueKind::Seq | ValueKind::Iterable);
    text::plain(value).is_some() || (is_list && !is_single)
}

fn is_callable(value: &Value) -> bool {
    let name = value.as_object().map_or("", |object| object.type_name());
    let names = ["Macro", "Joiner", "Function"];
    names.iter().any(|end| name.contains(end)) && !placeholder::is_missing(value)
}

fn rest(given: &[Value], wanted: i128) -> Result<Value, Error> {
    let args = Args::bind(given, &["value"])?;
    match Number::of(args.need("value")?) {
        Some(Number::Whole(number)) => Ok((number.rem_euclid(2) == wanted).into()),
        #[expect(clippy::cast_precision_loss, reason = "it is 0 or 1")]
        Some(Number::Float(number)) => Ok((number.rem_euclid(2.0) == wanted as f64).into()),
        None => Err(failed("this test needs a number")),
    }
}

fn word(given: &[Value], is_right: fn(&str) -> bool) -> Result<Value, Error> {
    let args = Args::bind(given, &["value"])?;
    Ok(is_right(&super::methods::wanted(args.need("value")?)?).into())
}
