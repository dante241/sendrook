//! The agent wire: tool definitions, conversation bodies and tool-call chunks of
//! each provider kind. Pure.

use sendrook_mcp::server::ToolDef;
use sendrook_model::AiProvider;
use serde_json::{Value, json};

use super::{AiChunk, delta, error_message, is_messages};

/// The `tools` array of kind `p`: name, description and input schema of each
/// definition, in order.
pub fn tools(p: AiProvider, defs: &[ToolDef]) -> Value {
    let list = defs.iter().map(|d| {
        if is_messages(p) {
            json!({
                "name": d.name,
                "description": d.description,
                "input_schema": d.input_schema,
            })
        } else {
            json!({
                "type": "function",
                "function": {
                    "name": d.name,
                    "description": d.description,
                    "parameters": d.input_schema,
                },
            })
        }
    });
    Value::Array(list.collect())
}

/// The chunks of one SSE event of kind `p`, text before tool calls.
pub fn decode_sse(p: AiProvider, event: &str, data: &str) -> Vec<AiChunk> {
    let data = data.trim();
    if !is_messages(p) && data == "[DONE]" {
        return vec![AiChunk::Done];
    }
    let Ok(value) = serde_json::from_str::<Value>(data) else {
        return Vec::new();
    };
    let kind = if event.is_empty() || !is_messages(p) {
        value.get("type").and_then(Value::as_str).unwrap_or("")
    } else {
        event
    };
    if kind == "error" || value.get("error").is_some() {
        let message = error_message(&value).unwrap_or(data).to_owned();
        return vec![AiChunk::ProviderError { message }];
    }
    if is_messages(p) {
        messages_chunks(kind, &value)
    } else {
        chat_chunks(&value)
    }
}

/// The chunks of an Anthropic Messages event of type `kind`.
fn messages_chunks(kind: &str, value: &Value) -> Vec<AiChunk> {
    let index = || index_of(value, 0);
    match kind {
        "message_stop" => vec![AiChunk::Done],
        "content_block_start" => {
            let block = &value["content_block"];
            if block["type"] != "tool_use" {
                return Vec::new();
            }
            vec![AiChunk::ToolStart {
                index: index(),
                id: text_of(&block["id"]),
                name: text_of(&block["name"]),
            }]
        }
        "content_block_delta" => match value.pointer("/delta/partial_json") {
            Some(part) => args(index(), part.as_str().unwrap_or("")),
            None => delta(value.pointer("/delta/text")).into_iter().collect(),
        },
        _ => Vec::new(),
    }
}

/// The chunks of an OpenAI chat completion chunk.
fn chat_chunks(value: &Value) -> Vec<AiChunk> {
    let mut chunks: Vec<AiChunk> = delta(value.pointer("/choices/0/delta/content"))
        .into_iter()
        .collect();
    let calls = value.pointer("/choices/0/delta/tool_calls");
    for (pos, call) in calls
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let index = index_of(call, pos);
        let id = call.get("id").and_then(Value::as_str);
        let name = call.pointer("/function/name").and_then(Value::as_str);
        if id.is_some() || name.is_some() {
            chunks.push(AiChunk::ToolStart {
                index,
                id: id.unwrap_or("").to_owned(),
                name: name.unwrap_or("").to_owned(),
            });
        }
        let part = call.pointer("/function/arguments").and_then(Value::as_str);
        chunks.extend(args(index, part.unwrap_or("")));
    }
    chunks
}

/// The chunks of one Ollama NDJSON line, text before tool calls. Ollama sends each
/// call whole: its slot is its place in the line, its id is empty.
pub fn decode_ndjson(line: &str) -> Vec<AiChunk> {
    let Ok(value) = serde_json::from_str::<Value>(line.trim()) else {
        return Vec::new();
    };
    if value.get("error").is_some() {
        let message = error_message(&value).unwrap_or(line).to_owned();
        return vec![AiChunk::ProviderError { message }];
    }
    if value.get("done").and_then(Value::as_bool) == Some(true) {
        return vec![AiChunk::Done];
    }
    let mut chunks: Vec<AiChunk> = delta(value.pointer("/message/content"))
        .into_iter()
        .collect();
    let calls = value
        .pointer("/message/tool_calls")
        .and_then(Value::as_array);
    for (index, call) in calls.into_iter().flatten().enumerate() {
        let name = call.pointer("/function/name").map(text_of);
        let part = match call.pointer("/function/arguments") {
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.to_string(),
            None => "{}".to_owned(),
        };
        chunks.push(AiChunk::ToolStart {
            index,
            id: String::new(),
            name: name.unwrap_or_default(),
        });
        chunks.push(AiChunk::ToolArgs { index, part });
    }
    chunks
}

/// The `index` field of `value`, or `fallback`.
fn index_of(value: &Value, fallback: usize) -> usize {
    value
        .get("index")
        .and_then(Value::as_u64)
        .and_then(|i| usize::try_from(i).ok())
        .unwrap_or(fallback)
}

/// A string field, empty when absent.
fn text_of(value: &Value) -> String {
    value.as_str().unwrap_or("").to_owned()
}

/// An args piece; none for an empty one.
fn args(index: usize, part: &str) -> Vec<AiChunk> {
    if part.is_empty() {
        return Vec::new();
    }
    vec![AiChunk::ToolArgs {
        index,
        part: part.to_owned(),
    }]
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod history_tests;
