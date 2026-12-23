//! IPC behaviour against a real engine: settings round-trip and startup load, recent
//! workspaces, menu language, response events, startup duration.
#![allow(clippy::disallowed_methods)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sendrook_app::appearance::{Appearance, Rgba, native_theme, to_rgba};
use sendrook_app::menu::{MenuLabels, MenuOverride, labels};
use sendrook_app::{AppOptions, AppState};
use sendrook_engine::{CancellationToken, Engine, ExecutionResult};
use sendrook_model::{
    EnvironmentSelection, HeaderOriginKind, SendContext, SentRequest, SettingsSnapshot, Theme,
    UserSettings,
};
use serde_json::{Value, json};
use tauri::test::{
    INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
};
use tauri::webview::InvokeRequest;
use tauri::{Listener, Manager, WebviewWindow};

struct TestApp {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    webview: WebviewWindow<MockRuntime>,
}

impl TestApp {
    fn new(data_dir: &Path) -> TestApp {
        TestApp::with_builder(mock_builder(), data_dir)
    }

    fn with_builder(builder: tauri::Builder<MockRuntime>, data_dir: &Path) -> TestApp {
        let options = AppOptions {
            data_dir: data_dir.to_path_buf(),
            transform_worker: None,
            secret_stores: sendrook_test_support::memory_stores(),
            mcp: sendrook_app::McpAppOptions::new(std::sync::Arc::new(
                sendrook_storage::MemoryStore::default(),
            )),
        };
        let app = sendrook_app::build_app(builder, options)
            .build(mock_context(noop_assets()))
            .map(sendrook_app::ReleaseOnDrop)
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
            .build()
            .unwrap();
        TestApp { app, webview }
    }

    fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        invoke_on(&self.webview, cmd, args)
    }

    fn ok(&self, cmd: &str, args: Value) -> Value {
        self.invoke(cmd, args)
            .unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
    }

    fn settings_snapshot(&self) -> SettingsSnapshot {
        serde_json::from_value(self.ok("settings_get", json!({}))).unwrap()
    }

    fn settings_get(&self) -> UserSettings {
        self.settings_snapshot().settings
    }

    /// `settings_set` at the current revision.
    fn settings_set(&self, settings: &UserSettings) -> SettingsSnapshot {
        let revision = self.settings_snapshot().revision;
        let args = json!({ "settings": settings, "expectedRevision": revision });
        serde_json::from_value(self.ok("settings_set", args)).unwrap()
    }
}

fn settings_file(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

fn read_settings_file(data_dir: &Path) -> UserSettings {
    serde_json::from_slice(&std::fs::read(settings_file(data_dir)).unwrap()).unwrap()
}

fn path_string(p: &Path) -> String {
    p.to_str().unwrap().to_owned()
}

/// The `id` message of `locales/<lang>/menu.ftl`.
fn menu_label(lang: &str, id: &str) -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("menu.ftl");
    let src = std::fs::read_to_string(&file).unwrap();
    src.lines()
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == id).then(|| value.trim().to_owned())
        })
        .unwrap_or_else(|| panic!("no {id} in {}", file.display()))
}

#[test]
fn ac_16_g_workspace_create_and_open_record_recent_workspace() {
    let data = tempfile::tempdir().unwrap();
    let dirs = tempfile::tempdir().unwrap();
    let first = path_string(&dirs.path().join("first"));
    let second = path_string(&dirs.path().join("second"));
    let app = TestApp::new(data.path());

    for (created, name) in [(&first, "first"), (&second, "second")] {
        app.ok(
            "workspace_create",
            json!({ "parent": dirs.path(), "name": name, "template": "Empty", "git": false, "gitignore": false }),
        );
        let file = read_settings_file(data.path()).recent_workspaces;
        assert_eq!(file.first(), Some(created), "{file:?}");
        let recent: Vec<String> =
            serde_json::from_value(app.ok("workspace_recent", json!({}))).unwrap();
        assert_eq!(recent, file);
    }

    app.ok("workspace_open", json!({ "path": first }));
    let file = read_settings_file(data.path()).recent_workspaces;
    assert_eq!(file.first(), Some(&first), "{file:?}");
    let recent: Vec<String> =
        serde_json::from_value(app.ok("workspace_recent", json!({}))).unwrap();
    assert_eq!(recent, file);
}

