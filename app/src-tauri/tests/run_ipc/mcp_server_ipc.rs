//! The MCP server of the app over IPC on `MockRuntime`: its listener following the
//! settings, the permission ask of a send put to a booted main window and answered
//! with `mcp_server_answer`, its time limit, queue, cancel and notification, the tools
//! of the app (`AppState.mcp_tools`) and the access token commands.
//!
//! `MockRuntime` emits no focus events and no window is ever focused, so "focused
//! last" cannot be driven here: the windows that must never be asked are main windows
//! that have not booted (no `window_bootstrap`) and load test windows, and the app
//! always notifies through the notifier the test installs.
//!
//! The workspace is the suite's `shop-api` fixture (`support::shop`): request `Get json`
//! (`GET {{baseUrl}}/json`, bearer token `s3cret`) with environment `Staging` active;
//! it plays the role of the clauses' `Post JSON` / `Dev`.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_app::monitors::Notifier;
use sendrook_app::{AppOptions, AppState, McpAppOptions};
use sendrook_engine::CancellationToken;
use sendrook_mcp_server::{CallCx, Tools};
use sendrook_model::Id;
use sendrook_storage::{MemoryStore, SecretStore};
use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::MockRuntime;
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

use crate::support::{Server, Shop, Window, err, invoke, ok, record, server, shop};

mod origin;

const ASK: &str = "mcp-server://ask";
const ASK_CLOSED: &str = "mcp-server://ask-closed";
const STATUS: &str = "mcp-server://status";
const LONG: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(300);
const TOKEN_KEY: &str = "sendrook/app/mcp_server/token";

#[derive(Default)]
struct Notes(Mutex<Vec<(String, String)>>);

impl Notifier for Notes {
    fn notify(&self, title: &str, body: &str) {
        self.0.lock().unwrap().push((title.into(), body.into()));
    }
}

/// The app with machine store `store`, its notifier `notes` and a runtime for tool calls.
struct App {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    store: Arc<MemoryStore>,
    notes: Arc<Notes>,
    rt: Runtime,
    _data: tempfile::TempDir,
}

/// The app with port override `port` and answer wait `wait`; `settings` is written
/// before setup.
fn build(port: Option<u16>, wait: Duration, settings: Option<Value>) -> App {
    let data = tempfile::tempdir().unwrap();
    if let Some(s) = settings {
        fs::write(data.path().join("settings.json"), s.to_string()).unwrap();
    }
    let store = Arc::new(MemoryStore::default());
    let options = AppOptions {
        data_dir: data.path().to_path_buf(),
        transform_worker: None,
        secret_stores: sendrook_test_support::memory_stores(),
        mcp: McpAppOptions {
            secrets: store.clone(),
            port_override: port,
            ask_timeout: wait,
        },
    };
    let context = tauri::test::mock_context(tauri::test::noop_assets());
    let app = sendrook_app::build_app(tauri::test::mock_builder(), options)
        .build(context)
        .map(sendrook_app::ReleaseOnDrop)
        .unwrap();
    let notes = Arc::new(Notes::default());
    app.state::<AppState>().monitors.set_notifier(notes.clone());
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    App {
        app,
        store,
        notes,
        rt,
        _data: data,
    }
}

impl App {
    fn window(&self, label: &str) -> Window {
        tauri::WebviewWindowBuilder::new(&*self.app, label, Default::default())
            .build()
            .unwrap()
    }

    /// Tool `tool` through `AppState.mcp_tools` as client `test`, cancelled by `cancel`.
    fn spawn_call(&self, tool: &str, args: Value, cancel: CancellationToken) -> JoinHandle<Value> {
        let tools: Arc<dyn Tools> = Arc::clone(&self.app.state::<AppState>().mcp_tools);
        let tool = tool.to_owned();
        self.rt.spawn(async move {
            let cx = CallCx {
                client: "test".into(),
                cancel,
                origin: None,
            };
            let r = tools.call(&tool, args, cx).await.expect("a tool result");
            json!({ "structured": r.structured, "is_error": r.is_error })
        })
    }

    fn join(&self, h: JoinHandle<Value>) -> Value {
        self.rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(30), h)
                .await
                .expect("the call ends")
                .unwrap()
        })
    }
}

fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn all(sink: &Arc<Mutex<Vec<Value>>>) -> Vec<Value> {
    sink.lock().unwrap().clone()
}

fn nth(sink: &Arc<Mutex<Vec<Value>>>, n: usize) -> Value {
    until(&format!("event {n}"), || all(sink).get(n - 1).cloned())
}

fn status(w: &Window) -> Value {
    ok(w, "mcp_server_status", json!({}))
}

fn edit_settings(w: &Window, edit: impl FnOnce(&mut Value)) {
    let snap = ok(w, "settings_get", json!({}));
    let mut settings = snap["settings"].clone();
    edit(&mut settings);
    ok(
        w,
        "settings_set",
        json!({ "settings": settings, "expectedRevision": snap["revision"] }),
    );
}

fn enable(w: &Window, on: bool) {
    edit_settings(w, |s| s["mcp_server"]["enabled"] = json!(on));
}

fn running(w: &Window) -> Value {
    until("running", || {
        let s = status(w);
        (s["state"] == "running").then_some(s)
    })
}

fn port_of(status: &Value) -> u16 {
    let addr = status["addr"]
        .as_str()
        .unwrap_or_else(|| panic!("{status}"));
    let (host, port) = addr.rsplit_once(':').unwrap();
    assert_eq!(host, "127.0.0.1", "{status}");
    port.parse().unwrap()
}

fn bindable(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

fn error_code(r: &Value) -> String {
    assert_eq!(r["is_error"], json!(true), "{r}");
    r["structured"]["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

// ---------------------------------------------------------------- workspace

/// Server, workspace `shop-api` on it (canonical root) and the app.
struct Fx {
    a: App,
    srv: Server,
    ws: Shop,
    root: String,
}

fn fx(wait: Duration) -> Fx {
    let srv = server();
    let ws = shop(&srv);
    let root = dunce::canonicalize(ws.root()).unwrap();
    let root = root.to_string_lossy().into_owned();
    let a = build(Some(0), wait, None);
    Fx { a, srv, ws, root }
}

impl Fx {
    /// Main window `label` showing the workspace, trusted; `boot` runs `window_bootstrap`.
    fn main_on(&self, label: &str, boot: bool) -> Window {
        let w = self.a.window(label);
        ok(&w, "workspace_open", json!({ "path": self.root }));
        ok(&w, "workspace_trust_set", json!({ "decision": "trust" }));
        if boot {
            ok(&w, "window_bootstrap", json!({}));
        }
        w
    }

    fn send(&self) -> JoinHandle<Value> {
        self.send_with(CancellationToken::new())
    }

    /// `send_request` of `Get json`.
    fn send_with(&self, cancel: CancellationToken) -> JoinHandle<Value> {
        let args = json!({ "workspace": self.root, "request_id": self.ws.get_json.to_string() });
        self.a.spawn_call("send_request", args, cancel)
    }

    fn hits(&self) -> usize {
        self.srv.paths().iter().filter(|p| *p == "/json").count()
    }
}

fn workspace_label() -> String {
    format!("workspace-{}", Id::new())
}

fn answer(w: &Window, ask: &Value, allow: bool) -> Result<Value, Value> {
    invoke(
        w,
        "mcp_server_answer",
        json!({ "id": ask["id"], "allow": allow }),
    )
}

/// A connection that has sent `tools/call` of `tool` with `args` (modern era) to the
/// listener on `port` with bearer `token`.
fn http_open(port: u16, token: &str, tool: &str, args: Value) -> TcpStream {
    let body = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {
            "name": tool, "arguments": args,
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" },
                "io.modelcontextprotocol/clientCapabilities": {}
            }
        }
    })
    .to_string();
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\n\
         Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\n\
         MCP-Protocol-Version: 2026-07-28\r\nMcp-Method: tools/call\r\nMcp-Name: {tool}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).unwrap();
    tcp.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    tcp.write_all(req.as_bytes()).unwrap();
    tcp
}

/// The status code and JSON body of `tools/call` of `tool` over HTTP.
fn http_call(port: u16, token: &str, tool: &str, args: Value) -> (u16, Value) {
    let mut tcp = http_open(port, token, tool, args);
    let mut raw = Vec::new();
    tcp.read_to_end(&mut raw).unwrap();
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let code = raw[9..12].parse().unwrap();
    let body = raw.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    (code, serde_json::from_str(body).unwrap_or(Value::Null))
}

