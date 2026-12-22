//! The mock commands over IPC (AC-24.a–d): the 8 `mock_*` commands (registration in
//! `invoke_handler` and `build.rs`, thin bodies, generated permissions, TS signatures
//! with camelCase arguments), the committed `bindings.ts`, the capabilities of the
//! `apidesign-*` windows, and the results of each command on an unknown id. These
//! results hold on the engine skeleton and on the real bodies alike. Not here: a saved
//! mock over IPC, `mock.port_in_use` (AC-24.e), the `mock://` events and the stop on
//! window close (AC-25) need the real mock bodies; the app acceptance suite checks them.
//!
//! Out of this red by the task spec itself (not dropped): AC-24.e, `forward_mock_events`
//! and the stop on closing the last API Design window (AC-25.a–d). They cannot be
//! asserted against the engine skeleton this red runs on (no mock ever starts, sends an
//! event or needs stopping), and the spec assigns them to the acceptance suite T0b.
//!
//! Spec (Hợp đồng of the task): "Red của T11 = AC-24.a–d; AC-24.e (`SavedMock` qua
//! IPC + `mock.port_in_use`) và AC-25.a–d (sự kiện + đóng cửa sổ) cần thân T5/T7/T9 →
//! chạy ở bộ T0b (`ipc.rs`, `events.rs`) trong GATE `accept-app`". So `forward_mock_events`
//! (`mock://traffic`, `mock://changed` to API Design windows only) and `mock_stop_all`
//! when the last API Design window of an engine closes are asserted there: on the
//! engine skeleton no mock ever runs, so no event is sent and there is nothing to stop.
//! The pins of the other test files (`tests/contract.rs` `M9B_SIGNATURES`,
//! `tests/bindings.rs`, `spec_ipc.rs` `want`) are edits the task makes to existing
//! tests and run in its verify (`--test it contract::`, `--test it bindings::`, `spec_ipc::`).

use std::collections::BTreeSet;

use serde_json::{Value, json};
use tauri::Manager;

use crate::support::*;

/// The 8 commands of the contract (› IPC).
pub(crate) const COMMANDS: [&str; 8] = [
    "mock_start",
    "mock_stop",
    "mock_list",
    "mock_traffic",
    "mock_update",
    "mock_server_list",
    "mock_server_create",
    "mock_server_delete",
];

/// › IPC: "`mock_start({id}) -> MockInfo`; `mock_stop({id}) -> boolean`;
/// `mock_list() -> MockInfo[]`; `mock_traffic({id}) -> MockHit[]`;
/// `mock_update({id, knobs}) -> MockInfo`; `mock_server_list() -> SavedMock[]`;
/// `mock_server_create({path}) -> SavedMock`; `mock_server_delete({id}) -> null`".
/// `(command, TS return type without `_Serialize`, TS arguments)`; `undefined` = none.
const SIGNATURES: [(&str, &str, &str); 8] = [
    ("mock_start", "MockInfo", "{ id }"),
    ("mock_stop", "boolean", "{ id }"),
    ("mock_list", "MockInfo[]", "undefined"),
    ("mock_traffic", "MockHit[]", "{ id }"),
    ("mock_update", "MockInfo", "{ id, knobs }"),
    ("mock_server_list", "SavedMock[]", "undefined"),
    ("mock_server_create", "SavedMock", "{ path }"),
    ("mock_server_delete", "null", "{ id }"),
];

/// Types of the contract (› Model).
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

/// Main bound to a new workspace and the API Design window it opened.
pub(crate) fn api_design() -> (Harness, WsDir, Window) {
    let h = harness();
    let ws = create_workspace(&h.main, "Mocks");
    let label = ok(
        &h.main,
        "window_open_api_design",
        json!({ "open": { "spec": null } }),
    );
    let label = label.as_str().unwrap().to_owned();
    let app = h.main.app_handle().clone();
    wait_until(|| app.get_webview_window(&label).is_some());
    let window = app.get_webview_window(&label).unwrap();
    (h, ws, window)
}

