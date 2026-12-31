//! Pinned model requests. Only chat requests take extra parameters.

use std::net::SocketAddr;

use depaper_config::LanguageModel;
use reqwest::{Client, RequestBuilder, header, redirect};
use serde_json::{Value, json};
use url::Host;

use super::super::remote::model_address;
use super::{AiError, Service};

fn problem(error: reqwest::Error) -> AiError {
    if error.is_timeout() {
        AiError::Timeout
    } else {
        AiError::Unavailable
    }
}

impl Service {
    /// Resolve once for this request. A second lookup or a proxy must
    /// not substitute a different destination after the check.
    pub(super) async fn client(&self, internal: bool) -> Result<Client, AiError> {
        let port = self.base.port_or_known_default().ok_or(AiError::Settings)?;
        let mut builder = Client::builder()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .timeout(self.timeout);
        let addresses: Vec<_> = match self.base.host().ok_or(AiError::Settings)? {
            Host::Ipv4(ip) => vec![SocketAddr::new(ip.into(), port)],
            Host::Ipv6(ip) => vec![SocketAddr::new(ip.into(), port)],
            Host::Domain(host) => {
                let found =
                    tokio::time::timeout(self.timeout, tokio::net::lookup_host((host, port)))
                        .await
                        .map_err(|_| AiError::Timeout)?
                        .map_err(|_| AiError::Settings)?;
                let checked: Vec<_> = found.collect();
                builder = builder.resolve_to_addrs(host, &checked);
                checked
            }
        };
        if addresses.is_empty() || (!internal && addresses.iter().any(|a| !model_address(a.ip()))) {
            return Err(AiError::Settings);
        }
        builder.build().map_err(|_| AiError::Settings)
    }

    pub async fn prepare(
        &self,
        local: &LanguageModel,
        purpose: &str,
        data: Value,
    ) -> Result<RequestBuilder, AiError> {
        self.message(local, purpose, data, false).await
    }

    pub(super) async fn message(
        &self,
        local: &LanguageModel,
        purpose: &str,
        data: Value,
        stream: bool,
    ) -> Result<RequestBuilder, AiError> {
        let client = self.client(local.internal).await?;
        let mut url = self.base.clone();
        let path = if self.ollama {
            ["api", "chat"]
        } else {
            ["chat", "completions"]
        };
        url.path_segments_mut()
            .map_err(|_| AiError::Settings)?
            .pop_if_empty()
            .extend(path);
        let mut body = json!({
            "model":self.model,
            "stream":stream,
            "messages":[
                {"role":"system","content":purpose},
                {"role":"user","content":data.to_string()}
            ]
        });
        if self.ollama {
            if !stream {
                body["format"] = json!("json");
            }
            body["options"] = json!({"num_ctx":self.context});
        } else if !stream {
            body["response_format"] = json!({"type":"json_object"});
        }
        if let Some(fields) = body.as_object_mut() {
            fields.extend(local.extra.clone());
        }
        self.post(client, url, body)
    }

    pub(super) fn post(
        &self,
        client: Client,
        url: url::Url,
        body: Value,
    ) -> Result<RequestBuilder, AiError> {
        let mut request = client
            .post(url)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.to_string());
        if let Some(key) = &self.key {
            let mut value = header::HeaderValue::from_str(&format!("Bearer {}", key.expose()))
                .map_err(|_| AiError::Settings)?;
            value.set_sensitive(true);
            request = request.header(header::AUTHORIZATION, value);
        }
        Ok(request)
    }

    pub async fn call(&self, request: RequestBuilder) -> Result<Value, AiError> {
        let data = Self::response(request, 1024 * 1024).await?;
        let message = if self.ollama {
            &data["message"]
        } else {
            &data["choices"][0]["message"]
        };
        let text = message["content"].as_str().ok_or(AiError::Failed)?;
        serde_json::from_str(text).map_err(|_| AiError::Failed)
    }

    pub(super) async fn response(request: RequestBuilder, limit: usize) -> Result<Value, AiError> {
        let mut response = request.send().await.map_err(problem)?;
        if !response.status().is_success() {
            // These errors can be specific to one input. Stop the run on
            // an outage, a rate limit, or a rejected credential.
            return Err(match response.status().as_u16() {
                400 | 413 | 422 => AiError::Failed,
                _ => AiError::Unavailable,
            });
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(problem)? {
            if bytes.len() + chunk.len() > limit {
                return Err(AiError::Failed);
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| AiError::Failed)
    }
}
