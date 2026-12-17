//! The MCP server through the app's IPC on `MockRuntime`: the listener following
//! `settings_set`, the permission ask of a send routed to a booted main window and
//! answered with `mcp_server_answer`, its time limit, queue and notification, the tools
//! of the app (`AppState.mcp_tools`), command registration, capabilities and bindings,
//! and the access token commands.
//!
//! `MockRuntime` emits no focus events (`is_focused` is always `false`), so "focused
//! last" cannot be driven here: the windows that must never be asked are main windows
//! that have not booted (no `window_bootstrap`) and load test windows, and the app is
//! never focused (the notifier always gets the ask). Asks are answered by the test in
//! a 20 s window except where the 300 ms limit is the clause.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-23.a | `ac23_a_default_settings_are_off` |
//! | AC-23.b | `ac23_b_enabling_runs_and_tells_main_and_settings` |
//! | AC-23.c | `ac23_c_disabling_stops_and_frees_the_port` |
//! | AC-23.d | `ac23_d_other_settings_keep_the_address` |
//! | AC-23.e | `ac23_e_taken_port_is_an_error_and_keeps_the_setting` |
//! | AC-23.f | `ac23_f_enabled_at_start_runs_and_exit_frees_the_port` |
//! | AC-24.a | `ac24_a_ask_reaches_only_the_booted_main_window` |
//! | AC-24.b | `ac24_b_allow_sends_once` |
//! | AC-24.c | `ac24_c_answer_from_another_window_is_not_found` |
//! | AC-24.d | `ac24_d_no_answer_times_out_and_closes_the_ask` |
//! | AC-24.e | `ac24_e_closing_the_asked_window_denies` |
//! | AC-24.f | `ac24_f_no_main_window_is_unavailable_at_once` |
//! | AC-24.g | `ac24_g_one_ask_at_a_time` |
//! | AC-24.h | `ac24_h_ninth_waiting_ask_is_busy` |
//! | AC-24.i | `ac24_i_unfocused_app_notifies_once` |
//! | AC-24.j | `ac24_j_*` |
//! | AC-24.k | `ac24_k_client_gone_closes_the_ask_and_asks_the_next` |
//! | AC-24.l | `ac24_l_tools_answer_in_process_with_the_server_off` |
//! | AC-25.a | `ac25_a_commands_registered_bound_and_listed` |
//! | AC-25.b | `ac25_b_settings_capability_holds_three_commands` |
//! | AC-25.c | `ac25_c_bindings_and_thin_commands` |
//! | AC-25.d | `ac25_d_token_is_the_stored_one_and_reset_rejects_the_old` |

use std::collections::BTreeSet;
use std::fs;
use std::net::TcpListener as StdListener;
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
use sendrook_test_support::ai::EchoServer;
use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::MockRuntime;
use tokio::io::AsyncWriteExt;
use tokio::runtime::Runtime;

use super::support::{
    MODERN, Machine, Req, SECRET, Shop, TOKEN_KEY, error_code, modern_body, send, shop,
};
use crate::support::{
    Sink, Window, commands_in_source, err, eventually, invoke, ok, on_window, read,
};

/// The five commands and the start of their TS call.
const COMMANDS: [(&str, &str); 5] = [
    ("mcp_server_status", "mcpServerStatus: ("),
    ("mcp_server_activity", "mcpServerActivity: ("),
    (
        "mcp_server_answer",
        "mcpServerAnswer: (id: string, allow: boolean",
    ),
    ("mcp_server_token", "mcpServerToken: ("),
    ("mcp_server_token_reset", "mcpServerTokenReset: ("),
];

const SETTINGS_PERMISSIONS: [&str; 3] = [
    "allow-mcp-server-status",
    "allow-mcp-server-token",
    "allow-mcp-server-token-reset",
];

const ASK: &str = "mcp-server://ask";
const ASK_CLOSED: &str = "mcp-server://ask-closed";
const STATUS: &str = "mcp-server://status";
const LONG: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(300);

