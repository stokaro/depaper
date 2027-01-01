//! The description of the API as a source of requests: addresses and contents with the ID of
//! an object at each place for one.

use serde_json::{Map, Value, json};

/// The text in the fields of a request.
pub const NEW: &str = "new";

/// Use the same ID for the first file of a document and the document itself.
pub fn object_path(template: &str, id: i64) -> String {
    let number = id.to_string();
    let path = template
        .replace("{id}", &number)
        .replace("{version_id}", &number)
        .replace("{doc_id}", &number)
        .replace("{page}", "1");
    assert!(!path.contains('{'), "missing test parameter in {template}");
    path
}

pub fn resolve<'a>(root: &'a Value, schema: &'a Value) -> &'a Value {
    match schema["$ref"].as_str() {
        Some(reference) => root.pointer(reference.trim_start_matches('#')).unwrap(),
        None => schema,
    }
}

/// The fields that a content needs, with this ID in each number.
pub fn required(content: &Value, id: i64) -> Map<String, Value> {
    let names = content["required"].as_array().into_iter().flatten();
    names
        .map(|name| {
            let name = name.as_str().unwrap();
            let field = &content["properties"][name];
            (name.to_owned(), example(field, id, NEW))
        })
        .collect()
}

/// Whether the field has a place for a value of this type that the client can
/// choose.
pub fn has(field: &Value, kind: &str) -> bool {
    match field["type"].as_str() {
        Some("array") => has(&field["items"], kind),
        Some("object") => {
            let mut fields = field["properties"].as_object().into_iter().flatten();
            fields.any(|(_, field)| has(field, kind))
        }
        found => found == Some(kind) && field["enum"].is_null(),
    }
}

/// A value of the type with this ID in each number, and this text in each text.
pub fn example(field: &Value, id: i64, text: &str) -> Value {
    if let Some(first) = field["enum"].get(0) {
        return first.clone();
    }
    match field["type"].as_str() {
        Some("integer") => id.into(),
        Some("boolean") => false.into(),
        // A list of permissions cannot have a new text.
        Some("array") if text == NEW && !has(field, "integer") => json!([]),
        Some("array") => json!([example(&field["items"], id, text)]),
        Some("object") => {
            let fields = field["properties"].as_object().into_iter().flatten();
            let fields = fields.map(|(name, field)| (name.clone(), example(field, id, text)));
            Value::Object(fields.collect())
        }
        _ => text.into(),
    }
}
