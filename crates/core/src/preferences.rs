//! What a user has chosen in the interface, and how the installation presents
//! itself.

use std::collections::BTreeSet;

use depaper_database::Connection;
use depaper_database::sea_query::{Alias, Expr, ExprTrait, LockType, OnConflict, Order, Query};
use serde_json::{Map, Value, json};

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
        let Some(user) = actor.user_id() else {
            return Ok(Map::new());
        };
        let mut connection = self.database().connection().await?;
        stored(&mut connection, user, None).await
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
        self.database().writer().await?.execute(&save).await?;
        Ok(())
    }

    /// Remember the first version without replacing concurrent changes from other clients.
    pub async fn record_first_visit(&self, actor: &Actor) -> Result<(), Error> {
        let user = actor.user_id().ok_or(Error::NotFound)?;
        let mut transaction = self.database().begin().await?;
        let mut preferences = locked(&mut transaction, user).await?;
        let news = object_at(&mut preferences, "whats_new");
        let last = news.get("last_seen_version").and_then(Value::as_str);
        if last.is_none_or(str::is_empty) {
            news.insert("last_seen_version".into(), env!("CARGO_PKG_VERSION").into());
            write(&mut transaction, user, preferences).await?;
        }
        transaction.commit().await?;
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
    change_all(connection, "permissions", |permissions| {
        remove(permissions, holder, id)
    })
    .await
}

/// The object with the lists of views.
const VIEWS: &str = "saved_views";

/// Where a user can show a saved view. The names are the ones of the lists in
/// the preferences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shelf {
    Dashboard,
    Sidebar,
}

impl Shelf {
    fn list(self) -> &'static str {
        match self {
            Self::Dashboard => "dashboard_views_visible_ids",
            Self::Sidebar => "sidebar_views_visible_ids",
        }
    }
}

/// The IDs of the views that a user shows on the dashboard and in the sidebar.
/// Some of them can be hidden from the user now, or gone.
#[derive(Debug, Default)]
pub(crate) struct ShownViews {
    pub dashboard: BTreeSet<i64>,
    pub sidebar: BTreeSet<i64>,
}

impl ShownViews {
    pub async fn read(connection: &mut Connection, user: i64) -> Result<Self, Error> {
        let preferences = stored(connection, user, None).await?;
        let list = |shelf: Shelf| {
            let ids = preferences
                .get(VIEWS)
                .and_then(|views| views.get(shelf.list()));
            let ids = ids.and_then(Value::as_array).into_iter().flatten();
            ids.filter_map(as_id).collect()
        };
        Ok(Self {
            dashboard: list(Shelf::Dashboard),
            sidebar: list(Shelf::Sidebar),
        })
    }
}

/// Puts a view on these shelves of a user, or takes it away. All other entries
/// stay, also the ones of views that the user cannot see now.
pub(crate) async fn show_view(
    connection: &mut Connection,
    user: i64,
    view: i64,
    shelves: &[(Shelf, bool)],
) -> Result<(), Error> {
    if shelves.is_empty() {
        return Ok(());
    }
    let mut preferences = locked(connection, user).await?;
    let views = object_at(&mut preferences, VIEWS);
    for (shelf, is_shown) in shelves {
        let list = views.entry(shelf.list()).or_insert_with(|| json!([]));
        if !list.is_array() {
            *list = json!([]);
        }
        let Some(ids) = list.as_array_mut() else {
            continue;
        };
        match is_shown {
            true if ids.iter().any(|id| as_id(id) == Some(view)) => {}
            true => ids.push(view.into()),
            false => ids.retain(|id| as_id(id) != Some(view)),
        }
    }
    write(connection, user, preferences).await
}

/// Takes a deleted view out of the lists of all users.
pub(crate) async fn forget_view(connection: &mut Connection, view: i64) -> Result<(), Error> {
    change_all(connection, VIEWS, |views| {
        let mut has_changed = false;
        let lists = [
            Shelf::Dashboard.list(),
            Shelf::Sidebar.list(),
            "dashboard_views_sort_order",
            "sidebar_views_sort_order",
        ];
        for name in lists {
            if let Some(Value::Array(ids)) = views.get_mut(name) {
                let before = ids.len();
                ids.retain(|id| as_id(id) != Some(view));
                has_changed |= ids.len() != before;
            }
        }
        has_changed
    })
    .await
}

/// Some clients write numbers as texts.
fn as_id(value: &Value) -> Option<i64> {
    let of_text = || value.as_str().and_then(|text| text.parse().ok());
    value.as_i64().or_else(of_text)
}

/// The object with this name in another one. Something else gives way to it.
fn object_at<'a>(
    preferences: &'a mut Map<String, Value>,
    name: &str,
) -> &'a mut Map<String, Value> {
    let value = preferences.entry(name).or_insert_with(|| json!({}));
    if !value.is_object() {
        *value = json!({});
    }
    value.as_object_mut().expect("it is an object now")
}

async fn locked(connection: &mut Connection, user: i64) -> Result<Map<String, Value>, Error> {
    // Two requests can both find no row. So everybody makes sure that there is
    // one, and then waits for its lock.
    let row = Query::insert()
        .into_table(Alias::new(TABLE))
        .columns(["user_id", "settings"].map(Alias::new))
        .values_panic([user.into(), "{}".into()])
        .on_conflict(
            OnConflict::column(Alias::new("user_id"))
                .do_nothing_on([Alias::new("user_id")])
                .to_owned(),
        )
        .take();
    connection.execute(&row).await?;
    stored(connection, user, Some(LockType::Update)).await
}

pub(crate) async fn stored(
    connection: &mut Connection,
    user: i64,
    lock: Option<LockType>,
) -> Result<Map<String, Value>, Error> {
    let mut stored = Query::select()
        .column(Alias::new("settings"))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .take();
    if let Some(lock) = lock {
        stored.lock(lock);
    }
    let stored: Option<(String,)> = connection.fetch_optional(&stored).await?;
    Ok(stored.map(|(text,)| object(&text)).unwrap_or_default())
}

async fn write(
    connection: &mut Connection,
    user: i64,
    preferences: Map<String, Value>,
) -> Result<(), Error> {
    let update = Query::update()
        .table(Alias::new(TABLE))
        .value(
            Alias::new("settings"),
            Value::Object(preferences).to_string(),
        )
        .and_where(Expr::col(Alias::new("user_id")).eq(user))
        .take();
    connection.execute(&update).await?;
    Ok(())
}

/// Changes the object with this name in the preferences of all users who have
/// one. `change` says whether something is different. The locks follow the order
/// of the users, so two of these changes do not wait for each other.
async fn change_all(
    connection: &mut Connection,
    name: &str,
    change: impl Fn(&mut Map<String, Value>) -> bool,
) -> Result<(), Error> {
    let affected = Query::select()
        .columns(["user_id", "settings"].map(Alias::new))
        .from(Alias::new(TABLE))
        .and_where(Expr::col(Alias::new("settings")).like(format!("%\"{name}\"%")))
        .order_by(Alias::new("user_id"), Order::Asc)
        .take();
    let apply = |preferences: &mut Map<String, Value>| {
        preferences
            .get_mut(name)
            .and_then(Value::as_object_mut)
            .is_some_and(&change)
    };
    for (user, text) in connection.fetch_all::<(i64, String)>(&affected).await? {
        if !apply(&mut object(&text)) {
            continue;
        }
        // The user may have saved new settings since the scan. Use the
        // current row, and leave it gone if it was deleted.
        let mut preferences = stored(connection, user, Some(LockType::Update)).await?;
        if apply(&mut preferences) {
            write(connection, user, preferences).await?;
        }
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
