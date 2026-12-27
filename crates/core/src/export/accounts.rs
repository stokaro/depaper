//! Users, groups and rights.

use std::collections::HashMap;

use depaper_database::FromRow;

use super::Records;
use super::record::{Field, Record, fields, optional_time, time};
use crate::Error;
use crate::right::{self, Action};

/// The numbers of the kinds of objects and of the permissions in this export. Each
/// installation has its own, so a reader finds them by their names.
pub(super) struct Numbers {
    /// By the part and the name of the kind.
    kinds: HashMap<(&'static str, &'static str), i64>,
    /// By the code.
    permissions: HashMap<String, i64>,
}

#[derive(FromRow)]
struct User {
    id: i64,
    username: String,
    password_hash: String,
    email: String,
    first_name: String,
    last_name: String,
    is_active: bool,
    is_staff: bool,
    is_superuser: bool,
    is_internal: bool,
    joined_at: i64,
    last_login_at: Option<i64>,
}

#[derive(FromRow)]
struct Factor {
    user_id: i64,
    kind: String,
    secret: String,
    last_used_step: Option<i64>,
    created_at: i64,
    last_used_at: Option<i64>,
}

#[derive(FromRow)]
struct SocialAccount {
    id: i64,
    user_id: i64,
    provider: String,
    provider_uid: String,
    details: String,
    linked_at: i64,
    last_login_at: Option<i64>,
}

#[derive(FromRow)]
struct Grant {
    object_kind: String,
    object_id: i64,
    holder: i64,
    can_view: bool,
    can_change: bool,
    can_delete: bool,
}

/// The part and the name of a kind in the contract, for its name in the tables.
pub(super) fn model(kind: &str) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        "user" => ("auth", "user"),
        "group" => ("auth", "group"),
        "document" => ("documents", "document"),
        "tag" => ("documents", "tag"),
        "correspondent" => ("documents", "correspondent"),
        "document_type" => ("documents", "documenttype"),
        "storage_path" => ("documents", "storagepath"),
        "saved_view" => ("documents", "savedview"),
        "ocr_template" => ("documents", "ocrtemplate"),
        "note" => ("documents", "note"),
        "custom_field" => ("documents", "customfield"),
        "custom_field_value" => ("documents", "customfieldinstance"),
        "workflow" => ("documents", "workflow"),
        "share_link" => ("documents", "sharelink"),
        "share_link_bundle" => ("documents", "sharelinkbundle"),
        "mail_account" => ("paperless_mail", "mailaccount"),
        "mail_rule" => ("paperless_mail", "mailrule"),
        _ => return None,
    })
}

impl Numbers {
    pub fn new() -> Self {
        let kinds = (1..).zip(right::kinds());
        let kinds = kinds.map(|(number, kind)| (kind, number)).collect();
        // Two parts have a `logentry`. The one of the history has an effect.
        let permissions = (1..).zip(right::all());
        let permissions = permissions.filter(|(_, (part, _))| *part != "admin");
        let permissions = permissions.map(|(number, (_, code))| (code, number));
        Self {
            kinds,
            permissions: permissions.collect(),
        }
    }

    pub fn kind(&self, kind: (&'static str, &'static str)) -> Option<i64> {
        self.kinds.get(&kind).copied()
    }

    fn permission(&self, code: &str) -> Option<i64> {
        self.permissions.get(code).copied()
    }

    fn of_codes(&self, codes: Option<Vec<String>>) -> Vec<i64> {
        let codes = codes.unwrap_or_default();
        let mut numbers: Vec<_> = codes
            .iter()
            .filter_map(|code| self.permission(code))
            .collect();
        numbers.sort_unstable();
        numbers
    }
}

