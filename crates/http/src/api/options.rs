//! The answer to `OPTIONS`: the fields that a client can send and the ones
//! that it gets.

use schemars::SchemaGenerator;
use schemars::generate::SchemaSettings;
use serde_json::{Map, Value, json};

use super::fields::{Description, Kind};
use super::schema;

/// `document_types/{id}/` becomes `Document Type Instance`.
pub(super) fn title(path: &str) -> String {
    let mut words: Vec<_> = path
        .split(['/', '_'])
        .filter(|word| !word.is_empty() && !word.starts_with('{'))
        .map(capital)
        .collect();
    let is_one = path.contains("{id}");
    if let Some(last) = words.last_mut() {
        let one = last.strip_suffix("s").map(str::to_owned);
        *last = one.unwrap_or_else(|| last.clone());
    }
    words.push(if is_one { "Instance" } else { "List" }.into());
    words.join(" ")
}

fn capital(word: &str) -> String {
    let mut characters = word.chars();
    let first = characters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(characters).collect()
}

/// The fields of the answer that a client cannot send are read-only.
pub(super) fn fields(
    sent: &[Description],
    answer: fn(&mut SchemaGenerator) -> Option<Value>,
) -> Value {
    let mut fields: Map<_, _> = sent
        .iter()
        .map(|field| (field.name.to_owned(), describe(field)))
        .collect();
    let mut schemas = SchemaGenerator::new(SchemaSettings::openapi3());
    let answer = answer(&mut schemas).unwrap_or_default();
    let definitions = schemas.take_definitions(true);
    for (name, property) in schema::properties(&answer, &definitions) {
        let kind = match property["type"].as_str() {
            Some("array") => "list",
            Some("object") => "nested object",
            Some(kind) => kind,
            None => "field",
        };
        fields.entry(name.clone()).or_insert_with(
            || json!({ "type": kind, "required": false, "read_only": true, "label": label(name) }),
        );
    }
    fields.into()
}

fn describe(field: &Description) -> Value {
    let mut description = kind(&field.kind);
    description["required"] = field.is_required.into();
    description["read_only"] = false.into();
    description["label"] = label(field.name).into();
    description
}

fn kind(kind: &Kind) -> Value {
    match kind {
        Kind::Text { longest: None } => json!({ "type": "string" }),
        Kind::Text {
            longest: Some(longest),
        } => json!({ "type": "string", "max_length": longest }),
        Kind::Email => json!({ "type": "email", "max_length": 254 }),
        Kind::Number => json!({ "type": "integer" }),
        Kind::Decimal => json!({ "type": "float" }),
        Kind::Boolean => json!({ "type": "boolean" }),
        Kind::Time => json!({ "type": "datetime" }),
        Kind::Date => json!({ "type": "date" }),
        Kind::Any => json!({ "type": "field" }),
        Kind::File => json!({ "type": "file upload" }),
        Kind::Choice(choices) => {
            let choices = choices.iter();
            let choices =
                choices.map(|(value, name)| json!({ "value": value, "display_name": name }));
            json!({ "type": "choice", "choices": choices.collect::<Vec<_>>() })
        }
        Kind::Word(words) => {
            let choices = words.iter();
            let choices =
                choices.map(|word| json!({ "value": word, "display_name": capital(word) }));
            json!({ "type": "choice", "choices": choices.collect::<Vec<_>>() })
        }
        Kind::List(item) => {
            let mut item = self::kind(item);
            item["required"] = true.into();
            item["read_only"] = false.into();
            json!({ "type": "list", "child": item })
        }
        Kind::AnyObject => {
            let child = json!({ "type": "field", "required": true, "read_only": false });
            json!({ "type": "nested object", "child": child })
        }
        Kind::Object(children) => {
            let children = children.iter();
            let children = children.map(|child| (child.name.to_owned(), describe(child)));
            json!({ "type": "nested object", "children": children.collect::<Map<_, _>>() })
        }
    }
}

fn label(name: &str) -> String {
    match name {
        "id" => "ID".into(),
        name => capital(&name.replace('_', " ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_comes_from_the_path() {
        assert_eq!(title("document_types/"), "Document Type List");
        assert_eq!(title("document_types/{id}/"), "Document Type Instance");
        assert_eq!(title("users/{id}/"), "User Instance");
    }
}