/// A string error is Tauri's own (unknown command, denied, bad arguments), never the
/// command's.
pub(crate) fn tauri_error(e: &Value) -> Option<&str> {
    e.as_str()
}

/// AR-62: asserts `e` is the IPC error object `{code, message, detail?}` (`code` and
/// `message` strings, `detail` an object when present, no other key).
pub(crate) fn assert_ipc_error(cmd: &str, e: &Value) {
    let obj = e
        .as_object()
        .unwrap_or_else(|| panic!("{cmd}: error is not an object: {e}"));
    assert!(
        e["code"].as_str().is_some_and(|c| !c.is_empty()),
        "{cmd}: error lacks a code: {e}"
    );
    assert!(
        e["message"].is_string(),
        "{cmd}: error lacks a message: {e}"
    );
    assert!(
        obj.get("detail").is_none_or(Value::is_object),
        "{cmd}: detail is not an object: {e}"
    );
    let extra: Vec<&String> = obj
        .keys()
        .filter(|k| !["code", "message", "detail"].contains(&k.as_str()))
        .collect();
    assert!(extra.is_empty(), "{cmd}: unexpected keys {extra:?} in {e}");
}

/// The pinned `apidesign.json` set before the mock commands: core permissions and the
/// commands of the spec design phase.
const SPEC_PHASE_PERMISSIONS: [&str; 24] = [
    "core:default",
    "core:event:default",
    "core:window:allow-start-dragging",
    "core:window:allow-show",
    "allow-app-info",
    "allow-app-open-link",
    "allow-settings-get",
    "allow-env-list",
    "allow-workspace-tree",
    "allow-workspace-relative-path",
    "allow-spec-list",
    "allow-spec-read",
    "allow-spec-save",
    "allow-spec-create",
    "allow-spec-rename",
    "allow-spec-delete",
    "allow-spec-lint",
    "allow-spec-doc",
    "allow-spec-sync-preview",
    "allow-spec-sync-commit",
    "allow-spec-sync-undo",
    "allow-window-open",
    "allow-window-run-command",
    "allow-window-close",
];

/// Valid knobs (`MockKnobs` serializes its fields in snake_case).
fn knobs() -> Value {
    json!({ "latency_ms": 0, "error_rate": 0.0 })
}

#[test]
fn ac24_a_the_eight_commands_are_registered_with_thin_bodies_and_generated_permissions() {
    let source = commands_in_source();
    let build = read("build.rs");
    for cmd in COMMANDS {
        // AC-24.a: "thân ≤ 20 dòng"; `commands_in_source` counts from the `fn` line to
        // the closing brace, a stricter bound than the body alone.
        let (_, lines) = source
            .iter()
            .find(|(name, _)| name == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] {cmd} under src/commands/"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
        // AC-24.a: "8 lệnh có trong … `build.rs` `COMMANDS`".
        assert!(
            build.contains(&format!("\"{cmd}\",")),
            "build.rs COMMANDS lacks {cmd}"
        );
        let toml = read(&format!("permissions/autogenerated/{cmd}.toml"));
        assert!(
            toml.contains(&format!("identifier = \"{}\"", allow(cmd))),
            "{toml}"
        );
        assert!(
            toml.contains(&format!("commands.allow = [\"{cmd}\"]")),
            "{toml}"
        );
    }
}

