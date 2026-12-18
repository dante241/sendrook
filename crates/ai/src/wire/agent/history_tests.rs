//! Unit tests of the agent body: conversation history rendered per provider kind.

use sendrook_mcp::server::ToolDef;
use sendrook_model::AiProvider;
use serde_json::{Value, json};

use super::{body, tools};
use crate::AI_MAX_TOKENS;
use crate::agent::{Call, ToolOutput, Turn};

const ANTHROPIC_H: &str = r#"[{"role":"user","content":"Q1"},{"role":"assistant","content":[{"type":"text","text":"Looking."},{"type":"tool_use","id":"c1","name":"list_collections","input":{"workspace":"/w"}}]},{"role":"user","content":[{"type":"tool_result","tool_use_id":"c1","content":"{\"nodes\":[]}"}]}]"#;
const OPENAI_H: &str = r#"[{"role":"system","content":"SYS"},{"role":"user","content":"Q1"},{"role":"assistant","content":"Looking.","tool_calls":[{"id":"c1","type":"function","function":{"name":"list_collections","arguments":"{\"workspace\":\"/w\"}"}}]},{"role":"tool","tool_call_id":"c1","content":"{\"nodes\":[]}"}]"#;
const OLLAMA_H: &str = r#"[{"role":"system","content":"SYS"},{"role":"user","content":"Q1"},{"role":"assistant","content":"Looking.","tool_calls":[{"type":"function","function":{"index":0,"name":"list_collections","arguments":{"workspace":"/w"}}}]},{"role":"tool","tool_name":"list_collections","content":"{\"nodes\":[]}"}]"#;

fn user(text: &str) -> Turn {
    Turn::User {
        text: text.to_owned(),
    }
}

fn assistant(text: &str, calls: Vec<Call>) -> Turn {
    Turn::Assistant {
        text: text.to_owned(),
        calls,
    }
}

fn call(args: Value) -> Call {
    Call {
        id: "c1".to_owned(),
        name: "list_collections".to_owned(),
        args,
    }
}

fn results(is_error: bool) -> Turn {
    Turn::ToolResults(vec![ToolOutput {
        call_id: "c1".to_owned(),
        name: "list_collections".to_owned(),
        content: "{\"nodes\":[]}".to_owned(),
        is_error,
    }])
}

/// The sample history H.
fn history() -> Vec<Turn> {
    vec![
        user("Q1"),
        assistant("Looking.", vec![call(json!({"workspace": "/w"}))]),
        results(false),
    ]
}

fn defs() -> Vec<ToolDef> {
    vec![ToolDef {
        name: "list_workspaces".to_owned(),
        title: "T list_workspaces".to_owned(),
        description: "D list_workspaces".to_owned(),
        input_schema: json!({"type": "object", "properties": {}}),
        output_schema: json!({"type": "object"}),
        annotations: json!({"readOnlyHint": true}),
    }]
}

fn render(p: AiProvider, turns: &[Turn]) -> String {
    body(p, "m1", "SYS", turns, &[], AI_MAX_TOKENS)
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).expect("body is JSON")
}

fn messages(p: AiProvider, turns: &[Turn]) -> Vec<Value> {
    let value = parse(&render(p, turns));
    value["messages"].as_array().expect("messages").clone()
}

fn keys(value: &Value) -> Vec<String> {
    value.as_object().expect("object").keys().cloned().collect()
}

fn has_messages(body: &str, expected: &str) -> bool {
    body.contains(&format!("\"messages\":{expected}"))
}

#[test]
fn ac08_a_anthropic_and_gateway_render_the_sample_history_byte_for_byte() {
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        let text = render(p, &history());
        assert!(has_messages(&text, ANTHROPIC_H), "{p:?}: {text}");
        assert_eq!(parse(&text)["system"], json!("SYS"), "{p:?}");
    }
}

#[test]
fn ac08_b_openai_renders_the_sample_history_byte_for_byte() {
    let text = render(AiProvider::OpenAi, &history());
    assert!(has_messages(&text, OPENAI_H), "{text}");
}

#[test]
fn ac08_c_ollama_renders_the_sample_history_byte_for_byte() {
    let text = render(AiProvider::Ollama, &history());
    assert!(has_messages(&text, OLLAMA_H), "{text}");
}

#[test]
fn ac08_d_empty_assistant_text_and_assistant_without_calls() {
    let turns = [
        user("Q1"),
        assistant("", vec![call(json!({"workspace": "/w"}))]),
        results(false),
    ];
    let msgs = messages(AiProvider::Anthropic, &turns);
    assert_eq!(
        msgs[1],
        json!({"role": "assistant", "content": [
            {"type": "tool_use", "id": "c1", "name": "list_collections", "input": {"workspace": "/w"}}
        ]})
    );
    let msgs = messages(AiProvider::OpenAi, &turns);
    assert_eq!(msgs[2]["role"], json!("assistant"));
    assert_eq!(msgs[2].get("content"), Some(&Value::Null));

    let plain = [user("Q1"), assistant("Hello.", vec![])];
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        let msgs = messages(p, &plain);
        assert_eq!(
            msgs[1],
            json!({"role": "assistant", "content": "Hello."}),
            "{p:?}"
        );
    }
}

