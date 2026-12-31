//! Resolve one service at a time. Approving a language model never
//! authorizes indexing, even if the two URLs happen to be identical.

use std::time::Duration;

use depaper_config::LanguageModel;
use serde_json::Value;
use url::Url;

use super::super::{Rows, Saved, key_place};
use super::{AiError, Archive, Models, Service};
use crate::secret::{Secret, is_sealed};

pub(super) fn address(text: &str) -> Result<Url, AiError> {
    let url = Url::parse(text).map_err(|_| AiError::Settings)?;
    if text.contains(|ch: char| ch.is_control() || ch.is_whitespace() || ch == '\\')
        || !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(AiError::Settings);
    }
    Ok(url)
}

pub(super) fn defaults(backend: &str) -> Option<(&'static str, &'static str)> {
    match backend {
        "openai-like" => Some(("https://api.openai.com/v1", "gpt-3.5-turbo")),
        "ollama" => Some(("http://localhost:11434", "llama3.1")),
        _ => None,
    }
}

// A key can be entered separately from the service. Bind it to the full
// destination that was selected when the administrator entered it. Never
// copy a base URL from a local secret file into the application database.
pub(in crate::configuration) const KEY_SERVICE: &str = "depaper_llm_key_service";
const KEY: &str = "llm_api_key";

fn binding(backend: &str, base: &Url) -> String {
    use ring::digest::{SHA256, digest};
    let identity = format!("{backend} {base}");
    let bytes = digest(&SHA256, identity.as_bytes());
    Value::from(bytes.as_ref()).to_string()
}

pub(in crate::configuration) const EMBEDDING_KEY_SERVICE: &str = "depaper_embedding_key_service";
const EMBEDDING_KEY: &str = "llm_embedding_api_key";

pub(super) fn embedding_model(kind: &str) -> Option<&'static str> {
    match kind {
        "openai-like" => Some("text-embedding-3-small"),
        "ollama" => Some("embeddinggemma"),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Purpose {
    Language,
    Embedding,
}

impl Purpose {
    fn fields(self) -> (&'static str, &'static str) {
        match self {
            Self::Language => (KEY, KEY_SERVICE),
            Self::Embedding => (EMBEDDING_KEY, EMBEDDING_KEY_SERVICE),
        }
    }

    pub(super) fn destination(
        self,
        saved: &Saved,
        local: &LanguageModel,
    ) -> Result<(String, Url), AiError> {
        let language = saved.text("llm_backend").or_else(|| local.backend.clone());
        let kind = match self {
            Self::Language => language.clone(),
            Self::Embedding => saved
                .text("llm_embedding_backend")
                .or_else(|| local.embedding_backend.clone()),
        }
        .ok_or(AiError::Settings)?;
        let endpoint = |field, setting: &Option<Result<String, &'static str>>| {
            saved.text(field).map(Ok).or_else(|| setting.clone())
        };
        let explicit = match self {
            Self::Language => None,
            Self::Embedding => endpoint("llm_embedding_endpoint", &local.embedding_endpoint),
        };
        let base = explicit.or_else(|| endpoint("llm_endpoint", &local.endpoint));
        let base = match base {
            Some(Ok(value)) => address(&value)?,
            Some(Err(_)) => return Err(AiError::Settings),
            None => address(
                defaults(language.as_deref().unwrap_or(&kind))
                    .ok_or(AiError::Settings)?
                    .0,
            )?,
        };
        Ok((kind, base))
    }

    fn key(
        self,
        saved: &Saved,
        archive: &Archive,
        local: &LanguageModel,
        kind: &str,
        base: &Url,
    ) -> Result<Option<Secret>, AiError> {
        let (name, marker) = self.fields();
        if let Some(data) = saved
            .0
            .get(name)
            .filter(|s| s.as_str() != "null" && s.as_str() != "\"\"")
        {
            if !is_sealed(data) || saved.0.get(marker) != Some(&binding(kind, base)) {
                return Err(AiError::Settings);
            }
            let clear = archive
                .seal()
                .map_err(|_| AiError::Settings)?
                .open(data, &key_place(name))
                .map_err(|_| AiError::Settings)?;
            let key =
                serde_json::from_str::<String>(clear.expose()).map_err(|_| AiError::Settings)?;
            return Ok(Some(Secret::new(key)));
        }
        let external = match self {
            Self::Language => &local.api_key,
            Self::Embedding => &local.embedding_key,
        };
        if let Some(key) = external {
            let (original, address) = self.destination(&Saved(Default::default()), local)?;
            if original != kind || address != *base {
                return Err(AiError::Settings);
            }
            return key
                .clone()
                .map(Secret::new)
                .map(Some)
                .map_err(|_| AiError::Settings);
        }
        // Inherit only on the same service. An independent endpoint can
        // still run without credentials, for example a local Ollama.
        if self == Self::Embedding
            && let Ok((language, address)) = Self::Language.destination(saved, local)
            && language == kind
            && address == *base
        {
            return Self::Language.key(saved, archive, local, kind, base);
        }
        Ok(None)
    }
}

