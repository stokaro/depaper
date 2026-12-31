//! The first answer that a client asks for: who the user is, what the user may
//! do, how the server is configured, and the preferences that clients have
//! saved.

use axum::Json;
use depaper_config::Proxy;
use depaper_core::{Kind, RUNNING_PARTS};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::second_factor::Nothing;
use crate::api::{
    Body, Call, Endpoint, Failure, Fields, Input, Permission, REFERENCE_VERSION, WithCookie,
};

#[derive(Serialize, JsonSchema)]
struct UiSettings {
    user: Myself,
    /// The preferences of the user, and the values of the server
    settings: Map<String, Value>,
    /// Codes such as `view_document`, with the ones of the groups
    permissions: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
struct Myself {
    id: i64,
    username: String,
    is_staff: bool,
    is_superuser: bool,
    /// IDs of groups
    groups: Vec<i64>,
    /// It is missing if the user has none.
    #[serde(skip_serializing_if = "String::is_empty")]
    first_name: String,
    /// It is missing if the user has none.
    #[serde(skip_serializing_if = "String::is_empty")]
    last_name: String,
}

struct Preferences(Option<Map<String, Value>>);

impl Input for Preferences {
    fn name() -> String {
        "UiSettings".into()
    }

    fn read(fields: &mut Fields<'_>) -> Self {
        Self(fields.field("settings").required().any_object())
    }
}

#[derive(Serialize, JsonSchema)]
struct Saved {
    success: bool,
}

pub(super) fn endpoint() -> Endpoint<Call> {
    Endpoint::new("ui_settings/", Permission::ByMethod(Kind::UiSettings))
        .get("retrieve", read)
        .post("create", save)
}

pub(super) fn first_visit() -> Endpoint<Call> {
    Endpoint::new(
        "ui_settings/first_visit/",
        Permission::ByMethod(Kind::UiSettings),
    )
    .post("first_visit", initialize)
}

async fn initialize(call: Call, _: Body<Nothing>) -> Result<Json<Saved>, Failure> {
    call.request
        .state
        .archive
        .record_first_visit(&call.actor)
        .await?;
    Ok(Json(Saved { success: true }))
}

async fn save(call: Call, body: Body<Preferences>) -> Result<WithCookie<Json<Saved>>, Failure> {
    let mut cookie = None;
    // A wrong content does not get here, so the stored object stays.
    if let Preferences(Some(mut preferences)) = body.read(&call.request).await? {
        crate::mail_oauth::remove_links(&mut preferences);
        let state = &call.request.state;
        let language = preferences.get("language").and_then(Value::as_str);
        cookie = language.and_then(|code| state.cookies.new_language(code, state.base()));
        let archive = &state.archive;
        archive.save_preferences(&call.actor, preferences).await?;
    }
    Ok(WithCookie(Json(Saved { success: true }), cookie))
}

async fn read(call: Call) -> Result<WithCookie<Json<UiSettings>>, Failure> {
    let state = &call.request.state;
    let archive = &state.archive;
    let user = archive.own_account(&call.actor).await?;
    let mut settings = archive.preferences(&call.actor).await?;
    // The interface asks for this first, so the errors after it have the same
    // language as its texts, also in a browser that is new to the user.
    let language = settings.get("language").and_then(Value::as_str);
    let cookie = language.and_then(|code| {
        let cookies = &state.cookies;
        cookies.missing_language(code, state.base(), call.headers())
    });
    add_own_values(&call, &mut settings).await?;
    crate::mail_oauth::offers(&call, &mut settings).await?;
    let content = Json(UiSettings {
        user: Myself {
            id: user.id,
            username: user.username,
            is_staff: user.is_staff,
            is_superuser: user.is_superuser,
            groups: user.groups,
            first_name: user.first_name,
            last_name: user.last_name,
        },
        settings,
        permissions: call.actor.codes(),
    });
    Ok(WithCookie(content, cookie))
}

/// The address of this server for everybody, with the base path, if an
/// administrator has set it.
fn public_address(proxy: &Proxy) -> Option<String> {
    let origin = proxy.url.as_ref()?.origin().ascii_serialization();
    Some(origin + proxy.base_path.as_str())
}

/// Adds the values of the server. They win over a stored key with the same
/// name, because clients send back everything that they got.
async fn add_own_values(call: &Call, settings: &mut Map<String, Value>) -> Result<(), Failure> {
    let state = &call.request.state;
    let own = &state.settings;
    let appearance = state.archive.appearance().await?;
    let (active, ocr_mode) = state.imports.remote_ocr_status().await?;
    let values = json!({
        "version": REFERENCE_VERSION,
        "depaper_version": env!("CARGO_PKG_VERSION"),
        "app_title": appearance.title.as_ref().or(own.app_title.as_ref()),
        "app_logo": state.logo(appearance.logo.as_deref()),
        "trash_delay": own.trash_delay,
        // Without the regular job, nothing leaves the trash after these days.
        "trash_cleanup_enabled": own.empties_trash,
        // A search counts its days there, and the clock of a client can be in another zone.
        "time_zone": own.time_zone.iana_name(),
        "auditlog_enabled": own.keeps_history,
        "email_enabled": own.mail.is_configured(),
        // Workflows can have more, and a client has to say that it does not run.
        "workflow_parts": {
            "triggers": RUNNING_PARTS.triggers,
            "actions": RUNNING_PARTS.actions,
            "skip_at_start": true,
            "approved_suggestions": state.archive.approved_workflows(&call.actor).await?,
        },
        "zone_ocr": true,
        // For the addresses that users give to others. The one in the browser of a
        // user can be good only at home.
        "public_address": public_address(&own.proxy),
        "remote_ocr": { "configured": active, "mode": ocr_mode },
        "ai_enabled": own.models.enabled(&state.archive).await?,
    });
    if let Value::Object(values) = values {
        settings.extend(values);
    }
    // Local consent for the two destinations is independent of suggestions.
    settings.remove("ai_chat_enabled");
    if own.models.chat_enabled(&state.archive).await? {
        settings.insert("ai_chat_enabled".into(), json!(true));
    }
    // The user has a choice of their own next to the one of the server.
    let update_check = settings
        .entry("update_checking")
        .or_insert_with(|| json!({}));
    if !update_check.is_object() {
        *update_check = json!({});
    }
    update_check["backend_setting"] = match own.update_check {
        Some(is_on) => is_on.into(),
        None => "default".into(),
    };
    Ok(())
}