#[test]
fn menu_labels_come_from_the_language_menu_ftl() {
    for lang in ["en", "vi"] {
        let l = labels(lang);
        assert_eq!(l.app, "Sendrook");
        assert_eq!(l.edit, menu_label(lang, "menu-edit"));
        assert_eq!(l.quit, menu_label(lang, "menu-app-quit"));
        assert_eq!(l.select_all, menu_label(lang, "menu-edit-select-all"));
    }
    assert_eq!(labels("en").edit, "Edit");
    assert_eq!(labels("vi").edit, "Sửa");
    assert_ne!(labels("en").quit, labels("vi").quit);
}

#[test]
fn ac_17_h_settings_set_language_vi_rebuilds_menu_with_vi_edit_label() {
    let data = tempfile::tempdir().unwrap();
    let built: Arc<Mutex<Vec<MenuLabels>>> = Arc::default();
    let sink = Arc::clone(&built);
    let builder = mock_builder().manage(MenuOverride(Box::new(move |l| {
        sink.lock().unwrap().push(l)
    })));
    let app = TestApp::with_builder(builder, data.path());
    let settings = UserSettings {
        language: Some("vi".to_owned()),
        ..UserSettings::default()
    };

    app.settings_set(&settings);
    let rebuilt = built.lock().unwrap().clone();
    assert_eq!(rebuilt.len(), 1, "{rebuilt:?}");
    assert_eq!(rebuilt[0].edit, menu_label("vi", "menu-edit"));

    app.settings_set(&settings);
    assert_eq!(built.lock().unwrap().len(), 1, "same language: no rebuild");
}

#[test]
fn ac_20_g_corrupt_settings_file_starts_with_defaults() {
    let data = tempfile::tempdir().unwrap();
    let path = settings_file(data.path());
    std::fs::write(&path, "{ not json").unwrap();
    let err = Engine::load_user_settings(&path).unwrap_err();
    assert_eq!(err.code(), "engine.settings_parse");

    let app = TestApp::new(data.path());

    assert_eq!(app.settings_get(), UserSettings::default());
    let info = app.ok("app_info", json!({}));
    let surfaced = &info["settings_error"];
    assert_eq!(surfaced["code"], "engine.settings_parse", "{info}");
    assert_eq!(surfaced["detail"]["line"], "1", "{info}");
    assert!(surfaced["message"].is_string(), "{info}");

    // Opening a workspace keeps the broken file for the user to fix.
    let ws = tempfile::tempdir().unwrap();
    app.ok(
        "workspace_create",
        json!({ "parent": ws.path(), "name": "W", "template": "Empty", "git": false, "gitignore": false }),
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");

    // Changing a setting replaces it.
    let changed = UserSettings {
        theme: Theme::Light,
        ..app.settings_get()
    };
    app.settings_set(&changed);
    assert_eq!(read_settings_file(data.path()), changed);
    // The startup error no longer applies, so a reloaded webview shows no toast.
    assert_eq!(app.ok("app_info", json!({}))["settings_error"], Value::Null);
}

#[test]
fn settings_set_read_before_a_recent_workspace_was_recorded_is_stale() {
    let data = tempfile::tempdir().unwrap();
    let app = TestApp::new(data.path());
    let read_before = app.settings_snapshot();
    let ws = tempfile::tempdir().unwrap();
    let ws_path = path_string(&ws.path().join("W"));
    app.ok(
        "workspace_create",
        json!({ "parent": ws.path(), "name": "W", "template": "Empty", "git": false, "gitignore": false }),
    );

    let changed = UserSettings {
        theme: Theme::Dark,
        ..read_before.settings.clone()
    };
    let args = json!({ "settings": changed, "expectedRevision": read_before.revision });
    let err = app.invoke("settings_set", args).unwrap_err();
    assert_eq!(err["code"], "settings.stale_revision", "{err}");

    let recorded = app.settings_get();
    assert_eq!(recorded.recent_workspaces, vec![ws_path]);
    assert_eq!(read_settings_file(data.path()), recorded);
}

#[test]
fn readable_settings_file_reports_no_settings_error() {
    let data = tempfile::tempdir().unwrap();
    let app = TestApp::new(data.path());
    assert_eq!(app.ok("app_info", json!({}))["settings_error"], Value::Null);
}

/// Set in the child process that runs [`startup_ms_is_logged_once`] alone, so its stderr
/// holds only that app's log.
const LOG_CHILD: &str = "SENDROOK_STARTUP_LOG_CHILD";

#[test]
fn startup_ms_is_logged_once() {
    if std::env::var_os(LOG_CHILD).is_some() {
        let data = tempfile::tempdir().unwrap();
        let app = TestApp::new(data.path());
        app.ok("app_info", json!({}));
        app.ok("app_info", json!({}));
        return;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "ipc::startup_ms_is_logged_once", "--nocapture"])
        .env(LOG_CHILD, "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("running 1 test"),
        "{out:?}"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|l| l.starts_with("startup_ms="))
        .collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    let ms: u64 = lines[0]["startup_ms=".len()..].parse().unwrap();
    assert!(ms > 0, "{stderr}");
}

