//! Shared fixture of the gRPC / MCP suite: the `rpc-api` workspace of the "Fixture chung"
//! (env `Local`, collection `RPC` with Bearer `{{apiKey}}`, secret `apiKey` = `k-9f2c`)
//! open and trusted on an engine over an in-memory secret store, the gRPC fixture server
//! (`sendrook_grpc::fixture`), the MCP HTTP fixture (`sendrook_mcp::fixture::http`) and the
//! stdio fixture `files-mcp.mjs`. Everything listens on 127.0.0.1.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, SessionHandle, SharedOptions,
};
use sendrook_grpc::fixture::{Fixture, FixtureOptions};
use sendrook_mcp::fixture::HttpFixture;
use sendrook_model::{
    Auth, BearerAuth, Body, CloseBy, Collection, ConsoleEntry, ConsoleFilter, Diagnostic,
    Environment, Extra, GrpcSource, GrpcSpec, GrpcStatus, HistoryQuery, HistorySummary, Id, Item,
    KeyValue, McpCall, McpCallKind, McpServerInfo, McpSpec, McpTransport, MessageDir,
    MessageFormat, MessageKind, OutgoingMessage, Request, RequestEdit, RequestKind,
    RequestSettings, SecretScope, SendContext, SentRequest, SessionEvent, SessionMessage, TextMode,
    TrustDecision, Variable, Workspace,
};
use sendrook_storage::{MemoryStore, SecretStore};
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::mpsc;

/// Upper bound of every event wait.
pub const WAIT: Duration = Duration::from_secs(5);
/// Upper bound of opening a session: the wait fails the test instead of hanging it.
pub const OPEN_MAX: Duration = Duration::from_secs(30);
/// Upper bound of a cancel or a close.
pub const CANCEL_MAX: Duration = Duration::from_secs(1);
/// Value of the secret `apiKey` of `Local`.
pub const API_KEY: &str = "k-9f2c";

pub const SAY_HELLO_FILE: &str = "collections/rpc/greeter-sayhello.req.yaml";
pub const SAY_HELLO_STREAM_FILE: &str = "collections/rpc/greeter-sayhellostream.req.yaml";
pub const COLLECT_FILE: &str = "collections/rpc/greeter-collect.req.yaml";
pub const CHAT_FILE: &str = "collections/rpc/greeter-chat.req.yaml";
pub const PROTO_FILE: &str = "collections/rpc/greeter-proto.req.yaml";
pub const LOCAL_TOOLS_FILE: &str = "collections/rpc/local-tools.req.yaml";
pub const MODERN_TOOLS_FILE: &str = "collections/rpc/modern-tools.req.yaml";
pub const REMOTE_TOOLS_FILE: &str = "collections/rpc/remote-tools.req.yaml";
pub const LEGACY_REMOTE_FILE: &str = "collections/rpc/legacy-remote.req.yaml";

/// The saved `search_files` arguments of every MCP request.
pub const SEARCH_ARGS: &str = r#"{"pattern": "**/*.yaml", "contains": "baseUrl", "limit": 5}"#;

// ---------------------------------------------------------------- model

pub fn var(key: &str, value: &str) -> Variable {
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

pub fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue::new(key, value)
}

pub fn bearer(token: &str) -> Auth {
    Auth::Bearer(BearerAuth {
        token: token.into(),
        prefix: None,
        extra: Extra::new(),
    })
}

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

/// A `kind: grpc` request to `grpc://{{grpcHost}}` calling `method` with `message`.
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

/// `node "<files-mcp.mjs>" <args>`.
pub fn stdio_command(args: &str) -> String {
    format!(
        "node \"{}\" {args}",
        sendrook_mcp::fixture::stdio_script().display()
    )
}

pub fn search_call() -> McpCall {
    McpCall {
        kind: McpCallKind::Tool,
        name: "search_files".into(),
        arguments: SEARCH_ARGS.into(),
    }
}

