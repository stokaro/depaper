//! A provider for a single index generation. Recheck both the effective
//! settings and the caller's inputs after DNS, just before each request.
use super::{AiError, Archive, Models, Purpose, Service};
use serde_json::{Value, json};

#[derive(Clone)]
pub struct Embeddings {
    models: Models,
    pub(super) service: Service,
    chunk: usize,
    confirmation: String,
    approved_count: u64,
}

impl Models {
    /// A missing backend or local permission leaves the index off.
    pub async fn embeddings(&self, archive: &Archive) -> Result<Option<Embeddings>, AiError> {
        let local = &self.local;
        let saved = archive.saved_configuration().await?;
        if !saved.boolean("ai_enabled").unwrap_or(local.enabled) {
            return Ok(None);
        }
        let backend = saved
            .text("llm_embedding_backend")
            .or_else(|| local.embedding_backend.clone());
        match backend.as_deref() {
            None => return Ok(None),
            Some("huggingface") => {
                static WARNED: std::sync::Once = std::sync::Once::new();
                WARNED.call_once(|| tracing::warn!(
                    "The built-in Hugging Face model is unavailable. Use Ollama for local embeddings."
                ));
                return Ok(None);
            }
            _ if local.embedding_approval.is_none() => return Ok(None),
            _ => {}
        }
        let service = Service::read(&saved, archive, local, Purpose::Embedding)?;
        let (target, receipt) = local
            .embedding_approval
            .as_deref()
            .and_then(|v| v.rsplit_once(' '))
            .ok_or(AiError::Settings)?;
        let approved_count = receipt
            .split_once('-')
            .and_then(|(count, _)| count.parse::<u64>().ok())
            .ok_or(AiError::Settings)?;
        let source = crate::search::embedding_identity(archive).await?;
        if receipt != Embeddings::receipt(target, &source, approved_count) {
            return Err(AiError::Settings);
        }
        let chunk = saved
            .0
            .get("llm_embedding_chunk_size")
            .and_then(|s| serde_json::from_str::<i64>(s).ok())
            .or(local.chunk_size)
            .unwrap_or(1024);
        let chunk = usize::try_from(chunk).map_err(|_| AiError::Settings)?;
        if chunk == 0 || chunk > service.context {
            return Err(AiError::Settings);
        }
        Ok(Some(Embeddings {
            models: self.clone(),
            service,
            chunk,
            confirmation: receipt.to_owned(),
            approved_count,
        }))
    }
}

impl Embeddings {
    /// The local administrator confirms a specific service and the number
    /// of active documents in this installation. A takeover starts a new
    /// archive even when the database keeps its installation ID.
    pub fn approval(service: &str, uuid: &str, takeover: Option<i64>, active: u64) -> String {
        let source = format!("{uuid}/{takeover:?}");
        let marker = Self::receipt(service, &source, active);
        format!("{service} {marker}")
    }

    fn receipt(service: &str, source: &str, active: u64) -> String {
        use ring::digest::{SHA256, digest};
        use std::fmt::Write;
        let input = json!([service, source, active]);
        let bytes = digest(&SHA256, input.to_string().as_bytes());
        let mut stamp = format!("{active}-");
        for byte in bytes.as_ref() {
            let _ = write!(stamp, "{byte:02x}");
        }
        stamp
    }

    pub(crate) fn confirmation(&self) -> &str {
        &self.confirmation
    }

    pub(crate) fn approved_count(&self) -> u64 {
        self.approved_count
    }

    pub fn chunk_size(&self) -> usize {
        self.chunk
    }

    /// The index stores a fingerprint, never the address or credentials.
    pub fn fingerprint(&self) -> Vec<u8> {
        use ring::digest::{SHA256, digest};
        let service = &self.service;
        let identity = json!([
            service.ollama,
            service.base.as_str(),
            service.model,
            service.context,
            self.chunk
        ]);
        digest(&SHA256, identity.to_string().as_bytes())
            .as_ref()
            .to_vec()
    }