#[test]
fn startup_loads_the_settings_file() {
    let data = tempfile::tempdir().unwrap();
    let saved = UserSettings {
        theme: Theme::Light,
        editor_font_size: 17,
        ..UserSettings::default()
    };
    std::fs::write(
        settings_file(data.path()),
        serde_json::to_vec_pretty(&saved).unwrap(),
    )
    .unwrap();

    let app = TestApp::new(data.path());

    assert_eq!(app.settings_get(), saved);
    assert_eq!(app.app.state::<AppState>().idle.user_settings(), saved);
}

#[test]
fn ac_20_k_settings_set_round_trips_through_file_and_engine() {
    let data = tempfile::tempdir().unwrap();
    let app = TestApp::new(data.path());
    let mut s = UserSettings {
        theme: Theme::Dark,
        editor_font_size: 14,
        display_limit_bytes: 1_000_000,
        ..UserSettings::default()
    };
    s.defaults.timeout_ms = Some(200);

    assert_eq!(app.settings_set(&s).settings, s);

    assert_eq!(app.settings_get(), s);
    assert_eq!(read_settings_file(data.path()), s);
    assert_eq!(app.app.state::<AppState>().idle.user_settings(), s);
}

/// Serves one `200 ok` HTTP response on a local port; returns its URL.
fn serve_once() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/ping", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap() == 1 {
            head.push(byte[0]);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .unwrap();
    });
    url
}

fn created_id(created: &Value) -> Value {
    created[0].clone()
}

fn is_terminal(event: &Value) -> bool {
    event == "Cancelled" || event.get("Completed").is_some() || event.get("Failed").is_some()
}