/// A `kind: mcp` stdio request running `command` with `FIXTURE_TOKEN` = `{{apiKey}}`.
pub fn stdio_request(name: &str, command: &str) -> Request {
    let mut r = request(name, RequestKind::Mcp, "POST", "");
    r.mcp = Some(McpSpec {
        transport: McpTransport::Stdio {
            command: command.into(),
            env: vec![kv("FIXTURE_TOKEN", "{{apiKey}}")],
            cwd: None,
            extra: Extra::new(),
        },
        call: Some(search_call()),
        extra: Extra::new(),
    });
    r
}

/// A `kind: mcp` Streamable HTTP request to `{{mcpUrl}}<path>`.
pub fn http_mcp_request(name: &str, path: &str) -> Request {
    let mut r = request(
        name,
        RequestKind::Mcp,
        "POST",
        &format!("{{{{mcpUrl}}}}{path}"),
    );
    r.mcp = Some(McpSpec {
        transport: McpTransport::http(),
        call: Some(search_call()),
        extra: Extra::new(),
    });
    r
}

#[derive(Clone, Copy, Debug)]
pub struct RpcIds {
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

/// The `rpc-api` model for `grpcHost` = `grpc_host` and `mcpUrl` = `mcp_url`.
pub fn rpc_model(grpc_host: &str, mcp_url: &str) -> (Workspace, RpcIds) {
    let mut say_hello = grpc_request(
        "Greeter.SayHello",
        "helloworld.Greeter/SayHello",
        r#"{"name": "{{who}}"}"#,
    );
    say_hello.headers = vec![kv("X-Trace", "t1")];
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
    let local_tools = stdio_request("Local tools", &stdio_command("--era legacy"));
    let modern_tools = stdio_request("Modern tools", &stdio_command("--era modern"));
    let remote_tools = http_mcp_request("Remote tools", "/mcp");
    let legacy_remote = http_mcp_request("Legacy remote", "/legacy");

    let mut api_key = var("apiKey", "");
    api_key.secret = true;
    let local = Environment {
        id: Id::new(),
        name: "Local".into(),
        color: None,
        variables: vec![
            var("grpcHost", grpc_host),
            var("mcpUrl", mcp_url),
            var("who", "Sendrook"),
            api_key,
        ],
        extra: Extra::new(),
    };
    let all = [
        say_hello,
        stream,
        collect,
        chat,
        proto,
        local_tools,
        modern_tools,
        remote_tools,
        legacy_remote,
    ];
    let ids = RpcIds {
        local: local.id,
        rpc: Id::new(),
        say_hello: all[0].id,
        stream: all[1].id,
        collect: all[2].id,
        chat: all[3].id,
        proto: all[4].id,
        local_tools: all[5].id,
        modern_tools: all[6].id,
        remote_tools: all[7].id,
        legacy_remote: all[8].id,
    };
    let rpc = Collection {
        id: ids.rpc,
        name: "RPC".into(),
        auth: bearer("{{apiKey}}"),
        settings: RequestSettings::default(),
        items: all.into_iter().map(Item::Request).collect(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    let ws = Workspace {
        default_env: None,
        id: Id::new(),
        name: "rpc-api".into(),
        format_version: 8,
        settings: RequestSettings::default(),
        collections: vec![rpc],
        examples: Default::default(),
        variables: vec![],
        environments: vec![local],
        extra: Extra::new(),
    };
    (ws, ids)
}

/// Request `id` of `ws`, mutably.
pub fn req_mut(ws: &mut Workspace, id: Id) -> &mut Request {
    fn find(items: &mut [Item], id: Id) -> Option<&mut Request> {
        items.iter_mut().find_map(|i| match i {
            Item::Request(r) if r.id == id => Some(r),
            Item::Request(_) => None,
            Item::Folder(f) => find(&mut f.items, id),
        })
    }
    ws.collections
        .iter_mut()
        .find_map(|c| find(&mut c.items, id))
        .expect("no such request")
}

/// The MCP spec of request `id` of `ws`, mutably.
pub fn mcp_mut(ws: &mut Workspace, id: Id) -> &mut McpSpec {
    req_mut(ws, id).mcp.as_mut().unwrap()
}

/// The gRPC spec of request `id` of `ws`, mutably.
pub fn grpc_mut(ws: &mut Workspace, id: Id) -> &mut GrpcSpec {
    req_mut(ws, id).grpc.as_mut().unwrap()
}

/// Sets the stdio command of request `id`.
pub fn set_command(ws: &mut Workspace, id: Id, line: &str) {
    if let McpTransport::Stdio { command, .. } = &mut mcp_mut(ws, id).transport {
        *command = line.into();
    } else {
        panic!("not a stdio transport");
    }
}

/// Adds `r` to `RPC` and returns its id.
pub fn add(ws: &mut Workspace, r: Request) -> Id {
    let id = r.id;
    ws.collections[0].items.push(Item::Request(r));
    id
}

pub fn save_workspace(dir: &Path, ws: &Workspace) {
    sendrook_workspace::save(ws, dir, &mut sendrook_workspace::FileIndex::default()).unwrap();
}

/// Copies the proto fixture (`greeter.proto`, `common/meta.proto`, `broken.proto`)
/// into `<root>/protos`.
pub fn copy_protos(root: &Path) {
    let from = sendrook_grpc::fixture::proto_dir();
    let to = root.join("protos");
    fs::create_dir_all(to.join("common")).unwrap();
    for rel in ["greeter.proto", "common/meta.proto", "broken.proto"] {
        fs::copy(from.join(rel), to.join(rel)).unwrap();
    }
}

// ---------------------------------------------------------------- engine fixture

pub fn options(store: &Arc<MemoryStore>, data: &Path) -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store.clone() as Arc<dyn SecretStore>
        )),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

/// `rpc-api` open on an engine: trusted, `Local` selected, `apiKey` = `k-9f2c`.
pub struct Rpc {
    pub tmp: TempDir,
    pub root: PathBuf,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub shared: Arc<EngineShared>,
    pub engine: Engine,
    pub grpc: Fixture,
    pub mcp: HttpFixture,
    pub ids: RpcIds,
    pub model: Workspace,
}

pub async fn rpc() -> Rpc {
    rpc_with(|_, _| {}).await
}

/// `rpc-api` with `edit` applied to the model before it is written.
pub async fn rpc_with(edit: impl FnOnce(&mut Workspace, &RpcIds)) -> Rpc {
    rpc_full(FixtureOptions::default(), |_| {}, edit).await
}

/// `rpc-api` against a gRPC fixture started with `grpc`, engine options changed by `opts`.
pub async fn rpc_full(
    grpc: FixtureOptions,
    opts: impl FnOnce(&mut SharedOptions),
    edit: impl FnOnce(&mut Workspace, &RpcIds),
) -> Rpc {
    let grpc = sendrook_grpc::fixture::spawn(grpc);
    let mcp = sendrook_mcp::fixture::http();
    let (mut model, ids) = rpc_model(&grpc.addr.to_string(), &mcp.base_url);
    edit(&mut model, &ids);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("rpc-api");
    fs::create_dir_all(&root).unwrap();
    let root = dunce::canonicalize(root).unwrap();
    save_workspace(&root, &model);
    copy_protos(&root);
    let data = tempfile::tempdir().unwrap();
    let store = Arc::new(MemoryStore::default());
    let mut shared_options = options(&store, data.path());
    opts(&mut shared_options);
    let shared = EngineShared::new(shared_options).unwrap();
    let engine = Engine::with_shared(shared.clone());
    engine.open_workspace(&root).await.unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    engine.select_environment(Some(ids.local)).await.unwrap();
    engine
        .secret_set(
            SecretScope::Environment { id: ids.local },
            "apiKey".into(),
            API_KEY.into(),
        )
        .await
        .unwrap();
    Rpc {
        tmp,
        root,
        data,
        store,
        shared,
        engine,
        grpc,
        mcp,
        ids,
        model,
    }
}

/// Ends the engine runtime with the fixture: the sessions a test leaves open are
/// dropped, so their stdio servers are killed instead of outliving the test.
impl Drop for Rpc {
    fn drop(&mut self) {
        self.shared.shut_down();
    }
}

impl Rpc {
    /// Applies `edit` to the draft of request `id` (not saved).
    pub async fn edit(&self, id: Id, edit: RequestEdit) {
        self.engine.edit_request(id, edit).await.unwrap();
    }

