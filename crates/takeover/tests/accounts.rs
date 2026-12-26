//! Everyone can sign in after the takeover, and no secret gets into a log.

mod common;

use std::error::Error;
use std::io::{self, Write};
use std::sync::{Mutex, Once};

use common::{Installation, random_password, reveals, sorted};
use serde_json::{Value, json};
use tracing::Level;

/// Everything that any test of this file wrote to the log.
static LOG: Mutex<Vec<u8>> = Mutex::new(Vec::new());

struct Log;

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        LOG.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn collect_log() {
    static START: Once = Once::new();
    START.call_once(|| {
        tracing_subscriber::fmt()
            .with_max_level(Level::TRACE)
            .with_writer(|| Log)
            .init();
        // Another test can reach a message for the first time while the
        // subscriber starts. This call asks for all messages again.
        tracing::callsite::rebuild_interest_cache();
    });
}

fn log_reveals(secret: &str) -> bool {
    reveals(&String::from_utf8_lossy(&LOG.lock().unwrap()), secret)
}

/// The place of a secret in the old database and in Depaper.
struct Place {
    old: &'static str,
    /// The columns with the number of the row and with the secret.
    old_columns: (&'static str, &'static str),
    new: &'static str,
    new_columns: (&'static str, &'static str),
    form: Form,
}

enum Form {
    /// The secret, cut to the length of the old column.
    Text(usize),
    /// The hash of a password.
    Hash,
    /// A JSON value with the secret in it.
    Json,
    /// A text with this length. The new row has a mark before it, so that the
    /// next start of the server encrypts it.
    InClear(usize),
    /// The same for each value in JSON. The text behind the mark is JSON again.
    ValuesInClear,
}

const fn place(
    old: &'static str,
    old_columns: (&'static str, &'static str),
    new: &'static str,
    new_columns: (&'static str, &'static str),
    form: Form,
) -> Place {
    Place {
        old,
        old_columns,
        new,
        new_columns,
        form,
    }
}

const PLACES: [Place; 10] = [
    place(
        "auth_user",
        ("id", "password"),
        "depaper_users",
        ("id", "password_hash"),
        Form::Hash,
    ),
    place(
        "authtoken_token",
        ("user_id", "key"),
        "depaper_api_tokens",
        ("user_id", "token"),
        Form::Text(40),
    ),
    place(
        "mfa_authenticator",
        ("user_id || type", "data"),
        "depaper_second_factors",
        ("user_id || kind", "secret"),
        Form::Json,
    ),
    place(
        "paperless_mail_mailaccount",
        ("id", "password"),
        "depaper_mail_accounts",
        ("id", "password"),
        Form::InClear(64),
    ),
    place(
        "paperless_mail_mailaccount",
        ("id", "refresh_token"),
        "depaper_mail_accounts",
        ("id", "refresh_token"),
        Form::InClear(64),
    ),
    place(
        "socialaccount_socialaccount",
        ("id", "uid"),
        "depaper_social_accounts",
        ("id", "provider_uid"),
        Form::Text(64),
    ),
    place(
        "socialaccount_socialaccount",
        ("id", "extra_data"),
        "depaper_social_accounts",
        ("id", "details"),
        Form::Json,
    ),
    place(
        "documents_workflowaction",
        ("id", "passwords"),
        "depaper_workflow_actions",
        ("id", "passwords"),
        Form::ValuesInClear,
    ),
    place(
        "documents_workflowactionwebhook",
        ("id", "headers"),
        "depaper_workflow_webhooks",
        ("id", "headers"),
        Form::ValuesInClear,
    ),
    place(
        "documents_sharelink",
        ("id", "slug"),
        "depaper_share_links",
        ("id", "slug"),
        Form::Text(50),
    ),
];

const KEYS: [&str; 3] = ["llm_api_key", "llm_embedding_api_key", "remote_ocr_api_key"];

/// Gives every secret of the old installation a random value, and returns the
/// secrets with the expected values.
async fn add_secrets(old: &Installation) -> Vec<(&'static Place, String, String, String)> {
    let mut secrets = Vec::new();
    for place in &PLACES {
        let (id, column) = place.old_columns;
        for row in old.old_rows(id, &format!("{} ORDER BY 1", place.old)).await {
            let secret = random_password();
            let value = match place.form {
                Form::Text(length) | Form::InClear(length) => secret[..length].to_owned(),
                Form::Hash => format!("pbkdf2_sha256$1000000${secret}"),
                Form::Json | Form::ValuesInClear => json!({ "a": [secret], "ü": null }).to_string(),
            };
            let (table, quoted) = (place.old, old.quoted(&value));
            old.run_old(&format!(
                "UPDATE {table} SET \"{column}\" = {quoted} WHERE CAST({id} AS TEXT) = '{row}'"
            ))
            .await;
            secrets.push((place, row, value, secret));
        }
    }
    secrets
}

