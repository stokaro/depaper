use std::collections::HashSet;

use depaper_database::sea_query::Value;
use depaper_database::{FromRow, folded, sort_key};

use super::{Copy, kind as kind_of, row};
use crate::Error;
use crate::old::{
    Authenticator, EmailAddress, Group, Membership, Preferences, SocialAccount, Token, User,
};

/// The parts of paperless-ngx v3.6.3 that have permissions. Another program in
/// the same database can have more.
const PARTS: &str = "'account', 'admin', 'auditlog', 'auth', 'authtoken', 'contenttypes', \
     'documents', 'guardian', 'mfa', 'paperless', 'paperless_mail', 'sessions', 'socialaccount'";

#[derive(FromRow)]
struct Permission {
    holder: i64,
    /// Empty for the permissions of another program.
    code: Option<String>,
    /// 0 if the permission or its part does not exist.
    exists: i64,
}

/// All rights of one user or group on one object.
#[derive(FromRow)]
struct Grant {
    object: String,
    /// Empty if the database does not know the kind of the object.
    app: Option<String>,
    model: Option<String>,
    holder: i64,
    /// The rows whose permission does not exist.
    unknown: i64,
    can_view: i64,
    can_change: i64,
    can_delete: i64,
}

impl Copy<'_, '_> {
    pub async fn accounts(&mut self) -> Result<(), Error> {
        let internal = self.internal_users().await?;
        let recovery = matches!(self.credentials, super::Credentials::Recovery);
        let mut locked = std::collections::HashSet::new();
        if recovery {
            let users: Vec<(i64,)> = self
                .old
                .all("SELECT DISTINCT CAST(user_id AS BIGINT) FROM mfa_authenticator".into())
                .await?;
            locked.extend(users.into_iter().map(|(id,)| id));
            tracing::warn!(
                "disabled {} accounts with unavailable second factors",
                locked.len()
            );
        }
        self.each("ORDER BY id", |known, portion, user: User| {
            known.add("user", user.id);
            // The reference creates these two for itself. Nobody can sign in.
            let has_password = !user.password.is_empty() && !user.password.starts_with('!');
            let is_internal = match &internal {
                Some(internal) => internal.contains(&user.id),
                None => {
                    user.username == "AnonymousUser"
                        || (user.username == "consumer" && !has_password)
                }
            };
            let is_person = user.is_active && !is_internal;
            if is_person && user.is_superuser && known.superuser.is_none() {
                known.superuser = Some(user.id);
            }
            portion.add(
                "depaper_users",
                row! {
                    id: user.id,
                    username_sort: sort_key(&user.username),
                    username_fold: folded(&user.username),
                    username: user.username,
                    email: user.email,
                    password_hash: user.password,
                    first_name: user.first_name,
                    last_name: user.last_name,
                    is_active: user.is_active && !locked.contains(&user.id),
                    is_staff: user.is_staff,
                    is_superuser: user.is_superuser,
                    is_internal: is_internal,
                    joined_at: user.date_joined,
                    last_login_at: user.last_login,
                },
            );
            Ok(())
        })
        .await?;
        self.each("ORDER BY id", |known, portion, group: Group| {
            known.add("group", group.id);
            portion.add(
                "depaper_groups",
                row! {
                    id: group.id,
                    name_sort: sort_key(&group.name),
                    name_fold: folded(&group.name),
                    name: group.name,
                },
            );
            Ok(())
        })
        .await?;
        self.each("ORDER BY id", |known, portion, member: Membership| {
            if known.has("user", member.user_id) && known.has("group", member.group_id) {
                portion.add(
                    "depaper_user_groups",
                    row! { user_id: member.user_id, group_id: member.group_id, },
                );
            } else {
                known.leave_out("memberships without a user or a group");
            }
            Ok(())
        })
        .await?;
        self.permissions().await?;
        self.sign_in().await
    }

