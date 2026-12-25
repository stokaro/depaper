//! Counts what a template uses up. The limit is for the whole template and not
//! for one call, and nothing comes back when a value is gone.
//!
//! The library counts one step for each instruction, and for each 64 bytes of
//! the texts and lists that a call gives back. Here is what it does not see: the
//! arguments of a call, which can be long although the result is short, and the
//! lists of Depaper.
//!
//! This is no exact measure. It has the same result on each computer, so a
//! template does not lose its name on a slow or busy one. What one call can use
//! up beyond it is the matter of the limits of the process, see
//! [`Runner`](crate::Runner).

use minijinja::{Error, ErrorKind, State, Value};

/// So many bytes are one step.
const PART: usize = 1024;

/// The most that one call makes out of nothing, in bytes. With this, a mistake
/// such as `'x' * 10000000000` has its own reason, and the process goes on.
const AT_ONCE: usize = 16 << 20;

/// How deep a list can have other lists inside, before it is no text anymore.
const DEPTH: usize = 100;

/// The most lists and maps on one way through a value.
const LISTS: usize = 100_000;

/// Refuses a size that is too large for one value.
pub(super) fn check(bytes: usize) -> Result<(), Error> {
    match bytes > AT_ONCE {
        true => Err(ErrorKind::OutOfFuel.into()),
        false => Ok(()),
    }
}

/// A way through a value that has others inside. The same list can be inside
/// another one many times, so a small value can have a way without an end.
#[derive(Default)]
pub(super) struct Walk {
    depth: usize,
    lists: usize,
}

impl Walk {
    /// Goes into a list or a map.
    pub fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        self.lists += 1;
        if self.depth > DEPTH {
            return Err(super::failed("a list has too many lists inside each other"));
        }
        match self.lists > LISTS {
            true => Err(ErrorKind::OutOfFuel.into()),
            false => Ok(()),
        }
    }

    pub fn leave(&mut self) {
        self.depth -= 1;
    }
}

pub(super) fn pay(state: &State, bytes: usize) -> Result<(), Error> {
    state.consume_fuel(u64::try_from(bytes / PART).unwrap_or(u64::MAX))
}

/// The bytes that a function goes through if it looks at all of a value, without
/// the values inside a list or a map.
pub(super) fn size(value: &Value) -> usize {
    if value.is_kwargs() {
        let names = value.try_iter().into_iter().flatten();
        let values = names.filter_map(|name| value.get_item(&name).ok());
        return values.map(|value| size(&value)).sum();
    }
    match value.as_bytes() {
        Some(bytes) => bytes.len(),
        None => value.len().unwrap_or(0).saturating_mul(size_of::<Value>()),
    }
}
