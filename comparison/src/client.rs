//! Speaks HTTP and WebSocket with a server.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::Value;
use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderName;
use tungstenite::{HandshakeError, Message, WebSocket};
use ureq::Agent;
use ureq::http::{Request, Uri};

use crate::limit;
use crate::rules::RawAnswer;
use crate::traces;

/// How long one answer may take. A slow computer runs the imports.
const TIMEOUT: Duration = Duration::from_secs(60);

/// The largest answer. The API description is the largest one now.
const BODY_LIMIT: u64 = 64 * 1024 * 1024;

pub struct Client {
    agent: Agent,
    /// Without a slash at the end.
    pub base: String,
}

/// A body with its type.
pub type Body = Option<(String, Vec<u8>)>;

impl Client {
    pub fn new(base: &str) -> Self {
        let agent = Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .allow_non_standard_methods(true)
            .timeout_global(Some(TIMEOUT))
            // A server may close a connection at any time. If the next request
            // uses it, the case fails, and nobody finds the reason.
            .max_idle_connections(0)
            .proxy(None)
            .user_agent("depaper-comparison")
            .accept("")
            .build();
        Self {
            agent: agent.into(),
            base: base.trim_end_matches('/').into(),
        }
    }

    pub fn send(
        &self,
        method: &str,
        address: &str,
        headers: &BTreeMap<String, String>,
        body: Body,
    ) -> Result<RawAnswer> {
        let uri: Uri = format!("{}{}", self.base, encode(address)).parse()?;
        let mut request = Request::builder().method(method).uri(uri);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let answer = match body {
            Some((kind, content)) => {
                if !headers
                    .keys()
                    .any(|name| name.eq_ignore_ascii_case("content-type"))
                {
                    request = request.header("content-type", kind);
                }
                self.agent.run(request.body(content)?)
            }
            None => self.agent.run(request.body(())?),
        };
        limit::answered(!matches!(answer, Err(ureq::Error::Timeout(_))));
        let mut answer = answer.with_context(|| format!("{method} {address}"))?;
        let headers = answer.headers().iter().map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_owned(), value)
        });
        // Nothing else sees the answer before this.
        Ok(traces::remove(RawAnswer {
            status: answer.status().as_u16(),
            headers: headers.collect(),
            body: answer
                .body_mut()
                .with_config()
                .limit(BODY_LIMIT)
                .read_to_vec()?,
        }))
    }

    /// Signs in on the web page like a browser. Returns the answer, the cookies
    /// and the value for the header `X-CSRFToken`.
    pub fn sign_in(
        &self,
        user: &str,
        password: &str,
        headers: &BTreeMap<String, String>,
    ) -> Result<(RawAnswer, String, String)> {
        const PAGE: &str = "/accounts/login/";
        let mut cookies = Cookies::default();
        cookies.take(&self.send("GET", PAGE, &BTreeMap::new(), None)?);
        let mut headers = headers.clone();
        headers.insert("Cookie".into(), cookies.header());
        headers.insert("X-CSRFToken".into(), cookies.value("csrftoken"));
        let form = BTreeMap::from([
            ("login".into(), user.into()),
            ("password".into(), password.into()),
        ]);
        let answer = self.send("POST", PAGE, &headers, Some(form_body(&form)))?;
        cookies.take(&answer);
        Ok((answer, cookies.header(), cookies.value("csrftoken")))
    }

    /// Opens the live connection with these headers, or returns the status of the
    /// refusal. Without another `Origin`, it is the one of the server.
    pub fn listen(&self, headers: &BTreeMap<String, String>) -> Result<Result<Live, u16>> {
        let address = self.base.replacen("http", "ws", 1) + "/ws/status/";
        let mut request = address.into_client_request()?;
        request.headers_mut().insert("Origin", self.base.parse()?);
        for (name, value) in headers {
            let name: HeaderName = name.parse()?;
            request.headers_mut().insert(name, value.parse()?);
        }
        let uri = request.uri().clone();
        let host = uri.authority().context("the address has no host")?.as_str();
        let stream = TcpStream::connect(host)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        let socket = match tungstenite::client(request, stream) {
            Ok((socket, _)) => socket,
            Err(HandshakeError::Failure(tungstenite::Error::Http(answer))) => {
                return Ok(Err(answer.status().as_u16()));
            }
            Err(error) => bail!("{error}"),
        };
        // `messages` looks at the clock between two reads.
        socket
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(100)))?;
        Ok(Ok(Live { socket }))
    }
}