    async fn permissions(&mut self) -> Result<(), Error> {
        for (holder, old) in [
            ("user", "auth_user_user_permissions"),
            ("group", "auth_group_permissions"),
        ] {
            // Two parts have a permission for their `logentry`, and it is one
            // in the API.
            let sql = format!(
                "SELECT DISTINCT CAST(held.{holder}_id AS BIGINT) AS holder, \
                 CAST(CASE WHEN type.app_label IN ({PARTS}) THEN permission.codename END AS TEXT) \
                 AS code, CAST(CASE WHEN type.id IS NULL THEN 0 ELSE 1 END AS BIGINT) AS \"exists\" \
                 FROM {old} AS held \
                 LEFT JOIN auth_permission AS permission ON permission.id = held.permission_id \
                 LEFT JOIN django_content_type AS type ON type.id = permission.content_type_id \
                 ORDER BY 1, 2, 3"
            );
            self.each_of(sql, |known, portion, permission: Permission| {
                if permission.exists == 0 {
                    known.leave_out("users or groups with permissions that do not exist");
                    return Ok(());
                }
                let Some(code) = permission.code else {
                    known.leave_out("users or groups with permissions of another program");
                    return Ok(());
                };
                if !known.has(holder, permission.holder) {
                    known.leave_out("permissions without a user or a group");
                } else {
                    let code = Value::from(code);
                    let id = Value::from(permission.holder);
                    match holder {
                        "user" => portion.add(
                            "depaper_user_permissions",
                            [("user_id", id), ("code", code)],
                        ),
                        _ => portion.add(
                            "depaper_group_permissions",
                            [("group_id", id), ("code", code)],
                        ),
                    }
                }
                Ok(())
            })
            .await?;
        }
        Ok(())
    }

    async fn sign_in(&mut self) -> Result<(), Error> {
        self.each("ORDER BY user_id", |known, portion, old: Preferences| {
            let Some(settings) = old.settings.filter(|text| text != "null") else {
                return Ok(());
            };
            if !known.has("user", old.user_id) {
                known.leave_out("preferences without a user");
            } else if !settings.trim_start().starts_with('{') {
                // The reference ignores them too.
                known.leave_out("preferences of users that are not a JSON object");
            } else {
                portion.add(
                    "depaper_user_preferences",
                    row! { user_id: old.user_id, settings: settings, },
                );
            }
            Ok(())
        })
        .await?;
        self.each("ORDER BY id", |known, portion, address: EmailAddress| {
            if known.has("user", address.user_id) {
                portion.add(
                    "depaper_user_email_addresses",
                    row! {
                        user_id: address.user_id,
                        email: address.email,
                        is_primary: address.primary,
                        is_confirmed: address.verified,
                    },
                );
            } else {
                known.leave_out("mail addresses without a user");
            }
            Ok(())
        })
        .await?;
        self.each("ORDER BY user_id", |known, portion, token: Token| {
            if known.has("user", token.user_id) {
                portion.add(
                    "depaper_api_tokens",
                    row! { user_id: token.user_id, token: token.key, created_at: token.created, },
                );
            } else {
                known.leave_out("API tokens without a user");
            }
            Ok(())
        })
        .await?;
        let credentials = self.credentials;
        self.each("ORDER BY id", |known, portion, factor: Authenticator| {
            if matches!(credentials, super::Credentials::Recovery) {
                return Ok(());
            }
            if !matches!(factor.kind.as_str(), "totp" | "recovery_codes") {
                known.leave_out("second factors of another type than TOTP and recovery codes");
            } else if known.has("user", factor.user_id) {
                portion.add(
                    "depaper_second_factors",
                    row! {
                        user_id: factor.user_id,
                        kind: factor.kind,
                        secret: credentials.open("mfa.authenticator",factor.id,"data",factor.data)?,
                        created_at: factor.created_at,
                        last_used_at: factor.last_used_at,
                    },
                );
            } else {
                known.leave_out("second factors without a user");
            }
            Ok(())
        })
        .await?;
        self.each("ORDER BY id", |known, portion, account: SocialAccount| {
            if known.has("user", account.user_id) {
                portion.add(
                    "depaper_social_accounts",
                    row! {
                        id: account.id,
                        user_id: account.user_id,
                        provider: account.provider,
                        provider_uid: account.uid,
                        details: credentials.open("socialaccount.socialaccount",account.id,"extra_data",account.extra_data)?,
                        linked_at: account.date_joined,
                        last_login_at: account.last_login,
                    },
                );
            } else {
                known.leave_out("social accounts without a user");
            }
            Ok(())
        })
        .await?;
        let sql = "SELECT count(*) FROM socialaccount_socialapp".to_owned();
        let (providers,) = self.old.all::<(i64,)>(sql).await?[0];
        for _ in 0..providers {
            self.known.leave_out(
                "identity providers in the database, use PAPERLESS_SOCIALACCOUNT_PROVIDERS",
            );
        }
        Ok(())
    }