#[test]
fn ac24_a_ac24_b_committed_bindings_have_every_model_type_and_the_eight_signatures() {
    let ts = read("../ui/src/lib/bindings.ts");
    // AC-24.b: "`bindings.ts` có mọi type › Model".
    let missing: Vec<&str> = MODEL_TYPES
        .into_iter()
        .filter(|name| {
            ["", "_Serialize", "_Deserialize"]
                .iter()
                .all(|s| !ts.contains(&format!("export type {name}{s} ")))
        })
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks types {missing:?}");
    // AC-24.a: "chữ ký TS ở › IPC (tham số camelCase)"; AC-24.b: "+ 8 lệnh".
    for (cmd, ret, args) in SIGNATURES {
        let call = format!("(\"{cmd}\", {args}, ");
        let line = ts
            .lines()
            .find(|l| l.contains(&call))
            .unwrap_or_else(|| panic!("bindings.ts lacks {cmd} with args {args}"));
        let ret_ts = line
            .split_once("__TAURI_INVOKE<")
            .and_then(|(_, rest)| rest.split_once(&format!(">(\"{cmd}\"")))
            .map(|(r, _)| r.replace("_Serialize", ""));
        assert_eq!(ret_ts.as_deref(), Some(ret), "{cmd}: {line}");
    }
}

#[test]
fn ac24_b_committed_bindings_equal_the_generated_ones_with_the_eight_commands() {
    // AC-24.b: "`bindings.ts` sinh lại … drift test xanh": the TypeScript exported from
    // the app's `specta_builder` now is byte-equal to the committed file, and it holds
    // the 8 commands (so the committed file was regenerated after they were added).
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bindings.ts");
    sendrook_app::specta_builder::<tauri::Wry>()
        .export(specta_typescript::Typescript::default(), &path)
        .unwrap();
    let generated = std::fs::read_to_string(path).unwrap();
    for (cmd, _, args) in SIGNATURES {
        assert!(
            generated.contains(&format!(">(\"{cmd}\", {args}, ")),
            "specta_builder lacks {cmd} {args}"
        );
    }
    assert!(
        generated == read("../ui/src/lib/bindings.ts"),
        "bindings.ts is stale: run UPDATE_BINDINGS=1 cargo test -p sendrook-app --test it bindings::"
    );
}

#[test]
fn ac24_a_every_mock_command_is_invocable_from_an_api_design_window() {
    // AC-24.a: "8 lệnh có trong `invoke_handler`": a command missing from the handler
    // or the capability fails with Tauri's own string error, never the command's
    // `{code, message, detail?}`.
    let (_h, _ws, window) = api_design();
    let calls = [
        ("mock_start", json!({ "id": "nope" })),
        ("mock_stop", json!({ "id": "nope" })),
        ("mock_list", json!({})),
        ("mock_traffic", json!({ "id": "nope" })),
        ("mock_update", json!({ "id": "nope", "knobs": knobs() })),
        ("mock_server_list", json!({})),
        (
            "mock_server_create",
            json!({ "path": "specs/missing.yaml" }),
        ),
        ("mock_server_delete", json!({ "id": "nope" })),
    ];
    for (cmd, args) in calls {
        if let Err(e) = invoke(&window, cmd, args) {
            assert!(tauri_error(&e).is_none(), "{cmd}: {e}");
            assert_ipc_error(cmd, &e);
        }
    }
}

