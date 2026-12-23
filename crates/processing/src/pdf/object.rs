use std::collections::BTreeMap;
use std::fs::File;
use std::rc::Rc;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Object {
    #[default]
    Null,
    Boolean(bool),
    /// A number that is too large has the largest value.
    Integer(i64),
    Real(f64),
    Text(Vec<u8>),
    Name(Vec<u8>),
    Array(Vec<Object>),
    Dictionary(Dictionary),
    /// The number of another object. After qpdf, all generations are 0.
    Reference(u32),
}

impl Object {
    pub fn name(name: &str) -> Self {
        Self::Name(name.into())
    }

    pub fn as_name(&self) -> Option<&[u8]> {
        match self {
            Self::Name(name) => Some(name),
            _ => None,
        }
    }

    pub fn as_text(&self) -> Option<&[u8]> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_integer(&self) -> Option<i64> {
        match self {
            Self::Integer(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Integer(value) => Some(*value as f64),
            Self::Real(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Boolean(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Object]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_dictionary(&self) -> Option<&Dictionary> {
        match self {
            Self::Dictionary(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn as_reference(&self) -> Option<u32> {
        match self {
            Self::Reference(id) => Some(*id),
            _ => None,
        }
    }
}

macro_rules! from {
    ($($type:ty => $value:ident => $object:expr;)*) => {
        $(impl From<$type> for Object {
            fn from($value: $type) -> Self {
                $object
            }
        })*
    };
}

from! {
    bool => value => Self::Boolean(value);
    i64 => value => Self::Integer(value);
    f64 => value => Self::Real(value);
    f32 => value => Self::Real(shortest(value));
    Vec<Object> => items => Self::Array(items);
    Dictionary => entries => Self::Dictionary(entries);
}

/// The entries of a dictionary, always in the same order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dictionary(BTreeMap<Vec<u8>, Object>);

impl Dictionary {
    pub fn new() -> Self {
        Self::default()
    }

    /// An entry with the value `null` is no entry.
    pub fn get(&self, key: &str) -> Option<&Object> {
        self.get_name(key.as_bytes())
    }

    pub fn get_name(&self, key: &[u8]) -> Option<&Object> {
        self.0.get(key).filter(|value| **value != Object::Null)
    }

    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn set(&mut self, key: impl AsRef<[u8]>, value: impl Into<Object>) {
        self.0.insert(key.as_ref().to_vec(), value.into());
    }

    pub fn with(mut self, key: &str, value: impl Into<Object>) -> Self {
        self.set(key, value);
        self
    }

    pub fn remove(&mut self, key: &str) -> Option<Object> {
        self.0.remove(key.as_bytes())
    }

    /// The dictionary in this entry. Anything else is replaced.
    pub fn inner(&mut self, key: &str) -> &mut Dictionary {
        let entry = self.0.entry(key.into()).or_default();
        if !matches!(entry, Object::Dictionary(_)) {
            *entry = Dictionary::new().into();
        }
        match entry {
            Object::Dictionary(entries) => entries,
            _ => unreachable!("the entry was replaced by a dictionary"),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&[u8], &Object)> {
        let entries = self.0.iter().filter(|(_, value)| **value != Object::Null);
        entries.map(|(key, value)| (key.as_slice(), value))
    }
}

/// The bytes of a stream, as they are in the file.
#[derive(Clone, Debug)]
pub enum Data {
    Bytes(Vec<u8>),
    /// A part of a file. Pictures of scans are too large for the memory.
    Part {
        file: Rc<File>,
        start: u64,
        length: u64,
    },
}

impl Data {
    pub fn length(&self) -> u64 {
        match self {
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::Part { length, .. } => *length,
        }
    }
}

/// A stream for a new file. The entry `Length` is added when it is written.
#[derive(Clone, Debug)]
pub struct Stream {
    pub dictionary: Dictionary,
    pub data: Data,
}

/// 595.2 stays 595.2. The exact value of the number is 595.2000122, and a
/// viewer that rounds up would make the page one pixel larger.
fn shortest(value: f32) -> f64 {
    value
        .to_string()
        .parse()
        .unwrap_or_else(|_| f64::from(value))
}
