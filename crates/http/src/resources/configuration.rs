//! The application configuration. There is exactly one, so its list always has
//! one object.

use std::borrow::Cow;
use std::collections::BTreeMap;

use axum::Json;
use depaper_core::{Action, CONFIGURATION, ConfigurationInput, Form, Kind, NewLogo, Right};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::api::{
    Body, Call, Deleted, Endpoint, Failure, FieldKind, Fields, Input, Permission, changed_schema,
    encoded, field_schema,
};

/// The ID of the only configuration.
const ID: i64 = 1;

const LOGO: &str = "app_logo";

/// All settings with their values. The core has the list of them.
#[derive(Serialize)]
#[serde(transparent)]
struct Configuration(Map<String, Value>);

impl JsonSchema for Configuration {
    fn schema_name() -> Cow<'static, str> {
        "ApplicationConfiguration".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let mut properties = Map::new();
        properties.insert("id".into(), json!({ "type": "integer" }));
        for (name, form) in CONFIGURATION {
            let mut schema = match form {
                Form::Logo => json!({ "type": "string", "format": "uri" }),
                _ => field_schema(&kind(form)),
            };
            schema["nullable"] = true.into();
            if let Some(description) = description(form) {
                schema["description"] = description.into();
            }
            properties.insert(name.into(), schema);
        }
        properties.insert(
            "externally_configured_variables".into(),
            json!({
                "type": "array",
                "items": { "type": "string" },
                "description": "The names of the variables `PAPERLESS_…` that are set in the \
                                environment or in the configuration file",
            }),
        );
        let names: Vec<_> = properties.keys().cloned().collect();
        let schema = json!({ "type": "object", "required": names, "properties": properties });
        Schema::try_from(schema).unwrap_or_default()
    }
}

fn description(form: Form) -> Option<&'static str> {
    Some(match form {
        Form::Secret => "Only asterisks, if there is a secret",
        Form::Arguments | Form::Mapping => "A text with a JSON object",
        Form::Logo => "The address of the logo that is saved here",
        _ => return None,
    })
}

/// How the description of the API names a setting.
fn kind(form: Form) -> FieldKind {
    match form {
        Form::Choice(words) => FieldKind::Word(words.into()),
        Form::Count { .. } => FieldKind::Number,
        Form::Decimal { .. } => FieldKind::Decimal,
        Form::Boolean => FieldKind::Boolean,
        Form::Words { longest } => FieldKind::Text {
            longest: Some(longest),
        },
        Form::Address | Form::Secret | Form::Arguments | Form::Mapping => {
            FieldKind::Text { longest: None }
        }
        Form::Logo => FieldKind::File,
    }
}

/// Somebody without the right to read learns only that the change is saved.
#[derive(Serialize)]
#[serde(untagged)]
enum Changed {
    Shown(Configuration),
    Hidden { id: i64 },
}

impl JsonSchema for Changed {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        "ChangedApplicationConfiguration".into()
    }

    fn json_schema(schemas: &mut SchemaGenerator) -> Schema {
        changed_schema(&schemas.subschema_for::<Configuration>())
    }
}

impl Input for ConfigurationInput {
    fn name() -> String {
        "ApplicationConfiguration".into()
    }

    /// The core checks the values. It has to know all of them anyway, because an
    /// existing installation brings its own.
    fn read(fields: &mut Fields<'_>) -> Self {
        let mut values = BTreeMap::new();
        for (name, form) in CONFIGURATION {
            let field = fields.field(name);
            // `PUT` keeps all others that are missing.
            let field = match form {
                Form::Arguments | Form::Mapping => field.required(),
                _ => field,
            };
            if let Some(value) = field.unchecked(kind(form)) {
                values.insert(name, value);
            }
        }
        Self { values, logo: None }
    }
}

pub(super) fn endpoints() -> [Endpoint<Call>; 2] {
    let list = Endpoint::new("config/", Permission::ByMethod(Kind::Configuration))
        .get("list", async |call| Ok(Json([shown(&call).await?])));
    let one = Endpoint::new("config/{id}/", Permission::ByMethod(Kind::Configuration))
        .get("retrieve", read)
        .put("update", change)
        .patch("partial_update", change)
        .delete("destroy", reset);
    [list, one]
}

async fn read(call: Call) -> Result<Json<Configuration>, Failure> {
    find(&call)?;
    Ok(Json(shown(&call).await?))
}

async fn change(call: Call, body: Body<ConfigurationInput>) -> Result<Json<Changed>, Failure> {
    find(&call)?;
    let (mut input, file) = body.read_with_small_file(&call.request, LOGO).await?;
    input.logo = file.map(|file| NewLogo {
        name: file.name,
        content: file.content.into(),
    });
    // A client that changes another setting sends the address of the logo back.
    if let Some(Value::String(sent)) = input.values.get(LOGO)
        && current_logo(&call).await?.as_ref() == Some(sent)
    {
        input.values.remove(LOGO);
    }
    let imports = &call.request.state.imports;
    imports.change_configuration(&call.actor, input).await?;
    let may_read = call.actor.may(Right::To(Action::View, Kind::Configuration));
    Ok(Json(match may_read {
        true => Changed::Shown(shown(&call).await?),
        false => Changed::Hidden { id: ID },
    }))
}

async fn reset(call: Call) -> Result<Deleted, Failure> {
    find(&call)?;
    let imports = &call.request.state.imports;
    imports.reset_configuration(&call.actor).await?;
    Ok(Deleted)
}

fn find(call: &Call) -> Result<(), Failure> {
    match call.request.id()? {
        ID => Ok(()),
        _ => Err(Failure::not_found()),
    }
}

async fn shown(call: &Call) -> Result<Configuration, Failure> {
    let state = &call.request.state;
    let mut object = Map::new();
    object.insert("id".into(), ID.into());
    for (name, value) in state.archive.configuration(&call.actor).await? {
        let value = match (name, value) {
            (LOGO, Value::String(path)) => logo_address(call, &path)?.into(),
            (_, value) => value,
        };
        object.insert(name.into(), value);
    }
    let variables = state.settings.variables.clone();
    object.insert("externally_configured_variables".into(), variables.into());
    Ok(Configuration(object))
}

async fn current_logo(call: &Call) -> Result<Option<String>, Failure> {
    let appearance = call.request.state.archive.appearance().await?;
    let path = appearance.logo;
    path.map(|path| logo_address(call, &path)).transpose()
}

/// The complete address of a path below the media folder.
fn logo_address(call: &Call, path: &str) -> Result<String, Failure> {
    let path = path.split('/').map(encoded).collect::<Vec<_>>().join("/");
    Ok(format!("{}/{path}", call.request.origin()?))
}