// ---------------------------------------------------------------- app fixture

#[derive(Default)]
struct Notes(Mutex<Vec<(String, String)>>);

impl Notifier for Notes {
    fn notify(&self, title: &str, body: &str) {
        self.0.lock().unwrap().push((title.into(), body.into()));
    }
}

/// The app (no window yet) with the machine store `store` of the MCP token, the port
/// override `port` and the answer wait `wait`; `settings` is written before setup.
struct App {
    app: tauri::App<MockRuntime>,
    store: Arc<MemoryStore>,
    _data: tempfile::TempDir,
}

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
        .unwrap();
    App {
        app,
        store,
        _data: data,
    }
}

impl App {
    fn window(&self, label: &str) -> Window {
        tauri::WebviewWindowBuilder::new(&self.app, label, Default::default())
            .build()
            .unwrap()
    }

    fn state(&self) -> tauri::State<'_, AppState> {
        self.app.state::<AppState>()
    }

    fn tools(&self) -> Arc<dyn Tools> {
        Arc::clone(&self.state().mcp_tools)
    }
}

fn workspace_label() -> String {
    format!("workspace-{}", Id::new())
}

/// Main window `label` showing `root`; `boot` runs its `window_bootstrap`.
fn main_on(a: &App, label: &str, root: &PathBuf, boot: bool) -> Window {
    let w = a.window(label);
    ok(&w, "workspace_open", json!({ "path": root }));
    if boot {
        ok(&w, "window_bootstrap", json!({}));
    }
    w
}

fn status(w: &Window) -> Value {
    ok(w, "mcp_server_status", json!({}))
}

/// Writes the user settings through `settings_set` after `edit`.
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

/// Lists `root` first in `recent_workspaces` (the app lists recent and trusted ones).
fn make_recent(w: &Window, root: &std::path::Path) {
    let root = root.display().to_string();
    edit_settings(w, |s| {
        let mut list = vec![json!(root)];
        list.extend(
            (s["recent_workspaces"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter())
            .filter(|r| *r != json!(root)),
        );
        s["recent_workspaces"] = json!(list);
    });
}

fn enable(w: &Window, on: bool) {
    edit_settings(w, |s| s["mcp_server"]["enabled"] = json!(on));
}

fn running(w: &Window) -> Value {
    eventually("running", || {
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
    StdListener::bind(("127.0.0.1", port)).is_ok()
}

/// Server S, machine E and workspace W (`Shop` shape) on disk.
struct World {
    rt: Runtime,
    s: EchoServer,
    m: Machine,
    w: Shop,
}

fn world() -> World {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let (s, m, w) = rt.block_on(async {
        let s = EchoServer::start().await;
        let m = Machine::new();
        let w = shop(&m, "w", &s.url(), 9, false).await;
        (s, m, w)
    });
    World { rt, s, m, w }
}

impl World {
    fn shop(&self, dir: &str) -> Shop {
        self.rt
            .block_on(shop(&self.m, dir, &self.s.url(), 9, false))
    }

    fn post_json(&self) -> Value {
        json!({ "workspace": self.w.root, "request_id": self.w.post_json.to_string() })
    }

    /// `send_request Post JSON` through `AppState.mcp_tools` as client `test`.
    fn spawn_send(&self, a: &App) -> tokio::task::JoinHandle<Value> {
        self.spawn_call(a, "send_request", self.post_json())
    }

    fn spawn_call(&self, a: &App, tool: &str, args: Value) -> tokio::task::JoinHandle<Value> {
        let tools = a.tools();
        let tool = tool.to_owned();
        self.rt.spawn(async move {
            let cx = CallCx {
                client: "test".into(),
                cancel: CancellationToken::new(),
            };
            let r = tools.call(&tool, args, cx).await.expect("a tool result");
            json!({ "structuredContent": r.structured, "isError": r.is_error })
        })
    }

    fn join(&self, h: tokio::task::JoinHandle<Value>) -> Value {
        self.rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(30), h)
                .await
                .expect("the call ends")
                .unwrap()
        })
    }
}