#[test]
fn ac_24_e_request_send_emits_started_then_one_completed() {
    let data = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let app = TestApp::new(data.path());
    app.ok(
        "workspace_create",
        json!({ "parent": ws.path(), "name": "w", "template": "Empty", "git": false, "gitignore": false }),
    );
    let collection = created_id(&app.ok(
        "item_create",
        json!({ "parent": "Workspace", "kind": "Collection", "name": "C", "index": null }),
    ));
    let request = created_id(&app.ok(
        "item_create",
        json!({ "parent": { "Collection": collection }, "kind": "Request", "name": "R", "index": null }),
    ));
    app.ok(
        "request_edit",
        json!({ "id": request, "edit": { "Url": serve_once() } }),
    );
    app.ok("request_save", json!({ "id": request }));

    let tab = "tab_1";
    let events = Arc::new(Mutex::new(Vec::<Value>::new()));
    let sink = Arc::clone(&events);
    app.webview.listen(format!("response://{tab}"), move |e| {
        let payload = serde_json::from_str(e.payload()).unwrap();
        sink.lock().unwrap().push(payload);
    });

    assert_eq!(
        app.ok(
            "request_send",
            json!({ "tabId": tab, "id": request, "promptAnswers": {}, "remember": false })
        ),
        Value::Null
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    while !events.lock().unwrap().iter().any(is_terminal) {
        assert!(Instant::now() < deadline, "no final event: {events:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(200));
    let events = events.lock().unwrap();
    assert_eq!(events[0], "Started", "{events:?}");
    let finals: Vec<&Value> = events[1..].iter().filter(|e| is_terminal(e)).collect();
    assert_eq!(finals.len(), 1, "{events:?}");
    assert!(finals[0].get("Completed").is_some(), "{events:?}");
}

#[test]
fn ac_26_c_app_info_reports_positive_startup_ms_on_first_call() {
    let data = tempfile::tempdir().unwrap();
    let app = TestApp::new(data.path());

    let info = app.ok("app_info", json!({}));

    let ms = info["startup_ms"].as_u64().unwrap();
    assert!(ms > 0, "{info}");
}

fn running_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

#[test]
fn app_info_reports_the_running_platform_in_lowercase() {
    let data = tempfile::tempdir().unwrap();
    let app = TestApp::new(data.path());

    let info = app.ok("app_info", json!({}));

    assert_eq!(info["platform"], running_platform(), "{info}");
}

#[test]
fn app_info_appearance_is_null_or_two_srgb_colors() {
    let data = tempfile::tempdir().unwrap();
    let app = TestApp::new(data.path());

    let info = app.ok("app_info", json!({}));

    let appearance = info
        .as_object()
        .and_then(|o| o.get("appearance"))
        .unwrap_or_else(|| panic!("app_info has no appearance field: {info}"));
    if cfg!(not(target_os = "macos")) {
        assert_eq!(appearance, &Value::Null, "{info}");
    }
    if appearance.is_null() {
        return;
    }
    let keys: Vec<&String> = appearance.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["accent", "focus_ring"], "{appearance}");
    for color in ["accent", "focus_ring"] {
        let c = &appearance[color];
        for channel in ["r", "g", "b"] {
            let v = c[channel]
                .as_u64()
                .unwrap_or_else(|| panic!("{color}: {c}"));
            assert!(v <= 255, "{color}.{channel} = {v}");
        }
        let a = c["a"].as_f64().unwrap_or_else(|| panic!("{color}: {c}"));
        assert!((0.0..=1.0).contains(&a), "{color}.a = {a}");
    }
}

#[test]
fn appearance_payload_serializes_as_accent_and_focus_ring_rgba() {
    let appearance = Appearance {
        accent: Rgba {
            r: 255,
            g: 45,
            b: 85,
            a: 1.0,
        },
        focus_ring: Rgba {
            r: 10,
            g: 132,
            b: 255,
            a: 0.5,
        },
    };

    assert_eq!(
        serde_json::to_value(appearance).unwrap(),
        json!({
            "accent": { "r": 255, "g": 45, "b": 85, "a": 1.0 },
            "focus_ring": { "r": 10, "g": 132, "b": 255, "a": 0.5 },
        })
    );
}

#[test]
fn native_theme_follows_the_settings_theme() {
    assert_eq!(native_theme(&Theme::System), None);
    assert_eq!(native_theme(&Theme::Light), Some(tauri::Theme::Light));
    assert_eq!(native_theme(&Theme::Dark), Some(tauri::Theme::Dark));
}

#[test]
fn to_rgba_scales_rounds_and_clamps_srgb_components() {
    assert_eq!(to_rgba(None), None);
    assert_eq!(
        to_rgba(Some((1.0, 0.5, 0.0, 1.0))),
        Some(Rgba {
            r: 255,
            g: 128,
            b: 0,
            a: 1.0
        })
    );
    assert_eq!(
        to_rgba(Some((-0.5, 2.0, 0.5, 1.5))),
        Some(Rgba {
            r: 0,
            g: 255,
            b: 128,
            a: 1.0
        })
    );
    assert_eq!(
        to_rgba(Some((0.0, 0.0, 0.0, -1.0))),
        Some(Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0.0
        })
    );
}

#[test]
fn startup_with_a_dark_theme_and_theme_changes_keep_working() {
    let data = tempfile::tempdir().unwrap();
    let dark = UserSettings {
        theme: Theme::Dark,
        ..UserSettings::default()
    };
    std::fs::write(
        settings_file(data.path()),
        serde_json::to_vec_pretty(&dark).unwrap(),
    )
    .unwrap();
    let app = TestApp::new(data.path());
    assert_eq!(app.settings_get().theme, Theme::Dark);

    for theme in [Theme::System, Theme::Light, Theme::Dark] {
        let s = UserSettings {
            theme,
            ..UserSettings::default()
        };
        assert_eq!(app.settings_set(&s).settings, s);
        assert_eq!(app.settings_get().theme, theme);
    }
}

#[test]
fn bindings_expose_platform_and_appearance_on_app_info() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/src/lib/bindings.ts");
    let ts = std::fs::read_to_string(&path).unwrap();
    for ty in ["Platform", "Appearance", "Rgba"] {
        assert!(
            ts.contains(&format!("export type {ty}")),
            "bindings.ts lacks type {ty}"
        );
    }
    let start = ts
        .find("export type AppInfo_Serialize = {")
        .expect("bindings.ts has AppInfo_Serialize");
    let app_info = &ts[start..start + ts[start..].find("};").unwrap()];
    for field in ["platform: Platform", "appearance: Appearance"] {
        assert!(app_info.contains(field), "AppInfo lacks `{field}`");
    }
}

