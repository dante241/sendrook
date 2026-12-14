//! Fixture of the gRPC / MCP app suite: workspace `rpc-api` (collection `RPC` with Bearer
//! `{{apiKey}}`, environment `Local` selected, the `protos/` folder) written in the on-disk
//! layout of a temp folder over the crate fixtures (`sendrook_grpc::fixture::spawn`,
//! `sendrook_mcp::fixture::http`, the stdio server `files-mcp.mjs`), then opened through
//! IPC on the app's `MockRuntime` harness of this binary. The app has no secret store, so
//! `apiKey` is the plain value `k-plain`. Each fixture runs its own copy of
//! `files-mcp.mjs`, so the processes of one test can be told apart from another's.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_grpc::fixture::{Fixture, FixtureOptions};
use sendrook_mcp::fixture::HttpFixture;
use sendrook_model::{
    Auth, BearerAuth, Body, Collection, Environment, Extra, GrpcSource, GrpcSpec, Id, KeyValue,
    McpCall, McpCallKind, McpSpec, McpTransport, Request, RequestKind, RequestSettings, Variable,
    to_yaml,
};
use serde_json::{Value, json};
use tauri::{Listener, Manager};

pub use crate::support::{AppFx, Window, app, err, ok, permissions, read};

/// Upper bound of every event wait.
pub const WAIT: Duration = Duration::from_secs(5);
/// Value of `apiKey` (a plain variable in the app suite).
pub const API_KEY: &str = "k-plain";
/// `mcp.call.arguments` of the MCP requests.
pub const SEARCH_ARGS: &str = r#"{"pattern": "**/*.yaml", "contains": "baseUrl", "limit": 5}"#;

pub const SAYHELLO_FILE: &str = "collections/rpc/greeter-sayhello.req.yaml";
pub const SAYHELLOSTREAM_FILE: &str = "collections/rpc/greeter-sayhellostream.req.yaml";
pub const COLLECT_FILE: &str = "collections/rpc/greeter-collect.req.yaml";
pub const CHAT_FILE: &str = "collections/rpc/greeter-chat.req.yaml";
pub const PROTO_FILE: &str = "collections/rpc/greeter-proto.req.yaml";
pub const LOCAL_TOOLS_FILE: &str = "collections/rpc/local-tools.req.yaml";
pub const MODERN_TOOLS_FILE: &str = "collections/rpc/modern-tools.req.yaml";
pub const REMOTE_TOOLS_FILE: &str = "collections/rpc/remote-tools.req.yaml";
pub const LEGACY_REMOTE_FILE: &str = "collections/rpc/legacy-remote.req.yaml";

/// `grpc_skeleton(SayHello)` (AC-10.a).
pub const SAYHELLO_SKELETON: &str = "{\n  \"name\": \"\",\n  \"times\": 0,\n  \"meta\": {\n    \"trace\": \"\",\n    \"tags\": [\n      \"\"\n    ],\n    \"level\": \"LEVEL_UNSPECIFIED\"\n  }\n}";

// ---------------------------------------------------------------- requests