/// Enables the server from `w`; its port and token.
fn serve(w: &Window) -> (u16, String) {
    enable(w, true);
    let port = port_of(&running(w));
    let token = ok(w, "mcp_server_token", json!({}));
    (port, token.as_str().unwrap().to_owned())
}

// ---------------------------------------------------------------- listener

#[test]
fn enabling_runs_tells_main_and_settings_and_disabling_frees_the_port() {
    let a = build(Some(0), SHORT, None);
    let main = a.window("main");
    let settings = a.window("settings");
    let s = status(&main);
    assert_eq!(s["state"], "off", "{s}");
    assert_eq!(s["addr"], Value::Null, "{s}");
    let (on_main, on_settings) = (record(&main, STATUS), record(&settings, STATUS));
    enable(&main, true);
    let s = running(&main);
    let port = port_of(&s);
    assert_ne!(port, 0, "{s}");
    until("status on main", || {
        all(&on_main).contains(&s).then_some(())
    });
    until("status on settings", || {
        all(&on_settings).contains(&s).then_some(())
    });
    enable(&main, false);
    until("off", || (status(&main)["state"] == "off").then_some(()));
    until("port free", || bindable(port).then_some(()));
}

#[test]
fn another_setting_keeps_the_address() {
    let a = build(Some(0), SHORT, None);
    let main = a.window("main");
    enable(&main, true);
    let before = running(&main);
    edit_settings(&main, |s| {
        s["theme"] = match s["theme"] == "Dark" {
            true => json!("Light"),
            false => json!("Dark"),
        }
    });
    thread::sleep(Duration::from_millis(200));
    let after = status(&main);
    assert_eq!(after["state"], "running", "{after}");
    assert_eq!(after["addr"], before["addr"], "{after}");
}

#[test]
fn a_taken_port_is_an_error_and_the_setting_stays_on() {
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let q = held.local_addr().unwrap().port();
    let a = build(Some(q), SHORT, None);
    let main = a.window("main");
    enable(&main, true);
    let s = until("error", || {
        let s = status(&main);
        (s["state"] == "error").then_some(s)
    });
    assert_eq!(s["error"]["code"], "mcp_server.port_in_use", "{s}");
    let snap = ok(&main, "settings_get", json!({}));
    assert_eq!(snap["settings"]["mcp_server"]["enabled"], json!(true));
    drop(held);
}

#[test]
fn enabled_at_start_runs_and_exit_frees_the_port() {
    let a = build(
        Some(0),
        SHORT,
        Some(json!({ "mcp_server": { "enabled": true } })),
    );
    let main = a.window("main");
    let port = port_of(&running(&main));
    sendrook_app::on_exit(a.app.handle());
    until("port free after exit", || bindable(port).then_some(()));
}

#[test]
fn the_token_is_the_stored_one_and_a_reset_rejects_the_old() {
    let a = build(Some(0), SHORT, None);
    let main = a.window("main");
    enable(&main, true);
    let port = port_of(&running(&main));
    let old = ok(&main, "mcp_server_token", json!({}));
    let old = old.as_str().unwrap().to_owned();
    assert_eq!(a.store.get(TOKEN_KEY).unwrap(), Some(old.clone()));
    let new = ok(&main, "mcp_server_token_reset", json!({}));
    let new = new.as_str().unwrap().to_owned();
    assert_ne!(new, old);
    assert_eq!(a.store.get(TOKEN_KEY).unwrap(), Some(new.clone()));
    assert_eq!(http_call(port, &old, "list_workspaces", json!({})).0, 401);
    assert_eq!(http_call(port, &new, "list_workspaces", json!({})).0, 200);
}

// ---------------------------------------------------------------- asks

