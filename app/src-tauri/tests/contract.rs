//! IPC contract: command names and size, capability allowlist, CSP, error shape and tab id check.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;

const COMMANDS: &[&str] = &[
    "workspace_open",
    "workspace_create",
    "workspace_tree",
    "workspace_recent",
    "workspace_local_get",
    "workspace_local_set",
    "workspace_dirty",
    "workspace_relative_path",
    "workspace_file_size",
    "item_create",
    "item_rename",
    "item_delete",
    "item_restore",
    "item_duplicate",
    "item_move",
    "item_path",
    "item_reveal",
    "settings_explain",
    "settings_set_level",
    "request_get",
    "request_edit",
    "request_save",
    "request_discard",
    "request_resolve_conflict",
    "request_auto_headers",
    "request_bulk_to_text",
    "request_bulk_from_text",
    "request_format_body",
    "request_import_curl",
    "request_export_curl",
    "request_send",
    "request_cancel",
    "response_text",
    "response_bytes",
    "response_search",
    "response_save",
    "response_close",
    "settings_get",
    "settings_set",
    "app_info",
    "app_reveal_data_dir",
];

const CSP: &str = "default-src 'self'; img-src 'self' blob: data:; media-src 'self' blob:; frame-src 'self' blob:; object-src 'none'; style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost; script-src 'self'";

const MAX_BODY_LINES: usize = 20;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_json(rel: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(crate_dir().join(rel)).unwrap()).unwrap()
}

/// `(name, body line count)` of every `#[tauri::command]` fn in `src/commands/`.
fn declared_commands() -> Vec<(String, usize)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(crate_dir().join("src/commands")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            commands_in(&path, &mut found);
        }
    }
    found
}

fn commands_in(path: &Path, found: &mut Vec<(String, usize)>) {
    let src = std::fs::read_to_string(path).unwrap();
    let mut rest = src.as_str();
    while let Some(at) = rest.find("#[tauri::command") {
        let Some((name, body, tail)) = parse_command(&rest[at..]) else {
            panic!(
                "{}: cannot parse the command fn after `#[tauri::command`",
                path.display()
            );
        };
        found.push((name, body));
        rest = tail;
    }
}

/// Name, body line count and the source after the first fn following `src`
/// (attributes, visibility, `async` may sit between the attribute and `fn`).
fn parse_command(src: &str) -> Option<(String, usize, &str)> {
    let sig = &src[keyword_at(src, "fn")?..];
    let name: String = sig[2..]
        .trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    let open = sig.find('{')?;
    let close = open + matching_brace(&sig[open..])?;
    let body_lines = sig[open..close].matches('\n').count().saturating_sub(1);
    Some((name, body_lines, &sig[close + 1..]))
}

/// Byte offset of the first standalone keyword `kw` followed by whitespace.
fn keyword_at(src: &str, kw: &str) -> Option<usize> {
    let b = src.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    src.match_indices(kw).map(|(i, _)| i).find(|&i| {
        (i == 0 || !ident(b[i - 1])) && b.get(i + kw.len()).is_some_and(|c| c.is_ascii_whitespace())
    })
}

/// Offset of the `}` closing the `{` at the start of `s`, skipping braces in
/// string/char literals and comments.
fn matching_brace(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            b'"' => i = string_end(b, i)?,
            b'/' if b.get(i + 1) == Some(&b'/') => {
                i = s[i..].find('\n').map_or(b.len(), |n| i + n);
            }
            b'/' if b.get(i + 1) == Some(&b'*') => i = i + s[i..].find("*/")? + 1,
            b'\'' if b.get(i + 2) == Some(&b'\'') => i += 2,
            b'\'' if b.get(i + 1) == Some(&b'\\') => i = i + 3 + s.get(i + 3..)?.find('\'')?,
            _ => {}
        }
        i += 1;
    }
    None
}

/// Offset of the `"` closing the string literal opened at `start`.
fn string_end(b: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'"' => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn is_command_name(name: &str) -> bool {
    let Some((domain, rest)) = name.split_once('_') else {
        return false;
    };
    !domain.is_empty()
        && domain.chars().all(|c| c.is_ascii_lowercase())
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_lowercase() || c == '_')
}

#[test]
fn commands_are_exactly_the_contract_list() {
    let names: Vec<String> = declared_commands().into_iter().map(|(n, _)| n).collect();
    let unique: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(unique.len(), names.len(), "duplicate command: {names:?}");
    assert_eq!(unique, COMMANDS.iter().copied().collect::<BTreeSet<_>>());
}

#[test]
fn command_names_are_domain_verb_and_bodies_are_thin() {
    for (name, body) in declared_commands() {
        assert!(is_command_name(&name), "{name} is not <domain>_<verb>");
        assert!(body <= MAX_BODY_LINES, "{name} body has {body} lines");
    }
}

#[test]
fn capability_allows_exactly_the_commands_core_dialog_and_window_permissions() {
    let cap = read_json("capabilities/default.json");
    assert_eq!(cap["identifier"], "default");
    let perms: Vec<&str> = cap["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    let unique: BTreeSet<&str> = perms.iter().copied().collect();
    assert_eq!(unique.len(), perms.len(), "duplicate permission: {perms:?}");
    let mut expected: BTreeSet<String> = COMMANDS
        .iter()
        .map(|c| format!("allow-{}", c.replace('_', "-")))
        .collect();
    for p in [
        "core:default",
        "core:event:default",
        "core:window:allow-start-dragging",
        "core:window:allow-show",
        "dialog:allow-open",
        "dialog:allow-save",
    ] {
        expected.insert(p.to_owned());
    }
    let expected: BTreeSet<&str> = expected.iter().map(String::as_str).collect();
    let missing: Vec<&str> = expected.difference(&unique).copied().collect();
    let extra: Vec<&str> = unique.difference(&expected).copied().collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "permission set differs: missing {missing:?}, extra {extra:?}"
    );
    assert!(
        perms
            .iter()
            .all(|p| !p.starts_with("fs:") && !p.starts_with("shell:")),
        "{perms:?}"
    );
}