pub fn request(name: &str, kind: RequestKind, method: &str, url: &str) -> Request {
    Request {
        kind,
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: method.into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

/// A gRPC request on `grpc://{{grpcHost}}` with reflection.
pub fn grpc_request(name: &str, method: &str, message: &str) -> Request {
    let mut r = request(name, RequestKind::Grpc, "POST", "grpc://{{grpcHost}}");
    r.grpc = Some(GrpcSpec {
        source: GrpcSource::Reflection,
        method: method.into(),
        message: message.into(),
        extra: Extra::new(),
    });
    r
}

fn search_call() -> McpCall {
    McpCall {
        kind: McpCallKind::Tool,
        name: "search_files".into(),
        arguments: SEARCH_ARGS.into(),
    }
}

/// `node "<script>" --era <era>`, the command line of the stdio requests.
pub fn node_command(script: &Path, era: &str) -> String {
    format!("node \"{}\" --era {era}", script.display())
}

/// An MCP request over stdio running `command`, with `FIXTURE_TOKEN = {{apiKey}}`.
pub fn stdio_request(name: &str, command: &str) -> Request {
    let mut r = request(name, RequestKind::Mcp, "POST", "");
    r.mcp = Some(McpSpec {
        transport: McpTransport::Stdio {
            command: command.into(),
            env: vec![KeyValue::new("FIXTURE_TOKEN", "{{apiKey}}")],
            cwd: None,
            extra: Extra::new(),
        },
        call: Some(search_call()),
        extra: Extra::new(),
    });
    r
}

/// An MCP request over Streamable HTTP at `url`.
pub fn http_mcp_request(name: &str, url: &str) -> Request {
    let mut r = request(name, RequestKind::Mcp, "POST", url);
    r.mcp = Some(McpSpec {
        transport: McpTransport::http(),
        call: Some(search_call()),
        extra: Extra::new(),
    });
    r
}

// ---------------------------------------------------------------- rpc-api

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

#[derive(Clone, Copy, Debug)]
pub struct RpcIds {
    pub ws: Id,
    pub local: Id,
    pub rpc: Id,
    pub say_hello: Id,
    pub stream: Id,
    pub collect: Id,
    pub chat: Id,
    pub proto: Id,
    pub local_tools: Id,
    pub modern_tools: Id,
    pub remote_tools: Id,
    pub legacy_remote: Id,
}

/// Writes `rpc-api` under `dir`; `extra` requests go to `RPC` after the fixture ones.
fn write_rpc(
    dir: &Path,
    grpc_host: &str,
    mcp_url: &str,
    script: &Path,
    extra: &[Request],
) -> (PathBuf, RpcIds) {
    let root = dir.join("rpc-api");
    let ws = Id::new();
    write(
        &root,
        "sendrook.yaml",
        &format!("id: {ws}\nname: rpc-api\nformat_version: 8\n"),
    );
    let rpc = Collection {
        id: Id::new(),
        name: "RPC".into(),
        auth: Auth::Bearer(BearerAuth {
            token: "{{apiKey}}".into(),
            prefix: None,
            extra: Extra::new(),
        }),
        settings: RequestSettings::default(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        items: vec![],
        scripts: Default::default(),
        extra: Extra::new(),
    };
    write(
        &root,
        "collections/rpc/_collection.yaml",
        &to_yaml(&rpc).unwrap(),
    );

    let mut say_hello = grpc_request(
        "Greeter.SayHello",
        "helloworld.Greeter/SayHello",
        r#"{"name": "{{who}}"}"#,
    );
    say_hello.headers = vec![KeyValue::new("X-Trace", "t1")];
    let stream = grpc_request(
        "Greeter.SayHelloStream",
        "helloworld.Greeter/SayHelloStream",
        r#"{"name": "{{who}}", "times": 3}"#,
    );
    let collect = grpc_request(
        "Greeter.Collect",
        "helloworld.Greeter/Collect",
        r#"{"name": "a"}"#,
    );
    let chat = grpc_request("Greeter.Chat", "helloworld.Greeter/Chat", "");
    let mut proto = grpc_request(
        "Greeter proto",
        "helloworld.Greeter/SayHello",
        r#"{"name": "{{who}}"}"#,
    );
    proto.grpc.as_mut().unwrap().source = GrpcSource::Proto {
        files: vec!["protos/greeter.proto".into()],
        import_paths: vec![],
    };
    let local_tools = stdio_request("Local tools", &node_command(script, "legacy"));
    let modern_tools = stdio_request("Modern tools", &node_command(script, "modern"));
    let remote_tools = http_mcp_request("Remote tools", "{{mcpUrl}}/mcp");
    let legacy_remote = http_mcp_request("Legacy remote", "{{mcpUrl}}/legacy");
    for (file, r) in [
        (SAYHELLO_FILE, &say_hello),
        (SAYHELLOSTREAM_FILE, &stream),
        (COLLECT_FILE, &collect),
        (CHAT_FILE, &chat),
        (PROTO_FILE, &proto),
        (LOCAL_TOOLS_FILE, &local_tools),
        (MODERN_TOOLS_FILE, &modern_tools),
        (REMOTE_TOOLS_FILE, &remote_tools),
        (LEGACY_REMOTE_FILE, &legacy_remote),
    ] {
        write(&root, file, &to_yaml(r).unwrap());
    }
    for (i, r) in extra.iter().enumerate() {
        write(
            &root,
            &format!("collections/rpc/extra-{i}.req.yaml"),
            &to_yaml(r).unwrap(),
        );
    }

    let protos = sendrook_grpc::fixture::proto_dir();
    for rel in ["greeter.proto", "common/meta.proto", "broken.proto"] {
        write(
            &root,
            &format!("protos/{rel}"),
            &fs::read_to_string(protos.join(rel)).unwrap(),
        );
    }

    let local = Environment {
        id: Id::new(),
        name: "Local".into(),
        color: None,
        variables: vec![
            var("grpcHost", grpc_host),
            var("mcpUrl", mcp_url),
            var("who", "Sendrook"),
            var("apiKey", API_KEY),
        ],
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
    let ids = RpcIds {
        ws,
        local: local.id,
        rpc: rpc.id,
        say_hello: say_hello.id,
        stream: stream.id,
        collect: collect.id,
        chat: chat.id,
        proto: proto.id,
        local_tools: local_tools.id,
        modern_tools: modern_tools.id,
        remote_tools: remote_tools.id,
        legacy_remote: legacy_remote.id,
    };
    (root, ids)
}

// ---------------------------------------------------------------- app fixture

/// The app with `rpc-api` open in `main`, over its own gRPC and MCP servers.
pub struct RpcFx {
    pub h: AppFx,
    pub ids: RpcIds,
    /// Ids of the `extra` requests, in order.
    pub extra: Vec<Id>,
    pub root: PathBuf,
    /// This fixture's copy of `files-mcp.mjs`.
    pub script: PathBuf,
    pub grpc: Fixture,
    pub mcp: HttpFixture,
    _dir: tempfile::TempDir,
}

/// `rpc-api` trusted, gRPC reflection v1, no extra request.
pub fn rpc_fx() -> RpcFx {
    rpc_fx_with(FixtureOptions::default(), true, |_| vec![])
}

/// `rpc-api` over a gRPC fixture with `options`, trusted when `trust` (else opened as a
/// folder the app never saw: trust `Unknown`), with the requests `extra(script)` appended.
pub fn rpc_fx_with(
    options: FixtureOptions,
    trust: bool,
    extra: impl FnOnce(&Path) -> Vec<Request>,
) -> RpcFx {
    let grpc = sendrook_grpc::fixture::spawn(options);
    let mcp = sendrook_mcp::fixture::http();
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("files-mcp.mjs");
    fs::copy(sendrook_mcp::fixture::stdio_script(), &script).unwrap();
    let extra = extra(&script);
    let (root, ids) = write_rpc(
        dir.path(),
        &grpc.addr.to_string(),
        &mcp.base_url,
        &script,
        &extra,
    );
    let h = app();
    ok(&h.main, "workspace_open", json!({ "path": root }));
    if trust {
        ok(
            &h.main,
            "workspace_trust_set",
            json!({ "decision": "trust" }),
        );
    }
    RpcFx {
        h,
        ids,
        extra: extra.iter().map(|r| r.id).collect(),
        root,
        script,
        grpc,
        mcp,
        _dir: dir,
    }
}

impl RpcFx {
    pub fn main(&self) -> &Window {
        &self.h.main
    }

    /// Makes `tab` (showing `request`) the one tab of `main`'s saved state.
    pub fn own_tab(&self, tab: &str, request: Id) {
        ok(
            self.main(),
            "workspace_local_set",
            json!({ "state": {
                "tabs": [{ "tab_id": tab, "request_id": request, "pinned": false }],
                "active_tab": tab, "secondary_tab": null, "focused_pane": "primary"
            } }),
        );
    }

    /// `main` listens on `session://<tab>` then opens `request` there.
    pub fn open(&self, tab: &str, request: Id) -> Sink {
        self.own_tab(tab, request);
        let events = on_window(self.main(), &format!("session://{tab}"));
        let r = ok(self.main(), "session_open", send_args(tab, request));
        assert_eq!(r, Value::Null);
        events
    }

    /// A second window, opened from `main` onto `request`.
    pub fn other_window(&self, request: Id) -> Window {
        let receipt = ok(
            self.main(),
            "window_open",
            json!({ "target": { "type": "request", "request_id": request } }),
        );
        let label = receipt["label"].as_str().unwrap().to_owned();
        let until = Instant::now() + WAIT;
        loop {
            if let Some(w) = self.h.app.get_webview_window(&label) {
                return w;
            }
            assert!(Instant::now() < until, "window {label} was not created");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Pids of the running processes started from this fixture's `files-mcp.mjs`.
    pub fn servers(&self) -> Vec<String> {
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
}

// ---------------------------------------------------------------- events

/// Payloads of an event delivered to the listeners of one window.
#[derive(Clone)]
pub struct Sink(Arc<Mutex<Vec<Value>>>);

impl Sink {
    pub fn all(&self) -> Vec<Value> {
        self.0.lock().unwrap().clone()
    }

    /// Waits (≤ 5 s) for an event matching `pred`; returns it.
    pub fn wait(&self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        let until = Instant::now() + WAIT;
        loop {
            if let Some(v) = self.all().into_iter().find(|v| pred(v)) {
                return v;
            }
            assert!(
                Instant::now() < until,
                "no {what} event in {:?}",
                self.all()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Waits for the event of `type`.
    pub fn wait_type(&self, ty: &str) -> Value {
        self.wait(ty, |v| v["type"] == ty)
    }

    /// Index of the first event matching `pred`.
    pub fn position(&self, what: &str, pred: impl Fn(&Value) -> bool) -> usize {
        let all = self.all();
        all.iter()
            .position(pred)
            .unwrap_or_else(|| panic!("no {what} event in {all:?}"))
    }
}

pub fn on_window(w: &Window, event: &str) -> Sink {
    let sink = Arc::new(Mutex::new(Vec::new()));
    let store = sink.clone();
    w.listen(event.to_owned(), move |e| {
        let v = serde_json::from_str(e.payload()).unwrap_or(Value::Null);
        store.lock().unwrap().push(v);
    });
    Sink(sink)
}

/// A fresh opaque tab id, as the UI makes one.
pub fn tab_id() -> String {
    format!("tab-{}", Id::new())
}

pub fn send_args(tab: &str, id: Id) -> Value {
    json!({ "tabId": tab, "id": id, "promptAnswers": {}, "remember": false })
}

/// `code` of an IPC error value.
pub fn code(e: &Value) -> String {
    e["code"].as_str().unwrap_or_default().to_owned()
}
