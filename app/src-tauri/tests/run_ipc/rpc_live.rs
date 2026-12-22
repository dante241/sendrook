//! gRPC and MCP sessions on the real engine through IPC, against the gRPC fixture server
//! and the stdio MCP fixture (`files-mcp.mjs`), with workspace `rpc-api` open in `main`:
//! `session://<tab>` events, `session_end`, `grpc_services`, `grpc_skeleton`, `mcp_list`,
//! `mcp_call`, tab / window / workspace close ending the stdio server, detach and foreign
//! windows, the trust question of local commands, and the login-shell `PATH`.
//!
//! Helpers shared by the suite come from `support`; only the `rpc-api` fixture of these
//! clauses lives here.

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use sendrook_engine::{CancellationToken, Engine, EngineShared, SharedOptions, mpsc};
use sendrook_grpc::fixture::{Fixture, FixtureOptions, Reflection};
use sendrook_model::{
    Extra, GrpcServices, Id, McpCall, McpCallKind, McpCallResult, McpSpec, McpTransport, Request,
    RequestKind, SendContext, SessionEvent, TrustDecision, to_yaml,
};
use serde_json::{Value, json};
use tauri::Manager;

use crate::support::*;

// ---------------------------------------------------------------- rpc-api

/// `grpc_skeleton(id, "helloworld.Greeter/SayHello")` returns the skeleton of AC-10.a (AC-19.d):
/// every field of the input type at its default, nested messages filled, one empty list item.
const SAYHELLO_SKELETON: &str = "{\n  \"name\": \"\",\n  \"times\": 0,\n  \"meta\": {\n    \"trace\": \"\",\n    \"tags\": [\n      \"\"\n    ],\n    \"level\": \"LEVEL_UNSPECIFIED\"\n  }\n}";

/// `rpc-api` open in `main`: collection `RPC` with `Greeter.SayHello`, `Greeter.Chat`
/// (reflection, on the gRPC fixture), `Local tools` and `Modern tools` (stdio MCP: the two
/// local commands of AC-12.f) and, when asked, `Path probe` (stdio MCP run by an absolute
/// `node`). Each fixture runs its own copy of `files-mcp.mjs`, so its processes can be
/// told apart from another test's.
struct Rpc {
    h: Harness,
    root: PathBuf,
    #[cfg(unix)]
    script: PathBuf,
    say_hello: Id,
    chat: Id,
    local_tools: Id,
    probe: Option<Id>,
    _grpc: Fixture,
    _dir: tempfile::TempDir,
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn grpc_request(name: &str, url: &str, method: &str, message: &str) -> Request {
    let mut r = Request::new_of_kind(name, RequestKind::Grpc);
    r.url = url.into();
    let spec = r.grpc.as_mut().unwrap();
    spec.method = method.into();
    spec.message = message.into();
    r
}

fn stdio_request(name: &str, command: &str) -> Request {
    let mut r = Request::new_of_kind(name, RequestKind::Mcp);
    r.mcp = Some(McpSpec {
        transport: McpTransport::stdio(command),
        call: None,
        extra: Extra::new(),
    });
    r
}

/// `rpc-api` over a gRPC fixture with `options`, trusted when `trust` (else a folder the
/// app never saw); with `probe_node`, request `Path probe` runs the server with that
/// `node` binary.
fn rpc_with(options: FixtureOptions, trust: bool, probe_node: Option<&str>) -> Rpc {
    let grpc = sendrook_grpc::fixture::spawn(options);
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("files-mcp.mjs");
    fs::copy(sendrook_mcp::fixture::stdio_script(), &script).unwrap();
    let root = dir.path().join("rpc-api");
    put(
        &root,
        "sendrook.yaml",
        &format!("id: {}\nname: rpc-api\nformat_version: 8\n", Id::new()),
    );
    put(
        &root,
        "collections/rpc/_collection.yaml",
        &format!("id: {}\nname: RPC\n", Id::new()),
    );
    let url = grpc.url();
    let say_hello = grpc_request(
        "Greeter.SayHello",
        &url,
        "helloworld.Greeter/SayHello",
        r#"{"name": "Sendrook"}"#,
    );
    let chat = grpc_request("Greeter.Chat", &url, "helloworld.Greeter/Chat", "");
    let node = |bin: &str, era: &str| format!("\"{bin}\" \"{}\" --era {era}", script.display());
    let local_tools = stdio_request("Local tools", &node("node", "legacy"));
    let modern_tools = stdio_request("Modern tools", &node("node", "modern"));
    let probe = probe_node.map(|bin| stdio_request("Path probe", &node(bin, "legacy")));
    let mut requests = vec![
        ("greeter-sayhello", &say_hello),
        ("greeter-chat", &chat),
        ("local-tools", &local_tools),
        ("modern-tools", &modern_tools),
    ];
    if let Some(p) = &probe {
        requests.push(("path-probe", p));
    }
    for (file, r) in requests {
        put(
            &root,
            &format!("collections/rpc/{file}.req.yaml"),
            &to_yaml(r).unwrap(),
        );
    }
    let h = harness();
    let path = root.to_string_lossy().into_owned();
    ok(&h.main, "workspace_open", json!({ "path": path }));
    if trust {
        ok(
            &h.main,
            "workspace_trust_set",
            json!({ "decision": "trust" }),
        );
    }
    Rpc {
        h,
        root,
        #[cfg(unix)]
        script,
        say_hello: say_hello.id,
        chat: chat.id,
        local_tools: local_tools.id,
        probe: probe.map(|p| p.id),
        _grpc: grpc,
        _dir: dir,
    }
}

fn rpc() -> Rpc {
    rpc_with(FixtureOptions::default(), true, None)
}

impl Rpc {
    fn main(&self) -> &Window {
        &self.h.main
    }

