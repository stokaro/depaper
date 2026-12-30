//! Azure Document Intelligence, prebuilt-read, API 2024-11-30.
//! The operator approves one base address. A job name from the service
//! must belong to that same model and origin before we use the key again.
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use depaper_processing::{Error, InstallationError, Result, Stop};
use futures_util::stream;
use http_body_util::StreamBody;
use hyper::body::{Bytes, Frame};
use reqwest::header::{CONTENT_LENGTH, CONTENT_TYPE, HeaderValue};
use reqwest::{Body, Client, Method, Response, StatusCode};
use serde::Deserialize;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{sleep, timeout};
use url::{Host, Url};

use crate::configuration::OcrService;

const MODEL: &str = "documentintelligence/documentModels/prebuilt-read";
const API: &str = "api-version=2024-11-30";
const LIMIT: Duration = Duration::from_secs(600);
const PER_CALL: Duration = Duration::from_secs(120);
const MAX_RESULT: usize = 128 << 20;
const MAX_PDF: u64 = 1 << 30;

fn failed(reason: &'static str) -> Error {
    InstallationError::RemoteOcr {
        reason: reason.into(),
    }
    .into()
}

#[derive(Deserialize)]
struct Operation {
    status: String,
    #[serde(rename = "analyzeResult")]
    result: Option<Reading>,
}

#[derive(Deserialize)]
struct Reading {
    content: String,
}

/// Avoid another document-sized allocation. Only the last piece can need
/// padding, so the concatenation is the encoding of the whole file.
async fn source(path: &Path) -> Result<(Body, u64)> {
    const CHUNK: u64 = 48 * 1024;
    const BEGIN: &str = "{\"base64Source\":\"";
    const END: &str = "\"}";
    let file = File::open(path).await?;
    let size = file.metadata().await?.len();
    let length = size
        .div_ceil(3)
        .checked_mul(4)
        .and_then(|n| n.checked_add((BEGIN.len() + END.len()) as u64))
        .ok_or_else(|| failed("the file is too large to encode"))?;
    let frames = stream::try_unfold((file, size, true), |(mut file, left, first)| async move {
        if !first && left == 0 {
            return Ok::<_, std::io::Error>(None);
        }
        let count = left.min(CHUNK);
        let mut data = vec![0; count as usize];
        file.read_exact(&mut data).await?;
        let mut encoded = String::new();
        if first {
            encoded.push_str(BEGIN);
        }
        STANDARD.encode_string(data, &mut encoded);
        if count == left {
            encoded.push_str(END);
        }
        let frame = Frame::data(Bytes::from(encoded));
        Ok(Some((frame, (file, left - count, false))))
    });
    Ok((Body::wrap(StreamBody::new(frames)), length))
}

