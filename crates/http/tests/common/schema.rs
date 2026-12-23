//! Compares answers with the description of the API. It is stricter than the
//! format: a field that the description does not have is an error.

use axum::http::Method;
use serde_json::Value;

use super::Answer;

pub fn compare(schema: &Value, method: &Method, path: &str, answer: &Answer) {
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
    let expected = &described["content"]["application/json"]["schema"];
    if expected.is_null() {
        assert!(
            answer.text.is_empty(),
            "{method} {path} has a content without description"
        );
        return;
    }
    let place = format!("{method} {path}");
    if let Err(problem) = check(schema, expected, &answer.json) {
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

fn check(root: &Value, schema: &Value, value: &Value) -> Result<(), String> {
    if let Some(reference) = schema["$ref"].as_str() {
        let target = root.pointer(reference.trim_start_matches('#')).unwrap();
        return check(root, target, value);
    }
    if let Some(kinds) = schema["anyOf"].as_array() {
        let mut problems = Vec::new();
        for kind in kinds {
            match check(root, kind, value) {
                Ok(()) => return Ok(()),
                Err(problem) => problems.push(problem),
            }
        }
        return Err(problems.join(", or "));
    }
    if value.is_null() && schema["nullable"] == true {
        return Ok(());
    }
    let kind = schema["type"]
        .as_str()
        .ok_or(format!("no type in {schema}"))?;
    let is_right = match kind {
        "integer" => value.is_i64(),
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
        check(root, &schema["items"], item)?;
    }
    for name in schema["required"].as_array().into_iter().flatten() {
        if value.get(name.as_str().unwrap()).is_none() {
            return Err(format!("{name} is missing"));
        }
    }
    for (name, field) in value.as_object().into_iter().flatten() {
        match &schema["properties"][name] {
            Value::Null if schema["additionalProperties"] == true => {}
            Value::Null => return Err(format!("{name} is not described")),
            described => {
                check(root, described, field).map_err(|error| format!("{name}: {error}"))?
            }
        }
    }
    Ok(())
}
