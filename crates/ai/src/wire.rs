//! What goes on the wire for each provider kind, and how replies are read: endpoint,
//! JSON body, headers, model list, SSE / NDJSON chunks and HTTP status errors. Pure:
//! no IO, no engine.

use std::collections::BTreeMap;

use sendrook_model::{AiAuthScheme, AiProvider};
use serde_json::{Map, Value, json};

use sendrook_engine::{EngineError, sensitive};

use crate::{AI_MAX_TOKENS, AI_MESSAGE_LIMIT, AI_NDJSON_LINE_LIMIT, ANTHROPIC_VERSION};

/// Headers the wire itself sets; a custom header may not replace them.
const WIRE_HEADERS: [&str; 5] = [
    "anthropic-version",
    "content-type",
    "accept",
    "host",
    "content-length",
];

/// One decoded piece of a reply stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiChunk {
    Delta(String),
    Done,
    ProviderError { message: String },
}

/// `base` without its trailing `/`, or the kind's default (a gateway has none).
fn base_of(p: AiProvider, base: Option<&str>) -> &str {
    let base = base.unwrap_or(match p {
        AiProvider::Gateway => "",
        AiProvider::Anthropic => "https://api.anthropic.com",
        AiProvider::OpenAi => "https://api.openai.com",
        AiProvider::Ollama => "http://127.0.0.1:11434",
    });
    base.trim_end_matches('/')
}

/// Whether kind `p` speaks the Anthropic Messages wire.
fn is_messages(p: AiProvider) -> bool {
    matches!(p, AiProvider::Gateway | AiProvider::Anthropic)
}

/// Chat URL of kind `p`: `base` (the kind's default when `None`) + the kind's path.
pub fn endpoint(p: AiProvider, base: Option<&str>) -> String {
    let path = match p {
        AiProvider::Gateway | AiProvider::Anthropic => "/v1/messages",
        AiProvider::OpenAi => "/v1/chat/completions",
        AiProvider::Ollama => "/api/chat",
    };
    format!("{}{path}", base_of(p, base))
}

/// Model list URL of kind `p`.
pub fn models_endpoint(p: AiProvider, base: Option<&str>) -> String {
    let path = match p {
        AiProvider::Ollama => "/api/tags",
        _ => "/v1/models",
    };
    format!("{}{path}", base_of(p, base))
}

/// JSON request body of kind `p`, keys in wire order.
pub fn body(p: AiProvider, model: &str, system: &str, user: &str, max_tokens: u32) -> String {
    let user_msg = json!({"role": "user", "content": user});
    let mut out = Map::new();
    out.insert("model".into(), model.into());
    if is_messages(p) {
        out.insert("max_tokens".into(), max_tokens.into());
        if !system.is_empty() {
            out.insert("system".into(), system.into());
        }
        out.insert("messages".into(), json!([user_msg]));
        out.insert("stream".into(), true.into());
    } else {
        let mut messages = Vec::with_capacity(2);
        if !system.is_empty() {
            messages.push(json!({"role": "system", "content": system}));
        }
        messages.push(user_msg);
        out.insert("messages".into(), messages.into());
        out.insert("stream".into(), true.into());
        if max_tokens != AI_MAX_TOKENS {
            if p == AiProvider::Ollama {
                out.insert("options".into(), json!({"num_predict": max_tokens}));
            } else {
                out.insert("max_tokens".into(), max_tokens.into());
            }
        }
    }
    Value::Object(out).to_string()
}

/// Request headers of kind `p` in wire order; `key` is the API key when the kind
/// takes one.
pub fn headers(
    p: AiProvider,
    key: Option<&str>,
    scheme: AiAuthScheme,
    custom: &BTreeMap<String, String>,
) -> Vec<(String, String)> {
    let accept = if p == AiProvider::Ollama {
        "application/x-ndjson"
    } else {
        "text/event-stream"
    };
    let mut out = vec![
        ("content-type".to_owned(), "application/json".to_owned()),
        ("accept".to_owned(), accept.to_owned()),
    ];
    if is_messages(p) {
        out.push(("anthropic-version".to_owned(), ANTHROPIC_VERSION.to_owned()));
    }
    if let Some(key) = key {
        let bearer = || ("authorization".to_owned(), format!("Bearer {key}"));
        let x_api_key = || ("x-api-key".to_owned(), key.to_owned());
        match (p, scheme) {
            (AiProvider::Gateway, AiAuthScheme::Bearer) | (AiProvider::OpenAi, _) => {
                out.push(bearer())
            }
            (AiProvider::Gateway, AiAuthScheme::XApiKey) | (AiProvider::Anthropic, _) => {
                out.push(x_api_key())
            }
            (AiProvider::Ollama, _) => {}
        }
    }
    if p == AiProvider::Gateway {
        out.extend(custom.iter().map(|(n, v)| (n.clone(), v.clone())));
    }
    out
}

/// An HTTP token character (RFC 9110 `tchar`).
fn is_tchar(c: char) -> bool {
    c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c)
}

/// A custom gateway header must be named by an HTTP token that carries no credential
/// and does not replace a header the wire sets, and its value must hold no control
/// character (a CR/LF would start another header) (`ai.header_invalid`).
pub fn check_header(name: &str, value: &str) -> Result<(), EngineError> {
    let reserved = |list: &[&str]| list.iter().any(|h| name.eq_ignore_ascii_case(h));
    if name.is_empty()
        || !name.chars().all(is_tchar)
        || reserved(&sensitive::HEADERS)
        || reserved(&WIRE_HEADERS)
        || value.chars().any(|c| c.is_control() && c != '\t')
    {
        return Err(EngineError::AiHeaderInvalid {
            name: name.to_owned(),
        });
    }
    Ok(())
}