/// W trusted through `w` (by path) and its `Dev` secret set; the main window `w` shows W.
fn trust_w(world: &World, w: &Window) {
    ok(
        w,
        "workspace_trust_set",
        json!({ "decision": "trust", "path": world.w.root }),
    );
    ok(
        w,
        "secret_set",
        json!({
            "scope": { "type": "environment", "id": world.w.dev },
            "key": "token",
            "value": SECRET,
        }),
    );
}

/// The app with main window M2 (booted) on W, W trusted; asks wait `wait`.
struct Fx {
    world: World,
    a: App,
    m2: Window,
    asks: Sink,
}

fn fx(wait: Duration) -> Fx {
    let world = world();
    let a = build(Some(0), wait, None);
    let m2 = main_on(&a, "main", &world.w.root, true);
    trust_w(&world, &m2);
    let asks = on_window(&m2, ASK);
    Fx { world, a, m2, asks }
}

fn nth_ask(sink: &Sink, n: usize) -> Value {
    eventually(&format!("ask {n}"), || sink.all().get(n - 1).cloned())
}

fn answer(w: &Window, ask: &Value, allow: bool) -> Result<Value, Value> {
    invoke(
        w,
        "mcp_server_answer",
        json!({ "id": ask["id"], "allow": allow }),
    )
}

/// The `structuredContent` of a call that is no error.
fn content(r: &Value) -> &Value {
    assert_ne!(r["isError"], json!(true), "{r}");
    &r["structuredContent"]
}

// ---------------------------------------------------------------- HTTP client

fn http_req(port: u16, token: &str, tool: &str, args: Value) -> Req {
    let body = modern_body(1, "tools/call", json!({ "name": tool, "arguments": args }));
    Req {
        method: "POST".into(),
        path: "/mcp".into(),
        headers: vec![
            ("Host".into(), format!("127.0.0.1:{port}")),
            ("Authorization".into(), format!("Bearer {token}")),
            ("Content-Type".into(), "application/json".into()),
            (
                "Accept".into(),
                "application/json, text/event-stream".into(),
            ),
            ("MCP-Protocol-Version".into(), MODERN.into()),
            ("Mcp-Method".into(), "tools/call".into()),
            ("Mcp-Name".into(), tool.into()),
        ],
        body: body.to_string().into_bytes(),
    }
}

