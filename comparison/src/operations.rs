//! The operations of the API description: every method of every path.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A method and a path of the API. The path has names for its variable parts,
/// such as `/api/tags/{id}/`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Operation {
    pub path: String,
    pub method: String,
}

impl fmt::Display for Operation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.method, self.path)
    }
}

/// The API description of the reference without its texts.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    /// The parts of version 10.
    pub operations: BTreeMap<String, BTreeMap<String, Details>>,
    pub types: BTreeMap<String, Type>,
    /// The parts of version 9 that differ.
    pub version_9: Difference,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Difference {
    pub operations: BTreeMap<String, BTreeMap<String, Details>>,
    pub types: BTreeMap<String, Type>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Details {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub query: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body: Vec<String>,
    pub answers: BTreeMap<String, String>,
}

/// The fields with their types, or the values of a choice.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Type {
    Fields(BTreeMap<String, String>),
    Values(Vec<Value>),
}

impl Description {
    pub fn all(&self) -> impl Iterator<Item = (Operation, &Details)> {
        self.operations.iter().flat_map(|(path, methods)| {
            methods.iter().map(move |(method, details)| {
                let operation = Operation {
                    path: path.clone(),
                    method: method.clone(),
                };
                (operation, details)
            })
        })
    }

    /// The operation of a request. A request to an address that is not in the
    /// description is an operation of its own.
    pub fn operation(&self, method: &str, address: &str) -> Operation {
        let path = address.split('?').next().unwrap_or_default();
        let known = self
            .operations
            .keys()
            .filter(|template| fits(template, path));
        // `/api/documents/next_asn/` also fits `/api/documents/{id}/`.
        let best = known.min_by_key(|template| template.matches('{').count());
        Operation {
            method: method.into(),
            path: best.map_or(path, String::as_str).into(),
        }
    }

    /// Reads the descriptions for the versions 10 and 9.
    pub fn from_openapi(version_10: &Value, version_9: &Value) -> Result<Self> {
        let (operations, types) = read(version_10)?;
        let (mut old_operations, mut old_types) = read(version_9)?;
        old_types.retain(|name, kind| types.get(name) != Some(kind));
        old_operations.retain(|path, methods| {
            methods.retain(|method, details| {
                operations.get(path).and_then(|methods| methods.get(method)) != Some(details)
            });
            !methods.is_empty()
        });
        Ok(Self {
            operations,
            types,
            version_9: Difference {
                operations: old_operations,
                types: old_types,
            },
        })
    }
}

fn fits(template: &str, path: &str) -> bool {
    let mut parts = path.split('/');
    let fits = template.split('/').all(|wanted| {
        let part = parts.next();
        part.is_some_and(|part| part == wanted || (wanted.starts_with('{') && !part.is_empty()))
    });
    fits && parts.next().is_none()
}

type Parts = (
    BTreeMap<String, BTreeMap<String, Details>>,
    BTreeMap<String, Type>,
);

fn read(openapi: &Value) -> Result<Parts> {
    let mut operations = BTreeMap::new();
    for (path, methods) in openapi["paths"].as_object().context("no paths")? {
        let mut found = BTreeMap::new();
        for (method, operation) in methods.as_object().context("no methods")? {
            found.insert(method.to_uppercase(), details(operation));
        }
        operations.insert(path.clone(), found);
    }
    let mut types = BTreeMap::new();
    let schemas = openapi["components"]["schemas"]
        .as_object()
        .context("no types")?;
    for (name, schema) in schemas {
        types.insert(name.clone(), describe_type(schema));
    }
    Ok((operations, types))
}

fn details(operation: &Value) -> Details {
    let parameters = operation["parameters"].as_array().into_iter().flatten();
    let query = parameters
        .filter(|parameter| parameter["in"] == "query")
        .map(|parameter| {
            let mut kind = describe(&parameter["schema"]);
            if parameter["required"] == true {
                kind += " (required)";
            }
            (text(&parameter["name"]), kind)
        });
    let contents = |of: &Value| -> Vec<String> {
        let contents = of["content"].as_object().into_iter().flatten();
        let contents =
            contents.map(|(kind, content)| format!("{kind}: {}", describe(&content["schema"])));
        contents.collect()
    };
    let answers = operation["responses"].as_object().into_iter().flatten();
    Details {
        query: query.collect(),
        body: contents(&operation["requestBody"]),
        answers: answers
            .map(|(status, answer)| (status.clone(), contents(answer).join(", ")))
            .collect(),
    }
}

fn describe_type(schema: &Value) -> Type {
    if let Some(values) = schema["enum"].as_array() {
        return Type::Values(values.clone());
    }
    let required: BTreeSet<_> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .map(text)
        .collect();
    let fields = schema["properties"].as_object().into_iter().flatten();
    let fields = fields.map(|(name, field)| {
        let mut kind = describe(field);
        if required.contains(name) {
            kind += " (required)";
        }
        (name.clone(), kind)
    });
    Type::Fields(fields.collect())
}

/// Writes a type in one line, for example `[integer]` or `string date or null`.
fn describe(schema: &Value) -> String {
    let mut kind = if let Some(reference) = schema["$ref"].as_str() {
        reference.rsplit('/').next().unwrap_or_default().to_owned()
    } else if let Some(parts) = schema["allOf"].as_array().or(schema["oneOf"].as_array()) {
        parts.iter().map(describe).collect::<Vec<_>>().join(" or ")
    } else if let Some(values) = schema["enum"].as_array() {
        Value::from(values.clone()).to_string()
    } else if schema["type"] == "array" {
        format!("[{}]", describe(&schema["items"]))
    } else if let Some(fields) = schema["properties"].as_object() {
        let fields = fields
            .iter()
            .map(|(name, field)| format!("{name}: {}", describe(field)));
        format!("{{{}}}", fields.collect::<Vec<_>>().join(", "))
    } else {
        let parts = [&schema["type"], &schema["format"]].map(text);
        let kind = parts.join(" ").trim().to_owned();
        if kind.is_empty() {
            "anything".into()
        } else {
            kind
        }
    };
    if schema["nullable"] == true {
        kind += " or null";
    }
    if schema["readOnly"] == true {
        kind += " (read-only)";
    }
    kind
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_belongs_to_the_most_exact_path() {
        let mut description = Description::default();
        for path in ["/api/documents/{id}/", "/api/documents/next_asn/"] {
            let methods = BTreeMap::from([("GET".into(), Details::default())]);
            description.operations.insert(path.into(), methods);
        }
        let path_of = |address| description.operation("GET", address).path;
        assert_eq!(
            path_of("/api/documents/7/?full_perms=true"),
            "/api/documents/{id}/"
        );
        assert_eq!(
            path_of("/api/documents/next_asn/"),
            "/api/documents/next_asn/"
        );
        assert_eq!(path_of("/api/documents/7"), "/api/documents/7");
        assert_eq!(path_of("/api/nope/"), "/api/nope/");
    }
}
