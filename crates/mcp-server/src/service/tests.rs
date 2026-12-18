//! Tests of the `service` module, and the fixtures the listener and token tests share:
//! server A′ on the fake tools `Fake4`, Client C and the raw HTTP client R.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_mcp::client::{Client, ClientInfo};
use sendrook_mcp::http::HttpTransport;
use sendrook_mcp::server::{BoxFuture, CallCx, CallError, ToolDef, ToolResult, Tools};
use sendrook_model::{
    HeaderOrigin, McpActivity, McpCallKind, McpEra, McpOutcome, McpServerSettings, McpServerState,
    McpServerStatus, RequestSettings, ResolvedBody, ResolvedHeader, ResolvedRequest,
};
use sendrook_storage::MemoryStore;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use super::{Activity, McpServer, McpServerEvent};

pub(crate) const MODERN: &str = "2026-07-28";
pub(crate) const TOOLS: [&str; 4] = [
    "list_workspaces",
    "list_collections",
    "get_request",
    "send_request",
];
const WAIT: Duration = Duration::from_secs(5);

/// Fake tools: four tool names, `{"ok": true}` per call and one activity entry per call;
/// `send_request` waits until its call is cancelled, sets `cancelled`, then fails.
pub(crate) struct Fake4 {
    pub(crate) activity: Arc<Activity>,
    /// `(tool, client)` of every call, in order.
    pub(crate) calls: Mutex<Vec<(String, String)>>,
    pub(crate) cancelled: AtomicBool,
}

impl Fake4 {
    pub(crate) fn calls(&self) -> Vec<(String, String)> {
        self.calls.lock().unwrap().clone()
    }
}

impl Tools for Fake4 {
    fn list(&self) -> Vec<ToolDef> {
        TOOLS
            .iter()
            .map(|name| ToolDef {
                name: (*name).to_owned(),
                title: (*name).to_owned(),
                description: (*name).to_owned(),
                input_schema: json!({"type": "object"}),
                output_schema: json!({"type": "object"}),
                annotations: json!({}),
            })
            .collect()
    }

    fn call(
        &self,
        name: &str,
        args: Value,
        cx: CallCx,
    ) -> BoxFuture<'_, Result<ToolResult, CallError>> {
        let name = name.to_owned();
        Box::pin(async move {
            self.calls
                .lock()
                .unwrap()
                .push((name.clone(), cx.client.clone()));
            self.activity.record(McpActivity {
                seq: 0,
                at_ms: 1,
                client: cx.client.clone(),
                tool: name.clone(),
                workspace: args["workspace"].as_str().map(str::to_owned),
                request: None,
                outcome: McpOutcome::Ok,
                code: None,
                status: None,
                elapsed_ms: 0,
                in_app: false,
            });
            if name == "send_request" {
                cx.cancel.cancelled().await;
                self.cancelled.store(true, Ordering::SeqCst);
                return Err(CallError::InvalidParams("cancelled".to_owned()));
            }
            Ok(ToolResult {
                structured: json!({"ok": true}),
                is_error: false,
            })
        })
    }
}

/// An HTTP answer read off the wire.
#[derive(Debug)]
pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

