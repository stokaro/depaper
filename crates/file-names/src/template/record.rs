//! The document of a template, and its correspondent, tags and other records.

use std::sync::Arc;

use minijinja::Value;
use minijinja::value::{Enumerator, Object, ObjectRepr};

/// A record with fixed fields. It prints its name.
#[derive(Debug)]
pub(crate) struct Record {
    /// Two records are the same if this is the same.
    pub kind: &'static str,
    pub id: i64,
    pub name: String,
    pub fields: Vec<(&'static str, Value)>,
}

impl Object for Record {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn get_value(self: &Arc<Self>, key: &Value) -> Option<Value> {
        let key = key.as_str()?;
        let mut fields = self.fields.iter();
        let (_, value) = fields.find(|(name, _)| *name == key)?;
        Some(value.clone())
    }

    fn enumerate(self: &Arc<Self>) -> Enumerator {
        Enumerator::NonEnumerable
    }
}

pub(super) fn of(value: &Value) -> Option<&Record> {
    value.downcast_object_ref()
}

impl Record {
    pub(super) fn is_same(&self, other: &Self) -> bool {
        (self.kind, self.id) == (other.kind, other.id)
    }

    /// The form inside a list.
    pub(super) fn shown(&self) -> String {
        format!("<{}: {}>", self.kind, self.name)
    }
}
