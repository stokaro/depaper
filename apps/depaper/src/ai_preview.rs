//! What a local administrator would enable. This never approves a transfer.

use std::collections::BTreeMap;
use std::io::{self, Write};

use anyhow::{Context, Result, bail, ensure};
use depaper_config::{ModelDefaults, Settings, Url};
use depaper_database::{Snapshot, is_migrated};
use serde_json::Value;

pub async fn show(settings: &Settings) -> Result<()> {
    let mut snapshot = Snapshot::open(&settings.database)
        .await
        .context("AI preview needs an existing Depaper database")?;
    ensure!(
        is_migrated(&mut snapshot).await?,
        "AI preview needs an existing Depaper database with all migrations applied"
    );

    let rows: Vec<(String, String)> = snapshot.all(
        "SELECT name, value FROM depaper_configuration WHERE name IN \
         ('ai_enabled', 'llm_backend', 'llm_endpoint', 'llm_embedding_backend', 'llm_embedding_endpoint')".into()
    ).await?;
    let mut saved = BTreeMap::new();
    for (name, value) in rows {
        let value: Value = serde_json::from_str(&value)
            .map_err(|_| anyhow::anyhow!("cannot read a saved model setting"))?;
        if !value.is_null() && !value.as_str().is_some_and(|text| text.trim().is_empty()) {
            saved.insert(name, value);
        }
    }
    let models = Models {
        saved,
        defaults: &settings.model_defaults,
    };
    let enabled = match models.field("ai_enabled")? {
        Value::Bool(true) => "on",
        Value::Bool(false) | Value::Null => "off",
        _ => bail!("invalid saved ai_enabled setting"),
    };
    let language = models.service(false)?;
    let embeddings = models.service(true)?;

    // One row per document regardless of the number of files or versions.
    let counts: Vec<(i64, i64)> = snapshot.all(
        "SELECT CAST(COUNT(*) AS BIGINT), CAST(COUNT(deleted_at) AS BIGINT) FROM depaper_documents".into()
    ).await?;
    let [(total, trash)] = counts.as_slice() else {
        bail!("cannot count documents")
    };
    let active = total - trash;
    let approval = if embeddings.starts_with("openai-like ") || embeddings.starts_with("ollama ") {
        let ids: Vec<(String, Option<i64>)> = snapshot
            .all("SELECT uuid, takeover_finished_at FROM depaper_installation".into())
            .await?;
        let [(uuid, takeover)] = ids.as_slice() else {
            bail!("cannot identify the archive")
        };
        let confirmation = depaper_core::Embeddings::approval(
            &embeddings,
            uuid,
            *takeover,
            u64::try_from(active)?,
        );
        format!(
            "\nTo allow indexing these documents and future changes, set the following local value.\nDEPAPER_AI_EMBEDDING_APPROVAL: {confirmation}"
        )
    } else {
        String::new()
    };
    let chat = if !approval.is_empty() && language != "off" {
        format!(
            "\nChat sends the question to both services. The language model can also receive up to five passages including visible notes, custom values and labels.\nTo allow chat separately, set this local value.\nDEPAPER_AI_CHAT_APPROVAL: {language} | {embeddings}"
        )
    } else {
        String::new()
    };
    writeln!(
        io::stdout().lock(),
        "AI preview\nAI setting: {enabled}\nLanguage model: {language}\nEmbeddings: {embeddings}\n\
         Documents: {total} total, {active} active, {trash} in the trash\n\
         With approval, opening an inbox document can request suggestions.\n\
         This can send its file name and text, plus excerpts, titles and labels from up to five similar documents.\n\
         An index rebuild can include text, notes and custom fields.{approval}{chat}\n\
         Preview only. No data sent to a model. No permission granted."
    )?;
    Ok(())
}

struct Models<'a> {
    saved: BTreeMap<String, Value>,
    defaults: &'a ModelDefaults,
}

impl Models<'_> {
    fn field(&self, name: &str) -> Result<&Value> {
        if let Some(value) = self.saved.get(name) {
            return Ok(value);
        }
        self.defaults
            .preview(name)
            .map_err(|_| anyhow::anyhow!("cannot show {name} from a secret file"))
    }

    fn text(&self, name: &str) -> Result<Option<&str>> {
        match self.field(name)? {
            Value::Null => Ok(None),
            Value::String(value) => Ok(Some(value)),
            _ => bail!("invalid saved {name} setting"),
        }
    }

    fn service(&self, embeddings: bool) -> Result<String> {
        let field = if embeddings {
            "llm_embedding_backend"
        } else {
            "llm_backend"
        };
        let Some(backend) = self.text(field)? else {
            return Ok("off".into());
        };
        match backend {
            "huggingface" if embeddings => {
                return Ok("huggingface (unavailable, use Ollama for local embeddings)".into());
            }
            "openai-like" | "ollama" => (),
            _ => bail!("invalid {field} setting"),
        }
        let address = if embeddings && let Some(address) = self.text("llm_embedding_endpoint")? {
            checked("llm_embedding_endpoint", address)?
        } else if let Some(address) = self.text("llm_endpoint")? {
            checked("llm_endpoint", address)?
        } else {
            match self.text("llm_backend")?.unwrap_or(backend) {
                "openai-like" => "https://api.openai.com/v1".to_owned(),
                "ollama" => "http://localhost:11434".to_owned(),
                _ => bail!("invalid llm_backend setting"),
            }
        };
        Ok(format!("{backend} {address}"))
    }
}

// Parse without resolving a name. Never include a rejected address in diagnostics.
fn checked(field: &str, value: &str) -> Result<String> {
    if !value.contains(|c: char| c.is_whitespace() || c.is_control() || c == '\\')
        && let Ok(url) = Url::parse(value)
        && matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
    {
        return Ok(url.into());
    }
    bail!("{field} needs an HTTP or HTTPS base address without credentials, query or fragment")
}
