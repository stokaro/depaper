//! Deliver one approved workflow request. Only the background worker
//! decides whether a second attempt is due.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::net::SocketAddr;
use std::time::Duration;

use depaper_core::{WebhookContent, WebhookRequest, WebhookResult, WebhookSender};
use depaper_mail::Attachment;
use futures_util::future::BoxFuture;
use reqwest::header::{
    CONNECTION, CONTENT_LENGTH, CONTENT_TYPE, HOST, HeaderMap, HeaderName, HeaderValue,
    TRANSFER_ENCODING, UPGRADE,
};
use reqwest::{Client, StatusCode};
use tokio::time::timeout;
use url::{Host, Url};

const DEADLINE: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub struct Webhooks {
    schemes: Vec<String>,
    ports: Vec<u16>,
    internal: bool,
}

impl Webhooks {
    pub fn new(settings: &depaper_config::Settings) -> Self {
        Self {
            schemes: settings.webhook_schemes.clone(),
            ports: settings.webhook_ports.clone(),
            internal: settings.webhook_internal,
        }
    }

    fn destination(&self, address: &str) -> Result<Url, &'static str> {
        let url = Url::parse(address).map_err(|_| "invalid address")?;
        if !matches!(url.scheme(), "http" | "https")
            || !self.schemes.iter().any(|name| name == url.scheme())
        {
            return Err("scheme is not allowed");
        }
        if !url.has_host() || !url.username().is_empty() || url.password().is_some() {
            return Err("a host without login information is required");
        }
        let port = url.port_or_known_default().ok_or("missing port")?;
        if port == 0 || (!self.ports.is_empty() && !self.ports.contains(&port)) {
            return Err("port is not allowed");
        }
        Ok(url)
    }

    fn permits(&self, addresses: &[SocketAddr]) -> bool {
        !addresses.is_empty()
            && (self.internal || addresses.iter().all(|a| depaper_mail::is_public(a.ip())))
    }

    async fn client(&self, url: &Url) -> Result<Client, &'static str> {
        let port = url.port_or_known_default().ok_or("missing port")?;
        let host = url.host().ok_or("missing host")?;
        let addresses = match host {
            Host::Ipv4(ip) => vec![SocketAddr::new(ip.into(), port)],
            Host::Ipv6(ip) => vec![SocketAddr::new(ip.into(), port)],
            Host::Domain(name) => tokio::net::lookup_host((name, port))
                .await
                .map_err(|_| "cannot resolve host")?
                .collect(),
        };
        if !self.permits(&addresses) {
            return Err("host has no address or an internal address is not allowed");
        }
        let mut builder = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(DEADLINE);
        // Keep the original URL for Host and certificate verification. Make
        // a new client per attempt so no connection or DNS result is reused.
        if let Host::Domain(name) = host {
            builder = builder.resolve_to_addrs(name, &addresses);
        }
        builder.build().map_err(|_| "cannot prepare the connection")
    }

    async fn attempt(
        &self,
        request: WebhookRequest,
        file: Option<Attachment>,
    ) -> Result<StatusCode, &'static str> {
        let url = self.destination(&request.url)?;
        let client = self.client(&url).await?;
        let answer = post(client, url, request, file)?
            .send()
            .await
            .map_err(|_| "request failed")?;
        Ok(answer.status())
    }
}

impl WebhookSender for Webhooks {
    fn accepts(&self, address: &str) -> bool {
        self.destination(address).is_ok()
    }

    fn send(
        &self,
        request: WebhookRequest,
        file: Option<Attachment>,
    ) -> BoxFuture<'_, WebhookResult> {
        Box::pin(async move {
            // Paths and query strings often contain a token. Never print
            // the request, its headers or a client error with the full URL.
            let destination = Url::parse(&request.url)
                .ok()
                .map(|url| url.origin().ascii_serialization())
                .unwrap_or_default();
            match timeout(DEADLINE, self.attempt(request, file)).await {
                Ok(Ok(status)) if status.is_success() => {
                    tracing::info!(
                        destination,
                        status = status.as_u16(),
                        "workflow webhook delivered"
                    );
                    WebhookResult::Delivered
                }
                Ok(Ok(status)) => {
                    tracing::warn!(
                        destination,
                        status = status.as_u16(),
                        "workflow webhook refused"
                    );
                    WebhookResult::Rejected
                }
                result => {
                    let reason = match result {
                        Ok(Err(reason)) => reason,
                        _ => "no response within five seconds",
                    };
                    tracing::error!(destination, "workflow webhook failed: {reason}");
                    WebhookResult::NoDelivery
                }
            }
        })
    }
}

/// Use the same escaping as browser file uploads. Quotes and line breaks
/// in a file name or a parameter name must stay inside that name.
fn quoted(name: &str) -> String {
    name.replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

fn multipart(
    fields: BTreeMap<String, String>,
    file: Attachment,
) -> Result<(Vec<u8>, String), &'static str> {
    let boundary = crate::random::random_text().ok_or("cannot make a boundary")?;
    let mime = HeaderValue::from_str(&file.media_type).map_err(|_| "invalid media type")?;
    let mime = mime.to_str().map_err(|_| "invalid media type")?;
    let mut body = String::new();
    for (name, value) in fields {
        let name = quoted(&name);
        write!(
            body,
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        )
        .expect("writing to a string");
    }
    let name = quoted(&file.name);
    write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n")
        .expect("writing to a string");
    let mut data = body.into_bytes();
    data.reserve(file.content.len() + boundary.len() + 8);
    data.extend(file.content);
    data.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Ok((data, format!("multipart/form-data; boundary={boundary}")))
}

fn post(
    client: Client,
    url: Url,
    request: WebhookRequest,
    file: Option<Attachment>,
) -> Result<reqwest::RequestBuilder, &'static str> {
    let mut headers = HeaderMap::new();
    for (name, value) in request.headers {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| "invalid header name")?;
        // The connection and framing must describe the actual request.
        if matches!(
            name,
            HOST | CONTENT_LENGTH | TRANSFER_ENCODING | CONNECTION | UPGRADE
        ) {
            continue;
        }
        let value = HeaderValue::from_str(&value).map_err(|_| "invalid header value")?;
        headers.insert(name, value);
    }
    let body = match (request.content, file) {
        (WebhookContent::Text(_), Some(_)) => return Err("a text body cannot include a file"),
        (WebhookContent::Fields(fields), Some(file)) => {
            let (body, content_type) = multipart(fields, file)?;
            let value = HeaderValue::from_str(&content_type).map_err(|_| "invalid boundary")?;
            headers.insert(CONTENT_TYPE, value);
            body
        }
        (content, None) if request.as_json => {
            headers
                .entry(CONTENT_TYPE)
                .or_insert(HeaderValue::from_static("application/json"));
            match content {
                WebhookContent::Text(text) => serde_json::to_vec(&text),
                WebhookContent::Fields(fields) => serde_json::to_vec(&fields),
            }
            .map_err(|_| "invalid JSON")?
        }
        (WebhookContent::Text(body), None) => body.into_bytes(),
        (WebhookContent::Fields(fields), None) => {
            headers
                .entry(CONTENT_TYPE)
                .or_insert(HeaderValue::from_static(
                    "application/x-www-form-urlencoded",
                ));
            form_urlencoded::Serializer::new(String::new())
                .extend_pairs(fields)
                .finish()
                .into_bytes()
        }
    };
    Ok(client.post(url).headers(headers).body(body))
}

#[cfg(test)]
mod tests;
