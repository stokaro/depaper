//! A request can change neither a document nor its labels. The administrator
//! approves a service locally. The reader chooses when to ask it.

mod answer;
mod client;
mod question;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use depaper_config::LanguageModel;
use serde_json::Value;
use url::Url;

use super::{ConfigurationSnapshot, InUse, Saved, ValueSource, key_place};
use crate::secret::{Secret, is_sealed};
use crate::{Actor, Archive, Error, Imports};

pub use answer::Suggestions;
use question::Question;

/// Remote failures never carry a body, a key or an address.
#[derive(Debug)]
pub enum AiError {
    Disabled,
    Settings,
    Failed,
    Timeout,
    Archive(Error),
}

impl From<Error> for AiError {
    fn from(error: Error) -> Self {
        Self::Archive(error)
    }
}

#[derive(Clone, PartialEq)]
struct Service {
    ollama: bool,
    base: Url,
    model: String,
    context: usize,
    timeout: Duration,
    language: Option<String>,
    key: Option<Secret>,
}

fn address(text: &str) -> Result<Url, AiError> {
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

fn defaults(backend: &str) -> Option<(&'static str, &'static str)> {
    match backend {
        "openai-like" => Some(("https://api.openai.com/v1", "gpt-3.5-turbo")),
        "ollama" => Some(("http://localhost:11434", "llama3.1")),
        _ => None,
    }
}

// A key can be entered separately from the service. Bind it to the full
// destination that was selected when the administrator entered it. Never
// copy a base URL from a local secret file into the application database.
pub(super) const KEY_SERVICE: &str = "depaper_llm_key_service";
const KEY: &str = "llm_api_key";

fn binding(backend: &str, base: &Url) -> String {
    use ring::digest::{SHA256, digest};
    let identity = format!("{backend} {base}");
    let bytes = digest(&SHA256, identity.as_bytes());
    Value::from(bytes.as_ref()).to_string()
}

fn destination(saved: &Saved, local: &LanguageModel) -> Result<(String, Url), AiError> {
    let backend = saved
        .text("llm_backend")
        .or_else(|| local.backend.clone())
        .ok_or(AiError::Settings)?;
    let (fallback, _) = defaults(&backend).ok_or(AiError::Settings)?;
    let value = saved.text("llm_endpoint");
    let base = match value {
        Some(value) => address(&value)?,
        None => {
            let endpoint = local.endpoint.as_ref().map(Result::as_deref).transpose();
            address(endpoint.map_err(|_| AiError::Settings)?.unwrap_or(fallback))?
        }
    };
    Ok((backend, base))
}

impl Models {
    /// An unchanged or masked key retains its old binding. The key and
    /// its binding are always written or cleared in the same transaction.
    pub(super) fn bind_key(&self, current: &Saved, changes: &mut super::Rows) {
        let Some(key) = changes.get(KEY) else {
            return;
        };
        let service = key.as_ref().and_then(|_| {
            let mut next = Saved(current.0.clone());
            for field in ["llm_endpoint", "llm_backend"] {
                if let Some(value) = changes.get(field) {
                    if let Some(value) = value {
                        next.0.insert(field.to_owned(), value.clone());
                    } else {
                        next.0.remove(field);
                    }
                }
            }
            let (kind, base) = destination(&next, &self.local).ok()?;
            Some(binding(&kind, &base))
        });
        changes.insert(KEY_SERVICE, service);
    }
}

impl Service {
    fn read(saved: &Saved, archive: &Archive, local: &LanguageModel) -> Result<Self, AiError> {
        if !saved.boolean("ai_enabled").unwrap_or(local.enabled) {
            return Err(AiError::Disabled);
        }
        let text = |name, fallback: &Option<String>| {
            saved
                .text(name)
                .or_else(|| fallback.clone().filter(|s| !s.trim().is_empty()))
        };
        let (backend, base) = destination(saved, local)?;
        let (_, default_model) = defaults(&backend).ok_or(AiError::Settings)?;
        let ollama = backend == "ollama";
        if !local.internal {
            let ip = match base.host() {
                Some(url::Host::Ipv4(v)) => Some(v.into()),
                Some(url::Host::Ipv6(v)) => Some(v.into()),
                _ => None,
            };
            if ip.is_some_and(|v| !super::remote::model_address(v)) {
                return Err(AiError::Settings);
            }
        }
        let (kind, approved) = local
            .approval
            .as_deref()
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
        let key = match saved
            .0
            .get("llm_api_key")
            .filter(|s| s.as_str() != "null" && s.as_str() != "\"\"")
        {
            Some(data) => {
                if !is_sealed(data) || saved.0.get(KEY_SERVICE) != Some(&binding(&backend, &base)) {
                    return Err(AiError::Settings);
                }
                let clear = archive
                    .seal()
                    .map_err(|_| AiError::Settings)?
                    .open(data, &key_place("llm_api_key"))
                    .map_err(|_| AiError::Settings)?;
                let key = serde_json::from_str::<String>(clear.expose())
                    .map_err(|_| AiError::Settings)?;
                Some(Secret::new(key))
            }
            None => {
                if local.api_key.is_some() {
                    let (kind, original) = destination(&Saved(Default::default()), local)?;
                    if kind != backend || original != base {
                        return Err(AiError::Settings);
                    }
                }
                local
                    .api_key
                    .clone()
                    .transpose()
                    .map_err(|_| AiError::Settings)?
                    .map(Secret::new)
            }
        };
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
            model: text("llm_model", &local.model).unwrap_or_else(|| default_model.to_owned()),
            context: usize::try_from(number("llm_context_size", local.context, 8192)?)
                .map_err(|_| AiError::Settings)?,
            timeout: Duration::from_secs(number("llm_request_timeout", local.timeout, 120)?),
            language: text("llm_output_language", &local.language),
        })
    }
}