    pub async fn check(&self, archive: &Archive) -> Result<(), AiError> {
        let current = self
            .models
            .embeddings(archive)
            .await?
            .ok_or(AiError::Disabled)?;
        if current.service != self.service || current.chunk != self.chunk {
            return Err(AiError::Settings);
        }
        Ok(())
    }

    /// Pass a snapshot check for the document or the active reader.
    pub async fn encode<F: Future<Output = Result<(), AiError>> + Send>(
        &self,
        archive: &Archive,
        pieces: &[String],
        check: impl Fn() -> F + Send + Sync,
    ) -> Result<Vec<Vec<f32>>, AiError> {
        let service = &self.service;
        let run = async {
            let mut rows = Vec::new();
            for batch in pieces.chunks(16) {
                let client = service.client(self.models.local.internal).await?;
                let mut url = service.base.clone();
                let mut path = url.path_segments_mut().map_err(|_| AiError::Settings)?;
                path.pop_if_empty();
                let body = if service.ollama {
                    path.extend(["api", "embed"]);
                    json!({"model":service.model,"input":batch,"truncate":false,"options":{"num_ctx":service.context}})
                } else {
                    path.push("embeddings");
                    json!({"model":service.model,"input":batch,"encoding_format":"float"})
                };
                drop(path);
                let request = service.post(client, url, body)?;
                self.check(archive).await?;
                check().await?;
                let response = Service::response(request, 4 * 1024 * 1024).await?;
                rows.extend(read(response, service.ollama, batch.len())?);
            }
            if rows.windows(2).any(|p| p[0].len() != p[1].len()) {
                return Err(AiError::Failed);
            }
            self.check(archive).await?;
            check().await?;
            Ok(rows)
        };
        tokio::time::timeout(service.timeout.saturating_mul(2), run)
            .await
            .map_err(|_| AiError::Timeout)?
    }
}

fn read(mut value: Value, ollama: bool, count: usize) -> Result<Vec<Vec<f32>>, AiError> {
    let source = if ollama { "embeddings" } else { "data" };
    let rows = value[source]
        .as_array_mut()
        .filter(|v| v.len() == count)
        .ok_or(AiError::Failed)?;
    let mut result = vec![Vec::new(); count];
    for (pos, row) in rows.iter_mut().enumerate() {
        let (index, vector) = if ollama {
            (pos, row.take())
        } else {
            let index = row["index"]
                .as_u64()
                .and_then(|i| usize::try_from(i).ok())
                .ok_or(AiError::Failed)?;
            (index, row["embedding"].take())
        };
        let slot = result
            .get_mut(index)
            .filter(|r| r.is_empty())
            .ok_or(AiError::Failed)?;
        let values: Vec<f32> = serde_json::from_value(vector).map_err(|_| AiError::Failed)?;
        if !values.iter().any(|v| *v != 0.0) || values.iter().any(|v| !v.is_finite()) {
            return Err(AiError::Failed);
        }
        *slot = values;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_answer_needs_a_vector_for_each_piece() {
        let first = json!({"index":0,"embedding":[0.25,0.5]});
        let second = json!({"index":1,"embedding":[0.5,-0.5]});
        assert_eq!(
            read(json!({"data":[second,first]}), false, 2).unwrap(),
            [[0.25, 0.5], [0.5, -0.5]]
        );
        for bad in [
            json!([first, first]),
            json!([first]),
            json!([second, second]),
            json!([first,{"index":12,"embedding":[1,2]}]),
        ] {
            assert!(read(json!({"data":bad}), false, 2).is_err());
        }
        for bad in [
            json!([[]]),
            json!([[0.0]]),
            json!([[1.0e120]]),
            json!([["missing"]]),
        ] {
            assert!(read(json!({"embeddings":bad}), true, 1).is_err());
        }
    }
}