/// Model names of a model list body of kind `p`; `None` when it is not one.
pub fn parse_models(p: AiProvider, body: &[u8]) -> Option<Vec<String>> {
    let (list, field) = match p {
        AiProvider::Ollama => ("models", "name"),
        _ => ("data", "id"),
    };
    let value: Value = serde_json::from_slice(body).ok()?;
    let items = value.get(list)?.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|m| m.get(field)?.as_str().map(str::to_owned))
            .collect(),
    )
}

/// The message of an error payload: `{"error":{"message":…}}`, `{"error":"…"}` or
/// `{"message":…}`.
fn error_message(value: &Value) -> Option<&str> {
    match value.get("error") {
        Some(Value::String(s)) => Some(s),
        Some(e) => e.get("message")?.as_str(),
        None => value.get("message")?.as_str(),
    }
}

/// The chunk of one SSE event of kind `p`; `None` for events that carry none.
pub fn decode_sse(p: AiProvider, event: &str, data: &str) -> Option<AiChunk> {
    let data = data.trim();
    if !is_messages(p) && data == "[DONE]" {
        return Some(AiChunk::Done);
    }
    let value: Value = serde_json::from_str(data).ok()?;
    let kind = if event.is_empty() || !is_messages(p) {
        value.get("type").and_then(Value::as_str).unwrap_or("")
    } else {
        event
    };
    if kind == "error" || value.get("error").is_some() {
        let message = error_message(&value).unwrap_or(data).to_owned();
        return Some(AiChunk::ProviderError { message });
    }
    let text = if is_messages(p) {
        match kind {
            "message_stop" => return Some(AiChunk::Done),
            "content_block_delta" => value.pointer("/delta/text"),
            _ => None,
        }
    } else {
        value.pointer("/choices/0/delta/content")
    };
    delta(text)
}

/// A non-empty text piece.
fn delta(text: Option<&Value>) -> Option<AiChunk> {
    let text = text?.as_str()?;
    (!text.is_empty()).then(|| AiChunk::Delta(text.to_owned()))
}

/// The chunk of one Ollama NDJSON line.
pub fn decode_ndjson(line: &str) -> Option<AiChunk> {
    let value: Value = serde_json::from_str(line.trim()).ok()?;
    if value.get("error").is_some() {
        let message = error_message(&value).unwrap_or(line).to_owned();
        return Some(AiChunk::ProviderError { message });
    }
    if value.get("done").and_then(Value::as_bool) == Some(true) {
        return Some(AiChunk::Done);
    }
    delta(value.pointer("/message/content"))
}

/// The error of a non-2xx answer; the code depends on the status alone, whatever the
/// kind. `key` never appears in it.
pub fn status_error(
    _p: AiProvider,
    status: u16,
    retry_after: Option<&str>,
    body: &[u8],
    model: &str,
    key: Option<&str>,
) -> EngineError {
    match status {
        401 | 403 => EngineError::AiKeyInvalid,
        404 => EngineError::AiModelNotFound {
            model: model.to_owned(),
        },
        429 => EngineError::AiRateLimited {
            retry_after: retry_after.map_or("0", str::trim).to_owned(),
        },
        _ => {
            let text = String::from_utf8_lossy(body);
            let parsed: Option<Value> = serde_json::from_str(&text).ok();
            let raw = parsed
                .as_ref()
                .and_then(error_message)
                .unwrap_or(text.trim());
            let masked = match key {
                Some(k) if !k.is_empty() => raw.replace(k, "***"),
                _ => raw.to_owned(),
            };
            let message = match masked.char_indices().nth(AI_MESSAGE_LIMIT) {
                Some((cut, _)) => masked[..cut].to_owned(),
                None => masked,
            };
            EngineError::AiProviderError {
                status: status.to_string(),
                message,
            }
        }
    }
}

/// Splits a byte stream into NDJSON lines, a line cut across chunks included.
#[derive(Debug, Default)]
pub struct NdjsonSplitter {
    pending: Vec<u8>,
}

impl NdjsonSplitter {
    /// The complete lines `bytes` ends; `Err` when a line exceeds
    /// [`crate::AI_NDJSON_LINE_LIMIT`].
    #[expect(
        clippy::result_unit_err,
        reason = "the only failure is an over-long line; callers map it to their own code"
    )]
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<String>, ()> {
        let mut lines = Vec::new();
        let mut rest = bytes;
        while let Some(at) = rest.iter().position(|&b| b == b'\n') {
            self.pending.extend_from_slice(&rest[..at]);
            rest = &rest[at + 1..];
            if self.pending.len() > AI_NDJSON_LINE_LIMIT {
                return Err(());
            }
            if let Some(line) = take_line(&mut self.pending) {
                lines.push(line);
            }
        }
        self.pending.extend_from_slice(rest);
        if self.pending.len() > AI_NDJSON_LINE_LIMIT {
            return Err(());
        }
        Ok(lines)
    }

    /// The last line when the stream ends without `\n`.
    pub fn finish(mut self) -> Option<String> {
        take_line(&mut self.pending)
    }
}

/// The buffered line without its `\r`, emptying the buffer; `None` when blank.
fn take_line(pending: &mut Vec<u8>) -> Option<String> {
    let line = String::from_utf8_lossy(pending).trim().to_owned();
    pending.clear();
    (!line.is_empty()).then_some(line)
}

pub mod agent;

#[cfg(test)]
mod tests;