/// The JSON-RPC `result` of a tool call over HTTP.
fn http_call(rt: &Runtime, port: u16, token: &str, tool: &str, args: Value) -> Value {
    let r = rt.block_on(send(port, http_req(port, token, tool, args)));
    assert_eq!(r.status, 200, "{tool}: {}", r.text());
    r.json()["result"].clone()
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
fn ac23_a_default_settings_are_off() {
    let a = build(Some(0), SHORT, None);
    let main = a.window("main");
    let s = status(&main);
    assert_eq!(s["state"], "off", "{s}");
    assert_eq!(s["addr"], Value::Null, "{s}");
}

#[test]
fn ac23_b_enabling_runs_and_tells_main_and_settings() {
    let a = build(Some(0), SHORT, None);
    let main = a.window("main");
    let settings = a.window("settings");
    let (on_main, on_settings) = (on_window(&main, STATUS), on_window(&settings, STATUS));
    enable(&main, true);
    let s = running(&main);
    assert_ne!(port_of(&s), 0, "{s}");
    on_main.wait("running status on main", |v| *v == s);
    on_settings.wait("running status on settings", |v| *v == s);
}

#[test]
fn ac23_c_disabling_stops_and_frees_the_port() {
    let a = build(Some(0), SHORT, None);
    let main = a.window("main");
    enable(&main, true);
    let port = port_of(&running(&main));
    enable(&main, false);
    eventually("off", || (status(&main)["state"] == "off").then_some(()));
    eventually("port free", || bindable(port).then_some(()));
}

#[test]
fn ac23_d_other_settings_keep_the_address() {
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
fn ac23_e_taken_port_is_an_error_and_keeps_the_setting() {
    let held = StdListener::bind("127.0.0.1:0").unwrap();
    let q = held.local_addr().unwrap().port();
    let a = build(Some(q), SHORT, None);
    let main = a.window("main");
    enable(&main, true);
    let s = eventually("error", || {
        let s = status(&main);
        (s["state"] == "error").then_some(s)
    });
    assert_eq!(s["error"]["code"], "mcp_server.port_in_use", "{s}");
    let snap = ok(&main, "settings_get", json!({}));
    assert_eq!(snap["settings"]["mcp_server"]["enabled"], json!(true));
    drop(held);
}

#[test]
fn ac23_f_enabled_at_start_runs_and_exit_frees_the_port() {
    let a = build(
        Some(0),
        SHORT,
        Some(json!({ "mcp_server": { "enabled": true } })),
    );
    let main = a.window("main");
    let port = port_of(&running(&main));
    sendrook_app::on_exit(a.app.handle());
    eventually("port free after exit", || bindable(port).then_some(()));
}

// ---------------------------------------------------------------- asks

#[test]
fn ac24_a_ask_reaches_only_the_booted_main_window() {
    let f = fx(LONG);
    let m1 = main_on(&f.a, &workspace_label(), &f.world.w.root, false);
    let on_m1 = on_window(&m1, ASK);
    let lt = ok(
        &f.m2,
        "window_open_load_test",
        json!({ "open": { "target": null, "section": "load", "monitor_id": null, "run_id": null } }),
    );
    let lt = f.a.app.get_webview_window(lt.as_str().unwrap()).unwrap();
    let on_lt = on_window(&lt, ASK);
    let call = f.world.spawn_send(&f.a);
    let ask = nth_ask(&f.asks, 1);
    assert_eq!(ask["client"], "test", "{ask}");
    assert_eq!(ask["workspace"], json!(f.world.w.root), "{ask}");
    assert_eq!(ask["request_name"], "Post JSON", "{ask}");
    assert_eq!(ask["method"], "POST", "{ask}");
    assert_eq!(ask["environment"], "Dev", "{ask}");
    assert_eq!(ask["unsaved"], json!(false), "{ask}");
    let snippet = ask["snippet"].as_str().unwrap();
    assert!(!snippet.contains(SECRET), "{snippet}");
    assert_eq!(f.world.s.hits(), 0);
    answer(&f.m2, &ask, false).unwrap();
    f.world.join(call);
    assert!(on_m1.all().is_empty(), "{:?}", on_m1.all());
    assert!(on_lt.all().is_empty(), "{:?}", on_lt.all());
}

#[test]
fn ac24_b_allow_sends_once() {
    let f = fx(LONG);
    let call = f.world.spawn_send(&f.a);
    let ask = nth_ask(&f.asks, 1);
    answer(&f.m2, &ask, true).unwrap();
    let r = f.world.join(call);
    assert_eq!(content(&r)["status"], json!(200), "{r}");
    assert_eq!(f.world.s.hits(), 1);
}

#[test]
fn ac24_c_answer_from_another_window_is_not_found() {
    let f = fx(LONG);
    let m1 = main_on(&f.a, &workspace_label(), &f.world.w.root, false);
    let call = f.world.spawn_send(&f.a);
    let ask = nth_ask(&f.asks, 1);
    let e = answer(&m1, &ask, true).unwrap_err();
    assert_eq!(e["code"], "mcp_server.not_found", "{e}");
    assert_eq!(e["detail"]["id"], ask["id"], "{e}");
    thread::sleep(Duration::from_millis(200));
    assert!(!call.is_finished());
    assert_eq!(f.world.s.hits(), 0);
    answer(&f.m2, &ask, true).unwrap();
    let r = f.world.join(call);
    assert_eq!(content(&r)["status"], json!(200), "{r}");
    assert_eq!(f.world.s.hits(), 1);
}

#[test]
fn ac24_d_no_answer_times_out_and_closes_the_ask() {
    let f = fx(SHORT);
    let closed = on_window(&f.m2, ASK_CLOSED);
    let call = f.world.spawn_send(&f.a);
    let ask = nth_ask(&f.asks, 1);
    let r = f.world.join(call);
    assert_eq!(error_code(&r), "mcp_server.permission_timeout", "{r}");
    closed.wait("ask-closed", |v| v["id"] == ask["id"]);
    assert_eq!(f.world.s.hits(), 0);
}

#[test]
fn ac24_e_closing_the_asked_window_denies() {
    let f = fx(LONG);
    let call = f.world.spawn_send(&f.a);
    nth_ask(&f.asks, 1);
    ok(&f.m2, "window_close", json!({}));
    let r = f.world.join(call);
    assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    assert_eq!(f.world.s.hits(), 0);
}

#[test]
fn ac24_f_no_main_window_is_unavailable_at_once() {
    let world = world();
    let a = build(Some(0), LONG, None);
    let settings = a.window("settings");
    ok(
        &settings,
        "workspace_trust_set",
        json!({ "decision": "trust", "path": world.w.root }),
    );
    make_recent(&settings, &world.w.root);
    let sink = on_window(&settings, ASK);
    let at = Instant::now();
    let r = world.join(world.spawn_send(&a));
    let took = at.elapsed();
    assert_eq!(error_code(&r), "mcp_server.permission_unavailable", "{r}");
    assert!(took < Duration::from_millis(1000), "{took:?}");
    thread::sleep(Duration::from_millis(200));
    assert!(sink.all().is_empty(), "{:?}", sink.all());
    assert_eq!(world.s.hits(), 0);
}

#[test]
fn ac24_g_one_ask_at_a_time() {
    let f = fx(LONG);
    let first = f.world.spawn_send(&f.a);
    let second = f.world.spawn_send(&f.a);
    let ask1 = nth_ask(&f.asks, 1);
    thread::sleep(Duration::from_millis(500));
    assert_eq!(f.asks.all().len(), 1, "{:?}", f.asks.all());
    answer(&f.m2, &ask1, false).unwrap();
    let ask2 = nth_ask(&f.asks, 2);
    assert_ne!(ask2["id"], ask1["id"]);
    answer(&f.m2, &ask2, false).unwrap();
    for h in [first, second] {
        let r = f.world.join(h);
        assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    }
}

#[test]
fn ac24_h_ninth_waiting_ask_is_busy() {
    let f = fx(LONG);
    let calls: Vec<_> = (0..9).map(|_| f.world.spawn_send(&f.a)).collect();
    nth_ask(&f.asks, 1);
    thread::sleep(Duration::from_millis(800));
    let at = Instant::now();
    let r = f.world.join(f.world.spawn_send(&f.a));
    assert_eq!(error_code(&r), "mcp_server.busy", "{r}");
    assert!(
        at.elapsed() < Duration::from_millis(1000),
        "{:?}",
        at.elapsed()
    );
    for n in 1..=9 {
        let ask = nth_ask(&f.asks, n);
        answer(&f.m2, &ask, false).unwrap();
    }
    for h in calls {
        let r = f.world.join(h);
        assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    }
}

#[test]
fn ac24_i_unfocused_app_notifies_once() {
    let f = fx(LONG);
    let notes = Arc::new(Notes::default());
    f.a.state().monitors.set_notifier(notes.clone());
    let call = f.world.spawn_send(&f.a);
    let ask = nth_ask(&f.asks, 1);
    let got = eventually("a notification", || {
        let n = notes.0.lock().unwrap().clone();
        (!n.is_empty()).then_some(n)
    });
    answer(&f.m2, &ask, false).unwrap();
    f.world.join(call);
    let all = notes.0.lock().unwrap().clone();
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(got[0].1, "test wants to send Post JSON", "{got:?}");
}

#[test]
fn ac24_j_list_workspaces_is_recent_and_trusted() {
    let world = world();
    let u = world.shop("u");
    let x = world.shop("x");
    let a = build(Some(0), LONG, None);
    let main = a.window("main");
    for root in [&world.w.root, &x.root] {
        ok(
            &main,
            "workspace_trust_set",
            json!({ "decision": "trust", "path": root }),
        );
    }
    let recent = [&world.w.root, &u.root].map(|r| r.display().to_string());
    edit_settings(&main, |s| s["recent_workspaces"] = json!(recent));
    let (port, token) = serve(&main);
    let r = http_call(&world.rt, port, &token, "list_workspaces", json!({}));
    let roots: Vec<Value> = (content(&r)["workspaces"].as_array().unwrap().iter())
        .map(|w| w["workspace"].clone())
        .collect();
    assert_eq!(roots, [json!(world.w.root)], "{r}");
}

#[test]
fn ac24_j_workspace_open_in_no_window_is_read() {
    let world = world();
    let a = build(Some(0), LONG, None);
    let main = a.window("main");
    ok(
        &main,
        "workspace_trust_set",
        json!({ "decision": "trust", "path": world.w.root }),
    );
    make_recent(&main, &world.w.root);
    let (port, token) = serve(&main);
    let args = json!({ "workspace": world.w.root });
    let r = http_call(&world.rt, port, &token, "list_collections", args);
    assert!(r.to_string().contains("Shop"), "{r}");
    content(&r);
}

#[test]
fn ac24_j_send_asks_a_booted_main_never_an_unbooted_one() {
    let world = world();
    let a = build(Some(0), LONG, None);
    let booted = a.window("main");
    ok(&booted, "window_bootstrap", json!({}));
    ok(
        &booted,
        "workspace_trust_set",
        json!({ "decision": "trust", "path": world.w.root }),
    );
    make_recent(&booted, &world.w.root);
    let unbooted = a.window(&workspace_label());
    let (on_booted, on_unbooted) = (on_window(&booted, ASK), on_window(&unbooted, ASK));
    let call = world.spawn_send(&a);
    let ask = nth_ask(&on_booted, 1);
    answer(&booted, &ask, false).unwrap();
    let r = world.join(call);
    assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    assert!(on_unbooted.all().is_empty(), "{:?}", on_unbooted.all());
}

#[test]
fn ac24_k_client_gone_closes_the_ask_and_asks_the_next() {
    let f = fx(LONG);
    let closed = on_window(&f.m2, ASK_CLOSED);
    let (port, token) = serve(&f.m2);
    let req = http_req(port, &token, "send_request", f.world.post_json());
    let tcp = f.world.rt.block_on(async {
        let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        tcp.write_all(&req.bytes()).await.unwrap();
        tcp
    });
    let ask1 = nth_ask(&f.asks, 1);
    let next = f.world.spawn_send(&f.a);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(f.asks.all().len(), 1, "{:?}", f.asks.all());
    let at = Instant::now();
    drop(tcp);
    closed.wait("ask-closed", |v| v["id"] == ask1["id"]);
    assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
    let ask2 = nth_ask(&f.asks, 2);
    answer(&f.m2, &ask2, false).unwrap();
    f.world.join(next);
    assert_eq!(f.world.s.hits(), 0);
}

#[test]
fn ac24_l_tools_answer_in_process_with_the_server_off() {
    let f = fx(LONG);
    let call = f.world.spawn_send(&f.a);
    let ask = nth_ask(&f.asks, 1);
    answer(&f.m2, &ask, true).unwrap();
    let r = f.world.join(call);
    assert_eq!(content(&r)["status"], json!(200), "{r}");
    assert_eq!(f.world.s.hits(), 1);
    assert_eq!(status(&f.m2)["state"], "off");
}

// ---------------------------------------------------------------- registration

fn capability(file: &str) -> Value {
    serde_json::from_str(&read(&format!("capabilities/{file}"))).unwrap()
}

fn mcp_permissions(v: &Value) -> BTreeSet<String> {
    (v["permissions"].as_array().unwrap().iter())
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_owned(),
        })
        .filter(|p| p.starts_with("allow-mcp-server-"))
        .collect()
}