on_every_old_system! {
    async fn secrets_stay_the_same_and_out_of_the_log(old: Installation) {
        collect_log();
        let secrets = add_secrets(&old).await;
        let keys = KEYS.map(|name| (name, random_password()));
        for (name, key) in &keys {
            let key = old.quoted(key);
            old.run_old(&format!("UPDATE paperless_applicationconfiguration SET {name} = {key}")).await;
        }
        old.start().await.unwrap();
        assert!(secrets.len() > 20);
        for (place, row, value, secret) in &secrets {
            let (id, column) = place.new_columns;
            let rest = format!("{} WHERE CAST({id} AS TEXT) = '{row}'", place.new);
            let found = old.rows(column, &rest).await;
            let same = match place.form {
                Form::Json => {
                    let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
                    read(&found[0]) == read(value)
                }
                Form::InClear(_) => found == [format!("clear:{value}")],
                Form::ValuesInClear => {
                    let marked = format!("clear:{}", json!(secret));
                    let found: Value = serde_json::from_str(&found[0]).unwrap();
                    found == json!({ "a": [marked], "ü": null })
                }
                _ => found == [value.as_str()],
            };
            // The message says only where the secret is.
            assert!(same, "{column} in {} is another one", place.new);
            assert!(!log_reveals(secret), "{column} in {} is in the log", place.new);
        }
        for (name, key) in &keys {
            let found = old.rows("value", &format!("depaper_configuration WHERE name = '{name}'")).await;
            assert!(found == [json!(key).to_string()], "{name}");
            assert!(!log_reveals(key), "{name}");
        }
    }

    async fn users_keep_their_rights(old: Installation) {
        old.start().await.unwrap();
        let columns = "id, username, email, first_name, last_name, is_active, is_staff, is_superuser";
        assert_eq!(
            old.rows(columns, "depaper_users ORDER BY id").await,
            old.old_rows(columns, "auth_user ORDER BY id").await
        );
        assert_eq!(old.rows("id, username", "depaper_users WHERE username_sort = 'anna'").await, ["3|anna"]);
        assert_eq!(old.rows("id, name", "depaper_groups ORDER BY id").await, ["1|Readers", "2|Büro"]);
        let members = old.rows("user_id, group_id", "depaper_user_groups ORDER BY group_id, user_id").await;
        assert_eq!(members, ["3|1", "4|1", "3|2"]);
        for (new, held, holder) in [
            ("depaper_user_permissions", "auth_user_user_permissions", "user_id"),
            ("depaper_group_permissions", "auth_group_permissions", "group_id"),
        ] {
            let columns = format!("{holder}, code");
            let new = old.rows(&columns, &format!("{new} ORDER BY {holder}, code")).await;
            let same = old.old_rows(&format!("{holder}, codename"), &format!(
                "(SELECT DISTINCT {holder}, codename FROM {held} AS held \
                 JOIN auth_permission ON auth_permission.id = permission_id) AS codes \
                 ORDER BY {holder}, codename"
            )).await;
            assert!(!new.is_empty());
            assert_eq!(sorted(new), sorted(same));
        }
        let internal = "depaper_users WHERE is_internal = (1 = 1)";
        assert_eq!(old.rows("username", internal).await, ["AnonymousUser"]);
    }

    async fn rights_on_objects_stay(old: Installation) {
        old.start().await.unwrap();
        let rights = "can_view, can_change, can_delete";
        let users = old.rows(
            &format!("object_kind, object_id, user_id, {rights}"),
            "depaper_object_user_grants ORDER BY object_kind, object_id, user_id",
        ).await;
        assert_eq!(users, [
            "correspondent|2|3|1|1|0", "document|2|4|1|0|0", "document|5|4|1|1|0",
            "document_type|2|4|1|0|0", "saved_view|2|4|1|0|0",
        ]);
        let groups = old.rows(
            &format!("object_kind, object_id, group_id, {rights}"),
            "depaper_object_group_grants ORDER BY object_kind, object_id, group_id",
        ).await;
        assert_eq!(groups, [
            "correspondent|2|1|1|0|0", "document|2|1|1|0|0", "document|2|2|1|1|0",
            "document|5|1|1|0|0", "document|5|2|0|1|0",
        ]);
    }

    async fn preferences_and_addresses_stay(old: Installation) {
        // The reference shows empty settings for everything but an object.
        old.run_old("INSERT INTO documents_uisettings (id, user_id, settings) VALUES (100, 4, '[1]')").await;
        old.start().await.unwrap();
        let columns = "user_id, settings";
        let settings = old.rows(columns, "depaper_user_preferences ORDER BY user_id").await;
        let same = "documents_uisettings WHERE id < 100 ORDER BY user_id";
        assert_eq!(settings, old.old_rows(columns, same).await);
        assert!(settings.iter().any(|row| row.contains("sidebar_views_visible_ids")));
        let addresses = "user_id, email, is_primary, is_confirmed, confirmed_email";
        assert_eq!(
            old.rows(addresses, "depaper_user_email_addresses").await,
            ["8|kilgore@kilgore.trout|1|1|kilgore@kilgore.trout"]
        );
        let accounts = old.rows("user_id, provider", "depaper_social_accounts").await;
        assert_eq!(accounts, ["8|test"]);
    }
}

/// PostgreSQL tells the values of a row that it refuses.
#[tokio::test]
#[ignore = "needs PostgreSQL, run `cargo xtask check --databases`"]
async fn an_error_of_postgresql_does_not_reveal_a_secret() {
    collect_log();
    let old = Installation::old(depaper_database::System::Postgres).await;
    let secrets = add_secrets(&old).await;
    old.start().await.unwrap();
    old.run_old(
        "ALTER TABLE depaper_api_tokens ADD CHECK (length(token) < 3) NOT VALID;
         UPDATE depaper_installation SET takeover = 'started'",
    )
    .await;
    let error = old.start().await.err().unwrap();
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(error) = source {
        text.push_str(&error.to_string());
        source = error.source();
    }
    assert!(text.contains("depaper_api_tokens"), "{text}");
    for (.., secret) in &secrets {
        assert!(!reveals(&text, secret) && !log_reveals(secret));
    }
}
