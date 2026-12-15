//! The spec commands over IPC: the 11 `spec_*` commands and `window_open_api_design`
//! (registration, thin bodies, generated permissions, camelCase arguments, the error
//! shape) and the capabilities of the `apidesign-*` windows, and the committed
//! `bindings.ts` (AC-01.f). Not here: the serde round-trips of the model types
//! (AC-01.a–e) are model tests of `sendrook-model` (`m3_model`); `spec.path_invalid`,
//! `spec.changed_on_disk`, `spec://changed` and `workspace://changed` after a sync
//! (AC-22.b, .f, .g) need the engine's real spec storage, watcher and sync, so the
//! app acceptance suite (`m9a/ipc.rs`) checks them; this file proves the IPC layer
//! they travel through (registration, arguments, error object, capability).

use std::collections::BTreeSet;

use serde_json::{Value, json};
use tauri::Manager;

use crate::support::*;

/// The 12 commands of the contract (› IPC).
const COMMANDS: [&str; 12] = [
    "spec_list",
    "spec_read",
    "spec_save",
    "spec_create",
    "spec_rename",
    "spec_delete",
    "spec_lint",
    "spec_doc",
    "spec_sync_preview",
    "spec_sync_commit",
    "spec_sync_undo",
    "window_open_api_design",
];

/// Each `spec_*` command with its camelCase arguments (› IPC).
fn spec_calls() -> Vec<(&'static str, Value)> {
    vec![
        ("spec_list", json!({})),
        ("spec_read", json!({ "path": "../x" })),
        (
            "spec_save",
            json!({ "path": "specs/none.yaml", "text": "openapi: 3.1.0\n", "expectedRevision": null }),
        ),
        ("spec_create", json!({ "name": "Users API" })),
        (
            "spec_rename",
            json!({ "path": "specs/none.yaml", "name": "Other" }),
        ),
        ("spec_delete", json!({ "path": "specs/none.yaml" })),
        ("spec_lint", json!({ "text": "openapi: 3.1.0\n" })),
        ("spec_doc", json!({ "text": "openapi: 3.1.0\n" })),
        (
            "spec_sync_preview",
            json!({ "path": "specs/none.yaml", "collection": null }),
        ),
        (
            "spec_sync_commit",
            json!({ "id": sendrook_model::Id::new(), "include": [], "theirs": [], "expectedVarsRevision": 0 }),
        ),
        ("spec_sync_undo", json!({ "undo": 4_000_000_000u32 })),
    ]
}

/// `^apidesign-[0-9A-HJKMNP-TV-Z]{26}$`
fn is_api_design_label(label: &str) -> bool {
    const ULID: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    label
        .strip_prefix("apidesign-")
        .is_some_and(|u| u.len() == 26 && u.chars().all(|c| ULID.contains(c)))
}

/// Main bound to a new workspace and the API Design window it opened.
fn api_design() -> (Harness, WsDir, Window) {
    let h = harness();
    let ws = create_workspace(&h.main, "Specs");
    let label = ok(
        &h.main,
        "window_open_api_design",
        json!({ "open": { "spec": null } }),
    );
    let label = label.as_str().unwrap().to_owned();
    assert!(is_api_design_label(&label), "{label}");
    let app = h.main.app_handle().clone();
    wait_until(|| app.get_webview_window(&label).is_some());
    let window = app.get_webview_window(&label).unwrap();
    (h, ws, window)
}

/// A string error is Tauri's own (unknown command, denied, bad arguments), never the
/// command's.
fn tauri_error(e: &Value) -> Option<&str> {
    e.as_str()
}

