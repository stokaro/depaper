//! Reads the records of a manifest, one after the other. A manifest can have the texts of a hundred
//! thousand documents, so it never has all of them in the memory.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;

use serde::Deserialize;
use serde::de::{self, DeserializeSeed, Deserializer, SeqAccess, Visitor};
use serde_json::value::RawValue;

/// One object of an export. The values keep the form that they have in the file.
#[derive(Debug, Deserialize)]
pub struct Record {
    pub model: String,
    pub pk: i64,
    pub fields: BTreeMap<String, Box<RawValue>>,
    /// What only an export of Depaper has.
    #[serde(default)]
    pub depaper: BTreeMap<String, Box<RawValue>>,
    /// The names of the files, such as `__exported_file_name__`.
    #[serde(flatten)]
    pub files: BTreeMap<String, serde_json::Value>,
}

impl fmt::Display for Record {
    /// For messages. It has nothing of the content.
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let model = self.model.chars().filter(|c| c.is_ascii_graphic());
        write!(out, "{} {}", model.take(60).collect::<String>(), self.pk)
    }
}

/// Calls `each` for all records of an array. It ends with the first error, and also if something
/// stands behind the array, because then the file is not what it should be.
pub fn read<E>(
    input: impl Read,
    each: impl FnMut(Record) -> Result<(), E>,
) -> Result<(), Failure<E>> {
    let mut stopped = None;
    let mut json = serde_json::Deserializer::from_reader(input);
    let records = Records {
        each,
        stopped: &mut stopped,
    };
    let result = records.deserialize(&mut json).and_then(|()| json.end());
    match (stopped, result) {
        (Some(error), _) => Err(Failure::Stopped(error)),
        (None, Err(error)) => Err(Failure::Json(error)),
        (None, Ok(())) => Ok(()),
    }
}

/// Why the reading has ended too early.
#[derive(Debug)]
pub enum Failure<E> {
    /// The file is cut, or it is no list of records.
    Json(serde_json::Error),
    /// `each` did not want the record.
    Stopped(E),
}

struct Records<'a, F, E> {
    each: F,
    /// The reader of JSON can only have errors of its own kind.
    stopped: &'a mut Option<E>,
}

impl<'de, F, E> DeserializeSeed<'de> for Records<'_, F, E>
where
    F: FnMut(Record) -> Result<(), E>,
{
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de, F, E> Visitor<'de> for Records<'_, F, E>
where
    F: FnMut(Record) -> Result<(), E>,
{
    type Value = ();

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a list of records")
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut records: A) -> Result<(), A::Error> {
        while let Some(record) = records.next_element()? {
            if let Err(error) = (self.each)(record) {
                *self.stopped = Some(error);
                return Err(de::Error::custom("stopped"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn models(text: &str) -> Result<Vec<String>, Failure<String>> {
        let mut found = Vec::new();
        read(text.as_bytes(), |record| match record.model.as_str() {
            "stop" => Err("no".to_owned()),
            _ => {
                found.push(format!("{record} {}", record.fields.len()));
                Ok(())
            }
        })?;
        Ok(found)
    }

    const NOTE: &str = r#"{"model": "documents.note", "pk": 5, "fields": {"note": "a"}}"#;

    #[test]
    fn each_record_is_read_alone() {
        assert_eq!(models("[]").unwrap(), [""; 0]);
        let two = models(&format!("[\n{NOTE},{NOTE}\n]\n")).unwrap();
        assert_eq!(two, ["documents.note 5 1"; 2]);
        let more = r#"[{"model": "documents.document", "pk": 1, "fields": {"a": 1.50, "b": [1]},
            "__exported_file_name__": "a.pdf", "depaper": {"last_version_number": 3}}]"#;
        let mut found = Vec::new();
        read(more.as_bytes(), |record| {
            found.push(record);
            Ok::<_, ()>(())
        })
        .unwrap();
        // A number keeps its form.
        assert_eq!(found[0].fields["a"].get(), "1.50");
        assert_eq!(found[0].files["__exported_file_name__"], "a.pdf");
        assert_eq!(found[0].files.len(), 1);
        assert_eq!(found[0].depaper["last_version_number"].get(), "3");
    }

    #[test]
    fn a_file_that_is_cut_is_an_error() {
        let whole = format!("[{NOTE}, {NOTE}]");
        for length in 0..whole.len() {
            let result = models(&whole[..length]);
            assert!(matches!(result, Err(Failure::Json(_))), "{length}");
        }
        for text in [
            "{}",
            "[1]",
            "[] []",
            r#"[{"model": "a", "pk": "1", "fields": {}}]"#,
            r#"[{"model": "a", "pk": 1}]"#,
        ] {
            assert!(matches!(models(text), Err(Failure::Json(_))), "{text}");
        }
        let stopped = models(&format!(
            r#"[{NOTE}, {{"model": "stop", "pk": 1, "fields": {{}}}}"#
        ));
        assert!(matches!(stopped, Err(Failure::Stopped(reason)) if reason == "no"));
    }
}