/// Invokes `cmd` as webview `w` would; `Err` is the IPC error value.
fn invoke_on(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    let request = InvokeRequest {
        cmd: cmd.into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: LOCAL_ORIGIN.parse().unwrap(),
        body: tauri::ipc::InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: INVOKE_KEY.to_owned(),
    };
    get_ipc_response(w, request).map(|b| b.deserialize::<Value>().unwrap())
}

/// Opens a window on `target` from `app`'s main window and returns it once created.
fn open_window(app: &TestApp, target: Value) -> WebviewWindow<MockRuntime> {
    let receipt = app.ok("window_open", json!({ "target": target }));
    let label = receipt["label"].as_str().unwrap().to_owned();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(w) = app.app.get_webview_window(&label) {
            return w;
        }
        assert!(Instant::now() < deadline, "window {label} was not created");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Payloads of `event` delivered to window `w`.
fn on_window(w: &WebviewWindow<MockRuntime>, event: &str) -> Arc<Mutex<Vec<Value>>> {
    let events = Arc::new(Mutex::new(Vec::<Value>::new()));
    let sink = Arc::clone(&events);
    w.listen(event.to_owned(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        sink.lock().unwrap().push(v);
    });
    events
}

/// Waits up to 10 s for an event matching `pred`.
fn wait_event(events: &Arc<Mutex<Vec<Value>>>, label: &str, pred: impl Fn(&Value) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !events.lock().unwrap().iter().any(&pred) {
        assert!(
            Instant::now() < deadline,
            "{label} got no matching workspace://changed: {:?}",
            events.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn ac_03_e_env_writes_reach_every_window_of_that_workspace_and_no_other() {
    let data = tempfile::tempdir().unwrap();
    let dirs = tempfile::tempdir().unwrap();
    let (a, b) = (
        path_string(&dirs.path().join("a")),
        path_string(&dirs.path().join("b")),
    );
    let app = TestApp::new(data.path());
    app.ok(
        "workspace_create",
        json!({ "parent": dirs.path(), "name": "b", "template": "Empty", "git": false, "gitignore": false }),
    );
    app.ok(
        "workspace_create",
        json!({ "parent": dirs.path(), "name": "a", "template": "Empty", "git": false, "gitignore": false }),
    );
    let on_b = open_window(&app, json!({ "type": "workspace", "path": b }));
    let also_a = open_window(&app, json!({ "type": "workspace", "path": a }));
    std::thread::sleep(Duration::from_millis(500));

    let main_ev = on_window(&app.webview, "workspace://changed");
    let a_ev = on_window(&also_a, "workspace://changed");
    let b_ev = on_window(&on_b, "workspace://changed");

    let revision = app.ok("env_list", json!({}))["revision"].clone();
    let snap = app.ok(
        "env_create",
        json!({ "name": "Dev", "expectedRevision": revision }),
    );
    let new_revision = snap["revision"].clone();
    let dev = snap["environments"][0]["id"].clone();
    for (label, ev) in [("main", &main_ev), ("second A window", &a_ev)] {
        wait_event(ev, label, |e| e["vars_revision"] == new_revision);
    }

    app.ok("env_select", json!({ "id": dev }));
    for (label, ev) in [("main", &main_ev), ("second A window", &a_ev)] {
        wait_event(ev, label, |e| {
            e["active_env"] == dev && e["vars_revision"] == new_revision
        });
    }

    std::thread::sleep(Duration::from_millis(500));
    assert!(
        b_ev.lock().unwrap().is_empty(),
        "workspace B's window got {:?}",
        b_ev.lock().unwrap()
    );
}

#[test]
fn ac_15_c_request_send_without_prompt_answer_fails_synchronously_before_network() {
    let data = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path().join("w");
    let app = TestApp::new(data.path());
    app.ok(
        "workspace_create",
        json!({ "parent": ws.path(), "name": "w", "template": "Empty", "git": false, "gitignore": false }),
    );
    let collection = created_id(&app.ok(
        "item_create",
        json!({ "parent": "Workspace", "kind": "Collection", "name": "C", "index": null }),
    ));
    let request = created_id(&app.ok(
        "item_create",
        json!({ "parent": { "Collection": collection }, "kind": "Request", "name": "R", "index": null }),
    ));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/otp/{{{{otp}}}}", listener.local_addr().unwrap());
    app.ok(
        "request_edit",
        json!({ "id": request, "edit": { "Url": url } }),
    );
    app.ok("request_save", json!({ "id": request }));

    // A global prompt variable `otp` with default `000`, then reload.
    let manifest = root.join("sendrook.yaml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        format!("{text}variables:\n- key: otp\n  value: '000'\n  prompt: true\n"),
    )
    .unwrap();
    app.ok("workspace_open", json!({ "path": path_string(&root) }));

    let tab = "tab_prompt";
    let events = on_window(&app.webview, &format!("response://{tab}"));
    let e = app
        .invoke(
            "request_send",
            json!({ "tabId": tab, "id": request, "promptAnswers": {}, "remember": false }),
        )
        .expect_err("request_send must fail without the prompt answer");
    assert_eq!(e["code"], "template.prompt_required", "{e}");
    assert_eq!(e["detail"]["keys"], "otp", "{e}");
    assert_eq!(e["detail"]["default:otp"], "000", "{e}");

    std::thread::sleep(Duration::from_millis(500));
    assert!(
        events.lock().unwrap().is_empty(),
        "no response event: {:?}",
        events.lock().unwrap()
    );
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err(), "no request reached the server");
}

/// Serves `200 ok` on a local port for every connection, recording each request path.
fn serve_paths() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let paths = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&paths);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap() == 1 {
                head.push(byte[0]);
            }
            let line = String::from_utf8_lossy(&head)
                .lines()
                .next()
                .unwrap_or("")
                .to_owned();
            let path = line.split(' ').nth(1).unwrap_or("").to_owned();
            // The body is read too: Windows resets a socket closed with bytes unread,
            // and the reset can drop the answer before the client reads it.
            let length = String::from_utf8_lossy(&head)
                .lines()
                .filter_map(|l| l.split_once(':'))
                .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse().ok())
                .unwrap_or(0);
            let mut body = vec![0u8; length];
            stream.read_exact(&mut body).unwrap();
            sink.lock().unwrap().push(path);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .unwrap();
        }
    });
    (base, paths)
}

