//! A manual request changes neither a document nor its labels. Automatic
//! changes need separate local approval of the service and workflow.

mod answer;
pub(crate) mod automation;
mod chat;
pub use chat::Chat;
mod client;
mod question;
mod service;
mod vectors;

pub(super) use service::{EMBEDDING_KEY_SERVICE, KEY_SERVICE};
use service::{Purpose, defaults, embedding_model};
pub use vectors::Embeddings;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use depaper_config::LanguageModel;
use serde_json::Value;
use url::Url;

use super::{ConfigurationSnapshot, InUse, ValueSource};
use crate::secret::Secret;
use crate::{Actor, Archive, Error, Imports};

pub use answer::Suggestions;
use question::Question;

/// Remote failures never carry a body, a key or an address.
#[derive(Debug)]
pub enum AiError {
    Disabled,
    Settings,
    Failed,
    Unavailable,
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
    /// An administrator can select individual workflows in the local preview.
    /// A stamp identifies one version in one archive and has no authority by itself.
    pub fn workflow_receipt(
        service: &str,
        uuid: &str,
        takeover: Option<i64>,
        id: i64,
        revision: Option<&str>,
    ) -> String {
        use ring::digest::{SHA256, digest};
        use std::fmt::Write;
        let input = serde_json::json!(["workflow", service, uuid, takeover, id, revision]);
        let hash = digest(&SHA256, input.to_string().as_bytes());
        let mut stamp = format!("{id}-");
        for byte in hash.as_ref() {
            let _ = write!(stamp, "{byte:02x}");
        }
        stamp
    }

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
        let embedding = saved("llm_embedding_backend")
            .and_then(Value::as_str)
            .or(local.embedding_backend.as_deref());
        let target = backend.or_else(|| embedding.and_then(defaults));
        for (name, external, fallback) in [
            (
                "llm_embedding_backend",
                local.embedding_backend.as_ref(),
                Value::Null,
            ),
            (
                "llm_embedding_endpoint",
                local
                    .embedding_endpoint
                    .as_ref()
                    .and_then(|v| v.as_ref().ok()),
                Value::Null,
            ),
            (
                "llm_embedding_api_key",
                local.embedding_key.as_ref().and_then(|v| v.as_ref().ok()),
                Value::Null,
            ),
            (
                "llm_embedding_model",
                local.embedding_model.as_ref(),
                embedding.and_then(embedding_model).into(),
            ),
            (
                "llm_embedding_chunk_size",
                None,
                local.chunk_size.unwrap_or(1024).into(),
            ),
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
                        value: if matches!(name, "llm_api_key" | "llm_embedding_api_key") {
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
        let inherited =
            saved("llm_embedding_endpoint").is_none() && local.embedding_endpoint.is_none();
        if inherited && let Some(mut item) = snapshot.in_use.get("llm_endpoint").cloned() {
            if item.source == ValueSource::Default && local.endpoint.is_none() {
                item.value = target.map(|v| v.0).into();
            }
            snapshot.in_use.insert("llm_embedding_endpoint", item);
        }
        if saved("llm_embedding_api_key").is_none()
            && local.embedding_key.is_none()
            && {
                let addresses = super::Saved(
                    [
                        "llm_backend",
                        "llm_endpoint",
                        "llm_embedding_backend",
                        "llm_embedding_endpoint",
                    ]
                    .into_iter()
                    .filter_map(|name| saved(name).map(|v| (name.to_owned(), v.to_string())))
                    .collect(),
                );
                matches!(
                    (Purpose::Language.destination(&addresses, local),
                     Purpose::Embedding.destination(&addresses, local)),
                    (Ok(language), Ok(index)) if language == index
                )
            }
            && let Some(item) = snapshot.in_use.get("llm_api_key").cloned()
        {
            snapshot.in_use.insert("llm_embedding_api_key", item);
        }
    }

    pub async fn enabled(&self, archive: &Archive) -> Result<bool, Error> {
        if self.local.approval.is_none() {
            return Ok(false);
        }
        let saved = archive.saved_configuration().await?;
        Ok(Service::read(&saved, archive, &self.local, Purpose::Language).is_ok())
    }

    async fn service(&self, archive: &Archive) -> Result<Service, AiError> {
        let saved = archive.saved_configuration().await?;
        Service::read(&saved, archive, &self.local, Purpose::Language)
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
