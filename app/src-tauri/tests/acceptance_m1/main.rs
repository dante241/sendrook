//! Phase acceptance suite for the Tauri adapter: IPC commands driven through
//! `tauri::test` against the real engine (entry point `sendrook_app::build_app`,
//! contract D36), plus the static contract (command names, capabilities, CSP,
//! bindings). Tests are named after the acceptance clause code.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sendrook_app::menu::{MenuLabels, MenuOverride};
use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Listener, Manager, WebviewWindow};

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
    "request_export_snippet",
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

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

// ---------------------------------------------------------------- harness

struct Harness {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    window: WebviewWindow<MockRuntime>,
    data: tempfile::TempDir,
}

fn harness() -> Harness {
    harness_with(mock_builder())
}

fn harness_with(builder: tauri::Builder<MockRuntime>) -> Harness {
    let data = tempfile::tempdir().unwrap();
    let options = sendrook_app::AppOptions {
        data_dir: data.path().to_path_buf(),
        transform_worker: Some(env!("CARGO_BIN_EXE_sendrook-app").into()),
        secret_stores: sendrook_test_support::memory_stores(),
        mcp: sendrook_app::McpAppOptions::new(std::sync::Arc::new(
            sendrook_storage::MemoryStore::default(),
        )),
    };
    let app = sendrook_app::build_app(builder, options)
        .build(crate::context())
        .map(sendrook_app::ReleaseOnDrop)
        .unwrap();
    let window = match app.get_webview_window("main") {
        Some(w) => w,
        None => tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
            .build()
            .unwrap(),
    };
    Harness { app, window, data }
}

/// Origin Tauri treats as the app's local webview (custom-scheme form differs per platform).
#[cfg(any(windows, target_os = "android"))]
const LOCAL_ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(any(windows, target_os = "android")))]
const LOCAL_ORIGIN: &str = "tauri://localhost";

impl Harness {
    fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        get_ipc_response(
            &self.window,
            InvokeRequest {
                cmd: cmd.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: LOCAL_ORIGIN.parse().unwrap(),
                body: tauri::ipc::InvokeBody::Json(args),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|b| b.deserialize::<Value>().unwrap())
    }

    fn ok(&self, cmd: &str, args: Value) -> Value {
        self.invoke(cmd, args)
            .unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
    }

    fn settings_file(&self) -> PathBuf {
        self.data.path().join("settings.json")
    }

    /// Creates an empty workspace with one collection and one request; returns the request id.
    fn workspace_with_request(&self, dir: &Path, url: &str) -> String {
        self.ok(
            "workspace_create",
            json!({ "parent": dir, "name": "Acceptance", "template": "Empty", "git": false, "gitignore": false }),
        );
        let coll = self.ok(
            "item_create",
            json!({ "parent": "Workspace", "kind": "Collection", "name": "C", "index": null }),
        );
        let coll_id = coll[0].as_str().unwrap().to_string();
        let req = self.ok(
            "item_create",
            json!({ "parent": { "Collection": coll_id }, "kind": "Request", "name": "R", "index": null }),
        );
        let id = req[0].as_str().unwrap().to_string();
        self.ok("request_edit", json!({ "id": id, "edit": { "Url": url } }));
        id
    }
}

fn same_path(got: &str, want: &Path) -> bool {
    let canonical = dunce::canonicalize(want).unwrap_or_else(|_| want.to_path_buf());
    Path::new(got) == want || Path::new(got) == canonical
}

fn serve_ok() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { return };
            let mut buf = [0u8; 4096];
            let mut got = Vec::new();
            while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got.extend_from_slice(&buf[..n]),
                }
            }
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2\r\n\r\nok");
        }
    });
    base
}

// ---------------------------------------------------------------- AC-16.g recent workspaces