#[test]
fn ac24_c_api_design_capability_adds_exactly_the_eight_mock_permissions() {
    // AC-24.c: "`capabilities/apidesign.json` = tập ghim M9A + đúng 8 `allow-mock-*`".
    let cap: Value = serde_json::from_str(&read("capabilities/apidesign.json")).unwrap();
    assert_eq!(cap["identifier"], "apidesign");
    assert_eq!(cap["windows"], json!(["apidesign-*"]));
    let list: Vec<String> = cap["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect();
    let perms: BTreeSet<String> = list.iter().cloned().collect();
    assert_eq!(perms.len(), list.len(), "duplicate permission: {list:?}");
    let mock: BTreeSet<String> = [
        "allow-mock-start",
        "allow-mock-stop",
        "allow-mock-list",
        "allow-mock-traffic",
        "allow-mock-update",
        "allow-mock-server-list",
        "allow-mock-server-create",
        "allow-mock-server-delete",
    ]
    .map(String::from)
    .into();
    let spec: BTreeSet<String> = SPEC_PHASE_PERMISSIONS.map(String::from).into();
    let added: BTreeSet<String> = perms.difference(&spec).cloned().collect();
    assert_eq!(added, mock, "apidesign.json beyond the spec set");
    let dropped: Vec<&String> = spec.difference(&perms).collect();
    assert!(dropped.is_empty(), "apidesign.json dropped {dropped:?}");
}

#[test]
fn ac24_c_default_capability_has_no_mock_permission_and_the_capability_files_are_pinned() {
    // The mock commands leave `default.json` unchanged; 202 since the Extensions window, templates,
    // the plugin list, the assistant (with `ai_continue`, `ai_conversation_end`),
    // `mcp_server_status`, `mcp_server_activity`, `mcp_server_answer`, `mcp_server_token`,
    // `mcp_server_token_reset` and `update_check`, `update_install`, `update_pending`.
    let perms = permissions();
    assert_eq!(perms.len(), 202, "default.json permission count");
    for cmd in COMMANDS {
        assert!(
            !perms.contains(&allow(cmd)),
            "default.json has {}",
            allow(cmd)
        );
    }
    // AC-24.c: "không capability file mới"; `git.json` since the Git window,
    // `extensions.json` since the Extensions window.
    let files: BTreeSet<String> = std::fs::read_dir(crate_dir().join("capabilities"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let want = [
        "apidesign.json",
        "default.json",
        "extensions.json",
        "git.json",
        "loadtest.json",
        "runner.json",
        "settings.json",
        "workspaces.json",
    ];
    assert_eq!(files, BTreeSet::from(want.map(String::from)));
}

#[test]
fn ac24_d_an_unknown_id_is_mock_not_found_for_start_update_traffic_and_delete() {
    // AC-24.d: "id lạ `nope` → `mock_start`, `mock_update`, `mock_traffic`,
    // `mock_server_delete` trả lỗi IPC `{code: "mock.not_found", message}`".
    let (_h, _ws, window) = api_design();
    let calls = [
        ("mock_start", json!({ "id": "nope" })),
        ("mock_update", json!({ "id": "nope", "knobs": knobs() })),
        ("mock_traffic", json!({ "id": "nope" })),
        ("mock_server_delete", json!({ "id": "nope" })),
    ];
    for (cmd, args) in calls {
        let e = err(&window, cmd, args);
        assert!(tauri_error(&e).is_none(), "{cmd}: {e}");
        assert_ipc_error(cmd, &e);
        assert_eq!(e["code"], "mock.not_found", "{cmd}: {e}");
        assert!(
            e["message"].as_str().is_some_and(|m| !m.is_empty()),
            "{cmd}: {e}"
        );
    }
}

#[test]
fn ac24_d_stop_of_an_unknown_id_is_false_and_the_lists_are_empty() {
    let (_h, _ws, window) = api_design();
    // AC-24.d: "`mock_stop({id: "nope"})` → `false`".
    assert_eq!(
        ok(&window, "mock_stop", json!({ "id": "nope" })),
        json!(false)
    );
    // AC-24.d: "`mock_list()`, `mock_server_list()` → `[]`".
    assert_eq!(ok(&window, "mock_list", json!({})), json!([]));
    assert_eq!(ok(&window, "mock_server_list", json!({})), json!([]));
}

#[test]
fn ac24_d_creating_a_mock_of_a_missing_spec_fails_with_the_ipc_error_object() {
    // AC-24.d: "`mock_server_create({path: "specs/missing.yaml"})` → lỗi IPC dạng
    // `{code, message, detail?}` (mã không ghim ở đây)".
    let (_h, _ws, window) = api_design();
    let e = err(
        &window,
        "mock_server_create",
        json!({ "path": "specs/missing.yaml" }),
    );
    assert!(tauri_error(&e).is_none(), "{e}");
    assert_ipc_error("mock_server_create", &e);
}