#[test]
fn csp_is_the_contract_string() {
    assert_eq!(read_json("tauri.conf.json")["app"]["security"]["csp"], CSP);
}

/// The single `main` window of a config file; panics unless `app.windows` has exactly one entry.
fn only_window(conf: &Value) -> &Value {
    let windows = conf["app"]["windows"]
        .as_array()
        .expect("app.windows is an array");
    assert_eq!(windows.len(), 1, "expected exactly one window: {windows:?}");
    &windows[0]
}

#[test]
fn base_config_enables_private_api_and_starts_hidden_opaque_window() {
    let conf = read_json("tauri.conf.json");
    assert_eq!(conf["app"]["macOSPrivateApi"], json!(true));
    let win = only_window(&conf);
    assert_eq!(win["label"], "main");
    assert_eq!(win["visible"], json!(false));
    for key in ["transparent", "windowEffects", "titleBarStyle"] {
        assert!(
            win.get(key).is_none(),
            "base window must not set {key}: {win}"
        );
    }
}

#[test]
fn macos_config_repeats_the_full_main_window_with_overlay_titlebar_and_vibrancy() {
    let path = crate_dir().join("tauri.macos.conf.json");
    assert!(path.is_file(), "missing {}", path.display());
    let conf = read_json("tauri.macos.conf.json");
    let win = only_window(&conf);
    // The platform file replaces the whole windows array, so the base fields must be repeated.
    assert_eq!(win["label"], "main");
    assert_eq!(win["title"], "Sendrook");
    assert_eq!(win["width"], json!(1280));
    assert_eq!(win["height"], json!(800));
    assert_eq!(win["minWidth"], json!(800));
    assert_eq!(win["minHeight"], json!(500));
    assert_eq!(win["decorations"], json!(true));
    assert_eq!(win["titleBarStyle"], "Overlay");
    assert_eq!(win["hiddenTitle"], json!(true));
    let pos = &win["trafficLightPosition"];
    for axis in ["x", "y"] {
        let v = pos[axis]
            .as_f64()
            .unwrap_or_else(|| panic!("trafficLightPosition.{axis} is not a number: {pos}"));
        assert!(v > 0.0, "trafficLightPosition.{axis} must be positive: {v}");
    }
    assert_eq!(win["transparent"], json!(true));
    assert_eq!(win["backgroundColor"], "#00000000");
    assert_eq!(
        win["windowEffects"],
        json!({ "effects": ["sidebar"], "state": "followsWindowActiveState" })
    );
    assert_eq!(win["visible"], json!(false));
}

/// The value of `name = …` inside the `[section]` table of a TOML manifest (whitespace stripped).
fn manifest_entry(manifest: &Path, section: &str, name: &str) -> Option<String> {
    let src = std::fs::read_to_string(manifest).unwrap();
    let header = format!("[{section}]");
    let mut inside = false;
    for line in src.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == header;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == name
        {
            return Some(value.chars().filter(|c| !c.is_whitespace()).collect());
        }
    }
    None
}

#[test]
fn app_crate_enables_macos_private_api_on_its_own_tauri_dependency() {
    let app = manifest_entry(&crate_dir().join("Cargo.toml"), "dependencies", "tauri");
    assert_eq!(
        app.as_deref(),
        Some(r#"{workspace=true,features=["macos-private-api"]}"#)
    );
    let root = crate_dir().join("../../Cargo.toml");
    let workspace =
        manifest_entry(&root, "workspace.dependencies", "tauri").expect("workspace declares tauri");
    assert!(
        !workspace.contains("macos-private-api"),
        "workspace tauri must not enable macos-private-api: {workspace}"
    );
}

fn invoke(cmd: &str, args: Value) -> Result<Value, Value> {
    let data = tempfile::tempdir().unwrap();
    let app = sendrook_app::build_app(mock_builder(), data.path().to_path_buf())
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let request = InvokeRequest {
        cmd: cmd.into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: "tauri://localhost".parse().unwrap(),
        body: tauri::ipc::InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_owned(),
    };
    get_ipc_response(&webview, request).map(|b| b.deserialize::<Value>().unwrap())
}

#[test]
fn error_is_code_message_detail_from_engine_args() {
    let err = invoke("workspace_open", json!({ "path": "/nope" })).unwrap_err();
    let keys: BTreeSet<&str> = err
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, BTreeSet::from(["code", "message", "detail"]));
    assert_eq!(err["code"], "workspace.not_found");
    assert!(err["message"].is_string(), "{err}");
    assert_eq!(err["detail"], json!({ "path": "/nope" }));
}

const SOME_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

#[test]
fn request_send_rejects_tab_id_outside_charset() {
    for tab in ["a/b", "", "a b"] {
        let err = invoke("request_send", json!({ "tabId": tab, "id": SOME_ID })).unwrap_err();
        assert_eq!(err["code"], "engine.invalid_tab", "{tab:?}: {err}");
        assert_eq!(err["detail"], json!({ "tab": tab }));
    }
}

#[test]
fn request_send_accepts_ulid_and_charset_tab_ids() {
    for tab in [SOME_ID, "tab_1-A"] {
        if let Err(err) = invoke("request_send", json!({ "tabId": tab, "id": SOME_ID })) {
            assert_ne!(err["code"], "engine.invalid_tab", "{tab:?}");
        }
    }
}
