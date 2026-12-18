//! The agent wire: tool definitions, conversation bodies and tool-call chunks of
//! each provider kind. Pure.

use sendrook_mcp::server::ToolDef;
use sendrook_model::AiProvider;
use serde_json::{Map, Value, json};

use super::{AiChunk, delta, error_message, is_messages};
use crate::AI_MAX_TOKENS;
use crate::agent::{Call, ToolOutput, Turn};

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

/// The JSON body of an agent request of kind `p`: the keys of the one-shot body, with
/// the history as `messages` and `tools` right after it (left out without `defs`).
pub fn body(
    p: AiProvider,
    model: &str,
    system: &str,
    turns: &[Turn],
    defs: &[ToolDef],
    max_tokens: u32,
) -> String {
    let mut out = Map::new();
    out.insert("model".into(), model.into());
    let messages = if is_messages(p) {
        out.insert("max_tokens".into(), max_tokens.into());
        if !system.is_empty() {
            out.insert("system".into(), system.into());
        }
        messages_history(turns)
    } else {
        chat_history(p, system, turns)
    };
    out.insert("messages".into(), Value::Array(messages));
    if !defs.is_empty() {
        out.insert("tools".into(), tools(p, defs));
    }
    out.insert("stream".into(), true.into());
    if !is_messages(p) && max_tokens != AI_MAX_TOKENS {
        if p == AiProvider::Ollama {
            out.insert("options".into(), json!({"num_predict": max_tokens}));
        } else {
            out.insert("max_tokens".into(), max_tokens.into());
        }
    }
    Value::Object(out).to_string()
}

/// The Anthropic Messages history: tool results go back in a user message, and a
/// question that follows a user message joins it as a text block. An assistant
/// reply with blank text and no call is left out (the API refuses empty content).
fn messages_history(turns: &[Turn]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(turns.len());
    for turn in turns {
        match turn {
            Turn::User { text } => {
                let block = json!({"type": "text", "text": text});
                match out.last_mut().filter(|m| m["role"] == "user") {
                    Some(m) => match &mut m["content"] {
                        Value::Array(blocks) => blocks.push(block),
                        content => {
                            let first = json!({"type": "text", "text": content.take()});
                            *content = json!([first, block]);
                        }
                    },
                    None => out.push(json!({"role": "user", "content": text})),
                }
            }
            Turn::Assistant { text, calls } if calls.is_empty() && text.trim().is_empty() => {}
            Turn::Assistant { text, calls } if calls.is_empty() => {
                out.push(json!({"role": "assistant", "content": text}));
            }
            Turn::Assistant { text, calls } => {
                let text_block = (!text.is_empty()).then(|| json!({"type": "text", "text": text}));
                let blocks = text_block.into_iter().chain(calls.iter().map(|c| {
                    json!({"type": "tool_use", "id": c.id, "name": c.name, "input": args_object(c)})
                }));
                out.push(json!({"role": "assistant", "content": blocks.collect::<Vec<_>>()}));
            }
            Turn::ToolResults(outputs) => {
                let blocks: Vec<Value> = outputs.iter().map(tool_result).collect();
                out.push(json!({"role": "user", "content": blocks}));
            }
        }
    }
    out
}

/// An Anthropic `tool_result` block; `is_error` only when set.
fn tool_result(output: &ToolOutput) -> Value {
    let mut block = json!({
        "type": "tool_result",
        "tool_use_id": output.call_id,
        "content": output.content,
    });
    if output.is_error {
        block["is_error"] = true.into();
    }
    block
}

/// The OpenAI / Ollama chat history: the system message first, one `tool` message per
/// result.
fn chat_history(p: AiProvider, system: &str, turns: &[Turn]) -> Vec<Value> {
    let mut out = Vec::with_capacity(turns.len() + 1);
    if !system.is_empty() {
        out.push(json!({"role": "system", "content": system}));
    }
    for turn in turns {
        match turn {
            Turn::User { text } => out.push(json!({"role": "user", "content": text})),
            Turn::Assistant { text, calls } if calls.is_empty() => {
                out.push(json!({"role": "assistant", "content": text}));
            }
            Turn::Assistant { text, calls } if p == AiProvider::Ollama => {
                let calls: Vec<Value> = (calls.iter().enumerate())
                    .map(|(index, c)| {
                        json!({"type": "function", "function": {
                            "index": index,
                            "name": c.name,
                            "arguments": args_object(c),
                        }})
                    })
                    .collect();
                out.push(json!({"role": "assistant", "content": text, "tool_calls": calls}));
            }
            Turn::Assistant { text, calls } => {
                let content = if text.is_empty() {
                    Value::Null
                } else {
                    text.as_str().into()
                };
                let calls: Vec<Value> = calls
                    .iter()
                    .map(|c| {
                        json!({"id": c.id, "type": "function", "function": {
                            "name": c.name,
                            "arguments": args_text(c),
                        }})
                    })
                    .collect();
                out.push(json!({"role": "assistant", "content": content, "tool_calls": calls}));
            }
            Turn::ToolResults(outputs) => out.extend(outputs.iter().map(|o| {
                if p == AiProvider::Ollama {
                    json!({"role": "tool", "tool_name": o.name, "content": o.content})
                } else {
                    json!({"role": "tool", "tool_call_id": o.call_id, "content": o.content})
                }
            })),
        }
    }
    out
}

/// The args of `call` as an object; args that are not an object (unparsed raw
/// string, or valid JSON of another type) become `{}`.
fn args_object(call: &Call) -> Value {
    match &call.args {
        args @ Value::Object(_) => args.clone(),
        _ => json!({}),
    }
}

/// The args of `call` as a JSON string; args that did not parse go back raw.
fn args_text(call: &Call) -> String {
    match &call.args {
        Value::String(raw) => raw.clone(),
        args => args.to_string(),
    }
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
