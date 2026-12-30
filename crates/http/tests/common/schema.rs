//! Compares answers with the description of the API. It is stricter than the
//! format: a field that the description does not have is an error.

use axum::http::Method;
use serde_json::Value;

use super::Answer;

/// With `is_partial`, the client asked for some of the fields only.
pub fn compare(schema: &Value, method: &Method, path: &str, is_partial: bool, answer: &Answer) {
    let paths = schema["paths"].as_object().unwrap();
    let Some((_, operations)) = paths.iter().find(|(known, _)| matches(known, path)) else {
        return;
    };
    let operation = &operations[method.as_str().to_lowercase()];
    if operation.is_null() {
        // The answer to a method that is not possible has no description.
        assert!(
            !answer.status.is_success(),
            "{method} {path} is not in the description"
        );
        return;
    }
    let answers = &operation["responses"];
    let status = answer.status.as_str();
    let described = match answers[status].is_null() {
        true => &answers[format!("{}XX", &status[..1])],
        false => &answers[status],
    };
    assert!(
        !described.is_null(),
        "{method} {path} has no description for {status}"
    );
    let zip = "application/zip";
    let is_zip = answer.header("content-type") == zip && !described["content"][zip].is_null();
    if is_zip || !described["content"]["*/*"].is_null() {
        // A file.
        return;
    }
    let is_plain = answer.header("content-type").starts_with("text/plain");
    if is_plain && !described["content"]["text/plain"].is_null() {
        return;
    }
    let stream = "text/event-stream";
    if answer.header("content-type") == stream {
        assert_eq!(
            described["content"][stream]["schema"]["type"], "string",
            "{method} {path}"
        );
        assert_eq!(std::str::from_utf8(&answer.content).unwrap(), answer.text);
        return;
    }
    let expected = &described["content"]["application/json"]["schema"];
    if expected.is_null() {
        assert!(
            answer.text.is_empty(),
            "{method} {path} has a content without description"
        );
        return;
    }
    let place = format!("{method} {path}");
    let check = Check { schema, is_partial };
    if let Err(problem) = check.value(expected, &answer.json) {
        panic!(
            "{place} is different from its description: {problem}\n{}",
            answer.text
        );
    }
}

fn matches(template: &str, path: &str) -> bool {
    let (template, path) = (template.split('/'), path.split('/'));
    template.clone().count() == path.clone().count()
        && template
            .zip(path)
            .all(|(known, given)| known.starts_with('{') || known == given)
}

struct Check<'a> {
    schema: &'a Value,
    is_partial: bool,
}

impl Check<'_> {
    fn value(&self, expected: &Value, value: &Value) -> Result<(), String> {
        if let Some(reference) = expected["$ref"].as_str() {
            let target = self.schema.pointer(reference.trim_start_matches('#'));
            return self.value(target.unwrap(), value);
        }
        // A description beside a reference has this form.
        if let Some([one]) = expected["allOf"].as_array().map(Vec::as_slice) {
            return self.value(one, value);
        }
        if value.is_null() && expected["nullable"] == true {
            return Ok(());
        }
        if let Some(kinds) = expected["anyOf"].as_array() {
            let mut problems = Vec::new();
            for kind in kinds {
                match self.value(kind, value) {
                    Ok(()) => return Ok(()),
                    Err(problem) => problems.push(problem),
                }
            }
            return Err(problems.join(", or "));
        }
        let kind = expected["type"]
            .as_str()
            .ok_or(format!("no type in {expected}"))?;
        let is_right = match kind {
            "integer" => value.is_i64(),
            "number" => value.is_number(),
            "string" => value.is_string(),
            "boolean" => value.is_boolean(),
            "array" => value.is_array(),
            "object" => value.is_object(),
            other => return Err(format!("the test does not know the type {other}")),
        };
        if !is_right {
            return Err(format!("{value} is not of the type {kind}"));
        }
        for item in value.as_array().into_iter().flatten() {
            self.value(&expected["items"], item)?;
        }
        let required = expected["required"].as_array().into_iter().flatten();
        for name in required.filter(|_| !self.is_partial) {
            if value.get(name.as_str().unwrap()).is_none() {
                return Err(format!("{name} is missing"));
            }
        }
        for (name, field) in value.as_object().into_iter().flatten() {
            let others = &expected["additionalProperties"];
            let described = match &expected["properties"][name] {
                Value::Null if *others == true => continue,
                // A map: all its values have one form.
                Value::Null if others.is_object() => others,
                Value::Null => return Err(format!("{name} is not described")),
                described => described,
            };
            let result = self.value(described, field);
            result.map_err(|error| format!("{name}: {error}"))?;
        }
        Ok(())
    }
}