/// A workspace at `root` with one saved request `GET <url>`; returns the request id.
fn workspace_with_request(app: &TestApp, root: &Path, url: &str) -> Value {
    app.ok(
        "workspace_create",
        json!({
            "parent": root.parent().unwrap(),
            "name": root.file_name().unwrap().to_str().unwrap(),
            "template": "Empty",
            "git": false,
            "gitignore": false,
        }),
    );
    let collection = created_id(&app.ok(
        "item_create",
        json!({ "parent": "Workspace", "kind": "Collection", "name": "C", "index": null }),
    ));
    let request = created_id(&app.ok(
        "item_create",
        json!({ "parent": { "Collection": collection }, "kind": "Request", "name": "R", "index": null }),
    ));
    app.ok(
        "request_edit",
        json!({ "id": request, "edit": { "Url": url } }),
    );
    app.ok("request_save", json!({ "id": request }));
    request
}

/// `request_send` on a fresh tab; waits for the final event and returns every
/// `response://<tab>` event.
fn send_and_wait(app: &TestApp, tab: &str, request: &Value, answers: Value) -> Vec<Value> {
    let events = on_window(&app.webview, &format!("response://{tab}"));
    app.ok(
        "request_send",
        json!({ "tabId": tab, "id": request, "promptAnswers": answers, "remember": false }),
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while !events.lock().unwrap().iter().any(is_terminal) {
        assert!(Instant::now() < deadline, "no final event: {events:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(200));
    events.lock().unwrap().clone()
}

/// AC-03 over IPC: create/save/select/delete through the commands; the selection is
/// persisted in `local.yaml` and used by the next `request_send`; a stale
/// `expectedRevision` is `vars.stale_revision` with files and revision unchanged;
/// deleting the active env clears the selection and tells the window.
#[test]
fn ac_03_env_commands_persist_selection_apply_it_and_refuse_stale_revisions() {
    let data = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path().join("w");
    let (base, paths) = serve_paths();
    let app = TestApp::new(data.path());
    let request = workspace_with_request(&app, &root, &format!("{base}/h/{{{{host}}}}"));
    let changed = on_window(&app.webview, "workspace://changed");

    let snap = app.ok(
        "env_create",
        json!({ "name": "Dev", "expectedRevision": 0 }),
    );
    assert_eq!(snap["revision"], 1, "{snap}");
    let mut dev = snap["environments"][0].clone();
    dev["variables"] = json!([{ "key": "host", "value": "dev-one" }]);
    let snap = app.ok(
        "env_save",
        json!({ "environment": dev, "expectedRevision": 1 }),
    );
    assert_eq!(snap["revision"], 2, "{snap}");
    let env_file = root.join("environments").join("dev.env.yaml");
    assert!(env_file.is_file());

    let snap = app.ok("env_select", json!({ "id": dev["id"] }));
    assert_eq!(snap["active"], dev["id"], "{snap}");
    let local = std::fs::read_to_string(root.join(".sendrook").join("local.yaml")).unwrap();
    assert!(
        local.contains(&format!("active_env: {}", dev["id"].as_str().unwrap())),
        "{local}"
    );
    send_and_wait(&app, "tab_dev", &request, json!({}));
    assert_eq!(paths.lock().unwrap().last().unwrap(), "/h/dev-one");

    // Stale writes: nothing on disk changes, revision stays.
    let before = std::fs::read(&env_file).unwrap();
    let manifest_before = std::fs::read(root.join("sendrook.yaml")).unwrap();
    let mut edited = dev.clone();
    edited["variables"] = json!([{ "key": "host", "value": "stale" }]);
    for (cmd, args) in [
        (
            "env_save",
            json!({ "environment": edited, "expectedRevision": 1 }),
        ),
        (
            "env_create",
            json!({ "name": "Other", "expectedRevision": 0 }),
        ),
        (
            "env_delete",
            json!({ "id": dev["id"], "expectedRevision": 1 }),
        ),
        (
            "globals_set",
            json!({ "variables": [], "expectedRevision": 5 }),
        ),
    ] {
        let e = app.invoke(cmd, args).expect_err(cmd);
        assert_eq!(e["code"], "vars.stale_revision", "{cmd}: {e}");
    }
    assert_eq!(std::fs::read(&env_file).unwrap(), before);
    assert_eq!(
        std::fs::read(root.join("sendrook.yaml")).unwrap(),
        manifest_before
    );
    assert_eq!(app.ok("env_list", json!({}))["revision"], 2);

    // Deleting the active env: selection cleared, window told, next send has no env.
    let snap = app.ok(
        "env_delete",
        json!({ "id": dev["id"], "expectedRevision": 2 }),
    )["snapshot"]
        .clone();
    assert_eq!(snap["revision"], 3, "{snap}");
    assert!(snap["active"].is_null(), "{snap}");
    assert!(!env_file.exists());
    wait_event(&changed, "main", |e| {
        e["vars_revision"] == 3 && e["active_env"].is_null()
    });
    let local = std::fs::read_to_string(root.join(".sendrook").join("local.yaml")).unwrap();
    assert!(!local.contains("active_env"), "{local}");
    send_and_wait(&app, "tab_none", &request, json!({}));
    let last = paths.lock().unwrap().last().unwrap().clone();
    assert_ne!(last, "/h/dev-one");
    assert!(last.contains("host"), "{last}");
}

/// AC-15 over IPC: the prompt answer given to `request_send` is sent, by exactly one
/// network request and one `Started` → `Completed`; it is not kept, so the next send
/// without it is refused again before any network.
#[test]
fn ac_15_prompt_answer_via_ipc_is_sent_once_and_asked_again_next_time() {
    let data = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path().join("w");
    let (base, paths) = serve_paths();
    let app = TestApp::new(data.path());
    let request = workspace_with_request(&app, &root, &format!("{base}/otp/{{{{otp}}}}"));
    app.ok(
        "globals_set",
        json!({ "variables": [{ "key": "otp", "value": "000", "prompt": true }], "expectedRevision": 0 }),
    );

    let events = send_and_wait(&app, "tab_answer", &request, json!({ "otp": "123" }));
    assert_eq!(events[0], "Started", "{events:?}");
    assert_eq!(
        events.iter().filter(|e| **e == "Started").count(),
        1,
        "{events:?}"
    );
    let finals: Vec<&Value> = events.iter().filter(|e| is_terminal(e)).collect();
    assert_eq!(finals.len(), 1, "{events:?}");
    assert!(finals[0].get("Completed").is_some(), "{events:?}");
    assert_eq!(*paths.lock().unwrap(), vec!["/otp/123".to_string()]);

    let e = app
        .invoke(
            "request_send",
            json!({ "tabId": "tab_again", "id": request, "promptAnswers": {}, "remember": false }),
        )
        .expect_err("the answer must not be remembered");
    assert_eq!(e["code"], "template.prompt_required", "{e}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(paths.lock().unwrap().len(), 1, "no second request");
}

/// Creates environment `name` with `variables`; returns its id and the new revision.
fn env_with(app: &TestApp, name: &str, variables: Value, revision: &Value) -> (Value, Value) {
    let snap = app.ok(
        "env_create",
        json!({ "name": name, "expectedRevision": revision }),
    );
    let mut env = snap["environments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == name)
        .unwrap_or_else(|| panic!("{name} not in {snap}"))
        .clone();
    env["variables"] = variables;
    let snap = app.ok(
        "env_save",
        json!({ "environment": env, "expectedRevision": snap["revision"] }),
    );
    (env["id"].clone(), snap["revision"].clone())
}

/// AC-08.c at the app layer: `request_send` (which builds its own send context) with
/// an explicitly selected environment and a prompt answer puts on the wire exactly
/// what `Engine::execute` does with the same `SendContext`. No dynamic variables, so
/// both sends are deterministic.
#[test]
fn ac_08_c_request_send_matches_execute_with_selected_env_and_prompt_answer() {
    let data = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path().join("w");
    let (base, paths) = serve_paths();
    let app = TestApp::new(data.path());
    let request = workspace_with_request(
        &app,
        &root,
        &format!("{base}/h/{{{{host}}}}/{{{{otp}}}}?q={{{{host}}}}"),
    );
    for edit in [
        json!({ "Method": "POST" }),
        json!({ "Headers": [{ "key": "X-Token", "value": "{{token}}" }] }),
        json!({ "Body": { "type": "raw", "lang": "json", "text": "{\"h\":\"{{host}}\",\"o\":\"{{otp}}\"}" } }),
    ] {
        app.ok("request_edit", json!({ "id": request, "edit": edit }));
    }
    app.ok("request_save", json!({ "id": request }));

    let snap = app.ok(
        "globals_set",
        json!({ "variables": [{ "key": "otp", "value": "000", "prompt": true }], "expectedRevision": 0 }),
    );
    let (_, revision) = env_with(
        &app,
        "Dev",
        json!([{ "key": "host", "value": "dev" }, { "key": "token", "value": "dev-token" }]),
        &snap["revision"],
    );
    let (prod, _) = env_with(
        &app,
        "Prod",
        json!([{ "key": "host", "value": "prod-host" }, { "key": "token", "value": "prod-secret-token" }]),
        &revision,
    );
    app.ok("env_select", json!({ "id": prod }));

    let events = send_and_wait(&app, "tab_gui", &request, json!({ "otp": "123" }));
    let completed = events
        .iter()
        .find_map(|e| e.get("Completed"))
        .unwrap_or_else(|| panic!("no Completed: {events:?}"));
    let gui: SentRequest = serde_json::from_value(completed["sent"].clone()).unwrap();

    let engine = tauri::async_runtime::block_on(app.app.state::<AppState>().registry.open(&root))
        .unwrap()
        .0;
    let ctx = SendContext {
        environment: EnvironmentSelection::Id(serde_json::from_value(prod).unwrap()),
        prompt_answers: [("otp".to_owned(), "123".to_owned())].into(),
        ..SendContext::default()
    };
    let id = serde_json::from_value(request).unwrap();
    let cli =
        match tauri::async_runtime::block_on(engine.execute(id, ctx, CancellationToken::new()))
            .unwrap()
        {
            ExecutionResult::Completed { sent, .. } => sent,
            ExecutionResult::Cancelled => panic!("execute was cancelled"),
        };

    assert_eq!(gui, cli);
    assert_eq!(gui.method, "POST");
    assert!(
        gui.url.ends_with("/h/prod-host/123?q=prod-host"),
        "{}",
        gui.url
    );
    let token = gui.headers.iter().find(|h| h.name == "X-Token").unwrap();
    assert_eq!(token.value, "prod-secret-token");
    assert_eq!(token.origin.kind, HeaderOriginKind::Request);
    assert_eq!(gui.body_size, r#"{"h":"prod-host","o":"123"}"#.len() as u64);
    assert_eq!(
        *paths.lock().unwrap(),
        vec!["/h/prod-host/123?q=prod-host".to_string(); 2]
    );
}

/// Origin of the app's own pages: Tauri serves them from `http://tauri.localhost` on
/// Windows, and the capabilities grant commands only to that origin there.
#[cfg(any(windows, target_os = "android"))]
const LOCAL_ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(any(windows, target_os = "android")))]
const LOCAL_ORIGIN: &str = "tauri://localhost";