#[test]
fn the_ask_reaches_the_booted_main_window_and_allow_sends_once() {
    let f = fx(LONG);
    let m2 = f.main_on("main", true);
    let m1 = f.main_on(&workspace_label(), false);
    let lt = ok(
        &m2,
        "window_open_load_test",
        json!({ "open": { "target": null, "section": "load", "monitor_id": null, "run_id": null } }),
    );
    let lt = f.a.app.get_webview_window(lt.as_str().unwrap()).unwrap();
    let (on_m2, on_m1, on_lt) = (record(&m2, ASK), record(&m1, ASK), record(&lt, ASK));
    let call = f.send();
    let ask = nth(&on_m2, 1);
    assert_eq!(ask["client"], "test", "{ask}");
    assert_eq!(ask["workspace"], json!(f.root), "{ask}");
    assert_eq!(ask["request_name"], "Get json", "{ask}");
    assert_eq!(ask["method"], "GET", "{ask}");
    assert_eq!(ask["environment"], "Staging", "{ask}");
    assert_eq!(ask["unsaved"], json!(false), "{ask}");
    assert!(
        !ask["snippet"].as_str().unwrap().contains("s3cret"),
        "{ask}"
    );
    assert_eq!(f.hits(), 0);
    let e = answer(&m1, &ask, true).unwrap_err();
    assert_eq!(e["code"], "mcp_server.not_found", "{e}");
    assert_eq!(e["detail"]["id"], ask["id"], "{e}");
    thread::sleep(Duration::from_millis(200));
    assert!(!call.is_finished());
    answer(&m2, &ask, true).unwrap();
    let r = f.a.join(call);
    assert_ne!(r["is_error"], json!(true), "{r}");
    assert_eq!(r["structured"]["status"], json!(200), "{r}");
    assert_eq!(f.hits(), 1);
    assert!(all(&on_m1).is_empty(), "{:?}", all(&on_m1));
    assert!(all(&on_lt).is_empty(), "{:?}", all(&on_lt));
    assert_eq!(status(&m2)["state"], "off");
}

#[test]
fn a_booted_main_showing_the_workspace_is_asked_before_another() {
    let f = fx(LONG);
    let idle = f.a.window("main");
    ok(&idle, "window_bootstrap", json!({}));
    let shows = f.main_on(&workspace_label(), true);
    let (on_idle, on_shows) = (record(&idle, ASK), record(&shows, ASK));
    let call = f.send();
    let ask = nth(&on_shows, 1);
    answer(&shows, &ask, false).unwrap();
    let r = f.a.join(call);
    assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    assert!(all(&on_idle).is_empty(), "{:?}", all(&on_idle));
}

#[test]
fn the_unfocused_app_notifies_once() {
    let f = fx(LONG);
    let m = f.main_on("main", true);
    let asks = record(&m, ASK);
    let call = f.send();
    let ask = nth(&asks, 1);
    until("a notification", || {
        (!f.a.notes.0.lock().unwrap().is_empty()).then_some(())
    });
    answer(&m, &ask, false).unwrap();
    f.a.join(call);
    let notes = f.a.notes.0.lock().unwrap().clone();
    assert_eq!(notes.len(), 1, "{notes:?}");
    // `assistant-mcp-notify-body = { $client } wants to send { $request }` (en).
    assert_eq!(notes[0].1, "test wants to send Get json", "{notes:?}");
    // MockRuntime focuses no window, so the app was never focused while it asked.
    for (label, w) in f.a.app.webview_windows() {
        assert!(!w.is_focused().unwrap(), "{label} is focused");
    }
}

#[test]
fn no_answer_times_out_and_closes_the_ask() {
    let f = fx(SHORT);
    let m = f.main_on("main", true);
    let (asks, closed) = (record(&m, ASK), record(&m, ASK_CLOSED));
    let call = f.send();
    let ask = nth(&asks, 1);
    let r = f.a.join(call);
    assert_eq!(error_code(&r), "mcp_server.permission_timeout", "{r}");
    until("ask-closed", || {
        all(&closed)
            .iter()
            .any(|v| v["id"] == ask["id"])
            .then_some(())
    });
    assert_eq!(f.hits(), 0);
}

#[test]
fn closing_the_asked_window_denies() {
    let f = fx(LONG);
    let m = f.main_on("main", true);
    let asks = record(&m, ASK);
    let call = f.send();
    nth(&asks, 1);
    ok(&m, "window_close", json!({}));
    let r = f.a.join(call);
    assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    assert_eq!(f.hits(), 0);
}

