//! The own account of a user, see `docs/profile.md`.

use std::borrow::Cow;

use axum::Json;
use depaper_core::ProfileInput;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Serialize, Serializer};
use serde_json::{Map, Value, json};

use super::second_factor::Nothing;
use super::users::{HIDDEN_PASSWORD, new_password};
use crate::api::{
    ApiRequest, Body, Call, Endpoint, Failure, Fields, Input, Parameter, Permission, is_wanted,
};
use crate::sign_up::confirm_later;

const TOKEN: &str = "auth_token";
const HAS_TOKEN: &str = "has_auth_token";

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Profile")]
struct ProfileJson {
    email: String,
    /// Always the same text. A client can send it back without an effect.
    password: &'static str,
    first_name: String,
    last_name: String,
    /// The API token, or null if the user has none
    auth_token: Option<String>,
    /// Whether there is a token, for a client that does not need the token itself. Only if
    /// `fields` names it
    #[serde(skip_serializing_if = "Option::is_none")]
    has_auth_token: Option<bool>,
    social_accounts: Vec<Link>,
    /// False for an account that an identity provider has created
    has_usable_password: bool,
    /// Whether this installation accepts password sign-in in a browser.
    /// Only returned when requested by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    password_sign_in_enabled: Option<bool>,
    is_mfa_enabled: bool,
}

#[derive(Serialize, JsonSchema)]
#[schemars(rename = "LinkedAccount")]
struct Link {
    id: i64,
    /// The name of the provider in the settings
    provider: String,
    /// What the person is called there
    name: String,
}

/// An identity provider that the user can link.
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "IdentityProvider")]
struct Provider {
    name: String,
    /// Begins the link
    login_url: String,
}

/// The fields that the client wants. An API token should not lie around in a program that
/// does not need it.
struct Chosen(Map<String, Value>);

impl Serialize for Chosen {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl JsonSchema for Chosen {
    fn schema_name() -> Cow<'static, str> {
        ProfileJson::schema_name()
    }

    fn json_schema(schemas: &mut SchemaGenerator) -> Schema {
        ProfileJson::json_schema(schemas)
    }
}

impl Input for ProfileInput {
    fn name() -> String {
        "ProfileInput".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self {
            email: fields.field("email").email_or_empty(),
            password: new_password(fields),
            first_name: fields.field("first_name").text_or_empty(150),
            last_name: fields.field("last_name").text_or_empty(150),
        }
    }
}

struct WhichLink(Option<i64>);

impl Input for WhichLink {
    fn name() -> String {
        "LinkedAccountId".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self(fields.field("id").required().id())
    }
}

pub(super) fn endpoints() -> [Endpoint<Call>; 4] {
    let fields = || {
        let text = "Only these fields, with commas between them. Without `auth_token`, the \
                    answer does not have the token. Name `has_auth_token` or `password_sign_in_enabled` \
                    explicitly to request it";
        vec![Parameter::text("fields", text)]
    };
    [
        Endpoint::new("profile/", Permission::SignedIn)
            .get("retrieve", read)
            .parameters(fields())
            .patch("partial_update", change)
            .parameters(fields()),
        Endpoint::new("profile/generate_auth_token/", Permission::SignedIn)
            .post("create", renew_token),
        Endpoint::new("profile/social_account_providers/", Permission::SignedIn)
            .get("list", providers),
        Endpoint::new("profile/disconnect_social_account/", Permission::SignedIn)
            .post("create", unlink),
    ]
}

async fn read(call: Call) -> Result<Json<Chosen>, Failure> {
    let archive = &call.request.state.archive;
    let query = &call.request.query;
    let profile = archive.profile(&call.actor).await?;
    let names_fields = query.get("fields").is_some_and(|fields| !fields.is_empty());
    let asks_for_existence = names_fields && is_wanted(query, HAS_TOKEN);
    let auth_token = match asks_for_existence || is_wanted(query, TOKEN) {
        true => archive.existing_token(&call.actor).await?,
        false => None,
    };
    let links = profile.links.into_iter().map(|link| Link {
        id: link.id,
        provider: link.provider,
        name: link.name,
    });
    let profile = json!(ProfileJson {
        email: profile.user.email,
        password: HIDDEN_PASSWORD,
        first_name: profile.user.first_name,
        last_name: profile.user.last_name,
        has_auth_token: asks_for_existence.then_some(auth_token.is_some()),
        auth_token,
        social_accounts: links.collect(),
        has_usable_password: profile.has_password,
        password_sign_in_enabled: (names_fields && is_wanted(query, "password_sign_in_enabled"))
            .then_some(!call.request.state.settings.sign_in.disable_passwords),
        is_mfa_enabled: profile.user.has_second_factor,
    });
    let Value::Object(mut fields) = profile else {
        unreachable!("a struct is an object");
    };
    fields.retain(|name, _| is_wanted(query, name));
    Ok(Json(Chosen(fields)))
}

async fn change(call: Call, body: Body<ProfileInput>) -> Result<Json<Chosen>, Failure> {
    let input = body.read(&call.request).await?;
    let ApiRequest { state, visit, .. } = &call.request;
    let waiting = state.archive.change_profile(&call.actor, input).await?;
    if let Some(waiting) = waiting {
        confirm_later(state, visit, call.headers(), waiting).await;
    }
    read(call).await
}

async fn renew_token(call: Call, _: Body<Nothing>) -> Result<Json<String>, Failure> {
    let archive = &call.request.state.archive;
    Ok(Json(archive.renew_token(&call.actor).await?))
}

async fn providers(call: Call) -> Result<Json<Vec<Provider>>, Failure> {
    let state = &call.request.state;
    let base = state.base();
    let mut list: Vec<_> = state
        .settings
        .sign_in
        .providers
        .iter()
        .map(|provider| Provider {
            name: provider.name.clone(),
            login_url: format!(
                "{base}/accounts/oidc/{}/login/?process=connect",
                provider.id
            ),
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Json(list))
}

async fn unlink(call: Call, body: Body<WhichLink>) -> Result<Json<i64>, Failure> {
    let WhichLink(link) = body.read(&call.request).await?;
    let link = link.unwrap_or_default();
    let archive = &call.request.state.archive;
    let settings = &call.request.state.settings.sign_in;
    let providers: Vec<_> = settings
        .providers
        .iter()
        .map(|provider| provider.id.as_str())
        .collect();
    archive
        .unlink(&call.actor, link, !settings.disable_passwords, &providers)
        .await?;
    Ok(Json(link))
}