    /// Changes the gRPC message of request `id` (draft).
    pub async fn set_message(&self, id: Id, message: &str) {
        let mut spec = self.engine.request(id).await.unwrap().request.grpc.unwrap();
        spec.message = message.into();
        self.edit(id, RequestEdit::Grpc(Some(spec))).await;
    }

    /// Changes the stdio command of request `id` (draft).
    pub async fn set_command(&self, id: Id, line: &str) {
        let mut spec = self.engine.request(id).await.unwrap().request.mcp.unwrap();
        match &mut spec.transport {
            McpTransport::Stdio { command, .. } => *command = line.into(),
            McpTransport::Http { .. } => panic!("not stdio"),
        }
        self.edit(id, RequestEdit::Mcp(Some(spec))).await;
    }

    /// Sets `timeout_ms` of request `id` (draft).
    pub async fn set_timeout(&self, id: Id, ms: u64) {
        let mut settings = self.engine.request(id).await.unwrap().request.settings;
        settings.timeout_ms = Some(ms);
        self.edit(id, RequestEdit::Settings(settings)).await;
    }

    /// Opens a session of `id` in tab `tab`, panicking on an error.
    pub async fn live(&self, tab: &str, id: Id) -> Live {
        match open_live(&self.engine, tab, id, SendContext::default()).await {
            Ok(live) => live,
            Err(e) => panic!("open failed: {} {:?}", e.code(), e.args()),
        }
    }