#[test]
fn no_main_window_is_unavailable_at_once() {
    let f = fx(LONG);
    let settings = f.a.window("settings");
    ok(
        &settings,
        "workspace_trust_set",
        json!({ "decision": "trust", "path": f.root }),
    );
    edit_settings(&settings, |s| s["recent_workspaces"] = json!([f.root]));
    let open: sendrook_model::LoadTestOpen = serde_json::from_value(
        json!({ "target": null, "section": "load", "monitor_id": null, "run_id": null }),
    )
    .unwrap();
    let label = format!("loadtest-{}", Id::new());
    let spec = sendrook_app::windows::WindowSpec::load_test(&label, &open);
    sendrook_app::windows::build_window(f.a.app.handle(), spec).unwrap();
    let lt = f.a.app.get_webview_window(&label).unwrap();
    let asks = record(&settings, ASK);
    let on_lt = record(&lt, ASK);
    // A first call loads the workspace; the measured one finds it loaded.
    let r = f.a.join(f.send());
    assert_eq!(error_code(&r), "mcp_server.permission_unavailable", "{r}");
    let at = Instant::now();
    let r = f.a.join(f.send());
    assert_eq!(error_code(&r), "mcp_server.permission_unavailable", "{r}");
    assert!(
        at.elapsed() < Duration::from_millis(100),
        "{:?}",
        at.elapsed()
    );
    thread::sleep(Duration::from_millis(200));
    assert!(all(&asks).is_empty(), "{:?}", all(&asks));
    assert!(all(&on_lt).is_empty(), "{:?}", all(&on_lt));
}

#[test]
fn a_second_ask_waits_for_the_answer_to_the_first() {
    let f = fx(LONG);
    let m = f.main_on("main", true);
    let asks = record(&m, ASK);
    let (first, second) = (f.send(), f.send());
    let ask1 = nth(&asks, 1);
    thread::sleep(Duration::from_millis(500));
    assert_eq!(all(&asks).len(), 1, "{:?}", all(&asks));
    answer(&m, &ask1, false).unwrap();
    let ask2 = nth(&asks, 2);
    assert_ne!(ask2["id"], ask1["id"]);
    answer(&m, &ask2, false).unwrap();
    for h in [first, second] {
        let r = f.a.join(h);
        assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    }
}

#[test]
fn one_ask_at_a_time_and_a_ninth_waiting_one_is_busy() {
    let f = fx(LONG);
    let m = f.main_on("main", true);
    let asks = record(&m, ASK);
    let calls: Vec<_> = (0..9).map(|_| f.send()).collect();
    nth(&asks, 1);
    thread::sleep(Duration::from_millis(800));
    assert_eq!(all(&asks).len(), 1, "{:?}", all(&asks));
    let at = Instant::now();
    let r = f.a.join(f.send());
    assert_eq!(error_code(&r), "mcp_server.busy", "{r}");
    assert!(
        at.elapsed() < Duration::from_millis(1000),
        "{:?}",
        at.elapsed()
    );
    for n in 1..=9 {
        let ask = nth(&asks, n);
        answer(&m, &ask, false).unwrap();
    }
    for h in calls {
        let r = f.a.join(h);
        assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    }
}

#[test]
fn a_cancelled_call_closes_its_ask_and_asks_the_next() {
    let f = fx(LONG);
    let m = f.main_on("main", true);
    let (asks, closed) = (record(&m, ASK), record(&m, ASK_CLOSED));
    let cancel = CancellationToken::new();
    let first = f.send_with(cancel.clone());
    let ask1 = nth(&asks, 1);
    let next = f.send();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(all(&asks).len(), 1, "{:?}", all(&asks));
    let at = Instant::now();
    cancel.cancel();
    until("ask-closed", || {
        all(&closed)
            .iter()
            .any(|v| v["id"] == ask1["id"])
            .then_some(())
    });
    assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
    let ask2 = nth(&asks, 2);
    assert_ne!(ask2["id"], ask1["id"]);
    answer(&m, &ask2, false).unwrap();
    // A cancelled call has no tool result.
    drop(first);
    f.a.join(next);
    assert_eq!(f.hits(), 0);
}