#[test]
fn ac16_g_open_and_create_update_recent_workspaces() {
    let h = harness();
    let ws1 = tempfile::tempdir().unwrap();
    let ws2 = tempfile::tempdir().unwrap();
    h.ok(
        "workspace_create",
        json!({ "parent": ws1.path(), "name": "One", "template": "Empty", "git": false, "gitignore": false }),
    );
    // The workspace is the folder `<name>` created inside the parent.
    let (one, two) = (ws1.path().join("One"), ws2.path().join("Two"));
    assert!(one.join("sendrook.yaml").is_file());
    let saved: Value = serde_json::from_slice(&fs::read(h.settings_file()).unwrap()).unwrap();
    assert!(same_path(
        saved["recent_workspaces"][0].as_str().unwrap(),
        &one
    ));

    h.ok(
        "workspace_create",
        json!({ "parent": ws2.path(), "name": "Two", "template": "Demo", "git": false, "gitignore": false }),
    );
    h.ok("workspace_open", json!({ "path": one }));
    let saved: Value = serde_json::from_slice(&fs::read(h.settings_file()).unwrap()).unwrap();
    let recent = saved["recent_workspaces"].as_array().unwrap().clone();
    assert!(same_path(recent[0].as_str().unwrap(), &one));
    assert!(same_path(recent[1].as_str().unwrap(), &two));
    assert_eq!(recent.len(), 2, "duplicates merged");
    assert_eq!(h.ok("workspace_recent", json!({})), Value::Array(recent));
}

// ---------------------------------------------------------------- AC-17.h menu language

fn ftl_value(lang: &str, file: &str, id: &str) -> String {
    let text = fs::read_to_string(crate_dir().join("../../locales").join(lang).join(file)).unwrap();
    text.lines()
        .find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == id).then(|| v.trim().to_string())
        })
        .unwrap_or_else(|| panic!("{lang}/{file} lacks {id}"))
}

#[test]
fn ac17_h_language_change_rebuilds_menu() {
    let built: Arc<Mutex<Vec<MenuLabels>>> = Arc::default();
    let sink = Arc::clone(&built);
    let h = harness_with(mock_builder().manage(MenuOverride(Box::new(move |l| {
        sink.lock().unwrap().push(l)
    }))));
    let last = || built.lock().unwrap().last().cloned().expect("menu built");
    // D38: settings_get returns `{revision, settings}`; settings_set needs `expectedRevision`.
    let snap = h.ok("settings_get", json!({}));
    let mut s = snap["settings"].clone();
    s["language"] = json!("en");
    let snap = h.ok(
        "settings_set",
        json!({ "settings": s, "expectedRevision": snap["revision"] }),
    );
    assert_eq!(last().edit, ftl_value("en", "menu.ftl", "menu-edit"));
    assert_eq!(last().quit, ftl_value("en", "menu.ftl", "menu-app-quit"));

    s["language"] = json!("vi");
    h.ok(
        "settings_set",
        json!({ "settings": s, "expectedRevision": snap["revision"] }),
    );
    assert_eq!(last().edit, ftl_value("vi", "menu.ftl", "menu-edit"));
    assert_eq!(last().quit, ftl_value("vi", "menu.ftl", "menu-app-quit"));
    assert_eq!(last().app, "Sendrook");
}

// ---------------------------------------------------------------- AC-20.k settings round trip