impl Records<'_> {
    /// The lists that give each permission a number.
    pub(super) async fn permissions(&mut self) -> Result<(), Error> {
        for (number, (part, name)) in (1..).zip(right::kinds()) {
            let fields = fields! { "app_label": part, "model": name };
            self.out
                .add(&Record::new("contenttypes.contenttype", number, fields))?;
        }
        for (number, (part, code)) in (1..).zip(right::all()) {
            // The two for the whole server belong to its configuration.
            let of_kind = code
                .split_once('_')
                .and_then(|(_, name)| right::kinds().find(|kind| kind.0 == part && kind.1 == name));
            let kind = of_kind.unwrap_or(("paperless", "applicationconfiguration"));
            let fields = fields! {
                "name": format!("Can {}", code.replace('_', " ")),
                "content_type": self.out.numbers.kind(kind),
                "codename": code,
            };
            self.out
                .add(&Record::new("auth.permission", number, fields))?;
        }
        Ok(())
    }

    pub(super) async fn groups(&mut self) -> Result<(), Error> {
        let mut codes = self
            .lists::<String>("SELECT group_id, code FROM depaper_group_permissions")
            .await?;
        let sql = "SELECT id, name FROM depaper_groups ORDER BY id";
        self.each(sql, |out, (id, name): (i64, String)| {
            let fields = fields! {
                "name": name,
                "permissions": out.numbers.of_codes(codes.remove(&id)),
            };
            out.add(&Record::new("auth.group", id, fields))
        })
        .await
    }

    pub(super) async fn users(&mut self) -> Result<(), Error> {
        let mut codes = self
            .lists::<String>("SELECT user_id, code FROM depaper_user_permissions")
            .await?;
        let sql = "SELECT user_id, group_id FROM depaper_user_groups ORDER BY user_id, group_id";
        let mut groups = self.lists::<i64>(sql).await?;
        let sql = "SELECT * FROM depaper_users ORDER BY id";
        self.each(sql, |out, user: User| {
            let fields = fields! {
                "password": user.password_hash,
                "last_login": optional_time(user.last_login_at),
                "is_superuser": user.is_superuser,
                "username": user.username,
                "first_name": user.first_name,
                "last_name": user.last_name,
                "email": user.email,
                "is_staff": user.is_staff,
                "is_active": user.is_active,
                "date_joined": time(user.joined_at),
                "groups": groups.remove(&user.id).unwrap_or_default(),
                "user_permissions": out.numbers.of_codes(codes.remove(&user.id)),
            };
            let mut record = Record::new("auth.user", user.id, fields);
            // Objects can belong to an account of the server. Without it, they would have no
            // owner, and everybody could see them.
            if user.is_internal {
                record = record.with_own(fields! { "is_internal": true });
            }
            out.add(&record)
        })
        .await
    }

    /// The settings of the interface.
    pub(super) async fn preferences(&mut self) -> Result<(), Error> {
        let sql = "SELECT user_id, settings FROM depaper_user_preferences ORDER BY user_id";
        self.each(sql, |out, (user, settings): (i64, String)| {
            let settings = [
                ("user", Field::from(user)),
                ("settings", Field::stored(Some(settings))),
            ];
            out.add(&Record::new("documents.uisettings", user, settings))
        })
        .await
    }

    /// The authenticator apps and the recovery codes.
    pub(super) async fn second_factors(&mut self) -> Result<(), Error> {
        let sql = "SELECT * FROM depaper_second_factors ORDER BY user_id, kind";
        let mut number = 0;
        self.each(sql, |out, factor: Factor| {
            number += 1;
            let mut fields = Vec::from(fields! { "user": factor.user_id, "type": factor.kind });
            fields.push(("data", Field::stored(Some(factor.secret))));
            fields.extend(fields! {
                "created_at": time(factor.created_at),
                "last_used_at": optional_time(factor.last_used_at),
            });
            let mut record = Record::new("mfa.authenticator", number, fields);
            // The code of this step must not count twice, also not after an import.
            if let Some(step) = factor.last_used_step {
                record = record.with_own(fields! { "last_used_step": step });
            }
            out.has_secrets = true;
            out.add(&record)
        })
        .await
    }

    /// The accounts at an identity provider.
    pub(super) async fn social_accounts(&mut self) -> Result<(), Error> {
        let sql = "SELECT * FROM depaper_social_accounts ORDER BY id";
        self.each(sql, |out, account: SocialAccount| {
            let mut fields = Vec::from(fields! {
                "user": account.user_id,
                "provider": account.provider,
                "uid": account.provider_uid,
                "last_login": optional_time(account.last_login_at),
                "date_joined": time(account.linked_at),
            });
            fields.push(("extra_data", Field::stored(Some(account.details))));
            let record = Record::new("socialaccount.socialaccount", account.id, fields);
            out.add(&record)
        })
        .await
    }

    /// The rights for single objects.
    pub(super) async fn grants(&mut self) -> Result<(), Error> {
        for (holder, model_of_grant) in [
            ("user", "guardian.userobjectpermission"),
            ("group", "guardian.groupobjectpermission"),
        ] {
            let sql = format!(
                "SELECT object_kind, object_id, {holder}_id AS holder, can_view, can_change, \
                 can_delete FROM depaper_object_{holder}_grants \
                 ORDER BY object_kind, object_id, {holder}_id"
            );
            let mut number = 0;
            self.each(&sql, |out, grant: Grant| {
                let Some(kind) = model(&grant.object_kind) else {
                    out.problems += 1;
                    tracing::error!(
                        "a right for an object of the unknown kind {:?} is not in the export",
                        grant.object_kind
                    );
                    return Ok(());
                };
                for (action, has_right) in [
                    (Action::View, grant.can_view),
                    (Action::Change, grant.can_change),
                    (Action::Delete, grant.can_delete),
                ] {
                    let code = format!("{}_{}", action.name(), kind.1);
                    let permission = out.numbers.permission(&code).filter(|_| has_right);
                    let Some(permission) = permission else {
                        continue;
                    };
                    number += 1;
                    let fields = fields! {
                        "permission": permission,
                        "content_type": out.numbers.kind(kind),
                        "object_pk": grant.object_id.to_string(),
                        holder: grant.holder,
                    };
                    out.add(&Record::new(model_of_grant, number, fields))?;
                }
                Ok(())
            })
            .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    #[test]
    fn each_kind_with_grants_has_a_name_in_the_contract() {
        let numbers = Numbers::new();
        let kinds = Kind::ALL.iter();
        let kinds = kinds.filter_map(|kind| Some((kind, kind.place().grants()?)));
        let mut count = 0;
        for (kind, name) in kinds {
            let model = model(name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(model.1, kind.code());
            assert!(numbers.kind(model).is_some(), "{name}");
            for action in ["view", "change", "delete"] {
                let code = format!("{action}_{}", model.1);
                assert!(numbers.permission(&code).is_some(), "{code}");
            }
            count += 1;
        }
        assert!(count > 5, "{count}");
    }
}
