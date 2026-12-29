//! Check the four protected fields while reading a v3.6.3 export.
//! Replace mail credentials in memory. The old provider tokens are only checked.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use anyhow::bail;
use depaper_core::{ExportKey, ProtectedFieldError, Secret};
use depaper_storage::ExportSource;
use depaper_takeover::{Mistake, Records};
use serde::de::DeserializeOwned;
use serde_json::value::RawValue;

use super::Metadata;

type Fields = BTreeMap<String, Box<RawValue>>;

pub(super) async fn read(
    config: &depaper_config::Settings,
    source: ExportSource,
    scratch: PathBuf,
    metadata: &Metadata,
    argument: Option<String>,
    path: Option<&Path>,
    skip: bool,
) -> anyhow::Result<Records> {
    if skip {
        let Some(settings) = &metadata.crypto else {
            bail!("--skip-secrets needs an export protected with a passphrase");
        };
        let own = metadata.depaper.is_some();
        if own {
            if !depaper_core::BackupKey::recognizes(settings) {
                bail!("unknown protected backup format, and nothing was imported");
            }
            tracing::warn!(
                "the passphrase is missing. The manifest cannot be authenticated. Public links and protected fields will be omitted. Workflows, mail rules and users who would lose their second factor will be disabled. Use createsuperuser to recover administrator access"
            );
        } else {
            depaper_core::ExportKey::validate(settings)?;
            tracing::warn!(
                "the passphrase is missing. No mail credentials will be restored and mail rules will be disabled"
            );
        }
        let discard = |model: &str, _id, fields: &mut Fields| omit(model, fields, own);
        return Ok(Records::recover(source, scratch, &discard, own).await?);
    }
    let Some(settings) = &metadata.crypto else {
        if argument.is_some() || path.is_some() {
            tracing::warn!("the export is not encrypted, so the passphrase was ignored");
        }
        return Ok(Records::read(source, scratch).await?);
    };
    let phrase = match (argument, path) {
        (Some(text), None) => Secret::new(text),
        (None, Some(file)) => crate::passphrase::from_file(file)?,
        _ => bail!(
            "this export needs a passphrase, and nothing was imported. Use --passphrase-file or --passphrase"
        ),
    };
    let destination = config.secret_key().ok().map(|key| key.expose());
    if metadata.depaper.is_some() {
        return super::own::read(source, scratch, settings, &phrase, destination).await;
    }
    let key = ExportKey::from_metadata(settings, &phrase, destination)?;
    let protect = |model: &str, id, fields: &mut Fields| match model {
        "paperless_mail.mailaccount" => mail(&key, id, fields),
        "socialaccount.socialtoken" => tokens(&key, fields),
        _ => Ok(()),
    };
    Ok(Records::read_with(source, scratch, Some(&protect)).await?)
}

/// A lost key never turns an encrypted value into a usable password or a
/// real destination for a web request. Only the explicit recovery path calls this.
fn omit(model: &str, fields: &mut Fields, own: bool) -> Result<(), Mistake> {
    for (name, value) in fields {
        let replacement = match (model, name.as_str()) {
            ("paperless_mail.mailaccount", "password") => "\"\"",
            ("paperless_mail.mailaccount", "refresh_token") => "null",
            ("paperless_mail.mailrule", "enabled") => "false",
            ("documents.workflow", "enabled") if own => "false",
            ("documents.workflowactionwebhook", "url") if own => "\"\"",
            ("mfa.authenticator", "data") | ("socialaccount.socialaccount", "extra_data")
                if own =>
            {
                "{}"
            }
            _ if own && depaper_core::private_field(model, name) => "null",
            _ => continue,
        };
        *value = RawValue::from_string(replacement.to_owned()).map_err(|_| Mistake::Protected)?;
    }
    Ok(())
}

fn field<T: DeserializeOwned>(fields: &Fields, name: &str) -> Result<T, Mistake> {
    let raw = fields.get(name).ok_or(Mistake::Protected)?;
    serde_json::from_str(raw.get()).map_err(|_| Mistake::Protected)
}

fn mail(key: &ExportKey, id: i64, fields: &mut Fields) -> Result<(), Mistake> {
    let server: String = field(fields, "imap_server")?;
    let destination = (
        server.as_str(),
        field(fields, "imap_port")?,
        field(fields, "imap_security")?,
    );
    for column in ["password", "refresh_token"] {
        if let Some(value) = field::<Option<String>>(fields, column)? {
            let stored = key
                .mail_secret(id, column, destination, &value)
                .map_err(|error| match error {
                    ProtectedFieldError::CannotStore => Mistake::Seal,
                    _ => Mistake::Protected,
                })?;
            fields.insert(
                column.to_owned(),
                serde_json::value::to_raw_value(&stored).map_err(|_| Mistake::Seal)?,
            );
        }
    }
    Ok(())
}

fn tokens(key: &ExportKey, fields: &Fields) -> Result<(), Mistake> {
    for column in ["token", "token_secret"] {
        if let Some(value) = field::<Option<String>>(fields, column)? {
            key.check_token(&value).map_err(|_| Mistake::Protected)?;
        }
    }
    Ok(())
}