#[test]
fn ac20_k_settings_set_get_file_and_engine() {
    let h = harness();
    // D38: settings_get returns `{revision, settings}`; settings_set needs `expectedRevision`.
    let snap = h.ok("settings_get", json!({}));
    let mut s = snap["settings"].clone();
    // Language stays as loaded: a change rebuilds the menu, which D42 keeps to AC-17.h.
    s["theme"] = json!("Dark");
    s["editor_font_size"] = json!(14);
    s["display_limit_bytes"] = json!(1048576);
    s["allow_outside_workspace"] = json!(true);
    s["defaults"]["timeout_ms"] = json!(200);
    h.ok(
        "settings_set",
        json!({ "settings": s.clone(), "expectedRevision": snap["revision"] }),
    );
    assert_eq!(h.ok("settings_get", json!({}))["settings"], s);
    let saved: Value = serde_json::from_slice(&fs::read(h.settings_file()).unwrap()).unwrap();
    assert_eq!(saved, s);

    // Applied to the engine: files outside the workspace are now accepted.
    let ws = tempfile::tempdir().unwrap();
    h.ok(
        "workspace_create",
        json!({ "parent": ws.path(), "name": "W", "template": "Empty", "git": false, "gitignore": false }),
    );
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("a.png");
    fs::write(&file, b"x").unwrap();
    let got = h.ok("workspace_relative_path", json!({ "path": file }));
    assert!(same_path(got.as_str().unwrap(), &file));

    // D38: workspace_create recorded a recent workspace (new revision); edit the fresh snapshot.
    let snap = h.ok("settings_get", json!({}));
    let mut s = snap["settings"].clone();
    s["allow_outside_workspace"] = json!(false);
    h.ok(
        "settings_set",
        json!({ "settings": s, "expectedRevision": snap["revision"] }),
    );
    let err = h
        .invoke("workspace_relative_path", json!({ "path": file }))
        .unwrap_err();
    assert_eq!(err["code"], "workspace.path_outside");
}

// ---------------------------------------------------------------- AC-24 contract

#[test]
fn ac24_a_bindings_cover_every_command() {
    let bindings = fs::read_to_string(crate_dir().join("../ui/src/lib/bindings.ts")).unwrap();
    for cmd in COMMANDS {
        assert!(
            bindings.contains(&format!("\"{cmd}\"")),
            "bindings.ts lacks {cmd}"
        );
    }
    for ty in [
        "ResponseEvent",
        "WorkspaceEvent",
        "ErrorInfo",
        "UserSettings",
        "RequestEdit",
    ] {
        assert!(bindings.contains(ty), "bindings.ts lacks type {ty}");
    }
}

/// `(name, body line count)` of every `#[tauri::command]` fn under `src/commands/`.
fn commands_in_source() -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let dir = crate_dir().join("src/commands");
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let src = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = src.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            if !lines[i].trim_start().starts_with("#[tauri::command") {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            while !lines[j].contains("fn ") {
                j += 1;
            }
            let after = lines[j].split("fn ").nth(1).unwrap();
            let name: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let mut depth = 0i32;
            let mut started = false;
            let mut end = j;
            'outer: for (k, line) in lines.iter().enumerate().skip(j) {
                for c in line.chars() {
                    match c {
                        '{' => {
                            depth += 1;
                            started = true;
                        }
                        '}' => {
                            depth -= 1;
                            if started && depth == 0 {
                                end = k;
                                break 'outer;
                            }
                        }
                        _ => {}
                    }
                }
            }
            out.push((name, end - j + 1));
            i = end + 1;
        }
    }
    out
}

#[test]
fn ac24_b_command_names_and_thin_bodies() {
    let found = commands_in_source();
    let names: BTreeSet<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
    let expected: BTreeSet<&str> = COMMANDS.iter().copied().collect();
    // D38: M2 extends the command list; the exact list is asserted in tests/contract.rs.
    assert!(
        expected.is_subset(&names),
        "missing: {:?}",
        expected.difference(&names)
    );
    // M3B AC-22.c names `auth_oauth2_*`: digits are allowed after the domain.
    for (name, lines) in &found {
        let mut parts = name.splitn(2, '_');
        let domain = parts.next().unwrap();
        let rest = parts.next().unwrap_or("");
        assert!(
            !domain.is_empty()
                && domain.chars().all(|c| c.is_ascii_lowercase())
                && !rest.is_empty()
                && rest
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "{name} does not match ^[a-z]+_[a-z0-9_]+$"
        );
        assert!(*lines <= 20, "{name} spans {lines} lines");
    }
}