    /// Makes `tab` (showing `request`) the one tab of `main`'s saved state.
    fn own_tab(&self, tab: &str, request: Id) {
        let state = json!({
            "tabs": [{ "tab_id": tab, "request_id": request, "pinned": false }],
            "active_tab": tab, "secondary_tab": null, "focused_pane": "primary"
        });
        ok(
            self.main(),
            "workspace_local_set",
            json!({ "state": state }),
        );
    }

    /// `main` owns `tab`, listens on `session://<tab>`, then opens `request` there.
    fn open(&self, tab: &str, request: Id) -> Arc<Mutex<Vec<Value>>> {
        self.own_tab(tab, request);
        let events = record(self.main(), &format!("session://{tab}"));
        assert_eq!(
            ok(self.main(), "session_open", open_args(tab, request)),
            Value::Null
        );
        events
    }

    /// Opens `request` on a fresh tab of `main` and waits for `ready`.
    fn ready(&self, request: Id) -> (String, Arc<Mutex<Vec<Value>>>) {
        let tab = run_id();
        let events = self.open(&tab, request);
        wait_type(&events, "ready");
        (tab, events)
    }

    /// A second main window of `main`'s engine, opened on `Greeter.SayHello`.
    fn other_window(&self) -> Window {
        let target = json!({ "type": "request", "request_id": self.say_hello });
        let receipt = ok(self.main(), "window_open", json!({ "target": target }));
        let label = receipt["label"].as_str().unwrap().to_owned();
        let app = self.main().app_handle().clone();
        wait_until(|| app.get_webview_window(&label).is_some());
        app.get_webview_window(&label).unwrap()
    }

    /// Pids of the running processes started from this fixture's `files-mcp.mjs`.
    #[cfg(unix)]
    fn servers(&self) -> Vec<String> {
        let out = Command::new("pgrep")
            .arg("-f")
            .arg(self.script.to_string_lossy().as_ref())
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    }

