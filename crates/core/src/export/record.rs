//! One record of a manifest, and the file that has all of them.

use std::io::{self, Write};

use serde::ser::{Serialize, SerializeMap, SerializeStruct, Serializer};
use serde_json::ser::PrettyFormatter;
use serde_json::value::RawValue;
use serde_json::{Serializer as JsonSerializer, Value};
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;
use time::{Date, OffsetDateTime};

/// A value of a field.
#[derive(Clone, Debug)]
pub enum Field {
    Value(Value),
    /// JSON that somebody has stored. It keeps its form, also a number that Rust cannot
    /// hold.
    Stored(Box<RawValue>),
}

impl Field {
    /// What the database has as JSON. Another text stays a text, because an export must not
    /// lose it.
    pub fn stored(json: Option<String>) -> Self {
        let Some(json) = json else {
            return Self::Value(Value::Null);
        };
        match RawValue::from_string(json.clone()) {
            Ok(value) => Self::Stored(value),
            Err(_) => Self::Value(json.into()),
        }
    }
}

impl<T: Into<Value>> From<T> for Field {
    fn from(value: T) -> Self {
        Self::Value(value.into())
    }
}

impl Serialize for Field {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Value(value) => value.serialize(serializer),
            Self::Stored(value) => value.serialize(serializer),
        }
    }
}

type Fields = Vec<(&'static str, Field)>;

/// One object of the archive.
#[derive(Clone, Debug)]
pub struct Record {
    pub model: &'static str,
    pub id: i64,
    /// In the order of the contract.
    pub fields: Fields,
    /// Where the files of a document are, relative to the export.
    pub files: Vec<(&'static str, String)>,
    /// What only Depaper knows. The contract has no field for it.
    pub own: Fields,
}

impl Record {
    pub fn new(model: &'static str, id: i64, fields: impl IntoIterator<Item = Pair>) -> Self {
        Self {
            model,
            id,
            fields: fields.into_iter().collect(),
            files: Vec::new(),
            own: Vec::new(),
        }
    }

    pub fn with_own(mut self, own: impl IntoIterator<Item = Pair>) -> Self {
        self.own.extend(own);
        self
    }
}

pub type Pair = (&'static str, Field);

/// The fields of a record, with less noise than a list of pairs.
macro_rules! fields {
    ($($name:tt: $value:expr),* $(,)?) => {
        [$(($name, $crate::export::record::Field::from($value))),*]
    };
}
pub(super) use fields;

struct Object<'a>(&'a Fields);

impl Serialize for Object<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut object = serializer.serialize_map(Some(self.0.len()))?;
        for (name, value) in self.0 {
            object.serialize_entry(name, value)?;
        }
        object.end()
    }
}

impl Serialize for Record {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let has_own = !self.own.is_empty();
        let count = 3 + self.files.len() + usize::from(has_own);
        let mut record = serializer.serialize_struct("Record", count)?;
        record.serialize_field("model", self.model)?;
        record.serialize_field("pk", &self.id)?;
        record.serialize_field("fields", &Object(&self.fields))?;
        for (name, path) in &self.files {
            record.serialize_field(name, path)?;
        }
        if has_own {
            record.serialize_field(OWN, &Object(&self.own))?;
        }
        record.end()
    }
}

/// The key of [`Record::own`].
pub const OWN: &str = "depaper";

/// A JSON array of records. It never has all of them in the memory.
pub struct Manifest<W> {
    out: W,
    count: usize,
}

impl<W: Write> Manifest<W> {
    pub(super) fn writer(&self) -> &W {
        &self.out
    }

    pub fn new(mut out: W) -> io::Result<Self> {
        out.write_all(b"[")?;
        Ok(Self { out, count: 0 })
    }

    pub fn add(&mut self, record: &Record) -> io::Result<()> {
        let start: &[u8] = match self.count {
            0 => b"\n",
            _ => b",\n",
        };
        self.out.write_all(start)?;
        write_json(&mut self.out, record)?;
        self.count += 1;
        Ok(())
    }

    /// The array is complete only after this.
    pub fn finish(mut self) -> io::Result<W> {
        self.out.write_all(b"\n]\n")?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// With two spaces for each level, and without escapes for letters.
pub fn write_json(out: impl Write, value: &impl Serialize) -> io::Result<()> {
    let format = PrettyFormatter::with_indent(b"  ");
    let mut serializer = JsonSerializer::with_formatter(out, format);
    value.serialize(&mut serializer).map_err(io::Error::from)
}

/// `2024-05-01`.
pub fn day(date: Date) -> String {
    const FORMAT: &[BorrowedFormatItem<'_>] = format_description!("[year]-[month]-[day]");
    date.format(FORMAT).unwrap_or_default()
}

/// `2026-12-22T16:44:17.939Z`. A time has microseconds here, and the contract has
/// milliseconds. [`Record::own`] has the others where they matter.
pub fn time(micros: i64) -> String {
    const FORMAT: &[BorrowedFormatItem<'_>] =
        format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");
    let time = OffsetDateTime::from_unix_timestamp_nanos(i128::from(micros) * 1000);
    let time = time.unwrap_or(OffsetDateTime::UNIX_EPOCH);
    time.format(FORMAT).unwrap_or_default()
}

pub fn optional_time(micros: Option<i64>) -> Option<String> {
    micros.map(time)
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::Month;

    use super::*;

    #[test]
    fn a_manifest_is_an_array_of_records() {
        let empty = Manifest::new(Vec::new()).unwrap().finish().unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&empty).unwrap(), json!([]));

        let mut manifest = Manifest::new(Vec::new()).unwrap();
        let fields = fields! { "note": "Zähler \"5\"", "document": 1, "user": None::<i64> };
        let note = Record::new("documents.note", 1, fields);
        manifest.add(&note).unwrap();
        let text = r#"{"b":1.50,"a":123456789012345678901234567890}"#;
        let stored = Field::stored(Some(text.into()));
        let mut record = Record::new("documents.uisettings", 2, [("settings", stored)]);
        let name = ("__exported_file_name__", "a/ü.pdf".into());
        record.files.push(name);
        let record = record.with_own(fields! { "is_internal": true });
        manifest.add(&record).unwrap();
        let all = String::from_utf8(manifest.finish().unwrap()).unwrap();
        assert!(all.contains("Zähler") && all.contains(text), "{all}");
        let records: Value = serde_json::from_str(&all).unwrap();
        assert_eq!(records[0]["fields"]["user"], Value::Null);
        assert_eq!(records[1]["__exported_file_name__"], "a/ü.pdf");
        assert_eq!(records[1]["depaper"], json!({ "is_internal": true }));
        assert_eq!(records[0].get("depaper"), None);
    }

    #[test]
    fn stored_json_that_is_none_stays_a_text() {
        let text = |field: Field| serde_json::to_string(&field).unwrap();
        assert_eq!(text(Field::stored(None)), "null");
        assert_eq!(text(Field::stored(Some("[1, 2]".into()))), "[1, 2]");
        assert_eq!(text(Field::stored(Some("{\"a\"".into()))), r#""{\"a\"""#);
    }

    #[test]
    fn times_have_milliseconds() {
        assert_eq!(time(1_798_044_257_939_123), "2026-12-23T16:44:17.939Z");
        assert_eq!(time(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(time(-1), "1969-12-31T23:59:59.999Z");
        let first = Date::from_calendar_date(2024, Month::May, 1).unwrap();
        assert_eq!(day(first), "2024-05-01");
    }
}