#[test]
fn ac25_a_commands_registered_bound_and_listed() {
    let lib = read("src/lib.rs");
    let collected = lib
        .split("collect_commands!")
        .nth(1)
        .expect("no collect_commands!");
    let collected = &collected[..collected.find(']').unwrap_or(collected.len())];
    let build = read("build.rs");
    let lists = [
        ("tests/contract.rs", read("tests/contract.rs")),
        ("tests/bindings.rs", read("tests/bindings.rs")),
        (
            "tests/acceptance_m2/contract.rs",
            read("tests/acceptance_m2/contract.rs"),
        ),
    ];
    let default = mcp_permissions(&capability("default.json"));
    for (cmd, _) in COMMANDS {
        assert!(
            collected.contains(&format!("::{cmd}")),
            "collect_commands! lacks {cmd}"
        );
        assert!(
            build.contains(&format!("\"{cmd}\"")),
            "build.rs lacks {cmd}"
        );
        for (file, text) in &lists {
            assert!(text.contains(&format!("\"{cmd}\"")), "{file} lacks {cmd}");
        }
        let allow = format!("allow-{}", cmd.replace('_', "-"));
        assert!(default.contains(&allow), "default.json lacks {allow}");
    }
}

#[test]
fn ac25_b_settings_capability_holds_three_commands() {
    let want: BTreeSet<String> = SETTINGS_PERMISSIONS.iter().map(|s| s.to_string()).collect();
    assert_eq!(mcp_permissions(&capability("settings.json")), want);
}