/// Asserts `e` is the IPC error object `{code, message, detail?}`.
fn assert_ipc_error(cmd: &str, e: &Value) {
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

/// The TS arguments of each command (› IPC, camelCase); `undefined` = none.
const TS_ARGS: [(&str, &str); 12] = [
    ("spec_list", "undefined"),
    ("spec_read", "{ path }"),
    ("spec_save", "{ path, text, expectedRevision }"),
    ("spec_create", "{ name }"),
    ("spec_rename", "{ path, name }"),
    ("spec_delete", "{ path }"),
    ("spec_lint", "{ text }"),
    ("spec_doc", "{ text }"),
    ("spec_sync_preview", "{ path, collection }"),
    (
        "spec_sync_commit",
        "{ id, include, theirs, expectedVarsRevision }",
    ),
    ("spec_sync_undo", "{ undo }"),
    ("window_open_api_design", "{ open }"),
];

/// Types of the contract (› Model).
const MODEL_TYPES: [&str; 24] = [
    "SpecSeverity",
    "SyncGroup",
    "SpecProblem",
    "SpecLint",
    "SpecEntry",
    "SpecLink",
    "SpecText",
    "SpecChanged",
    "SpecDoc",
    "DocServer",
    "DocTag",
    "DocOperation",
    "DocParam",
    "DocBody",
    "DocResponse",
    "SyncPlan",
    "SyncAdd",
    "SyncUpdate",
    "SyncConflict",
    "SyncMove",
    "SyncOrphan",
    "SyncReport",
    "SyncUndone",
    "ApiDesignOpen",
];

#[test]
fn ac01_f_committed_bindings_have_every_model_type_and_the_twelve_commands() {
    let ts = read("../ui/src/lib/bindings.ts");
    let missing: Vec<&str> = MODEL_TYPES
        .into_iter()
        .filter(|name| {
            ["", "_Serialize", "_Deserialize"]
                .iter()
                .all(|s| !ts.contains(&format!("export type {name}{s} ")))
        })
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks types {missing:?}");
    let missing: Vec<&str> = TS_ARGS
        .into_iter()
        .filter(|(cmd, args)| {
            let call = if *args == "undefined" {
                format!("(\"{cmd}\", ")
            } else {
                format!("(\"{cmd}\", {args}, ")
            };
            !ts.contains(&call)
        })
        .map(|(cmd, _)| cmd)
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks commands {missing:?}");
}

#[test]
fn ac22_a_the_twelve_commands_are_registered_with_thin_bodies_and_generated_permissions() {
    let source = commands_in_source();
    let build = read("build.rs");
    for cmd in COMMANDS {
        // `commands_in_source` counts from the `fn` line to the closing brace, a
        // stricter bound than the body alone.
        let (_, lines) = source
            .iter()
            .find(|(name, _)| name == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] {cmd} under src/commands/"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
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
fn ac22_a_every_spec_command_is_invocable_from_an_api_design_window_with_camel_case_args() {
    let (_h, _ws, window) = api_design();
    for (cmd, args) in spec_calls() {
        if let Err(e) = invoke(&window, cmd, args) {
            assert!(tauri_error(&e).is_none(), "{cmd}: {e}");
            assert_ipc_error(cmd, &e);
        }
    }
}

#[test]
fn ac22_a_spec_read_outside_specs_fails_with_the_ipc_error_object() {
    let (_h, _ws, window) = api_design();
    let e = err(&window, "spec_read", json!({ "path": "../x" }));
    assert_ipc_error("spec_read", &e);
}

fn api_design_permissions() -> (Value, BTreeSet<String>) {
    let cap: Value = serde_json::from_str(&read("capabilities/apidesign.json")).unwrap();
    let perms: Vec<String> = cap["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect();
    let unique: BTreeSet<String> = perms.iter().cloned().collect();
    assert_eq!(unique.len(), perms.len(), "duplicate permission: {perms:?}");
    (cap, unique)
}

#[test]
fn ac22_c_api_design_capability_is_only_apidesign_windows_with_exactly_the_contract_set() {
    let (cap, perms) = api_design_permissions();
    assert_eq!(cap["identifier"], "apidesign");
    assert_eq!(cap["windows"], json!(["apidesign-*"]));
    assert!(cap.get("remote").is_none(), "no remote access: {cap}");
    let mut want: BTreeSet<String> = [
        "core:default",
        "core:event:default",
        "core:window:allow-start-dragging",
        "core:window:allow-show",
    ]
    .map(String::from)
    .into();
    for cmd in [
        "app_info",
        "app_open_link",
        "settings_get",
        "env_list",
        "workspace_tree",
        "workspace_relative_path",
        "window_open",
        "window_run_command",
        "window_close",
    ] {
        want.insert(allow(cmd));
    }
    want.extend(COMMANDS[..11].iter().map(|c| allow(c)));
    assert_eq!(perms, want, "apidesign.json permissions");
    for plugin in ["fs:", "shell:", "opener:", "notification:"] {
        assert!(perms.iter().all(|p| !p.starts_with(plugin)), "{perms:?}");
    }
}

/// Whether a capability window pattern (`label` or `prefix-*`) covers `label`.
fn window_matches(pattern: &str, label: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => label.starts_with(prefix),
        None => pattern == label,
    }
}

#[test]
fn ac22_d_default_capability_adds_only_window_open_api_design_and_skips_apidesign_windows() {
    let perms = permissions();
    assert!(
        perms.contains("allow-window-open-api-design"),
        "default.json lacks allow-window-open-api-design"
    );
    for cmd in &COMMANDS[..11] {
        assert!(
            !perms.contains(&allow(cmd)),
            "default.json has {}",
            allow(cmd)
        );
    }
    assert_eq!(perms.len(), 174, "default.json permission count");
    let cap: Value = serde_json::from_str(&read("capabilities/default.json")).unwrap();
    let label = "apidesign-01ARZ3NDEKTSV4RRFFQ69G5FAV";
    for pattern in cap["windows"].as_array().unwrap() {
        let pattern = pattern.as_str().unwrap();
        assert!(!window_matches(pattern, label), "default.json: {pattern}");
    }
}

#[test]
fn ac22_d_a_main_window_may_open_api_design_but_not_call_spec_commands() {
    let (h, _ws, _window) = api_design();
    // Refused by the capability before the command runs: Tauri's own error, not the
    // command's `{code, message, detail?}`.
    let e = err(&h.main, "spec_list", json!({}));
    assert!(tauri_error(&e).is_some(), "{e}");
}

#[test]
fn ac22_e_capability_files_are_the_six_window_kinds() {
    let files: BTreeSet<String> = std::fs::read_dir(crate_dir().join("capabilities"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let want = [
        "apidesign.json",
        "default.json",
        "loadtest.json",
        "runner.json",
        "settings.json",
        "workspaces.json",
    ];
    assert_eq!(files, BTreeSet::from(want.map(String::from)));
}