    /// Number of history entries (after pending writes land).
    pub async fn history_count(&self) -> usize {
        self.engine.history_idle().await;
        self.engine
            .history_list(history_query())
            .await
            .unwrap()
            .entries
            .len()
    }

    /// History entries newer than the first `before`, waiting (≤ 5 s) for at least one.
    pub async fn new_entries(&self, before: usize) -> Vec<HistorySummary> {
        let until = Instant::now() + WAIT;
        loop {
            self.engine.history_idle().await;
            let page = self.engine.history_list(history_query()).await.unwrap();
            if page.entries.len() > before {
                let n = page.entries.len() - before;
                return page.entries.into_iter().take(n).collect();
            }
            assert!(Instant::now() < until, "no new history entry");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The stored body of history entry `id`, line by line.
    pub async fn body_lines(&self, id: Id) -> Vec<String> {
        self.engine.history_view("hist", id).await.unwrap();
        self.engine
            .response_text("hist", TextMode::Raw, 0, 10_000)
            .await
            .unwrap()
            .lines
    }

    pub fn console(&self) -> Vec<ConsoleEntry> {
        let mut list: Vec<ConsoleEntry> = self
            .engine
            .console_list(ConsoleFilter::default())
            .entries
            .iter()
            .map(|s| self.engine.console_get(s.id).unwrap())
            .collect();
        list.sort_by_key(|e| e.started_unix_ms);
        list
    }

    /// Another engine over the same shared state with a copy of the workspace, edited by
    /// `edit`, open as a folder never seen before (trust `Unknown`).
    pub async fn untrusted_copy(&self, edit: impl FnOnce(&mut Workspace)) -> (TempDir, Engine) {
        let mut ws = self.model.clone();
        edit(&mut ws);
        let other = tempfile::tempdir().unwrap();
        let dir = other.path().join("rpc-copy");
        fs::create_dir_all(&dir).unwrap();
        save_workspace(&dir, &ws);
        copy_protos(&dir);
        let engine = Engine::with_shared(self.shared.clone());
        engine.open_workspace(&dir).await.unwrap();
        engine
            .select_environment(Some(self.ids.local))
            .await
            .unwrap();
        (other, engine)
    }
}

pub fn history_query() -> HistoryQuery {
    HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 200,
    }
}

/// JSON rows of history body lines.
pub fn rows(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect()
}

// ---------------------------------------------------------------- errors

/// `(code, args)` of an engine error.
pub fn err_parts(e: &EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

/// `(code, args)` of the error of `r`.
pub fn err_of<T>(r: Result<T, EngineError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => err_parts(&e),
    }
}

pub fn codes(warnings: &[Diagnostic]) -> Vec<String> {
    warnings.iter().map(|d| d.code.clone()).collect()
}

pub fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|d| d.code == code).collect()
}

