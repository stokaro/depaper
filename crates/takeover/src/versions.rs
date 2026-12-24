//! Which versions of paperless-ngx the takeover understands.
//! docs/decisions/reference-versions.md has the reasons, and says how this file
//! changes for a new version.
//!
//! A database does not contain the version that wrote it. It only has the names
//! of its migrations in the table `django_migrations`, so versions with the same
//! migrations look the same.

use crate::Error;

/// The oldest and the newest version that Depaper knows, with the same tables.
pub const ACCEPTED: &str = "paperless-ngx v3.6.0 to v3.6.3";

/// The last migration of each part of these versions and of their libraries.
const LAST_MIGRATIONS: [(&str, &str); 13] = [
    ("documents", "0031_ocrtemplate_ocrtemplatezone"),
    (
        "paperless",
        "0018_applicationconfiguration_barcode_store_values",
    ),
    ("paperless_mail", "0004_processedmail_uid_validity"),
    ("account", "0009_emailaddress_unique_primary_email"),
    ("admin", "0003_logentry_add_action_flag_choices"),
    ("auditlog", "0017_add_actor_email"),
    ("auth", "0012_alter_user_first_name_max_length"),
    ("authtoken", "0004_alter_tokenproxy_options"),
    ("contenttypes", "0002_remove_content_type_name"),
    (
        "guardian",
        "0003_remove_groupobjectpermission_guardian_gr_content_ae6aec_idx_and_more",
    ),
    ("mfa", "0003_authenticator_type_uniq"),
    ("sessions", "0001_initial"),
    ("socialaccount", "0006_alter_socialaccount_extra_data"),
];

/// The last migration of `documents` in earlier versions, as their new
/// databases have it.
const EARLIER: [(&str, &str); 6] = [
    (
        "1075_workflowaction_order",
        "paperless-ngx v2.20.15 or a version shortly before it",
    ),
    ("0022_add_perf_indexes", "paperless-ngx v3.0"),
    (
        "0025_workflowaction_apply_ai_suggestions",
        "paperless-ngx v3.1",
    ),
    (
        "0026_alter_document_archive_checksum_and_more",
        "paperless-ngx v3.2",
    ),
    ("0027_documentbarcode", "paperless-ngx v3.3 or v3.4"),
    ("0030_note_format", "paperless-ngx v3.5"),
];

/// The parts of earlier versions. Their names stay in the table when an update
/// removes the part. We saw them in the databases that these versions wrote.
const OLD_PARTS: [&str; 2] = ["django_celery_results", "django_q"];

/// An update from version 2 records the short forms of old migrations after all
/// others, so they say nothing about the version.
const SHORT_FORMS: [(&str, &str); 11] = [
    (
        "documents",
        "0004_auto_20160114_1844_squashed_0011_auto_20160303_1929",
    ),
    (
        "documents",
        "0015_add_insensitive_to_match_squashed_0018_auto_20170715_1712",
    ),
    (
        "documents",
        "1006_auto_20201208_2209_squashed_1011_auto_20210101_2340",
    ),
    (
        "documents",
        "1016_auto_20210317_1351_squashed_1020_merge_20220518_1839",
    ),
    (
        "documents",
        "1022_paperlesstask_squashed_1036_alter_savedviewfilterrule_rule_type",
    ),
    (
        "documents",
        "1045_alter_customfieldinstance_value_monetary_squashed_1049_document_deleted_at_document_restored_at",
    ),
    ("documents", "0001_squashed"),
    ("documents", "0002_squashed"),
    (
        "paperless_mail",
        "0001_initial_squashed_0009_mailrule_assign_tags",
    ),
    (
        "paperless_mail",
        "0011_remove_mailrule_assign_tag_squashed_0024_alter_mailrule_name_and_more",
    ),
    ("paperless_mail", "0001_squashed"),
];

/// Every database of version 3 has this migration, and none of version 2.
const FIRST_OF_VERSION_3: &str = "0003_remove_document_storage_type";

/// `migrations` has the part and the name of every migration in the order in
/// which they ran. `place` is the name of the database for messages.
pub fn check(migrations: &[(String, String)], place: impl Fn() -> String) -> Result<(), Error> {
    let position = |app: &str, name: &str| {
        let mut migrations = migrations.iter();
        migrations.position(|(a, n)| a == app && n == name)
    };
    let newer = |app: &str, name: &str| Error::NewVersion {
        place: place(),
        found: format!("{app}.{name}"),
    };
    let (_, last_of_documents) = LAST_MIGRATIONS[0];
    if position("documents", last_of_documents).is_none() {
        return Err(older(migrations, place()));
    }
    // A new installation has them in any order, so the place of an unknown part
    // says nothing.
    let is_known = |part: &str| {
        let mut parts = LAST_MIGRATIONS.iter().map(|(app, _)| app);
        parts.any(|known| *known == part) || OLD_PARTS.contains(&part)
    };
    if let Some((app, name)) = migrations.iter().find(|(app, _)| !is_known(app)) {
        return Err(newer(app, name));
    }
    for (app, last) in LAST_MIGRATIONS {
        let Some(last) = position(app, last) else {
            return Err(Error::Incomplete {
                place: place(),
                missing: format!("the change \"{last}\" of the part {app}"),
            });
        };
        let mut later = migrations[last + 1..].iter();
        if let Some((_, name)) = later.find(|(a, name)| a == app && !is_short_form(app, name)) {
            return Err(newer(app, name));
        }
    }
    Ok(())
}

fn older(migrations: &[(String, String)], place: String) -> Error {
    let is_version_3 = migrations
        .iter()
        .any(|(app, name)| app == "documents" && name == FIRST_OF_VERSION_3);
    let mut names = migrations
        .iter()
        .filter(|(app, name)| app == "documents" && !is_short_form(app, name))
        .map(|(_, name)| name.as_str());
    // Version 2 records short forms of old migrations after newer ones, but its
    // numbers never begin again.
    let found = if is_version_3 {
        names.next_back()
    } else {
        names.max()
    };
    let Some(found) = found else {
        return Error::Incomplete {
            place,
            missing: "each change of the part documents in the table django_migrations".into(),
        };
    };
    let known = EARLIER.iter().find(|(last, _)| *last == found);
    let version = known.map(|(_, version)| *version);
    if is_version_3 {
        Error::EarlierVersion3 {
            place,
            found: found.into(),
            version: version.unwrap_or("a version of paperless-ngx between v3.0 and v3.6"),
        }
    } else {
        Error::Version2 {
            place,
            found: found.into(),
            version: version.unwrap_or("a version of paperless-ngx before v2.20.15"),
        }
    }
}

fn is_short_form(app: &str, name: &str) -> bool {
    SHORT_FORMS.contains(&(app, name))
}