/// A process-local cache. Neither document text nor model credentials
/// are needed after a request. Rebuild the question before every hit.
struct Recent {
    key: [u8; 32],
    at: Instant,
    suggestions: Suggestions,
}

#[derive(Clone)]
pub struct Models {
    local: LanguageModel,
    recent: Arc<Mutex<VecDeque<Recent>>>,
}

impl std::fmt::Debug for Models {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Models").finish_non_exhaustive()
    }
}

impl Models {
    pub fn new(local: LanguageModel) -> Self {
        Self {
            local,
            recent: Arc::default(),
        }
    }

    /// Settings before the local approval check. Use the same snapshot as the
    /// edit form and keep keys and external text (including secret files) private.
    pub fn describe(&self, snapshot: &mut ConfigurationSnapshot) {
        let saved = |name| {
            snapshot
                .values
                .iter()
                .find(|(field, _)| *field == name)
                .map(|(_, v)| v)
                .filter(|v| !v.is_null() && !v.as_str().is_some_and(|s| s.trim().is_empty()))
        };
        let local = &self.local;
        let backend = saved("llm_backend")
            .and_then(Value::as_str)
            .or(local.backend.as_deref())
            .and_then(defaults);
        for (name, external, fallback) in [
            ("ai_enabled", None, Value::Bool(local.enabled)),
            ("llm_backend", local.backend.as_ref(), Value::Null),
            (
                "llm_endpoint",
                local
                    .endpoint
                    .as_ref()
                    .and_then(|value| value.as_ref().ok()),
                if matches!(local.endpoint, Some(Err(_))) {
                    Value::Null
                } else {
                    backend.map(|v| v.0).into()
                },
            ),
            (
                "llm_model",
                local.model.as_ref(),
                backend.map(|v| v.1).into(),
            ),
            ("llm_output_language", local.language.as_ref(), Value::Null),
            (
                "llm_api_key",
                local.api_key.as_ref().and_then(|value| value.as_ref().ok()),
                Value::Null,
            ),
            (
                "llm_request_timeout",
                None,
                local.timeout.unwrap_or(120).into(),
            ),
            (
                "llm_context_size",
                None,
                local.context.unwrap_or(8192).into(),
            ),
        ] {
            if let Some(item) = snapshot.in_use.get_mut(name) {
                if let Some(value) = saved(name) {
                    *item = InUse {
                        source: ValueSource::Configuration,
                        value: if name == "llm_api_key" {
                            Value::Null
                        } else {
                            value.clone()
                        },
                    };
                } else if external.is_some() {
                    *item = InUse {
                        source: ValueSource::Environment,
                        value: Value::Null,
                    };
                } else {
                    item.value = fallback;
                }
            }
        }
    }

    pub async fn enabled(&self, archive: &Archive) -> Result<bool, Error> {
        if self.local.approval.is_none() {
            return Ok(false);
        }
        let saved = archive.saved_configuration().await?;
        Ok(Service::read(&saved, archive, &self.local).is_ok())
    }

    async fn service(&self, archive: &Archive) -> Result<Service, AiError> {
        let saved = archive.saved_configuration().await?;
        Service::read(&saved, archive, &self.local)
    }

    pub async fn suggestions(
        &self,
        imports: &Imports,
        actor: &Actor,
        id: i64,
    ) -> Result<Suggestions, AiError> {
        let archive = imports.archive();
        let service = self.service(archive).await?;
        let user = actor.user_id().ok_or(Error::NotFound)?;
        let run = async {
            let question = Question::read(archive, actor, id, &service).await?;
            let key = question.key(&service, user, id);
            let cached = {
                let mut recent = self.recent.lock().unwrap();
                recent.retain(|entry| entry.at.elapsed() < Duration::from_secs(50 * 60));
                recent
                    .iter()
                    .find(|entry| entry.key == key)
                    .map(|entry| entry.suggestions.clone())
            };
            let check = async || {
                if self.service(archive).await? != service {
                    return Err(AiError::Settings);
                }
                question.recheck(archive, user, id, &service).await
            };
            if let Some(answer) = cached {
                check().await?;
                return Ok(answer);
            }
            let ask = async |purpose: &str, data: Value| {
                let request = service.prepare(&self.local, purpose, data).await?;
                check().await?;
                service.call(request).await
            };
            let raw = ask(question::PURPOSE, question.data.clone()).await?;
            let mut answer = Suggestions::read(&raw, &question.labels)?;
            if let Some(language) = &question.language {
                let data = answer.for_translation(language);
                let translated = ask(answer::TRANSLATE, data).await?;
                answer.translate(&translated, &question.labels)?;
            }
            check().await?;
            let mut recent = self.recent.lock().unwrap();
            if recent.len() >= 256 {
                recent.pop_front();
            }
            recent.push_back(Recent {
                key,
                at: Instant::now(),
                suggestions: answer.clone(),
            });
            Ok(answer)
        };
        tokio::time::timeout(service.timeout.saturating_mul(2), run)
            .await
            .map_err(|_| AiError::Timeout)?
    }
}
