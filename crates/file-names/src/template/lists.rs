//! Lists and maps with a content that a template can change, for example with
//! `names.append('x')`. Two variables can have the same list, as in Python.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use minijinja::value::{DynObject, Enumerator, Object, ObjectRepr};
use minijinja::{Error, Value};

use super::args::{Args, split};
use super::budget::Walk;
use super::date::tuple;
use super::methods::pairs;
use super::operators::{are_same, entry, items, key};
use super::{failed, filters, globals};

#[derive(Debug, Default)]
pub(crate) struct List(Mutex<Vec<Value>>);

/// The map inside is replaced as a whole at each change.
#[derive(Debug)]
pub(crate) struct Map(Mutex<Value>);

fn open<T>(content: &Mutex<T>) -> MutexGuard<'_, T> {
    content.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FromIterator<Value> for List {
    fn from_iter<T: IntoIterator<Item = Value>>(items: T) -> Self {
        Self(Mutex::new(items.into_iter().collect()))
    }
}

impl From<List> for Value {
    fn from(list: List) -> Self {
        Self::from_object(list)
    }
}

impl<K: Into<Value>> FromIterator<(K, Value)> for Map {
    fn from_iter<T: IntoIterator<Item = (K, Value)>>(pairs: T) -> Self {
        let pairs = pairs.into_iter().map(|(key, value)| (key.into(), value));
        Self(Mutex::new(Value::from_pairs(pairs)))
    }
}

impl From<Map> for Value {
    fn from(map: Map) -> Self {
        Self::from_object(map)
    }
}

/// Goes through a list. A loop sees what is new at the end of its list.
struct Items {
    list: Arc<List>,
    place: usize,
}

impl Iterator for Items {
    type Item = Value;

    fn next(&mut self) -> Option<Value> {
        let value = open(&self.list.0).get(self.place).cloned()?;
        self.place += 1;
        Some(value)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let rest = open(&self.list.0).len().saturating_sub(self.place);
        (rest, Some(rest))
    }
}

impl Object for List {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Seq
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        open(&self.0).get(key.as_usize()?).cloned()
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::Iter(Box::new(Items {
            list: Arc::clone(self),
            place: 0,
        }))
    }

    fn enumerator_len(self: &Arc<Self>) -> Option<usize> {
        Some(open(&self.0).len())
    }
}

impl Map {
    fn content(&self) -> Value {
        open(&self.0).clone()
    }
}

impl Object for Map {
    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        entry(&self.content(), key)
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        match self.content().try_iter() {
            Ok(keys) => Enumerator::Iter(Box::new(keys)),
            Err(_) => Enumerator::Empty,
        }
    }

    fn enumerator_len(self: &Arc<Self>) -> Option<usize> {
        self.content().len()
    }
}

/// Checks a value before `holder` keeps it. A way through something that is
/// inside itself has no end. Nothing can hold a namespace or a loop, because the
/// library puts values into these unchecked.
pub(super) fn can_keep(holder: Option<&DynObject>, value: &Value) -> Result<(), Error> {
    look_inside(&mut Walk::default(), holder, value)
}

fn look_inside(walk: &mut Walk, holder: Option<&DynObject>, value: &Value) -> Result<(), Error> {
    let Some(object) = value.as_object() else {
        return Ok(());
    };
    let name = object.type_name();
    if name.ends_with("::Namespace") || name.ends_with("::Loop") {
        return Err(failed(
            "a namespace or a loop cannot be inside another value",
        ));
    }
    if holder.is_some_and(|holder| is_one(holder, object)) {
        return Err(failed("a list or a map cannot be inside itself"));
    }
    walk.enter()?;
    for value in globals::inside(value) {
        look_inside(walk, holder, value)?;
    }
    match object.repr() {
        ObjectRepr::Seq | ObjectRepr::Iterable => {
            for item in value.try_iter()? {
                look_inside(walk, holder, &item)?;
            }
        }
        // A key has nothing inside.
        ObjectRepr::Map => {
            for key in value.try_iter()? {
                look_inside(walk, holder, &value.get_item(&key)?)?;
            }
        }
        _ => {}
    }
    walk.leave();
    Ok(())
}

fn is_one(one: &DynObject, other: &DynObject) -> bool {
    let lists = one.downcast_ref::<List>().zip(other.downcast_ref());
    let maps = one.downcast_ref::<Map>().zip(other.downcast_ref());
    lists.is_some_and(|(one, other)| std::ptr::eq(one, other))
        || maps.is_some_and(|(one, other)| std::ptr::eq(one, other))
}

/// The arguments of a method that has no names for them.
fn places<const COUNT: usize>(given: &[Value]) -> Result<&[Value; COUNT], Error> {
    given
        .try_into()
        .ok()
        .filter(|given: &&[Value; COUNT]| !given.iter().any(Value::is_kwargs))
        .ok_or_else(|| failed("the call has too many or too few arguments"))
}