#[test]
fn ac25_c_bindings_and_thin_commands() {
    let bindings = read("../ui/src/lib/bindings.ts");
    let src = read("src/commands/mcp_server.rs");
    let found = commands_in_source();
    for (cmd, ts) in COMMANDS {
        assert!(bindings.contains(ts), "bindings.ts lacks {ts}");
        assert!(
            src.contains(&format!("fn {cmd}")),
            "{cmd} not in commands/mcp_server.rs"
        );
        let (_, lines) = (found.iter())
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
    for name in [
        "McpServerStatus",
        "McpActivity",
        "McpAsk",
        "McpServerSettings",
    ] {
        assert!(
            bindings.contains(&format!("export type {name} ")),
            "bindings.ts lacks {name}"
        );
    }
}

#[test]
fn ac25_d_token_is_the_stored_one_and_reset_rejects_the_old() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let a = build(Some(0), SHORT, None);
    let main = a.window("main");
    let (port, old) = serve(&main);
    assert_eq!(a.store.get(TOKEN_KEY).unwrap(), Some(old.clone()));
    let new = ok(&main, "mcp_server_token_reset", json!({}));
    let new = new.as_str().unwrap().to_owned();
    assert_ne!(new, old);
    assert_eq!(a.store.get(TOKEN_KEY).unwrap(), Some(new.clone()));
    assert_eq!(ok(&main, "mcp_server_token", json!({})), json!(new));
    let r = rt.block_on(send(
        port,
        http_req(port, &old, "list_workspaces", json!({})),
    ));
    assert_eq!(r.status, 401, "{}", r.text());
    let r = rt.block_on(send(
        port,
        http_req(port, &new, "list_workspaces", json!({})),
    ));
    assert_eq!(r.status, 200, "{}", r.text());
    let e = err(
        &main,
        "mcp_server_answer",
        json!({ "id": "nope", "allow": true }),
    );
    assert_eq!(e["code"], "mcp_server.not_found", "{e}");
}
