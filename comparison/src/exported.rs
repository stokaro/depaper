//! Describes the records of an export by their form: the types, the fields, and the kinds of
//! the values. It never has a value, because the records have passwords and keys.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use serde_json::{Map, Value, json};

/// Each JSON file with records has such a name, with or without something before it.
const ENDING: &str = "manifest.json";

type Kinds = BTreeMap<String, BTreeSet<&'static str>>;

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "yes or no",
        Value::Number(_) => "number",
        Value::String(_) => "text",
        Value::Array(_) => "list",
        Value::Object(_) => "object",
    }
}

fn add(kinds: &mut Kinds, values: &Map<String, Value>) {
    for (name, value) in values {
        kinds.entry(name.clone()).or_default().insert(kind(value));
    }
}

fn in_words(kinds: Kinds) -> Value {
    let words = |kinds: BTreeSet<&str>| kinds.into_iter().collect::<Vec<_>>().join(", ");
    kinds
        .into_iter()
        .map(|(name, kinds)| (name, Value::from(words(kinds))))
        .collect::<Map<_, _>>()
        .into()
}

/// An object with a description for each type of records in these files. No error has a part
/// of their content.
pub fn describe(files: &BTreeMap<String, Vec<u8>>) -> Result<Value> {
    let mut types = BTreeMap::<String, (Kinds, Kinds)>::new();
    let files = files.iter().filter(|(name, _)| name.ends_with(ENDING));
    for (name, content) in files {
        let records: Vec<Map<String, Value>> =
            serde_json::from_slice(content).with_context(|| format!("{name} has no records"))?;
        for mut record in records {
            let model = record.remove("model");
            let model = model.as_ref().and_then(Value::as_str).unwrap_or_default();
            let fields = record.remove("fields");
            let fields = fields.as_ref().and_then(Value::as_object);
            let fields = fields.with_context(|| format!("a record in {name} has no fields"))?;
            let (of_record, of_fields) = types.entry(model.into()).or_default();
            add(of_record, &record);
            add(of_fields, fields);
        }
    }
    ensure!(!types.is_empty(), "there are no records");
    let described = types.into_iter().map(|(model, (of_record, of_fields))| {
        let form = json!({ "record": in_words(of_record), "fields": in_words(of_fields) });
        (model, form)
    });
    Ok(described.collect::<Map<_, _>>().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_has_no_value() {
        let file = |name: &str, content: Value| (name.to_owned(), content.to_string().into());
        let files = BTreeMap::from([
            file(
                "manifest.json",
                json!([
                    { "model": "a.user", "pk": 1, "fields": { "password": "secret", "age": null } },
                    { "model": "a.user", "pk": 2, "fields": { "password": "other", "age": 5 } },
                ]),
            ),
            file(
                "json/a-manifest.json",
                json!([{ "model": "a.letter", "pk": 1, "__name__": "b", "fields": { "tags": [1] } }]),
            ),
            file("metadata.json", json!({ "version": "1" })),
        ]);
        let expected = json!({
            "a.letter": {
                "record": { "pk": "number", "__name__": "text" },
                "fields": { "tags": "list" },
            },
            "a.user": {
                "record": { "pk": "number" },
                "fields": { "password": "text", "age": "null, number" },
            },
        });
        assert_eq!(describe(&files).unwrap(), expected);
        let wrong = BTreeMap::from([("manifest.json".into(), b"[\"secret".to_vec())]);
        assert!(!format!("{:#}", describe(&wrong).unwrap_err()).contains("secret"));
        assert!(describe(&BTreeMap::new()).is_err());
    }
}