pub fn sent_values(sent: &SentRequest, name: &str) -> Vec<String> {
    sent.headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.clone())
        .collect()
}

/// Values of `name` (any case) in a header list.
pub fn values(headers: &[(String, String)], name: &str) -> Vec<String> {
    headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
        .collect()
}

/// The error a session failed with: the `open_session` error, or the error of its
/// `Closed {by: error}` event.
pub async fn failure(
    engine: &Engine,
    tab: &str,
    id: Id,
    ctx: SendContext,
) -> (String, BTreeMap<String, String>) {
    match open_live(engine, tab, id, ctx).await {
        Err(e) => err_parts(&e),
        Ok(mut live) => live.closed_by_error().await,
    }
}

// ---------------------------------------------------------------- sessions

/// A live session: its handle and every event, forwarded from the bounded channel the
/// engine writes so that the engine never waits on the test. `seen` keeps every event
/// read so far.
pub struct Live {
    pub tab: String,
    pub handle: SessionHandle,
    pub cancel: CancellationToken,
    pub rx: mpsc::UnboundedReceiver<SessionEvent>,
    pub seen: Vec<SessionEvent>,
}

pub async fn open_live(
    engine: &Engine,
    tab: &str,
    id: Id,
    ctx: SendContext,
) -> Result<Live, EngineError> {
    let (tx, mut bounded) = mpsc::channel(256);
    let (fwd, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(e) = bounded.recv().await {
            if fwd.send(e).is_err() {
                return;
            }
        }
    });
    let cancel = CancellationToken::new();
    let opening = engine.open_session(tab, id, ctx, tx, cancel.clone());
    tokio::time::timeout(OPEN_MAX, opening)
        .await
        .expect("open_session hangs")
        .map(|handle| Live {
            tab: tab.to_string(),
            handle,
            cancel,
            rx,
            seen: Vec::new(),
        })
}

impl Live {
    /// The next event (≤ 5 s).
    pub async fn next(&mut self) -> SessionEvent {
        let e = tokio::time::timeout(WAIT, self.rx.recv())
            .await
            .expect("no session event within 5 s")
            .expect("event channel closed");
        self.seen.push(e.clone());
        e
    }

    /// Events up to and including the first one matching `pred`.
    pub async fn until(&mut self, pred: impl Fn(&SessionEvent) -> bool) -> Vec<SessionEvent> {
        let mut out = Vec::new();
        loop {
            let e = self.next().await;
            let hit = pred(&e);
            out.push(e);
            if hit {
                return out;
            }
        }
    }

    /// The first message matching `pred` (other events skipped).
    pub async fn message(&mut self, pred: impl Fn(&SessionMessage) -> bool) -> SessionMessage {
        loop {
            if let SessionEvent::Message(m) = self.next().await
                && pred(&m)
            {
                return m;
            }
        }
    }

    /// The `Closed` event (other events skipped).
    pub async fn closed(&mut self) -> (Option<u16>, Option<String>, CloseBy) {
        loop {
            if let SessionEvent::Closed { code, reason, by } = self.next().await {
                return (code, reason, by);
            }
        }
    }

    /// `(code, detail)` of a `Closed {by: error}` event.
    pub async fn closed_by_error(&mut self) -> (String, BTreeMap<String, String>) {
        match self.closed().await.2 {
            CloseBy::Error { error } => (error.code, error.detail),
            other => panic!("closed by {other:?}, not by an error"),
        }
    }

    /// The `Status` event (other events skipped).
    pub async fn status(&mut self) -> GrpcStatus {
        loop {
            if let SessionEvent::Status(s) = self.next().await {
                return s;
            }
        }
    }