#[test]
fn a_client_gone_closes_its_ask_and_asks_the_next() {
    let f = fx(LONG);
    let m = f.main_on("main", true);
    let (asks, closed) = (record(&m, ASK), record(&m, ASK_CLOSED));
    let (port, token) = serve(&m);
    let args = json!({ "workspace": f.root, "request_id": f.ws.get_json.to_string() });
    let tcp = http_open(port, &token, "send_request", args);
    let ask1 = nth(&asks, 1);
    let next = f.send();
    thread::sleep(Duration::from_millis(200));
    assert_eq!(all(&asks).len(), 1, "{:?}", all(&asks));
    let at = Instant::now();
    drop(tcp);
    until("ask-closed", || {
        all(&closed)
            .iter()
            .any(|v| v["id"] == ask1["id"])
            .then_some(())
    });
    assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
    let ask2 = nth(&asks, 2);
    answer(&m, &ask2, false).unwrap();
    f.a.join(next);
    assert_eq!(f.hits(), 0);
}

#[test]
fn an_unknown_id_is_not_found() {
    let a = build(Some(0), SHORT, None);
    let main = a.window("main");
    let e = err(
        &main,
        "mcp_server_answer",
        json!({ "id": "nope", "allow": true }),
    );
    assert_eq!(e["code"], "mcp_server.not_found", "{e}");
    assert_eq!(e["detail"]["id"], "nope", "{e}");
}

// ---------------------------------------------------------------- workspaces

#[test]
fn list_workspaces_is_the_recent_ones_that_are_trusted() {
    let f = fx(LONG);
    let other = |dir: &str| -> PathBuf {
        let ws = shop(&f.srv);
        let to = f.ws.dir.path().join(dir);
        fs::rename(ws.root(), &to).unwrap();
        dunce::canonicalize(to).unwrap()
    };
    let (u, x) = (other("u"), other("x"));
    let main = f.a.window("main");
    for root in [&PathBuf::from(&f.root), &x] {
        ok(
            &main,
            "workspace_trust_set",
            json!({ "decision": "trust", "path": root }),
        );
    }
    let recent = json!([f.root, u.to_string_lossy()]);
    edit_settings(&main, |s| s["recent_workspaces"] = recent);
    let (port, token) = serve(&main);
    let (code, body) = http_call(port, &token, "list_workspaces", json!({}));
    assert_eq!(code, 200, "{body}");
    let result = &body["result"];
    assert_ne!(result["isError"], json!(true), "{body}");
    let roots: Vec<Value> = (result["structuredContent"]["workspaces"].as_array())
        .unwrap()
        .iter()
        .map(|w| w["workspace"].clone())
        .collect();
    assert_eq!(roots, [json!(f.root)], "{body}");
}

/// W trusted and recent through window `w` (a window that does not show it).
fn trust_unshown(f: &Fx, w: &Window) {
    ok(
        w,
        "workspace_trust_set",
        json!({ "decision": "trust", "path": f.root }),
    );
    edit_settings(w, |s| s["recent_workspaces"] = json!([f.root]));
}

#[test]
fn a_workspace_no_window_shows_is_read() {
    let f = fx(LONG);
    let main = f.a.window("main");
    trust_unshown(&f, &main);
    let (port, token) = serve(&main);
    let (code, body) = http_call(
        port,
        &token,
        "list_collections",
        json!({ "workspace": f.root }),
    );
    assert_eq!(code, 200, "{body}");
    assert_ne!(body["result"]["isError"], json!(true), "{body}");
    assert!(body.to_string().contains("Shop"), "{body}");
}

#[test]
fn a_send_no_window_shows_asks_a_booted_main_never_an_unbooted_one() {
    let f = fx(LONG);
    let booted = f.a.window("main");
    ok(&booted, "window_bootstrap", json!({}));
    trust_unshown(&f, &booted);
    let unbooted = f.a.window(&workspace_label());
    let (on_booted, on_unbooted) = (record(&booted, ASK), record(&unbooted, ASK));
    let call = f.send();
    let ask = nth(&on_booted, 1);
    answer(&booted, &ask, false).unwrap();
    let r = f.a.join(call);
    assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    assert!(all(&on_unbooted).is_empty(), "{:?}", all(&on_unbooted));
}