#[test]
fn ac24_c_capabilities_and_csp() {
    let caps: Value =
        serde_json::from_slice(&fs::read(crate_dir().join("capabilities/default.json")).unwrap())
            .unwrap();
    let perms: BTreeSet<String> = caps["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_string(),
        })
        .collect();
    for cmd in COMMANDS {
        let id = format!("allow-{}", cmd.replace('_', "-"));
        assert!(perms.contains(&id), "missing capability {id}");
    }
    assert_eq!(caps["identifier"], "default");
    for p in &perms {
        assert!(
            !p.starts_with("fs:") && !p.starts_with("shell:"),
            "forbidden permission {p}"
        );
    }
    let allowed_plugin: BTreeSet<&str> = [
        "core:default",
        "core:event:default",
        // Window extras: the overlay titlebar drags the window; the hidden window is shown after first paint.
        "core:window:allow-start-dragging",
        "core:window:allow-show",
        "dialog:allow-open",
        "dialog:allow-save",
    ]
    .into_iter()
    .collect();
    for p in perms.iter().filter(|p| !p.starts_with("allow-")) {
        assert!(
            allowed_plugin.contains(p.as_str()),
            "unexpected permission {p}"
        );
    }

    let conf: Value =
        serde_json::from_slice(&fs::read(crate_dir().join("tauri.conf.json")).unwrap()).unwrap();
    assert_eq!(conf["app"]["security"]["csp"], CSP);
}

#[test]
fn ac24_d_error_shape() {
    let h = harness();
    let err = h
        .invoke("workspace_open", json!({ "path": "/nope" }))
        .unwrap_err();
    assert_eq!(err["code"], "workspace.not_found");
    assert!(!err["message"].as_str().unwrap().is_empty());
    assert_eq!(err["detail"]["path"], "/nope");
}

fn terminal_kind(payload: &Value) -> String {
    match payload {
        Value::String(s) => s.clone(),
        Value::Object(m) => m.keys().next().cloned().unwrap_or_default(),
        other => panic!("unexpected event payload {other}"),
    }
}

#[test]
fn ac24_e_request_send_emits_started_then_one_terminal() {
    let h = harness();
    let ws = tempfile::tempdir().unwrap();
    let base = serve_ok();
    let id = h.workspace_with_request(ws.path(), &format!("{base}/x"));
    let events = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = events.clone();
    h.app.listen_any("response://tab-1", move |e| {
        let v: Value = serde_json::from_str(e.payload()).unwrap();
        sink.lock().unwrap().push(terminal_kind(&v));
    });
    h.ok(
        "request_send",
        json!({ "tabId": "tab-1", "id": id, "promptAnswers": {}, "remember": false }),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while events.lock().unwrap().len() < 2 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(300));
    let got = events.lock().unwrap().clone();
    assert_eq!(got, vec!["Started".to_string(), "Completed".to_string()]);
}

#[test]
fn ac24_f_invalid_tab_id_rejected() {
    let h = harness();
    let ws = tempfile::tempdir().unwrap();
    let id = h.workspace_with_request(ws.path(), "http://127.0.0.1:9/");
    let err = h
        .invoke(
            "request_send",
            json!({ "tabId": "a/b", "id": id, "promptAnswers": {}, "remember": false }),
        )
        .unwrap_err();
    assert_eq!(err["code"], "engine.invalid_tab");
    assert_eq!(err["detail"]["tab"], "a/b");
}

// ---------------------------------------------------------------- AC-26.c startup time

#[test]
fn ac26_c_app_info_reports_startup_ms() {
    let h = harness();
    let info = h.ok("app_info", json!({}));
    assert!(info["startup_ms"].as_f64().unwrap() > 0.0, "{info}");
    assert!(!info["version"].as_str().unwrap().is_empty());
    assert!(
        info["settings_path"]
            .as_str()
            .unwrap()
            .ends_with("settings.json")
    );
    assert!(info["data_dir"].is_string());
    assert!(info.get("system_locale").is_some());
}
