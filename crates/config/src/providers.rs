//! Provider names in the environment are selectors. Depaper never loads modules.

use std::collections::BTreeSet;
use std::fmt;

use serde_json::Value as Json;

use crate::sources::Values;
use crate::value::JsonObject;
use crate::{Password, Url};

const SETTING: &str = "PAPERLESS_SOCIALACCOUNT_PROVIDERS";
const OPENID: &str = "allauth.socialaccount.providers.openid_connect";
const DISCOVERY: &str = "/.well-known/openid-configuration";

/// A configured provider. The ID is the stable part of the callback address
/// and the name stored on the identity links, even after a change of label.
#[derive(Clone, PartialEq, Eq)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub client_id: String,
    /// Public clients authenticate with PKCE and have no client secret.
    pub secret: Option<Password>,
    pub issuer: String,
    /// A discovery address can describe an issuer with or without a final slash.
    pub discovery_address: bool,
    pub authentication: Option<TokenAuth>,
    pub scopes: Vec<String>,
    pub pkce: bool,
    pub fetch_userinfo: bool,
}

impl fmt::Debug for Provider {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Provider [hidden]")
    }
}

/// How the provider wants the client credentials at the token endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenAuth {
    Basic,
    Post,
}

pub(crate) fn providers(values: &mut Values) -> Vec<Provider> {
    let modules = values
        .get::<Vec<String>>("PAPERLESS_APPS")
        .unwrap_or_default();
    let definitions = values.get::<JsonObject>(SETTING);
    if modules.iter().any(|name| name != OPENID) {
        values.warnings.push("PAPERLESS_APPS contains a module that Depaper cannot load. Only the OpenID Connect provider is supported.".into());
    }
    let Some(definitions) = definitions else {
        return Vec::new();
    };
    if modules.iter().any(|module| {
        module
            .strip_prefix("allauth.socialaccount.providers.")
            .is_some_and(|name| name != "openid_connect" && definitions.0.contains_key(name))
    }) {
        values.problems.push(format!(
            "{SETTING} configures an unsupported sign-in service in PAPERLESS_APPS. Only OpenID Connect is supported."
        ));
        return Vec::new();
    }
    if !modules.iter().any(|name| name == OPENID) {
        return Vec::new();
    }
    let Some(config) = definitions.0.get("openid_connect") else {
        return Vec::new();
    };
    match read(config) {
        Ok(providers) => providers,
        // A provider can contain a client secret. No part of the input
        // belongs in this error, including the JSON parser's explanation.
        Err(why) => {
            values
                .problems
                .push(format!("{SETTING}: openid_connect {why}"));
            Vec::new()
        }
    }
}

fn read(config: &Json) -> Result<Vec<Provider>, &'static str> {
    let apps = config["APPS"].as_array().ok_or("needs an APPS list")?;
    let scopes = match config.get("SCOPE") {
        None => vec!["openid".into(), "profile".into(), "email".into()],
        Some(list) => list
            .as_array()
            .ok_or("needs a list for SCOPE")?
            .iter()
            .map(|scope| {
                required(scope, "needs a nonempty string for each scope").map(String::from)
            })
            .collect::<Result<_, _>>()?,
    };
    let pkce = flag(config, "OAUTH_PKCE_ENABLED", false)?;
    let mut ids = BTreeSet::new();
    let mut providers = Vec::new();
    for app in apps {
        let id = required(&app["provider_id"], "needs a provider_id for each app")?;
        if id.len() > 200
            || matches!(id, "." | "..")
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b))
        {
            return Err("needs a provider_id that fits in one URL segment");
        }
        if !ids.insert(id) {
            return Err("has the same provider_id twice");
        }
        let settings = &app["settings"];
        let server = required(&settings["server_url"], "needs settings.server_url")?;
        let issuer = server.strip_suffix(DISCOVERY).unwrap_or(server);
        if !Url::parse(issuer).is_ok_and(|url| {
            matches!(url.scheme(), "https" | "http")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
        }) {
            return Err(
                "needs a server_url with scheme and host and without credentials, query or fragment",
            );
        }
        if settings
            .get("uid_field")
            .is_some_and(|field| field != "sub")
        {
            return Err("requires sub as the identifier of an account");
        }
        let authentication = match settings.get("token_auth_method") {
            None => None,
            Some(method) if method == "client_secret_basic" => Some(TokenAuth::Basic),
            Some(method) if method == "client_secret_post" => Some(TokenAuth::Post),
            _ => {
                return Err(
                    "supports client_secret_basic and client_secret_post for token_auth_method",
                );
            }
        };
        // A public registration explicitly supplies an empty secret. It
        // can only use PKCE and must not ask for password authentication.
        let secret = match app["secret"].as_str() {
            Some("") if pkce && authentication.is_none() => None,
            _ => Some(Password::new(required(
                &app["secret"],
                "needs a secret for each confidential app",
            )?)),
        };
        providers.push(Provider {
            id: id.into(),
            name: required(&app["name"], "needs a name for each app")?.into(),
            client_id: required(&app["client_id"], "needs a client_id for each app")?.into(),
            secret,
            issuer: issuer.into(),
            discovery_address: server.ends_with(DISCOVERY),
            authentication,
            scopes: scopes.clone(),
            pkce,
            fetch_userinfo: flag(settings, "fetch_userinfo", true)?,
        });
    }
    Ok(providers)
}

fn required<'a>(value: &'a Json, problem: &'static str) -> Result<&'a str, &'static str> {
    value
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or(problem)
}

fn flag(config: &Json, name: &str, default: bool) -> Result<bool, &'static str> {
    match config.get(name) {
        None => Ok(default),
        Some(value) => value
            .as_bool()
            .ok_or("needs boolean values for OAUTH_PKCE_ENABLED and fetch_userinfo"),
    }
}