#[derive(Default)]
struct Cookies(BTreeMap<String, String>);

impl Cookies {
    fn take(&mut self, answer: &RawAnswer) {
        for (name, value) in &answer.headers {
            let pair = value.split(';').next().unwrap_or_default();
            if let ("set-cookie", Some((name, value))) = (name.as_str(), pair.split_once('=')) {
                self.0.insert(name.into(), value.into());
            }
        }
    }

    fn header(&self) -> String {
        let pairs = self.0.iter().map(|(name, value)| format!("{name}={value}"));
        pairs.collect::<Vec<_>>().join("; ")
    }

    fn value(&self, name: &str) -> String {
        self.0.get(name).cloned().unwrap_or_default()
    }
}

/// An open live connection.
pub struct Live {
    socket: WebSocket<TcpStream>,
}

impl Live {
    /// Collects messages until one of them is the last one, or until the time
    /// is over. The signs of life are left out, because they depend on time.
    pub fn messages(
        &mut self,
        wait: Duration,
        is_last: impl Fn(&Value) -> bool,
    ) -> Result<Vec<Value>> {
        let start = Instant::now();
        let mut messages = Vec::new();
        while start.elapsed() < wait {
            let text = match self.socket.read() {
                Ok(Message::Text(text)) => text,
                Ok(_) => continue,
                Err(tungstenite::Error::Io(error))
                    if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    continue;
                }
                Err(error) => return Err(error).context("the live connection"),
            };
            let mut message: Value = serde_json::from_str(&text)?;
            traces::remove_from(&mut message);
            if message["type"] == "heartbeat" {
                continue;
            }
            let last = is_last(&message);
            messages.push(message);
            if last {
                break;
            }
        }
        Ok(messages)
    }
}

/// Encodes the characters that a URL cannot have, so that a case can use
/// spaces and quotes. A percent sign stays, because a case can encode itself.
fn encode(address: &str) -> String {
    let mut encoded = String::new();
    for byte in address.bytes() {
        if byte.is_ascii_graphic() && !br#""<>\^`{|}"#.contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded += &format!("%{byte:02X}");
        }
    }
    encoded
}

/// Encodes a value that must stay one part of an address or of a form.
pub fn encode_part(text: &str) -> String {
    let bytes = text.bytes().map(|byte| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => {
            char::from(byte).to_string()
        }
        byte => format!("%{byte:02X}"),
    });
    bytes.collect()
}

pub fn form_body(fields: &BTreeMap<String, String>) -> (String, Vec<u8>) {
    let pairs = fields
        .iter()
        .map(|(name, value)| format!("{}={}", encode_part(name), encode_part(value)));
    let body = pairs.collect::<Vec<_>>().join("&");
    (
        "application/x-www-form-urlencoded".into(),
        body.into_bytes(),
    )
}

/// One part of a form: its name, a file name and the content.
pub struct Part {
    pub name: String,
    pub file: Option<String>,
    pub content: Vec<u8>,
}

pub fn multipart_body(parts: &[Part]) -> (String, Vec<u8>) {
    const BOUNDARY: &str = "depaper-comparison-boundary";
    let mut body = Vec::new();
    for part in parts {
        let file = part
            .file
            .as_ref()
            .map(|file| format!("; filename=\"{file}\""))
            .unwrap_or_default();
        let head = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{}\"{file}\r\n\r\n",
            part.name
        );
        body.extend(head.into_bytes());
        body.extend(&part.content);
        body.extend(b"\r\n");
    }
    body.extend(format!("--{BOUNDARY}--\r\n").into_bytes());
    (format!("multipart/form-data; boundary={BOUNDARY}"), body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_can_have_spaces_and_quotes() {
        assert_eq!(
            encode("/api/documents/?query=\"a b\"&title=%C3%A9ü"),
            "/api/documents/?query=%22a%20b%22&title=%C3%A9%C3%BC"
        );
    }

    #[test]
    fn a_form_is_encoded() {
        let form = BTreeMap::from([("login".into(), "a b&c=ü".into())]);
        assert_eq!(form_body(&form).1, b"login=a%20b%26c%3D%C3%BC");
    }
}
