//! Unit tests of the agent wire: tool definitions and tool-call chunks.

use sendrook_mcp::server::ToolDef;
use sendrook_model::AiProvider;
use serde_json::{Value, json};

use super::{decode_ndjson, decode_sse, tools};
use crate::wire::AiChunk;

const NAMES: [&str; 4] = [
    "list_workspaces",
    "list_collections",
    "get_request",
    "send_request",
];

fn schema(name: &str) -> Value {
    let mut properties = json!({"workspace": {"type": "string"}});
    if name == "get_request" || name == "send_request" {
        properties["request_id"] = json!({"type": "string"});
    }
    json!({"type": "object", "properties": properties, "additionalProperties": false})
}

fn defs() -> Vec<ToolDef> {
    NAMES
        .iter()
        .map(|name| ToolDef {
            name: (*name).to_owned(),
            title: format!("T {name}"),
            description: format!("D {name}"),
            input_schema: schema(name),
            output_schema: json!({"type": "object"}),
            annotations: json!({"readOnlyHint": true}),
        })
        .collect()
}

fn start(index: usize, id: &str, name: &str) -> AiChunk {
    AiChunk::ToolStart {
        index,
        id: id.to_owned(),
        name: name.to_owned(),
    }
}

fn args(index: usize, part: &str) -> AiChunk {
    AiChunk::ToolArgs {
        index,
        part: part.to_owned(),
    }
}

fn delta(text: &str) -> AiChunk {
    AiChunk::Delta(text.to_owned())
}

const ALL: [AiProvider; 4] = [
    AiProvider::Anthropic,
    AiProvider::Gateway,
    AiProvider::OpenAi,
    AiProvider::Ollama,
];

const MESSAGES: [AiProvider; 2] = [AiProvider::Anthropic, AiProvider::Gateway];

#[test]
fn ac04_a_messages_kinds_list_name_description_input_schema_in_order() {
    let defs = defs();
    for p in MESSAGES {
        let out = tools(p, &defs);
        let list = out.as_array().expect("tools is an array");
        assert_eq!(list.len(), 4, "{p:?}");
        for (item, name) in list.iter().zip(NAMES) {
            let keys: Vec<&str> = item
                .as_object()
                .expect("tool is an object")
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(keys, ["name", "description", "input_schema"], "{p:?}");
            assert_eq!(item["name"], json!(name), "{p:?}");
            assert_eq!(item["description"], json!(format!("D {name}")), "{p:?}");
            assert_eq!(item["input_schema"], schema(name), "{p:?}");
        }
    }
}

#[test]
fn ac04_b_openai_and_ollama_list_function_tools_in_order() {
    let defs = defs();
    for p in [AiProvider::OpenAi, AiProvider::Ollama] {
        let out = tools(p, &defs);
        let expected: Vec<Value> = NAMES
            .iter()
            .map(|name| {
                json!({
                    "type": "function",
                    "function": {
                        "name": name,
                        "description": format!("D {name}"),
                        "parameters": schema(name),
                    }
                })
            })
            .collect();
        assert_eq!(out, Value::Array(expected), "{p:?}");
    }
}

#[test]
fn ac04_c_no_title_output_schema_or_annotations_in_any_kind() {
    let defs = defs();
    for p in ALL {
        let text = tools(p, &defs).to_string();
        for banned in [
            "\"title\"",
            "\"output_schema\"",
            "\"outputSchema\"",
            "\"annotations\"",
            "\"readOnlyHint\"",
        ] {
            assert!(!text.contains(banned), "{p:?} carries {banned}: {text}");
        }
    }
}

#[test]
fn ac04_e_no_defs_gives_an_empty_array() {
    for p in ALL {
        assert_eq!(tools(p, &[]), json!([]), "{p:?}");
    }
}

#[test]
fn ac05_a_content_block_start_tool_use_starts_a_call() {
    let data = r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"get_request","input":{}}}"#;
    for p in MESSAGES {
        assert_eq!(
            decode_sse(p, "content_block_start", data),
            vec![start(1, "toolu_1", "get_request")],
            "{p:?}"
        );
    }
}

#[test]
fn ac05_b_input_json_delta_carries_an_args_part() {
    let data = r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"work"}}"#;
    for p in MESSAGES {
        assert_eq!(
            decode_sse(p, "content_block_delta", data),
            vec![args(1, "{\"work")],
            "{p:?}"
        );
    }
}

#[test]
fn ac05_c_text_stop_message_delta_and_error_events() {
    let text =
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi"}}"#;
    let stop = r#"{"type":"message_stop"}"#;
    let message_delta = r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":5}}"#;
    let error = r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#;
    for p in MESSAGES {
        assert_eq!(
            decode_sse(p, "content_block_delta", text),
            vec![delta("Hi")],
            "{p:?}"
        );
        assert_eq!(
            decode_sse(p, "message_stop", stop),
            vec![AiChunk::Done],
            "{p:?}"
        );
        assert_eq!(
            decode_sse(p, "message_delta", message_delta),
            Vec::<AiChunk>::new(),
            "{p:?}"
        );
        let chunks = decode_sse(p, "error", error);
        assert_eq!(chunks.len(), 1, "{p:?}: {chunks:?}");
        assert!(
            matches!(chunks[0], AiChunk::ProviderError { .. }),
            "{p:?}: {chunks:?}"
        );
    }
}

#[test]
fn ac06_a_tool_call_with_id_and_name_starts_a_call() {
    let data = r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"list_collections","arguments":""}}]}}]}"#;
    assert_eq!(
        decode_sse(AiProvider::OpenAi, "", data),
        vec![start(0, "call_a", "list_collections")]
    );
}

#[test]
fn ac06_b_tool_call_arguments_carry_an_args_part() {
    let data = r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"workspace\""}}]}}]}"#;
    assert_eq!(
        decode_sse(AiProvider::OpenAi, "", data),
        vec![args(0, "{\"workspace\"")]
    );
}

#[test]
fn ac06_c_content_comes_before_tool_calls_finish_is_empty_done_ends() {
    let both = r#"{"choices":[{"delta":{"content":"Hi","tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"list_collections","arguments":""}}]}}]}"#;
    assert_eq!(
        decode_sse(AiProvider::OpenAi, "", both),
        vec![delta("Hi"), start(0, "call_a", "list_collections")]
    );
    let finish = r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#;
    assert_eq!(
        decode_sse(AiProvider::OpenAi, "", finish),
        Vec::<AiChunk>::new()
    );
    assert_eq!(
        decode_sse(AiProvider::OpenAi, "", "[DONE]"),
        vec![AiChunk::Done]
    );
}

#[test]
fn ac07_a_ollama_tool_call_line_starts_and_completes_a_call() {
    let line = r#"{"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"list_workspaces","arguments":{}}}]},"done":false}"#;
    assert_eq!(
        decode_ndjson(line),
        vec![start(0, "", "list_workspaces"), args(0, "{}")]
    );
}

#[test]
fn ac07_b_ollama_content_comes_first_and_done_ends() {
    let line = r#"{"message":{"role":"assistant","content":"Hi","tool_calls":[{"function":{"name":"list_workspaces","arguments":{}}}]},"done":false}"#;
    assert_eq!(
        decode_ndjson(line),
        vec![delta("Hi"), start(0, "", "list_workspaces"), args(0, "{}")]
    );
    assert_eq!(decode_ndjson(r#"{"done":true}"#), vec![AiChunk::Done]);
}
