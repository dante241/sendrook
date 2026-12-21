//! The 8 mock commands through IPC on `MockRuntime` with the real engine: registered in
//! `invoke_handler` and `build.rs`, thin bodies, TS signatures with camelCase arguments in
//! the committed `bindings.ts` with every model type, the capabilities of the API Design
//! window, the results on an unknown id, and a saved mock created and refused on a port
//! already taken.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::support::*;
use crate::support::{allow, commands_in_source, permissions, read};

/// › IPC: the 8 commands.
const COMMANDS: [&str; 8] = [
    "mock_start",
    "mock_stop",
    "mock_list",
    "mock_traffic",
    "mock_update",
    "mock_server_list",
    "mock_server_create",
    "mock_server_delete",
];

/// › IPC: `(command, TS call, TS return type without `_Serialize`)`.
const SIGNATURES: [(&str, &str, &str); 8] = [
    ("mock_start", "mockStart: (id: string, ", "MockInfo"),
    ("mock_stop", "mockStop: (id: string, ", "boolean"),
    ("mock_list", "mockList: (options", "MockInfo[]"),
    ("mock_traffic", "mockTraffic: (id: string, ", "MockHit[]"),
    (
        "mock_update",
        "mockUpdate: (id: string, knobs: MockKnobs, ",
        "MockInfo",
    ),
    (
        "mock_server_list",
        "mockServerList: (options",
        "SavedMock[]",
    ),
    (
        "mock_server_create",
        "mockServerCreate: (path: string, ",
        "SavedMock",
    ),
    (
        "mock_server_delete",
        "mockServerDelete: (id: string, ",
        "null",
    ),
];

/// › Model types.
const MODEL_TYPES: [&str; 8] = [
    "MockSource",
    "MockKnobs",
    "MockDef",
    "SavedMock",
    "MockInfo",
    "MockHitSource",
    "MockHit",
    "MockEvent",
];

/// AR-62: asserts `e` is the IPC error object `{code, message, detail?}`; its code.
fn ipc_error(cmd: &str, e: &Value) -> String {
    let code = e["code"]
        .as_str()
        .unwrap_or_else(|| panic!("{cmd}: no IPC error object: {e}"));
    assert!(
        e["message"].as_str().is_some_and(|m| !m.is_empty()),
        "{cmd}: no message in {e}"
    );
    assert!(
        e.get("detail").is_none_or(Value::is_object),
        "{cmd}: detail is not an object in {e}"
    );
    code.to_owned()
}

fn capability(file: &str) -> BTreeSet<String> {
    let caps: Value = serde_json::from_str(&read(&format!("capabilities/{file}"))).unwrap();
    caps["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_owned(),
        })
        .collect()
}

#[test]
fn ac24_a_the_eight_commands_are_registered_and_thin() {
    let build = read("build.rs");
    let lib = read("src/lib.rs");
    let source = commands_in_source();
    for cmd in COMMANDS {
        assert!(
            build.contains(&format!("\"{cmd}\",")),
            "build.rs COMMANDS lacks {cmd}"
        );
        assert!(
            lib.contains(&format!("mock::{cmd}::<tauri::Wry>")),
            "invoke_handler lacks {cmd}"
        );
        let (_, lines) = source
            .iter()
            .find(|(name, _)| name == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] {cmd} under src/commands/"));
        assert!(*lines <= 20, "{cmd} body spans {lines} lines");
    }
}

#[test]
fn ac24_a_ac24_b_bindings_have_the_model_types_and_the_eight_signatures() {
    let ts = read("../ui/src/lib/bindings.ts");
    for name in MODEL_TYPES {
        assert!(
            ["", "_Serialize", "_Deserialize"]
                .iter()
                .any(|s| ts.contains(&format!("export type {name}{s} "))),
            "bindings.ts lacks type {name}"
        );
    }
    for (cmd, call, ret) in SIGNATURES {
        let line = ts
            .lines()
            .find(|l| l.contains(call) && l.contains(&format!("(\"{cmd}\"")))
            .unwrap_or_else(|| panic!("bindings.ts lacks `{call}` for {cmd}"));
        let ret_ts = line
            .split_once("__TAURI_INVOKE<")
            .and_then(|(_, rest)| rest.split_once(&format!(">(\"{cmd}\"")))
            .map(|(r, _)| r.replace("_Serialize", ""));
        assert_eq!(ret_ts.as_deref(), Some(ret), "{cmd}: {line}");
    }
}