    /// The `Ready` server (other events skipped).
    pub async fn ready(&mut self) -> McpServerInfo {
        loop {
            match self.next().await {
                SessionEvent::Ready { server } => return server,
                SessionEvent::Closed { by, .. } => panic!("closed before ready: {by:?}"),
                _ => {}
            }
        }
    }

    /// Every message read so far.
    pub fn messages(&self) -> Vec<SessionMessage> {
        self.seen
            .iter()
            .filter_map(|e| match e {
                SessionEvent::Message(m) => Some(m.clone()),
                _ => None,
            })
            .collect()
    }

    /// JSON-RPC lines read so far in direction `dir`, with their full text
    /// (`session_message`).
    pub fn rpc_lines(&self, engine: &Engine, dir: MessageDir) -> Vec<(SessionMessage, Value)> {
        self.messages()
            .into_iter()
            .filter(|m| m.kind == MessageKind::Rpc && m.dir == dir)
            .map(|m| {
                let body = engine.session_message(&self.tab, m.seq).unwrap();
                let v: Value = serde_json::from_str(&body.data)
                    .unwrap_or_else(|e| panic!("{e}: {}", body.data));
                (m, v)
            })
            .collect()
    }

    /// Reads events until none arrives for `quiet` (never longer than 5 s in all).
    pub async fn drain(&mut self, quiet: Duration) {
        let until = Instant::now() + WAIT;
        while Instant::now() < until {
            match tokio::time::timeout(quiet, self.rx.recv()).await {
                Ok(Some(e)) => self.seen.push(e),
                _ => return,
            }
        }
    }
}

pub fn json_msg(text: &str) -> OutgoingMessage {
    OutgoingMessage {
        format: MessageFormat::Json,
        text: text.into(),
    }
}

// ---------------------------------------------------------------- stdio probes

/// A Node script in a folder whose name has a space: it writes
/// `{pid, argv: argv[1..], cwd}` to `started.json` next to itself, then runs
/// `files-mcp.mjs` with the same arguments.
pub struct Probe {
    pub dir: TempDir,
    pub script: PathBuf,
    pub started: PathBuf,
}

pub fn probe() -> Probe {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("probe dir");
    fs::create_dir_all(&folder).unwrap();
    let folder = dunce::canonicalize(folder).unwrap();
    let script = folder.join("probe.mjs");
    let fixture = url::Url::from_file_path(sendrook_mcp::fixture::stdio_script()).unwrap();
    fs::write(
        &script,
        format!(
            "import {{ writeFileSync }} from \"node:fs\";\n\
             writeFileSync(new URL(\"./started.json\", import.meta.url), JSON.stringify({{ pid: process.pid, argv: process.argv.slice(1), cwd: process.cwd() }}));\n\
             await import({});\n",
            serde_json::to_string(fixture.as_str()).unwrap()
        ),
    )
    .unwrap();
    Probe {
        started: folder.join("started.json"),
        script,
        dir,
    }
}

impl Probe {
    /// `node "<probe.mjs>" <args>`.
    pub fn command(&self, args: &str) -> String {
        format!("node \"{}\" {args}", self.script.display())
    }

    /// What the probe wrote, once it exists (≤ 5 s).
    pub async fn started(&self) -> Value {
        let until = Instant::now() + WAIT;
        loop {
            if let Ok(text) = fs::read_to_string(&self.started)
                && let Ok(v) = serde_json::from_str::<Value>(&text)
            {
                return v;
            }
            assert!(Instant::now() < until, "the probe never started");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    pub fn ran(&self) -> bool {
        self.started.exists()
    }
}

/// `true` while process `pid` exists (a zombie counts: it is not reaped yet).
#[cfg(unix)]
pub fn alive(pid: u64) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success()
}

/// Waits (≤ `max`) for process `pid` to be gone; `true` when it is.
#[cfg(unix)]
pub async fn gone_within(pid: u64, max: Duration) -> bool {
    let until = Instant::now() + max;
    loop {
        if !alive(pid) {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Waits (≤ 5 s) until `cond` holds.
pub async fn eventually(mut cond: impl FnMut() -> bool, what: &str) {
    let until = Instant::now() + WAIT;
    while !cond() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