/// The place in a list of this length. A negative number counts from the end.
fn place(value: &Value, length: usize) -> Result<i64, Error> {
    let number = super::args::whole(value)?;
    let length = i64::try_from(length).unwrap_or(i64::MAX);
    Ok(if number < 0 {
        number.saturating_add(length)
    } else {
        number
    })
}

/// The methods that change a list. Nothing if it is not one of these.
pub(super) fn change_list(
    value: &Value,
    name: &str,
    given: &[Value],
) -> Result<Option<Value>, Error> {
    let Some(own) = value.downcast_object_ref::<List>() else {
        return Ok(None);
    };
    let fits = |new: &Value| can_keep(value.as_object(), new);
    match name {
        "append" => {
            let [new] = places(given)?;
            fits(new)?;
            open(&own.0).push(new.clone());
        }
        "extend" => {
            let [new] = places(given)?;
            let new = items(new)?;
            new.iter().try_for_each(fits)?;
            open(&own.0).extend(new);
        }
        "insert" => {
            let [at, new] = places(given)?;
            fits(new)?;
            let mut all = open(&own.0);
            let at = usize::try_from(place(at, all.len())?.max(0)).unwrap_or(usize::MAX);
            let at = at.min(all.len());
            all.insert(at, new.clone());
        }
        "pop" => {
            let last = [Value::from(-1)];
            let [at] = places(if given.is_empty() { &last } else { given })?;
            let mut all = open(&own.0);
            let at = usize::try_from(place(at, all.len())?).ok();
            let at = at.filter(|at| *at < all.len());
            let at = at.ok_or_else(|| failed("the list does not have this place"))?;
            return Ok(Some(all.remove(at)));
        }
        "remove" => {
            let [old] = places(given)?;
            let all = items(value)?;
            for (at, item) in all.iter().enumerate() {
                if are_same(item, old)? {
                    open(&own.0).remove(at);
                    return Ok(Some(().into()));
                }
            }
            return Err(failed("the list does not have this value"));
        }
        "clear" => {
            let [] = places(given)?;
            open(&own.0).clear();
        }
        "reverse" => {
            let [] = places(given)?;
            let mut all = open(&own.0);
            all.reverse();
        }
        "sort" => {
            if !split(given).0.is_empty() {
                return Err(failed("`sort` needs names for its arguments"));
            }
            let args = Args::bind(given, &["key", "reverse"])?;
            if args.some("key").is_some() {
                return Err(failed("`sort` cannot use a function"));
            }
            let all = items(value)?;
            *open(&own.0) = filters::in_order(all, args.flag("reverse"))?;
        }
        _ => return Ok(None),
    }
    Ok(Some(().into()))
}

/// The content of a map that the template has paid for.
fn content_of(pairs: Vec<(Value, Value)>) -> Result<Value, Error> {
    Ok(Value::from_pairs(pairs))
}

/// The methods that change a map. Nothing if it is not one of these.
pub(super) fn change_map(
    value: &Value,
    name: &str,
    given: &[Value],
) -> Result<Option<Value>, Error> {
    let Some(own) = value.downcast_object_ref::<Map>() else {
        return Ok(None);
    };
    let content = own.content();
    let without = |gone: &Value| -> Result<Value, Error> {
        let mut rest = pairs(&content)?;
        rest.retain(|(name, _)| name != gone);
        content_of(rest)
    };
    let (new, result) = match name {
        "pop" | "setdefault" => {
            let (wanted, other) = match given.len() {
                2 => {
                    let [wanted, other] = places(given)?;
                    (wanted, Some(other.clone()))
                }
                _ => {
                    let [wanted] = places(given)?;
                    (wanted, None)
                }
            };
            let wanted = key(wanted)?;
            match (name, entry(&content, &wanted)) {
                ("pop", Some(found)) => (without(&wanted)?, found),
                ("pop", None) => {
                    let other = other.ok_or_else(|| failed("the map does not have this name"));
                    return other.map(Some);
                }
                (_, Some(found)) => return Ok(Some(found)),
                (_, None) => {
                    let new = other.unwrap_or_else(|| ().into());
                    can_keep(value.as_object(), &new)?;
                    let mut all = pairs(&content)?;
                    all.push((wanted, new.clone()));
                    (content_of(all)?, new)
                }
            }
        }
        "popitem" => {
            let [] = places(given)?;
            let last = items(&content)?.pop();
            let last = last.ok_or_else(|| failed("the map is empty"))?;
            let pair = vec![last.clone(), content.get_item(&last)?];
            (without(&last)?, tuple(pair)?)
        }
        "clear" => {
            let [] = places(given)?;
            (content_of(Vec::new())?, ().into())
        }
        "update" => return Err(failed("a template cannot use `update`")),
        _ => return Ok(None),
    };
    *open(&own.0) = new;
    Ok(Some(result))
}