    /// Rights on single objects. All objects must be there before.
    pub async fn grants(&mut self) -> Result<(), Error> {
        for (holder, old) in [
            ("user", "guardian_userobjectpermission"),
            ("group", "guardian_groupobjectpermission"),
        ] {
            let right = |name: &str| {
                format!(
                    "CAST(max(CASE WHEN CAST(permission.codename AS TEXT) = \
                     '{name}_' || CAST(type.model AS TEXT) THEN 1 ELSE 0 END) AS BIGINT) \
                     AS can_{name}"
                )
            };
            let sql = format!(
                "SELECT CAST(held.object_pk AS TEXT) AS object, CAST(type.app_label AS TEXT) AS app, \
                 CAST(type.model AS TEXT) AS model, CAST(held.{holder}_id AS BIGINT) AS holder, \
                 CAST(count(*) - count(permission.id) AS BIGINT) AS unknown, {}, {}, {} \
                 FROM {old} AS held \
                 LEFT JOIN auth_permission AS permission ON permission.id = held.permission_id \
                 LEFT JOIN django_content_type AS type ON type.id = held.content_type_id \
                 GROUP BY held.object_pk, type.app_label, type.model, held.{holder}_id",
                right("view"),
                right("change"),
                right("delete"),
            );
            // Two texts can be the same number.
            let mut seen = HashSet::new();
            self.each_of(sql, |known, portion, grant: Grant| {
                for _ in 0..grant.unknown {
                    known.leave_out("permissions on objects, where the permission does not exist");
                }
                if grant.unknown > 0 && grant.can_view + grant.can_change + grant.can_delete == 0 {
                    return Ok(());
                }
                let kind = grant.app.zip(grant.model);
                let kind = kind.and_then(|(app, model)| kind_of(&app, &model));
                let object = kind.zip(grant.object.parse::<i64>().ok());
                if object.is_some_and(|(kind, id)| {
                    kind == "document" && known.document(id).is_some_and(|(_, file)| file.is_some())
                }) {
                    // In Depaper, a right counts for the whole document.
                    known.leave_out("permissions on single versions");
                    return Ok(());
                }
                let object = object
                    .filter(|(kind, id)| known.has(kind, *id) && known.has(holder, grant.holder))
                    .filter(|(kind, id)| seen.insert((*kind, *id, grant.holder)));
                let Some((kind, id)) = object else {
                    known.leave_out("permissions on objects that do not exist");
                    return Ok(());
                };
                // Without the right to view, the other one has no effect.
                if grant.can_delete == 1 && grant.can_view == 1 {
                    let kind = kind.replace('_', " ");
                    let right = format!("{holder} {} for {kind} {id}", grant.holder);
                    known.rights_to_delete.push(right);
                }
                let id = Value::from(id);
                let [can_view, can_change, can_delete] =
                    [grant.can_view, grant.can_change, grant.can_delete]
                        .map(|n| Value::from(n == 1));
                let row = |holder_column| {
                    [
                        ("object_kind", kind.into()),
                        ("object_id", id),
                        (holder_column, grant.holder.into()),
                        ("can_view", can_view),
                        ("can_change", can_change),
                        ("can_delete", can_delete),
                    ]
                };
                match holder {
                    "user" => portion.add("depaper_object_user_grants", row("user_id")),
                    _ => portion.add("depaper_object_group_grants", row("group_id")),
                }
                Ok(())
            })
            .await?;
        }
        Ok(())
    }
}