impl Models {
    /// An unchanged or masked key retains its old binding. The key and
    /// its binding are always written or cleared in the same transaction.
    pub(in crate::configuration) fn bind_key(&self, current: &Saved, changes: &mut Rows) {
        for purpose in [Purpose::Language, Purpose::Embedding] {
            let (name, marker) = purpose.fields();
            let Some(key) = changes.get(name) else {
                continue;
            };
            let service = key.as_ref().and_then(|_| {
                let mut next = Saved(current.0.clone());
                for field in [
                    "llm_endpoint",
                    "llm_backend",
                    "llm_embedding_endpoint",
                    "llm_embedding_backend",
                ] {
                    if let Some(value) = changes.get(field) {
                        if let Some(value) = value {
                            next.0.insert(field.to_owned(), value.clone());
                        } else {
                            next.0.remove(field);
                        }
                    }
                }
                let (kind, base) = purpose.destination(&next, &self.local).ok()?;
                Some(binding(&kind, &base))
            });
            changes.insert(marker, service);
        }
    }
}

impl Service {
    pub(super) fn read(
        saved: &Saved,
        archive: &Archive,
        local: &LanguageModel,
        purpose: Purpose,
    ) -> Result<Self, AiError> {
        if !saved.boolean("ai_enabled").unwrap_or(local.enabled) {
            return Err(AiError::Disabled);
        }
        let text = |name, fallback: &Option<String>| {
            saved
                .text(name)
                .or_else(|| fallback.clone().filter(|s| !s.trim().is_empty()))
        };
        let (backend, base) = purpose.destination(saved, local)?;
        let (approval, model) = match purpose {
            Purpose::Language => (
                &local.approval,
                text("llm_model", &local.model)
                    .unwrap_or(defaults(&backend).ok_or(AiError::Settings)?.1.to_owned()),
            ),
            Purpose::Embedding => (
                &local.embedding_approval,
                text("llm_embedding_model", &local.embedding_model).unwrap_or(
                    embedding_model(&backend)
                        .ok_or(AiError::Settings)?
                        .to_owned(),
                ),
            ),
        };
        let ollama = backend == "ollama";
        if !local.internal {
            let ip = match base.host() {
                Some(url::Host::Ipv4(v)) => Some(v.into()),
                Some(url::Host::Ipv6(v)) => Some(v.into()),
                _ => None,
            };
            if ip.is_some_and(|v| !super::super::remote::model_address(v)) {
                return Err(AiError::Settings);
            }
        }
        let destination = match purpose {
            Purpose::Language => approval.as_deref(),
            Purpose::Embedding => approval
                .as_deref()
                .and_then(|v| v.rsplit_once(' ').map(|p| p.0)),
        };
        let (kind, approved) = destination
            .and_then(|v| v.split_once(' '))
            .ok_or(AiError::Settings)?;
        if kind != backend || address(approved)? != base {
            return Err(AiError::Settings);
        }
        let number = |name, fallback: Option<i64>, default| {
            let count = saved
                .0
                .get(name)
                .and_then(|s| serde_json::from_str::<i64>(s).ok())
                .or(fallback)
                .unwrap_or(default);
            if count > 0 {
                Ok(count as u64)
            } else {
                Err(AiError::Settings)
            }
        };
        let key = purpose.key(saved, archive, local, &backend, &base)?;
        if key
            .as_ref()
            .is_some_and(|k| k.is_mask() || k.expose().trim().is_empty())
        {
            return Err(AiError::Settings);
        }
        Ok(Self {
            base,
            ollama,
            key,
            model,
            context: usize::try_from(number("llm_context_size", local.context, 8192)?)
                .map_err(|_| AiError::Settings)?,
            timeout: Duration::from_secs(number("llm_request_timeout", local.timeout, 120)?),
            language: match purpose {
                Purpose::Language => text("llm_output_language", &local.language),
                Purpose::Embedding => None,
            },
        })
    }
}
