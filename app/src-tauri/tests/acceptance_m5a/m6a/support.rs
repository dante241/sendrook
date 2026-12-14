//! Harness of the HTML export clauses: the script suite's IPC helpers (re-exported), the
//! suite's local server, and a small `load-api` (collection `Load` → `Ok`, environment
//! `Local` selected in `local.yaml`) in the on-disk layout of a temp folder, opened through
//! IPC and trusted, with a runner window on `Load` that ran it to the end.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_model::{
    Auth, Body, Environment, EnvironmentSelection, Extra, Id, Request, RequestSettings,
    RunStartOptions, RunTarget, Scripts, Variable, to_yaml,
};
use serde_json::{Value, json};
use tauri::test::MockRuntime;
use tauri::{App, Listener, Manager};

pub use crate::support::*;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

fn request(name: &str, url: &str) -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: "GET".into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        scripts: Scripts::default(),
        extra: Extra::new(),
        assertions: vec![],
    }
}

pub struct LoadDir {
    pub dir: tempfile::TempDir,
    pub load: Id,
    pub ok: Id,
}

impl LoadDir {
    pub fn root(&self) -> PathBuf {
        self.dir.path().join("load-api")
    }
}

pub fn load_dir() -> LoadDir {
    let (base, _) = fixture_server();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("load-api");
    write(
        &root,
        "sendrook.yaml",
        &format!(
            "id: {}\nname: load-api\nformat_version: 5\norder:\n- load\n",
            Id::new()
        ),
    );
    let load = Id::new();
    write(
        &root,
        "collections/load/_collection.yaml",
        &format!("id: {load}\nname: Load\norder:\n- ok\n"),
    );
    let ok_req = request("Ok", "{{baseUrl}}/ok");
    write(
        &root,
        "collections/load/ok.req.yaml",
        &to_yaml(&ok_req).unwrap(),
    );
    let local = Environment {
        id: Id::new(),
        name: "Local".into(),
        color: None,
        variables: vec![var("baseUrl", &base)],
        extra: Extra::new(),
    };
    write(
        &root,
        "environments/local.env.yaml",
        &to_yaml(&local).unwrap(),
    );
    write(
        &root,
        ".sendrook/local.yaml",
        &format!("active_env: {}\n", local.id),
    );
    LoadDir {
        dir,
        load,
        ok: ok_req.id,
    }
}

pub fn window(app: &App<MockRuntime>, label: &str) -> Window {
    let start = Instant::now();
    loop {
        if let Some(w) = app.get_webview_window(label) {
            return w;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "window {label} was not created"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn on_window(w: &Window, event: &str) -> Arc<Mutex<Vec<Value>>> {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let store = sink.clone();
    w.listen(event.to_owned(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        store.lock().unwrap().push(v);
    });
    sink
}

/// The main window with `load-api` open and trusted, and a runner on `Load` whose run of
/// `Ok` has ended.
pub struct ExportFx {
    pub app: App<MockRuntime>,
    pub main: Window,
    pub ws: LoadDir,
    pub runner: Window,
    _data: tempfile::TempDir,
}

/// The app with `settings.json` holding `language` (none: no settings file, the default
/// settings), then the fixture. The file is written before the app starts: a language
/// change through `settings_set` rebuilds the native menu, which needs the main thread.
pub fn export_fx(language: Option<&str>) -> ExportFx {
    let data = tempfile::tempdir().unwrap();
    if let Some(lang) = language {
        fs::write(
            data.path().join("settings.json"),
            json!({ "language": lang }).to_string(),
        )
        .unwrap();
    }
    let (app, main) = build_mock_app(data.path());
    let ws = load_dir();
    ok(&main, "workspace_open", json!({ "path": ws.root() }));
    ok(&main, "workspace_trust_set", json!({ "decision": "trust" }));
    let target = serde_json::to_value(RunTarget::Item(ws.load)).unwrap();
    let label = ok(&main, "window_open_runner", json!({ "target": target }));
    let runner = window(&app, label.as_str().expect("a label"));

    let run_id = format!("run-{}", Id::new());
    let events = on_window(&runner, &format!("run://{run_id}"));
    let options = RunStartOptions {
        environment: EnvironmentSelection::Active,
        iterations: 1,
        delay_ms: 0,
        stop_on_failure: false,
        requests: vec![ws.ok],
        data_path: None,
        prompt_answers: Default::default(),
        remember: false,
    };
    ok(
        &runner,
        "run_start",
        json!({ "runId": run_id, "target": target, "options": options }),
    );
    let start = Instant::now();
    while !events
        .lock()
        .unwrap()
        .iter()
        .any(|v| v.get("Completed").is_some() || v.get("Failed").is_some())
    {
        assert!(start.elapsed() < Duration::from_secs(30), "no end event");
        thread::sleep(Duration::from_millis(20));
    }
    ExportFx {
        app,
        main,
        ws,
        runner,
        _data: data,
    }
}
