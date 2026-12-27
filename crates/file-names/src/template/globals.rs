//! `range`, `dict`, `cycler`, `joiner` and `namespace`. The function `lipsum`
//! is left out: a name with a random text would be another one at each save.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use minijinja::value::{
    Enumerator, Kwargs, Object, ObjectRepr, ValueKind, ValueOrKwargs, from_args,
};
use minijinja::{Environment, Error, ErrorKind, State, Value};

use super::args::{split, whole};
use super::lists::{List, can_keep};
use super::methods::pairs;
use super::operators::{items, key, map_of};
use super::{Function, failed, plain};

const ALL: &[(&str, Function)] = &[
    ("range", range),
    ("dict", dict),
    ("namespace", namespace),
    ("cycler", cycler),
    ("joiner", joiner),
    ("=inner", |_, given| {
        can_keep(None, &given[0])?;
        Ok(given[0].clone())
    }),
];

pub(super) fn is_known(name: &str) -> bool {
    ALL.iter().any(|(known, _)| *known == name)
}

pub(super) fn add(engine: &mut Environment) {
    for (name, function) in ALL {
        engine.add_function(*name, plain(*function));
    }
}

fn range(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let numbers = given.iter().map(whole).collect::<Result<Vec<_>, _>>()?;
    let (start, stop, step) = match numbers[..] {
        [stop] => (0, stop, 1),
        [start, stop] => (start, stop, 1),
        [start, stop, step] => (start, stop, step),
        _ => return Err(failed("`range` needs one, two or three numbers")),
    };
    if step == 0 {
        return Err(failed("the step of `range` cannot be zero"));
    }
    let (first, last) = if step > 0 {
        (start, stop)
    } else {
        (stop, start)
    };
    let distance = i128::from(last) - i128::from(first);
    let step_size = i128::from(step.unsigned_abs());
    let count = (distance.max(0) + step_size - 1) / step_size;
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let next = |last: &i64| last.checked_add(step);
    let numbers = std::iter::successors(Some(start), next).take(count);
    Ok(numbers.map(Value::from).collect::<List>().into())
}

/// `dict(a=1)`, `dict(map)` and `dict([['a', 1]])`
fn dict(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let (places, names) = split(given);
    let mut all = match places {
        [] => Vec::new(),
        [map] if map.kind() == ValueKind::Map => pairs(map)?,
        [list] => {
            let mut all = Vec::new();
            for pair in items(list)? {
                match &items(&pair)?[..] {
                    [name, value] => all.push((key(name)?, value.clone())),
                    _ => return Err(failed("`dict` needs pairs")),
                }
            }
            all
        }
        _ => return Err(failed("`dict` needs one list or map")),
    };
    let named = names.into_iter();
    all.extend(named.map(|(name, value)| (name.into(), value)));
    map_of(all)
}

fn namespace(state: &mut State, given: &[Value]) -> Result<Value, Error> {
    let values = dict(state, given)?;
    for (_, value) in pairs(&values)? {
        can_keep(None, &value)?;
    }
    let (values,) = from_args::<(Option<ValueOrKwargs>,)>(std::slice::from_ref(&values))?;
    minijinja::functions::namespace(values)
}

/// The values that a cycler or a joiner keeps.
pub(super) fn inside(value: &Value) -> &[Value] {
    let cycler = value.downcast_object_ref::<Cycler>();
    let joiner = value.downcast_object_ref::<Joiner>();
    match (cycler, joiner) {
        (Some(cycler), _) => &cycler.items,
        (_, Some(joiner)) => std::slice::from_ref(&joiner.text),
        _ => &[],
    }
}

/// Gives its values in turn.
#[derive(Debug)]
struct Cycler {
    items: Vec<Value>,
    place: AtomicUsize,
}

fn cycler(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    if given.is_empty() || given.iter().any(Value::is_kwargs) {
        return Err(failed("`cycler` needs values"));
    }
    for value in given {
        can_keep(None, value)?;
    }
    Ok(Value::from_object(Cycler {
        items: given.to_vec(),
        place: AtomicUsize::new(0),
    }))
}

impl Cycler {
    fn current(&self) -> Value {
        self.items[self.place.load(Ordering::Relaxed)].clone()
    }
}

impl Object for Cycler {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::NonEnumerable
    }

    fn get_value(self: &Arc<Self>, name: &Value) -> Option<Value> {
        (name.as_str()? == "current").then(|| self.current())
    }

    fn call_method(
        self: &Arc<Self>,
        _: &mut State,
        name: &str,
        given: &[Value],
    ) -> Result<Value, Error> {
        from_args::<()>(given)?;
        match name {
            "next" => {
                let current = self.current();
                let next = (self.place.load(Ordering::Relaxed) + 1) % self.items.len();
                self.place.store(next, Ordering::Relaxed);
                Ok(current)
            }
            "reset" => {
                self.place.store(0, Ordering::Relaxed);
                Ok(().into())
            }
            _ => Err(ErrorKind::UnknownMethod.into()),
        }
    }
}

/// Gives nothing the first time, and then its text.
#[derive(Debug)]
struct Joiner {
    text: Value,
    is_used: AtomicBool,
}

fn joiner(_: &mut State, given: &[Value]) -> Result<Value, Error> {
    let (separator, names): (Option<Value>, Kwargs) = from_args(given)?;
    let named = names.get::<Option<Value>>("sep")?;
    names.assert_all_used()?;
    let separator = separator.or(named).unwrap_or_else(|| ", ".into());
    can_keep(None, &separator)?;
    Ok(Value::from_object(Joiner {
        text: separator,
        is_used: AtomicBool::new(false),
    }))
}

impl Object for Joiner {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::NonEnumerable
    }

    fn call(self: &Arc<Self>, _: &mut State, given: &[Value]) -> Result<Value, Error> {
        from_args::<()>(given)?;
        match self.is_used.swap(true, Ordering::Relaxed) {
            true => Ok(self.text.clone()),
            false => Ok("".into()),
        }
    }
}