impl Reply {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub(crate) fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

/// Writes one HTTP/1.1 request on `stream`: default `Host: 127.0.0.1:<p>`,
/// `Authorization: Bearer <token>`, JSON content type and accept; a header in `headers`
/// replaces the default of the same name, an empty value drops it.
pub(crate) async fn write_request(
    stream: &mut TcpStream,
    port: u16,
    token: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) {
    let mut all: Vec<(String, String)> = vec![
        ("Host".to_owned(), format!("127.0.0.1:{port}")),
        ("Authorization".to_owned(), format!("Bearer {token}")),
        ("Content-Type".to_owned(), "application/json".to_owned()),
        (
            "Accept".to_owned(),
            "application/json, text/event-stream".to_owned(),
        ),
    ];
    for (name, value) in headers {
        all.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        if !value.is_empty() {
            all.push(((*name).to_owned(), (*value).to_owned()));
        }
    }
    let mut head = format!("{method} {path} HTTP/1.1\r\n");
    for (name, value) in &all {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(body).await.unwrap();
}

/// Reads one answer until the server closes the connection.
pub(crate) async fn read_reply(stream: &mut TcpStream) -> Reply {
    let mut raw = Vec::new();
    tokio::time::timeout(WAIT, stream.read_to_end(&mut raw))
        .await
        .expect("answer in time")
        .unwrap();
    let end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("end of head");
    let head = String::from_utf8_lossy(&raw[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .and_then(|s| s.parse().ok())
        .expect("status line");
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect();
    Reply {
        status,
        headers,
        body: raw[end + 4..].to_vec(),
    }
}

/// The raw HTTP client R: one request on a new connection, then its answer.
pub(crate) async fn raw(
    addr: SocketAddr,
    token: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    write_request(&mut stream, addr.port(), token, method, path, headers, body).await;
    read_reply(&mut stream).await
}

/// Body of a modern request `method` from `client` with `params`.
pub(crate) fn modern_body(id: u64, method: &str, params: Value, client: &str) -> Vec<u8> {
    let mut params = params;
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientInfo": {"name": client, "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    serde_json::to_vec(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
        .unwrap()
}

/// Server A′: `McpServer` on `Fake4` and a memory store, enabled on a free port.
pub(crate) struct A {
    pub(crate) server: Arc<McpServer>,
    pub(crate) fake: Arc<Fake4>,
    pub(crate) store: Arc<MemoryStore>,
    pub(crate) addr: SocketAddr,
    pub(crate) token: String,
}

pub(crate) fn settings() -> McpServerSettings {
    McpServerSettings {
        enabled: true,
        port: 7731,
        ..Default::default()
    }
}

/// `McpServer` on `Fake4` sharing `activity`, over `store`, not applied yet.
pub(crate) fn server_on(store: Arc<MemoryStore>) -> (Arc<McpServer>, Arc<Fake4>) {
    let activity = Arc::new(Activity::new());
    let fake = Arc::new(Fake4 {
        activity: Arc::clone(&activity),
        calls: Mutex::default(),
        cancelled: AtomicBool::new(false),
    });
    let server = McpServer::new(fake.clone(), store, activity);
    (server, fake)
}

pub(crate) async fn server_a() -> A {
    let store = Arc::new(MemoryStore::default());
    let (server, fake) = server_on(Arc::clone(&store));
    let status = server.apply(&settings(), Some(0)).await;
    assert_eq!(status.state, McpServerState::Running, "{status:?}");
    let addr: SocketAddr = status.addr.as_deref().unwrap().parse().unwrap();
    let token = server.token().await.unwrap();
    A {
        server,
        fake,
        store,
        addr,
        token,
    }
}

impl A {
    pub(crate) async fn raw(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Reply {
        raw(self.addr, &self.token, method, path, headers, body).await
    }

    /// A modern request `method` from `client`, with `headers` added or replaced.
    pub(crate) async fn modern(
        &self,
        method: &str,
        params: Value,
        client: &str,
        headers: &[(&str, &str)],
    ) -> Reply {
        let name = params["name"].as_str().unwrap_or_default().to_owned();
        let mut all = vec![("MCP-Protocol-Version", MODERN), ("Mcp-Method", method)];
        if method == "tools/call" {
            all.push(("Mcp-Name", name.as_str()));
        }
        all.extend_from_slice(headers);
        let body = modern_body(1, method, params, client);
        self.raw("POST", "/mcp", &all, &body).await
    }

    /// Modern `tools/list` from `probe-client`, with `headers` added or replaced.
    pub(crate) async fn list(&self, headers: &[(&str, &str)]) -> Reply {
        self.modern("tools/list", json!({}), "probe-client", headers)
            .await
    }

    /// Modern `tools/call` of `tool` with `args` from `client`.
    pub(crate) async fn call(&self, tool: &str, args: Value, client: &str) -> Reply {
        let params = json!({"name": tool, "arguments": args});
        self.modern("tools/call", params, client, &[]).await
    }

    /// Legacy `initialize` at `version` from `client`; the answer carries the session id.
    pub(crate) async fn initialize(&self, version: &str, client: &str) -> Reply {
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": version,
            "capabilities": {},
            "clientInfo": {"name": client, "version": "1"},
        }});
        self.raw("POST", "/mcp", &[], &serde_json::to_vec(&body).unwrap())
            .await
    }
}

/// Every `Status` event waiting in `rx`.
pub(crate) fn statuses(
    rx: &mut tokio::sync::broadcast::Receiver<McpServerEvent>,
) -> Vec<McpServerStatus> {
    let mut out = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let McpServerEvent::Status(status) = event {
            out.push(status);
        }
    }
    out
}

/// A port nothing listens on right now.
pub(crate) fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn off() -> McpServerStatus {
    McpServerStatus {
        state: McpServerState::Off,
        port: 7731,
        addr: None,
        client: None,
        error: None,
    }
}

#[tokio::test]
async fn ac07_a_new_or_disabled_server_is_off_without_listener() {
    let (server, _fake) = server_on(Arc::new(MemoryStore::default()));
    assert_eq!(server.status(), off());
    let disabled = McpServerSettings::default();
    assert_eq!(server.apply(&disabled, Some(0)).await, off());
    assert_eq!(server.status(), off());
}

#[tokio::test]
async fn ac07_b_enabled_listens_on_loopback_free_port() {
    let a = server_a().await;
    assert_eq!(a.addr.ip().to_string(), "127.0.0.1");
    assert_ne!(a.addr.port(), 0);
    let status = a.server.status();
    assert_eq!(status.addr, Some(format!("127.0.0.1:{}", a.addr.port())));
    assert_eq!(status.port, 7731);
    assert_eq!(status.error, None);
    let stream = TcpStream::connect(a.addr).await.unwrap();
    assert_eq!(stream.peer_addr().unwrap(), a.addr);
}

#[tokio::test]
async fn ac07_c_same_settings_keep_addr_and_open_connections() {
    let a = server_a().await;
    let mut open = TcpStream::connect(a.addr).await.unwrap();
    let again = a.server.apply(&settings(), Some(0)).await;
    assert_eq!(again.state, McpServerState::Running);
    assert_eq!(again.addr, Some(a.addr.to_string()));
    let body = modern_body(1, "tools/list", json!({}), "probe-client");
    let headers = [
        ("MCP-Protocol-Version", MODERN),
        ("Mcp-Method", "tools/list"),
    ];
    write_request(
        &mut open,
        a.addr.port(),
        &a.token,
        "POST",
        "/mcp",
        &headers,
        &body,
    )
    .await;
    assert_eq!(read_reply(&mut open).await.status, 200);
}

#[tokio::test]
async fn ac07_d_other_port_moves_the_listener() {
    let a = server_a().await;
    let q = free_port();
    let moved = a.server.apply(&settings(), Some(q)).await;
    assert_eq!(moved.state, McpServerState::Running, "{moved:?}");
    assert_eq!(moved.addr, Some(format!("127.0.0.1:{q}")));
    assert!(TcpStream::connect(a.addr).await.is_err());
    assert!(TcpStream::connect(("127.0.0.1", q)).await.is_ok());
}

#[tokio::test]
async fn ac07_e_port_in_use_is_error_with_the_port() {
    let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = holder.local_addr().unwrap().port();
    let (server, _fake) = server_on(Arc::new(MemoryStore::default()));
    let wanted = settings();
    let status = server.apply(&wanted, Some(port)).await;
    assert_eq!(status.state, McpServerState::Error, "{status:?}");
    assert_eq!(status.addr, None);
    let error = status.error.clone().unwrap();
    assert_eq!(error.code, "mcp_server.port_in_use");
    assert_eq!(error.args.get("port"), Some(&port.to_string()));
    assert_eq!(wanted, settings());
    assert!(wanted.enabled);
    assert_eq!(server.status(), status);
    drop(holder);
}

#[tokio::test]
async fn ac07_f_stop_releases_the_port() {
    let a = server_a().await;
    a.server.stop().await;
    assert_eq!(a.server.status().state, McpServerState::Off);
    assert_eq!(a.server.status().addr, None);
    std::net::TcpListener::bind(a.addr).expect("port free right after stop");
}

#[tokio::test]
async fn ac07_g_error_state_retries_the_same_settings() {
    let holder = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = holder.local_addr().unwrap().port();
    let (server, _fake) = server_on(Arc::new(MemoryStore::default()));
    let first = server.apply(&settings(), Some(port)).await;
    assert_eq!(first.state, McpServerState::Error);
    drop(holder);
    let retried = server.apply(&settings(), Some(port)).await;
    assert_eq!(retried.state, McpServerState::Running, "{retried:?}");
    assert_eq!(retried.addr, Some(format!("127.0.0.1:{port}")));
    assert_eq!(retried.error, None);
}

#[tokio::test]
async fn settings_port_below_port_min_is_port_invalid() {
    let (server, _fake) = server_on(Arc::new(MemoryStore::default()));
    let low = McpServerSettings {
        port: 80,
        ..settings()
    };
    let status = server.apply(&low, None).await;
    assert_eq!(status.state, McpServerState::Error);
    assert_eq!(status.port, 80);
    let error = status.error.unwrap();
    assert_eq!(error.code, "mcp_server.port_invalid");
    assert_eq!(error.args.get("port").map(String::as_str), Some("80"));
}

#[tokio::test]
async fn dropping_the_server_stops_its_listener() {
    let a = server_a().await;
    let addr = a.addr;
    drop(a);
    let deadline = tokio::time::Instant::now() + WAIT;
    while std::net::TcpListener::bind(addr).is_err() {
        assert!(tokio::time::Instant::now() < deadline, "listener kept");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_client_connects_modern_and_lists_four_tools() {
    let a = server_a().await;
    let base = ResolvedRequest {
        method: "POST".into(),
        url: format!("http://{}/mcp", a.addr),
        params: Vec::new(),
        headers: vec![ResolvedHeader {
            name: "Authorization".into(),
            value: format!("Bearer {}", a.token),
            origin: HeaderOrigin::auto(),
        }],
        disabled_auto_headers: Vec::new(),
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
        auth: Default::default(),
    };
    let (transport, incoming) = HttpTransport::new(base, Default::default());
    let (log, _log_rx) = tokio::sync::mpsc::channel(4096);
    let info = ClientInfo {
        name: "probe-client".into(),
        version: "1".into(),
    };
    let (client, server) = Client::connect(transport, incoming, info, log, WAIT)
        .await
        .expect("connect");
    assert_eq!(server.era, McpEra::Modern);
    assert_eq!(server.protocol_version, MODERN);
    let names: Vec<String> = client
        .list(McpCallKind::Tool)
        .await
        .expect("list")
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(names, TOOLS);
    client.close().await;
}

#[tokio::test]
async fn ac19_c_activity_keeps_the_newest_hundred() {
    let a = server_a().await;
    for i in 0..105 {
        let reply = a
            .call(
                "list_collections",
                json!({"workspace": i.to_string()}),
                "probe-client",
            )
            .await;
        assert_eq!(reply.status, 200);
    }
    let rows = a.server.activity();
    assert_eq!(rows.len(), 100);
    assert_eq!(rows[0].workspace.as_deref(), Some("5"));
    assert_eq!(rows[99].workspace.as_deref(), Some("104"));
    for pair in rows.windows(2) {
        assert_eq!(pair[1].seq, pair[0].seq + 1);
    }
}

#[test]
fn ac19_c_activity_assigns_seq_and_drops_the_oldest() {
    let activity = Activity::new();
    for i in 0..105u64 {
        activity.record(McpActivity {
            seq: 0,
            at_ms: 1,
            client: "probe-client".into(),
            tool: "list_collections".into(),
            workspace: Some(i.to_string()),
            request: None,
            outcome: McpOutcome::Ok,
            code: None,
            status: None,
            elapsed_ms: 0,
            in_app: false,
        });
    }
    let rows = activity.list();
    assert_eq!(rows.len(), crate::ACTIVITY_MAX);
    assert_eq!(rows[0].workspace.as_deref(), Some("5"));
    assert_eq!(rows[99].workspace.as_deref(), Some("104"));
    assert!(rows[0].seq > 0);
    for pair in rows.windows(2) {
        assert_eq!(pair[1].seq, pair[0].seq + 1);
    }
}

#[tokio::test]
async fn ac19_d_subscribe_gets_one_activity_event_per_entry() {
    let a = server_a().await;
    let mut rx = a.server.subscribe();
    for i in 0..3 {
        a.call(
            "list_collections",
            json!({"workspace": i.to_string()}),
            "probe-client",
        )
        .await;
    }
    let mut seen = Vec::new();
    while seen.len() < 3 {
        match tokio::time::timeout(WAIT, rx.recv())
            .await
            .unwrap()
            .unwrap()
        {
            McpServerEvent::Activity(entry) => seen.push(entry),
            McpServerEvent::Status(_) => {}
        }
    }
    assert_eq!(seen, a.server.activity());
    tokio::time::sleep(Duration::from_millis(200)).await;
    while let Ok(event) = rx.try_recv() {
        assert!(
            !matches!(event, McpServerEvent::Activity(_)),
            "extra {event:?}"
        );
    }
}

#[tokio::test]
async fn ac19_e_activity_holds_no_token_and_new_server_starts_empty() {
    let a = server_a().await;
    let args = json!({"workspace": "w", "token": "s3cret"});
    a.call("list_collections", args, "probe-client").await;
    assert_eq!(a.server.activity().len(), 1);
    let rows = serde_json::to_string(&a.server.activity()).unwrap();
    assert!(!rows.contains("s3cret"), "{rows}");
    assert!(!rows.contains(&a.token), "{rows}");
    let (fresh, _fake) = server_on(Arc::clone(&a.store));
    assert!(fresh.activity().is_empty());
}

#[tokio::test]
async fn ac20_a_authenticated_client_name_is_the_status_client() {
    let a = server_a().await;
    assert_eq!(a.server.status().client, None);
    let session = a.initialize("2025-11-25", "legacy-client").await;
    assert_eq!(session.status, 200);
    let id = session.header("mcp-session-id").unwrap().to_owned();
    assert_eq!(a.list(&[]).await.status, 200);
    assert_eq!(a.server.status().client.as_deref(), Some("probe-client"));
    let body = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}});
    let headers = [
        ("Mcp-Session-Id", id.as_str()),
        ("MCP-Protocol-Version", "2025-11-25"),
    ];
    let reply = a
        .raw(
            "POST",
            "/mcp",
            &headers,
            &serde_json::to_vec(&body).unwrap(),
        )
        .await;
    assert_eq!(reply.status, 200);
    assert_eq!(a.server.status().client.as_deref(), Some("legacy-client"));
}

#[tokio::test]
async fn ac20_b_rejected_request_does_not_change_the_client() {
    let a = server_a().await;
    a.list(&[]).await;
    let reply = a
        .modern(
            "tools/list",
            json!({}),
            "intruder",
            &[("Authorization", "Bearer x")],
        )
        .await;
    assert_eq!(reply.status, 401);
    assert_eq!(a.server.status().client.as_deref(), Some("probe-client"));
}

#[tokio::test]
async fn ac20_c_one_status_event_per_state_or_client_change() {
    let (server, fake) = server_on(Arc::new(MemoryStore::default()));
    let mut rx = server.subscribe();
    let running = server.apply(&settings(), Some(0)).await;
    assert_eq!(statuses(&mut rx), vec![running.clone()]);
    server.apply(&settings(), Some(0)).await;
    assert_eq!(statuses(&mut rx), vec![]);
    let a = A {
        addr: running.addr.as_deref().unwrap().parse().unwrap(),
        token: server.token().await.unwrap(),
        server: Arc::clone(&server),
        fake,
        store: Arc::new(MemoryStore::default()),
    };
    a.list(&[]).await;
    let connected = statuses(&mut rx);
    assert_eq!(connected.len(), 1, "{connected:?}");
    assert_eq!(connected[0].client.as_deref(), Some("probe-client"));
    assert_eq!(connected[0], server.status());
    a.list(&[]).await;
    assert_eq!(statuses(&mut rx), vec![]);
    server.stop().await;
    let stopped = statuses(&mut rx);
    assert_eq!(stopped.len(), 1, "{stopped:?}");
    assert_eq!(stopped[0].state, McpServerState::Off);
}

#[tokio::test]
async fn ac20_d_silent_client_expires_after_client_seen_ms() {
    let a = server_a().await;
    let mut rx = a.server.subscribe();
    assert_eq!(a.list(&[]).await.status, 200);
    assert_eq!(statuses(&mut rx).len(), 1);
    tokio::time::pause();
    tokio::time::advance(Duration::from_millis(crate::CLIENT_SEEN_MS - 1_000)).await;
    assert_eq!(a.server.status().client.as_deref(), Some("probe-client"));
    tokio::time::advance(Duration::from_millis(1_001)).await;
    assert_eq!(a.server.status().client, None);
    let mut expired = Vec::new();
    for _ in 0..50 {
        expired.extend(statuses(&mut rx));
        if !expired.is_empty() {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(expired.len(), 1, "{expired:?}");
    assert_eq!(expired[0].client, None);
    assert_eq!(expired[0].state, McpServerState::Running);
}
