//! Decode the provider protocol before sending plain UTF-8 to the reader.
//! A transport chunk can end at any byte, even inside a character.
use super::AiError;
use serde_json::Value;

pub(super) const MARK: &str = "__PAPERLESS_CHAT_METADATA__";
const MAX: usize = 4 * 1024 * 1024;

#[derive(Default)]
struct Decoder {
    pending: Vec<u8>,
    held: String,
    done: bool,
    seen: usize,
}

impl Decoder {
    fn append(&mut self, data: &str, out: &mut String) {
        // Keep only a suffix that can still become the reserved delimiter.
        for ch in data.chars() {
            self.held.push(ch);
            while !MARK.starts_with(&self.held) {
                out.push(self.held.remove(0));
            }
            if self.held == MARK {
                self.held.clear();
            }
        }
    }

    fn line(&mut self, line: &[u8], ollama: bool, out: &mut String) -> Result<(), AiError> {
        let line = std::str::from_utf8(line)
            .map_err(|_| AiError::Failed)?
            .trim();
        if line.is_empty() || line.starts_with(':') {
            return Ok(());
        }
        let data = if ollama {
            line
        } else if let Some(data) = line.strip_prefix("data:") {
            let data = data.trim();
            if data == "[DONE]" {
                self.done = true;
                return Ok(());
            }
            data
        } else if line.starts_with("event:") || line.starts_with("id:") {
            return Ok(());
        } else {
            return Err(AiError::Failed);
        };
        let body: Value = serde_json::from_str(data).map_err(|_| AiError::Failed)?;
        if !body["error"].is_null() {
            return Err(AiError::Failed);
        }
        let text = if ollama {
            self.done = body["done"].as_bool().ok_or(AiError::Failed)?;
            if self.done
                && body["done_reason"]
                    .as_str()
                    .is_some_and(|reason| reason != "stop")
            {
                return Err(AiError::Failed);
            }
            &body["message"]["content"]
        } else {
            // The final usage event has no choices.
            let choices = body["choices"].as_array().ok_or(AiError::Failed)?;
            let Some(choice) = choices
                .iter()
                .find(|c| c["index"].as_u64().unwrap_or(0) == 0)
            else {
                return Ok(());
            };
            if choice["finish_reason"]
                .as_str()
                .is_some_and(|reason| reason != "stop")
            {
                return Err(AiError::Failed);
            }
            &choice["delta"]["content"]
        };
        if !text.is_null() {
            self.append(text.as_str().ok_or(AiError::Failed)?, out)
        }
        Ok(())
    }

    fn push(&mut self, data: &[u8], ollama: bool, eof: bool) -> Result<String, AiError> {
        self.seen += data.len();
        if self.seen > MAX {
            return Err(AiError::Failed);
        }
        let mut out = String::new();
        for part in data.split_inclusive(|&b| b == b'\n') {
            self.pending.extend_from_slice(part);
            if part.ends_with(b"\n") {
                let mut line = std::mem::take(&mut self.pending);
                self.line(&line, ollama, &mut out)?;
                line.clear();
                self.pending = line;
                if self.done {
                    break;
                }
            }
        }
        if eof && !self.done {
            let last = std::mem::take(&mut self.pending);
            self.line(&last, ollama, &mut out)?;
            if !self.done {
                return Err(AiError::Unavailable);
            }
        }
        if self.done {
            out.push_str(&std::mem::take(&mut self.held))
        }
        Ok(out)
    }
}

pub(super) struct Reply {
    response: reqwest::Response,
    ollama: bool,
    decoder: Decoder,
    answered: bool,
}

impl Reply {
    pub fn new(response: reqwest::Response, ollama: bool) -> Self {
        Self {
            response,
            ollama,
            decoder: Decoder::default(),
            answered: false,
        }
    }
    pub async fn read(&mut self) -> Result<Option<String>, AiError> {
        while !self.decoder.done {
            let bytes = self
                .response
                .chunk()
                .await
                .map_err(|_| AiError::Unavailable)?;
            let text = self.decoder.push(
                bytes.as_deref().unwrap_or_default(),
                self.ollama,
                bytes.is_none(),
            )?;
            if !text.is_empty() {
                self.answered |= !text.trim().is_empty();
                return Ok(Some(text));
            }
        }
        if !self.answered {
            return Err(AiError::Failed);
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chat_preserves_unicode_and_reserves_the_marker_across_arbitrary_boundaries() {
        for (ollama, wire) in [
            (
                true,
                "{\"message\":{\"content\":\"říjen __PAPER\"},\"done\":false}\n{\"message\":{\"content\":\"LESS_CHAT_METADATA__⭐\"},\"done\":true}",
            ),
            (
                false,
                "data: {\"choices\":[{\"delta\":{\"content\":\"říjen __PAPER\"}}]}\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"LESS_CHAT_METADATA__⭐\"}}]}\r\n\r\ndata: [DONE]\n\n",
            ),
        ] {
            let mut decoder = Decoder::default();
            let mut out = String::new();
            for byte in wire.as_bytes().chunks(1) {
                out.push_str(&decoder.push(byte, ollama, false).unwrap());
            }
            out.push_str(&decoder.push(&[], ollama, true).unwrap());
            assert_eq!(out, "říjen ⭐");
        }
    }

    #[test]
    fn chat_rejects_an_interrupted_or_failed_stream() {
        for line in [
            "data: {\"choices\":[]}\n",
            "data: {\"error\":{}}\n",
            "data: bad\n",
        ] {
            assert!(
                Decoder::default()
                    .push(line.as_bytes(), false, true)
                    .is_err()
            );
        }
    }

    #[test]
    fn chat_rejects_an_explicitly_truncated_ollama_answer() {
        let wire =
            b"{\"message\":{\"content\":\"partial\"},\"done\":true,\"done_reason\":\"length\"}\n";
        assert!(Decoder::default().push(wire, true, true).is_err());
    }
}
