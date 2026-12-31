//! The application configuration. There is exactly one, so its list always has
//! one object.

use std::borrow::Cow;
use std::collections::BTreeMap;

use axum::Json;
use depaper_core::{
    Action, CONFIGURATION, ConfigurationInput, Form, InUse, Kind, NewLogo, Right, ValueSource,
    has_effect, variable,
};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Serialize;
use serde_json::{Map, Number, Value, json};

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

    fn json_schema(schemas: &mut SchemaGenerator) -> Schema {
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
        properties.insert(
            "settings_in_use".into(),
            json!({
                "type": "object",
                "additionalProperties": schemas.subschema_for::<SettingInUse>(),
                "description": "Only Depaper has this. For each setting above, which value \
                                counts now and where it comes from",
            }),
        );
        let names: Vec<_> = properties.keys().cloned().collect();
        let schema = json!({ "type": "object", "required": names, "properties": properties });
        Schema::try_from(schema).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Source {
    Configuration,
    Environment,
    Default,
    UserArgs,
}

#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(inline)]
enum Plain {
    Truth(bool),
    Number(Number),
    Text(String),
}

/// What the next document or the next page gets
#[derive(Serialize, JsonSchema)]
struct SettingInUse {
    /// The environment variable that counts if nothing is saved
    variable: String,
    /// False if Depaper only stores the setting, for a function that comes later. The two
    /// fields below are null then
    has_effect: bool,
    /// `configuration` for a value that is saved here, `environment`, `default`, or `user_args`
    /// for an option in `user_args`, which wins over the setting
    source: Option<Source>,
    /// Null if there is no value, and for `user_args` and `app_logo`. The options can have the
    /// password of a service
    value: Option<Plain>,
    /// Why the worker uses local OCR. Present only for an inactive remote OCR engine.
    #[serde(skip_serializing_if = "Option::is_none")]
    inactive_reason: Option<&'static str>,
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
    imports
        .change_configuration_with_models(&call.actor, input, &call.request.state.settings.models)
        .await?;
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
    let has = |names: &[String], name: &str| names.iter().any(|one| one == name);
    let settings = &state.settings;
    let is_set =
        |name: &str| has(&settings.variables, name) && !has(&settings.without_effect, name);
    let mut snapshot = state
        .imports
        .configuration_in_use(&call.actor, is_set)
        .await?;
    settings.models.describe(&mut snapshot);
    for (name, value) in snapshot.values {
        let value = match (name, value) {
            (LOGO, Value::String(path)) => logo_address(call, &path)?.into(),
            (_, value) => value,
        };
        object.insert(name.into(), value);
    }
    let variables = state.settings.variables.clone();
    object.insert("externally_configured_variables".into(), variables.into());
    let title = object["app_title"]
        .as_str()
        .filter(|title| !title.is_empty())
        .map(str::to_owned);
    let title = title.or_else(|| settings.app_title.clone());
    let effective = in_use(
        &snapshot.in_use,
        title,
        settings.app_logo.is_some(),
        snapshot.remote_ocr_inactive,
    );
    object.insert("settings_in_use".into(), effective);
    Ok(Configuration(object))
}

fn in_use(
    found: &BTreeMap<&str, InUse>,
    title: Option<String>,
    has_logo: bool,
    remote_ocr_inactive: Option<&'static str>,
) -> Value {
    let settings = CONFIGURATION.map(|(name, _)| {
        let InUse { source, value } = match found.get(name) {
            Some(found) => found.clone(),
            None => InUse {
                source: ValueSource::Default,
                value: Value::Null,
            },
        };
        // An empty variable is set and names nothing.
        let is_empty = match name {
            "app_title" => title.is_none(),
            LOGO => !has_logo,
            _ => false,
        };
        let source = match source {
            ValueSource::Configuration => Source::Configuration,
            ValueSource::Environment if !is_empty => Source::Environment,
            ValueSource::Environment | ValueSource::Default => Source::Default,
            ValueSource::Arguments => Source::UserArgs,
        };
        let setting = SettingInUse {
            variable: variable(name),
            has_effect: has_effect(name),
            inactive_reason: if name == "remote_ocr_engine" {
                remote_ocr_inactive
            } else {
                None
            },
            source: has_effect(name).then_some(source),
            value: match value {
                _ if name == "app_title" => title.clone().map(Plain::Text),
                Value::Bool(value) => Some(Plain::Truth(value)),
                Value::Number(value) => Some(Plain::Number(value)),
                Value::String(value) => Some(Plain::Text(value)),
                _ => None,
            },
        };
        (name.to_owned(), json!(setting))
    });
    Value::Object(settings.into_iter().collect())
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
