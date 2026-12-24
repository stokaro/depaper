//! What a user has chosen in the interface, and how the installation presents
//! itself.

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, OnConflict, Query};
use serde_json::{Map, Value};

use crate::{Actor, Archive, Error};

const TABLE: &str = "depaper_user_preferences";

/// The parts of the application configuration that every user can see. An
/// administrator saved them in the interface, and they win over the
/// environment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    pub title: Option<String>,
    /// A path below the media folder, for example `logo/logo.png`.
    pub logo: Option<String>,
    pub remote_ocr_mode: Option<String>,
}

impl Archive {
    /// The object that the clients of this user saved. Depaper does not know
    /// all of its keys.
    pub async fn preferences(&self, actor: &Actor) -> Result<Map<String, Value>, Error> {
        let mut connection = self.database().connection().await?;
        let stored = Query::select()
            .column(Alias::new("settings"))
            .from(Alias::new(TABLE))
            .and_where(Expr::col(Alias::new("user_id")).eq(actor.user_id()))
            .take();
        let stored: Option<(String,)> = connection.fetch_optional(&stored).await?;
        Ok(stored.map(|(text,)| object(&text)).unwrap_or_default())
    }

    /// Replaces the complete object.
    pub async fn save_preferences(
        &self,
        actor: &Actor,
        preferences: Map<String, Value>,
    ) -> Result<(), Error> {
        let user = actor.user_id().ok_or(Error::NotFound)?;
        let save = Query::insert()
            .into_table(Alias::new(TABLE))
            .columns(["user_id", "settings"].map(Alias::new))
            .values_panic([user.into(), Value::Object(preferences).to_string().into()])
            .on_conflict(
                OnConflict::column(Alias::new("user_id"))
                    .update_column(Alias::new("settings"))
                    .to_owned(),
            )
            .take();
        self.database().connection().await?.execute(&save).await?;
        Ok(())
    }

    pub async fn appearance(&self) -> Result<Appearance, Error> {
        let mut connection = self.database().connection().await?;
        let names = ["app_title", "app_logo", "remote_ocr_mode"];
        let stored = Query::select()
            .columns(["name", "value"].map(Alias::new))
            .from(Alias::new("depaper_configuration"))
            .and_where(Expr::col(Alias::new("name")).is_in(names))
            .take();
        let mut appearance = Appearance::default();
        for (name, value) in connection.fetch_all::<(String, String)>(&stored).await? {
            let text = match serde_json::from_str(&value) {
                Ok(Value::String(text)) if !text.is_empty() => Some(text),
                _ => None,
            };
            match name.as_str() {
                "app_title" => appearance.title = text,
                "app_logo" => appearance.logo = text,
                _ => appearance.remote_ocr_mode = text,
            }
        }
        Ok(appearance)
    }
}

/// An old installation can have something else than an object, which stopped its
/// interface. It counts as empty.
fn object(text: &str) -> Map<String, Value> {
    serde_json::from_str(text).unwrap_or_default()
}

/// Whoever a user can choose for new objects.
#[derive(Clone, Copy)]
pub(crate) enum Holder {
    User,
    Group,
}

/// Removes a deleted user or group from the permissions that all users have
/// chosen for new objects. Otherwise every new object would get an error.
pub(crate) async fn forget(
    connection: &mut Connection,
    holder: Holder,
    id: i64,
) -> Result<(), Error> {
    let affected = Query::select()
        .columns(["user_id", "settings"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("settings")).like("%\"permissions\"%"))
        .order_by(
            Alias::new("user_id"),
            depaper_database::sea_query::Order::Asc,
        )
        .lock(LockType::Update)
        .take();
    for (user, text) in connection.fetch_all::<(i64, String)>(&affected).await? {
        let mut preferences = object(&text);
        let permissions = preferences.get_mut("permissions");
        let Some(permissions) = permissions.and_then(Value::as_object_mut) else {
            continue;
        };
        if !remove(permissions, holder, id) {
            continue;
        }
        let update = Query::update()
            .table(Alias::new(TABLE))
            .value(
                Alias::new("settings"),
                Value::Object(preferences).to_string(),
            )
            .and_where(Expr::col(Alias::new("user_id")).eq(user))
            .take();
        connection.execute(&update).await?;
    }
    Ok(())
}

/// Returns whether something has changed.
fn remove(permissions: &mut Map<String, Value>, holder: Holder, id: i64) -> bool {
    let is_deleted = |value: &Value| value.as_i64() == Some(id);
    let mut has_changed = false;
    let lists = match holder {
        Holder::User => {
            // Without the key, new objects belong to their author. Null would
            // mean that they have no owner, and everybody could see them.
            if permissions.get("default_owner").is_some_and(is_deleted) {
                permissions.remove("default_owner");
                has_changed = true;
            }
            ["default_view_users", "default_edit_users"]
        }
        Holder::Group => ["default_view_groups", "default_edit_groups"],
    };
    for name in lists {
        if let Some(Value::Array(ids)) = permissions.get_mut(name) {
            let before = ids.len();
            ids.retain(|value| !is_deleted(value));
            has_changed |= ids.len() != before;
        }
    }
    has_changed
}
