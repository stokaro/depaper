//! Restore a protected Depaper manifest. Leave private values encrypted in
//! scratch, even when the final database needs their original form.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use depaper_core::{BackupDestination, BackupKey, Secret, private_field};
use depaper_storage::ExportSource;
use depaper_takeover::{Mistake, Records};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{
    Value,
    value::{RawValue, to_raw_value},
};

type Fields = BTreeMap<String, Box<RawValue>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Protected {
    #[serde(rename = "__protected__")]
    text: String,
}

/// ZIP replacement performs the same field checks as a restore.
pub(crate) fn check_previous(
    settings: &Value,
    phrase: &Secret,
    destination: Option<&str>,
) -> Option<depaper_takeover::BackupProof> {
    let (key, sum) = BackupKey::from_metadata(settings, phrase).ok()?;
    let destination = destination.map(BackupDestination::new);
    let check = Box::new(move |model: &str, id, fields: &mut Fields| {
        stage(&key, destination.as_ref(), model, id, fields)
    });
    Some(depaper_takeover::BackupProof { sum, check })
}

pub(super) async fn read(
    source: ExportSource,
    scratch: PathBuf,
    settings: &Value,
    phrase: &Secret,
    destination: Option<&str>,
) -> anyhow::Result<Records> {
    let (key, sum) = BackupKey::from_metadata(settings, phrase)?;
    let key = Arc::new(key);
    let destination = destination.map(BackupDestination::new);
    let protect =
        |model: &str, id, fields: &mut Fields| stage(&key, destination.as_ref(), model, id, fields);
    let copy = Arc::clone(&key);
    let open = move |model: &str, id, name: &str, stored: &str| {
        // A JSON column in the scratch database keeps the quotes around the
        // ciphertext. Preserve the exact old JSON, including large numbers.
        if stored.is_empty() || stored == "\"\"" {
            return Ok(stored.to_owned());
        }
        if stored.starts_with('"') {
            let item: String = parse(stored)?;
            Ok(unlock(&copy, model, id, name, &item)?.expose().to_owned())
        } else {
            parse::<String>(unlock(&copy, model, id, name, stored)?.expose())
        }
    };
    Ok(Records::read_protected(source, scratch, &protect, &sum, Box::new(open)).await?)
}

fn parse<T: DeserializeOwned>(text: &str) -> Result<T, Mistake> {
    serde_json::from_str(text).map_err(|_| Mistake::Protected)
}

fn field<T: DeserializeOwned>(fields: &Fields, name: &str) -> Result<T, Mistake> {
    parse(fields.get(name).ok_or(Mistake::Protected)?.get())
}

fn unlock(
    key: &BackupKey,
    model: &str,
    id: i64,
    name: &str,
    stored: &str,
) -> Result<Secret, Mistake> {
    key.open(model, id, name, stored)
        .map_err(|_| Mistake::Protected)
}

fn stage(
    key: &BackupKey,
    destination: Option<&BackupDestination>,
    model: &str,
    id: i64,
    fields: &mut Fields,
) -> Result<(), Mistake> {
    let mut changes = Vec::new();
    for (name, raw) in fields.iter().filter(|(name, _)| private_field(model, name)) {
        if raw.get() == "null" {
            if matches!(
                (model, name.as_str()),
                ("mfa.authenticator", "data")
                    | ("socialaccount.socialaccount", "extra_data")
                    | ("documents.sharelink" | "documents.sharelinkbundle", "slug")
                    | ("documents.workflowactionwebhook", "url")
                    | ("paperless_mail.mailaccount", "password")
            ) {
                return Err(Mistake::Protected);
            }
            continue;
        }
        let (stored, clear) = if raw.get() == "\"\"" {
            (String::new(), Secret::new("\"\"".to_owned()))
        } else {
            let Protected { text } = parse(raw.get())?;
            let clear = unlock(key, model, id, name, &text)?;
            (text, clear)
        };
        let server = || destination.ok_or(Mistake::Seal);
        let value = match (model, name.as_str()) {
            ("paperless_mail.mailaccount", _) => {
                let host: String = field(fields, "imap_server")?;
                let mail = (
                    host.as_str(),
                    field(fields, "imap_port")?,
                    field(fields, "imap_security")?,
                );
                let password = Secret::new(parse(clear.expose())?);
                let sealed = server()?
                    .mail(id, name, mail, &password)
                    .map_err(|_| Mistake::Seal)?;
                to_raw_value(&sealed)
            }
            ("paperless.applicationconfiguration", _) => {
                let sealed = server()?
                    .configuration(name, &clear)
                    .map_err(|_| Mistake::Seal)?;
                to_raw_value(&sealed)
            }
            ("documents.workflowaction", "passwords")
            | ("documents.workflowactionwebhook", "headers") => {
                let url = if name == "headers" {
                    let address: Protected = field(fields, "url")?;
                    Some(parse::<String>(
                        unlock(key, model, id, "url", &address.text)?.expose(),
                    )?)
                } else {
                    None
                };
                let sealed = server()?
                    .workflow(id, url.as_deref(), &parse(clear.expose())?)
                    .map_err(|_| Mistake::Seal)?;
                to_raw_value(&sealed)
            }
            _ => to_raw_value(&stored),
        }
        .map_err(|_| Mistake::Protected)?;
        changes.push((name.clone(), value));
    }
    fields.extend(changes);
    Ok(())
}
