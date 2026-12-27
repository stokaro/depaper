//! The description of the API in the format OpenAPI 3.0. It comes from the
//! endpoints themselves.

use schemars::SchemaGenerator;
use schemars::generate::SchemaSettings;
use serde_json::{Map, Value, json};

use super::accept::ANY;
use super::endpoint::{EndpointDescription, OperationDescription};
use super::fields::{Description, Kind};
use super::filters::Parameter;
use super::values;

/// The complete description of all endpoints.
pub(super) fn document(endpoints: &[EndpointDescription]) -> Value {
    let mut schemas = SchemaGenerator::new(SchemaSettings::openapi3().for_serialize());
    let mut paths = Map::new();
    let mut requests = Map::new();
    for endpoint in endpoints {
        let operations = endpoint.operations.iter().map(|operation| {
            let method = operation.method.as_str().to_lowercase();
            let json = describe(endpoint, operation, &mut schemas, &mut requests);
            (method, json)
        });
        let operations: Map<_, _> = operations.collect();
        paths.insert(format!("/api/{}", endpoint.path), operations.into());
    }
    let mut components = schemas.take_definitions(true);
    components.append(&mut requests);
    components.insert(
        "Problem".into(),
        json!({
            "type": "object",
            "description": "`detail` has the reason as a text. A wrong request has one key for \
                            each wrong field, with a list of texts.",
            "additionalProperties": true,
        }),
    );
    json!({
        "openapi": "3.0.3",
        "info": {
            "title": "Depaper",
            "description": "The REST API of Depaper",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "paths": paths,
        "components": {
            "schemas": components,
            "securitySchemes": {
                "basicAuth": { "type": "http", "scheme": "basic" },
                "tokenAuth": {
                    "type": "apiKey",
                    "in": "header",
                    "name": "Authorization",
                    "description": "`Token`, a space, and the API token",
                },
                "cookieAuth": { "type": "apiKey", "in": "cookie", "name": "sessionid" },
            },
        },
    })
}

fn describe(
    endpoint: &EndpointDescription,
    operation: &OperationDescription,
    schemas: &mut SchemaGenerator,
    requests: &mut Map<String, Value>,
) -> Value {
    let words: Vec<_> = endpoint
        .path
        .split('/')
        .filter(|part| !part.is_empty() && !part.starts_with('{'))
        .collect();
    let id = format!("{}_{}", words.join("_"), operation.action);
    let is_word = |name: &str| {
        let mut others = operation.parameters.iter();
        others.any(|other| other.place == "path" && other.name == name)
    };
    // Each of them is a number, if nobody says more about it.
    let names = endpoint.path.split('/').filter_map(|part| {
        let name = part.strip_prefix('{')?.strip_suffix('}')?;
        (!is_word(name)).then_some(name)
    });
    let names = names.map(|name| {
        json!({
            "name": name,
            "in": "path",
            "required": true,
            "schema": { "type": "integer" },
        })
    });
    let mut parameters: Vec<_> = names.collect();
    parameters.extend(operation.parameters.iter().map(|parameter| {
        let Parameter {
            name,
            place,
            description,
            schema,
        } = parameter;
        let mut described =
            json!({ "name": name, "in": place, "description": description, "schema": schema });
        if *place == "path" {
            described["required"] = true.into();
        }
        described
    }));
    let mut answer = json!({ "description": "Success" });
    if let Some(schema) = (operation.schema)(schemas) {
        answer["content"] = json!({ operation.media_type: { "schema": schema } });
    }
    let problem = json!({
        "description": "The request has no success",
        "content": {
            values::JSON: { "schema": { "$ref": "#/components/schemas/Problem" } },
        },
    });
    let mut refusal = problem.clone();
    if endpoint.has_plain_failures {
        refusal["content"]["text/plain"] = json!({ "schema": { "type": "string" } });
    }
    let mut json = json!({
        "operationId": id,
        "tags": [words.first()],
        "parameters": parameters,
        "security": match endpoint.needs_user {
            true => json!([{ "basicAuth": [] }, { "tokenAuth": [] }, { "cookieAuth": [] }]),
            false => json!([]),
        },
        "responses": { operation.status.as_str(): answer, "4XX": refusal, "5XX": problem },
    });
    if operation.media_type == ANY {
        let part = json!({ "description": "A part of the file", "content": answer["content"] });
        json["responses"]["206"] = part;
    }
    if operation.is_conditional {
        let current = json!({ "description": "The copy of the client is still current" });
        json["responses"]["304"] = current;
    }
    if let Some((name, fields)) = &operation.input {
        let is_partial = operation.method == axum::http::Method::PATCH;
        let name = match is_partial {
            true => format!("Patched{name}Request"),
            false => format!("{name}Request"),
        };
        let schema = json!({ "$ref": format!("#/components/schemas/{name}") });
        requests.insert(name, object(fields, is_partial));
        let content = operation.input_types.iter();
        let content = content.map(|name| ((*name).to_owned(), json!({ "schema": schema })));
        json["requestBody"] = json!({ "content": content.collect::<Map<_, _>>() });
    }
    json
}

fn object(fields: &[Description], is_partial: bool) -> Value {
    let properties = fields.iter().map(|field| {
        let mut schema = kind(&field.kind);
        if field.can_be_null {
            schema["nullable"] = true.into();
        }
        if !field.about.is_empty() {
            schema["description"] = field.about.into();
        }
        (field.name.to_owned(), schema)
    });
    let mut object = json!({
        "type": "object",
        "properties": properties.collect::<Map<_, _>>(),
    });
    let required = fields
        .iter()
        .filter(|field| field.is_required && !is_partial);
    let required: Vec<_> = required.map(|field| field.name).collect();
    // An empty list is not allowed.
    if !required.is_empty() {
        object["required"] = required.into();
    }
    object
}

pub(crate) fn kind(kind: &Kind) -> Value {
    match kind {
        Kind::Text { longest: None } => json!({ "type": "string" }),
        Kind::Text {
            longest: Some(longest),
        } => json!({ "type": "string", "maxLength": longest }),
        Kind::Email => json!({ "type": "string", "maxLength": 254 }),
        Kind::Number => json!({ "type": "integer" }),
        Kind::Decimal => json!({ "type": "number" }),
        Kind::Boolean => json!({ "type": "boolean" }),
        Kind::Time => json!({ "type": "string", "format": "date-time" }),
        Kind::Date => json!({ "type": "string", "format": "date" }),
        Kind::Any => json!({}),
        Kind::File => json!({ "type": "string", "format": "binary" }),
        Kind::Choice(choices) => {
            let numbers: Vec<_> = choices.iter().map(|(number, _)| number).collect();
            let names = choices.iter();
            let names = names.map(|(number, name)| format!("* `{number}`: {name}"));
            json!({
                "type": "integer",
                "enum": numbers,
                "description": names.collect::<Vec<_>>().join("\n"),
            })
        }
        Kind::Word(words) => json!({ "type": "string", "enum": words }),
        Kind::List(item) => json!({ "type": "array", "items": self::kind(item) }),
        Kind::Object(children) => object(children, false),
        Kind::AnyObject => json!({ "type": "object", "additionalProperties": true }),
    }
}

/// The properties of a schema that can be a reference to one of `definitions`.
/// The first one of several possible forms counts, because it is the complete
/// one.
pub(super) fn properties<'a>(
    schema: &'a Value,
    definitions: &'a Map<String, Value>,
) -> impl Iterator<Item = (&'a String, &'a Value)> {
    let schema = schema.pointer("/anyOf/0").unwrap_or(schema);
    let name = schema["$ref"]
        .as_str()
        .and_then(|path| path.rsplit('/').next());
    let schema = name
        .and_then(|name| definitions.get(name))
        .unwrap_or(schema);
    schema["properties"].as_object().into_iter().flatten()
}