async fn operation(mut response: Response) -> Result<Operation> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| failed("cannot read the result"))?
    {
        if chunk.len() > MAX_RESULT - bytes.len() {
            return Err(failed("the service result is too large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| failed("invalid status or result"))
}

async fn pdf(mut response: Response, path: &Path) -> Result<()> {
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .open(path)
        .await?;
    let mut left = MAX_PDF;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| failed("cannot read the PDF"))?
    {
        left = left
            .checked_sub(chunk.len() as u64)
            .ok_or_else(|| failed("the service PDF is too large"))?;
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    Ok(())
}

impl OcrService {
    fn model(&self) -> String {
        format!("{}/{MODEL}", self.endpoint.as_str().trim_end_matches('/'))
    }

    fn result_url(&self, location: &str) -> Result<Url> {
        let invalid = || failed("unexpected operation location");
        let url = Url::parse(location).map_err(|_| invalid())?;
        let path = format!("{}/analyzeResults/", self.model());
        let Some(id) = url
            .as_str()
            .strip_prefix(&path)
            .and_then(|rest| rest.split(['?', '#']).next())
        else {
            return Err(invalid());
        };
        if url.origin() != self.endpoint.origin()
            || url.fragment().is_some()
            || id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(invalid());
        }
        Ok(url)
    }

    /// Check all DNS answers and connect only to those addresses. Never
    /// follow a redirect or retransmit a document after a failed request.
    async fn client(&self, url: &Url) -> Result<Client> {
        let port = url
            .port_or_known_default()
            .ok_or_else(|| failed("missing port"))?;
        let host = url.host().ok_or_else(|| failed("missing host"))?;
        let addresses = match host {
            Host::Ipv4(ip) => vec![SocketAddr::new(ip.into(), port)],
            Host::Ipv6(ip) => vec![SocketAddr::new(ip.into(), port)],
            Host::Domain(name) => tokio::net::lookup_host((name, port))
                .await
                .map_err(|_| failed("cannot resolve the service name"))?
                .collect(),
        };
        if addresses.is_empty()
            || (!self.allow_internal && addresses.iter().any(|a| !depaper_mail::is_public(a.ip())))
        {
            return Err(failed(
                "the endpoint has no address or uses a disallowed address",
            ));
        }
        let mut builder = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(PER_CALL);
        if let Host::Domain(name) = host {
            builder = builder.resolve_to_addrs(name, &addresses);
        }
        builder
            .build()
            .map_err(|_| failed("cannot prepare the connection"))
    }

    async fn call(&self, url: Url, file: Option<&Path>) -> Result<Response> {
        if url.origin() != self.endpoint.origin() {
            return Err(failed("the service address changed"));
        }
        let client = self.client(&url).await?;
        let mut key =
            HeaderValue::from_str(self.key.expose()).map_err(|_| failed("invalid service key"))?;
        key.set_sensitive(true);
        let (request, wanted) = if let Some(file) = file {
            let (body, length) = source(file).await?;
            let post = client
                .request(Method::POST, url)
                .header(CONTENT_TYPE, "application/json")
                .header(CONTENT_LENGTH, length)
                .body(body);
            (post, StatusCode::ACCEPTED)
        } else {
            (client.get(url), StatusCode::OK)
        };
        let response = request
            .header("Ocp-Apim-Subscription-Key", key)
            .send()
            .await
            .map_err(|_| failed("request failed"))?;
        match response.status() {
            status if status == wanted => Ok(response),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                Err(failed("the service refused access"))
            }
            status if status.is_redirection() => Err(failed("the service redirected the request")),
            _ => Err(failed("the service refused the request")),
        }
    }

    async fn analyze(&self, file: &Path, output: &Path) -> Result<String> {
        let path = format!(
            "{}:analyze?{API}&outputContentFormat=text&output=pdf",
            self.model()
        );
        let start = Url::parse(&path).map_err(|_| failed("invalid service address"))?;
        let response = self.call(start, Some(file)).await?;
        let location = response
            .headers()
            .get("Operation-Location")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| failed("missing operation location"))?;
        let mut url = self.result_url(location)?;
        drop(response);
        loop {
            let answer = operation(self.call(url.clone(), None).await?).await?;
            match answer.status.as_str() {
                "notStarted" | "running" => sleep(Duration::from_secs(2)).await,
                "succeeded" => {
                    let text = answer
                        .result
                        .ok_or_else(|| failed("missing recognition result"))?
                        .content;
                    let path = format!("{}/pdf", url.path());
                    url.set_path(&path);
                    url.set_query(Some(API));
                    pdf(self.call(url, None).await?, output).await?;
                    return Ok(text);
                }
                "failed" => return Err(failed("the service could not read the file")),
                _ => return Err(failed("unknown operation status")),
            }
        }
    }

    pub(super) async fn read(&self, file: &Path, output: &Path, stop: &Stop) -> Result<String> {
        let canceled = async {
            while !stop.is_stopped() {
                sleep(Duration::from_millis(100)).await;
            }
        };
        tokio::select! {
            biased;
            () = canceled => Err(Error::Canceled),
            result = timeout(LIMIT, self.analyze(file,output)) =>
                result.map_err(|_| failed("timed out waiting for the service"))?,
        }
    }
}