#[test]
fn ac24_c_the_api_design_capability_gains_exactly_the_eight_mock_permissions() {
    let design = capability("apidesign.json");
    let mock: BTreeSet<String> = design
        .iter()
        .filter(|p| p.starts_with("allow-mock-"))
        .cloned()
        .collect();
    let want: BTreeSet<String> = COMMANDS.iter().map(|c| allow(c)).collect();
    assert_eq!(mock, want, "allow-mock-* of apidesign.json");
    assert_eq!(
        design.len(),
        24 + 8,
        "apidesign.json = the pinned spec design set + 8: {design:?}"
    );

    let default = permissions();
    // 202 since the Extensions window, the templates, the plugin list, the assistant
    // (with `ai_continue`, `ai_conversation_end`), `mcp_server_status`,
    // `mcp_server_activity`, `mcp_server_answer`, `mcp_server_token`,
    // `mcp_server_token_reset` and `update_check`, `update_install`, `update_pending`.
    assert_eq!(default.len(), 202, "default.json permission count");
    assert!(
        default.iter().all(|p| !p.starts_with("allow-mock-")),
        "default.json changed: {default:?}"
    );

    let mut files: Vec<String> =
        std::fs::read_dir(crate::support::crate_dir().join("capabilities"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
    files.sort();
    assert_eq!(
        files,
        [
            "apidesign.json",
            "default.json",
            "extensions.json",
            "git.json",
            "loadtest.json",
            "runner.json",
            "settings.json",
            "workspaces.json"
        ],
        "no other new capability file than the Git and Extensions windows'"
    );
}

#[test]
fn ac24_d_unknown_ids_and_empty_lists_through_ipc() {
    let fx = fx();
    let w = &fx.design;
    let knobs = json!({ "latency_ms": 0, "error_rate": 0.0 });
    for (cmd, args) in [
        ("mock_start", json!({ "id": "nope" })),
        ("mock_update", json!({ "id": "nope", "knobs": knobs })),
        ("mock_traffic", json!({ "id": "nope" })),
        ("mock_server_delete", json!({ "id": "nope" })),
    ] {
        let e = err(w, cmd, args);
        assert_eq!(ipc_error(cmd, &e), "mock.not_found", "{cmd}: {e}");
    }
    assert_eq!(ok(w, "mock_stop", json!({ "id": "nope" })), json!(false));
    assert_eq!(ok(w, "mock_list", json!({})), json!([]));
    assert_eq!(ok(w, "mock_server_list", json!({})), json!([]));
    let e = err(
        w,
        "mock_server_create",
        json!({ "path": "specs/missing.yaml" }),
    );
    ipc_error("mock_server_create", &e);
}

#[test]
fn ac24_e_mock_server_create_returns_the_saved_mock_named_after_the_spec_title() {
    let fx = fx();
    let saved = fx.create_saved();
    assert_eq!(saved["name"], "Users API mock", "{saved}");
    assert_eq!(
        saved["source"],
        json!({ "type": "spec", "path": USERS }),
        "{saved}"
    );
    assert!(
        saved["id"].as_str().is_some_and(|id| !id.is_empty()),
        "{saved}"
    );
    let listed = ok(&fx.design, "mock_server_list", json!({}));
    assert_eq!(listed, json!([saved]), "mock_server_list");
}

#[test]
fn ac24_e_mock_start_on_a_taken_saved_port_is_port_in_use() {
    let fx = fx();
    let saved = fx.create_saved();
    let id = saved["id"].as_str().unwrap().to_owned();
    let (_held, port) = occupied();
    fx.set_saved_port(&id, port);

    let e = err(&fx.design, "mock_start", json!({ "id": id }));
    assert_eq!(ipc_error("mock_start", &e), "mock.port_in_use", "{e}");
    assert!(fx.mock_list().is_empty(), "nothing runs after the refusal");
}