#[test]
fn ac08_e_is_error_marks_only_the_anthropic_tool_result() {
    let failed = [
        user("Q1"),
        assistant("Looking.", vec![call(json!({"workspace": "/w"}))]),
        results(true),
    ];
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        let block = &messages(p, &failed)[2]["content"][0];
        assert_eq!(block["is_error"], json!(true), "{p:?}");
        let keys = keys(block);
        let at = |k: &str| keys.iter().position(|x| x == k);
        assert!(
            at("content").expect("content") < at("is_error").expect("is_error"),
            "{p:?}: {keys:?}"
        );
        let ok = &messages(p, &history())[2]["content"][0];
        assert!(ok.get("is_error").is_none(), "{p:?}: {ok}");
    }
    for p in [AiProvider::OpenAi, AiProvider::Ollama] {
        let text = render(p, &failed);
        assert!(!text.contains("is_error"), "{p:?}: {text}");
    }
}

#[test]
fn ac08_f_question_after_tool_results() {
    let mut turns = history();
    turns.push(user("Q2"));
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        let msgs = messages(p, &turns);
        assert_eq!(msgs.len(), 3, "{p:?}");
        assert_eq!(
            msgs[2],
            json!({"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": "c1", "content": "{\"nodes\":[]}"},
                {"type": "text", "text": "Q2"}
            ]}),
            "{p:?}"
        );
    }
    let msgs = messages(AiProvider::OpenAi, &turns);
    assert_eq!(msgs.len(), 5);
    assert_eq!(msgs[3]["role"], json!("tool"));
    assert_eq!(msgs[4], json!({"role": "user", "content": "Q2"}));
}

#[test]
fn broken_args_render_per_kind() {
    let turns = [
        user("Q1"),
        assistant("", vec![call(Value::String("{bad".to_owned()))]),
        results(true),
    ];
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        let msgs = messages(p, &turns);
        assert_eq!(msgs[1]["content"][0]["input"], json!({}), "{p:?}");
    }
    let msgs = messages(AiProvider::OpenAi, &turns);
    assert_eq!(
        msgs[2]["tool_calls"][0]["function"]["arguments"],
        json!("{bad")
    );
    let msgs = messages(AiProvider::Ollama, &turns);
    assert_eq!(msgs[2]["tool_calls"][0]["function"]["arguments"], json!({}));
}

#[test]
fn blank_assistant_reply_is_left_out_and_the_questions_merge() {
    let turns = [user("Q1"), assistant(" \n", vec![]), user("Q2")];
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        let msgs = messages(p, &turns);
        assert_eq!(
            msgs,
            vec![json!({"role": "user", "content": [
                {"type": "text", "text": "Q1"},
                {"type": "text", "text": "Q2"}
            ]})],
            "{p:?}"
        );
    }
    let mut after_results = history();
    after_results.extend([assistant("", vec![]), user("Q2")]);
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        let msgs = messages(p, &after_results);
        assert_eq!(msgs.len(), 3, "{p:?}");
        assert_eq!(msgs[2]["content"][1], json!({"type": "text", "text": "Q2"}));
        assert!(
            !render(p, &after_results).contains(r#""content":"""#),
            "{p:?}"
        );
    }
}

#[test]
fn non_object_json_args_render_as_an_empty_object() {
    let turns = [
        user("Q1"),
        assistant("", vec![call(json!([1, 2]))]),
        results(false),
    ];
    for p in [AiProvider::Anthropic, AiProvider::Gateway] {
        let msgs = messages(p, &turns);
        assert_eq!(msgs[1]["content"][0]["input"], json!({}), "{p:?}");
    }
    let msgs = messages(AiProvider::Ollama, &turns);
    assert_eq!(msgs[2]["tool_calls"][0]["function"]["arguments"], json!({}));
    let msgs = messages(AiProvider::OpenAi, &turns);
    assert_eq!(
        msgs[2]["tool_calls"][0]["function"]["arguments"],
        json!("[1,2]")
    );
}

#[test]
fn body_keys_put_tools_right_after_messages() {
    let defs = defs();
    for p in [
        AiProvider::Anthropic,
        AiProvider::Gateway,
        AiProvider::OpenAi,
        AiProvider::Ollama,
    ] {
        let value = parse(&body(p, "m1", "SYS", &history(), &defs, AI_MAX_TOKENS));
        let keys = keys(&value);
        let at = keys.iter().position(|k| k == "messages").expect("messages");
        assert_eq!(
            keys.get(at + 1).map(String::as_str),
            Some("tools"),
            "{p:?}: {keys:?}"
        );
        assert_eq!(value["tools"], tools(p, &defs), "{p:?}");
    }
}
