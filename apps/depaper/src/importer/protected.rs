//! Check the four protected fields while reading a v3.6.3 export.
//! Replace mail credentials in memory. The old provider tokens are only checked.

use std::{
    collections::BTreeMap,
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use anyhow::{Context, bail};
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
) -> anyhow::Result<Records> {
    let Some(settings) = &metadata.crypto else {
        if argument.is_some() || path.is_some() {
            tracing::warn!("the export is not encrypted, so the passphrase was ignored");
        }
        return Ok(Records::read(source, scratch).await?);
    };
    let phrase = match (argument, path) {
        (Some(text), None) => Secret::new(text),
        (None, Some(file)) => from_file(file)?,
        _ => bail!(
            "this export needs a passphrase, and nothing was imported. Use --passphrase-file or --passphrase"
        ),
    };
    let destination = config.secret_key().ok().map(|key| key.expose());
    let key = ExportKey::from_metadata(settings, &phrase, destination)?;
    let protect = |model: &str, id, fields: &mut Fields| match model {
        "paperless_mail.mailaccount" => mail(&key, id, fields),
        "socialaccount.socialtoken" => tokens(&key, fields),
        _ => Ok(()),
    };
    Ok(Records::read_with(source, scratch, Some(&protect)).await?)
}

fn from_file(path: &Path) -> anyhow::Result<Secret> {
    const LIMIT: u64 = 64 << 10;
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
        .open(path)
        .context("cannot open the passphrase file")?;
    let mut text = String::new();
    if !file.metadata()?.is_file()
        || file
            .take(LIMIT + 1)
            .read_to_string(&mut text)
            .context("cannot read the passphrase file as UTF-8")?
            > LIMIT as usize
    {
        bail!("the passphrase needs a regular file of at most 64 KiB");
    }
    if text.ends_with('\n') {
        text.pop();
        if text.ends_with('\r') {
            text.pop();
        }
    }
    Ok(Secret::new(text))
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