    /// Asserts every server of this fixture is gone within 1 s of `start`.
    #[cfg(unix)]
    fn assert_servers_gone(&self, start: Instant) {
        while !self.servers().is_empty() {
            assert!(
                start.elapsed() <= Duration::from_secs(1),
                "files-mcp still runs after {:?}: {:?}",
                start.elapsed(),
                self.servers()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// What `Engine::mcp_call` returns for `call` on request `request` of workspace `root`,
/// opened and trusted on an engine of its own (data in a temp folder, secrets in memory).
fn engine_mcp_call(root: &Path, request: Id, call: McpCall) -> McpCallResult {
    let data = tempfile::tempdir().unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let shared = EngineShared::new(SharedOptions {
            settings_path: Some(data.path().join("settings.json")),
            data_dir: Some(data.path().to_path_buf()),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap();
        let engine = Engine::with_shared(shared);
        engine.open_workspace(root).await.unwrap();
        engine
            .set_workspace_trust(TrustDecision::Trust)
            .await
            .unwrap();
        let (tx, mut rx) = mpsc::channel(256);
        let cancel = CancellationToken::new();
        let tab = "engine-side";
        let handle = engine
            .open_session(tab, request, SendContext::default(), tx, cancel.clone())
            .await
            .unwrap_or_else(|e| panic!("open_session failed: {}", e.code()));
        let ready = tokio::time::timeout(Duration::from_secs(20), async {
            while let Some(e) = rx.recv().await {
                if matches!(e, SessionEvent::Ready { .. }) {
                    return true;
                }
            }
            false
        });
        assert!(ready.await.unwrap_or(false), "engine session never ready");
        let result = engine
            .mcp_call(tab, call, &SendContext::default(), CancellationToken::new())
            .await
            .unwrap_or_else(|e| panic!("mcp_call failed: {}", e.code()));
        cancel.cancel();
        drop(handle);
        result
    })
}

fn open_args(tab: &str, id: Id) -> Value {
    json!({ "tabId": tab, "id": id, "promptAnswers": {}, "remember": false })
}

fn types(events: &Arc<Mutex<Vec<Value>>>) -> Vec<String> {
    let all = events.lock().unwrap();
    all.iter()
        .map(|e| e["type"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// Waits for the first event of type `ty`; returns it.
fn wait_type(events: &Arc<Mutex<Vec<Value>>>, ty: &str) -> Value {
    wait_until(|| types(events).iter().any(|t| t == ty));
    let all = events.lock().unwrap();
    all.iter().find(|e| e["type"] == ty).unwrap().clone()
}

fn code(e: &Value) -> &str {
    e["code"].as_str().unwrap_or_default()
}

fn tool_call(tab: &str, name: &str, arguments: &str) -> Value {
    json!({ "tabId": tab, "call": { "kind": "tool", "name": name, "arguments": arguments } })
}

/// Every string anywhere in `v`.
fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a.iter().flat_map(strings).collect(),
        Value::Object(o) => o.values().flat_map(strings).collect(),
        _ => vec![],
    }
}

// ---------------------------------------------------------------- sessions

#[test]
fn ac19_a_grpc_session_events_reach_only_the_owning_window_in_order() {
    let fx = rpc();
    let other = fx.other_window();
    let tab = run_id();
    let elsewhere = record(&other, &format!("session://{tab}"));
    let events = fx.open(&tab, fx.say_hello);
    wait_type(&events, "closed");
    let seen = types(&events);
    let first = |ty: &str| seen.iter().position(|t| t == ty);
    let last_message = seen.iter().rposition(|t| t == "message");
    let (open, message, status, closed) = (
        first("open"),
        first("message"),
        first("status"),
        first("closed"),
    );
    assert!(
        open.is_some() && message.is_some() && status.is_some() && closed.is_some(),
        "{seen:?}"
    );
    assert!(
        open < message && last_message < status && status < closed,
        "{seen:?}"
    );
    let all = events.lock().unwrap().clone();
    // `MessageKind::Data` is a gRPC message (Hợp đồng chung › Model).
    assert!(
        all.iter()
            .any(|e| e["type"] == "message" && e["dir"] == "received" && e["kind"] == "data"),
        "{all:?}"
    );
    thread::sleep(Duration::from_millis(200));
    let stray = elsewhere.lock().unwrap().clone();
    assert!(
        stray.is_empty(),
        "events reached the other window: {stray:?}"
    );
}

#[test]
fn ac19_b_mcp_session_is_ready_then_lists_six_tools_and_calls_one() {
    let fx = rpc();
    let (tab, _events) = fx.ready(fx.local_tools);
    let tools = ok(
        fx.main(),
        "mcp_list",
        json!({ "tabId": tab, "kind": "tool" }),
    );
    assert_eq!(tools.as_array().map(Vec::len), Some(6), "{tools}");
    let arguments = r#"{"pattern": "**/*.yaml"}"#;
    let result = ok(
        fx.main(),
        "mcp_call",
        tool_call(&tab, "search_files", arguments),
    );
    ok(fx.main(), "session_close", json!({ "tabId": tab }));
    // `McpCallResult { result_json, is_error, input_required, elapsed_ms }` as committed in
    // `bindings.ts`, and the same `result_json` / `is_error` as `Engine::mcp_call` for the
    // same call.
    let ipc: McpCallResult = serde_json::from_value(result.clone())
        .unwrap_or_else(|e| panic!("not a McpCallResult ({e}): {result}"));
    let call = McpCall {
        kind: McpCallKind::Tool,
        name: "search_files".into(),
        arguments: arguments.into(),
    };
    let direct = engine_mcp_call(&fx.root, fx.local_tools, call);
    assert_eq!(ipc.result_json, direct.result_json, "{result}");
    assert_eq!(ipc.is_error, direct.is_error, "{result}");
}

#[test]
fn ac19_c_session_end_on_chat_gives_status_then_closed() {
    let fx = rpc();
    let tab = run_id();
    let events = fx.open(&tab, fx.chat);
    wait_type(&events, "open");
    assert_eq!(
        ok(fx.main(), "session_end", json!({ "tabId": tab })),
        Value::Null
    );
    wait_type(&events, "closed");
    let seen = types(&events);
    let status = seen.iter().position(|t| t == "status");
    let closed = seen.iter().position(|t| t == "closed");
    assert!(status.is_some() && status < closed, "{seen:?}");
}

#[test]
fn ac19_d_grpc_services_and_skeleton_return_their_values() {
    let fx = rpc();
    let services = ok(
        fx.main(),
        "grpc_services",
        json!({ "id": fx.say_hello, "refresh": false, "draft": null }),
    );
    let parsed: GrpcServices = serde_json::from_value(services.clone())
        .unwrap_or_else(|e| panic!("not a GrpcServices ({e}): {services}"));
    assert!(
        parsed
            .services
            .iter()
            .flat_map(|s| &s.methods)
            .any(|m| m.path == "helloworld.Greeter/SayHello"),
        "{services}"
    );
    let skeleton = ok(
        fx.main(),
        "grpc_skeleton",
        json!({ "id": fx.say_hello, "method": "helloworld.Greeter/SayHello", "draft": null }),
    );
    assert_eq!(skeleton, SAYHELLO_SKELETON);
}

#[test]
fn ac19_d_grpc_services_without_reflection_is_reflection_unavailable_with_status() {
    let options = FixtureOptions {
        reflection: Reflection::None,
        ..FixtureOptions::default()
    };
    let fx = rpc_with(options, true, None);
    let e = err(
        fx.main(),
        "grpc_services",
        json!({ "id": fx.say_hello, "refresh": false, "draft": null }),
    );
    assert_eq!(code(&e), "grpc.reflection_unavailable", "{e}");
    assert!(e["message"].is_string(), "{e}");
    assert!(
        !e["detail"]["status"].is_null() && e["detail"]["status"] != "",
        "{e}"
    );
}

// ---------------------------------------------------------------- forget_session

#[cfg(unix)]
#[test]
fn ac19_f_closing_the_tab_ends_the_stdio_server_and_frees_the_slot() {
    let fx = rpc();
    let (tab, _events) = fx.ready(fx.local_tools);
    assert!(!fx.servers().is_empty(), "no files-mcp process is running");
    let start = Instant::now();
    ok(fx.main(), "response_close", json!({ "tabId": tab }));
    fx.assert_servers_gone(start);

    // A closed tab has no session: `session.not_open`, the AC-14.j rule.
    let e = err(
        fx.main(),
        "mcp_list",
        json!({ "tabId": tab, "kind": "tool" }),
    );
    assert_eq!(code(&e), "session.not_open", "{e}");
    // No slot is left for the tab: opening it again is not `session.busy`.
    let again = fx.open(&tab, fx.local_tools);
    wait_type(&again, "ready");
    ok(fx.main(), "session_close", json!({ "tabId": tab }));
}

#[cfg(unix)]
#[test]
fn ac19_f_closing_the_window_ends_its_stdio_servers() {
    let fx = rpc();
    let _other = fx.other_window();
    fx.ready(fx.local_tools);
    assert!(!fx.servers().is_empty(), "no files-mcp process is running");
    let start = Instant::now();
    ok(fx.main(), "window_close", json!({}));
    fx.assert_servers_gone(start);
}

#[cfg(unix)]
#[test]
fn ac19_f_switching_the_workspace_ends_the_stdio_servers_of_the_window() {
    let fx = rpc();
    fx.ready(fx.local_tools);
    assert!(!fx.servers().is_empty(), "no files-mcp process is running");
    let elsewhere = shop(&server());
    let path = elsewhere.root().to_string_lossy().into_owned();
    let start = Instant::now();
    ok(fx.main(), "workspace_open", json!({ "path": path }));
    fx.assert_servers_gone(start);
}

// ---------------------------------------------------------------- windows

#[test]
fn ac19_g_detaching_a_tab_with_an_open_grpc_session_fails_the_transfer() {
    let fx = rpc();
    let tab = run_id();
    let events = fx.open(&tab, fx.chat);
    wait_type(&events, "open");
    let e = err(fx.main(), "window_detach", json!({ "tabId": tab }));
    assert_eq!(code(&e), "window.transfer_failed", "{e}");
    ok(fx.main(), "session_close", json!({ "tabId": tab }));
}

#[test]
fn ac19_g_detaching_a_tab_with_an_open_mcp_session_fails_the_transfer() {
    let fx = rpc();
    let (tab, _events) = fx.ready(fx.local_tools);
    let e = err(fx.main(), "window_detach", json!({ "tabId": tab }));
    assert_eq!(code(&e), "window.transfer_failed", "{e}");
    ok(fx.main(), "session_close", json!({ "tabId": tab }));
}

#[test]
fn ac19_h_mcp_call_from_a_window_not_owning_the_tab_is_tab_not_owned() {
    let fx = rpc();
    let (tab, _events) = fx.ready(fx.local_tools);
    let other = fx.other_window();
    let e = err(
        &other,
        "mcp_call",
        tool_call(&tab, "echo_env", r#"{"name": "FIXTURE_TOKEN"}"#),
    );
    assert_eq!(code(&e), "window.tab_not_owned", "{e}");
    ok(fx.main(), "session_close", json!({ "tabId": tab }));
}

// ---------------------------------------------------------------- trust

#[test]
fn ac12_l_untrusted_local_tools_message_names_two_local_commands() {
    let fx = rpc_with(FixtureOptions::default(), false, None);
    let tab = run_id();
    fx.own_tab(&tab, fx.local_tools);
    let e = err(fx.main(), "session_open", open_args(&tab, fx.local_tools));
    assert_eq!(code(&e), "workspace.trust_required", "{e}");
    assert_eq!(e["detail"]["commands"], "2", "{e}");
    assert_eq!(e["detail"]["total"], "0", "{e}");
    let message = e["message"].as_str().unwrap_or_default();
    assert!(message.contains("2 local commands"), "{e}");
    assert!(!message.contains("0 scripts"), "{e}");
    #[cfg(unix)]
    assert!(fx.servers().is_empty(), "a files-mcp process was started");
}

// ---------------------------------------------------------------- login-shell PATH

/// The probe below, run in a child process of this test binary.
#[cfg(unix)]
const CHILD: &str = "rpc_live::ac19_i_child_probe_reports_the_stdio_path";
const CHILD_NODE: &str = "SENDROOK_RPC_LIVE_NODE";
const CHILD_EXPECT: &str = "SENDROOK_RPC_LIVE_EXPECT";

/// Absolute path of the `node` binary, so the probe server starts whatever `PATH` is.
#[cfg(unix)]
fn node_binary() -> String {
    let out = Command::new("node")
        .args(["-p", "process.execPath"])
        .output()
        .expect("node runs");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// Runs the probe in a child process whose `SHELL` is a fake shell that records its
/// arguments (one per line) then runs `body`; the probe checks that the stdio server's
/// `PATH` is `expect`. Returns the recorded arguments.
#[cfg(unix)]
fn with_fake_shell(body: &str, expect: &str) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let shell = dir.path().join("fake-shell");
    let args = dir.path().join("args.log");
    fs::write(
        &shell,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n{body}\n",
            args.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            CHILD,
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SHELL", &shell)
        .env(CHILD_NODE, node_binary())
        .env(CHILD_EXPECT, expect)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stdout.contains("running 1 test") && stdout.contains("1 passed"),
        "probe failed:\n{stdout}\n{stderr}"
    );
    fs::read_to_string(&args)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[cfg(unix)]
#[test]
fn ac19_i_login_shell_path_becomes_the_command_path_via_ilc() {
    let args = with_fake_shell("printf '/opt/x/bin'", "/opt/x/bin");
    // `$SHELL -ilc 'printf %s "$PATH"'` (Hợp đồng chung › IPC).
    assert_eq!(
        args,
        ["-ilc", "printf %s \"$PATH\""],
        "fake shell got {args:?}"
    );
}

#[cfg(unix)]
#[test]
fn ac19_i_a_banner_before_the_path_is_dropped() {
    with_fake_shell("printf 'hello\\n/opt/x/bin'", "/opt/x/bin");
}

#[cfg(unix)]
#[test]
fn ac19_i_a_hanging_shell_falls_back_to_the_process_path() {
    let path = std::env::var("PATH").unwrap();
    with_fake_shell("sleep 5\nprintf '/opt/x/bin'", &path);
}

/// Child side of `ac19_i_*`: the app started under the fake `SHELL`; `echo_env PATH` of a
/// stdio server run by an absolute `node` must be the expected `PATH` (AC-12.b: `PATH` =
/// `SharedOptions.command_path`).
#[test]
#[ignore = "run by ac19_i_* in a child process with a fake SHELL"]
fn ac19_i_child_probe_reports_the_stdio_path() {
    let (Ok(node), Ok(expect)) = (std::env::var(CHILD_NODE), std::env::var(CHILD_EXPECT)) else {
        return;
    };
    let fx = rpc_with(FixtureOptions::default(), true, Some(&node));
    let (tab, _events) = fx.ready(fx.probe.unwrap());
    let result = ok(
        fx.main(),
        "mcp_call",
        tool_call(&tab, "echo_env", r#"{"name": "PATH"}"#),
    );
    // `result_json` of `McpCallResult` is the JSON text of the call result.
    let body: Value = serde_json::from_str(result["result_json"].as_str().unwrap()).unwrap();
    assert!(strings(&body).contains(&expect), "{result}");
    ok(fx.main(), "session_close", json!({ "tabId": tab }));
}
